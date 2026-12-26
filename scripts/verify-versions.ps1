param([switch]$SourceOnly)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$projectRoot = Split-Path $PSScriptRoot -Parent
Push-Location $projectRoot
try {
    $cargoText = [IO.File]::ReadAllText((Join-Path $projectRoot 'crates/oddlymic-desktop/Cargo.toml'))
    $androidText = [IO.File]::ReadAllText((Join-Path $projectRoot 'android/app/build.gradle'))
    $rootText = [IO.File]::ReadAllText((Join-Path $projectRoot 'root-module/module.prop'))
    $infText = [IO.File]::ReadAllText((Join-Path $projectRoot 'drivers/windows/OddlyMic.inf'))
    $readme = [IO.File]::ReadAllText((Join-Path $projectRoot 'README.md'))
    $desktop = [regex]::Match($cargoText, '(?m)^version\s*=\s*"(?<version>\d+\.\d+\.\d+)"\s*$')
    $android = [regex]::Match($androidText, "(?m)^\s*versionName\s+'(?<version>\d+\.\d+\.\d+)'\s*$")
    $root = [regex]::Match($rootText, '(?m)^version=(?<version>\d+\.\d+\.\d+)\s*$')
    $driver = [regex]::Match($infText, '(?m)^DriverVer=[^,\r\n]+,(?<version>\d+\.\d+\.\d+\.\d+)\s*$')
    foreach ($item in @(@{Name='Windows'; Match=$desktop}, @{Name='Android'; Match=$android}, @{Name='Root'; Match=$root}, @{Name='Driver'; Match=$driver})) {
        if (-not $item.Match.Success) { throw "Cannot read $($item.Name) version" }
    }
    $androidVersion = $android.Groups['version'].Value
    $table = [regex]::Matches($readme, '(?s)<!-- versions:start -->(.*?)<!-- versions:end -->')
    if ($table.Count -ne 1) { throw 'Expected exactly one version table in README' }
    $body = $table[0].Groups[1].Value
    $versions = [ordered]@{ Windows=$desktop.Groups['version'].Value; Android=$androidVersion; Root=$root.Groups['version'].Value; Driver=$driver.Groups['version'].Value }
    foreach ($component in $versions.Keys) {
        $rows = [regex]::Matches($body, "(?m)^\| *$component *\| *([^ |\r\n]+) *\|")
        if ($rows.Count -ne 1 -or $rows[0].Groups[1].Value -cne $versions[$component]) {
            throw "README must have exactly one $component row with version $($versions[$component])"
        }
    }
    $requiredLinks = @(
        "dist/OddlyMic-$androidVersion-android-arm64-debug.apk",
        "dist/OddlyMic-$androidVersion-android-arm64-x86_64-debug.apk"
    )
    foreach ($relative in ($requiredLinks + @("dist/OddlyMic-$($versions.Windows).exe", "dist/OddlyMic-root-module-$($versions.Root).zip"))) {
        if (!$body.Contains("($relative)")) { throw "Missing versioned README link: $relative" }
    }
    if (!$SourceOnly) {
        foreach ($relative in $requiredLinks) {
            if (-not (Test-Path -LiteralPath $relative -PathType Leaf)) { throw "README artifact is missing: $relative" }
        }
    }
    [pscustomobject]@{ checked=$versions; readmeArtifacts=$requiredLinks; sourceOnly=$SourceOnly.IsPresent; result='pass' } | ConvertTo-Json -Depth 4
} finally { Pop-Location }
