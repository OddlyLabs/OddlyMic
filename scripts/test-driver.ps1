param(
    [string]$Toolset,
    [string]$Sdk = 'C:/Program Files (x86)/Windows Kits/10',
    [switch]$BuildOnly,
    [string]$OutputDirectory
)
$ErrorActionPreference = 'Stop'
$projectRoot = Split-Path $PSScriptRoot -Parent
. (Join-Path $PSScriptRoot 'windows-build-environment.ps1')
$environment = Get-OddlyMicWindowsBuildEnvironment -Toolset $Toolset -Sdk $Sdk
$Toolset = $environment.Toolset
if (!$BuildOnly -and (Get-CimInstance Win32_ComputerSystem).Manufacturer -notmatch 'VMware') {
    throw 'Windows runtime tests are restricted to the designated VMware guest. Use -BuildOnly on the host.'
}
$output = if ($OutputDirectory) { $OutputDirectory } else { Join-Path $projectRoot 'target/driver-tests' }
New-Item -ItemType Directory -Force -Path $output | Out-Null
$version = $environment.SdkVersion
foreach ($name in @('pcm_ring', 'capture_buffer', 'capture_epoch')) {
    $exe = Join-Path $output ($name.Replace('_', '-') + '-test.exe')
    & "$Toolset/bin/Hostx64/x64/cl.exe" /nologo /std:c++17 /EHsc /W4 /WX /O2 /MT ("/I$Toolset/include") ("/I$Sdk/Include/$version/ucrt") ("/I$projectRoot/drivers/windows/Shared") (Join-Path $projectRoot "drivers/windows/tests/${name}_test.cpp") ("/Fo$output/${name}_test.obj") ("/Fe$exe") /link ("/libpath:$Toolset/lib/x64") ("/libpath:$Sdk/Lib/$version/ucrt/x64") ("/libpath:$Sdk/Lib/$version/um/x64")
    if ($LASTEXITCODE -ne 0) { throw "Native driver test compilation failed: $name" }
    if (!$BuildOnly) {
        & $exe
        if ($LASTEXITCODE -ne 0) { throw "Native driver tests failed: $name" }
    }
}
