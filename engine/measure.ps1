# Measures what Rollback costs a game: frames per second and latency with and without it, then its
# own CPU and memory. Needs PresentMon (https://github.com/GameTechDev/PresentMon/releases) next to
# this script, and an administrator PowerShell, which PresentMon requires.
#
#   .\measure.ps1 -Game "osu!.exe" -Rollback "C:\Rollback\Rollback.exe"
#
# Stay in the same scene for the whole test, without a limit on the frame rate. Leave protected
# online games out: nobody promises that their anti-cheat accepts PresentMon.
param(
    [Parameter(Mandatory)][string]$Game,
    [Parameter(Mandatory)][string]$Rollback,
    [int]$Seconds = 30,
    [int]$Runs = 3
)
$ErrorActionPreference = "Stop"
$presentMon = Get-ChildItem $PSScriptRoot -Filter "PresentMon*.exe" | Select-Object -First 1
if (-not $presentMon) { throw "Put PresentMon next to this script first." }
$Rollback = (Resolve-Path $Rollback).Path
Add-Type -Namespace Win32 -Name Window -MemberDefinition @"
[DllImport("user32.dll", CharSet = CharSet.Unicode)]
public static extern IntPtr FindWindowW(string className, string title);
[DllImport("user32.dll")]
public static extern bool PostMessageW(IntPtr window, int message, IntPtr wParam, IntPtr lParam);
"@

function Stop-Rollback {
    $window = [Win32.Window]::FindWindowW("RollbackEngine", "Rollback")
    if ($window -ne [IntPtr]::Zero) { [void][Win32.Window]::PostMessageW($window, 0x10, 0, 0) }
    Wait-Process -Name Rollback -Timeout 30 -ErrorAction SilentlyContinue
}

function Start-Rollback {
    # Through the explorer, so that Rollback does not get this window's administrator rights.
    explorer.exe $Rollback
    # Time for the game capture to take over in exclusive fullscreen.
    Start-Sleep 20
    if (-not (Get-Process Rollback -ErrorAction SilentlyContinue)) { throw "Rollback did not start." }
}

function Measure-Game([string]$State, [int]$Run) {
    $csv = Join-Path $env:TEMP "rollback-measure.csv"
    Remove-Item $csv -ErrorAction SilentlyContinue
    $engine = Get-Process Rollback -ErrorAction SilentlyContinue
    $before = if ($engine) { $engine.TotalProcessorTime.TotalSeconds }
    $clock = [Diagnostics.Stopwatch]::StartNew()
    & $presentMon.FullName --process_name $Game --output_file $csv --timed $Seconds --terminate_after_timed `
        --stop_existing_session --no_console_stats --v1_metrics | Out-Null
    $elapsed = $clock.Elapsed.TotalSeconds
    if (-not (Test-Path $csv)) { throw "PresentMon recorded nothing. Is this window an administrator's?" }
    $rows = @(Import-Csv $csv)
    if ($rows.Count -lt 100) { throw "$Game showed only $($rows.Count) frames. Is it in front?" }
    $times = $rows | ForEach-Object { [double]$_.msBetweenPresents } | Sort-Object
    $shown = $rows | Where-Object { [double]$_.msUntilDisplayed -gt 0 } | ForEach-Object { [double]$_.msUntilDisplayed }
    $result = [ordered]@{
        State = $State
        Run = $Run
        FPS = [math]::Round(1000 / ($times | Measure-Object -Average).Average, 1)
        "1% low" = [math]::Round(1000 / $times[[int]($times.Count * 0.99)], 1)
        "Latency ms" = [math]::Round(($shown | Measure-Object -Average).Average, 2)
        Mode = ($rows | Group-Object PresentMode | Sort-Object Count -Descending | Select-Object -First 1).Name
        "CPU %" = $null
        "Memory MB" = $null
    }
    if ($engine) {
        $engine.Refresh()
        $used = $engine.TotalProcessorTime.TotalSeconds - $before
        $result["CPU %"] = [math]::Round(100 * $used / $elapsed / [Environment]::ProcessorCount, 2)
        $result["Memory MB"] = [math]::Round($engine.PrivateMemorySize64 / 1MB)
    }
    [pscustomobject]$result
}

Write-Host "Go back to $Game. The first run starts in 10 seconds, then do not touch anything else."
Stop-Rollback
Start-Sleep 10
$results = @(
    1..$Runs | ForEach-Object { Measure-Game "without" $_ }
    Start-Rollback
    1..$Runs | ForEach-Object { Measure-Game "with" $_ }
)
$average = { param($state) ($results | Where-Object State -eq $state | Measure-Object FPS -Average).Average }
$without, $with = (& $average "without"), (& $average "with")
$report = @(
    $results | Format-Table | Out-String -Width 200
    "FPS lost: {0:N1} %" -f (100 * (1 - $with / $without))
)
$report | Tee-Object (Join-Path $PSScriptRoot "measure.txt")
[Console]::Beep(880, 400)
