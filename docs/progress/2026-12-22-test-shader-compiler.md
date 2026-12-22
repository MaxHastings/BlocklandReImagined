# Render tests compile with the shader compiler the game ships

On DirectX 12 wgpu loads `dxcompiler.dll` only when it sits beside the running
program. The game ships it there. Test programs did not have it, so they fell
back to Windows' old FXC, and a full render test run on a graphics card spent its
time compiling shaders on the CPU.

Offscreen tests and tools in the crates that depend on `bri-render` now open wgpu
through `bri_render::offscreen`, which points at the pinned DXC release.
Fetch it once per PC: `powershell -File tools/fetch_shader_compiler.ps1`.
Without it the tests still run on FXC and say so.

The `ui` and `client-sandbox` GPU tests still open wgpu themselves: those crates
do not depend on the renderer and compile only small shaders.
