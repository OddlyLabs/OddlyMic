param(
    [string]$Sdk = $env:ANDROID_HOME,
    [switch]$IncludeTestHelper
)
$ErrorActionPreference = 'Stop'
$projectRoot = Split-Path $PSScriptRoot -Parent
if (!$Sdk) { $Sdk = Join-Path $env:LOCALAPPDATA 'Android/Sdk' }
$toolchain = Join-Path $Sdk 'ndk/28.2.13676358/toolchains/llvm/prebuilt/windows-x86_64/bin'
$source = Join-Path $projectRoot 'android/native/directory_exchange.c'
$specs = @(@{ triple = 'aarch64-linux-android26'; output = 'root-module/directory-exchange' })
if ($IncludeTestHelper) { $specs += @{ triple = 'x86_64-linux-android26'; output = 'target/root-v04-tools/directory-exchange' } }
foreach ($spec in $specs) {
    $output = Join-Path $projectRoot $spec.output
    New-Item -ItemType Directory -Force -Path (Split-Path $output -Parent) | Out-Null
    & (Join-Path $toolchain "$($spec.triple)-clang.cmd") -std=c11 -O2 -Wall -Wextra -Werror -fPIE -pie -fstack-protector-strong -D_FORTIFY_SOURCE=2 '-Wl,-z,relro,-z,now,-z,max-page-size=16384' $source -o $output
    if ($LASTEXITCODE -ne 0) { throw "Root helper build failed: $($spec.triple)" }
    & (Join-Path $toolchain 'llvm-strip.exe') $output
    if ($LASTEXITCODE -ne 0) { throw 'Root helper stripping failed' }
    Write-Output "Built $($spec.output)"
}
