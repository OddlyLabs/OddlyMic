param([string]$Sdk = $env:ANDROID_HOME, [switch]$SkipRust, [switch]$VersionedOnly, [switch]$IncludeEmulatorAbi)
$ErrorActionPreference = 'Stop'
$projectRoot = Split-Path $PSScriptRoot -Parent
if (-not $Sdk) { $Sdk = Join-Path $env:LOCALAPPDATA 'Android/Sdk' }
$ndk = Join-Path $Sdk 'ndk/28.2.13676358'
$cargo = Join-Path $env:USERPROFILE '.cargo/bin/cargo.exe'
if (-not (Test-Path $cargo)) { $cargo = (Get-Command cargo -ErrorAction Stop).Source }
if (-not (Test-Path $ndk)) { throw 'Install NDK first: android sdk install "ndk;28.2.13676358"' }
$ndkBin = Join-Path $ndk 'toolchains/llvm/prebuilt/windows-x86_64/bin'
$androidTargets = @(
    @{ Triple = 'aarch64-linux-android'; Abi = 'arm64-v8a' }
)
if ($IncludeEmulatorAbi) { $androidTargets += @{ Triple = 'x86_64-linux-android'; Abi = 'x86_64' } }
foreach ($t in $androidTargets) {
    $envName = $t.Triple.Replace('-', '_')
    $linker = Join-Path $ndkBin "$($t.Triple)26-clang.cmd"
    Set-Item -Path "env:CARGO_TARGET_$($envName.ToUpper())_LINKER" -Value $linker
    Set-Item -Path "env:CC_$envName" -Value $linker
    Set-Item -Path "env:AR_$envName" -Value (Join-Path $ndkBin 'llvm-ar.exe')
}
Push-Location $projectRoot
try {
    . (Join-Path $PSScriptRoot 'codec-build-environment.ps1')
    Set-OddlyMicCodecBuildEnvironment -Sdk $Sdk -Android
    & (Join-Path $PSScriptRoot 'build-root-helper.ps1') -Sdk $Sdk
    foreach ($t in $androidTargets) {
        if (-not $SkipRust) {
            & $cargo build --locked -p oddlymic-android --release --target $t.Triple -j 1
            if ($LASTEXITCODE -ne 0) { throw "Rust Android build failed. Run rustup target add $($t.Triple) first." }
        }
        $jni = Join-Path $projectRoot "android/app/src/main/jniLibs/$($t.Abi)"
        New-Item -ItemType Directory -Force -Path $jni | Out-Null
        Copy-Item -LiteralPath "target/$($t.Triple)/release/liboddlymic_android.so" -Destination $jni
    }
    $sdkProperty = $Sdk.Replace('\', '/').Replace(':', '\:')
    [IO.File]::WriteAllText((Join-Path $projectRoot 'android/local.properties'), "sdk.dir=$sdkProperty" + [Environment]::NewLine)
    $emulatorProperty = '-Poddlymic.includeEmulatorAbi=' + $IncludeEmulatorAbi.IsPresent.ToString().ToLowerInvariant()
    & './android/gradlew.bat' -p android --console=plain --max-workers=1 $emulatorProperty assembleDebug lintDebug
    if ($LASTEXITCODE -ne 0) { throw 'Android build or lint failed' }
    New-Item -ItemType Directory -Force -Path dist | Out-Null
    $version = [regex]::Match((Get-Content 'android/app/build.gradle' -Raw), "versionName '([0-9]+\.[0-9]+\.[0-9]+)'").Groups[1].Value
    if (!$version) { throw 'Cannot read Android version' }
    $abiLabel = if ($IncludeEmulatorAbi) { 'arm64-x86_64' } else { 'arm64' }
    $versioned = "dist/OddlyMic-$version-android-$abiLabel-debug.apk"
    Copy-Item -LiteralPath 'android/app/build/outputs/apk/debug/app-debug.apk' -Destination $versioned
    if (!$VersionedOnly) { Copy-Item -LiteralPath $versioned -Destination "dist/OddlyMic-android-$abiLabel-debug.apk" }
    Write-Host "Created $versioned"
} finally { Pop-Location }
