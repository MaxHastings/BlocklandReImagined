[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$repo = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$temp = Join-Path ([IO.Path]::GetTempPath()) "bri-package-test-$([Guid]::NewGuid().ToString('N'))"
[IO.Directory]::CreateDirectory($temp) | Out-Null
try {
    $fixture = Join-Path $temp 'fixture'
    [IO.Directory]::CreateDirectory($fixture) | Out-Null
    foreach ($path in @('content','docs','bin')) { [IO.Directory]::CreateDirectory((Join-Path $fixture $path)) | Out-Null }
    [IO.Directory]::CreateDirectory((Join-Path $fixture 'vendor/winit')) | Out-Null
    foreach ($name in @('LICENSE','BRI-PATCH.md')) { Copy-Item (Join-Path $repo "vendor/winit/$name") (Join-Path $fixture "vendor/winit/$name") }
    Copy-Item (Join-Path $repo 'docs/PLAYTEST.md') (Join-Path $fixture 'docs/PLAYTEST.md')
    Copy-Item (Join-Path $repo 'docs/KNOWN-ISSUES.md') (Join-Path $fixture 'docs/KNOWN-ISSUES.md')
    Copy-Item (Join-Path $repo 'docs/TESTER-GUIDE.md') (Join-Path $fixture 'docs/TESTER-GUIDE.md')
    Copy-Item (Join-Path $repo 'docs/FEATURES.md') (Join-Path $fixture 'docs/FEATURES.md')
    Copy-Item (Join-Path $repo 'docs/DEDICATED-SERVER.md') (Join-Path $fixture 'docs/DEDICATED-SERVER.md')
    Copy-Item (Join-Path $repo 'docs/rule-workshop') (Join-Path $fixture 'docs/rule-workshop') -Recurse
    $fields = @('map_bundle','brick_catalog','geometry','effects','worlds','ui_pack','brick_materials','avatar','effects_runtime','audio','weather','foliage','weapons','item_presentation','weapon_debris','vehicles','events','tutorial')
    $packages = @()
    foreach ($field in $fields) {
        # The restructured content nests the effects pack inside the
        # effects-runtime pack; the fixture mirrors that so the copy must
        # handle a pack directory inside another pack directory.
        $dir = if ($field -eq 'effects') { 'fixture-effects_runtime/source' } else { "fixture-$field" }
        $packages += [ordered]@{ id = "fixture-$($field.Replace('_','-'))"; version = '1.0.0'; side = 'shared'; dir = $dir; role = $field }
        $packageDir = Join-Path $fixture "content/$dir"
        [IO.Directory]::CreateDirectory($packageDir) | Out-Null
        [IO.File]::WriteAllText((Join-Path $packageDir 'asset.bin'), "fixture-$field")
    }
    $override = [ordered]@{ schema_version = 1; packages = $packages }
    # Invented curated art: an empty-but-present UI pack must no longer pass.
    $picturePath = Join-Path $fixture 'content/fixture-ui_pack/picture.jpg'
    [IO.File]::WriteAllText($picturePath, 'invented menu image')
    $pictureHash = (Get-FileHash $picturePath -Algorithm SHA256).Hash.ToLowerInvariant()
    $reference = @{ files = @(@{ path = 'screenshots/Reference.jpg'; bytes = (Get-Item $picturePath).Length; sha256 = $pictureHash }) }
    [IO.File]::WriteAllText((Join-Path $fixture 'docs/vanilla-reference-files.json'), (ConvertTo-Json $reference -Depth 5))
    $pictures = @{ images = @{ 'screenshots/reference' = @{ file = 'picture.jpg'; sha256 = $pictureHash } } }
    [IO.File]::WriteAllText((Join-Path $fixture 'content/fixture-ui_pack/ui-pack.json'), (ConvertTo-Json $pictures -Depth 5))
    [IO.File]::WriteAllText((Join-Path $fixture 'content/packages.json'), (ConvertTo-Json $override -Depth 4))
    # Invented Add-Ons in the content, as an installed checkout holds them: one
    # bundled original that the credits must name, one of our own left off.
    # The list is the fixture's, so a change to the real defaults cannot
    # break this test of the packager.
    $original = [ordered]@{ addon = 'Vehicle_Fixture'; title = 'Fixture Glider'; authors = @('Invented Author'); version = '1.0.0'; sha256 = @('0' * 64) }
    $defaults = [ordered]@{ schema_version = 3; addons = @([ordered]@{ id = 'vehicle_fixture'; original = $original }) }
    [IO.Directory]::CreateDirectory((Join-Path $fixture 'packages')) | Out-Null
    [IO.File]::WriteAllText((Join-Path $fixture 'packages/default-addons.json'), (ConvertTo-Json $defaults -Depth 5))
    foreach ($id in @('vehicle_fixture','brick_fixture')) {
        $dir = Join-Path $fixture "content/addons/$id"
        [IO.Directory]::CreateDirectory((Join-Path $dir 'assets')) | Out-Null
        [IO.File]::WriteAllText((Join-Path $dir 'assets/asset.bin'), "stand-in $id")
        [IO.File]::WriteAllText((Join-Path $dir 'package.json'), (ConvertTo-Json ([ordered]@{ schema_version = 1; id = $id; version = '1.0.0'; api = 1; name = $id }) -Depth 3))
    }
    $override.packages += [ordered]@{ id = 'vehicle_fixture'; version = '1.0.0'; side = 'shared'; dir = 'addons/vehicle_fixture' }
    [IO.File]::WriteAllText((Join-Path $fixture 'content/packages.json'), (ConvertTo-Json $override -Depth 5))
    $exe = Join-Path $fixture 'bin/bri-client.exe'
    [IO.File]::WriteAllBytes($exe, [byte[]](0x4d,0x5a,0x01,0x02))
    $exeHash = (Get-FileHash $exe -Algorithm SHA256).Hash
    # A stand-in DirectX Shader Compiler release and its pin
    # (tools/shader-compiler.json): the packager takes the pinned files out
    # of the verified archive and puts them beside the game.
    Add-Type -AssemblyName System.IO.Compression
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $dxcFiles = [ordered]@{ 'bin/x64/dxcompiler.dll' = 'dxcompiler.dll'; 'LICENSE-LLVM.txt' = 'licenses/DirectXShaderCompiler/LICENSE-LLVM.txt' }
    $dxcSource = Join-Path $temp 'dxc-source'
    $ships = @()
    foreach ($from in $dxcFiles.Keys) {
        $path = Join-Path $dxcSource $from
        [IO.Directory]::CreateDirectory((Split-Path -Parent $path)) | Out-Null
        [IO.File]::WriteAllText($path, "stand-in $from")
        $ships += [ordered]@{ from = $from; to = $dxcFiles[$from]; sha256 = (Get-FileHash $path -Algorithm SHA256).Hash.ToLowerInvariant() }
    }
    $dxcArchive = Join-Path $temp 'dxc-standin.zip'
    # Entry names with forward slashes, as the real release's.
    $writing = [IO.Compression.ZipFile]::Open($dxcArchive, [IO.Compression.ZipArchiveMode]::Create)
    foreach ($from in $dxcFiles.Keys) {
        [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($writing, (Join-Path $dxcSource $from), $from) | Out-Null
    }
    $writing.Dispose()
    $pin = [ordered]@{ schema_version = 1; name = 'DirectX Shader Compiler'; version = 'stand-in'; url = 'https://example.invalid/dxc.zip'
        sha256 = (Get-FileHash $dxcArchive -Algorithm SHA256).Hash.ToLowerInvariant(); ships = $ships }
    [IO.Directory]::CreateDirectory((Join-Path $fixture 'tools')) | Out-Null
    [IO.File]::WriteAllText((Join-Path $fixture 'tools/shader-compiler.json'), (ConvertTo-Json $pin -Depth 4))
    # An archive that is not the pinned one is refused.
    $tampered = Join-Path $temp 'dxc-tampered.zip'
    Copy-Item $dxcArchive $tampered
    [IO.File]::AppendAllText($tampered, 'x')
    $caught = $false
    try { & (Join-Path $repo 'tools/package_playtest.ps1') -RepoRoot $fixture -ExecutablePath $exe -DestinationRoot (Join-Path $temp 'dist-tampered') -Version 'test-fixture' -ExpectedExecutableSha256 $exeHash -SkipVersionCheck -CompanionExecutables @() -ShaderCompilerArchive $tampered } catch { $caught = $_.Exception.Message }
    if ($caught -notlike '*not the pinned*') { throw "Packager accepted a shader compiler archive that is not the pinned one: $caught" }
    # Discovered folders are not necessarily in packages.json. Reject
    # nested junctions at preflight rather than copying outside content.
    $link = Join-Path $fixture 'content/addons/brick_fixture/linked'
    $outside = Join-Path $temp 'external-files'
    [IO.Directory]::CreateDirectory($outside) | Out-Null
    [IO.File]::WriteAllText((Join-Path $outside 'sentinel.bin'), 'not game content')
    New-Item -ItemType Junction -Path $link -Target $outside | Out-Null
    try {
        $caught = $false
        try { & (Join-Path $repo 'tools/package_playtest.ps1') -RepoRoot $fixture -ExecutablePath $exe -CompanionExecutables @() -ValidateOnly } catch { $caught = $_.Exception.Message }
        if ($caught -notlike '*symbolic links or junctions*') { throw "Nested linked Add-On accepted: $caught" }
    } finally {
        # Remove the junction itself, not its target or contents.
        [IO.Directory]::Delete($link)
    }
    if (-not (Test-Path (Join-Path $outside 'sentinel.bin'))) { throw 'Fixture junction target changed.' }

    # A mod id is data, never an unchecked destination-path segment.
    $badMod = Join-Path $fixture 'packages/stresslab/bad'
    [IO.Directory]::CreateDirectory($badMod) | Out-Null
    [IO.File]::WriteAllText((Join-Path $badMod 'package.json'), '{"id":"../../outside","version":"1.0.0"}')
    $caught = $false
    try { & (Join-Path $repo 'tools/package_playtest.ps1') -RepoRoot $fixture -ExecutablePath $exe -CompanionExecutables @() -StressLab -ValidateOnly } catch { $caught = $_.Exception.Message }
    if ($caught -notlike '*invalid Add-On package id*') { throw "Unsafe mod destination accepted: $caught" }

    $dist = Join-Path $temp 'dist'
    & (Join-Path $repo 'tools/package_playtest.ps1') -RepoRoot $fixture -ExecutablePath $exe -DestinationRoot $dist -Version 'test-fixture' -ExpectedExecutableSha256 $exeHash -SkipVersionCheck -CompanionExecutables @() -ShaderCompilerArchive $dxcArchive
    $package = Join-Path $dist 'BlocklandReImagined-test-fixture-windows'
    if (-not (Test-Path (Join-Path $package 'Launch.cmd'))) { throw 'Expected package launcher Launch.cmd.' }
    if (Test-Path (Join-Path $package 'Launch-Playtest.cmd')) { throw 'Unexpected old launcher filename.' }
    foreach ($doc in @('README.txt','docs/TESTER-GUIDE.md','docs/FEATURES.md','licenses/WINIT-LICENSE.txt')) { if (-not (Test-Path (Join-Path $package $doc))) { throw "Expected $doc in the release folder." } }
    if (@(Get-ChildItem -LiteralPath $package -Filter 'V0.*').Count -ne 0) { throw 'Historical playtest artifacts leaked into the package.' }
    # The nested effects fixture (inside the effects-runtime pack) arrives
    # whole and exactly once: its own asset beside the runtime pack's.
    $nested = @(Get-ChildItem -LiteralPath (Join-Path $package 'content/fixture-effects_runtime') -Recurse -File)
    if ($nested.Count -ne 2) { throw "Expected the nested fixture packs to copy exactly (2 files), found $($nested.Count)." }
    & (Join-Path $repo 'tools/package_playtest.ps1') -RepoRoot $fixture -VerifyPackage $package
    # Update the integrity manifest too: semantic absence must still be caught.
    $emptyMenu = Join-Path $temp 'empty-menu'
    Copy-Item -LiteralPath $package -Destination $emptyMenu -Recurse
    $emptyMenuIndex = Join-Path $emptyMenu 'content/fixture-ui_pack/ui-pack.json'
    [IO.File]::WriteAllText($emptyMenuIndex, '{"images":{}}')
    $emptyMenuManifest = Get-Content (Join-Path $emptyMenu 'MANIFEST.json') -Raw | ConvertFrom-Json
    $menuEntry = @($emptyMenuManifest.files | Where-Object { $_.path -eq 'content/fixture-ui_pack/ui-pack.json' })[0]
    $menuEntry.bytes = (Get-Item $emptyMenuIndex).Length
    $menuEntry.sha256 = (Get-FileHash $emptyMenuIndex -Algorithm SHA256).Hash.ToLowerInvariant()
    [IO.File]::WriteAllText((Join-Path $emptyMenu 'MANIFEST.json'), (ConvertTo-Json $emptyMenuManifest -Depth 10))
    $caught = $false
    try { & (Join-Path $repo 'tools/package_playtest.ps1') -RepoRoot $fixture -VerifyPackage $emptyMenu } catch { $caught = $_.Exception.Message -like '*menu image verification failed*' }
    if (-not $caught) { throw 'Verifier accepted a checksum-valid package with no menu images.' }
    if (-not (Select-String -LiteralPath (Join-Path $package 'CREDITS.md') -Pattern 'Invented Author' -SimpleMatch -Quiet)) { throw 'Expected the bundled original credited in CREDITS.md.' }
    # The content's Add-Ons travel whole, listed or not, and its list as it is.
    foreach ($id in @('vehicle_fixture','brick_fixture')) {
        $copied = @(Get-ChildItem -LiteralPath (Join-Path $package "content/addons/$id") -Recurse -File).Count
        if ($copied -ne 2) { throw "Expected every file of $id in the release, found $copied." }
    }
    $shippedList = Get-Content (Join-Path $package 'content/packages.json') -Raw | ConvertFrom-Json
    $listed = @($shippedList.packages | ForEach-Object { "$($_.id)@$($_.dir)" }) -join ' '
    $expected = @($override.packages | ForEach-Object { "$($_.id)@$($_.dir)" }) -join ' '
    if ($listed -cne $expected) { throw "Expected the content's list as it is, $expected, got $listed." }
    # The shader compiler sits beside the game, with its licence.
    foreach ($to in $dxcFiles.Values) { if (-not (Test-Path (Join-Path $package $to) -PathType Leaf)) { throw "Expected $to in the release." } }
    # The download keeps one name across versions and holds the versioned folder.
    $zip = Join-Path $dist 'BlocklandReImagined-windows.zip'
    if (-not (Test-Path $zip -PathType Leaf)) { throw 'Expected BlocklandReImagined-windows.zip beside the folder.' }
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $unzipped = Join-Path $temp 'unzipped'
    [IO.Compression.ZipFile]::ExtractToDirectory($zip, $unzipped)
    $tops = @(Get-ChildItem -LiteralPath $unzipped -Force)
    if ($tops.Count -ne 1 -or $tops[0].Name -cne 'BlocklandReImagined-test-fixture-windows') { throw 'Expected the zip to hold exactly the release folder.' }
    & (Join-Path $repo 'tools/package_playtest.ps1') -RepoRoot $fixture -VerifyPackage $tops[0].FullName
    [IO.Directory]::CreateDirectory((Join-Path $package 'logs')) | Out-Null
    [IO.File]::WriteAllText((Join-Path $package 'logs/session.log'), 'mutable')
    & (Join-Path $repo 'tools/package_playtest.ps1') -RepoRoot $fixture -VerifyPackage $package
    [IO.File]::WriteAllText((Join-Path $package 'unexpected.txt'), 'unlisted')
    $caught = $false
    try { & (Join-Path $repo 'tools/package_playtest.ps1') -RepoRoot $fixture -VerifyPackage $package } catch { $caught = $true }
    if (-not $caught) { throw 'Verifier accepted an unlisted immutable file.' }

    # A release without the shader compiler, manifest and all, is refused.
    $withoutDxc = Join-Path $temp 'without-dxc'
    Copy-Item -LiteralPath $package -Destination $withoutDxc -Recurse
    Remove-Item -LiteralPath (Join-Path $withoutDxc 'unexpected.txt')
    Remove-Item -LiteralPath (Join-Path $withoutDxc 'dxcompiler.dll')
    $manifest = Get-Content (Join-Path $withoutDxc 'MANIFEST.json') -Raw | ConvertFrom-Json
    $manifest.files = @($manifest.files | Where-Object { $_.path -cne 'dxcompiler.dll' })
    [IO.File]::WriteAllText((Join-Path $withoutDxc 'MANIFEST.json'), (ConvertTo-Json $manifest -Depth 10))
    $caught = $false
    try { & (Join-Path $repo 'tools/package_playtest.ps1') -RepoRoot $fixture -VerifyPackage $withoutDxc } catch { $caught = $_.Exception.Message -like '*dxcompiler.dll*' }
    if (-not $caught) { throw 'Verifier accepted a release without the shader compiler.' }

    # A release that no longer credits an original it carries is refused,
    # even with its integrity manifest updated.
    $uncredited = Join-Path $temp 'uncredited'
    Copy-Item -LiteralPath $package -Destination $uncredited -Recurse
    Remove-Item -LiteralPath (Join-Path $uncredited 'unexpected.txt')
    $creditsPath = Join-Path $uncredited 'CREDITS.md'
    [IO.File]::WriteAllText($creditsPath, '# Nobody')
    $manifest = Get-Content (Join-Path $uncredited 'MANIFEST.json') -Raw | ConvertFrom-Json
    $listedCredits = @($manifest.files | Where-Object { $_.path -eq 'CREDITS.md' })[0]
    $listedCredits.bytes = (Get-Item $creditsPath).Length
    $listedCredits.sha256 = (Get-FileHash $creditsPath -Algorithm SHA256).Hash.ToLowerInvariant()
    [IO.File]::WriteAllText((Join-Path $uncredited 'MANIFEST.json'), (ConvertTo-Json $manifest -Depth 10))
    $caught = $false
    try { & (Join-Path $repo 'tools/package_playtest.ps1') -RepoRoot $fixture -VerifyPackage $uncredited } catch { $caught = $_.Exception.Message -like '*credits verification failed*' }
    if (-not $caught) { throw 'Verifier accepted a release that drops an Add-On credit.' }

    Write-Host 'Packaging fixture tests passed.'
} finally {
    $fullTemp = [IO.Path]::GetFullPath($temp)
    $tempRoot = [IO.Path]::GetFullPath([IO.Path]::GetTempPath()).TrimEnd([IO.Path]::DirectorySeparatorChar) + [IO.Path]::DirectorySeparatorChar
    if ($fullTemp.StartsWith($tempRoot,[StringComparison]::OrdinalIgnoreCase) -and (Test-Path -LiteralPath $fullTemp -PathType Container)) {
        Remove-Item -LiteralPath $fullTemp -Recurse -Force
    }
}
