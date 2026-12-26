param(
    [string]$Toolset,
    [string]$Sdk = 'C:/Program Files (x86)/Windows Kits/10'
)
$ErrorActionPreference = 'Stop'
$projectRoot = Split-Path $PSScriptRoot -Parent
. (Join-Path $PSScriptRoot 'windows-build-environment.ps1')
$environment = Get-OddlyMicWindowsBuildEnvironment -Toolset $Toolset -Sdk $Sdk
$Toolset = $environment.Toolset
$output = Join-Path $projectRoot 'target/driver-tests'
New-Item -ItemType Directory -Force -Path $output | Out-Null
$exe = Join-Path $output 'OddlyMicDriverContractTest.exe'
& "$Toolset/bin/Hostx64/x64/cl.exe" /nologo /std:c++17 /EHsc /W4 /WX /O2 /MT /DUNICODE /D_UNICODE ("/I$Toolset/include") ("/I$Sdk/Include/10.0.26100.0/ucrt") ("/I$Sdk/Include/10.0.26100.0/um") ("/I$Sdk/Include/10.0.26100.0/shared") ("/I$projectRoot/drivers/windows/Shared") (Join-Path $projectRoot 'drivers/windows/tests/device_contract_test.cpp') ("/Fo$output/device_contract_test.obj") ("/Fe$exe") /link ("/libpath:$Toolset/lib/x64") ("/libpath:$Sdk/Lib/10.0.26100.0/ucrt/x64") ("/libpath:$Sdk/Lib/10.0.26100.0/um/x64")
if ($LASTEXITCODE -ne 0) { throw 'Driver runtime contract test compilation failed' }
Write-Output "Built $exe. Run --run only inside the driver test system."
