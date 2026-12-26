param([string]$Serial, [int]$Port = 48763)
$ErrorActionPreference = 'Stop'
if ($Port -lt 1 -or $Port -gt 65535) { throw 'Port must be 1..65535' }
$adb = if ($env:ANDROID_HOME) { Join-Path $env:ANDROID_HOME 'platform-tools/adb.exe' } else { (Get-Command adb).Source }
$arguments = @()
if ($Serial) { $arguments += @('-s', $Serial) }
& $adb @arguments reverse "tcp:$Port" "tcp:$Port"
if ($LASTEXITCODE -ne 0) { throw 'ADB reverse failed. Connect one phone and accept its USB debugging dialog.' }
Write-Host "USB forwarding ready. Use 127.0.0.1:$Port in the Android app. Repeat after cable reconnect/reboot."
