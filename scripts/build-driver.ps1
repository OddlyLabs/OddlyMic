param(
    [string]$Wdk = (Join-Path (Split-Path $PSScriptRoot -Parent) '.tools/wdk-x64/c'),
    [string]$Sdk = 'C:/Program Files (x86)/Windows Kits/10',
    [string]$Toolset,
    [string]$Package,
    [switch]$RestoreWdk,
    [switch]$SkipCatalog
)
$ErrorActionPreference = 'Stop'
$projectRoot = Split-Path $PSScriptRoot -Parent
. (Join-Path $PSScriptRoot 'windows-build-environment.ps1')
$environment = Get-OddlyMicWindowsBuildEnvironment -Toolset $Toolset -Sdk $Sdk
$Toolset = $environment.Toolset
$version = $environment.SdkVersion
if ($RestoreWdk -and -not (Test-Path -LiteralPath "$Wdk/Include/$version/km/portcls.h")) {
    $archive = Join-Path $projectRoot '.tools/wdk-x64.nupkg'
    New-Item -ItemType Directory -Force -Path (Split-Path $archive) | Out-Null
    Invoke-WebRequest -Uri 'https://api.nuget.org/v3-flatcontainer/microsoft.windows.wdk.x64/10.0.26100.6584/microsoft.windows.wdk.x64.10.0.26100.6584.nupkg' -OutFile $archive
    if ((Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash -ne 'C393D03DFB640B5C92F546B32F6770EF68CD3AAF691956E7D66D8E2C28A1B55E') { throw 'WDK package hash mismatch' }
    [IO.Compression.ZipFile]::ExtractToDirectory($archive, (Split-Path $Wdk))
}
foreach ($file in @("$Wdk/Include/$version/km/portcls.h", "$Toolset/bin/Hostx64/x64/cl.exe", "$Sdk/Include/$version/shared/ks.h")) {
    if (-not (Test-Path -LiteralPath $file)) { throw "Missing build dependency: $file. Use -RestoreWdk or supply -Wdk/-Sdk/-Toolset." }
}
$source = Join-Path $projectRoot 'drivers/windows/Source'
$objects = Join-Path $projectRoot 'target/driver-x64/obj'
if (!$Package) { $Package = Join-Path $projectRoot 'dist/driver-x64' }
New-Item -ItemType Directory -Force -Path $objects,$package | Out-Null
$flags = @('/nologo','/c','/kernel','/std:c++17','/O2','/Zi','/GS','/GR-','/Zl','/W4','/WX','/D_AMD64_','/DAMD64','/D_WIN64','/D_WIN32','/DUNICODE','/D_UNICODE','/DPC_IMPLEMENTATION','/D_NEW_DELETE_OPERATORS_','/D_WIN32_WINNT=0x0A00','/DNTDDI_VERSION=0x0A000008',('/Fd' + (Join-Path $objects 'compile.pdb')))
foreach ($include in @("$Wdk/Include/$version/km", "$Wdk/Include/$version/km/crt", "$Sdk/Include/$version/shared", "$Toolset/include", "$source/Inc", "$source/Main", "$source/Filters", "$source/Utilities", "$projectRoot/drivers/windows/Shared")) { $flags += '/I' + $include }
$files = @('Main/adapter.cpp','Main/common.cpp','Main/basetopo.cpp','Main/mintopo.cpp','Main/minwavert.cpp','Main/minwavertstream.cpp','Main/NewDelete.cpp','Main/pcm_control.cpp','Filters/micarraytopo.cpp','Utilities/hw.cpp','Utilities/kshelper.cpp','Utilities/savedata.cpp')
$objFiles = @()
foreach ($file in $files) {
    $object = Join-Path $objects ([IO.Path]::GetFileNameWithoutExtension($file) + '.obj')
    & "$Toolset/bin/Hostx64/x64/cl.exe" @flags (Join-Path $source $file) ("/Fo" + $object)
    if ($LASTEXITCODE -ne 0) { throw "Driver compile failed: $file" }
    $objFiles += $object
}
$resource = Join-Path $objects 'version.res'
& "$Sdk/bin/$version/x64/rc.exe" /nologo ("/I$Sdk/Include/$version/um") ("/I$Sdk/Include/$version/shared") ("/fo$resource") (Join-Path $projectRoot 'drivers/windows/version.rc')
if ($LASTEXITCODE -ne 0) { throw 'Driver resource compilation failed' }
$driver = Join-Path $package 'OddlyMic.sys'
$linkFlags = @('/nologo','/driver','/subsystem:native,10.00','/entry:GsDriverEntry','/nodefaultlib','/machine:x64','/integritycheck','/dynamicbase','/nxcompat','/release','/debug:full',('/out:' + $driver),('/pdb:' + (Join-Path $objects 'OddlyMic.pdb')),('/libpath:' + "$Wdk/Lib/$version/km/x64"))
& "$Toolset/bin/Hostx64/x64/link.exe" @linkFlags @objFiles $resource ntoskrnl.lib hal.lib portcls.lib stdunk.lib libcntpr.lib BufferOverflowK.lib wdmsec.lib ks.lib
if ($LASTEXITCODE -ne 0) { throw 'Driver linking failed' }
Copy-Item -LiteralPath (Join-Path $projectRoot 'drivers/windows/OddlyMic.inf') -Destination $package
Copy-Item -LiteralPath (Join-Path $projectRoot 'drivers/windows/LICENSE') -Destination $package
$setup = Join-Path $package 'OddlyMicDriverSetup.exe'
& "$Toolset/bin/Hostx64/x64/cl.exe" /nologo /std:c++17 /EHsc /W4 /WX /O2 /MT /DUNICODE /D_UNICODE ("/I$Toolset/include") ("/I$Sdk/Include/$version/ucrt") ("/I$Sdk/Include/$version/um") ("/I$Sdk/Include/$version/shared") (Join-Path $projectRoot 'drivers/windows/tools/device_setup.cpp') ("/Fo$objects/device_setup.obj") ("/Fe$setup") /link ("/libpath:$Toolset/lib/x64") ("/libpath:$Sdk/Lib/$version/ucrt/x64") ("/libpath:$Sdk/Lib/$version/um/x64") "/manifestuac:level='requireAdministrator' uiAccess='false'" setupapi.lib newdev.lib cfgmgr32.lib
if ($LASTEXITCODE -ne 0) { throw 'Driver setup tool compilation failed' }
if (-not $SkipCatalog) {
    & "$Wdk/bin/$version/x86/Inf2Cat.exe" ("/driver:$package") /os:10_VB_X64,10_NI_X64 /uselocaltime
    if ($LASTEXITCODE -ne 0) { throw 'Driver package/catalog validation failed' }
}
Write-Host "Built $driver. Development package is unsigned; kernel installation/validation is a separate step."
