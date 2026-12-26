param(
    [Parameter(Mandatory)][string]$Client,
    [Parameter(Mandatory)][string]$ResultPath,
    [ValidateRange(4,300)][int]$Seconds = 15,
    [ValidateRange(1,20)][int]$Repetitions = 1,
    [ValidateNotNullOrEmpty()][ValidateSet('native','tcp','udp','opus')][string[]]$Modes = @('native','tcp','udp'),
    [ValidatePattern('^[0-9A-Fa-f]{64}$')][string]$ExpectedClientSha256,
    [string]$ExpectedDriver,
    [string]$BootAfter,
    [ValidateRange(10,120)][int]$TimeoutMarginSeconds = 30
)
$ErrorActionPreference = 'Stop'
if ((Get-CimInstance Win32_ComputerSystem).Manufacturer -notmatch 'VMware') { throw 'VMware guest only' }
if (!(Test-Path -LiteralPath $Client -PathType Leaf)) { throw 'Client executable missing' }
if (Test-Path -LiteralPath $ResultPath) { throw 'Use a new result directory to preserve previous results' }
New-Item -ItemType Directory -Path $ResultPath | Out-Null
$results = [Collections.Generic.List[object]]::new()
$failed = $false
$failure = $null
$evidence = [ordered]@{
    schema_version = 2
    started_at = [DateTimeOffset]::Now.ToString('o')
    completed_at = $null
    status = 'running'
    passed = $false
    requested_cases = $Modes.Count * $Repetitions
    client_sha256 = $null
    expected_client_sha256 = $ExpectedClientSha256
    expected_driver_sha256 = $null
    guest = $null
    driver = $null
    failure = $null
    results = @()
}
function Save-Evidence {
    $evidence.results = $results.ToArray()
    $temporary = Join-Path $ResultPath 'results.json.tmp'
    $destination = Join-Path $ResultPath 'results.json'
    $evidence | ConvertTo-Json -Depth 7 | Set-Content -LiteralPath $temporary -Encoding UTF8
    # Same-directory rename keeps a partially written report out of readers' hands.
    Move-Item -LiteralPath $temporary -Destination $destination -Force
}
Start-Transcript -LiteralPath (Join-Path $ResultPath 'NativeAudio.log') | Out-Null
try {
    $clientHash = (Get-FileHash -LiteralPath $Client -Algorithm SHA256).Hash
    $evidence.client_sha256 = $clientHash
    Save-Evidence
    if ($ExpectedClientSha256 -and $clientHash -ne $ExpectedClientSha256) { throw 'Client identity mismatch' }
    Write-Output ('Client SHA256: '+$clientHash)
    if ((Get-Process -Id $PID).SessionId -eq 0) { throw 'Capture tests require the logged-in desktop session' }
    if (@(Get-Process -Name OddlyMic -ErrorAction SilentlyContinue).Count) { throw 'Another OddlyMic process is already running' }
    & $Client --version
    if ($LASTEXITCODE -ne 0) { throw 'Cannot read client version' }
    & $Client driver-status
    if ($LASTEXITCODE -ne 0) { throw 'Native microphone driver unavailable' }
    $system = Get-CimInstance Win32_OperatingSystem
    Write-Output ('Guest available physical memory KiB: '+$system.FreePhysicalMemory)
    $evidence.guest = [ordered]@{
        os_build = $system.BuildNumber
        boot_time = $system.LastBootUpTime.ToString('o')
        session_id = (Get-Process -Id $PID).SessionId
        available_physical_memory_kib = $system.FreePhysicalMemory
        system_disk_free_bytes = (Get-CimInstance Win32_LogicalDisk -Filter "DeviceID='$env:SystemDrive'").FreeSpace
    }
    if ($BootAfter -and $system.LastBootUpTime.ToUniversalTime() -le [DateTimeOffset]::Parse($BootAfter).UtcDateTime) {
        throw 'Guest has not rebooted since the required driver installation checkpoint'
    }
    $driver = Get-CimInstance Win32_SystemDriver -Filter "Name='OddlyMic'"
    if (!$driver -or $driver.State -ne 'Running') { throw 'OddlyMic driver service is not running' }
    $driverPath = [Environment]::ExpandEnvironmentVariables($driver.PathName.Trim('"'))
    if ($driverPath.StartsWith('\??\')) { $driverPath = $driverPath.Substring(4) }
    if ($driverPath.StartsWith('\SystemRoot\', [StringComparison]::OrdinalIgnoreCase)) {
        $driverPath = Join-Path $env:SystemRoot $driverPath.Substring(12)
    }
    if ($driverPath.StartsWith('System32\', [StringComparison]::OrdinalIgnoreCase)) {
        $driverPath = Join-Path $env:SystemRoot $driverPath
    }
    $driverFile = Get-Item -LiteralPath $driverPath
    $driverHash = (Get-FileHash -LiteralPath $driverFile.FullName -Algorithm SHA256).Hash
    $evidence.driver = [ordered]@{state=$driver.State; path=$driverFile.FullName; version=$driverFile.VersionInfo.FileVersion; sha256=$driverHash}
    if ($ExpectedDriver) {
        $expectedFile = Get-Item -LiteralPath $ExpectedDriver
        $evidence.expected_driver_sha256 = (Get-FileHash -LiteralPath $expectedFile.FullName -Algorithm SHA256).Hash
        if ($driverHash -ne $evidence.expected_driver_sha256 -or $driverFile.VersionInfo.FileVersion -ne $expectedFile.VersionInfo.FileVersion) {
            throw 'Installed driver identity mismatch'
        }
    }
    Save-Evidence
    Write-Output ('Driver: '+$driverFile.VersionInfo.FileVersion+' / '+$driverHash)
    foreach ($iteration in 1..$Repetitions) {
        foreach ($mode in $Modes) {
            $wav = Join-Path $ResultPath ("$mode-$iteration.wav")
            $arguments = @('driver-self-test', '--seconds', $Seconds, '--diagnostic-wav', $wav)
            if ($mode -ne 'native') { $arguments += '--encrypted' }
            if ($mode -eq 'udp') { $arguments += '--udp' }
            if ($mode -eq 'opus') { $arguments += '--opus' }
            Write-Output "Checking $mode, iteration $iteration, $Seconds seconds"
            $stdout = Join-Path $ResultPath "$mode-$iteration.stdout.log"
            $stderr = Join-Path $ResultPath "$mode-$iteration.stderr.log"
            $case = [ordered]@{mode=$mode; iteration=$iteration; seconds=$Seconds; started_at=[DateTimeOffset]::Now.ToString('o'); completed_at=$null; status='running'; exit_code=$null; timed_out=$false; wav_saved=$false; wav_sha256=$null}
            $results.Add($case)
            Save-Evidence
            $process = $null
            try {
                # No shell is involved. Diagnostic paths are quoted for Windows argv parsing.
                $commandLine = ($arguments | ForEach-Object { '"' + ([string]$_).Replace('"','\"') + '"' }) -join ' '
                $process = Start-Process -FilePath $Client -ArgumentList $commandLine -PassThru -WindowStyle Hidden -RedirectStandardOutput $stdout -RedirectStandardError $stderr
                $null = $process.Handle
                if (!$process.WaitForExit(($Seconds + $TimeoutMarginSeconds) * 1000)) {
                    $case.timed_out = $true
                    $process.Kill()
                    if (!$process.WaitForExit(10000)) { throw 'Timed-out test process did not exit; refusing overlapping capture' }
                }
                $case.exit_code = $process.ExitCode
                $case.status = if ($case.timed_out) { 'timeout' } elseif ($case.exit_code -eq 0) { 'passed' } else { 'failed' }
            } finally {
                if ($process) { $process.Dispose() }
                if ($case.status -eq 'running') { $case.status = 'failed' }
                $case.completed_at = [DateTimeOffset]::Now.ToString('o')
                $case.wav_saved = Test-Path -LiteralPath $wav
                if ($case.wav_saved) { $case.wav_sha256 = (Get-FileHash -LiteralPath $wav -Algorithm SHA256).Hash }
                Save-Evidence
                foreach ($outputFile in @($stdout, $stderr)) {
                    if (Test-Path -LiteralPath $outputFile) { Get-Content -LiteralPath $outputFile | Write-Output }
                }
            }
            if ($case.status -ne 'passed') { $failed = $true }
            Write-Output "Result: $mode / $iteration $($case.status), exit $($case.exit_code)"
        }
    }
} catch {
    $failed = $true
    $failure = $_.Exception.Message
    Write-Output ('FAILED: '+$failure)
} finally {
    $evidence.completed_at = [DateTimeOffset]::Now.ToString('o')
    $evidence.passed = !$failed -and $results.Count -eq $evidence.requested_cases
    $evidence.status = if ($evidence.passed) { 'passed' } else { 'failed' }
    $evidence.failure = $failure
    Save-Evidence
    Stop-Transcript | Out-Null
}
if (!$evidence.passed) { exit 1 }
