param(
    [Parameter(Mandatory)][string]$TestPath,
    [Parameter(Mandatory)][string]$ResultPath
)
$ErrorActionPreference='Stop'
if ((Get-CimInstance Win32_ComputerSystem).Manufacturer -notmatch 'VMware') { throw 'VMware guest only' }
New-Item -ItemType Directory -Force -Path $ResultPath | Out-Null
$failed=$false
Start-Transcript -LiteralPath (Join-Path $ResultPath 'RustTests.log') -Force | Out-Null
try {
    $env:TEMP=$ResultPath
    $env:TMP=$ResultPath
    $manifest=Get-Content -LiteralPath (Join-Path $TestPath 'tests.json') -Raw | ConvertFrom-Json
    foreach($entry in $manifest) {
        if([IO.Path]::GetFileName($entry.file) -ne $entry.file){throw 'Invalid test filename'}
        $path=Join-Path $TestPath $entry.file
        if((Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash -ne $entry.sha256){throw "Test hash mismatch: $($entry.file)"}
        Write-Output ('Running '+$entry.file)
        & $path --test-threads=1 --nocapture
        if($LASTEXITCODE -ne 0){$failed=$true}
    }
    if($failed){throw 'One or more Rust test executables failed'}
    Write-Output 'PASS: all default Rust tests completed in VMware; hardware-ignored tests remain ignored.'
} catch {
    $failed=$true
    Write-Output ('FAILED: '+$_.Exception.Message)
} finally {Stop-Transcript | Out-Null}
if($failed){exit 1}
