# Bundled libopus requires CMake and Ninja for reproducible Android cross builds.
function Set-OddlyMicCodecBuildEnvironment {
    param([string]$Sdk, [switch]$Android)
    $ErrorActionPreference = 'Stop'
    $candidates = @()
    if ($Sdk -and (Test-Path -LiteralPath (Join-Path $Sdk 'cmake'))) {
        $candidates += Get-ChildItem -LiteralPath (Join-Path $Sdk 'cmake') -Directory |
            Sort-Object Name -Descending | ForEach-Object { Join-Path $_.FullName 'bin' }
    }
    $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio/Installer/vswhere.exe'
    if (Test-Path -LiteralPath $vswhere) {
        $installation = & $vswhere -latest -products '*' -property installationPath | Select-Object -First 1
        if ($installation) {
            $cmakeRoot = Join-Path $installation 'Common7/IDE/CommonExtensions/Microsoft/CMake'
            $candidates += (Join-Path $cmakeRoot 'CMake/bin'), (Join-Path $cmakeRoot 'Ninja')
        }
    }
    foreach ($candidate in $candidates) {
        if (Test-Path -LiteralPath $candidate) { $env:Path = "$candidate;" + $env:Path }
    }
    foreach ($program in @('cmake','ninja')) {
        if (!(Get-Command $program -ErrorAction SilentlyContinue)) {
            throw "Missing $program. Install Android SDK CMake or the Visual Studio CMake tools."
        }
    }
    $env:CMAKE_BUILD_PARALLEL_LEVEL = '1'
    if ($Android) {
        if (!$Sdk) { throw 'An Android SDK is required' }
        $env:ANDROID_NDK_HOME = Join-Path $Sdk 'ndk/28.2.13676358'
        if (!(Test-Path -LiteralPath $env:ANDROID_NDK_HOME)) { throw 'Android NDK 28.2.13676358 is required' }
        $env:ANDROID_PLATFORM = 'android-26'
        $env:ANDROID_STL = 'c++_static'
    }
}
