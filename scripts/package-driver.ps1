param(
    [string]$Package = (Join-Path (Split-Path $PSScriptRoot -Parent) 'dist/driver-x64'),
    [string]$Client = (Join-Path (Split-Path $PSScriptRoot -Parent) 'dist/OddlyMic.exe'),
    # Supply only after checking this exact binary in the designated test VM.
    [string]$VerifiedClientVersion
)
$ErrorActionPreference = 'Stop'
$projectRoot = Split-Path $PSScriptRoot -Parent
$manifestPath = Join-Path $Package 'manifest.json'
$manifest = Get-Content -LiteralPath $manifestPath -Raw | ConvertFrom-Json
foreach ($entry in $manifest.files) {
    $file = Join-Path $Package $entry.name
    if ((Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash -ne $entry.sha256) { throw "Changed after signing: $($entry.name). Re-run sign-driver-test.ps1." }
}
if ($VerifiedClientVersion) { $version = 'oddlymic-desktop ' + $VerifiedClientVersion }
else {
    $version = & $Client --version
    if ($LASTEXITCODE -ne 0) { throw 'Client version check failed' }
}
if ($version -notmatch '^oddlymic-desktop (0\.[0-9]+\.[0-9]+)$') { throw 'Build a versioned OddlyMic desktop client before packaging.' }
Copy-Item -LiteralPath $Client -Destination (Join-Path $Package 'OddlyMic.exe') -Force
Copy-Item -LiteralPath (Join-Path $projectRoot 'drivers/windows/README.md'),(Join-Path $projectRoot 'drivers/windows/NOTICE.md'),(Join-Path $projectRoot 'docs/DRIVER-ABI.md') -Destination $Package
Copy-Item -LiteralPath (Join-Path $projectRoot 'LICENSE') -Destination (Join-Path $Package 'LICENSE-Rust.txt')
$manifest | Add-Member -NotePropertyName client_version -NotePropertyValue $version -Force
$manifest.files = @(Get-ChildItem -LiteralPath $Package -File | Where-Object { $_.Name -ne 'manifest.json' } | Sort-Object Name | ForEach-Object {
    [ordered]@{ name=$_.Name; bytes=$_.Length; sha256=(Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash }
})
$manifest | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath $manifestPath -Encoding utf8
$archive = Join-Path $projectRoot 'dist/OddlyMic-driver-x64-test.zip'
Compress-Archive -LiteralPath (Get-ChildItem -LiteralPath $Package -File).FullName -DestinationPath $archive -Force
Write-Host "Created $archive"
Get-FileHash -LiteralPath $archive -Algorithm SHA256
