# Exercise the actual script flow with a fake phone. No Android SDK or device required.
$ErrorActionPreference = 'Stop'
$path = Join-Path $PSScriptRoot 'test-android-lifecycle.ps1'
$tokens=$null
$errors=$null
$ast=[System.Management.Automation.Language.Parser]::ParseFile($path,[ref]$tokens,[ref]$errors)
if ($errors) { throw $errors[0] }
$statements = $ast.EndBlock.Statements
foreach ($name in 'Wait-Capture','Test-OwnedCapture') {
    $definition = $statements | Where-Object { $_ -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $_.Name -eq $name }
    . ([scriptblock]::Create($definition.Extent.Text))
}
function Running { return $true }
function Read-CaptureProgress { return $sample }
function Record($Text) { $events.Add($Text) }
function Tap($Text) { $actions.Add($Text) }
function Adb($Arguments) { $actions.Add($Arguments -join ' ') }
$events=[Collections.Generic.List[string]]::new()
$actions=[Collections.Generic.List[string]]::new()
$ResultPath=Join-Path ([IO.Path]::GetTempPath()) ('oddlymic-guard-'+[guid]::NewGuid())
New-Item -ItemType Directory -Path $ResultPath | Out-Null
try {
    $attempt=$null
    $flow=$statements[-1]
    if ($flow -isnot [System.Management.Automation.Language.TryStatementAst]) { throw 'Missing lifecycle flow' }
    try { & ([scriptblock]::Create($flow.Extent.Text)); throw 'Preflight did not fail' }
    catch { if ($_.Exception.Message -notlike 'Stop the existing*') { throw } }
    if ($actions.Count -ne 0) { throw 'Preflight changed an existing session' }
    $attempt=@{Previous='old';Session='ours';Started=$true}
    foreach ($id in 'old','other','ours') {
        $sample=@{Session=$id}
        if ((Test-OwnedCapture $attempt) -ne ($id -eq 'ours')) { throw "Incorrect cleanup decision: $id" }
    }
    $attempt.Session=$null
    if (Test-OwnedCapture $attempt) { throw 'Unidentified capture was claimed' }
    $samples = [Collections.Generic.Queue[object]]::new()
    $samples.Enqueue(@{ Session='old'; Frames=999 })
    foreach ($count in 150,150,151) { $samples.Enqueue(@{ Session='ours'; Frames=$count; Recoveries=0 }) }
    function Read-CaptureProgress { return $samples.Dequeue() }
    if ((Wait-Capture $attempt) -ne 'captured=151 recoveries=0' -or $samples.Count) { throw 'Stale or frozen counter accepted' }
    $samples.Enqueue(@{Session='other';Frames=900})
    try { Wait-Capture $attempt; throw 'Session change ignored' }
    catch { if ($_.Exception.Message -ne 'Capture session changed during test') { throw } }
    Write-Output 'PASS: preflight, ownership, stale and frozen counters, replacement capture'
} finally {
    $log = Join-Path $ResultPath 'phone-lifecycle.log'
    if (Test-Path -LiteralPath $log) { Remove-Item -LiteralPath $log }
    [IO.Directory]::Delete($ResultPath)
}
