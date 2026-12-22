# The DirectX Shader Compiler release pinned in tools/shader-compiler.json:
# read the pin, fetch and verify its archive, unpack its files. The packager
# ships them beside the game; fetch_shader_compiler.ps1 gives them to tests.
function Get-ShaderCompilerPin([string]$RepoRoot) {
    $path = Join-Path $RepoRoot 'tools/shader-compiler.json'
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { throw "Missing shader compiler pin: $path" }
    $pin = Get-Content -LiteralPath $path -Raw | ConvertFrom-Json
    if ([int]$pin.schema_version -ne 1 -or [string]$pin.sha256 -notmatch '^[0-9a-f]{64}$' -or @($pin.ships).Count -eq 0) { throw "Invalid shader compiler pin: $path" }
    foreach ($file in @($pin.ships)) {
        $to = [string]$file.to
        if ([string]$file.sha256 -notmatch '^[0-9a-f]{64}$' -or [string]::IsNullOrWhiteSpace($to) -or $to.Contains('\') -or $to.Contains(':') -or
            @($to.Split('/') | Where-Object { $_ -in @('','.','..') }).Count -gt 0) { throw "Invalid shader compiler file in the pin: $to" }
    }
    return $pin
}
# The pinned archive: the one given, or the copy under dist/, downloaded once.
function Get-ShaderCompilerArchive($Pin, [string]$RepoRoot, [string]$Archive) {
    $archive = $Archive
    if ([string]::IsNullOrWhiteSpace($archive)) {
        $name = [IO.Path]::GetFileName(([Uri][string]$Pin.url).AbsolutePath)
        $archive = Join-Path (Join-Path $RepoRoot 'dist/shader-compiler') $name
        if (-not (Test-Path -LiteralPath $archive -PathType Leaf)) {
            [IO.Directory]::CreateDirectory((Split-Path -Parent $archive)) | Out-Null
            Write-Host "Downloading $($Pin.name) $($Pin.version) from $($Pin.url)"
            $partial = "$archive.part"
            Invoke-WebRequest -Uri ([string]$Pin.url) -OutFile $partial -UseBasicParsing
            Move-Item -LiteralPath $partial -Destination $archive -Force
        }
    }
    if (-not (Test-Path -LiteralPath $archive -PathType Leaf)) { throw "Shader compiler archive is missing: $archive" }
    $hash = (Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($hash -cne [string]$Pin.sha256) { throw "Shader compiler archive $archive has sha256 $hash, not the pinned $($Pin.sha256)." }
    return $archive
}
function Expand-ShaderCompiler($Pin, [string]$Archive, [string]$Destination) {
    Add-Type -AssemblyName System.IO.Compression
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $zip = [IO.Compression.ZipFile]::OpenRead($Archive)
    try {
        foreach ($file in @($Pin.ships)) {
            $entry = $zip.GetEntry([string]$file.from)
            if ($null -eq $entry) { throw "The shader compiler archive has no $($file.from)." }
            $destination = Join-Path $Destination (([string]$file.to).Replace('/',[IO.Path]::DirectorySeparatorChar))
            [IO.Directory]::CreateDirectory((Split-Path -Parent $destination)) | Out-Null
            [IO.Compression.ZipFileExtensions]::ExtractToFile($entry, $destination, $true)
            $hash = (Get-FileHash -LiteralPath $destination -Algorithm SHA256).Hash.ToLowerInvariant()
            if ($hash -cne [string]$file.sha256) { throw "$($file.from) in the shader compiler archive has sha256 $hash, not the pinned $($file.sha256)." }
        }
    } finally { $zip.Dispose() }
}
