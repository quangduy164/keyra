param(
    [ValidateRange(5, 300)][int]$Seconds = 15,
    [switch]$Rank,
    [switch]$Memory,
    [switch]$Launcher,
    [long]$Window = 0,
    [switch]$CheckGestures,
    [switch]$SkipIdle,
    [switch]$Paint,
    [switch]$Scroll
)
$ErrorActionPreference = 'Stop'
if (($Scroll -or $Paint) -and !$Window) { throw 'Supply -Window with a foreground HWND.' }
if (!$SkipIdle) {
    $app = @(Get-Process -Name keyra -ErrorAction SilentlyContinue)
    if ($app.Count -ne 1) { throw 'Run exactly one Keyra instance.' }
    $app = $app[0]
    $digest = (Get-FileHash -LiteralPath $app.Path).Hash
    $app.Refresh()
    $cpu = $app.TotalProcessorTime.TotalMilliseconds
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $rows = for ($i = 0; $i -lt $Seconds; $i++) {
        Start-Sleep -Milliseconds 1000
        $app.Refresh()
        if ($app.HasExited) { throw 'Keyra exited during sampling.' }
        [pscustomobject]@{
            Working = $app.WorkingSet64
            Private = $app.PrivateMemorySize64
            Handles = $app.HandleCount
            Threads = $app.Threads.Count
        }
    }
    $used = $app.TotalProcessorTime.TotalMilliseconds - $cpu
    $elapsed = $clock.Elapsed.TotalMilliseconds
    [pscustomobject]@{
        SHA256 = $digest
        Seconds = [math]::Round($elapsed / 1000, 2)
        CPUms = [math]::Round($used, 2)
        CPUPercentOneCore = [math]::Round(100 * $used / $elapsed, 3)
        AvgWorkingMiB = [math]::Round(($rows | Measure-Object Working -Average).Average / 1MB, 2)
        AvgPrivateMiB = [math]::Round(($rows | Measure-Object Private -Average).Average / 1MB, 2)
        Handles = $rows[-1].Handles
        Threads = $rows[-1].Threads
    } | Format-List
}

if ($Memory -or $Rank -or $Launcher -or $Window -or $CheckGestures) {
    Push-Location -LiteralPath (Split-Path $PSScriptRoot)
    try {
        $artifacts = cargo test --locked --release -p keyra-windows --lib --no-run --message-format=json
        if ($LASTEXITCODE -ne 0) { throw 'Benchmark build failed' }
        $tests = @($artifacts | ForEach-Object { $_ | ConvertFrom-Json } |
            Where-Object { $_.reason -eq 'compiler-artifact' -and $_.target.name -eq 'keyra_windows' -and $_.executable })
        if ($tests.Count -ne 1) { throw 'Expected exactly one test binary.' }
        $testExe = $tests[0].executable
    } finally { Pop-Location }
}
function Measure-KeyraTest([string]$Name) {
    & $testExe $Name --ignored --nocapture --test-threads=1
    if ($LASTEXITCODE -ne 0) { throw "Failed: $Name" }
}
if ($Memory) { Measure-KeyraTest bench_launcher_memory }
if ($Rank) { Measure-KeyraTest bench_launcher_rank }
if ($Launcher) { Measure-KeyraTest bench_launcher_ui }
if ($Window) {
    $previous = $env:KEYRA_BENCH_HWND
    try {
        $env:KEYRA_BENCH_HWND = "$Window"
        Measure-KeyraTest bench_hint_scan
        if ($Paint) { Measure-KeyraTest bench_hint_paint }
        if ($Scroll) { Measure-KeyraTest bench_scroll_lookup }
    } finally { $env:KEYRA_BENCH_HWND = $previous }
}

# The drag fixture generates real mouse input; run it last so that
# Windows foreground restrictions do not interfere with other fixtures.
if ($CheckGestures) {
    Measure-KeyraTest verify_hint_refresh
    Measure-KeyraTest native_caps_swipe
}
