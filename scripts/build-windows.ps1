param([switch]$VersionedOnly)
$ErrorActionPreference = 'Stop'
$projectRoot = Split-Path $PSScriptRoot -Parent
$cargo = Join-Path $env:USERPROFILE '.cargo/bin/cargo.exe'
if (-not (Test-Path $cargo)) { $cargo = (Get-Command cargo -ErrorAction Stop).Source }
Push-Location $projectRoot
try {
    . (Join-Path $PSScriptRoot 'codec-build-environment.ps1')
    Set-OddlyMicCodecBuildEnvironment
    & $cargo build --locked -p oddlymic-desktop --release -j 1
    if ($LASTEXITCODE -ne 0) { throw 'Windows build failed' }
    New-Item -ItemType Directory -Force -Path 'dist' | Out-Null
    # Read Cargo metadata so host builds never execute the Windows application.
    $metadata = & $cargo metadata --locked --offline --no-deps --format-version 1 | ConvertFrom-Json
    if ($LASTEXITCODE -ne 0) { throw 'Cannot read desktop metadata' }
    $desktop = @($metadata.packages | Where-Object name -eq 'oddlymic-desktop')
    if ($desktop.Count -ne 1 -or $desktop[0].version -notmatch '^[0-9]+\.[0-9]+\.[0-9]+$') { throw 'Cannot determine desktop version' }
    $versioned = "dist/OddlyMic-$($desktop[0].version).exe"
    Copy-Item -LiteralPath 'target/release/oddlymic.exe' -Destination $versioned -Force
    Write-Host "Created $versioned"
    if (!$VersionedOnly) {
        Copy-Item -LiteralPath $versioned -Destination 'dist/OddlyMic.exe' -Force
        Write-Host 'Created dist/OddlyMic.exe'
    }
} finally { Pop-Location }
