param(
    [Parameter(Mandatory)][string]$Serial,
    [string]$Sdk='D:/Android/Sdk',
    [Parameter(Mandatory)][string]$ResultPath
)
$ErrorActionPreference='Stop'
$adb=Join-Path $Sdk 'platform-tools/adb.exe'
$env:JAVA_TOOL_OPTIONS='-Dfile.encoding=UTF-8 -Dsun.stdout.encoding=UTF-8 -Dsun.stderr.encoding=UTF-8'
New-Item -ItemType Directory -Path $ResultPath -Force | Out-Null
$events=[Collections.Generic.List[string]]::new()
function Adb([string[]]$Arguments) {
    $value=& $adb -s $Serial @Arguments
    if($LASTEXITCODE -ne 0){throw ('ADB failed: '+$Arguments[0])}
    return $value
}
function Controls {
    $data=android layout --device $Serial --flat --no-idle | ConvertFrom-Json
    if($LASTEXITCODE -ne 0){throw 'Cannot inspect Android UI'}
    # Return only this application's controls; never log system notifications or keys.
    return @($data | Where-Object { $_.'window-title' -eq 'OddlyMic' } | ForEach-Object { $_.content })
}
function Tap([string]$Text) {
    $found=@(Controls | Where-Object { $_.text -eq $Text -and $_.interactions -contains 'CLICKABLE' })
    if($found.Count -ne 1){throw ('Required control not visible: '+$Text)}
    $coords=$found[0].center.Trim('[',']').Split(',')
    $null=Adb @('shell','input','tap',$coords[0],$coords[1])
}
function Wait-View([string]$Text) {
    $deadline=[DateTime]::UtcNow.AddSeconds(8)
    do {
        $view=Controls
        if(@($view | Where-Object { $_.text -eq $Text }).Count -eq 1){return $view}
        Start-Sleep -Milliseconds 250
    } while([DateTime]::UtcNow -lt $deadline)
    throw ('Android screen did not become ready: '+$Text)
}
function State([string]$Name) { return (Adb @('shell','run-as','dev.oddlymic','cat',('files/'+$Name))) -join "`n" }
function Running { return ((Adb @('shell','dumpsys','activity','services','dev.oddlymic')) -join "`n") -match 'isForeground=true' }
function Read-CaptureProgress {
    # A fresh installation can have no status file until the first report.
    $value = (& $adb -s $Serial shell run-as dev.oddlymic cat files/status 2>$null) -join ' '
    if ($LASTEXITCODE -eq 0 -and $value -match 'captured=([0-9]+) recoveries=([0-9]+) session=([0-9a-f-]{36})$') {
        return [pscustomobject]@{ Frames=[long]$Matches[1]; Recoveries=$Matches[2]; Session=$Matches[3] }
    }
}
function Wait-Capture($Attempt) {
    $deadline=[DateTime]::UtcNow.AddSeconds(12)
    $first=$null
    do {
        Start-Sleep -Milliseconds 250
        $value=Read-CaptureProgress
        if (!$value -or $value.Session -eq $Attempt.Previous) { continue }
        if (!$Attempt.Session) { $Attempt.Session=$value.Session; $first=$value.Frames; continue }
        if ($value.Session -ne $Attempt.Session) { throw 'Capture session changed during test' }
        if ($value.Frames -gt 100 -and $value.Frames -gt $first) {
            return "captured=$($value.Frames) recoveries=$($value.Recoveries)"
        }
    } while([DateTime]::UtcNow -lt $deadline)
    throw 'No fresh capture progress. Use the debug build with session identifiers.'
}
function Test-OwnedCapture($Attempt) {
    if (!$Attempt -or !$Attempt.Started -or !$Attempt.Session -or !(Running)) { return $false }
    $progress = Read-CaptureProgress
    return ($null -ne $progress -and $progress.Session -ne $Attempt.Previous -and
        $progress.Session -eq $Attempt.Session)
}
function Record([string]$Text) { $events.Add($Text); Write-Output $Text }
$attempt=$null
try {
    if(Running){throw 'Stop the existing microphone session before this test'}
    if((State desired).Trim() -ne 'off'){throw 'Test requires explicitly stopped intent'}
    $permission=(Adb @('shell','dumpsys','package','dev.oddlymic')) -join "`n"
    if ($permission -notmatch 'versionCode=(\d+)' -or [int]$Matches[1] -lt 21) {throw 'This test requires a debug APK with capture session identifiers (versionCode 21+)'}
    if($permission -notmatch 'android.permission.RECORD_AUDIO: granted=true'){throw 'User microphone permission is required; test does not grant permissions'}
    $null=Adb @('shell','am','start','-n','dev.oddlymic/.MainActivity')
    $view=Wait-View '静音（保持连接，仅发送静音）'
    $mute=@($view | Where-Object { $_.text -eq '静音（保持连接，仅发送静音）' })
    if($mute.Count -ne 1 -or $mute[0].state -notcontains 'CHECKED'){throw 'Enable mute on the phone before running this test'}
    foreach($cycle in 1..3) {
        if ((Running) -or (State desired).Trim() -ne 'off') { throw 'Session already active before cycle' }
        $previous=Read-CaptureProgress
        $attempt=@{ Previous=if ($previous) { $previous.Session } else { $null }; Session=$null; Started=$false }
        Tap '开始连接'
        $attempt.Started=$true
        $capture=Wait-Capture $attempt
        if(!(Test-OwnedCapture $attempt)){throw 'Capture was replaced or has no foreground service'}
        Record ('Cycle '+$cycle+' capture: '+$capture)
        Tap '停止录音和自动连接'
        $deadline=[DateTime]::UtcNow.AddSeconds(5)
        while((Running) -and [DateTime]::UtcNow -lt $deadline){Start-Sleep -Milliseconds 100}
        if((Running) -or (State desired).Trim() -ne 'off'){throw 'Stop failed to remove service or recovery intent'}
        $attempt=$null
        Record ('PASS: UI start/stop cycle '+$cycle)
    }
    # A cold launch with the Root resume flag must still respect a persisted stop.
    if ((Running) -or (State desired).Trim() -ne 'off') { throw 'Cold restart skipped because a session is active' }
    $null=Adb @('shell','am','force-stop','dev.oddlymic')
    $null=Adb @('shell','am','start','-n','dev.oddlymic/.MainActivity','--ez','root_resume','true')
    Start-Sleep -Seconds 2
    if((Running) -or (State desired).Trim() -ne 'off'){throw 'Cold resume ignored stopped intent'}
    Record 'PASS: cold Root-resume intent cannot revive a stopped microphone'
    $mute=@(Wait-View '静音（保持连接，仅发送静音）' | Where-Object { $_.text -eq '静音（保持连接，仅发送静音）' })
    if($mute.Count -ne 1 -or $mute[0].state -notcontains 'CHECKED'){throw 'Mute did not survive process restart'}
    Record 'PASS: mute persisted across process restart'
} catch {
    Record ('FAIL: '+$_.Exception.Message)
    throw
} finally {
    # Preflight and a replacement session must never trigger cleanup.
    if(Test-OwnedCapture $attempt) {
        try { Tap '停止录音和自动连接' }
        catch {
            if (!(Test-OwnedCapture $attempt)) { throw 'Session changed; fallback cancelled' }
            $null=Adb @('shell','run-as','dev.oddlymic','rm','-f','files/desired','files/desired.bak','files/desired.new')
            $null=Adb @('shell','am','force-stop','dev.oddlymic')
            Record 'Fallback: removed this app recovery marker and force-stopped it'
        }
    }
    [IO.File]::WriteAllLines((Join-Path $ResultPath 'phone-lifecycle.log'),$events,[Text.UTF8Encoding]::new($false))
}
