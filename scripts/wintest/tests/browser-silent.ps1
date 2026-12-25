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
#       actions none close reopen (closed and opened again half a second later) minimize menu clickpage delete quit
#   --var Hold=45000   another hold for the rounds whose hold is 10 s or more
# A browser that gives no answer while Settings shows its frame and the browser's window is not inside it yet,
# the UI thread answering, gets twice as long (nine seconds): nothing waits for it. A browser that made a web
# plugin's profile could be that silent for five seconds by itself (web-start-wait.ps1); ended in its fifth second, one
# had a successor that was as silent while WebView2's library made its window a child of Settings, and the UI
# thread stood 5.1 s (round 2026-12-18, plugin-local-load on a test box). The three rounds with a hold of 6 s at
# the setup stage are that start: the browser's window gets inside Settings 250 to 350 ms after the browser
# process shows, so a round may also find the UI thread waiting or the window inside, and the browser is ended
# then as in the long rounds. Measured 2026-12-19 on five boxes, nine stages from 100 to 600 ms: the released
# 0.5.6 and the build before ended the browser at 150, 200 and 250 ms with nothing waiting; after, it went on in
# 11 rounds of 27 (in 9 of them the watch had counted five silent checks or more) and its page came; the other
# 16 had the UI thread waiting or the window inside. Which of the three a round meets changes from run to run.
# Measured 2026-12-07 with holds of 45 s on four test boxes: before, the UI thread stood the whole hold in each
# round that waits (a quit 42 s); after, 4.4 to 4.8 s in 23 rounds, a quit 0.07 s; with holds of 3 s nothing
# is ended.
trap { PfTrap $_; continue }
if (-not (Get-Variable Rounds -ErrorAction SilentlyContinue)) { $Rounds = 'S:setup60:none:20000,S:setup290:none:20000,S:loaded:close:20000,S:loaded:minimize:20000,S:loaded:menu:20000,S:loaded:clickpage:20000,E:setup300:none:20000,E:loaded:close:20000,W:setup300:none:20000,W:loaded:delete:20000,W:loaded:quit:20000,S:loaded:close:3000,S:loaded:reopen:3000,E:loaded:close:3000,S:loaded:minimize:3000,S:loaded:menu:3000,W:loaded:delete:3000,S:setup150:none:6000,S:setup200:none:6000,S:setup250:none:6000' }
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
  [DllImport("user32.dll")] static extern IntPtr FindWindowExW(IntPtr parent, IntPtr after, IntPtr cls, IntPtr title);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll")] public static extern bool ShowWindowAsync(IntPtr h, int cmd);
  [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr h, int a, out int v, int n);
  // On the screen: visible, not minimized and not hidden by the window manager (cloaked).
  public static bool Seen(IntPtr h) { int v; return IsWindowVisible(h) && !IsIconic(h) && (DwmGetWindowAttribute(h, 14, out v, 4) != 0 || v == 0); }
  // Whether a window of one of the processes is somewhere inside the window.
  public static bool Inside(IntPtr h, int[] pids) {
    IntPtr c = IntPtr.Zero;
    while ((c = FindWindowExW(h, c, IntPtr.Zero, IntPtr.Zero)) != IntPtr.Zero) {
      uint pid; GetWindowThreadProcessId(c, out pid);
      if (Array.IndexOf(pids, (int)pid) >= 0 || Inside(c, pids)) return true;
    }
    return false;
  }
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
# The pointer goes to the first icon of Programs. Windows Server 2022 has no shortcut on its desktop.
if (-not (Get-ChildItem "$env:PUBLIC\Desktop\*.lnk", "$PfDesk\*.lnk" -ErrorAction SilentlyContinue)) { DeskLink 'Notepad.lnk' | Out-Null }
$n = 0; $nobody = 0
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
  $held = @(); $pids = @(); foreach ($p in @([Diagnostics.Process]::GetProcessesByName('msedgewebview2'))) { $held += [Silent]::Suspend($p.Id); $pids += $p.Id }
  $since = [Diagnostics.Stopwatch]::StartNew()
  $h = [G]::FindWindowW($cls, [NullString]::Value)
  # Whether the browser's window is inside Settings or the editor already (it gets there while the page is set up).
  $inside = $h -ne [IntPtr]::Zero -and $pids.Count -and [Silent]::Inside($h, [int[]]$pids)
  $r = if ($h -ne [IntPtr]::Zero) { Rect $h } else { $null }
  $quitMs = -1; $menu = $null; $seen1 = $null; $seen2 = $null
  switch ($action) {
    { $_ -in 'close', 'reopen' } { [L]::PostMessageW($h, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null; Start-Sleep -Milliseconds 400; $seen1 = [Silent]::Seen($h) }
    'reopen' { PfBg settings open-ui; Start-Sleep -Milliseconds 900; $seen2 = [Silent]::Seen($h) }
    'minimize' { [G]::Click($r.R - 120, $r.T + 15); Start-Sleep -Milliseconds 400; $seen1 = [Silent]::Seen($h) }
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
  # A browser suspended before it had a window: in 7 rounds of 96 the page came 5.2 s after the hold, in the others
  # within 0.3 s (2026-12-24, two builds alike). A page that is still missing gets eight seconds more.
  $page = if ($part -eq 'W') { 'web plugin: page loading' } elseif ($part -eq 'E') { 'smart fence editor: page ready' } else { 'settings: page ready' }
  if ($stage -ne 'loaded' -and $action -eq 'none') { for ($i = 0; $i -lt 40 -and -not @(@(LogLines $n0) -match $page).Count; $i++) { Start-Sleep -Milliseconds 200 } }
  $log = @(LogLines $n0)
  $stalls = @($log | ForEach-Object { if ($_ -match 'UI thread responding again ms=(\d+)') { [int]$Matches[1] } })
  $longest = if ($stalls.Count) { ($stalls | Measure-Object -Maximum).Maximum } else { 0 }
  $ended = @($log -match 'browser process ended: it gave no answer')
  # What the log has after the line of the ending: the page of the window, or of the web fence, made again.
  $after = if ($ended.Count) { @($log | Select-Object -Skip ([array]::IndexOf($log, $ended[0]) + 1)) } else { @() }
  $ready = @($after -match $page).Count
  $left = @([Diagnostics.Process]::GetProcessesByName('msedgewebview2') | Where-Object { $before -notcontains $_.Id }).Count
  $said = "UI thread stood $longest ms at the longest ($($stalls -join ', ')); browser ended: $($ended.Count); page made again after that: $ready; tooltip on a fence at 8 s: $tip; menu: $menu; quit: $quitMs ms; browser processes left: $left; PecoFence ran at the hold's end: $ran; the browser's window inside at the hold's start: $inside"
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
      $came = @($log -match $page).Count
      Check 'the browser was suspended before it had a window: nothing waited for it, and the page came after the hold' ($came -ge 1) $said
    }
    if (-not $early -and ($part -ne 'W' -or $stalls.Count)) { Check 'the browser that gave no answer was ended, once' ($ended.Count -eq 1) $said }
    if (-not $early -and $part -ne 'W' -and $action -in 'none', 'minimize', 'menu', 'clickpage') { Check 'the page was loaded again in the same window' ($ready -ge 1 -and ([G]::FindWindowW($cls, [NullString]::Value) -ne [IntPtr]::Zero)) $said }
    if ($part -eq 'W' -and $action -eq 'none' -and $ended.Count) { Check "the web fence's page was made again" ($ready -ge 1) $said }
    if ($action -eq 'close') { Check 'the window is gone' ([G]::FindWindowW($cls, [NullString]::Value) -eq [IntPtr]::Zero) $said }
    if ($tip -ne $null -and $part -ne 'W') { Check 'a fence shows its tooltip again' ($tip) $said }
    if ($action -eq 'menu') { Check 'the menu came' ($menu) $said }
  } else {
    # A hold of 6 s at the setup stage. When it begins, WebView2's library may be inside a call that waits for
    # the browser (the UI thread waits then), or the browser's window may be inside Settings already (the
    # fences may get no mouse): the browser is ended as in the long rounds. With neither, nothing waits.
    if ($stage -ne 'loaded' -and $longest -ge 1000) {
      Check 'the UI thread waited for the browser: it was ended, once' ($ended.Count -eq 1 -and $ran) $said
    } elseif ($stage -ne 'loaded' -and $inside) {
      Check "the browser's window was inside Settings: it was ended, once" ($ended.Count -eq 1 -and $ran) $said
    } else {
      # The watch says how many checks a browser was silent when it answers again: five or more, and left alone.
      $silent = @($log | ForEach-Object { if ($_ -match 'browser process answers again silent_checks=(\d+)') { [int]$Matches[1] } } | Where-Object { $_ -ge 5 })
      if ($stage -ne 'loaded' -and $silent.Count -and -not $ended.Count) { $nobody++; Log "left alone after $($silent -join ', ') silent checks" }
      Check 'a browser that is only slow is not ended' ($ended.Count -eq 0 -and $ran) $said
    }
    if ($stage -ne 'loaded') { Check 'its page came' (@($log -match 'settings: page ready').Count -ge 1) $said }
    # Up to 2026-12-24 hiding, minimizing and destroying the window waited for the browser's thread, as long as it was silent.
    if ($action -in 'close', 'reopen', 'minimize') {
      Check 'the window went out of sight at once, and nothing waited for the browser' (-not $seen1 -and $longest -eq 0) "in sight after 0.4 s: $seen1; $said"
      if ($action -eq 'close') { Check 'the window is gone after the hold' ([G]::FindWindowW($cls, [NullString]::Value) -eq [IntPtr]::Zero) $said }
      elseif ($action -eq 'minimize') {
        $down = [Silent]::IsIconic($h); [Silent]::ShowWindowAsync($h, 9) | Out-Null; Start-Sleep -Milliseconds 800
        Check 'the window is minimized after the hold, and comes back when it is asked for' ($down -and [Silent]::Seen($h)) "minimized: $down; in sight 0.8 s after a restore: $([Silent]::Seen($h))"
      }
      else { Check 'opened again meanwhile, the window is back at once and stays' ($seen2 -and [Silent]::Seen($h)) "in sight 0.9 s after the second open: $seen2, after the hold: $([Silent]::Seen($h))" }
    }
  }
  if ($part -eq 'W' -and (PfAlive)) { foreach ($x in @(@((PfJson fence list)) | Where-Object { $_ -and $_.title -eq 'Silent' })) { Pf fence delete "$($x.id)" | Out-Null } }
  CloseWindows
  if (PfAlive) { PfQuit }
  Start-Sleep -Seconds 1
}
# How many rounds met that stage is written down and not checked: in one run of four on the same box every
# round at 150, 200 and 250 ms found the UI thread waiting already.
Log "rounds in which a browser gave no answer for five checks or more, with Settings open and its window not inside yet, and was left alone: $nobody"
