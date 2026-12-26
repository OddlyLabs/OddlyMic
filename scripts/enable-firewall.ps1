# Run manually from an elevated PowerShell when LAN access is desired.
param([string]$Executable = (Join-Path (Split-Path $PSScriptRoot -Parent) 'dist/OddlyMic.exe'), [int]$Port = 48763, [switch]$Udp, [switch]$Discovery, [switch]$Remove)
$ErrorActionPreference = 'Stop'
$name = 'OddlyMic LAN microphone'
if ($Remove) {
    Get-NetFirewallRule -DisplayName $name -ErrorAction SilentlyContinue | Remove-NetFirewallRule
    return
}
$program = (Resolve-Path -LiteralPath $Executable).Path
if ($Port -lt 1 -or $Port -gt 65535) { throw 'Port must be 1..65535' }
Get-NetFirewallRule -DisplayName $name -ErrorAction SilentlyContinue | Remove-NetFirewallRule
New-NetFirewallRule -DisplayName $name -Direction Inbound -Action Allow -Protocol TCP -LocalPort $Port -Program $program -Profile Private -RemoteAddress LocalSubnet | Out-Null
if ($Udp) { New-NetFirewallRule -DisplayName $name -Direction Inbound -Action Allow -Protocol UDP -LocalPort $Port -Program $program -Profile Private -RemoteAddress LocalSubnet | Out-Null }
if ($Discovery) { New-NetFirewallRule -DisplayName $name -Direction Inbound -Action Allow -Protocol UDP -LocalPort 48764 -Program $program -Profile Private -RemoteAddress LocalSubnet | Out-Null }
Write-Host 'OddlyMic allowed on the private local network.'
