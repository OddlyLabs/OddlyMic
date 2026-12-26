param([switch]$Remove)
$ErrorActionPreference = 'Stop'
$startup = [Environment]::GetFolderPath('Startup')
$shortcut = Join-Path $startup 'OddlyMic.lnk'
if ($Remove) {
    if (Test-Path -LiteralPath $shortcut) { Remove-Item -LiteralPath $shortcut }
    return
}
$executable = (Resolve-Path -LiteralPath (Join-Path (Split-Path $PSScriptRoot -Parent) 'dist/OddlyMic.exe')).Path
$shell = New-Object -ComObject WScript.Shell
$link = $shell.CreateShortcut($shortcut)
$link.TargetPath = $executable
$link.Arguments = 'gui --auto-start'
$link.WorkingDirectory = Split-Path $executable -Parent
$link.Save()
Write-Host 'OddlyMic will open and receive at your next Windows sign-in, using saved settings.'
