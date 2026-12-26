param([string]$Executable = (Join-Path (Split-Path $PSScriptRoot -Parent) 'dist/OddlyMic.exe'))
$ErrorActionPreference = 'Stop'
$executablePath = (Resolve-Path -LiteralPath $Executable).Path
$testDir = Join-Path ([IO.Path]::GetTempPath()) ('OddlyMic-test-' + [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $testDir | Out-Null
$key = Join-Path $testDir 'pairing.key'
$wav = Join-Path $testDir 'received.wav'
& $executablePath keygen --out $key
if ($LASTEXITCODE -ne 0) { throw 'Key generation failed' }
$probe = [Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback, 0)
$probe.Start()
$port = $probe.LocalEndpoint.Port
$probe.Stop()
$address = "127.0.0.1:$port"
$receiverArgs = @('receive', '--bind', $address, '--key-file', ('"' + $key + '"'), '--wav', ('"' + $wav + '"'), '--seconds', '7')
$receiver = Start-Process -FilePath $executablePath -ArgumentList $receiverArgs -PassThru -WindowStyle Hidden -RedirectStandardOutput (Join-Path $testDir 'receiver.log') -RedirectStandardError (Join-Path $testDir 'receiver.err')
try {
    & $executablePath test-tone --host $address --key-file $key --seconds 3
    if ($LASTEXITCODE -ne 0) { throw 'Encrypted test sender failed' }
    if (-not $receiver.WaitForExit(12000)) { throw 'Receiver did not terminate' }
    if ($receiver.ExitCode -ne 0) { throw (Get-Content (Join-Path $testDir 'receiver.err') -Raw) }
    $bytes = [IO.File]::ReadAllBytes($wav)
    if ([Text.Encoding]::ASCII.GetString($bytes, 0, 4) -ne 'RIFF') { throw 'Missing WAV header' }
    $offset = 12
    $sampleRate = 0
    $channels = 0
    $bits = 0
    $dataOffset = 0
    $dataLength = 0
    while ($offset + 8 -le $bytes.Length) {
        $id = [Text.Encoding]::ASCII.GetString($bytes, $offset, 4)
        $size = [BitConverter]::ToUInt32($bytes, $offset + 4)
        if ($id -eq 'fmt ') {
            $channels = [BitConverter]::ToUInt16($bytes, $offset + 10)
            $sampleRate = [BitConverter]::ToUInt32($bytes, $offset + 12)
            $bits = [BitConverter]::ToUInt16($bytes, $offset + 22)
        }
        if ($id -eq 'data') { $dataOffset = $offset + 8; $dataLength = $size; break }
        $offset += 8 + $size + ($size % 2)
    }
    if ($sampleRate -ne 48000 -or $channels -ne 1 -or $bits -ne 16) { throw 'Unexpected WAV format' }
    if ($dataLength -lt 48000 * 2 * 2.5) { throw 'Too little audio received' }
    $sum = 0.0
    $crossings = 0
    $previous = 0
    for ($i = $dataOffset; $i -lt $dataOffset + $dataLength; $i += 2) {
        $sample = [BitConverter]::ToInt16($bytes, $i)
        $sum += [double]$sample * $sample
        if ($previous -le 0 -and $sample -gt 0) { $crossings++ }
        $previous = $sample
    }
    $samples = $dataLength / 2
    $rms = [Math]::Sqrt($sum / $samples)
    $frequency = $crossings / ($samples / 48000)
    if ($rms -lt 5000 -or $rms -gt 6200 -or [Math]::Abs($frequency - 440) -gt 5) { throw "Unexpected PCM signal: RMS=$rms Hz=$frequency" }
    Write-Host "PASS: encrypted sender -> receiver -> WAV; 48 kHz mono, $($samples / 48000)s, $([Math]::Round($frequency, 2)) Hz, RMS $([Math]::Round($rms, 2))."
    Write-Host "Test artifacts: $testDir"
} finally {
    if (-not $receiver.HasExited) { Stop-Process -Id $receiver.Id }
    # Keep the audio/logs for inspection, remove only this test's disposable secret.
    if (Test-Path -LiteralPath $key) { Remove-Item -LiteralPath $key }
}
