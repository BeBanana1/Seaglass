<#
.SYNOPSIS
Measures what the running Seaglass desktop app costs (#110, docs/system.md "Performance measurements").

.DESCRIPTION
Counterpart of scripts/android-perf.sh. The process tree is found by parentage, never by name
(other apps run msedgewebview2.exe too): seaglass.exe -> its WebView2 browser process and mpv.exe
-> the browser's renderer, GPU and utility children.

  window      CPU (TotalProcessorTime delta, in % of one core) per process kind over -Seconds,
              GPU engine utilization averaged over 2 s samples, working set and private bytes at
              the end, bytes received by all network adapters (system-wide, not per process).
  cold-start  -Runs launches of the installed app, each after the whole tree has exited: time to
              the log's first line (setup), to the main window shown, to the log's "queue
              restored" line, and until the tree is quiet (below 5 % of one core for 1 s, i.e.
              home page drawn and nothing left to load). Stops the app at the end (the queue is
              restored paused at the next launch).
  tree        lists the tree with each process's kind and PID.

GPU counters are read through CIM (Win32_PerfFormattedData_GPUPerformanceCounters_GPUEngine): the
Get-Counter paths are localized and fail on a non-English Windows.

.EXAMPLE
pwsh scripts/windows-perf.ps1 -Seconds 120
powershell -File scripts/windows-perf.ps1 -Mode cold-start -Runs 10
#>
param(
    [ValidateSet('window', 'cold-start', 'tree')]
    [string]$Mode = 'window',
    [int]$Seconds = 60,
    [int]$Runs = 10,
    [string]$Exe = (Join-Path $env:LOCALAPPDATA 'Seaglass\seaglass.exe'),
    [string]$Log = (Join-Path $env:LOCALAPPDATA 'dev.seaglass.app\logs\seaglass.log')
)
$ErrorActionPreference = 'Stop'

function Get-Tree {
    $all = Get-CimInstance Win32_Process -Property ProcessId, ParentProcessId, Name, CommandLine
    $app = $all | Where-Object Name -eq 'seaglass.exe' | Select-Object -First 1
    if (-not $app) { return @() }
    $tree = @([pscustomobject]@{ Id = [int]$app.ProcessId; Kind = 'app' })
    $level = @([int]$app.ProcessId)
    while ($level.Count) {
        $children = @($all | Where-Object { $level -contains [int]$_.ParentProcessId })
        foreach ($c in $children) {
            $kind = switch -Regex ($c.Name) {
                '^mpv' { 'mpv'; break }
                '^msedgewebview2' {
                    if ($c.CommandLine -match '--type=([\w-]+)') {
                        switch ($Matches[1]) {
                            'renderer' { 'renderer' } 'gpu-process' { 'gpu' } 'utility' { 'utility' }
                            default { 'webview-other' }
                        }
                    } else { 'browser' }
                    break
                }
                default { 'other' }
            }
            $tree += [pscustomobject]@{ Id = [int]$c.ProcessId; Kind = $kind }
        }
        $level = @($children | ForEach-Object { [int]$_.ProcessId })
    }
    $tree
}

function Get-Sample($tree) {
    foreach ($p in $tree) {
        $proc = Get-Process -Id $p.Id -ErrorAction SilentlyContinue
        if ($proc) {
            [pscustomobject]@{
                Id = $p.Id; Kind = $p.Kind
                Cpu = $proc.TotalProcessorTime.TotalSeconds
                WorkingSet = $proc.WorkingSet64; Private = $proc.PrivateMemorySize64
            }
        }
    }
}

function Get-GpuPercent($ids) {
    $engines = Get-CimInstance Win32_PerfFormattedData_GPUPerformanceCounters_GPUEngine `
        -Property Name, UtilizationPercentage -ErrorAction SilentlyContinue
    $sum = 0
    foreach ($e in $engines) {
        if ($e.Name -match '^pid_(\d+)_' -and $ids -contains [int]$Matches[1]) {
            $sum += [double]$e.UtilizationPercentage
        }
    }
    $sum
}

function Get-RxBytes {
    (Get-NetAdapterStatistics -ErrorAction SilentlyContinue | Measure-Object ReceivedBytes -Sum).Sum
}

function Measure-Window {
    $tree = @(Get-Tree)
    if (-not $tree.Count) { throw 'seaglass.exe is not running.' }
    $ids = @($tree | ForEach-Object Id)
    $s0 = @(Get-Sample $tree); $rx0 = Get-RxBytes
    $watch = [Diagnostics.Stopwatch]::StartNew()
    $gpu = @()
    while ($watch.Elapsed.TotalSeconds -lt $Seconds) {
        Start-Sleep -Milliseconds 2000
        $gpu += Get-GpuPercent $ids
    }
    $s1 = @(Get-Sample $tree); $rx1 = Get-RxBytes
    $wall = $watch.Elapsed.TotalSeconds

    $rows = foreach ($end in $s1) {
        $start = $s0 | Where-Object Id -eq $end.Id
        if ($start) {
            [pscustomobject]@{
                Kind = $end.Kind; Id = $end.Id
                'CPU %' = [math]::Round(($end.Cpu - $start.Cpu) / $wall * 100, 2)
                'WS MB' = [math]::Round($end.WorkingSet / 1MB, 1)
                'Private MB' = [math]::Round($end.Private / 1MB, 1)
            }
        }
    }
    "window {0:N0} s, {1} processes (a process that started or ended inside the window is left out)" -f $wall, $rows.Count
    $rows | Sort-Object Kind, Id | Format-Table -AutoSize | Out-String -Width 120
    $byKind = $rows | Group-Object Kind | ForEach-Object {
        [pscustomobject]@{
            Kind = $_.Name; Count = $_.Count
            'CPU %' = [math]::Round(($_.Group | Measure-Object 'CPU %' -Sum).Sum, 2)
            'WS MB' = [math]::Round(($_.Group | Measure-Object 'WS MB' -Sum).Sum, 1)
            'Private MB' = [math]::Round(($_.Group | Measure-Object 'Private MB' -Sum).Sum, 1)
        }
    }
    $byKind | Sort-Object Kind | Format-Table -AutoSize | Out-String -Width 120
    $total = ($rows | Measure-Object 'CPU %' -Sum).Sum
    $ws = ($rows | Measure-Object 'WS MB' -Sum).Sum
    $priv = ($rows | Measure-Object 'Private MB' -Sum).Sum
    $gpuAvg = if ($gpu.Count) { ($gpu | Measure-Object -Average).Average } else { 0 }
    "total CPU {0:N2} % of one core, working set {1:N0} MB, private {2:N0} MB" -f $total, $ws, $priv
    "GPU engines (sum over the tree's PIDs) average {0:N2} %, max {1:N2} %" -f $gpuAvg, (($gpu | Measure-Object -Maximum).Maximum)
    "network received (all adapters) {0:N0} KB" -f (($rx1 - $rx0) / 1KB)
}

function Stop-Tree {
    $ids = @(Get-Tree | ForEach-Object Id)
    if (-not $ids.Count) { return }
    Stop-Process -Id $ids[0] -Force -ErrorAction SilentlyContinue
    $deadline = (Get-Date).AddSeconds(15)
    while ((Get-Date) -lt $deadline) {
        if (-not (Get-Process -Id $ids -ErrorAction SilentlyContinue)) { return }
        Start-Sleep -Milliseconds 100
    }
    Stop-Process -Id $ids -Force -ErrorAction SilentlyContinue
}

function Measure-ColdStart {
    $results = for ($run = 1; $run -le $Runs; $run++) {
        Stop-Tree
        Start-Sleep -Seconds 3
        $launchedUtc = [DateTime]::UtcNow
        $watch = [Diagnostics.Stopwatch]::StartNew()
        $proc = Start-Process -FilePath $Exe -PassThru
        $window = $null
        while ($watch.Elapsed.TotalSeconds -lt 30 -and -not $window) {
            $proc.Refresh()
            # By title: the single-instance plugin first creates its own visible window
            # (`dev.seaglass.app-siw`), which MainWindowHandle returns before the real one.
            if ($proc.MainWindowTitle -eq 'Seaglass') { $window = $watch.Elapsed.TotalMilliseconds }
            else { Start-Sleep -Milliseconds 10 }
        }
        # Quiet: the whole tree below 5 % of one core over 1 s (10 samples of 100 ms).
        $quiet = $null; $quietSince = $null; $prev = $null; $prevT = $null
        while ($watch.Elapsed.TotalSeconds -lt 60 -and -not $quiet) {
            $cpu = (Get-Sample (Get-Tree) | Measure-Object Cpu -Sum).Sum
            $t = $watch.Elapsed.TotalSeconds
            if ($null -ne $prev) {
                $rate = ($cpu - $prev) / ($t - $prevT) * 100
                if ($rate -lt 5) {
                    if ($null -eq $quietSince) { $quietSince = $prevT }
                    elseif ($t - $quietSince -ge 1) { $quiet = $quietSince * 1000 }
                } else { $quietSince = $null }
            }
            $prev = $cpu; $prevT = $t
            Start-Sleep -Milliseconds 100
        }
        $restored = $null; $setup = $null
        if (Test-Path $Log) {
            foreach ($line in Get-Content $Log) {
                if ($line -match '^(\S+Z)\s') {
                    $at = ([DateTime]::Parse($Matches[1])).ToUniversalTime()
                    if ($at -lt $launchedUtc.AddSeconds(-1)) { continue }
                    $ms = ($at - $launchedUtc).TotalMilliseconds
                    if (-not $setup -and $line -match 'seaglass_lib::logs: Seaglass') { $setup = $ms }
                    if (-not $restored -and $line -match 'queue restored') { $restored = $ms }
                }
            }
        }
        [pscustomobject]@{
            Run = $run
            'log open ms' = if ($setup) { [math]::Round($setup) } else { '' }
            'window ms' = if ($window) { [math]::Round($window) } else { 'timeout' }
            'queue restored ms' = if ($restored) { [math]::Round($restored) } else { '' }
            'quiet ms' = if ($quiet) { [math]::Round($quiet) } else { 'timeout' }
        }
    }
    Stop-Tree
    $results | Format-Table -AutoSize | Out-String -Width 120
}

switch ($Mode) {
    'tree' { Get-Tree | Format-Table -AutoSize }
    'window' { Measure-Window }
    'cold-start' { Measure-ColdStart }
}
