# Shared discovery for local Build Tools and GitHub's Visual Studio runner images.
function Get-OddlyMicWindowsBuildEnvironment {
    param(
        [string]$Toolset,
        [string]$Sdk = 'C:/Program Files (x86)/Windows Kits/10',
        [string]$SdkVersion = '10.0.26100.0'
    )
    $ErrorActionPreference = 'Stop'
    if (!$Toolset) {
        $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio/Installer/vswhere.exe'
        if (!(Test-Path -LiteralPath $vswhere)) { throw 'Install Visual Studio or Build Tools with the C++ x64 toolset, or supply -Toolset.' }
        $installation = & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
        if ($LASTEXITCODE -ne 0 -or !$installation) { throw 'No Visual Studio C++ x64 installation found.' }
        $toolsRoot = Join-Path ($installation | Select-Object -First 1) 'VC/Tools/MSVC'
        $candidate = Get-ChildItem -LiteralPath $toolsRoot -Directory |
            Where-Object { Test-Path -LiteralPath (Join-Path $_.FullName 'bin/Hostx64/x64/cl.exe') } |
            Sort-Object { [version]$_.Name } -Descending | Select-Object -First 1
        if (!$candidate) { throw 'No usable MSVC x64 compiler found.' }
        $Toolset = $candidate.FullName
    }
    foreach ($file in @("$Toolset/bin/Hostx64/x64/cl.exe", "$Sdk/Include/$SdkVersion/shared/ks.h", "$Sdk/Lib/$SdkVersion/um/x64/setupapi.lib")) {
        if (!(Test-Path -LiteralPath $file)) { throw "Missing build dependency: $file. Install Windows SDK $SdkVersion and the MSVC x64 tools." }
    }
    [pscustomobject]@{ Toolset = $Toolset; Sdk = $Sdk; SdkVersion = $SdkVersion }
}
