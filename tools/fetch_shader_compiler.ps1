# Unpacks the pinned DirectX Shader Compiler where the render tests and tools
# look for it (crates/render/src/offscreen.rs). Run once per PC, and again when
# tools/shader-compiler.json moves to a newer release. Without it they compile
# with Windows' FXC, several times slower.
[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
$RepoRoot = Split-Path -Parent $PSScriptRoot
. (Join-Path $PSScriptRoot 'shader_compiler.ps1')
$pin = Get-ShaderCompilerPin $RepoRoot
$destination = Join-Path $env:LOCALAPPDATA (Join-Path 'BlocklandReImagined-dev\shader-compiler' ([string]$pin.version))
Expand-ShaderCompiler $pin (Get-ShaderCompilerArchive $pin $RepoRoot '') $destination
Write-Host "$($pin.name) $($pin.version) is in $destination"
