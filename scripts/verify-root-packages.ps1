param(
    [Parameter(Mandatory)][string]$Apk,
    [Parameter(Mandatory)][string]$ModuleZip
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
Add-Type -AssemblyName System.IO.Compression.FileSystem
$projectRoot = Split-Path $PSScriptRoot -Parent
$moduleFiles = @('module.prop', 'service.sh', 'watchdog.sh', 'watchdog-state.sh', 'watchdog-control.sh', 'customize.sh', 'uninstall.sh', 'install-transaction.sh', 'directory-exchange')
$apkFiles = @($moduleFiles) + @('install-local.sh', 'status.sh')
$helper = [IO.File]::ReadAllBytes((Join-Path $projectRoot 'root-module/directory-exchange'))
if ($helper.Length -lt 64 -or $helper[0] -ne 0x7f -or [Text.Encoding]::ASCII.GetString($helper,1,3) -ne 'ELF' -or $helper[4] -ne 2 -or $helper[5] -ne 1 -or [BitConverter]::ToUInt16($helper,18) -ne 183) {
    throw 'Root helper must be a 64-bit little-endian ARM64 ELF executable'
}

function Assert-ArchiveSources([string]$Path, [string]$Prefix, [string[]]$Names, [bool]$Exact) {
    $archive = [IO.Compression.ZipFile]::OpenRead((Resolve-Path -LiteralPath $Path).Path)
    try {
        if ($Exact -and $archive.Entries.Count -ne $Names.Count) {
            throw "Unexpected module archive entry count: $Path"
        }
        foreach ($name in $Names) {
            $entryName = "$Prefix$name"
            $entries = @($archive.Entries | Where-Object { $_.FullName -ceq $entryName })
            if ($entries.Count -ne 1) { throw "Expected exactly one entry: $entryName in $Path" }
            $source = Join-Path $projectRoot "root-module/$name"
            $expected = (Get-FileHash -LiteralPath $source -Algorithm SHA256).Hash
            $hash = [Security.Cryptography.SHA256]::Create()
            $stream = $entries[0].Open()
            try { $actual = [BitConverter]::ToString($hash.ComputeHash($stream)).Replace('-', '') }
            finally { $stream.Dispose(); $hash.Dispose() }
            if ($actual -cne $expected) { throw "Packaged file differs from source: $entryName in $Path" }
            [pscustomobject]@{ entry = $entryName; sha256 = $actual; bytes = $entries[0].Length }
        }
    } finally { $archive.Dispose() }
}

foreach ($name in $apkFiles | Where-Object { $_.EndsWith('.sh') }) {
    $bytes = [IO.File]::ReadAllBytes((Join-Path $projectRoot "root-module/$name"))
    if ($bytes -contains 13 -or $bytes.Length -eq 0 -or $bytes[0] -ne 35 -or $bytes[-1] -ne 10) {
        throw "Shell source requires LF, a shebang, no BOM and a final newline: $name"
    }
}
$rootEntries = @(Assert-ArchiveSources $ModuleZip '' $moduleFiles $true)
$apkEntries = @(Assert-ArchiveSources $Apk 'assets/' $apkFiles $false)
[pscustomobject]@{
    verifiedAtUtc = [DateTimeOffset]::UtcNow.ToString('o')
    scope = 'Package bytes match current source. This is not an installed module or device lifecycle test.'
    apk = [pscustomobject]@{
        path = (Resolve-Path -LiteralPath $Apk).Path
        sha256 = (Get-FileHash -LiteralPath $Apk -Algorithm SHA256).Hash
        entries = $apkEntries
    }
    moduleZip = [pscustomobject]@{
        path = (Resolve-Path -LiteralPath $ModuleZip).Path
        sha256 = (Get-FileHash -LiteralPath $ModuleZip -Algorithm SHA256).Hash
        entries = $rootEntries
    }
} | ConvertTo-Json -Depth 5
