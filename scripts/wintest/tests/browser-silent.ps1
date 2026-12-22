# A WebView2 browser process that gives no answer. In Settings and the smart fence editor the browser's window
# is a child of PecoFence's window and has the keyboard: every call of Windows that changes the focus or what
# is shown waited for the browser's thread without a limit (45 s in the tests, as long as the browser was
# suspended): the hand-over of the keyboard to the page, closing or minimizing the window, a right-click menu
# on a fence; and after a click in the page the fences got no mouse. WebView2's own library waited the same
# way while it made a page, and a web plugin fence when its page was closed (the fence deleted, PecoFence
# quit). Now a browser that gives no answer for five checks in a row (about 4.5 s) is ended when the UI thread
# waits or Settings or the editor is open, and its pages are made again: Settings and the editor load their
# page again in the same window, a web plugin fence makes its page again; a quit no longer closes the pages
# one by one (hangwatch::watch_browser, App::host_browser_gone, App::shutdown).
# Every round is a fresh PecoFence. At a stage of the window's life every msedgewebview2.exe is suspended, one
# action follows, and the processes go on again after the hold.
#   --var Rounds=part:stage:action:holdMs,...   parts S (Settings), E (the editor, by the tray menu), W (a web
#       plugin fence); stages setup<ms> (that long after the first browser process showed) and loaded;
#       actions none close minimize menu clickpage delete quit
#   --var Hold=45000   another hold for the rounds whose hold is 10 s or more
# Measured 2026-12-07 with holds of 45 s on four test boxes: before, the UI thread stood the whole hold in each
# round that waits (a quit 42 s); after, 4.4 to 4.8 s in 23 rounds, a quit 0.07 s; with holds of 3 s nothing
# is ended.
trap { PfTrap $_; continue }
if (-not (Get-Variable Rounds -ErrorAction SilentlyContinue)) { $Rounds = 'S:setup60:none:20000,S:setup290:none:20000,S:loaded:close:20000,S:loaded:minimize:20000,S:loaded:menu:20000,S:loaded:clickpage:20000,E:setup300:none:20000,E:loaded:close:20000,W:setup300:none:20000,W:loaded:delete:20000,W:loaded:quit:20000,S:loaded:close:3000,S:loaded:menu:3000,W:loaded:delete:3000' }
if (-not (Get-Variable Hold -ErrorAction SilentlyContinue)) { $Hold = '' }
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Silent {
  [DllImport("kernel32.dll")] static extern IntPtr OpenProcess(uint access, bool inherit, int pid);
  [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
  [DllImport("ntdll.dll")] static extern int NtSuspendProcess(IntPtr h);
  [DllImport("ntdll.dll")] static extern int NtResumeProcess(IntPtr h);
  public static IntPtr Suspend(int pid) { var h = OpenProcess(0x0800, false, pid); if (h != IntPtr.Zero) NtSuspendProcess(h); return h; }
  public static void Resume(IntPtr h) { if (h != IntPtr.Zero) { NtResumeProcess(h); CloseHandle(h); } }
}
'@
. C:\pf\kit\user.ps1
function PfBg() { Start-Process "$PfApp\pecofence-cli.exe" -ArgumentList @($args | ForEach-Object { "$_" }) -WindowStyle Hidden | Out-Null }
function LogLines($skip) { return @(Get-Content (PfLogPath) -Encoding UTF8 -ErrorAction SilentlyContinue | Select-Object -Skip $skip) }
# The pointer comes onto the first icon of the fence Programs: does its tooltip come (the fences get the mouse)?
function TipComes() {
  [G]::MoveTo(1100, 830); Start-Sleep -Milliseconds 500
  $n = @(LogLines 0).Count
  [G]::MoveTo(1380, 80); Start-Sleep -Milliseconds 80; [G]::MoveTo(1392, 84)
  for ($i = 0; $i -lt 16; $i++) { Start-Sleep -Milliseconds 100; if (@(LogLines $n | Where-Object { $_ -match 'infotip shown' }).Count) { return $true } }
  return $false
}
$n = 0
foreach ($round in ($Rounds -split ',')) {
  $part, $stage, $action, $ms = $round -split ':'
  $ms = [int]$ms; if ($Hold -and $ms -ge 10000) { $ms = [int]$Hold }
  $long = $ms -ge 10000
  $n++
  Case "$n the browser gives no answer for $ms ms: $part, $stage, $action"
  if ($part -eq 'W') { PfPlacePlugin 'C:\pf\kit\assets\webdemo' 'websilent' }
  PfStart -Lang ''
  Start-Sleep -Seconds 4
  $before = @([Diagnostics.Process]::GetProcessesByName('msedgewebview2') | ForEach-Object { $_.Id })
  $n0 = @(LogLines 0).Count
  switch ($part) {
    'S' { PfBg settings open-ui }
    'E' { $m = TrayMenu; MenuPick '^New smart fence' $m | Out-Null }
    'W' { PfBg fence create --title Silent --script plugin:websilent --rect '700,300,420,300' }
  }
  $cls = if ($part -eq 'E') { 'PecoFence.SmartEditor' } else { 'PecoFence.Settings' }
  $sw = [Diagnostics.Stopwatch]::StartNew(); $seen = -1
  while ($sw.ElapsedMilliseconds -lt 8000 -and $seen -lt 0) { if (@([Diagnostics.Process]::GetProcessesByName('msedgewebview2') | Where-Object { $before -notcontains $_.Id }).Count) { $seen = [int]$sw.ElapsedMilliseconds } else { Start-Sleep -Milliseconds 3 } }
  if ($stage -match '^setup(\d+)$') { $t = [int]$Matches[1]; while ($sw.ElapsedMilliseconds -lt $seen + $t) { [Threading.Thread]::SpinWait(500) } }
  else {
    $want = if ($part -eq 'W') { 'web plugin: page set up, step by step' } elseif ($part -eq 'E') { 'smart fence editor: page ready' } else { 'settings: page drawn' }
    for ($i = 0; $i -lt 150 -and -not @(LogLines $n0 | Where-Object { $_ -match $want }).Count; $i++) { Start-Sleep -Milliseconds 100 }
    Start-Sleep -Milliseconds 1500
  }
  PfStallBegin "every browser process is suspended for $ms ms ($part, $stage, $action)"
  $held = @(); foreach ($p in @([Diagnostics.Process]::GetProcessesByName('msedgewebview2'))) { $held += [Silent]::Suspend($p.Id) }
  $since = [Diagnostics.Stopwatch]::StartNew()
  $h = [G]::FindWindowW($cls, [NullString]::Value)
  $r = if ($h -ne [IntPtr]::Zero) { Rect $h } else { $null }
  $quitMs = -1; $menu = $null
  switch ($action) {
    'close' { [L]::PostMessageW($h, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null }
    'minimize' { [G]::Click($r.R - 120, $r.T + 15) }
    'clickpage' { [G]::Click($r.L + 400, $r.T + 300) }
    'menu' { [G]::RClick(1392, 84) }
    'delete' { PfBg fence delete Silent }
    'quit' {
      $ctl = [G]::FindWindowW('PecoFence.Control', [NullString]::Value); $res = [IntPtr]::Zero
      [G]::SendMessageTimeoutW($ctl, 0x11, [IntPtr]0, [IntPtr]1, 2, 200, [ref]$res) | Out-Null
      [G]::SendMessageTimeoutW($ctl, 0x16, [IntPtr]1, [IntPtr]1, 2, 200, [ref]$res) | Out-Null
      $q = [Diagnostics.Stopwatch]::StartNew()
      while ($q.ElapsedMilliseconds -lt ($ms - 1000) -and (PfAlive)) { Start-Sleep -Milliseconds 50 }
      $quitMs = [int]$q.ElapsedMilliseconds
    }
  }
  # Seven and a half seconds after the suspension the browser is ended (a long hold) and the fences answer.
  $wait = [math]::Min($ms, 7500) - [int]$since.ElapsedMilliseconds; if ($wait -gt 0) { Start-Sleep -Milliseconds $wait }
  if ($action -eq 'menu' -and $long) { $menu = ((MenuWin 2) -ne [IntPtr]::Zero); CloseMenus }
  $tip = if ($action -ne 'quit' -and $long) { TipComes } else { $null }
  $rest = $ms - [int]$since.ElapsedMilliseconds; if ($rest -gt 0) { Start-Sleep -Milliseconds $rest }
  $ran = PfAlive
  foreach ($x in $held) { [Silent]::Resume($x) }
  # A short hold: the menu is looked for once the browser runs again (the look itself takes up to two seconds).
  if ($action -eq 'menu' -and -not $long) { $menu = ((MenuWin 2) -ne [IntPtr]::Zero); CloseMenus }
  PfStallEnd
  Start-Sleep -Seconds 4
  $log = @(LogLines $n0)
  $stalls = @($log | ForEach-Object { if ($_ -match 'UI thread responding again ms=(\d+)') { [int]$Matches[1] } })
  $longest = if ($stalls.Count) { ($stalls | Measure-Object -Maximum).Maximum } else { 0 }
  $ended = @($log -match 'browser process ended: it gave no answer')
  # What the log has after the line of the ending: the page of the window, or of the web fence, made again.
  $after = if ($ended.Count) { @($log | Select-Object -Skip ([array]::IndexOf($log, $ended[0]) + 1)) } else { @() }
  $ready = @($after -match $(if ($part -eq 'W') { 'web plugin: page loading' } elseif ($part -eq 'E') { 'smart fence editor: page ready' } else { 'settings: page ready' })).Count
  $left = @([Diagnostics.Process]::GetProcessesByName('msedgewebview2') | Where-Object { $before -notcontains $_.Id }).Count
  $said = "UI thread stood $longest ms at the longest ($($stalls -join ', ')); browser ended: $($ended.Count); page made again after that: $ready; tooltip on a fence at 8 s: $tip; menu: $menu; quit: $quitMs ms; browser processes left: $left; PecoFence ran at the hold's end: $ran"
  Log "RESULT $part | $stage | $action | $ms ms | $said"
  if ($ended.Count) { Log ($ended[0] -replace '^\S+\s+', '') }
  [IO.File]::AppendAllText("$PfRun\silent.txt", "$part | $stage | $action | $ms ms | $said`r`n")
  if ($action -eq 'quit') {
    Check 'PecoFence quit within a second and a half' ($quitMs -ge 0 -and $quitMs -lt 1500) $said
    Check 'no browser process of PecoFence is left four seconds after the hold' ($left -eq 0) $said
  } elseif ($long) {
    Check 'the fences answered again within six and a half seconds' ($longest -le 6500) $said
    Check 'PecoFence went on' ($ran) $said
    # A browser suspended while it still starts has no window: PecoFence does not wait for it and shares no
    # window with it, the watch cannot ask it and leaves it (its line: no window to ask yet). The page then
    # comes by itself after the hold. A box just started is that slow (round 2026-12-07: the first case as a
    # box's first job).
    $early = $stage -ne 'loaded' -and -not $stalls.Count -and -not $ended.Count -and @($log -match 'browser process has no window to ask yet').Count
    if ($early) {
      $came = @($log -match $(if ($part -eq 'W') { 'web plugin: page loading' } elseif ($part -eq 'E') { 'smart fence editor: page ready' } else { 'settings: page ready' })).Count
      Check 'the browser was suspended before it had a window: nothing waited for it, and the page came after the hold' ($came -ge 1) $said
    }
    if (-not $early -and ($part -ne 'W' -or $stalls.Count)) { Check 'the browser that gave no answer was ended, once' ($ended.Count -eq 1) $said }
    if (-not $early -and $part -ne 'W' -and $action -in 'none', 'minimize', 'menu', 'clickpage') { Check 'the page was loaded again in the same window' ($ready -ge 1 -and ([G]::FindWindowW($cls, [NullString]::Value) -ne [IntPtr]::Zero)) $said }
    if ($part -eq 'W' -and $action -eq 'none' -and $ended.Count) { Check "the web fence's page was made again" ($ready -ge 1) $said }
    if ($action -eq 'close') { Check 'the window is gone' ([G]::FindWindowW($cls, [NullString]::Value) -eq [IntPtr]::Zero) $said }
    if ($tip -ne $null -and $part -ne 'W') { Check 'a fence shows its tooltip again' ($tip) $said }
    if ($action -eq 'menu') { Check 'the menu came' ($menu) $said }
  } else {
    Check 'a browser that is only slow is not ended' ($ended.Count -eq 0 -and $ran) $said
  }
  if ($part -eq 'W' -and (PfAlive)) { foreach ($x in @(@((PfJson fence list)) | Where-Object { $_ -and $_.title -eq 'Silent' })) { Pf fence delete "$($x.id)" | Out-Null } }
  CloseWindows
  if (PfAlive) { PfQuit }
  Start-Sleep -Seconds 1
}
