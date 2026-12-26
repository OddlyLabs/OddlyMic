# Compile only. Keep Cargo's exact test binaries for the emulator or the lab.
param([switch]$Android)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true') { throw 'Actions runners only' }
$destination = if ($Android) { 'artifacts/emulator/rust' } else { 'artifacts/windows-tests' }
New-Item -ItemType Directory -Path $destination -Force | Out-Null
# Keep a single --workspace argument intact when splatting into cargo.
[string[]]$flags = if ($Android) {
    # Called in the same step as build-android.ps1, which sets the NDK toolchain.
    @('--release', '--target', 'x86_64-linux-android', '-p', 'oddlymic-core', '-p', 'oddlymic-android')
} else { @('--workspace') }
$manifest = Join-Path $env:RUNNER_TEMP 'rust-tests.jsonl'
# Keep unit tests and integration tests. The Android integration tests contain the
# portable receiver compiled from the production source.
& cargo test --locked --no-run -j 2 --message-format=json-render-diagnostics @flags > $manifest
if ($LASTEXITCODE -ne 0) { throw 'Rust test compilation failed' }
$tests = @(Get-Content -LiteralPath $manifest | ForEach-Object { $_ | ConvertFrom-Json } |
    Where-Object { $_.reason -eq 'compiler-artifact' -and $_.profile.test -and $_.executable })
$required = if ($Android) { 'oddlymic_core','oddlymic_android','portable_receiver','playback_clock' } else { 'oddlymic_core','oddlymic_android','oddlymic' }
$targetNames = @($tests | ForEach-Object { $_.target.name })
foreach ($name in $required) {
    if ($name -notin $targetNames) { throw "Missing test target: $name" }
}
$entries = foreach ($test in $tests) {
    $file = Split-Path $test.executable -Leaf
    if ($file -notmatch '^[A-Za-z0-9_-]+(\.exe)?$') { throw 'Unexpected test filename' }
    Copy-Item -LiteralPath $test.executable -Destination $destination
    [ordered]@{ file = $file; sha256 = (Get-FileHash -LiteralPath $test.executable -Algorithm SHA256).Hash }
}
ConvertTo-Json -InputObject @($entries) | Set-Content "$destination/tests.json" -Encoding utf8
