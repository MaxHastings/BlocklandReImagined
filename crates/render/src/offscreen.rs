//! The wgpu instance that offscreen tools and tests open.
//!
//! On DirectX 12 wgpu looks for `dxcompiler.dll` beside the running program
//! and otherwise compiles with Windows' old FXC, several times slower. The game
//! ships DXC beside its exe; test programs have nothing beside them, so they
//! are pointed at the same pinned release that
//! `tools/fetch_shader_compiler.ps1` unpacks once per PC.
use std::{io::Write, path::PathBuf, sync::Once};

/// [`instance_descriptor`], opened.
pub fn instance() -> wgpu::Instance {
    wgpu::Instance::new(instance_descriptor())
}

/// A headless descriptor honouring wgpu's environment variables, compiling
/// with the game's shader compiler unless `WGPU_DX12_COMPILER` names another.
pub fn instance_descriptor() -> wgpu::InstanceDescriptor {
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle_from_env();
    let compiler = &mut descriptor.backend_options.dx12.shader_compiler;
    if cfg!(windows) && matches!(compiler, wgpu::Dx12Compiler::Auto) {
        match pinned_dxc() {
            Some(dxc_path) => *compiler = wgpu::Dx12Compiler::DynamicDxc { dxc_path },
            None => warn_slow_compiler(),
        }
    }
    descriptor
}

/// `dxcompiler.dll` of the release pinned in `tools/shader-compiler.json`,
/// where the fetch script puts it.
fn pinned_dxc() -> Option<String> {
    let pin: serde_json::Value =
        serde_json::from_str(include_str!("../../../tools/shader-compiler.json")).ok()?;
    let path = PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
        .join("BlocklandReImagined-dev")
        .join("shader-compiler")
        .join(pin.get("version")?.as_str()?)
        .join("dxcompiler.dll");
    path.is_file().then(|| path.to_string_lossy().into_owned())
}

/// Written straight to stderr, which the test harness does not swallow.
fn warn_slow_compiler() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let _ = writeln!(
            std::io::stderr(),
            "Shaders compile with the slow FXC unless dxcompiler.dll is beside this program. \
             Run tools\\fetch_shader_compiler.ps1 once."
        );
    });
}
