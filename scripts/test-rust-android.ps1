param(
    [Parameter(Mandatory)][ValidatePattern('^emulator-[0-9]+$')][string]$Serial,
    [Parameter(Mandatory)][string]$Sdk,
    [string]$Evidence = 'evidence/rust-android'
)
$ErrorActionPreference = 'Stop'
$projectRoot = Split-Path $PSScriptRoot -Parent
$ndkBin = Join-Path $Sdk 'ndk/28.2.13676358/toolchains/llvm/prebuilt/windows-x86_64/bin'
$adb = Join-Path $Sdk 'platform-tools/adb.exe'
$cargo = Join-Path $env:USERPROFILE '.cargo/bin/cargo.exe'
Push-Location $projectRoot
try {
    New-Item -ItemType Directory -Path $Evidence -Force | Out-Null
    $abi = & $adb -s $Serial shell getprop ro.product.cpu.abi
    if ($LASTEXITCODE -ne 0 -or "$abi".Trim() -ne 'x86_64') { throw 'Select a running x86_64 Android emulator' }
    $env:CARGO_TARGET_X86_64_LINUX_ANDROID_LINKER = Join-Path $ndkBin 'x86_64-linux-android26-clang.cmd'
    $env:CC_x86_64_linux_android = $env:CARGO_TARGET_X86_64_LINUX_ANDROID_LINKER
    $env:AR_x86_64_linux_android = Join-Path $ndkBin 'llvm-ar.exe'
    . (Join-Path $PSScriptRoot 'codec-build-environment.ps1')
    Set-OddlyMicCodecBuildEnvironment -Sdk $Sdk -Android
    $manifest = Join-Path $Evidence 'rust-test-build.jsonl'
    & $cargo test --locked --offline --target x86_64-linux-android -p oddlymic-core -p oddlymic-android -j 1 --no-run --message-format=json 1> $manifest 2> (Join-Path $Evidence 'rust-test-build.log')
    if ($LASTEXITCODE -ne 0) { throw "Rust test compilation failed; see $Evidence" }
    $artifacts = @(Get-Content -LiteralPath $manifest | ForEach-Object { $_ | ConvertFrom-Json } |
        Where-Object { $_.reason -eq 'compiler-artifact' -and $_.profile.test -and $_.executable })
    if ($artifacts.Count -lt 4) { throw 'Missing core/Android test executables' }
    $remote = '/data/local/tmp/oddlymic-rust-tests'
    & $adb -s $Serial shell mkdir -p $remote
    if ($LASTEXITCODE -ne 0) { throw 'Cannot create emulator test directory' }
    foreach ($artifact in $artifacts) {
        $name = Split-Path $artifact.executable -Leaf
        if ($name -notmatch '^[A-Za-z0-9_-]+$') { throw 'Unexpected test executable name' }
        & $adb -s $Serial push $artifact.executable "$remote/$name"
        if ($LASTEXITCODE -ne 0) { throw 'Test upload failed' }
        & $adb -s $Serial shell chmod 700 "$remote/$name"
        if ($LASTEXITCODE -ne 0) { throw 'Cannot prepare test executable' }
        & $adb -s $Serial shell "TMPDIR=$remote" "$remote/$name" --test-threads=1 --nocapture 2>&1 | Tee-Object -FilePath (Join-Path $Evidence "$name.log")
        if ($LASTEXITCODE -ne 0) { throw "Rust Android tests failed: $name" }
    }
    $artifacts | ForEach-Object { Get-FileHash -LiteralPath $_.executable -Algorithm SHA256 } |
        Select-Object Path,Hash | ConvertTo-Json | Set-Content (Join-Path $Evidence 'rust-test-artifacts.json')
} finally { Pop-Location }
