[CmdletBinding()]
param(
    [ValidateSet('Inspect', 'Preflight', 'EnableTestSigning', 'Install', 'InstallAndTest', 'SelfTest', 'SignatureTest', 'Diagnose')]
    [string]$Phase = 'Inspect',
    [string]$PackagePath = 'C:\OddlyMicTest\driver-x64',
    [string]$ResultPath = 'C:\OddlyMicTest\results',
    [ValidatePattern('^[0-9A-Fa-f]{40}$')]
    [string]$ExpectedCertificateThumbprint = '985F0E5665010CCF4AD0C7DA0BE19E492DB943EE'
)

$ErrorActionPreference = 'Stop'
$machine = Get-CimInstance Win32_ComputerSystem
if ($machine.Manufacturer -notmatch 'VMware' -or $machine.Model -notmatch 'VMware') {
    throw 'This development test helper runs only inside a VMware guest.'
}
New-Item -ItemType Directory -Path $ResultPath -Force | Out-Null
$log = Join-Path $ResultPath ($Phase + '.log')
Start-Transcript -Path $log -Force | Out-Null
$failed = $false
$rebootPending = $false
try {
    $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
    $principal = New-Object Security.Principal.WindowsPrincipal($identity)
    $isAdmin = $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
    $secureBoot = $null
    try { $secureBoot = Confirm-SecureBootUEFI } catch { Write-Output ('Secure Boot query: ' + $_.Exception.Message) }
    [pscustomobject]@{
        Computer = $env:COMPUTERNAME
        User = $identity.Name
        SessionId = (Get-Process -Id $PID).SessionId
        Administrator = $isAdmin
        Manufacturer = $machine.Manufacturer
        Model = $machine.Model
        SecureBoot = $secureBoot
        Phase = $Phase
    } | Format-List | Out-String | Write-Output
    Get-CimInstance Win32_OperatingSystem | Select-Object Caption, Version, BuildNumber | Format-List | Out-String | Write-Output

    if ($Phase -in @('Preflight', 'Install', 'InstallAndTest')) {
        if (!$isAdmin) { throw 'An elevated guest process is required.' }
        if ($secureBoot -ne $false) { throw 'The driver lab must have Secure Boot disabled before this run.' }
        if ($Phase -ne 'Install' -and (Get-Process -Id $PID).SessionId -eq 0) {
            throw 'Run the lab runner in the logged-in desktop session, not as a Session 0 Windows service.'
        }
        # Query effective Code Integrity flags, not just a BCD setting awaiting reboot.
        if (!('OddlyMicLab.CodeIntegrity' -as [type])) {
            Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
namespace OddlyMicLab {
    public static class CodeIntegrity {
        [StructLayout(LayoutKind.Sequential)]
        private struct Information { public uint Length; public uint Options; }
        [DllImport("ntdll.dll")]
        private static extern int NtQuerySystemInformation(int kind, ref Information value, uint size, out uint returned);
        public static uint Options() {
            var value = new Information { Length = 8 };
            uint returned;
            int status = NtQuerySystemInformation(103, ref value, 8, out returned);
            if (status != 0 || returned < 8) throw new InvalidOperationException("Cannot query effective Code Integrity status: " + status);
            return value.Options;
        }
    }
}
'@
        }
        $ciOptions = [OddlyMicLab.CodeIntegrity]::Options()
        Write-Output ('Effective Code Integrity flags: 0x{0:X}' -f $ciOptions)
        if (($ciOptions -band 2) -eq 0) { throw 'Test signing is not active. Configure the guest and reboot before starting a lab job.' }
        foreach ($service in @('Audiosrv', 'AudioEndpointBuilder')) {
            if ((Get-Service -Name $service).Status -ne 'Running') { throw "The guest audio service $service must be running." }
        }
        Write-Output 'PASS: VMware lab preflight; elevation, effective test mode, audio services.'
    }

    if ($Phase -eq 'EnableTestSigning') {
        if (!$isAdmin) { throw 'An elevated guest process is required.' }
        if ($secureBoot -ne $false) { throw 'Confirm that Secure Boot is disabled in this test guest before enabling test signing.' }
        & bcdedit.exe /set '{current}' testsigning on
        if ($LASTEXITCODE -ne 0) { throw 'BCDEdit did not enable test signing.' }
        Write-Output 'Guest reboot required before driver installation. This helper does not reboot automatically.'
    }
    if ($Phase -in @('Install', 'InstallAndTest')) {
        if (!$isAdmin) { throw 'An elevated guest process is required.' }
        $manifest = Get-Content -LiteralPath (Join-Path $PackagePath 'manifest.json') -Raw | ConvertFrom-Json
        foreach ($entry in $manifest.files) {
            if ([IO.Path]::GetFileName($entry.name) -ne $entry.name) { throw 'Invalid manifest filename.' }
            $file = Join-Path $PackagePath $entry.name
            if ((Get-Item -LiteralPath $file).Length -ne $entry.bytes -or (Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash -ne $entry.sha256) {
                throw ('Package hash mismatch: ' + $entry.name)
            }
        }
        $certPath = Join-Path $PackagePath 'OddlyMic-Development.cer'
        $cert = New-Object Security.Cryptography.X509Certificates.X509Certificate2($certPath)
        if ($cert.Thumbprint -ne $ExpectedCertificateThumbprint -or $manifest.certificate_thumbprint -ne $ExpectedCertificateThumbprint) {
            throw 'Unexpected development certificate.'
        }
        & certutil.exe -addstore Root $certPath
        if ($LASTEXITCODE -ne 0) { throw 'Failed to trust the development certificate in the guest.' }
        & certutil.exe -addstore TrustedPublisher $certPath
        if ($LASTEXITCODE -ne 0) { throw 'Failed to trust the publisher in the guest.' }
        & (Join-Path $PackagePath 'OddlyMicDriverSetup.exe') install
        if ($LASTEXITCODE -eq 3010) {
            $rebootPending = $true
            throw 'Driver installed; restart this test guest before running acceptance tests (3010).'
        }
        if ($LASTEXITCODE -ne 0) { throw 'Driver setup failed.' }
        Start-Sleep -Seconds 3
        & (Join-Path $PackagePath 'OddlyMic.exe') driver-status
        if ($LASTEXITCODE -ne 0) { throw 'Driver control device status failed.' }
    }
    if ($Phase -eq 'InstallAndTest' -or $Phase -eq 'SelfTest') {
        if ((Get-Process -Id $PID).SessionId -eq 0) { throw 'Capture tests must run in a logged-in desktop session.' }
        & (Join-Path $PackagePath 'OddlyMic.exe') --version
        if ($LASTEXITCODE -ne 0) { throw 'Cannot determine desktop version.' }
        $contractTest = Join-Path (Split-Path $PackagePath -Parent) 'OddlyMicDriverContractTest.exe'
        if (!(Test-Path -LiteralPath $contractTest)) { throw 'Missing runtime contract test; build and copy it beside driver-x64.' }
        & $contractTest --run
        if ($LASTEXITCODE -ne 0) { throw 'Driver runtime contract test failed.' }
        $failedModes = @()
        foreach ($mode in @('native', 'tcp', 'udp')) {
            $syntheticWav = Join-Path $ResultPath ($mode + '-' + [Guid]::NewGuid().ToString('N') + '.wav')
            $arguments = @('driver-self-test', '--diagnostic-wav', $syntheticWav)
            if ($mode -ne 'native') { $arguments += '--encrypted' }
            if ($mode -eq 'udp') { $arguments += '--udp' }
            Write-Output ('Testing capture mode: ' + $mode)
            & (Join-Path $PackagePath 'OddlyMic.exe') @arguments
            if ($LASTEXITCODE -ne 0) { $failedModes += $mode }
        }
        if ($failedModes.Count) { throw ('Capture self-test failed: ' + ($failedModes -join ', ')) }
    }
    if ($Phase -eq 'SignatureTest') {
        if (!$isAdmin) { throw 'An elevated guest process is required.' }
        $probePath = Join-Path $ResultPath ('tampered-package-' + [Guid]::NewGuid().ToString('N'))
        New-Item -ItemType Directory -Path $probePath | Out-Null
        foreach ($name in @('OddlyMicDriverSetup.exe', 'OddlyMic.inf', 'OddlyMic.cat', 'OddlyMic.sys')) {
            Copy-Item -LiteralPath (Join-Path $PackagePath $name) -Destination $probePath
        }
        $infPath = Join-Path $probePath 'OddlyMic.inf'
        $original = [IO.File]::ReadAllText($infPath)
        $changed = $original.Replace('Provider="OddlyMic"', 'Provider="OddlyMic tamper probe"')
        if ($changed -eq $original) { throw 'Could not prepare the modified INF probe.' }
        [IO.File]::WriteAllText($infPath, $changed, (New-Object Text.UTF8Encoding($false)))
        $stdout = Join-Path $probePath 'stdout.log'
        $stderr = Join-Path $probePath 'stderr.log'
        $probe = Start-Process -FilePath (Join-Path $probePath 'OddlyMicDriverSetup.exe') -ArgumentList 'install' -Wait -PassThru -WindowStyle Hidden -RedirectStandardOutput $stdout -RedirectStandardError $stderr
        $details = (Get-Content -LiteralPath $stdout, $stderr -Raw) -join [Environment]::NewLine
        Write-Output $details
        if ($probe.ExitCode -eq 0 -or $details -notmatch 'Verifying OddlyMic.inf failed') {
            throw 'Modified INF was not rejected by the signature preflight.'
        }
        Write-Output 'PASS: a modified INF is rejected before device registration or driver update.'
    }
    if ($Phase -eq 'Inspect' -or $Phase -eq 'Diagnose') {
        & bcdedit.exe /enum '{current}'
        Get-Service -Name Audiosrv, AudioEndpointBuilder, VMTools -ErrorAction SilentlyContinue | Format-Table -AutoSize | Out-String | Write-Output
        Get-PnpDevice -Class Media, AudioEndpoint -ErrorAction SilentlyContinue | Select-Object Status, Class, FriendlyName, InstanceId | Format-Table -AutoSize | Out-String -Width 220 | Write-Output
        Get-CimInstance -Namespace root/Microsoft/Windows/DeviceGuard -ClassName Win32_DeviceGuard -ErrorAction SilentlyContinue | Select-Object VirtualizationBasedSecurityStatus, SecurityServicesConfigured, SecurityServicesRunning | Format-List | Out-String | Write-Output
        if ($Phase -eq 'Diagnose') {
            Get-WinEvent -FilterHashtable @{LogName='System'; StartTime=(Get-Date).AddMinutes(-30); Level=1,2,3} -MaxEvents 30 -ErrorAction SilentlyContinue | Select-Object TimeCreated, ProviderName, Id, Message | Format-List | Out-String -Width 220 | Write-Output
            if (Test-Path -LiteralPath 'C:\Windows\INF\setupapi.dev.log') {
                Copy-Item -LiteralPath 'C:\Windows\INF\setupapi.dev.log' -Destination (Join-Path $ResultPath 'setupapi.dev.log') -Force
            }
        }
    }
} catch {
    $failed = $true
    Write-Output ('FAILED: ' + $_.Exception.Message)
} finally {
    Stop-Transcript | Out-Null
}
if ($rebootPending) { exit 3010 }
if ($failed) { exit 1 }
