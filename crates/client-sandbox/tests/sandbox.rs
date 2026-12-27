//! The client sandbox, headless: the sample Add-On, shader rules, budgets,
//! capabilities, malformed modules and the trust prompt.
use bri_client_sandbox::{
    AddOnCode, Budgets, Capability, FrameInput, Sandbox, Stopped, TrustDecision, TrustLevel,
    TrustStore, shader, trust::CodeSummary,
};
use std::path::{Path, PathBuf};
use std::time::Duration;

fn sample_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages/samples/spinning-cube")
}

/// An Add-On folder with the given module (WebAssembly text), capabilities
/// and shaders.
fn make(wat: &str, capabilities: &[&str], shaders: &[(&str, &str)]) -> tempfile::TempDir {
    addon_bytes(&wat::parse_str(wat).unwrap(), capabilities, shaders)
}

fn addon_bytes(
    module: &[u8],
    capabilities: &[&str],
    shaders: &[(&str, &str)],
) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("client")).unwrap();
    std::fs::write(dir.path().join("client/main.wasm"), module).unwrap();
    for (name, source) in shaders {
        std::fs::write(dir.path().join(name), source).unwrap();
    }
    let manifest = serde_json::json!({
        "schema_version": 1, "id": "test-addon", "version": "1.0.0", "api": 1,
        "name": "Test Add-On", "license": "CC0-1.0",
        "client": {
            "module": "client/main.wasm",
            "capabilities": capabilities,
            "shaders": shaders.iter().map(|(n, _)| *n).collect::<Vec<_>>(),
        }
    });
    std::fs::write(dir.path().join("package.json"), manifest.to_string()).unwrap();
    dir
}

fn load(dir: &Path) -> AddOnCode {
    match AddOnCode::load(dir) {
        Ok(Some(code)) => code,
        Ok(None) => panic!("no client code"),
        Err(problems) => panic!("{problems:#?}"),
    }
}

fn load_error(dir: &Path) -> Vec<String> {
    match AddOnCode::load(dir) {
        Err(problems) => problems.into_iter().map(|p| p.code).collect(),
        Ok(_) => panic!("loaded"),
    }
}

fn start(code: &AddOnCode, budgets: Budgets) -> Result<bri_client_sandbox::AddOn, Stopped> {
    Sandbox::new()
        .unwrap()
        .start(code, budgets, TrustLevel::Sandboxed)
}

/// Budgets for tests of anything but wall-clock time. Instructions (fuel)
/// still bound every call and the GPU budgets keep their defaults, but no
/// wall-clock limit can fire first on a loaded machine, so a busy PC never
/// turns a draw or memory refusal into `Stopped::Time`.
fn budgets() -> Budgets {
    let timed = Budgets::default();
    Budgets {
        gpu_ms_per_frame: timed.gpu_ms_per_frame,
        gpu_strikes: timed.gpu_strikes,
        gpu_stop_ms: timed.gpu_stop_ms,
        ..Budgets::untimed()
    }
}

fn frame(t: f32) -> FrameInput {
    FrameInput {
        time: t,
        dt: 1.0 / 60.0,
        ..Default::default()
    }
}

const SAMPLE_SHADER: &str =
    include_str!("../../../packages/samples/spinning-cube/client/cube.wgsl");

// ---- The sample Add-On ----

#[test]
fn the_sample_module_is_built_from_its_source() {
    let dir = sample_dir();
    let built = wat::parse_file(dir.join("client/main.wat")).unwrap();
    let path = dir.join("client/main.wasm");
    if std::env::var_os("BRI_BLESS").is_some() {
        std::fs::write(&path, &built).unwrap();
    }
    assert_eq!(
        std::fs::read(&path).unwrap(),
        built,
        "client/main.wasm is stale; rerun with BRI_BLESS=1"
    );
}

#[test]
fn the_sample_draws_a_cube_with_its_own_shader() {
    let code = load(&sample_dir());
    assert_eq!(code.name, "Spinning Cube");
    assert_eq!(
        code.capabilities.iter().copied().collect::<Vec<_>>(),
        [Capability::RenderLayer, Capability::RenderShader]
    );
    assert_eq!(code.shaders.len(), 1);
    assert_eq!(code.shaders[0].loops, 1, "the ring loop is bounded");

    let mut addon = start(&code, budgets()).unwrap();
    assert_eq!(addon.layer().meshes.len(), 1);
    assert_eq!(addon.layer().meshes[0].vertices.len(), 24);
    assert_eq!(
        addon.layer().materials[0].params[0],
        [0.95, 0.55, 0.15, 1.0]
    );

    let first = addon.frame(frame(0.0)).unwrap().clone();
    assert_eq!(first.draws.len(), 1);
    assert_eq!(
        first.log,
        ["spinning cube ready"],
        "init's log arrives with frame one"
    );
    assert_eq!(first.triangles, 12);
    let second = addon.frame(frame(0.5)).unwrap().clone();
    assert_ne!(
        first.draws[0].model[13], second.draws[0].model[13],
        "the cube bobs"
    );
    assert!(second.log.is_empty());
}

/// Needs a GPU adapter (software is fine): renders the sample and checks the cube is there and moves.
#[test]
fn the_sample_renders_offscreen_and_animates() {
    let code = load(&sample_dir());
    // What it draws, not how fast: a loaded machine's slow frame must not
    // stop it.
    let mut addon = start(&code, Budgets::untimed()).unwrap();
    let (adapter, images) =
        bri_client_sandbox::gpu::render_offscreen(&mut addon, 256, 192, &[0.0, 0.75]).unwrap();
    let centre = |i: usize| {
        let image = &images[i];
        let at = ((image.height / 2 * image.width + image.width / 2) * 4) as usize;
        image.pixels[at..at + 4].to_vec()
    };
    let background = images[0].pixels[0..4].to_vec();
    assert_ne!(
        centre(0),
        background,
        "the cube covers the centre on {adapter}"
    );
    assert_ne!(images[0].pixels, images[1].pixels, "the shader animates");
}

// ---- Shaders ----

fn shader_error(source: &str) -> String {
    shader::compile("test.wgsl", source)
        .unwrap_err()
        .code
        .to_string()
}

const PASS: &str = "
@vertex fn vs_main(v: BriVertex) -> @builtin(position) vec4<f32> {
    return bri_frame.view_proj * bri_draw.model * vec4<f32>(v.position, 1.0);
}
@fragment fn fs_main() -> @location(0) vec4<f32> { return vec4<f32>(1.0); }
";

#[test]
fn a_shader_is_validated_against_the_interface() {
    assert!(shader::compile("pass.wgsl", PASS).is_ok());
    assert!(shader::compile("cube.wgsl", SAMPLE_SHADER).is_ok());
    // The engine sets the loop allowance every frame, low until it has
    // measured the GPU.
    assert!(shader::PRELUDE.contains("limits: vec4<u32>"));
    const { assert!(shader::DEFAULT_LOOP_LIMIT <= 16) };
    const { assert!(shader::DEFAULT_LOOP_LIMIT < shader::MAX_LOOP_LIMIT) };
    let pass = shader::compile("pass.wgsl", PASS).unwrap();
    assert!(pass.fragment_cost > 0 && pass.fragment_cost < 64);

    // Error locations are the Add-On's own lines.
    let error = shader::compile("bad.wgsl", "\n\nfn broken( {").unwrap_err();
    assert_eq!(error.code, "shader.parse");
    assert!(error.message.contains("bad.wgsl:3"), "{}", error.message);

    assert_eq!(
        shader_error("@fragment fn fs_main() -> @location(0) vec4<f32> { return vec4<f32>(1.0); }"),
        "shader.entry_point"
    );
    assert_eq!(
        shader_error(&format!(
            "{PASS}\n@compute @workgroup_size(64) fn boom() {{}}"
        )),
        "shader.entry_point"
    );
    assert_eq!(
        shader_error(
            &PASS
                .replace(
                    "vec4<f32>(v.position, 1.0)",
                    "vec4<f32>(v.position, 1.0) + extra.x"
                )
                .replace(
                    "@vertex fn vs_main(v: BriVertex)",
                    "@vertex fn vs_main(v: BriVertex, @location(5) extra: vec4<f32>)"
                )
        ),
        "shader.vertex_input"
    );
    assert_eq!(
        shader_error(&PASS.replace("-> @location(0) vec4<f32>", "-> @location(1) vec4<f32>")),
        "shader.fragment_output"
    );
}

#[test]
fn hostile_shaders_are_refused() {
    // Reading or writing anything but its own draw.
    let storage = format!(
        "@group(2) @binding(0) var<storage, read_write> loot: array<u32>;\n{}",
        PASS.replace(
            "return vec4<f32>(1.0);",
            "loot[0] = 1u; return vec4<f32>(1.0);"
        )
    );
    assert_eq!(shader_error(&storage), "shader.resource");
    let texture = format!(
        "@group(2) @binding(0) var screen: texture_2d<f32>;\n{}",
        PASS.replace(
            "return vec4<f32>(1.0);",
            "return textureLoad(screen, vec2<i32>(0), 0);"
        )
    );
    assert_eq!(shader_error(&texture), "shader.resource");
    // Resetting the engine's loop allowance.
    let reset = PASS.replace(
        "return vec4<f32>(1.0);",
        "bri_loop_budget = 99999999u; return vec4<f32>(1.0);",
    );
    assert_eq!(shader_error(&reset), "shader.reserved");
    // A local array too large for any GPU's registers.
    let huge = PASS.replace(
        "return vec4<f32>(1.0);",
        "var a: array<vec4<f32>, 100000>; a[3] = vec4<f32>(1.0); return a[3];",
    );
    assert_eq!(shader_error(&huge), "shader.type_too_large");
    // Pipeline constants the engine does not set.
    assert_eq!(
        shader_error(&format!("override knob: u32 = 1u;\n{PASS}")),
        "shader.override"
    );
    // No loops, but each helper calls the one before twice: 2^20 times the
    // work of the first.
    let mut fanout = String::from("fn f0(x: f32) -> f32 { return sin(x); }\n");
    for i in 1..=20 {
        fanout += &format!(
            "fn f{i}(x: f32) -> f32 {{ return f{j}(x) + f{j}(x + 1.0); }}\n",
            j = i - 1
        );
    }
    fanout += &PASS.replace(
        "return vec4<f32>(1.0);",
        "return vec4<f32>(f20(bri_frame.time.x));",
    );
    assert_eq!(shader_error(&fanout), "shader.too_costly");
    // A source the size of a small novel.
    assert_eq!(
        shader_error(&format!("{PASS}{}", "//".repeat(40_000))),
        "shader.too_large"
    );
}

#[test]
fn every_loop_is_bounded_even_one_that_never_ends() {
    let forever = PASS.replace(
        "return vec4<f32>(1.0);",
        "var x = 0.0; loop { x += 1.0; } return vec4<f32>(x);",
    );
    let bounded = shader::compile("forever.wgsl", &forever).unwrap();
    assert_eq!(bounded.loops, 1);
    // The rewrite put the allowance check first in the loop body.
    let fragment = bounded
        .module
        .entry_points
        .iter()
        .find(|e| e.name == "fs_main")
        .unwrap();
    let body = fragment
        .function
        .body
        .iter()
        .find_map(|s| match s {
            naga::Statement::Loop { body, .. } => Some(body),
            _ => None,
        })
        .unwrap();
    assert!(matches!(body[1], naga::Statement::If { .. }));
    // And every entry point starts by loading the allowance for this frame.
    assert!(matches!(
        fragment.function.body[1],
        naga::Statement::Store { .. }
    ));

    // Nested loops and loops in helper functions draw on the same budget.
    let nested = format!(
        "fn helper() -> f32 {{ var s = 0.0; for (var i = 0; i < 100000; i++) {{ s += 1.0; }} return s; }}\n{}",
        PASS.replace(
            "return vec4<f32>(1.0);",
            "var t = 0.0; while (true) { for (var j = 0; j < 1000000; j++) { t += helper(); } } return vec4<f32>(t);"
        )
    );
    assert_eq!(shader::compile("nested.wgsl", &nested).unwrap().loops, 3);
}

// ---- Budgets ----

const SPIN_IN_FRAME: &str = r#"(module
  (memory (export "memory") 1)
  (func (export "frame") (param f32 f32) (loop $l (br $l))))"#;

#[test]
fn a_frame_that_never_returns_is_stopped_and_the_rest_carries_on() {
    let dir = make(SPIN_IN_FRAME, &[], &[]);
    // No wall-clock budget, so fuel is what stops it, on any machine.
    let mut addon = start(&load(dir.path()), budgets()).unwrap();
    assert_eq!(addon.frame(frame(0.0)).unwrap_err(), Stopped::Cpu);
    // Stopped for good, and says why every time.
    assert_eq!(addon.frame(frame(1.0)).unwrap_err(), Stopped::Cpu);
    assert!(addon.stopped().is_some());
}

#[test]
fn wall_clock_time_is_a_budget_too() {
    let dir = make(SPIN_IN_FRAME, &[], &[]);
    let budgets = Budgets {
        frame_fuel: u64::MAX / 2,
        hang_time: Duration::from_millis(20),
        ..budgets()
    };
    let mut addon = start(&load(dir.path()), budgets).unwrap();
    let started = std::time::Instant::now();
    assert_eq!(addon.frame(frame(0.0)).unwrap_err(), Stopped::Time);
    assert!(started.elapsed() < Duration::from_secs(2));
}

#[test]
fn a_frame_stalled_far_past_a_display_frame_carries_on() {
    // Max, v0.2.5: a lag spike in a bot match must not switch an Add-On (the
    // Ragdoll) off. A frame that runs many display frames long, as on a PC
    // that stalls, is slow, not hung: only the hang guard stops a frame.
    let dir = make(
        r#"(module (memory (export "memory") 1024)
            (func (export "frame") (param f32 f32) (local $n i32)
              (local.set $n (i32.const 32))
              (loop $l
                (memory.fill (i32.const 0) (i32.const 7) (i32.const 67108864))
                (local.set $n (i32.sub (local.get $n) (i32.const 1)))
                (br_if $l (local.get $n)))))"#,
        &[],
        &[],
    );
    let mut addon = start(&load(dir.path()), Budgets::default()).unwrap();
    let started = std::time::Instant::now();
    addon.frame(frame(0.0)).expect("a slow frame is not a hang");
    let took = started.elapsed();
    let display_frame = Duration::from_secs_f32(1.0 / 60.0);
    assert!(took > display_frame, "the frame stalled for {took:?}");
    addon.frame(frame(1.0)).expect("and it keeps running");
}

#[test]
fn init_and_start_run_under_budget() {
    let spin_start = r#"(module (memory (export "memory") 1)
        (func $s (loop $l (br $l))) (start $s))"#;
    let dir = make(spin_start, &[], &[]);
    let budgets = Budgets {
        hang_time: Duration::from_secs(60),
        ..Budgets::default()
    };
    assert_eq!(start(&load(dir.path()), budgets).err(), Some(Stopped::Cpu));
}

#[test]
fn memory_past_the_budget_stops_the_addon() {
    let grow = r#"(module (memory (export "memory") 1)
        (func (export "frame") (param f32 f32)
          (drop (memory.grow (i32.const 2048)))))"#;
    let dir = make(grow, &[], &[]);
    let mut addon = start(&load(dir.path()), budgets()).unwrap();
    assert_eq!(addon.frame(frame(0.0)).unwrap_err(), Stopped::Memory);

    // A module that asks for more up front never starts.
    let big = r#"(module (memory (export "memory") 2048))"#;
    let dir = make(big, &[], &[]);
    assert_eq!(
        start(&load(dir.path()), budgets()).err(),
        Some(Stopped::Memory)
    );
}

const DRAW_LOOP: &str = r#"(module
  (import "bri" "shader" (func $shader (param i32 i32) (result i32)))
  (import "bri" "mesh_create" (func $mesh (param i32 i32 i32 i32) (result i32)))
  (import "bri" "material_create" (func $material (param i32) (result i32)))
  (import "bri" "draw" (func $draw (param i32 i32 i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "pass.wgsl")
  ;; One triangle at 64: three vertices of zeros, indices 0 1 2 at 256.
  (data (i32.const 256) "\00\00\00\00\01\00\00\00\02\00\00\00")
  (data (i32.const 512) "\00\00\80\3f")
  (func (export "init")
    (drop (call $mesh (i32.const 64) (i32.const 3) (i32.const 256) (i32.const 3)))
    (drop (call $material (call $shader (i32.const 0) (i32.const 9)))))
  (func (export "frame") (param f32 f32)
    (local $i i32)
    (loop $l
      (call $draw (i32.const 0) (i32.const 0) (i32.const MATRIX))
      (local.set $i (i32.add (local.get $i) (i32.const 1)))
      (br_if $l (i32.lt_u (local.get $i) (i32.const COUNT))))))"#;

fn draws(count: u32, matrix: u32) -> tempfile::TempDir {
    let wat = DRAW_LOOP
        .replace("COUNT", &count.to_string())
        .replace("MATRIX", &matrix.to_string());
    make(
        &wat,
        &["render.layer", "render.shader"],
        &[("pass.wgsl", PASS)],
    )
}

#[test]
fn host_requests_have_budgets() {
    let dir = draws(10, 512);
    let mut addon = start(&load(dir.path()), budgets()).unwrap();
    assert_eq!(addon.frame(frame(0.0)).unwrap().draws.len(), 10);

    let dir = draws(100_000, 512);
    let mut addon = start(&load(dir.path()), budgets()).unwrap();
    assert!(matches!(addon.frame(frame(0.0)), Err(Stopped::Budget(_))));
    // What it held is gone.
    assert!(addon.layer().meshes.is_empty());
}

#[test]
fn a_pointer_outside_its_memory_is_misuse() {
    let dir = draws(1, 65_530);
    let mut addon = start(&load(dir.path()), budgets()).unwrap();
    match addon.frame(frame(0.0)) {
        Err(Stopped::Misuse(why)) => assert!(why.contains("outside its memory"), "{why}"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_gpu_budget_allows_spikes_but_not_a_sustained_overrun() {
    let dir = draws(1, 512);
    let mut addon = start(&load(dir.path()), budgets()).unwrap();
    for _ in 0..19 {
        addon.report_gpu_time(20.0).unwrap();
    }
    addon.report_gpu_time(1.0).unwrap(); // A good frame resets the count.
    for _ in 0..19 {
        addon.report_gpu_time(20.0).unwrap();
    }
    assert!(matches!(addon.report_gpu_time(20.0), Err(Stopped::Gpu(_))));
}

#[test]
fn one_frame_far_over_the_gpu_budget_stops_the_addon_at_once() {
    let dir = draws(1, 512);
    let mut addon = start(&load(dir.path()), budgets()).unwrap();
    addon.report_gpu_time(60.0).unwrap(); // A spike is allowed.
    match addon.report_gpu_time(2400.0) {
        Err(Stopped::Gpu(why)) => assert!(why.contains("2400 ms"), "{why}"),
        other => panic!("{other:?}"),
    }
    assert!(addon.stopped().is_some());
    assert!(addon.frame(frame(0.0)).is_err());
}

/// The default hard stop is 100 ms of graphics time in one frame: a frame
/// at the limit is a spike, one past it (like a loaded software renderer's
/// 236 ms) stops the Add-On. Times are given, so no machine can flake it.
#[test]
fn the_default_gpu_hard_stop_is_one_hundred_ms() {
    let dir = draws(1, 512);
    let mut addon = start(&load(dir.path()), budgets()).unwrap();
    assert_eq!(Budgets::default().gpu_stop_ms, 100.0);
    addon.report_gpu_time(100.0).unwrap();
    match addon.report_gpu_time(236.0) {
        Err(Stopped::Gpu(why)) => {
            assert!(why.contains("236 ms") && why.contains("100 ms"), "{why}")
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_shader_loop_cap_starts_low_and_fits_the_measured_gpu() {
    use bri_client_sandbox::gpu::{GpuSpeed, loop_limit};
    let cost = [20, 60];
    let four_k = 3840 * 2160;
    // Not measured yet: the low default, whatever the screen.
    assert_eq!(
        loop_limit(None, cost, four_k, 36, 4.0, 1.0),
        shader::DEFAULT_LOOP_LIMIT
    );
    // The verifier's RTX 4070 SUPER: the heavy shader ran 4096 iterations
    // over 1920x1080 in about 2.4 s.
    let fast = GpuSpeed {
        work_per_ms: 1920.0 * 1080.0 * 60.0 * 4097.0 / 2400.0,
    };
    let at_4k = loop_limit(Some(fast), cost, four_k, 36, 4.0, 1.0);
    let at_1080p = loop_limit(Some(fast), cost, 1920 * 1080, 36, 4.0, 1.0);
    // 4 ms of a 2400 ms frame, over twice the pixels (overdraw 2).
    assert!((1..8).contains(&at_1080p), "{at_1080p}");
    assert!(at_4k < at_1080p, "{at_4k} {at_1080p}");
    // Slow frames scale it down; it never exceeds the maximum.
    assert!(loop_limit(Some(fast), cost, four_k, 36, 4.0, 0.25) < at_4k.max(1));
    let tiny = loop_limit(Some(fast), cost, 64, 3, 4.0, 1.0);
    assert_eq!(tiny, shader::MAX_LOOP_LIMIT);
    // A GPU far slower than the work: no loop iterations at all.
    let slow = GpuSpeed { work_per_ms: 1.0 };
    assert_eq!(loop_limit(Some(slow), cost, four_k, 36, 4.0, 1.0), 0);
}

// ---- Capabilities ----

#[test]
fn an_undeclared_capability_is_denied_before_anything_runs() {
    let wat = r#"(module
      (import "bri" "sound_play" (func (param i32 i32 f32) (result i32)))
      (memory (export "memory") 1))"#;
    let dir = make(wat, &["render.layer"], &[]);
    assert_eq!(load_error(dir.path()), ["client.capability.denied"]);

    // Declared, it loads.
    let dir = make(wat, &["audio"], &[]);
    assert!(start(&load(dir.path()), budgets()).is_ok());
}

#[test]
fn elevated_code_needs_full_trust_and_native_is_not_built_yet() {
    let empty = r#"(module (memory (export "memory") 1))"#;
    let sandbox = Sandbox::new().unwrap();
    for capability in ["net.http", "native"] {
        let dir = make(empty, &[capability], &[]);
        let code = load(dir.path());
        assert_eq!(code.tier(), bri_client_sandbox::Tier::Elevated);
        match sandbox.start(&code, Budgets::default(), TrustLevel::Sandboxed) {
            Err(Stopped::Misuse(why)) => assert!(why.contains("full trust"), "{why}"),
            other => panic!("{:?}", other.err()),
        }
        // Fully trusted, it is still refused until the capability exists.
        match sandbox.start(&code, Budgets::default(), TrustLevel::Elevated) {
            Err(Stopped::Misuse(why)) => assert!(why.contains("cannot run yet"), "{why}"),
            other => panic!("{:?}", other.err()),
        }
    }
}

#[test]
fn a_native_plugin_needs_the_server_name_typed() {
    let store = TrustStore::default();
    let plugin = CodeSummary {
        id: "physics-plus".into(),
        name: "Physics Plus".into(),
        code_hash: "dddd".into(),
        capabilities: [Capability::Native].into_iter().collect(),
    };
    let TrustDecision::Ask(prompt) = store.decide("host-key:ab12", "Lab", &[plugin]) else {
        panic!()
    };
    assert_eq!(prompt.level, TrustLevel::Elevated);
    assert_eq!(prompt.type_to_confirm.as_deref(), Some("Lab"));
    assert!(prompt.footer.contains("no sandbox limits it"));
    assert_eq!(
        prompt.rows[0].can,
        ["Run as a normal program with full access to your PC"]
    );
    // Sandboxed and other elevated prompts need no typing.
    let TrustDecision::Ask(web) = store.decide(
        "host-key:ab12",
        "Lab",
        &[summary("eeee", &[Capability::NetHttp])],
    ) else {
        panic!()
    };
    assert_eq!(web.type_to_confirm, None);
}

#[test]
fn keys_are_only_readable_while_focused() {
    let wat = r#"(module
      (import "bri" "key_down" (func $key (param i32) (result i32)))
      (import "bri" "send" (func $send (param i32 i32) (result i32)))
      (memory (export "memory") 1)
      (func (export "frame") (param f32 f32)
        (i32.store8 (i32.const 0) (i32.add (i32.const 48) (call $key (i32.const 87))))
        (drop (call $send (i32.const 0) (i32.const 1)))))"#;
    let dir = make(wat, &["input.focused", "net.message"], &[]);
    let mut addon = start(&load(dir.path()), budgets()).unwrap();
    let pressed = |focused| FrameInput {
        focused,
        keys_down: vec![87],
        ..Default::default()
    };
    assert_eq!(addon.frame(pressed(false)).unwrap().outbox, [b"0".to_vec()]);
    assert_eq!(addon.frame(pressed(true)).unwrap().outbox, [b"1".to_vec()]);
}

#[test]
fn captured_controls_are_read_only_while_granted() {
    // Claims jump (bit 4) and the look (bit 11); reports whether jump is
    // down, what the claim was granted and the look's yaw.
    let wat = r#"(module
      (import "bri" "input_claim" (func $claim (param i32) (result i32)))
      (import "bri" "action_down" (func $down (param i32) (result i32)))
      (import "bri" "look_delta" (func $look (param i32)))
      (import "bri" "send" (func $send (param i32 i32) (result i32)))
      (memory (export "memory") 1)
      (func (export "frame") (param f32 f32)
        (i32.store (i32.const 0) (call $claim (i32.const 2064)))
        (i32.store (i32.const 4) (call $down (i32.const 4)))
        (call $look (i32.const 8))
        (drop (call $send (i32.const 0) (i32.const 16)))))"#;
    let dir = make(wat, &["input.capture", "net.message"], &[]);
    let mut addon = start(&load(dir.path()), budgets()).unwrap();
    assert_eq!(addon.claims(), 0);
    let held = |granted| FrameInput {
        controls: bri_client_sandbox::Captured {
            granted,
            held: 16,
            look: [0.25, -0.5],
        },
        ..Default::default()
    };
    let out = addon.frame(held(0)).unwrap().outbox[0].clone();
    let word = |i: usize| u32::from_le_bytes(out[i..i + 4].try_into().unwrap());
    // Not granted yet: nothing reads.
    assert_eq!((word(0), word(4), word(8)), (0, 0, 0));
    assert_eq!(addon.claims(), 2064);
    let out = addon.frame(held(2064)).unwrap().outbox[0].clone();
    let word = |i: usize| u32::from_le_bytes(out[i..i + 4].try_into().unwrap());
    assert_eq!((word(0), word(4)), (2064, 1));
    assert_eq!(f32::from_bits(word(8)), 0.25);
    assert_eq!(f32::from_bits(word(12)), -0.5);
    // Granted jump but not the look: the look reads still.
    let out = addon.frame(held(16)).unwrap().outbox[0].clone();
    assert_eq!(&out[8..16], &[0; 8]);
}

#[test]
fn camera_frame_places_the_camera_and_bad_shots_are_refused() {
    // Places the camera 5 up looking along -z with a 60 degree view;
    // past time 1 it asks for a shot no camera can take.
    let wat = r#"(module
      (import "bri" "camera_set" (func $set (param i32) (result i32)))
      (memory (export "memory") 1)
      (data (i32.const 0) "\00\00\00\00\00\00\a0\40\00\00\00\00\00\00\00\00\00\00\00\00\00\00\80\bf\00\00\00\00\00\00\70\42")
      (data (i32.const 32) "\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00\00")
      (func (export "camera_frame") (param $t f32) (param f32)
        (drop (call $set (select (i32.const 32) (i32.const 0)
          (f32.gt (local.get $t) (f32.const 1)))))))"#;
    let dir = make(wat, &["camera.control"], &[]);
    let mut addon = start(&load(dir.path()), budgets()).unwrap();
    assert!(addon.places_camera());
    let shot = addon
        .camera_frame(0.5, 0.016, [0.0; 3], [0.0, 0.0, -1.0])
        .unwrap()
        .expect("placed");
    assert_eq!(shot.eye, [0.0, 5.0, 0.0]);
    assert_eq!(shot.forward, [0.0, 0.0, -1.0]);
    assert_eq!(shot.fov, Some(60.0));
    // A look of no length is no shot: the game's camera stays.
    assert_eq!(
        addon.camera_frame(2.0, 0.016, [0.0; 3], [0.0, 0.0, -1.0]),
        Ok(None)
    );
    // Without the capability the export is never called.
    let plain = r#"(module (memory (export "memory") 1)
      (func (export "camera_frame") (param f32 f32) unreachable))"#;
    let mut addon = start(&load(make(plain, &[], &[]).path()), budgets()).unwrap();
    assert!(!addon.places_camera());
    assert_eq!(
        addon.camera_frame(0.0, 0.0, [0.0; 3], [0.0, 0.0, -1.0]),
        Ok(None)
    );
}

// ---- The Overhead Camera sample ----

fn overhead_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages/samples/sample-overhead-camera")
}

#[test]
fn the_overhead_camera_module_is_built_from_its_source() {
    let dir = overhead_dir();
    let built = wat::parse_file(dir.join("client/main.wat")).unwrap();
    let path = dir.join("client/main.wasm");
    if std::env::var_os("BRI_BLESS").is_some() {
        std::fs::write(&path, &built).unwrap();
    }
    assert_eq!(
        std::fs::read(&path).unwrap(),
        built,
        "client/main.wasm is stale; rerun with BRI_BLESS=1"
    );
}

#[test]
fn the_free_look_key_switches_the_overhead_camera_on_and_off() {
    let mut addon = start(&load(&overhead_dir()), budgets()).unwrap();
    let world = std::sync::Arc::new(bri_client_sandbox::World {
        local: 7,
        players: vec![
            bri_client_sandbox::world::Player {
                id: 3,
                feet: [50.0, 0.0, 50.0],
                ..Default::default()
            },
            bri_client_sandbox::world::Player {
                id: 7,
                feet: [1.0, 2.0, 3.0],
                ..Default::default()
            },
        ],
        ..Default::default()
    });
    let free_look = 1 << 10;
    let frame = |held| FrameInput {
        world: world.clone(),
        controls: bri_client_sandbox::Captured {
            granted: free_look,
            held,
            look: [0.0; 2],
        },
        ..Default::default()
    };
    let shot = |addon: &mut bri_client_sandbox::AddOn| {
        addon
            .camera_frame(0.0, 0.016, [0.0; 3], [0.0, 0.0, -1.0])
            .unwrap()
    };
    addon.frame(frame(0)).unwrap();
    assert_eq!(addon.claims(), free_look);
    assert_eq!(shot(&mut addon), None, "the game's camera until pressed");
    addon.frame(frame(free_look)).unwrap();
    let placed = shot(&mut addon).expect("overhead");
    assert_eq!(placed.eye, [1.0, 16.0, 9.0]);
    assert!(placed.forward[1] < -0.9 && placed.fov.is_none());
    // Held, it stays; pressed again, the game's camera is back.
    addon.frame(frame(free_look)).unwrap();
    assert!(shot(&mut addon).is_some());
    addon.frame(frame(0)).unwrap();
    addon.frame(frame(free_look)).unwrap();
    assert_eq!(shot(&mut addon), None);
}

#[test]
fn messages_come_from_its_own_server_script_in_order() {
    // Echo every message back, reversed in order of arrival: none lost.
    let wat = r#"(module
      (import "bri" "recv" (func $recv (param i32 i32) (result i32)))
      (import "bri" "send" (func $send (param i32 i32) (result i32)))
      (memory (export "memory") 1)
      (func (export "frame") (param f32 f32)
        (local $n i32)
        (block $done (loop $l
          (local.set $n (call $recv (i32.const 0) (i32.const 1024)))
          (br_if $done (i32.lt_s (local.get $n) (i32.const 0)))
          (drop (call $send (i32.const 0) (local.get $n)))
          (br $l)))))"#;
    let dir = make(wat, &["net.message"], &[]);
    let mut addon = start(&load(dir.path()), budgets()).unwrap();
    let out = addon
        .frame(FrameInput {
            messages: vec![b"dig".to_vec(), b"crack".to_vec()],
            ..Default::default()
        })
        .unwrap();
    assert_eq!(out.outbox, [b"dig".to_vec(), b"crack".to_vec()]);
}

// ---- Malformed modules ----

#[test]
fn malformed_modules_are_rejected_before_compiling() {
    let dir = addon_bytes(b"\0asm\x01\0\0\0garbage", &[], &[]);
    assert_eq!(load_error(dir.path()), ["client.module.malformed"]);
    let dir = addon_bytes(b"MZ\x90\0 a Windows program", &[], &[]);
    assert_eq!(load_error(dir.path()), ["client.module.malformed"]);

    // Asking the host for a memory, or for WASI (files, clocks, sockets).
    let dir = make(r#"(module (import "bri" "memory" (memory 1)))"#, &[], &[]);
    assert_eq!(load_error(dir.path()), ["client.module.malformed"]);
    let wasi = r#"(module (import "wasi_snapshot_preview1" "fd_write" (func (param i32 i32 i32 i32) (result i32))) (memory (export "memory") 1))"#;
    let dir = make(wasi, &[], &[]);
    assert_eq!(load_error(dir.path()), ["client.import.unknown"]);

    // Threads and shared memory are outside the allowed feature set.
    let dir = make(
        r#"(module (memory (export "memory") 1 1 shared))"#,
        &[],
        &[],
    );
    assert_eq!(load_error(dir.path()), ["client.module.malformed"]);

    // Valid, but exports no memory for the host to read.
    let dir = make(r#"(module)"#, &[], &[]);
    assert!(matches!(
        start(&load(dir.path()), budgets()),
        Err(Stopped::Misuse(_))
    ));
}

#[test]
fn files_outside_the_addon_are_refused() {
    let dir = make(r#"(module (memory (export "memory") 1))"#, &[], &[]);
    let manifest = serde_json::json!({
        "schema_version": 1, "id": "test-addon", "version": "1.0.0", "api": 1,
        "name": "x", "license": "CC0-1.0",
        "client": { "module": "../../secret.wasm", "capabilities": [] }
    });
    std::fs::write(dir.path().join("package.json"), manifest.to_string()).unwrap();
    assert_eq!(load_error(dir.path()), ["client.path"]);
}

// ---- Trust ----

fn summary(hash: &str, capabilities: &[Capability]) -> CodeSummary {
    CodeSummary {
        id: "spinning-cube".into(),
        name: "Spinning Cube".into(),
        code_hash: hash.into(),
        capabilities: capabilities.iter().copied().collect(),
    }
}

#[test]
fn joining_asks_once_per_server_and_again_when_the_code_changes() {
    let mut store = TrustStore::default();
    let server = "host-key:ab12";
    assert_eq!(
        store.decide(server, "Max's Server", &[]),
        TrustDecision::Join
    );

    let v1 = [summary(
        "aaaa",
        &[Capability::RenderLayer, Capability::RenderShader],
    )];
    let TrustDecision::Ask(prompt) = store.decide(server, "Max's Server", &v1) else {
        panic!("asks the first time");
    };
    assert_eq!(prompt.level, TrustLevel::Sandboxed);
    assert_eq!(prompt.title, "Max's Server wants to run Add-On code");
    assert_eq!((prompt.accept, prompt.decline), ("Trust and join", "Leave"));
    assert_eq!(
        prompt.rows[0].can,
        [
            "Draw its own 3D shapes in the world",
            "Use its own graphics effects (shaders)"
        ]
    );
    assert!(prompt.footer.contains("cannot read your files"));
    store.accept(&prompt, "Max's Server");
    assert_eq!(
        store.decide(server, "Max's Server", &v1),
        TrustDecision::Join
    );
    assert_eq!(store.granted(server, &v1[0]), Some(TrustLevel::Sandboxed));

    // Another server asks for itself.
    assert!(matches!(
        store.decide("host-key:ffff", "Other", &v1),
        TrustDecision::Ask(_)
    ));

    // New code asks again and says it changed; the old grant does not
    // cover it.
    let v2 = [summary(
        "bbbb",
        &[Capability::RenderLayer, Capability::RenderShader],
    )];
    let TrustDecision::Ask(prompt) = store.decide(server, "Max's Server", &v2) else {
        panic!("asks again");
    };
    assert!(prompt.rows[0].changed);
    assert_eq!(store.granted(server, &v2[0]), None);

    // Saved and loaded, and revocable.
    let dir = tempfile::tempdir().unwrap();
    store.save(dir.path()).unwrap();
    let mut loaded = TrustStore::load(dir.path()).unwrap();
    assert_eq!(loaded, store);
    assert!(loaded.revoke_server(server));
    assert!(matches!(
        loaded.decide(server, "Max's Server", &v1),
        TrustDecision::Ask(_)
    ));
}

#[test]
fn going_beyond_the_sandbox_is_a_separate_stronger_choice() {
    let mut store = TrustStore::default();
    let server = "host-key:ab12";
    let mut theatre = summary("cccc", &[Capability::RenderLayer, Capability::NetHttp]);
    theatre.id = "theatre".into();
    theatre.name = "Movie Theatre".into();
    let cube = summary("aaaa", &[Capability::RenderLayer]);
    let code = [cube.clone(), theatre.clone()];

    // The sandboxed Add-On is asked about first, on its own.
    let TrustDecision::Ask(first) = store.decide(server, "Cinema", &code) else {
        panic!()
    };
    assert_eq!(first.level, TrustLevel::Sandboxed);
    assert_eq!(first.rows.len(), 1);
    store.accept(&first, "Cinema");

    // Then the elevated one, with the risk spelled out and a box to tick.
    let TrustDecision::Ask(second) = store.decide(server, "Cinema", &code) else {
        panic!()
    };
    assert_eq!(second.level, TrustLevel::Elevated);
    assert_eq!(second.rows[0].id, "theatre");
    assert!(second.rows[0].can.iter().any(|c| c.contains("IP address")));
    assert!(second.confirm.as_deref().unwrap().contains("I trust them"));
    assert_eq!(second.decline, "Join without them");
    store.accept(&second, "Cinema");
    assert_eq!(store.decide(server, "Cinema", &code), TrustDecision::Join);
    assert_eq!(store.granted(server, &theatre), Some(TrustLevel::Elevated));

    // Revoking one Add-On leaves the other trusted.
    assert!(store.revoke_addon(server, "theatre"));
    assert_eq!(store.granted(server, &cube), Some(TrustLevel::Sandboxed));
    assert_eq!(store.granted(server, &theatre), None);
}

#[test]
fn a_sandboxed_grant_never_covers_elevated_code() {
    let mut store = TrustStore::default();
    let server = "host-key:ab12";
    let v1 = [summary("aaaa", &[Capability::RenderLayer])];
    let TrustDecision::Ask(prompt) = store.decide(server, "S", &v1) else {
        panic!()
    };
    store.accept(&prompt, "S");
    // Same Add-On, now asking for the internet: never silently allowed.
    let v2 = [summary(
        "aaaa",
        &[Capability::RenderLayer, Capability::NetHttp],
    )];
    assert_eq!(store.granted(server, &v2[0]), None);
    let TrustDecision::Ask(prompt) = store.decide(server, "S", &v2) else {
        panic!()
    };
    assert_eq!(prompt.level, TrustLevel::Elevated);
}

/// Needs a GPU adapter (software is fine): a fragment shader that loops forever, drawn over the whole
/// screen, finishes because the loop is bounded, and runs exactly the cap
/// the renderer fitted. The GPU's speed is given rather than measured, so
/// the cap is the same on a loaded machine; fitting caps to measured
/// speeds and slow frames is checked without a GPU
/// (`the_shader_loop_cap_starts_low_and_fits_the_measured_gpu`).
#[test]
fn an_endless_shader_loop_finishes_on_the_gpu() {
    use bri_client_sandbox::gpu::{GpuSpeed, loop_limit, render_offscreen_at_speed};
    let endless = "
@vertex fn vs_main(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(p * 2.0 - 1.0, 0.5, 1.0);
}
@fragment fn fs_main(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    var x = at.x;
    loop { x = fract(sin(x) * 43758.5453); }
    return vec4<f32>(x, 0.0, 0.0, 1.0);
}";
    let wat = DRAW_LOOP.replace("COUNT", "1").replace("MATRIX", "512");
    let dir = make(
        &wat,
        &["render.layer", "render.shader"],
        &[("pass.wgsl", endless)],
    );
    let code = load(dir.path());
    let cost = [code.shaders[0].vertex_cost, code.shaders[0].fragment_cost];
    let (pixels, vertices) = (512 * 512, 3);
    let budget = budgets().gpu_ms_per_frame;
    // The speed at which `cap` iterations fill the frame budget.
    let speed = |cap: u32| GpuSpeed {
        work_per_ms: (pixels as f64 * bri_client_sandbox::gpu::OVERDRAW * f64::from(cost[1])
            + f64::from(vertices as u32 * cost[0]))
            * (f64::from(cap) + 1.5)
            / f64::from(budget),
    };
    let render = |cap: u32| {
        let speed = speed(cap);
        assert_eq!(
            loop_limit(Some(speed), cost, pixels, vertices, budget, 1.0),
            cap
        );
        let mut addon = start(&code, budgets()).unwrap();
        let (adapter, images) =
            render_offscreen_at_speed(&mut addon, 512, 512, &[0.0, 0.1, 0.2], speed).unwrap();
        println!("{adapter}: 512x512 at a loop cap of {cap}");
        // Every frame finished, with the loop capped where it was fitted.
        assert_eq!(images.len(), 3);
        for image in &images {
            assert_eq!(image.loop_limit, cap);
            assert_eq!(image.gpu_ms, None, "the layer is not timed");
        }
        images
    };
    let low = render(shader::DEFAULT_LOOP_LIMIT);
    let high = render(shader::DEFAULT_LOOP_LIMIT * 4);
    // The cap reaches the shader: more iterations, a different picture.
    assert_ne!(low[0].pixels, high[0].pixels);
}

/// Needs a GPU adapter (software is fine): calibration measures a speed (and, as a benchmark, takes
/// well under a second).
#[test]
fn calibration_measures_the_gpu_quickly() {
    let (adapter, device, queue) = bri_client_sandbox::gpu::headless_device().unwrap();
    let started = std::time::Instant::now();
    let speed = bri_client_sandbox::gpu::calibrate(&device, &queue).unwrap();
    println!(
        "{adapter}: {:.3e} shader expressions per ms, measured in {:?}",
        speed.work_per_ms,
        started.elapsed()
    );
    assert!(speed.work_per_ms > 0.0);
    // Wall time depends on the machine and its load: a benchmark check.
    if std::env::var_os("BRI_BENCH").is_some() {
        assert!(started.elapsed() < Duration::from_secs(5));
    }
}

/// A successful init and camera callback have already changed the host's
/// live handle table. Their pending requests must reach the adapter once.
#[test]
fn init_and_camera_physics_requests_reach_the_ordinary_frame_once() {
    use bri_client_sandbox::bodies::PhysicsCommand;
    let wat = r#"(module
      (import "bri" "rigid_create" (func $create (param i32) (result i32)))
      (import "bri" "rigid_remove" (func $remove (param i32)))
      (memory (export "memory") 1)
      (global $body (mut i32) (i32.const 0))
      (global $removed (mut i32) (i32.const 0))
      (func (export "init")
        (f32.store (i32.const 0) (f32.const 1))
        (f32.store (i32.const 4) (f32.const 1))
        (f32.store (i32.const 52) (f32.const 1))
        (f32.store (i32.const 80) (f32.const 1))
        (global.set $body (call $create (i32.const 0))))
      (func (export "camera_frame") (param f32 f32)
        (if (i32.eqz (global.get $removed))
          (then
            (call $remove (global.get $body))
            (global.set $removed (i32.const 1)))))
      (func (export "frame") (param f32 f32)))"#;
    let dir = make(wat, &["physics.local", "camera.control"], &[]);
    let mut addon = start(&load(dir.path()), budgets()).unwrap();
    addon
        .camera_frame(0.0, 0.016, [0.0; 3], [0.0, 0.0, -1.0])
        .unwrap();
    let first = addon.frame(frame(0.0)).unwrap();
    assert!(matches!(first.physics.as_slice(),
        [PhysicsCommand::Create { body: a, .. }, PhysicsCommand::Remove { body: b }] if a == b));
    addon
        .camera_frame(1.0, 0.016, [0.0; 3], [0.0, 0.0, -1.0])
        .unwrap();
    assert!(addon.frame(frame(1.0)).unwrap().physics.is_empty());
}

#[test]
fn oversized_sound_is_rejected_by_shared_bounded_reader() {
    use bri_client_sandbox::addon::MAX_SOUND_BYTES;
    let dir = make(r#"(module (memory (export "memory") 1))"#, &["audio"], &[]);
    let manifest = dir.path().join("package.json");
    let mut value: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&manifest).unwrap()).unwrap();
    value["client"]["sounds"] = serde_json::json!(["client/big.wav"]);
    std::fs::write(&manifest, value.to_string()).unwrap();
    let file = std::fs::File::create(dir.path().join("client/big.wav")).unwrap();
    file.set_len(MAX_SOUND_BYTES as u64 + 1).unwrap();
    assert!(load_error(dir.path()).contains(&"client.too_large".into()));
}

#[test]
fn blank_logs_spend_the_frame_byte_budget() {
    let wat = r#"(module
      (import "bri" "log" (func $log (param i32 i32)))
      (memory (export "memory") 1)
      (func (export "frame") (param f32 f32) (local $i i32)
        (loop $again
          (call $log (i32.const 0) (i32.const 0))
          (local.set $i (i32.add (local.get $i) (i32.const 1)))
          (br_if $again (i32.lt_u (local.get $i) (i32.const 16))))))"#;
    let mut b = budgets();
    b.log_bytes_per_frame = 8;
    let mut addon = start(&load(make(wat, &[], &[]).path()), b).unwrap();
    for t in [0.0, 1.0] {
        let log = &addon.frame(frame(t)).unwrap().log;
        assert_eq!(log.len(), 8);
        assert!(log.iter().all(String::is_empty));
    }
}

#[test]
fn camera_and_frame_share_one_bounded_pose_record_budget() {
    // Two valid records remain ordered, as required for the avatar adapter's
    // last-valid override. A repeated single-node call cannot grow past the
    // existing maximum for one player's records.
    use bri_client_sandbox::{World, bodies::MAX_NODES, world::Skeleton};
    use std::sync::Arc;
    let wat = r#"(module
      (import "bri" "pose" (func $pose (param i32 i32 i32) (result i32)))
      (memory (export "memory") 1)
      (func (export "camera_frame") (param f32 f32)
        (f32.store (i32.const 28) (f32.const 1))
        (f32.store (i32.const 4) (f32.const 1))
        (drop (call $pose (i32.const 1) (i32.const 0) (i32.const 1))))
      (func (export "frame") (param $t f32) (param f32) (local $i i32) (local $n i32)
        (f32.store (i32.const 4) (f32.const 2))
        (local.set $n (select (i32.const 256) (i32.const 1) (f32.gt (local.get $t) (f32.const 0))))
        (loop $again
          (drop (call $pose (i32.const 1) (i32.const 0) (i32.const 1)))
          (local.set $i (i32.add (local.get $i) (i32.const 1)))
          (br_if $again (i32.lt_u (local.get $i) (local.get $n))))))"#;
    let mut addon = start(
        &load(make(wat, &["avatar.pose", "camera.control"], &[]).path()),
        budgets(),
    )
    .unwrap();
    assert_eq!(MAX_NODES, 256, "test script uses the existing record max");
    let mut world = World::default();
    world.skeletons.insert(
        1,
        Skeleton {
            nodes: vec![glam::Mat4::IDENTITY.to_cols_array()],
            ..Default::default()
        },
    );
    let world = Arc::new(world);
    for t in [0.0, 1.0] {
        let mut input = frame(t);
        input.world = world.clone();
        addon.camera_context(&input);
        addon
            .camera_frame(t, 0.016, [0.0; 3], [0.0, 0.0, -1.0])
            .unwrap();
        let result = addon.frame(input);
        if t == 0.0 {
            let nodes = &result.unwrap().poses[0].nodes;
            assert_eq!(nodes.len(), 2);
            assert_eq!((nodes[0].1[0], nodes[1].1[0]), (1.0, 2.0));
        } else {
            assert!(matches!(result, Err(Stopped::Budget(what)) if what.contains("node records")));
        }
    }
}

#[test]
fn camera_rejects_an_overflowing_forward_length() {
    use bri_client_sandbox::Shot;
    assert!(Shot::from_record(&[0., 0., 0., f32::MAX, 0., 0., 0., 0.]).is_none());
    assert_eq!(
        Shot::from_record(&[0., 0., 0., 20., 0., 0., 0., 0.])
            .unwrap()
            .forward,
        [1., 0., 0.]
    );
}

#[test]
fn duplicate_client_asset_aliases_are_refused_before_loading() {
    let dir = make(
        r#"(module (memory (export "memory") 1))"#,
        &["audio", "render.shader"],
        &[],
    );
    let manifest = dir.path().join("package.json");
    let mut value: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&manifest).unwrap()).unwrap();
    // Deliberately absent files. Duplicate diagnostic, not file reads.
    for (kind, names) in [
        ("sounds", ["client/sound.wav", "CLIENT/SOUND.wav"]),
        ("shaders", ["client/test.wgsl", "client/test.wgsl"]),
    ] {
        value["client"][kind] = serde_json::json!(names);
        std::fs::write(&manifest, value.to_string()).unwrap();
        assert_eq!(load_error(dir.path()), ["client.file.duplicate"]);
        value["client"][kind] = serde_json::json!([]);
    }
}
