param(
    [Parameter(Mandatory)][string]$Client,
    [Parameter(Mandatory)][string]$ResultPath
)
$ErrorActionPreference = 'Stop'
if ((Get-CimInstance Win32_ComputerSystem).Manufacturer -notmatch 'VMware') { throw 'VMware guest only' }
New-Item -ItemType Directory -Force -Path $ResultPath | Out-Null
$keyFile = Join-Path $ResultPath 'temporary-test.key'
$server = $null
$blocker = $null
$failed = $false
function Wait-Log([Diagnostics.Process]$Process, [string]$Path, [string]$Pattern) {
    $deadline = [DateTime]::UtcNow.AddSeconds(15)
    do {
        if ((Test-Path -LiteralPath $Path) -and (Get-Content -LiteralPath $Path -Raw) -match $Pattern) { return $Matches }
        if ($Process.HasExited) { throw ('Process exited before log pattern: ' + $Pattern) }
        if ([DateTime]::UtcNow -gt $deadline) { throw ('Log timeout: ' + $Pattern) }
        Start-Sleep -Milliseconds 100
    } while ($true)
}
function Finish([Diagnostics.Process]$Process) {
    if (!$Process.WaitForExit(20000)) { throw 'Receiver exit timeout' }
    $Process.WaitForExit()
    $Process.Refresh()
    if ($null -eq $Process.ExitCode -or $Process.ExitCode -ne 0) { throw ('Receiver exit: ' + $Process.ExitCode) }
}
function Check-Wav([string]$Path, [bool]$Silent) {
    $reader = [IO.BinaryReader]::new([IO.File]::OpenRead($Path))
    try {
        if ([Text.Encoding]::ASCII.GetString($reader.ReadBytes(4)) -ne 'RIFF') { throw 'Missing RIFF' }
        $null = $reader.ReadUInt32()
        if ([Text.Encoding]::ASCII.GetString($reader.ReadBytes(4)) -ne 'WAVE') { throw 'Missing WAVE' }
        $samples = 0; $sum = 0.0; $peak = 0
        $formatOk = $false
        while ($reader.BaseStream.Position + 8 -le $reader.BaseStream.Length) {
            $id = [Text.Encoding]::ASCII.GetString($reader.ReadBytes(4))
            $length = $reader.ReadUInt32()
            $end = $reader.BaseStream.Position + $length
            if ($end -gt $reader.BaseStream.Length) { throw 'Truncated WAV' }
            if ($id -eq 'fmt ') {
                $tag=$reader.ReadUInt16(); $channels=$reader.ReadUInt16(); $rate=$reader.ReadUInt32()
                $null=$reader.ReadUInt32(); $null=$reader.ReadUInt16(); $bits=$reader.ReadUInt16()
                $formatOk = $tag -eq 1 -and $channels -eq 1 -and $rate -eq 48000 -and $bits -eq 16
            } elseif ($id -eq 'data') {
                while ($reader.BaseStream.Position + 2 -le $end) {
                    $value=[int]$reader.ReadInt16(); $sum += [double]$value * $value
                    $peak=[Math]::Max($peak, [Math]::Abs($value)); $samples++
                }
            }
            $reader.BaseStream.Position = $end + ($length % 2)
        }
        if (!$formatOk -or $samples -ne 96000) { throw "Unexpected WAV format/sample count: $samples" }
        $rms=[Math]::Sqrt($sum / $samples)
        if ($Silent) {
            if ($peak -ne 0) { throw "Mute leaked PCM: peak=$peak" }
        } elseif ($rms -lt 2800 -or $rms -gt 2850 -or $peak -gt 4001) { throw "50% gain mismatch: rms=$rms peak=$peak" }
        Write-Output "PCM verified: samples=$samples rms=$rms peak=$peak"
    } finally { $reader.Dispose() }
}
Start-Transcript -LiteralPath (Join-Path $ResultPath 'Features.log') -Force | Out-Null
try {
    $version = & $Client --version
    if ($LASTEXITCODE -ne 0 -or $version -ne 'oddlymic-desktop 0.5.0') { throw 'Unexpected client version' }
    Write-Output $version
    Write-Output ('Client SHA256: ' + (Get-FileHash -LiteralPath $Client -Algorithm SHA256).Hash)
    & $Client keygen --out $keyFile
    if ($LASTEXITCODE -ne 0) { throw 'Key generation failed' }
    foreach ($mode in @('tcp','udp')) {
        foreach ($mute in @($false,$true)) {
            $name = $mode + $(if ($mute) { '-mute' } else { '-gain' })
            $out = Join-Path $ResultPath ($name + '.log')
            $err = Join-Path $ResultPath ($name + '-error.log')
            $wav = Join-Path $ResultPath ($name + '.wav')
            # The intentionally missing endpoint exercises the same retry helper as GUI.
            $arguments = 'receive --bind 127.0.0.1:0 --device OddlyMic_missing_test_endpoint --gain 50 --key-file "' + $keyFile + '" --wav "' + $wav + '" --seconds 8'
            if ($mode -eq 'udp') { $arguments += ' --udp' }
            if ($mute) { $arguments += ' --muted' }
            $server=Start-Process -FilePath $Client -ArgumentList $arguments -PassThru -WindowStyle Hidden -RedirectStandardOutput $out -RedirectStandardError $err
            $processHandle=$server.Handle
            $ready=Wait-Log $server $out 'Listening on (127\.0\.0\.1:[0-9]+)'
            $send=@('test-tone','--host',$ready[1],'--key-file',$keyFile,'--seconds','2')
            if ($mode -eq 'udp') { $send += '--udp' }
            & $Client @send
            if ($LASTEXITCODE -ne 0) { throw 'Synthetic sender failed' }
            Finish $server
            $server=$null
            if ((Get-Content -LiteralPath $err -Raw) -notmatch 'Audio device unavailable; receiving continues') { throw 'Output retry was not exercised' }
            Check-Wav $wav $mute
            Write-Output ('PASS: release ' + $name + ', with output unavailable')
        }
    }

    # Hold the real driver's single-writer slot, then release only our blocker.
    $blockOut=Join-Path $ResultPath 'blocker.log'
    $blockErr=Join-Path $ResultPath 'blocker-error.log'
    $arguments='receive --bind 127.0.0.1:0 --native-driver --key-file "'+$keyFile+'" --seconds 60'
    $blocker=Start-Process -FilePath $Client -ArgumentList $arguments -PassThru -WindowStyle Hidden -RedirectStandardOutput $blockOut -RedirectStandardError $blockErr
    $processHandle=$blocker.Handle
    $null=Wait-Log $blocker $blockOut 'Audio output connected'
    $out=Join-Path $ResultPath 'native-recovery.log'; $err=Join-Path $ResultPath 'native-recovery-error.log'
    $wav=Join-Path $ResultPath 'native-recovery.wav'
    $arguments='receive --bind 127.0.0.1:0 --native-driver --gain 50 --key-file "'+$keyFile+'" --wav "'+$wav+'" --seconds 12'
    $server=Start-Process -FilePath $Client -ArgumentList $arguments -PassThru -WindowStyle Hidden -RedirectStandardOutput $out -RedirectStandardError $err
    $processHandle=$server.Handle
    $ready=Wait-Log $server $out 'Listening on (127\.0\.0\.1:[0-9]+)'
    $null=Wait-Log $server $err 'Audio device unavailable'
    & $Client test-tone --host $ready[1] --key-file $keyFile --seconds 2
    if ($LASTEXITCODE -ne 0) { throw 'Sender failed while driver unavailable' }
    Stop-Process -Id $blocker.Id
    $blocker.WaitForExit(); $blocker=$null
    $null=Wait-Log $server $out 'Audio output connected'
    Finish $server; $server=$null
    Check-Wav $wav $false
    Write-Output 'PASS: real native writer contention recovered; receiver delivered PCM while output unavailable'
} catch {
    $failed=$true
    Write-Output ('FAIL: ' + $_.Exception.Message)
} finally {
    foreach ($process in @($server,$blocker)) {
        if ($process -and !$process.HasExited) { Stop-Process -Id $process.Id }
    }
    if (Test-Path -LiteralPath $keyFile) { Remove-Item -LiteralPath $keyFile }
    Stop-Transcript | Out-Null
}
if ($failed) { exit 1 }
