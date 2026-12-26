param([switch]$VersionedOnly)
$ErrorActionPreference = 'Stop'
$projectRoot = Split-Path $PSScriptRoot -Parent
$moduleFiles = @('module.prop', 'service.sh', 'watchdog.sh', 'watchdog-state.sh', 'watchdog-control.sh', 'customize.sh', 'uninstall.sh', 'install-transaction.sh', 'directory-exchange')
foreach ($name in $moduleFiles) {
    if (!(Test-Path -LiteralPath (Join-Path $projectRoot "root-module/$name") -PathType Leaf)) {
        throw "Missing root-module/$name. Build scripts/build-root-helper.ps1 before packaging."
    }
}
$helper = [IO.File]::ReadAllBytes((Join-Path $projectRoot 'root-module/directory-exchange'))
if ($helper.Length -lt 64 -or $helper[0] -ne 0x7f -or [Text.Encoding]::ASCII.GetString($helper,1,3) -ne 'ELF' -or $helper[4] -ne 2 -or $helper[5] -ne 1 -or [BitConverter]::ToUInt16($helper,18) -ne 183) { throw 'Root delivery requires the ARM64 helper' }
$dist = Join-Path $projectRoot 'dist'
New-Item -ItemType Directory -Force -Path $dist | Out-Null
# ZipArchive ensures portable forward-slash entry names on Windows.
$versionLine = Get-Content -LiteralPath (Join-Path $projectRoot 'root-module/module.prop') | Where-Object { $_ -match '^version=' }
$version = ($versionLine -replace '^version=', '').Trim()
if ($version -notmatch '^\d+\.\d+\.\d+$') { throw 'Invalid root module version' }
$path = Join-Path $dist ("OddlyMic-root-module-$version.zip")
$file = [IO.File]::Open($path, [IO.FileMode]::Create)
$zip = [IO.Compression.ZipArchive]::new($file, [IO.Compression.ZipArchiveMode]::Create)
try {
    foreach ($name in $moduleFiles) {
        $entry = $zip.CreateEntry($name)
        $stream = $entry.Open()
        try {
            $bytes = [IO.File]::ReadAllBytes((Join-Path $projectRoot "root-module/$name"))
            $stream.Write($bytes, 0, $bytes.Length)
        } finally { $stream.Dispose() }
    }
} finally { $zip.Dispose(); $file.Dispose() }
if (!$VersionedOnly) { Copy-Item -LiteralPath $path -Destination (Join-Path $dist 'OddlyMic-root-module.zip') }
Write-Host "Created $path (install through the root manager, not recovery)."
