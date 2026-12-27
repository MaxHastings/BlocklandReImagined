//! Hardening: the package loader and the sandboxed script runtime, attacked
//! directly (no engine). Every test builds its own hostile package in a
//! temporary directory, so it replays on any machine without game content.
//!
//! Tests that expose a defect are `#[ignore = "finding H2-Fn: ..."]` and fail
//! when run with `--ignored`; the others record checks that held.
use bri_package::packages::{PackageEntry, PackageSet, Side};
use bri_package_runtime::ops;
use bri_package_runtime::{
    Catalog, Diagnostic, Dynamic, PlayerKey, Store,
    ops::{CAPABILITIES, ObjectRef, Op, authorize},
    script::{BotKindView, Budget, Call, PlayerView, Runtime, Snapshot},
    state::{self, Namespace, check_value},
};
use serde_json::json;
use std::{
    collections::BTreeMap,
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};

// ---------------------------------------------------------------- fixtures

/// One package on disk: its manifest fields and files.
struct Spec {
    id: &'static str,
    side: Side,
    capabilities: Vec<&'static str>,
    /// (kind, content name, file, bytes)
    provides: Vec<(&'static str, String, String, Vec<u8>)>,
    /// Files written but not provided (or provided under another path).
    extra_files: Vec<(String, Vec<u8>)>,
}
impl Spec {
    fn server(id: &'static str, capabilities: Vec<&'static str>) -> Self {
        Self {
            id,
            side: Side::Server,
            capabilities,
            provides: Vec::new(),
            extra_files: Vec::new(),
        }
    }
    fn provide(
        mut self,
        kind: &'static str,
        name: &str,
        file: &str,
        bytes: impl Into<Vec<u8>>,
    ) -> Self {
        self.provides
            .push((kind, name.into(), file.into(), bytes.into()));
        self
    }
    /// A behaviour (`behaviour.json`) and its script (`main.rhai`).
    fn behaviour(self, behaviour: serde_json::Value, script: &str) -> Self {
        self.provide(
            "behaviour",
            "main",
            "behaviour.json",
            serde_json::to_vec(&behaviour).unwrap(),
        )
        .provide("script", "main", "main.rhai", script)
    }
    fn write(&self, root: &Path) {
        let dir = root.join(self.id);
        std::fs::create_dir_all(&dir).unwrap();
        let provides: Vec<_> = self
            .provides
            .iter()
            .map(|(kind, name, file, _)| {
                json!({ "kind": kind, "id": format!("{}:{kind}/{name}", self.id), "file": file })
            })
            .collect();
        let manifest = json!({
            "schema_version": 1,
            "id": self.id,
            "version": "1.0.0",
            "api": 1,
            "name": self.id,
            "license": "CC0-1.0",
            "capabilities": self.capabilities,
            "provides": provides,
        });
        std::fs::write(
            dir.join("package.json"),
            serde_json::to_vec(&manifest).unwrap(),
        )
        .unwrap();
        for (_, _, file, bytes) in &self.provides {
            let path = dir.join(file);
            if let Some(parent) = path.parent()
                && parent.starts_with(&dir)
            {
                std::fs::create_dir_all(parent).unwrap();
            }
            if path.starts_with(&dir) && !path.exists() {
                std::fs::write(path, bytes).unwrap();
            }
        }
        for (file, bytes) in &self.extra_files {
            std::fs::write(dir.join(file), bytes).unwrap();
        }
    }
    fn entry(&self) -> PackageEntry {
        PackageEntry {
            id: self.id.into(),
            version: "1.0.0".into(),
            side: self.side,
            dir: self.id.into(),
            role: None,
        }
    }
}

fn load(specs: &[Spec]) -> (tempfile::TempDir, Result<Catalog, Vec<Diagnostic>>) {
    let root = tempfile::tempdir().unwrap();
    for s in specs {
        s.write(root.path());
    }
    let set = PackageSet {
        schema_version: 1,
        packages: specs.iter().map(Spec::entry).collect(),
    };
    let catalog = Catalog::load(root.path(), &set, true);
    (root, catalog)
}
fn codes(problems: &[Diagnostic]) -> Vec<String> {
    problems.iter().map(|d| d.code.clone()).collect()
}
fn load_err(specs: &[Spec]) -> Vec<String> {
    match load(specs).1 {
        Ok(_) => Vec::new(),
        Err(problems) => codes(&problems),
    }
}

/// Compile one server package whose script is `script`, with the given
/// behaviour JSON (script path filled in).
fn runtime(script: &str, commands: serde_json::Value) -> (Catalog, Runtime) {
    let spec = Spec::server("probe", vec!["world.edit", "damage", "entity", "chat"]).behaviour(
        json!({ "schema_version": 1, "script": "main.rhai", "commands": commands,
                "state": { "global": { "g": { "default": 0 } },
                           "player": { "p": { "default": 0 } } } }),
        script,
    );
    let (_root, catalog) = load(&[spec]);
    let catalog = catalog.unwrap_or_else(|e| panic!("{e:#?}"));
    let runtime = Runtime::compile(&catalog).unwrap_or_else(|e| panic!("{e:#?}"));
    (catalog, runtime)
}
fn player(id: u64) -> PlayerView {
    PlayerView {
        id,
        key: PlayerKey::session(id),
        name: format!("P{id}"),
        position: [0.0; 3],
        alive: true,
        admin: false,
        ..Default::default()
    }
}
fn call(function: &str, budget: Budget) -> Call<'_> {
    Call {
        function,
        args: Vec::new(),
        budget,
        snapshot: Arc::new(Snapshot {
            players: vec![player(1), player(2)],
            ..Default::default()
        }),
        caller: Some(1),
        aim: None,
        entity: None,
        state: Namespace::default(),
        entity_vars: Default::default(),
        world: None,
    }
}

#[test]
fn actor_relationships_distinguish_body_mounts_from_vehicle_seats() {
    let (_, rt) = runtime(
        "fn relationships() { [player(1).mount, player(1).model, player(2).mount == (), player(2).riding, player(3).model, player(3).bot_kind, player(1).bot_kind] }",
        json!([]),
    );
    let mut rider = player(1);
    rider.mount = Some(3);
    rider.model = "test:asset/body.dts".into();
    let mut driver = player(2);
    driver.riding = Some((9, 0));
    let mut bot = player(3);
    bot.bot = true;
    bot.model = "test:asset/animal.dts".into();
    bot.bot_kind = "other:bot/brain".into();
    let mut request = call("relationships", Budget::Command);
    request.snapshot = Arc::new(Snapshot {
        players: vec![rider, driver],
        bots: vec![bot],
        ..Default::default()
    });
    let values = rt
        .call("probe", request)
        .unwrap()
        .returned
        .into_array()
        .unwrap();
    assert_eq!(values[0].clone().as_int().unwrap(), 3);
    assert_eq!(
        values[1].clone().into_string().unwrap(),
        "test:asset/body.dts"
    );
    assert!(values[2].clone().as_bool().unwrap());
    assert_eq!(values[3].clone().as_int().unwrap(), 9);
    assert_eq!(
        values[4].clone().into_string().unwrap(),
        "test:asset/animal.dts"
    );
    assert_eq!(values[5].clone().into_string().unwrap(), "other:bot/brain");
    assert_eq!(values[6].clone().into_string().unwrap(), "");
}
/// Run `function` from `script` and time it.
fn run(script: &str, function: &str, budget: Budget) -> (Result<Dynamic, Diagnostic>, Duration) {
    let (_, rt) = runtime(script, json!([]));
    let start = Instant::now();
    let result = rt.call("probe", call(function, budget)).map(|o| o.returned);
    (result, start.elapsed())
}
/// Generous wall-clock limit for one cut-off call, debug-build tolerant.
const CALL_LIMIT: Duration = Duration::from_secs(10);

// ------------------------------------------------- 1. script resource limits

/// An unbounded loop in a command is cut off by the operation budget with the
/// named `script.budget` error, in bounded time.
#[test]
fn unbounded_loop_is_cut_off_with_a_budget_error() {
    for budget in [Budget::Command, Budget::Think, Budget::Tick] {
        let (result, took) = run("fn f() { loop { } }", "f", budget);
        let e = result.unwrap_err();
        assert_eq!(e.code, "script.budget", "{e:?}");
        assert!(took < CALL_LIMIT, "{budget:?} took {took:?}");
    }
    // `while true` and a huge range behave the same.
    let (result, _) = run(
        "fn f() { let n = 0; for i in 0..9223372036854775807 { n += 1; } n }",
        "f",
        Budget::Command,
    );
    assert_eq!(result.unwrap_err().code, "script.budget");
}

/// Unbounded and mutual recursion stop at the call-depth limit with
/// `script.limit` instead of overflowing the native (2 MiB test-thread) stack.
#[test]
fn deep_recursion_stops_at_the_call_depth_limit() {
    let (result, _) = run("fn f() { g(1) } fn g(n) { g(n + 1) }", "f", Budget::Command);
    assert_eq!(result.unwrap_err().code, "script.limit");
    let (result, _) = run(
        "fn f() { a(0) } fn a(n) { b(n + 1) } fn b(n) { a(n + 1) }",
        "f",
        Budget::Command,
    );
    assert_eq!(result.unwrap_err().code, "script.limit");
    // Recursion with big locals at every level: still a named error.
    let (result, _) = run(
        "fn f() { g(0) } fn g(n) { let a = []; a.pad(1000, n); let s = \"x\"; s.pad(4000, 'y'); g(n + 1) + a.len() + s.len() }",
        "f",
        Budget::Command,
    );
    assert_eq!(result.unwrap_err().code, "script.limit");
}

/// Doubling a string, growing an array or a map without bound in one call
/// ends with `script.limit` (data too large), not an out-of-memory abort.
#[test]
fn oversized_strings_arrays_and_maps_are_refused() {
    for (what, script) in [
        ("string", "fn f() { let s = \"x\"; loop { s += s; } }"),
        ("array", "fn f() { let a = []; loop { a.push(1); } }"),
        ("array pad", "fn f() { let a = []; a.pad(10000000, 0); a }"),
        (
            "map",
            "fn f() { let m = #{}; let i = 0; loop { m[`k${i}`] = i; i += 1; } }",
        ),
        (
            "string pad",
            "fn f() { let s = \"\"; s.pad(1000000, 'x'); s }",
        ),
    ] {
        let (result, took) = run(script, "f", Budget::Command);
        let e = result.expect_err(what);
        // Either named cut-off is safe: whichever limit the call reaches first.
        assert!(
            matches!(e.code.as_str(), "script.limit" | "script.budget"),
            "{what}: {e:?}"
        );
        assert!(took < CALL_LIMIT, "{what} took {took:?}");
    }
}

/// Nested containers: 64 arrays of 60 000 elements each, or 1000 maps of
/// 1000 entries each, are refused as one oversized value (the limits are on
/// the whole value, not each container).
#[test]
fn nested_containers_count_toward_one_limit() {
    let (result, _) = run(
        "fn f() { let outer = []; for i in 0..64 { let a = []; a.pad(60000, i); outer.push(a); } outer.len() }",
        "f",
        Budget::Generate,
    );
    assert_eq!(result.unwrap_err().code, "script.limit");
}

/// A map's keys are not text it holds, and `for key in map` walks them a
/// key at a time: a keyed set far over the text limit (here 200 keys of 60
/// bytes, 12 KB) is read whole, where `keys()` gathers them into one array
/// the limit refuses. Keyed sets the host hands scripts (a settings
/// event's `keys`) travel this way.
#[test]
fn a_map_is_walked_a_key_at_a_time_past_the_text_limit() {
    let build = "let m = #{}; for i in 0..200 { let k = \"\"; k.pad(56, 'k'); m[`${k}${i + 1000}`] = true; }";
    let (result, _) = run(
        &format!(
            "fn f() {{ {build} let n = 0; for key in m {{ if key.len() == 60 && m[key] {{ n += 1; }} }} n }}"
        ),
        "f",
        Budget::Command,
    );
    assert_eq!(result.unwrap().as_int().unwrap(), 200);
    let (result, _) = run(
        &format!("fn f() {{ {build} m.keys().len() }}"),
        "f",
        Budget::Command,
    );
    assert_eq!(result.unwrap_err().code, "script.limit");
}

/// `count` players and 16 bots, each with a full name and five long tool
/// ids: far more, all together, than one script value may hold.
fn crowd(count: u64) -> Snapshot {
    let busy = |id: u64, bot: bool| {
        let mut p = player(id);
        p.name = format!("Bot Willetsworthi{id:06}");
        p.bot = bot;
        p.tools = (0..5)
            .map(|i| format!("some_weapon_add_on:weapon/a_long_item_name_{i}"))
            .collect();
        p
    };
    Snapshot {
        players: (1..=count).map(|id| busy(id, false)).collect(),
        bots: (0..16).map(|i| busy(100_000 + i, true)).collect(),
        // As many bot kinds as a server takes, with long ids.
        bot_kinds: (0..64)
            .map(|i| BotKindView {
                id: format!("some.bot.add.on.with.a.long.identifying.name.number.{i:03}"),
                name: format!("Bot Kind Number {i}"),
                first_names: vec!["Alex".into()],
            })
            .collect(),
        ..Default::default()
    }
}

/// What the host lists (players, bots, bricks...) are views: a list of
/// them, or a script's own array gathering them, never meets a script
/// value's limits however many there are, and they still read like maps.
/// Before views, 64 players and 16 bots with their tools were refused as
/// one value too large (`script.limit`).
#[test]
fn host_lists_of_any_size_never_meet_a_scripts_limits() {
    let (_, rt) = runtime(
        "fn f() {\n\
             let all = players();\n\
             for b in bots() { all.push(b); }\n\
             let named = 0;\n\
             for p in all { if p.name.len() == 23 && \"tools\" in p && p.tools.len() == 5 && p[\"alive\"] { named += 1; } }\n\
             let copy = all[0]; copy.note = 1;\n\
             [all.len(), named, type_of(all[0]), player(1) == all[0], all[0] == all[1], all[0].missing == (), copy.note, \"note\" in all[0], player(1), bot_kinds().len()]\n\
         }",
        json!([]),
    );
    let mut request = call("f", Budget::Command);
    request.snapshot = Arc::new(crowd(64));
    let out = rt
        .call("probe", request)
        .unwrap_or_else(|e| panic!("{e:?}"))
        .returned
        .into_array()
        .unwrap();
    assert_eq!(out[0].as_int().unwrap(), 80);
    assert_eq!(out[1].as_int().unwrap(), 80);
    assert_eq!(out[2].clone().into_string().unwrap(), "map");
    assert!(
        out[3].as_bool().unwrap(),
        "the same player is the same view"
    );
    assert!(!out[4].as_bool().unwrap());
    assert!(out[5].as_bool().unwrap(), "a missing field is ()");
    assert_eq!(out[6].as_int().unwrap(), 1, "a copy takes a field");
    assert!(!out[7].as_bool().unwrap(), "the original keeps its own");
    // What leaves the script is a plain map.
    assert!(out[8].is_map(), "{}", out[8].type_name());
    assert_eq!(out[9].as_int().unwrap(), 64);
}

/// Views keep a call's memory bounded: it makes at most so many, and
/// writes at most so much into them.
#[test]
fn views_a_call_makes_and_writes_are_bounded() {
    let (_, rt) = runtime("fn f() { players().len() }", json!([]));
    let mut request = call("f", Budget::Command);
    request.snapshot = Arc::new(crowd(20_000));
    let e = rt.call("probe", request).unwrap_err();
    assert!(e.message.contains("reads at most"), "{e:?}");
    let (result, took) = run(
        "fn f() { let s = \"\"; s.pad(4000, 'x'); let keep = []; for i in 0..1000 { let p = player(1); p.note = s; keep.push(p); } keep.len() }",
        "f",
        Budget::Command,
    );
    let e = result.unwrap_err();
    assert!(e.message.contains("changes at most"), "{e:?}");
    assert!(took < CALL_LIMIT, "{took:?}");
}

/// A script error names the functions it came out of and its line, not
/// only the hook it was thrown under.
#[test]
fn a_script_error_names_the_functions_it_came_out_of() {
    let (result, _) = run(
        "fn f() { outer() }\nfn outer() { inner() }\nfn inner() {\n    throw \"broken\";\n}",
        "f",
        Budget::Command,
    );
    let e = result.unwrap_err();
    assert_eq!(e.code, "script.error");
    assert!(e.message.starts_with("f → outer → inner: "), "{e:?}");
    assert!(
        e.message.contains("broken") && e.message.contains("line 4"),
        "{e:?}"
    );
}

/// Many distinct strings, each under the 4 KiB string limit, held in one
/// array: the call's live memory must stay bounded. Rhai sums string
/// lengths across a container against the 4 KiB string limit, so 60 000
/// distinct 4 KiB strings (~240 MiB) are refused with `script.limit`.
#[test]
fn many_large_strings_in_one_array_are_bounded() {
    let (result, took) = run(
        "fn f() { let s = \"\"; s.pad(4000, 'x'); let a = []; for i in 0..60000 { a.push(s + i); } a.len() }",
        "f",
        Budget::Generate,
    );
    // 60 000 strings of 4 000+ bytes: 240 MB of live data in one call.
    match result {
        Err(e) => assert_eq!(e.code, "script.limit"),
        Ok(n) => panic!(
            "a single call held {} strings of ~4 KB (~{} MiB) in {took:?}",
            n.as_int().unwrap(),
            n.as_int().unwrap() * 4000 / (1024 * 1024)
        ),
    }
}

/// The sandbox has no `eval`, no modules, no file or clock access; asking
/// for them is a compile or runtime error, never a capability.
#[test]
fn sandbox_denies_eval_modules_and_io() {
    for (what, script) in [
        ("eval", "fn f() { eval(\"1\") }"),
        ("import", "fn f() { import \"x\" as y; }"),
        ("timestamp", "fn f() { timestamp() }"),
        ("open", "fn f() { open_file(\"/etc/hostname\") }"),
        ("print to stdout", "fn f() { print_to_stdout(1) }"),
    ] {
        let spec = Spec::server("probe", vec![]).behaviour(
            json!({ "schema_version": 1, "script": "main.rhai" }),
            script,
        );
        let (_root, catalog) = load(&[spec]);
        let catalog = catalog.unwrap();
        match Runtime::compile(&catalog) {
            Err(problems) => assert!(!problems.is_empty(), "{what}"),
            Ok(rt) => {
                let e = rt.call("probe", call("f", Budget::Command)).unwrap_err();
                assert_eq!(e.code, "script.error", "{what}: {e:?}");
            }
        }
    }
}

/// A call may queue at most 1024 operations; the 1025th fails the whole call
/// (nothing is applied), and printed output is capped at 32 short lines.
#[test]
fn operations_and_output_per_call_are_capped() {
    let (result, _) = run(
        "fn f() { for i in 0..2000 { broadcast(\"hi\"); } }",
        "f",
        Budget::Command,
    );
    let e = result.unwrap_err();
    assert_eq!(e.code, "script.error");
    assert!(e.message.contains("1024"), "{e:?}");
    let (_, rt) = runtime(
        "fn f() { let s = \"\"; s.pad(4000, 'x'); for i in 0..1000 { print(s); } }",
        json!([]),
    );
    let out = rt.call("probe", call("f", Budget::Command)).unwrap();
    assert!(out.output.len() <= 32);
    assert!(out.output.iter().all(|l| l.chars().count() <= 256));
}

/// A deeply nested expression (10 000 parentheses) is a compile error, not a
/// parser stack overflow.
#[test]
fn deeply_nested_source_is_a_compile_error() {
    let expr = format!("{}1{}", "(".repeat(10_000), ")".repeat(10_000));
    let spec = Spec::server("probe", vec![]).behaviour(
        json!({ "schema_version": 1, "script": "main.rhai" }),
        &format!("fn f() {{ {expr} }}"),
    );
    let (_root, catalog) = load(&[spec]);
    let problems = Runtime::compile(&catalog.unwrap()).err().expect("refused");
    assert_eq!(codes(&problems), ["script.syntax"]);
}

/// Top-level statements (code that would run at load) are refused.
#[test]
fn top_level_code_is_refused() {
    let spec = Spec::server("probe", vec![]).behaviour(
        json!({ "schema_version": 1, "script": "main.rhai" }),
        "let x = 1; loop { } fn f() { }",
    );
    let (_root, catalog) = load(&[spec]);
    let problems = Runtime::compile(&catalog.unwrap()).err().expect("refused");
    assert!(codes(&problems).contains(&"script.top_level".to_string()));
}

// ---------------------------------------------------------- 2. state stores

/// State values are capped per value (4 KiB, depth 4, finite numbers), and a
/// call that writes a bad value fails as a whole.
#[test]
fn state_values_are_bounded_per_value() {
    assert!(check_value(&json!("x".repeat(5000))).is_err());
    assert!(check_value(&json!([[[[[1]]]]])).is_err());
    assert!(check_value(&json!([[[[1]]]])).is_ok());
    let (_, rt) = runtime(
        "fn f() { let s = \"\"; s.pad(4090, 'x'); set(\"g\", [s, s]); }",
        json!([]),
    );
    let e = rt.call("probe", call("f", Budget::Command)).unwrap_err();
    assert!(
        matches!(e.code.as_str(), "script.error" | "script.limit"),
        "{e:?}"
    );
    // add_player cannot overflow into a non-finite or wrapped number.
    let (_, rt) = runtime(
        "fn f() { add_player(1, \"p\", 9223372036854775807); add_player(1, \"p\", 1); }",
        json!([]),
    );
    assert!(rt.call("probe", call("f", Budget::Command)).is_err());
}

/// A script can write per-player state only for players in the snapshot; an
/// unknown or negative id is an error, so it cannot mint entries for
/// arbitrary keys.
#[test]
fn player_state_is_only_for_connected_players() {
    for script in [
        "fn f() { set_player(99, \"p\", 1); }",
        "fn f() { set_player(-1, \"p\", 1); }",
        "fn f() { set_player(\"principal:00\", \"p\", 1); }",
    ] {
        let (_, rt) = runtime(script, json!([]));
        assert!(
            rt.call("probe", call("f", Budget::Command)).is_err(),
            "{script}"
        );
    }
}

/// State admitted up to the engine's state budget still saves: the budget
/// (`MAX_STATE_BYTES`, counted by `stored_size` at every commit) is derived
/// from the store file's limit (finding H2-F1: 70 players at the per-value
/// and key-count limits made ~70 MiB of state, which could not be saved).
#[test]
fn grown_state_still_saves() {
    let value = json!("x".repeat(4000));
    check_value(&value).unwrap();
    let mut store = Store::default();
    let mut values = BTreeMap::new();
    for k in 0..15 {
        values.insert(format!("k{k}"), value.clone());
    }
    let per_player = state::stored_size(&values);
    assert!(per_player <= state::MAX_PLAYER_STATE_BYTES);
    let players = (state::MAX_STATE_BYTES - 1024) / (per_player + 80);
    for p in 0..players as u32 {
        let mut key = [0u8; 32];
        key[..4].copy_from_slice(&p.to_le_bytes());
        store
            .namespace_mut("probe")
            .players
            .insert(PlayerKey::principal(&key), values.clone());
    }
    assert!(store.stored_size() <= state::MAX_STATE_BYTES);
    let encoded = store.encode();
    assert!(
        encoded.is_ok(),
        "state within the admission budget cannot be saved: {:#}",
        encoded.unwrap_err()
    );
}

/// Store files are validated on load: a value past the limits or a wrong
/// schema is refused rather than handed to scripts.
#[test]
fn damaged_store_files_are_refused() {
    let mut store = Store::default();
    store
        .namespace_mut("probe")
        .global
        .insert("g".into(), json!([[[[[[1]]]]]]));
    let bytes = serde_json::to_vec(&json!({ "schema_version": 1, "store": store })).unwrap();
    assert!(Store::decode(&bytes).is_err());
    assert!(Store::decode(b"{\"schema_version\":2,\"store\":{\"namespaces\":{}}}").is_err());
    assert!(Store::decode(b"not json").is_err());
}

// ------------------------------------------------------------ 4. capabilities

/// Every operation a script can request is refused without its capability,
/// with the `op.capability` code, and allowed with it.
#[test]
fn every_operation_needs_its_declared_capability() {
    let ops = [
        Op::RemoveBrick(ops::RemoveBrick { brick: 1 }),
        Op::Explode(ops::Explode {
            position: [0.0; 3],
            radius: 4.0,
            damage: 10.0,
            brick_radius: 2.0,
            explosion: None,
            kill_radius: 0.0,
            cone: None,
        }),
        Op::Damage(ops::Damage {
            target: ObjectRef::Player(1),
            amount: 5.0,
            by: Some(2),
            damage_type: None,
            knock: None,
        }),
        Op::Damage(ops::Damage {
            target: ObjectRef::Vehicle(3),
            amount: 5.0,
            by: None,
            damage_type: Some("gunDirect".into()),
            knock: None,
        }),
        Op::Beam(ops::Beam {
            from: [0.0; 3],
            to: [0.0, 0.0, 100.0],
            color: [1.0; 4],
            width: 0.1,
            seconds: 0.2,
            muzzle: Some(1),
        }),
        Op::PlayThread(ops::PlayThread {
            player: 1,
            thread: 3,
            sequence: "activate2".into(),
            after: 0.0,
        }),
        Op::PlayThread(ops::PlayThread {
            player: 1,
            thread: 0,
            sequence: "plant".into(),
            after: 0.05,
        }),
        Op::SetFov(ops::SetFov {
            player: 1,
            fov: Some(30.0),
        }),
        Op::SetFov(ops::SetFov {
            player: 1,
            fov: None,
        }),
        Op::SetSpeedScale(ops::SetSpeedScale {
            player: 1,
            scale: 0.0,
        }),
        Op::SetSpeedScale(ops::SetSpeedScale {
            player: 1,
            scale: 4.0,
        }),
        Op::GiveAmmo(ops::GiveAmmo {
            player: 1,
            ammo: "9mm".into(),
            rounds: 30,
        }),
        Op::SetReserve(ops::SetReserve {
            player: 1,
            ammo: "9mm".into(),
            rounds: None,
        }),
        Op::SetRounds(ops::SetRounds {
            player: 1,
            item: "probe:weapon/rifle".into(),
            rounds: 5,
        }),
        Op::Reload(ops::Reload { player: 1 }),
        Op::Explode(ops::Explode {
            position: [0.0; 3],
            radius: 4.0,
            damage: 10.0,
            brick_radius: 0.0,
            explosion: Some("rocketExplosion".into()),
            kill_radius: 0.0,
            cone: None,
        }),
        Op::SetImageAmmo(ops::SetImageAmmo {
            player: 1,
            ammo: false,
        }),
        Op::SetAimScale(ops::SetAimScale {
            player: 1,
            scale: 0.5,
        }),
        Op::KickView(ops::KickView {
            player: 1,
            pitch: 0.8,
            yaw: 0.5,
        }),
        Op::SetImageLoaded(ops::SetImageLoaded {
            player: 1,
            loaded: false,
        }),
        Op::MountImage(ops::MountImage {
            player: 1,
            image: Some("probe:image/scope".into()),
        }),
        Op::MountImage(ops::MountImage {
            player: 1,
            image: None,
        }),
        Op::Teleport(ops::Teleport {
            player: 1,
            position: [1.0, 2.0, 3.0],
            yaw: None,
        }),
        Op::Respawn(ops::Respawn { player: 1 }),
        Op::RemoveBody(ops::RemoveBody { player: 1 }),
        Op::SpawnEntity(ops::SpawnEntity {
            kind: "probe:entity/x".into(),
            position: [0.0; 3],
            vars: Default::default(),
        }),
        Op::RemoveEntity(ops::RemoveEntity { entity: 1 }),
        Op::Steer(ops::Steer {
            entity: 1,
            direction: [1.0, 0.0],
            jump: false,
        }),
        Op::Label(ops::Label {
            entity: 1,
            label: "a".into(),
        }),
        Op::Tell(ops::Tell {
            player: 1,
            text: "hi".into(),
        }),
        Op::Broadcast(ops::Broadcast { text: "hi".into() }),
        Op::Log(ops::Log {
            name: "probe".into(),
            text: "hi".into(),
        }),
        Op::Warn(ops::Warn {
            name: "probe".into(),
            text: "hi".into(),
        }),
        Op::Fire(ops::Fire {
            projectile: "probe:projectile/x".into(),
            position: [0.0; 3],
            velocity: [0.0, 0.0, 90.0],
            by: None,
            age: 0,
        }),
    ];
    for op in &ops {
        let needed = op.capability();
        assert!(CAPABILITIES.contains(&needed));
        let others: Vec<String> = CAPABILITIES
            .iter()
            .filter(|c| **c != needed)
            .map(|c| c.to_string())
            .collect();
        assert_eq!(
            authorize("probe", &others, op).unwrap_err().code,
            "op.capability",
            "{op:?}"
        );
        assert!(
            authorize("probe", &[needed.to_string()], op).is_ok(),
            "{op:?}"
        );
    }
    // Spawning another package's kind, or an unprefixed look-alike, is refused.
    for kind in ["other:entity/x", "probe-evil:entity/x", "probex:entity/x"] {
        let op = Op::SpawnEntity(ops::SpawnEntity {
            kind: kind.into(),
            position: [0.0; 3],
            vars: Default::default(),
        });
        assert_eq!(
            authorize("probe", &["entity".into()], &op)
                .unwrap_err()
                .code,
            "op.foreign_entity",
            "{kind}"
        );
    }
}

/// Extreme parameters are refused by the shape check before any capability
/// or engine work: NaN/inf/huge positions, radii, damage and oversize text.
#[test]
fn a_large_view_kick_is_admitted_without_removing_angular_bounds() {
    let mut shake = ops::ViewShake {
        player: 7,
        direction: 2.6769485,
        min: 0.049586467,
        max: 1.0562757,
        rate: 5.874804,
    };
    let allowed = |shake: &ops::ViewShake| {
        authorize("probe", &["player".into()], &Op::ViewShake(shake.clone()))
    };
    assert!(allowed(&shake).is_ok(), "a finite kick above one radian");
    shake.max = std::f32::consts::FRAC_PI_2;
    assert!(allowed(&shake).is_ok(), "quarter-turn peak");
    for peak in [
        -0.01,
        std::f32::consts::FRAC_PI_2 + 0.001,
        f32::INFINITY,
        f32::NAN,
    ] {
        shake.max = peak;
        assert_eq!(allowed(&shake).unwrap_err().code, "op.bounds");
    }
}

#[test]
fn extreme_operation_parameters_are_refused() {
    let all: Vec<String> = CAPABILITIES.iter().map(|c| c.to_string()).collect();
    let explode = |p: [f32; 3], r: f32, d: f32, b: f32| {
        Op::Explode(ops::Explode {
            position: p,
            radius: r,
            damage: d,
            brick_radius: b,
            explosion: None,
            kill_radius: 0.0,
            cone: None,
        })
    };
    let bad = [
        explode([f32::NAN, 0.0, 0.0], 1.0, 1.0, 1.0),
        explode([0.0; 3], f32::INFINITY, 1.0, 1.0),
        explode([0.0; 3], 1e9, 1.0, 1.0),
        explode([0.0; 3], 1.0, 1e9, 1.0),
        explode([0.0; 3], 1.0, f32::NAN, 1.0),
        explode([0.0; 3], 1.0, 1.0, 1e9),
        explode([0.0; 3], -1.0, 1.0, 1.0),
        explode([2e6, 0.0, 0.0], 1.0, 1.0, 1.0),
        Op::Damage(ops::Damage {
            target: ObjectRef::Player(1),
            amount: f32::NAN,
            by: None,
            damage_type: None,
            knock: None,
        }),
        Op::Damage(ops::Damage {
            target: ObjectRef::Entity(1),
            amount: -5.0,
            by: None,
            damage_type: None,
            knock: None,
        }),
        Op::Damage(ops::Damage {
            target: ObjectRef::Player(1),
            amount: 5.0,
            by: None,
            damage_type: Some("bad\ntype".into()),
            knock: None,
        }),
        Op::Beam(ops::Beam {
            from: [0.0; 3],
            to: [0.0, 0.0, 5000.0],
            color: [1.0; 4],
            width: 0.1,
            seconds: 0.2,
            muzzle: None,
        }),
        Op::Beam(ops::Beam {
            from: [0.0; 3],
            to: [0.0, 0.0, 10.0],
            color: [2.0, 1.0, 1.0, 1.0],
            width: 0.1,
            seconds: 0.2,
            muzzle: None,
        }),
        Op::Beam(ops::Beam {
            from: [0.0; 3],
            to: [0.0, 0.0, 10.0],
            color: [1.0; 4],
            width: 0.0,
            seconds: 0.2,
            muzzle: None,
        }),
        Op::Beam(ops::Beam {
            from: [0.0; 3],
            to: [0.0, 0.0, 10.0],
            color: [1.0; 4],
            width: 0.1,
            seconds: 60.0,
            muzzle: None,
        }),
        Op::PlayThread(ops::PlayThread {
            player: 1,
            thread: 4,
            sequence: "activate".into(),
            after: 0.0,
        }),
        Op::PlayThread(ops::PlayThread {
            player: 1,
            thread: 3,
            sequence: "no spaces".into(),
            after: 0.0,
        }),
        Op::PlayThread(ops::PlayThread {
            player: 1,
            thread: 3,
            sequence: "activate".into(),
            after: 61.0,
        }),
        Op::PlayThread(ops::PlayThread {
            player: 1,
            thread: 3,
            sequence: "activate".into(),
            after: f32::NAN,
        }),
        Op::SetFov(ops::SetFov {
            player: 1,
            fov: Some(1.0),
        }),
        Op::SetFov(ops::SetFov {
            player: 1,
            fov: Some(f32::NAN),
        }),
        Op::SetSpeedScale(ops::SetSpeedScale {
            player: 1,
            scale: 4.5,
        }),
        Op::SetSpeedScale(ops::SetSpeedScale {
            player: 1,
            scale: f32::NAN,
        }),
        Op::SetSpeedScale(ops::SetSpeedScale {
            player: 1,
            scale: -0.1,
        }),
        Op::GiveAmmo(ops::GiveAmmo {
            player: 1,
            ammo: "9mm".into(),
            rounds: 0,
        }),
        Op::GiveAmmo(ops::GiveAmmo {
            player: 1,
            ammo: "nine mm".into(),
            rounds: 1,
        }),
        Op::SetReserve(ops::SetReserve {
            player: 1,
            ammo: "9mm".into(),
            rounds: Some(100_001),
        }),
        Op::SetRounds(ops::SetRounds {
            player: 1,
            item: "not an item".into(),
            rounds: 1,
        }),
        Op::Explode(ops::Explode {
            position: [0.0; 3],
            radius: 4.0,
            damage: 10.0,
            brick_radius: 0.0,
            explosion: Some("no spaces".into()),
            kill_radius: 0.0,
            cone: None,
        }),
        Op::MountImage(ops::MountImage {
            player: 1,
            image: Some("probe:weapon/rifle".into()),
        }),
        Op::Teleport(ops::Teleport {
            player: 1,
            position: [f32::NAN, 0.0, 0.0],
            yaw: None,
        }),
        Op::Fire(ops::Fire {
            projectile: "probe:projectile/x".into(),
            position: [0.0; 3],
            velocity: [0.0, 0.0, 1e5],
            by: None,
            age: 0,
        }),
        Op::Fire(ops::Fire {
            projectile: "not a projectile".into(),
            position: [0.0; 3],
            velocity: [0.0; 3],
            by: None,
            age: 0,
        }),
        Op::Teleport(ops::Teleport {
            player: 1,
            position: [0.0, 2e6, 0.0],
            yaw: None,
        }),
        Op::SpawnEntity(ops::SpawnEntity {
            kind: "probe:entity/x".into(),
            position: [0.0, f32::INFINITY, 0.0],
            vars: Default::default(),
        }),
        Op::SpawnEntity(ops::SpawnEntity {
            kind: format!("probe:entity/{}", "x".repeat(200)),
            position: [0.0; 3],
            vars: Default::default(),
        }),
        Op::Steer(ops::Steer {
            entity: 1,
            direction: [f32::NAN, 0.0],
            jump: false,
        }),
        Op::Steer(ops::Steer {
            entity: 1,
            direction: [1e30, 0.0],
            jump: false,
        }),
        Op::Label(ops::Label {
            entity: 1,
            label: "x".repeat(33),
        }),
        Op::Label(ops::Label {
            entity: 1,
            label: "a\nb".into(),
        }),
        Op::Tell(ops::Tell {
            player: 1,
            text: "x".repeat(257),
        }),
        Op::Broadcast(ops::Broadcast { text: "  ".into() }),
        Op::Broadcast(ops::Broadcast {
            text: "a\u{7}b".into(),
        }),
    ];
    assert!(
        bad.iter()
            .any(|op| matches!(op, Op::Teleport(ops::Teleport { .. })))
    );
    for op in &bad {
        assert_eq!(
            authorize("probe", &all, op).unwrap_err().code,
            "op.bounds",
            "{op:?}"
        );
    }
    // Scripts cannot even produce non-finite numbers for an operation.
    let (result, _) = run(
        "fn f() { explode(1.0/0.0, 0.0, 0.0, 1.0, 1.0, 1.0); }",
        "f",
        Budget::Command,
    );
    assert!(result.is_err());
}

/// Entity variables of entities the package does not own cannot be written
/// (the runtime only hands a call its own package's entities).
#[test]
fn entity_vars_of_foreign_entities_cannot_be_written() {
    let (_, rt) = runtime("fn f() { entity_set(42, \"x\", 1); }", json!([]));
    let e = rt.call("probe", call("f", Budget::Think)).unwrap_err();
    assert!(e.message.contains("does not belong"), "{e:?}");
}

// -------------------------------------------------- 6. hostile package files

fn script_pkg(file: &str) -> Spec {
    Spec::server("probe", vec![])
        .provide(
            "behaviour",
            "main",
            "behaviour.json",
            serde_json::to_vec(&json!({ "schema_version": 1, "script": file })).unwrap(),
        )
        .provide("script", "main", file, "fn f() { }")
}

/// `..` and absolute provide paths are refused with `package.file.path`.
#[test]
fn traversal_and_absolute_paths_are_refused() {
    for file in [
        "../outside.rhai",
        "a/../../outside.rhai",
        "/etc/hostname",
        "a\\b.rhai",
        "",
    ] {
        let problems = load_err(&[script_pkg(file)]);
        assert!(
            problems.contains(&"package.file.path".to_string()),
            "{file:?}: {problems:?}"
        );
    }
}

/// A provided file that is a symlink pointing outside the package directory
/// must be refused: packages read only their own files. On Linux the loader
/// follows the link and reads the outside file as the package's script.
#[cfg(unix)]
#[test]
fn symlinked_files_cannot_escape_the_package() {
    let root = tempfile::tempdir().unwrap();
    let secret = root.path().join("secret.rhai");
    std::fs::write(&secret, "fn f() { \"outside the package\" }").unwrap();
    let spec = Spec::server("probe", vec![])
        .provide(
            "behaviour",
            "main",
            "behaviour.json",
            serde_json::to_vec(&json!({ "schema_version": 1, "script": "main.rhai" })).unwrap(),
        )
        // Written by us below as a symlink, not by `write`.
        .provide("script", "main", "main.rhai", Vec::new());
    std::fs::create_dir_all(root.path().join("probe")).unwrap();
    std::os::unix::fs::symlink(&secret, root.path().join("probe/main.rhai")).unwrap();
    spec.write(root.path());
    let set = PackageSet {
        schema_version: 1,
        packages: vec![spec.entry()],
    };
    match Catalog::load(root.path(), &set, true) {
        Err(problems) => assert!(!problems.is_empty()),
        Ok(catalog) => panic!(
            "loaded a script from outside the package: {:?}",
            catalog.packages["probe"].script_source()
        ),
    }
}

/// Scripts over 256 KiB are refused with `package.file.too_large`.
#[test]
fn huge_script_files_are_refused() {
    let big = format!("fn f() {{ }}\n//{}", "x".repeat(300 * 1024));
    let spec = Spec::server("probe", vec![])
        .provide(
            "behaviour",
            "main",
            "behaviour.json",
            serde_json::to_vec(&json!({ "schema_version": 1, "script": "main.rhai" })).unwrap(),
        )
        .provide("script", "main", "main.rhai", big);
    let problems = load_err(&[spec]);
    assert!(
        problems.contains(&"package.file.too_large".to_string()),
        "{problems:?}"
    );
}

fn modular_pkg(main: &str, parts: &[(&str, String)]) -> Spec {
    let modules: Vec<&str> = parts.iter().map(|(file, _)| *file).collect();
    let mut spec = Spec::server("probe", vec![])
        .provide(
            "behaviour",
            "main",
            "behaviour.json",
            serde_json::to_vec(
                &json!({ "schema_version": 1, "script": "main.rhai", "modules": modules }),
            )
            .unwrap(),
        )
        .provide("script", "main", "main.rhai", main);
    for (file, text) in parts {
        spec = spec.provide("script", file, file, text.as_str());
    }
    spec
}

/// A behaviour's modules load with its main script as one script, so the
/// files call each other, and each file keeps the per-file size limit while
/// the whole is larger than one file may be.
#[test]
fn modules_load_together_and_each_keeps_the_size_limit() {
    let filler = |n: usize| format!("//{}\n", "x".repeat(n));
    let spec = modular_pkg(
        &format!("fn f() {{ g() + 1 }}\n{}", filler(200 * 1024)),
        &[(
            "more.rhai",
            format!("fn g() {{ 41 }}\n{}", filler(200 * 1024)),
        )],
    );
    let (_root, catalog) = load(&[spec]);
    let catalog = catalog.unwrap_or_else(|e| panic!("{e:#?}"));
    let rt = Runtime::compile(&catalog).unwrap_or_else(|e| panic!("{e:#?}"));
    let out = rt.call("probe", call("f", Budget::Think)).unwrap();
    assert_eq!(out.returned.as_int().unwrap(), 42);

    let big = modular_pkg(
        "fn f() { }",
        &[("more.rhai", format!("fn g() {{ }}\n{}", filler(300 * 1024)))],
    );
    let problems = load_err(&[big]);
    assert!(
        problems.contains(&"package.file.too_large".to_string()),
        "{problems:?}"
    );
}

/// The same function in two files is refused naming both, and a module the
/// manifest does not provide is refused.
#[test]
fn modules_cannot_define_a_function_twice_or_be_missing() {
    let twice = modular_pkg("fn f() { 1 }", &[("more.rhai", "fn f() { 2 }".into())]);
    let (_root, catalog) = load(&[twice]);
    let catalog = catalog.unwrap_or_else(|e| panic!("{e:#?}"));
    let problems = match Runtime::compile(&catalog) {
        Ok(_) => panic!("a function defined twice compiled"),
        Err(p) => p,
    };
    assert_eq!(codes(&problems), ["script.duplicate_function"]);
    assert!(problems[0].message.contains("main.rhai"), "{problems:?}");

    let spec = Spec::server("probe", vec![])
        .provide(
            "behaviour",
            "main",
            "behaviour.json",
            serde_json::to_vec(
                &json!({ "schema_version": 1, "script": "main.rhai", "modules": ["gone.rhai"] }),
            )
            .unwrap(),
        )
        .provide("script", "main", "main.rhai", "fn f() { }");
    assert!(load_err(&[spec]).contains(&"content.behaviour.script".to_string()));
}

/// A script at the size limit made of thousands of functions compiles in
/// bounded time or is refused (Rhai's function limit), never hangs load.
#[test]
fn script_with_many_functions_loads_in_bounded_time() {
    let mut src = String::new();
    let mut i = 0;
    while src.len() < 250 * 1024 {
        src.push_str(&format!("fn f{i}(a) {{ a + {i} }}\n"));
        i += 1;
    }
    let spec = Spec::server("probe", vec![])
        .behaviour(json!({ "schema_version": 1, "script": "main.rhai" }), &src);
    let (_root, catalog) = load(&[spec]);
    let start = Instant::now();
    let _ = Runtime::compile(&catalog.unwrap());
    assert!(start.elapsed() < CALL_LIMIT, "{:?}", start.elapsed());
}

/// Manifests naming capabilities that do not exist are refused at load with
/// `manifest.capability`, listing the known ones.
#[test]
fn unknown_capabilities_are_refused() {
    for capability in ["admin", "fs", "world.edit.all", "Damage", ""] {
        let spec = Spec::server("probe", vec![capability]);
        let problems = load_err(&[spec]);
        assert_eq!(problems, ["manifest.capability"], "{capability:?}");
    }
}

/// A capability that was renamed is refused with its new name, not taken
/// as an alias: alpha keeps no backward compatibility.
#[test]
fn renamed_capabilities_name_their_new_name() {
    let problems = match load(&[Spec::server("probe", vec!["sound"])]).1 {
        Ok(_) => panic!("`sound` must be refused"),
        Err(problems) => problems,
    };
    assert_eq!(problems.len(), 1);
    assert_eq!(problems[0].code, "manifest.capability");
    assert!(
        problems[0].message.contains("now called `effects`"),
        "{}",
        problems[0].message
    );
}

/// Content ids outside the package's namespace (claiming another package's
/// entity kind) are refused, so two packages cannot declare the same kind.
#[test]
fn packages_cannot_declare_another_packages_content() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("probe");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("package.json"),
        serde_json::to_vec(&json!({
            "schema_version": 1, "id": "probe", "version": "1.0.0", "api": 1,
            "name": "probe", "license": "CC0-1.0",
            "provides": [{ "kind": "entity", "id": "victim:entity/x", "file": "x.json" }]
        }))
        .unwrap(),
    )
    .unwrap();
    std::fs::write(dir.join("x.json"), "{}").unwrap();
    let set = PackageSet {
        schema_version: 1,
        packages: vec![Spec::server("probe", vec![]).entry()],
    };
    let problems = codes(&Catalog::load(root.path(), &set, true).unwrap_err());
    assert!(
        problems.contains(&"manifest.provide.namespace".to_string()),
        "{problems:?}"
    );
}

/// Two provides with the same content id in one package are a composition
/// conflict and must be reported at load. Today the second silently replaces
/// the first.
#[test]
fn duplicate_content_ids_are_reported() {
    let model = |c: f32| {
        serde_json::to_vec(&json!({ "schema_version": 1,
            "boxes": [{ "center": [0.0, 0.0, 0.0], "size": [1.0, 1.0, 1.0], "color": [c, c, c, 1.0] }] }))
        .unwrap()
    };
    let mut spec = Spec::server("probe", vec![])
        .provide("model", "m", "a.json", model(0.1))
        .provide("model", "m", "b.json", model(0.9));
    spec.side = Side::Client;
    let problems = load_err(&[spec]);
    assert!(
        !problems.is_empty(),
        "duplicate ids loaded without a diagnostic"
    );
}

/// Two client HUD panels binding the same key letter to different commands
/// are a composition conflict and must be reported at load.
#[test]
fn conflicting_hud_keys_are_reported() {
    let server = Spec::server("arcade", vec![]).behaviour(
        json!({ "schema_version": 1, "script": "main.rhai",
                "commands": [{ "name": "one" }, { "name": "two" }],
                "state": { "global": { "g": { "default": 0, "visible": "everyone" } } } }),
        "fn cmd_one(p) { } fn cmd_two(p) { }",
    );
    let hud = |id: &'static str, command: &str| {
        let mut s = Spec::server(id, vec![]).provide(
            "hud",
            "panel",
            "hud.json",
            serde_json::to_vec(&json!({
                "schema_version": 1, "slot": "hud.overlay", "anchor": "top_left",
                "title": "T", "background": [0.0, 0.0, 0.0, 1.0], "accent": [1.0, 1.0, 1.0, 1.0],
                "text": [1.0, 1.0, 1.0, 1.0],
                "rows": [{ "label": "G", "bind": "arcade:global/g" }],
                "keys": [{ "key": "F", "label": "Go", "package": "arcade", "command": command }]
            }))
            .unwrap(),
        );
        s.side = Side::Client;
        s
    };
    let problems = load_err(&[server, hud("hud-a", "one"), hud("hud-b", "two")]);
    assert!(
        !problems.is_empty(),
        "key F bound twice without a diagnostic"
    );
}

/// File names with `:` are refused, as package directories already are
/// (`relative_dir`): on Windows `main.rhai:x` is an alternate data stream of
/// `main.rhai`, so two provides could alias the same bytes.
#[cfg(unix)]
#[test]
fn colons_in_file_names_are_refused() {
    let problems = load_err(&[script_pkg("main.rhai:stream")]);
    assert!(
        problems.contains(&"package.file.path".to_string()),
        "{problems:?}"
    );
}

/// The weapon-era calls build the operations they name, check their
/// arguments in the script, and the world questions fail cleanly where the
/// engine offers no world (chunk generation).
#[test]
fn script_calls_build_their_operations_and_world_questions_need_a_world() {
    let (_, rt) = runtime(
        r#"fn f() {
            damage("vehicle:3", 5.0, (), "gunDirect");
            damage(2, 1.0, "player:1");
            beam([0.0, 0.0, 0.0], [1.0, 0.0, 0.0]);
            beam([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], #{ color: [0.0, 1.0, 0.0], width: 0.5, seconds: 1.0, muzzle: 1 });
            mount_image(1, ());
            set_fov(1, 40);
            set_fov(1, ());
            play_thread(1, 3, "root");
        }"#,
        json!([]),
    );
    let ops = rt.call("probe", call("f", Budget::Command)).unwrap().ops;
    assert_eq!(
        ops[..2],
        [
            Op::Damage(ops::Damage {
                target: ObjectRef::Vehicle(3),
                amount: 5.0,
                by: None,
                damage_type: Some("gunDirect".into()),
                knock: None,
            }),
            Op::Damage(ops::Damage {
                target: ObjectRef::Player(2),
                amount: 1.0,
                by: Some(1),
                damage_type: None,
                knock: None,
            }),
        ]
    );
    assert!(matches!(
        ops[2],
        Op::Beam(ops::Beam {
            width: 0.05,
            seconds: 0.1,
            muzzle: None,
            ..
        })
    ));
    assert_eq!(
        ops[3],
        Op::Beam(ops::Beam {
            from: [0.0; 3],
            to: [1.0, 0.0, 0.0],
            color: [0.0, 1.0, 0.0, 1.0],
            width: 0.5,
            seconds: 1.0,
            muzzle: Some(1),
        })
    );
    assert_eq!(
        ops[4],
        Op::MountImage(ops::MountImage {
            player: 1,
            image: None
        })
    );
    assert_eq!(
        ops[5],
        Op::SetFov(ops::SetFov {
            player: 1,
            fov: Some(40.0)
        })
    );
    assert_eq!(
        ops[6],
        Op::SetFov(ops::SetFov {
            player: 1,
            fov: None
        })
    );
    assert_eq!(
        ops[7],
        Op::PlayThread(ops::PlayThread {
            player: 1,
            thread: 3,
            sequence: "root".into(),
            after: 0.0
        })
    );
    for (script, message) in [
        (
            "fn f() { raycast([0.0, 0.0, 0.0], [0.0, 1.0, 0.0], 5.0) }",
            "cannot be asked",
        ),
        ("fn f() { can_damage(1, 2) }", "cannot be asked"),
        (
            "fn f() { raycast([0.0, 0.0, 0.0], [0.0, 0.0, 0.0], 5.0) }",
            "cannot be zero",
        ),
        (
            "fn f() { raycast([0.0, 0.0, 0.0], [0.0, 1.0, 0.0], 5000.0) }",
            "0 to 2000",
        ),
        (
            "fn f() { raycast([0.0, 0.0], [0.0, 1.0, 0.0], 5.0) }",
            "[x, y, z]",
        ),
        (
            "fn f() { beam([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], #{ colour: 1 }) }",
            "no option `colour`",
        ),
        (
            "fn f() { damage(\"vehicle:3\", 5.0, \"vehicle:4\") }",
            "expected a player",
        ),
    ] {
        let (_, rt) = runtime(script, json!([]));
        let e = rt.call("probe", call("f", Budget::Command)).unwrap_err();
        assert!(e.message.contains(message), "{script}: {}", e.message);
    }
}

/// TorqueScript's colour escapes in a rule's string literals (`\c4`, and
/// `\cr`, `\cp`, `\co`) are the colour codes prints and chat draw by, in
/// plain and interpolated strings alike; a player's name that holds `\c4`
/// stays as typed.
#[test]
fn colour_escapes_in_string_literals_become_colour_codes() {
    let script = r#"
fn colours() {
    let name = players()[0].name;
    [`\c4Dup ${1 + 2}\c6!`, "\\c3x\\cr\\cp\\co", `\c9`, `\cx stays`, name]
}
"#;
    let (_, rt) = runtime(script, json!([]));
    let mut call = call("colours", Budget::Command);
    let mut named = player(1);
    named.name = r"Bob\c4".into();
    call.snapshot = Arc::new(Snapshot {
        players: vec![named],
        ..Default::default()
    });
    let returned = rt.call("probe", call).unwrap().returned;
    let texts: Vec<String> = returned
        .into_array()
        .unwrap()
        .into_iter()
        .map(|v| v.into_string().unwrap())
        .collect();
    assert_eq!(
        texts,
        [
            "\u{E004}Dup 3\u{E006}!",
            "\u{E003}x\u{E00A}\u{E00B}\u{E00C}",
            "\u{E009}",
            r"\cx stays",
            r"Bob\c4",
        ]
    );
}

#[test]
fn entity_variable_growth_is_bounded_across_successful_callbacks() {
    let (_, rt) = runtime("fn add(key) { entity_set(42, key, 1); }", json!([]));
    let mut vars = BTreeMap::from([(42, BTreeMap::new())]);
    for n in 0..ops::MAX_SPAWN_VARS {
        let mut c = call("add", Budget::Think);
        c.args.push(Dynamic::from(format!("key_{n}")));
        c.entity_vars = Arc::new(vars);
        vars = rt.call("probe", c).unwrap().entity_vars;
    }
    let mut c = call("add", Budget::Think);
    c.args.push(Dynamic::from("another"));
    c.entity_vars = Arc::new(vars.clone());
    assert!(rt.call("probe", c).unwrap_err().message.contains("at most"));
    // Existing entries remain writable at the limit.
    let mut c = call("add", Budget::Think);
    c.args.push(Dynamic::from("key_0"));
    c.entity_vars = Arc::new(vars);
    assert_eq!(
        rt.call("probe", c).unwrap().entity_vars[&42].len(),
        ops::MAX_SPAWN_VARS
    );
}

#[test]
fn repeated_provides_cannot_amplify_one_file_into_owned_copies() {
    let spec = script_pkg("main.rhai").provide("script", "alias", "main.rhai", "fn f() { }");
    assert!(load_err(&[spec]).contains(&"package.file.duplicate".to_string()));
}

#[test]
fn data_rows_preserve_line_semantics_across_sparse_blocks() {
    use bri_package_runtime::{Package, script::World};
    let source = format!("first  \r\n\n{}\r\nlast  ", "alpha\r\nbeta  \n".repeat(100));
    let spec = Spec::server("probe", vec![])
        .provide("data", "names", "names.txt", source.as_bytes())
        .provide("data", "empty", "empty.txt", b"")
        .provide("data", "trailing", "trailing.txt", b"one\r\n\n".as_slice())
        .behaviour(json!({"schema_version":1,"script":"main.rhai"}),
            "fn read() { [data_line_count(\"names\"), data_line(\"probe:data/names\", 64), data_line(\"names\", -1) == (), data_line(\"missing\", 0) == ()] }");
    let (_root, catalog) = load(&[spec]);
    let catalog = catalog.unwrap_or_else(|e| panic!("{e:#?}"));
    let p = &catalog.packages["probe"];
    let expected: Vec<_> = source.lines().map(str::trim_end).collect();
    assert_eq!(p.data_line_count("names"), Some(expected.len()));
    assert_eq!(p.data_line_count("probe:data/names"), Some(expected.len()));
    for (i, line) in expected.iter().enumerate() {
        assert_eq!(p.data_line("names", i), Some(*line), "line {i}");
    }
    assert_eq!(p.data_line("names", expected.len()), None);
    assert_eq!(p.data_line_count("empty"), Some(0));
    assert_eq!(p.data_line("empty", 0), None);
    assert_eq!(p.data_line_count("trailing"), Some(2));
    assert_eq!(p.data_line("trailing", 1), Some(""));
    assert_eq!(p.data_line("trailing", 2), None);
    assert_eq!(p.data_line_count("missing"), None);
    struct DataWorld<'a>(&'a Package);
    impl World for DataWorld<'_> {
        fn raycast(
            &self,
            _: [f32; 3],
            _: [f32; 3],
            _: f32,
            _: Option<u64>,
        ) -> Option<bri_package_runtime::script::RayHit> {
            None
        }
        fn can_damage(&self, _: u64, _: ObjectRef) -> bool {
            false
        }
        fn brick_box(&self, _: u64) -> Option<([f32; 3], [f32; 3])> {
            None
        }
        fn voxel(&self, _: u64) -> Option<([i64; 3], String)> {
            None
        }
        fn can_place_voxel(&self, _: [i64; 3]) -> bool {
            false
        }
        fn data_line_count(&self, id: &str) -> Option<usize> {
            self.0.data_line_count(id)
        }
        fn data_line(&self, id: &str, index: usize) -> Option<String> {
            self.0.data_line(id, index).map(str::to_owned)
        }
    }
    let world = DataWorld(p);
    let mut input = call("read", Budget::Command);
    input.world = Some(&world);
    let rt = Runtime::compile(&catalog).unwrap_or_else(|e| panic!("{e:#?}"));
    let result = rt.call("probe", input).unwrap().returned;
    let values: serde_json::Value = rhai::serde::from_dynamic(&result).unwrap();
    assert_eq!(values, json!([expected.len(), expected[64], true, true]));
}

#[test]
fn signed_score_extremes_are_refused_in_rhai_and_authorization() {
    let (_, rt) = runtime(
        "fn score(v) { set_score(1, v) } fn team(v) { set_team_points(1, 1, v) }",
        json!([]),
    );
    for value in [
        i64::MIN,
        -ops::MAX_SCORE - 1,
        -ops::MAX_SCORE,
        ops::MAX_SCORE,
        ops::MAX_SCORE + 1,
        i64::MAX,
    ] {
        let ok = (-ops::MAX_SCORE..=ops::MAX_SCORE).contains(&value);
        for (name, op) in [
            (
                "score",
                Op::SetScore(ops::SetScore {
                    player: 1,
                    value,
                    add: false,
                }),
            ),
            (
                "team",
                Op::SetTeamPoints(ops::SetTeamPoints {
                    game: 1,
                    team: 1,
                    value,
                    add: false,
                }),
            ),
        ] {
            let mut input = call(name, Budget::Command);
            input.args.push(Dynamic::from_int(value));
            assert_eq!(rt.call("probe", input).is_ok(), ok, "Rhai {name} {value}");
            assert_eq!(
                authorize("probe", &["minigame".into()], &op).is_ok(),
                ok,
                "op {name} {value}"
            );
        }
    }
}

#[test]
fn voxel_coordinates_use_signed_bounds_at_authorization() {
    for value in [
        i64::MIN,
        -1_000_001,
        -1_000_000,
        0,
        1_000_000,
        1_000_001,
        i64::MAX,
    ] {
        let ok = (-1_000_000..=1_000_000).contains(&value);
        for axis in 0..3 {
            let mut position = [0; 3];
            position[axis] = value;
            let op = Op::PlaceVoxel(ops::PlaceVoxel {
                position,
                material: "probe:material/dirt".into(),
            });
            assert_eq!(ops::voxel_position_valid(position), ok);
            assert_eq!(authorize("probe", &["world.edit".into()], &op).is_ok(), ok);
        }
    }
}

#[test]
fn connection_and_body_views_never_alias_by_query_order() {
    use bri_package_runtime::script::{ConnectionView, RayHit, World};
    struct Connected;
    impl World for Connected {
        fn raycast(&self, _: [f32; 3], _: [f32; 3], _: f32, _: Option<u64>) -> Option<RayHit> {
            None
        }
        fn can_damage(&self, _: u64, _: ObjectRef) -> bool {
            false
        }
        fn brick_box(&self, _: u64) -> Option<([f32; 3], [f32; 3])> {
            None
        }
        fn voxel(&self, _: u64) -> Option<([i64; 3], String)> {
            None
        }
        fn can_place_voxel(&self, _: [i64; 3]) -> bool {
            false
        }
        fn connection(&self, owner: u64) -> Option<ConnectionView> {
            Some(ConnectionView {
                id: owner,
                name: "P1".into(),
                loading: false,
                minigame: Some(8),
                team: Some(3),
                alive: Some(true),
                position: Some([1., 2., 3.]),
            })
        }
    }
    let (_, rt) = runtime(
        r#"
        fn body_first(){ let a=player(1); let c=connection(1); [a.health, c.loading, a.tools.len(), c.minigame, c.x, "loading" in a, "tools" in c] }
        fn connection_first(){ let c=connection(1); let a=player(1); [a.health, c.loading, a.tools.len(), c.minigame, c.x, "loading" in a, "tools" in c] }
    "#,
        json!([]),
    );
    for function in ["body_first", "connection_first"] {
        let mut input = call(function, Budget::Command);
        input.world = Some(&Connected);
        let got = rt.call("probe", input).unwrap().returned;
        let values = got.into_array().unwrap();
        assert!(values[0].as_float().is_ok(), "body health was not a float");
        assert!(!values[1].as_bool().unwrap(), "connection loading flag");
        assert!(values[2].as_int().is_ok());
        assert_eq!(values[3].as_int().unwrap(), 8);
        assert_eq!(values[4].as_float().unwrap(), 1.0);
        assert!(!values[5].as_bool().unwrap());
        assert!(!values[6].as_bool().unwrap());
    }
}

// Actual host views: a full 4096-brick export is supported, while repeated
// aliases of one view may not multiply native materialization without bound.
#[test]
fn expanded_host_views_have_a_chain_native_work_budget() {
    use bri_package_runtime::script::{BrickView, MAX_BRICKS_LISTED, RayHit, World};
    struct BrickWorld;
    impl World for BrickWorld {
        fn raycast(&self, _: [f32; 3], _: [f32; 3], _: f32, _: Option<u64>) -> Option<RayHit> {
            None
        }
        fn can_damage(&self, _: u64, _: ObjectRef) -> bool {
            false
        }
        fn brick_box(&self, _: u64) -> Option<([f32; 3], [f32; 3])> {
            None
        }
        fn voxel(&self, _: u64) -> Option<([i64; 3], String)> {
            None
        }
        fn can_place_voxel(&self, _: [i64; 3]) -> bool {
            false
        }
        fn bricks_of(&self, kind: &str, limit: usize) -> Vec<BrickView> {
            assert_eq!(limit, MAX_BRICKS_LISTED);
            (0..limit)
                .map(|i| BrickView {
                    id: i as u64 + 1,
                    kind: kind.into(),
                    position: [i as f32, 0., 0.],
                    turns: 0,
                    min: [i as f32 - 0.5, 0., 0.],
                    max: [i as f32 + 0.5, 0.5, 1.],
                    color: 7,
                    owner: 1,
                    game: Some(3),
                    name: format!("spawn_{i:04}"),
                    item: "probe:weapon/sample".into(),
                    ui_name: "Large sample spawning brick".into(),
                })
                .collect()
        }
    }
    let (_, rt) = runtime(
        r#"
        fn full() { bricks("probe:brick/sample") }
        fn aliases() { let v=player(1); let s=""; s.pad(4000, 'x'); v.note=s; let out=[]; for i in 0..8192 {out.push(v);} out }
    "#,
        json!([]),
    );
    let world = BrickWorld;
    let mut full = call("full", Budget::Generate);
    full.world = Some(&world);
    let outcome = rt.call("probe", full).unwrap();
    let values = outcome.returned.read_lock::<rhai::Array>().unwrap();
    assert_eq!(values.len(), MAX_BRICKS_LISTED);
    assert!(rt.last_operations() > 100_000, "native export work charged");
    let err = rt
        .call("probe", call("aliases", Budget::Generate))
        .unwrap_err();
    assert_eq!(err.code, "script.limit", "{err:?}");
    assert!(err.message.contains("native work budget"), "{err:?}");
    assert!(
        rt.last_operations() >= 400_000,
        "failed expansion work charged"
    );
    // A later call receives a fresh allowance after failure.
    let mut full = call("full", Budget::Command);
    full.world = Some(&world);
    assert_eq!(
        rt.call("probe", full)
            .unwrap()
            .returned
            .read_lock::<rhai::Array>()
            .unwrap()
            .len(),
        MAX_BRICKS_LISTED
    );
}
