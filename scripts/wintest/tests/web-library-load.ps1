# The first WebView2 environment of a run (round 2026-12-07). Asking for it loaded WebView2's
# library on the UI thread whenever the ask came before the file was read ahead (3 s after the
# start): Settings asked for with the start, a web plugin fence there at the start. A worker thread
# loads the library first now, and the ask follows on its word.
#   --var Part=S   PecoFence started with --open-settings: Settings is asked for with the start
#   --var Part=P   prepares W: a web plugin fence is made and its configuration kept in C:\pf\wl-keep
#   --var Part=W   a start with that web plugin fence (P ran before, in this job or an earlier one)
#   --var Part=H   the browser's program file (msedgewebview2.exe) is kept from opening for 4 s
#                  (assets\hold-open.ps1, as an antivirus or a cold disk keeps it) when Settings is
#                  asked for: the worker thread opens it before the UI thread asks, so the wait
#                  is the worker's (the UI thread stood the 4 s)
#   --var Runs=3   that many measured starts of each part in one job (default 1)
# One row per measured start in webload.txt and in the job's log: how long the ask kept the UI
# thread (the log's "environment asked for"), the worker's load, the UI thread's longest message,
# the hang records, and when the page was there counted from the process's start (Settings: its
# "page drawn"; the plugin fence: its page's first paint, read over the debugging port of a debug
# build). For the state "the box has just started", restart the box before the job and give
# --var Plain=0 (see the setup).
trap { PfTrap $_; continue }
$Kit = 'C:\pf\kit\assets'
$Keep = 'C:\pf\wl-keep'
if (-not $Part) { $Part = 'SPWH' }
if (-not $Runs) { $Runs = 1 }
$script:WlRows = @()
function WlStart([string[]]$more = @()) {
  if (Get-Process pecofence -ErrorAction SilentlyContinue) { PfQuit }
  $cur = PfLogPath
  if (Test-Path $cur) {
    New-Item -ItemType Directory -Force "$PfRun\logs" | Out-Null
    $n = @(Get-ChildItem "$PfRun\logs\app-*.log" -ErrorAction SilentlyContinue).Count + 1
    Copy-Item $cur "$PfRun\logs\app-$n.log"
  }
  $env:PECOFENCE_INSTANCE = $PfInst
  $env:RUST_LOG = 'pecofence=debug'
  [IO.File]::WriteAllLines("$PfRun\script.txt", [string[]]@('sleep 3600000'), (New-Object Text.UTF8Encoding($false)))
  $a = @('--portable', '--test-script', "$PfRun\script.txt") + $more
  Start-Process "$PfApp\pecofence.exe" -ArgumentList $a -WorkingDirectory $PfApp
  $h = WaitWin 'PecoFence.Control' 20 -Hidden
  Log "started $PfInst control=$h args=$($more -join ' ')"
}
function WlMs($line) { if ($line -and "$line" -match '^(\S+Z)\s') { return [DateTimeOffset]::Parse($Matches[1]).ToUnixTimeMilliseconds() }; return 0 }
# The row of the start whose log is the current one.
function WlRow([string]$what, [string]$paint) {
  $log = @(Get-Content (PfLogPath) -Encoding UTF8)
  $t0 = WlMs (@($log -match ': process started')[0])
  $since = { param($pattern) $l = @($log -match $pattern)[0]; if ($l -and $t0) { (WlMs $l) - $t0 } else { 'none' } }
  $asked = @($log -match 'settings: WebView2 environment asked for')[0]
  $askedMs = if ($asked -match ' ms=(\d+)') { $Matches[1] } else { 'not logged' }
  $worker = @($log -match 'settings: WebView2 library (read and )?loaded')[0]
  $reader = @($log -match 'settings: WebView2 library file read beside its load')[0]
  $workerMs = if ($worker -match ' ms=(\d+) .*found=(\w+) loaded=(\w+)') { "$($Matches[1]) ms (found=$($Matches[2]) loaded=$($Matches[3])$(if ($worker -match ' read_ms=(\d+)') { ", the file's read $($Matches[1]) ms" })$(if ($reader -match ' ms=(\d+)') { ", the file's read beside it $($Matches[1]) ms" }))" } else { 'none' }
  $longest = 0; $longestMsg = ''
  foreach ($one in $log) { if ($one -match 'slow message ms=([0-9.]+) msg=(\S+)') { if ([double]$Matches[1] -gt $longest) { $longest = [int][double]$Matches[1]; $longestMsg = $Matches[2] } } }
  $cmds = @($log | ForEach-Object { if ($_ -match 'slow command ms=([0-9.]+) command="?(\w+)') { if ([double]$Matches[1] -ge 30) { "$($Matches[2]) $([int][double]$Matches[1])" } } }) -join ', '
  $stalls = @($log | ForEach-Object { if ($_ -match 'UI thread responding again ms=(\d+) command="?(\w+)') { "$($Matches[1]) in $($Matches[2])" } }) -join ', '
  $start = if ("$(@($log -match ': startup done ms=')[0])" -match 'startup done ms=(\d+)') { $Matches[1] } else { '?' }
  $drawn = @($log -match 'settings: page drawn')[0]
  $drawnMs = if ($drawn -match ' ms=(\d+)') { $Matches[1] } else { 'none' }
  $copies = @(Get-Process pecofence | Sort-Object StartTime | Select-Object -First 1 | ForEach-Object { $_.Modules } | Where-Object { $_.ModuleName -eq 'EmbeddedBrowserWebView.dll' }).Count
  $up = [int]((Get-Date) - (Get-CimInstance Win32_OperatingSystem).LastBootUpTime).TotalSeconds
  $row = "$what | box up $up s | start $start ms | the ask kept the UI thread $askedMs ms | worker's load $workerMs | longest message of the UI thread $longest ms ($longestMsg) | commands of 30 ms and more: $cmds | hang records: $stalls | environment asked $(& $since 'settings: WebView2 environment asked for') ms, ready $(& $since 'settings: WebView2 environment ready') ms after the process started | Settings: frame $(& $since 'settings: window frame shown') ms, page drawn $(& $since 'settings: page drawn') ms after the process started ($drawnMs ms after the frame) | plugin fence: page loading $(& $since 'web plugin: page loading') ms after the process started, first paint $paint | copies of the library in the process $copies"
  Log "WL $row"
  $script:WlRows += $row
  [IO.File]::WriteAllLines("$PfRun\webload.txt", [string[]]$script:WlRows)
  return @{ asked = $askedMs; longest = $longest; stalls = $stalls; copies = $copies; worker = $workerMs; drawn = $drawnMs }
}

Case 'setup: a plain start first'
CloseWindows
PfPlacePlugin "$Kit\webdemo" 'webboot'
if ($PfDebugBuild) { $env:PECOFENCE_WEBVIEW_ARGS = '--remote-debugging-port=9352' }
# --var Plain=0 leaves the plain start out: the measured start is then PecoFence's first since the
# box started, and the library's file has not been read ahead by an earlier run (a run of 3 s and
# more reads it), as when PecoFence starts with Windows.
if ($null -eq $Plain) { $Plain = 1 }
if ([int]$Plain) {
  PfStart
  Start-Sleep -Seconds 2
  PfQuit
  Check 'setup: PecoFence started and quit once without Settings or a web page' (-not (PfAlive)) ''
} elseif (-not (Test-Path "$PfApp\pecofence.exe")) {
  New-Item -ItemType Directory -Force $PfApp | Out-Null
  Copy-Item "$PfBin\*" $PfApp -Force
}

function WlSettings([int]$n) {
  trap { PfTrap $_; continue }
  Case "S$n Settings asked for with the start"
  WlStart @('--open-settings')
  $h = WaitWin 'PecoFence.Settings' 40
  $line = PfWaitLog 'settings: page drawn' 40
  Start-Sleep -Seconds 3
  $r = WlRow "S$n settings with the start" 'not asked'
  Check "S$n Settings comes up with its page" ($h -ne [IntPtr]::Zero -and [bool]$line) "window=$h page drawn after $($r.drawn) ms"
  Check "S$n (new) the ask for the environment keeps the UI thread under 50 ms" ($r.asked -ne 'not logged' -and [int]$r.asked -lt 50) "the ask took $($r.asked) ms; worker: $($r.worker)"
  Check "S$n the UI thread's longest message is under 300 ms" ($r.longest -lt 300) "longest message $($r.longest) ms; hang records (the guard judges them, the start's own apart): $($r.stalls)"
  Check "S$n one copy of WebView2's library is in the process" ($r.copies -eq 1) "copies $($r.copies)"
  CloseWindows
  PfQuit
}

function WlPrepare() {
  trap { PfTrap $_; continue }
  Case 'P a web plugin fence is made and its configuration kept'
  PfStart
  $fid = PfPluginFence 'Boot' '760,160,420,300' 'webboot'
  $line = PfWaitLog 'web plugin: page loading' 40
  Start-Sleep -Seconds 4
  PfQuit
  Remove-Item $Keep -Recurse -Force -ErrorAction SilentlyContinue
  New-Item -ItemType Directory -Force $Keep | Out-Null
  Copy-Item "$PfApp\config" "$Keep\config" -Recurse -Force
  Check 'P the fence ran its page and the configuration is kept' ([bool]$line -and (Test-Path "$Keep\config\config.json")) "fence $fid; kept: $(@(Get-ChildItem $Keep -Recurse -File).Count) files"
}

function WlFence([int]$n) {
  trap { PfTrap $_; continue }
  Case "W$n a web plugin fence there at the start"
  if (Get-Process pecofence -ErrorAction SilentlyContinue) { PfQuit }
  $have = Test-Path "$Keep\config\config.json"
  if ($have) {
    Remove-Item "$PfApp\config" -Recurse -Force -ErrorAction SilentlyContinue
    Copy-Item "$Keep\config" "$PfApp\config" -Recurse -Force
  }
  WlStart
  $line = PfWaitLog 'web plugin: page loading' 40
  $paint = 'not read (release build)'
  $log = @(Get-Content (PfLogPath) -Encoding UTF8)
  $t0 = WlMs (@($log -match ': process started')[0])
  if ($PfDebugBuild -and $t0 -and (CdpOpen -Url 'pecofence-plugin://webboot/*' -sec 15)) {
    $fp = 0
    for ($k = 0; $k -lt 20 -and -not $fp; $k++) {
      $fp = Js "(() => { const p = performance.getEntriesByType('paint'); const c = p.find(e => e.name === 'first-contentful-paint') || p[0]; return c ? Math.round(performance.timeOrigin + c.startTime) : 0; })()"
      if (-not $fp) { Start-Sleep -Milliseconds 300 }
    }
    if ($fp) { $paint = "$([long]$fp - $t0) ms after the process started" }
  }
  Start-Sleep -Seconds 3
  $r = WlRow "W$n web plugin fence at the start" $paint
  Check "W$n the kept configuration was there and the fence's page loads" ($have -and [bool]$line) "kept configuration=$have; $(if ($line) { 'page loading logged' } else { 'no page' })"
  Check "W$n (new) the ask for the environment keeps the UI thread under 50 ms" ($r.asked -ne 'not logged' -and [int]$r.asked -lt 50) "the ask took $($r.asked) ms; worker: $($r.worker)"
  Check "W$n the UI thread's longest message is under 300 ms" ($r.longest -lt 300) "longest message $($r.longest) ms; hang records (the guard judges them, the start's own apart): $($r.stalls)"
  Check "W$n one copy of WebView2's library is in the process" ($r.copies -eq 1) "copies $($r.copies)"
  PfQuit
}

function WlHeld([int]$n) {
  trap { PfTrap $_; continue }
  Case "H$n the browser's program file is kept from opening for 4 s when Settings is asked for"
  $exe = @(Get-ChildItem 'C:\Program Files (x86)\Microsoft\EdgeWebView\Application\*\msedgewebview2.exe' | Sort-Object FullName)[-1].FullName
  WlStart
  Start-Sleep -Seconds 5
  $n0 = @(Get-Content (PfLogPath) -Encoding UTF8).Count
  $out = "$PfRun\wl-hold-$n.txt"
  Start-Process powershell -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', 'C:\pf\kit\assets\hold-open.ps1', '-Path', ('"' + $exe + '"'), '-HoldMs', '4000', '-Out', $out -WindowStyle Hidden
  for ($i = 0; $i -lt 100 -and -not (Test-Path $out); $i++) { Start-Sleep -Milliseconds 100 }
  $sw = [Diagnostics.Stopwatch]::StartNew()
  Start-Process "$PfApp\pecofence-cli.exe" -ArgumentList 'settings', 'open-ui' -WindowStyle Hidden | Out-Null
  $frame = [IntPtr]::Zero
  for ($i = 0; $i -lt 400 -and $frame -eq [IntPtr]::Zero; $i++) { $frame = [G]::FindWindowW('PecoFence.Settings', [NullString]::Value); if ($frame -eq [IntPtr]::Zero) { Start-Sleep -Milliseconds 25 } }
  $frameMs = [int]$sw.ElapsedMilliseconds
  # While the open is held: does the UI thread answer.
  $ctl = [G]::FindWindowW('PecoFence.Control', [NullString]::Value)
  $ping = [Th]::MaxPing($ctl, 2500)
  $line = PfWaitLog 'settings: page drawn' 40
  Start-Sleep -Seconds 2
  $log = @(Get-Content (PfLogPath) -Encoding UTF8 | Select-Object -Skip $n0)
  $hold = "$((Get-Content $out -ErrorAction SilentlyContinue | ForEach-Object { ($_ -split ' ', 2)[1] -replace ':.*', '' }) -join ', ')"
  $longest = 0; $longestMsg = ''
  foreach ($one in $log) { if ($one -match 'slow message ms=([0-9.]+) msg=(\S+)') { if ([double]$Matches[1] -gt $longest) { $longest = [int][double]$Matches[1]; $longestMsg = $Matches[2] } } }
  $stalls = @($log | ForEach-Object { if ($_ -match 'UI thread responding again ms=(\d+) command="?(\w+)') { "$($Matches[1]) in $($Matches[2])" } }) -join ', '
  $asked = if ("$(@($log -match 'settings: WebView2 environment asked for')[0])" -match ' ms=(\d+)') { $Matches[1] } else { 'not logged' }
  $worker = @($log -match 'settings: WebView2 library loaded')[0]
  $workerSaid = if ("$worker" -match '( ms=\d+ .*)$') { $Matches[1].Trim() } else { 'none' }
  $drawn = if ("$line" -match ' ms=(\d+)') { $Matches[1] } else { 'none' }
  $row = "H$n | the hold: $hold | Settings' frame after $frameMs ms | the UI thread's longest answer while the open was held $ping ms | longest message of the UI thread $longest ms ($longestMsg) | hang records: $stalls | the ask kept the UI thread $asked ms | worker: $workerSaid | page drawn $drawn ms after the frame"
  Log "WL $row"
  $script:WlRows += $row
  [IO.File]::WriteAllLines("$PfRun\webload.txt", [string[]]$script:WlRows)
  Check "H$n the open of the browser's program file was held 4 s" ($hold -match 'broke' -and $hold -match 'released after 4000') "the hold: $hold"
  Check "H$n (new) the UI thread answers within 300 ms while the open is held, and has no hang record" ($ping -lt 300 -and $longest -lt 300 -and -not $stalls) "longest answer $ping ms, longest message $longest ms ($longestMsg), hang records: $stalls"
  Check "H$n Settings' page comes" ([bool]$line) "page drawn $drawn ms after the frame"
  CloseWindows
  PfQuit
}

if ($Part -match 'S') { for ($i = 1; $i -le [int]$Runs; $i++) { WlSettings $i } }
if ($Part -match 'P') { WlPrepare }
if ($Part -match 'W') { for ($i = 1; $i -le [int]$Runs; $i++) { WlFence $i } }
if ($Part -match 'H') { for ($i = 1; $i -le [int]$Runs; $i++) { WlHeld $i } }
Remove-Item Env:\PECOFENCE_WEBVIEW_ARGS -ErrorAction SilentlyContinue
