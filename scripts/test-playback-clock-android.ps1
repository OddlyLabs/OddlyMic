param(
    [Parameter(Mandatory)][ValidatePattern('^emulator-[0-9]+$')][string]$Serial,
    [string]$Sdk='D:/Android/Sdk',
    [ValidateRange(1,65535)][int]$AdbServerPort=5037,
    [string]$Evidence='evidence/playback-clock-run'
)
$ErrorActionPreference='Stop'
$project=Split-Path $PSScriptRoot -Parent
$adb=Join-Path $Sdk 'platform-tools/adb.exe'
$ndk=Join-Path $Sdk 'ndk/28.2.13676358/toolchains/llvm/prebuilt/windows-x86_64/bin'
$cargo=Join-Path $env:USERPROFILE '.cargo/bin/cargo.exe'
Push-Location $project
try {
    if(Test-Path -LiteralPath $Evidence){throw 'Use a new evidence directory to preserve earlier results'}
    New-Item -ItemType Directory -Path $Evidence | Out-Null
    $abi=& $adb -P $AdbServerPort -s $Serial shell getprop ro.product.cpu.abi
    if($LASTEXITCODE -ne 0 -or "$abi".Trim() -ne 'x86_64'){throw 'Select a running x86_64 Android emulator'}
    $env:CARGO_TARGET_X86_64_LINUX_ANDROID_LINKER=Join-Path $ndk 'x86_64-linux-android26-clang.cmd'
    $env:CC_x86_64_linux_android=$env:CARGO_TARGET_X86_64_LINUX_ANDROID_LINKER
    $env:AR_x86_64_linux_android=Join-Path $ndk 'llvm-ar.exe'
    . (Join-Path $PSScriptRoot 'codec-build-environment.ps1')
    Set-OddlyMicCodecBuildEnvironment -Sdk $Sdk -Android
    & $cargo test --locked --offline --release --target x86_64-linux-android -p oddlymic-core --test playback_clock --no-run -j 1 --message-format=json 1> "$Evidence/build.jsonl" 2> "$Evidence/build.log"
    if($LASTEXITCODE -ne 0){throw 'Clock audit compilation failed'}
    $tests=@(Get-Content "$Evidence/build.jsonl" | ForEach-Object {$_ | ConvertFrom-Json} | Where-Object {$_.reason -eq 'compiler-artifact' -and $_.profile.test -and $_.executable})
    if($tests.Count -ne 1){throw 'Missing clock audit binary'}
    $frozen=Join-Path $Evidence 'playback-clock'
    Copy-Item -LiteralPath $tests[0].executable -Destination $frozen
    $hash=(Get-FileHash -LiteralPath $frozen).Hash
    $remote='/data/local/tmp/oddlymic-clock-'+$hash.Substring(0,12).ToLowerInvariant()
    & $adb -P $AdbServerPort -s $Serial push $frozen $remote
    if($LASTEXITCODE -ne 0){throw 'Clock audit upload failed'}
    & $adb -P $AdbServerPort -s $Serial shell chmod 700 $remote
    if($LASTEXITCODE -ne 0){throw 'Clock audit permissions failed'}
    & $adb -P $AdbServerPort -s $Serial shell $remote --ignored --test-threads=1 --nocapture 2>&1 | Tee-Object "$Evidence/run.log"
    if($LASTEXITCODE -ne 0){throw 'Clock audit failed'}
    if(!(Get-Content "$Evidence/run.log" -Raw).Contains('4 passed; 0 failed; 0 ignored')){throw 'All four explicit clock checks must execute'}
    [pscustomobject]@{Serial=$Serial;AdbServerPort=$AdbServerPort;SHA256=$hash;Tests=4;SimulatedMinutes=222;PhysicalAudio=$false;WindowsRuntime=$false;Created=(Get-Date).ToString('o')} | ConvertTo-Json | Set-Content "$Evidence/result.json"
} finally {Pop-Location}
