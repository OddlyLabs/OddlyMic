param([switch]$Check)
$ErrorActionPreference = 'Stop'
$dist = Join-Path (Split-Path $PSScriptRoot -Parent) 'dist'
$manifest = Join-Path $dist 'SHA256SUMS.txt'
$files = @(Get-ChildItem -LiteralPath $dist -File | Where-Object { $_.Extension -in '.apk','.exe','.zip' } | Sort-Object Name)
if (!$files.Count) { throw "No packages in $dist" }
$lines = foreach ($file in $files) {
    $hash = (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash
    "$hash  $($file.Name)"
}
$expected = ($lines -join [char]10) + [char]10
if ($Check) {
    if ([IO.File]::ReadAllText($manifest).Replace([string][char]13,'') -cne $expected) {
        throw 'Release package list or content differs from SHA256SUMS.txt'
    }
} else {
    $temp = "$manifest.$([guid]::NewGuid()).tmp"
    [IO.File]::WriteAllText($temp, $expected, [Text.UTF8Encoding]::new($false))
    [IO.File]::Move($temp, $manifest, $true)
}
Write-Output "SHA-256 manifest covers $($files.Count) distribution packages."
