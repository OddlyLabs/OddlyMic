param(
    [string]$Package = (Join-Path (Split-Path $PSScriptRoot -Parent) 'dist/driver-x64'),
    [string]$Wdk = (Join-Path (Split-Path $PSScriptRoot -Parent) '.tools/wdk-x64/c'),
    [string]$Sdk = 'C:/Program Files (x86)/Windows Kits/10'
)
$ErrorActionPreference = 'Stop'
$version = '10.0.26100.0'
$subject = 'CN=OddlyMic Development Driver'
$certificate = Get-ChildItem Cert:/CurrentUser/My -CodeSigningCert | Where-Object { $_.Subject -eq $subject -and $_.HasPrivateKey -and $_.NotAfter -gt (Get-Date).AddDays(7) } | Select-Object -First 1
if (-not $certificate) {
    $certificate = New-SelfSignedCertificate -Type CodeSigningCert -Subject $subject -CertStoreLocation Cert:/CurrentUser/My -KeyAlgorithm RSA -KeyLength 3072 -HashAlgorithm SHA256 -KeyExportPolicy NonExportable -NotAfter (Get-Date).AddYears(1)
}
$signTool = Join-Path $Sdk "bin/$version/x64/signtool.exe"
foreach ($name in @('OddlyMic.sys', 'OddlyMicDriverSetup.exe')) {
    & $signTool sign /fd SHA256 /s My /sha1 $certificate.Thumbprint (Join-Path $Package $name)
    if ($LASTEXITCODE -ne 0) { throw "Test signing failed: $name" }
}
# Signing the SYS changes its hash: regenerate the catalog before signing it.
& "$Wdk/bin/$version/x86/Inf2Cat.exe" ("/driver:$Package") /os:10_VB_X64,10_NI_X64 /uselocaltime
if ($LASTEXITCODE -ne 0) { throw 'Catalog validation failed after SYS signing' }
& $signTool sign /fd SHA256 /s My /sha1 $certificate.Thumbprint (Join-Path $Package 'OddlyMic.cat')
if ($LASTEXITCODE -ne 0) { throw 'Test catalog signing failed' }
Export-Certificate -Cert $certificate -FilePath (Join-Path $Package 'OddlyMic-Development.cer') -Type CERT | Out-Null
foreach ($name in @('OddlyMic.sys','OddlyMic.cat','OddlyMicDriverSetup.exe')) {
    $signature = Get-AuthenticodeSignature -LiteralPath (Join-Path $Package $name)
    if ($signature.SignerCertificate.Thumbprint -ne $certificate.Thumbprint -or $signature.Status -eq 'HashMismatch' -or $signature.Status -eq 'NotSigned') { throw "Signature inspection failed: $name" }
}
$manifest = [ordered]@{
    purpose = 'Development test signing only; not Microsoft production signing'
    certificate_subject = $certificate.Subject
    certificate_thumbprint = $certificate.Thumbprint
    certificate_expires = $certificate.NotAfter.ToUniversalTime().ToString('o')
    files = @(Get-ChildItem -LiteralPath $Package -File | Where-Object { $_.Extension -in '.sys','.cat','.inf','.exe','.cer' } | ForEach-Object {
        [ordered]@{ name = $_.Name; bytes = $_.Length; sha256 = (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash }
    })
}
$manifest | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath (Join-Path $Package 'manifest.json') -Encoding utf8
Write-Host "Created development signatures with certificate $($certificate.Thumbprint)."
Write-Host 'Certificate is stored in CurrentUser/My. Trust stores and boot settings were not modified.'
