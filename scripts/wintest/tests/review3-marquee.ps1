# Third review of the stress round 2026-11-27, the items of the desktop rectangle, the settings
# window and the cells redraw. Parts B to E fail on 1dea058b.
#   A  T1   the settings window closed by another program while it is resized and loses and
#           gets the keyboard: PecoFence stays (it also stayed on 1dea058b in 58 such closes: the
#           close inside a call to the browser was not met; this part guards the handler).
#           A finger is used first: with Windows' touch keyboard in the session such a close held
#           the UI thread for 1.8 to 2.0 s, 36 of 124 times up to 2026-12-24 (the guard of the run)
#   B  T2   a fence name typed, the page busy for half a second, the window closed: the name is kept
#   C  T5   two fences 2 px apart: a press on the edge of one sizes that one
#   D  T6   a right-click 2 px outside a fence's edge opens the fence's menu; a double-click 2 px
#           under its bottom edge fits the height
#   E  T11  a 「桌面」 with three loose icons: the pointer going from one to the next draws parts
#   F       a fence resized by the strip outside its edge, or by the edge itself: the strip is at
#           the new edge at once, a second press there resizes again (found by st-dndout)
#   G       a press on a fence's title puts all the fences' windows in order again: the strips
#           of the other fences stay (each was hidden for it and came back 80 ms later, which
#           cost 8 ms of every such press with thirty fences and 36 ms after it)
# A debug build (the page is read over CDP):
#   run.sh --bin target/wintest-bin-debug scripts/wintest/tests/review3-marquee.ps1
$env:PECOFENCE_WEBVIEW_ARGS = '--remote-debugging-port=9352'
$PfAllowLogErrors = $true
if (-not (Get-Variable Part -ErrorAction SilentlyContinue)) { $Part = 'ABCDEFG' }
Add-Type @'
using System; using System.Runtime.InteropServices; using System.Threading; using System.Diagnostics;
public static class Rv3 {
  [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr h, int cmd);
  [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int w, int cy, uint flags);
  [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr h);
  [StructLayout(LayoutKind.Sequential)] struct PT { public int x, y; }
  [StructLayout(LayoutKind.Sequential)] struct INFO { public uint type, id, frame, flags; public IntPtr dev, target; public PT px, hi, pxRaw, hiRaw; public uint time, count; public int data; public uint keys; public ulong perf; public uint change; }
  [StructLayout(LayoutKind.Sequential)] struct RC { public int l, t, r, b; }
  [StructLayout(LayoutKind.Sequential)] struct TOUCH { public INFO p; public uint flags, mask; public RC c, cRaw; public uint orientation, pressure; }
  [DllImport("user32.dll")] static extern bool InitializeTouchInjection(uint n, uint mode);
  [DllImport("user32.dll")] static extern bool InjectTouchInput(uint n, [In] TOUCH[] c);
  static bool Touch(int x, int y, uint flags) {
    var c = new TOUCH[1]; c[0].p.type = 2; c[0].p.flags = flags; c[0].p.px.x = x; c[0].p.px.y = y; c[0].mask = 7; c[0].orientation = 90; c[0].pressure = 32000;
    c[0].c.l = x - 2; c[0].c.r = x + 2; c[0].c.t = y - 2; c[0].c.b = y + 2; return InjectTouchInput(1, c);
  }
  // One tap of a finger.
  public static bool Tap(int x, int y) {
    if (!InitializeTouchInjection(1, 1) || !Touch(x, y, 0x10006)) return false;
    Thread.Sleep(60); return Touch(x, y, 0x40000);
  }
  // Sizes the window back and forth every few milliseconds for ms milliseconds, and takes
  // the keyboard away from it and gives it back (other: another window).
  public static Thread Resize(IntPtr h, IntPtr other, int x, int y, int w, int cy, int ms) {
    var t = new Thread(() => {
      var sw = Stopwatch.StartNew(); int i = 0;
      while (sw.ElapsedMilliseconds < ms) {
        i++; SetWindowPos(h, IntPtr.Zero, x, y, w + (i % 2) * 40, cy + (i % 3) * 20, 0x0014);
        if (i % 4 == 0) SetForegroundWindow((i % 8 == 0) ? other : h);
        Thread.Sleep(2);
      }
    });
    t.IsBackground = true; t.Start(); return t;
  }
}
'@
function SettingsWin() { return [G]::FindWindowW('PecoFence.Settings', [NullString]::Value) }
function CloseMsg($h) { $res = [IntPtr]::Zero; [G]::SendMessageTimeoutW($h, 0x10, [IntPtr]0, [IntPtr]0, 2, 5000, [ref]$res) | Out-Null }
function WinOf($title) { return (@([W]::Tops('PecoFence.Fence')) | Where-Object { [W]::Title($_) -eq $title } | Select-Object -First 1) }
function Draws($id, $since) {
  $n = @{ cells = 0; all = 0; scrolled = 0 }
  foreach ($l in @(PfLogAll | Where-Object { $_ -match 'content draw' -and $_ -match "fence=$id" })) {
    $at = LogTime $l
    if ($null -eq $at -or $at -lt $since) { continue }
    if ($l -match 'part="?([a-z]+)') { $n[$Matches[1]]++ }
  }
  return $n
}

Case 'setup'
CloseWindows
[Anim]::Set($true)
$made = @()
foreach ($i in 1..60) { $made += (DeskFile ('rv{0:d2}.txt' -f $i)) }
foreach ($i in 1..3) { $made += (DeskFile "loose$i.pf3") }
if ($Part -match 'A') { Log "a tap on the desktop: $([Rv3]::Tap(800, 600))"; Start-Sleep -Seconds 2 }
PfStart -Lang 'zh-CN'
Start-Sleep -Seconds 6
Pf settings set featureTips false | Out-Null
Pf settings set snapping.sizeToCells false | Out-Null
Pf settings set snapping.gapPx 0 | Out-Null
ClearFences | Out-Null
Start-Sleep -Seconds 2
# the sixty text files go into a fence that scrolls: 「桌面」 keeps the three loose icons
Pf fence create --title '滚动' --rect '1080,100,420,300' | Out-Null
Start-Sleep -Seconds 1
foreach ($g in 0..5) { $names = @(1..10 | ForEach-Object { 'rv{0:d2}.txt' -f ($g * 10 + $_) }); Pf item move @names --to '滚动' | Out-Null }
Start-Sleep -Seconds 3
Check 'setup' (PfAlive) ''

if ($Part -match 'A') {
  Case 'A T1: closed by another program while it is being resized'
  $gone = 0; $done = 0
  $rnd = New-Object Random 31
  foreach ($i in 1..12) {
    if (-not (PfAlive)) { PfStart -Lang 'zh-CN'; Start-Sleep -Seconds 4 }
    Pf settings open-ui | Out-Null
    $h = WaitWin 'PecoFence.Settings' 15; Start-Sleep -Milliseconds 2500
    if ($i -eq 1) { Log "the touch keyboard's module is in the program: $(@(Get-Process pecofence | ForEach-Object { $_.Modules } | Where-Object { $_.ModuleName -eq 'tiptsf.dll' }).Count)" }
    $r = Rect $h
    $th = [Rv3]::Resize($h, [G]::FindWindowW('Progman', [NullString]::Value), $r.L, $r.T, $r.R - $r.L, $r.B - $r.T, 500)
    Start-Sleep -Milliseconds $rnd.Next(40, 320)
    CloseMsg $h
    $th.Join(); Start-Sleep -Milliseconds 1500
    $done++
    if (-not (PfAlive)) { $gone++; Log "A cycle $($i): PecoFence is gone" }
    elseif ((SettingsWin) -ne [IntPtr]::Zero) { CloseMsg (SettingsWin); Start-Sleep -Milliseconds 1200 }
  }
  $pan = @(PfLogAll | Where-Object { $_ -cmatch 'PANIC location' -and $_ -match 'settings_host' }).Count
  Check 'A PecoFence is still there after every close, and no "already borrowed" in the settings window' ($gone -eq 0 -and $pan -eq 0) "$done closes while resizing: PecoFence gone $gone times; panic lines of settings_host: $pan"
  if (-not (PfAlive)) { PfStart -Lang 'zh-CN'; Start-Sleep -Seconds 4 }
}

if ($Part -match 'B') {
  Case 'B T2: a name typed, the page busy, the window closed'
  Pf fence create --title '改名前' --rect '140,500,300,200' | Out-Null
  Start-Sleep -Seconds 1
  $fid = (FenceGet '改名前').id
  $ok = PfSettings
  Check 'B settings page open' $ok ''
  PickFence $fid -Page | Out-Null
  Start-Sleep -Milliseconds 900
  PageClick '#fenceTitle'
  Chord 0x11 0x41; Start-Sleep -Milliseconds 100
  [G]::Type('忙时改的名'); Start-Sleep -Milliseconds 700
  # the page is busy for half a second from now on
  Js "(() => { setTimeout(() => { const t = Date.now(); while (Date.now() - t < 500) {} }, 10); return true; })()" | Out-Null
  Start-Sleep -Milliseconds 60
  $sw = [Diagnostics.Stopwatch]::StartNew()
  CloseMsg (SettingsWin)
  for ($k = 0; $k -lt 60 -and (SettingsWin) -ne [IntPtr]::Zero; $k++) { Start-Sleep -Milliseconds 50 }
  $closedMs = $sw.ElapsedMilliseconds
  Start-Sleep -Milliseconds 800
  $names = (@(PfJson fence list) | Where-Object { $_ -and $_.id } | ForEach-Object { $_.title }) -join ','
  Check 'B the name typed before the close is kept though the page answered half a second late' ($names -match '忙时改的名') "fences: $names; the window was gone after $closedMs ms"
  if ((SettingsWin) -ne [IntPtr]::Zero) { CloseMsg (SettingsWin); Start-Sleep -Seconds 1 }
}

if ($Part -match 'C') {
  Case 'C T5: two fences 2 px apart'
  Pf fence create --title '左' --rect '420,100,300,220' | Out-Null
  Pf fence create --title '右' --rect '722,100,300,220' | Out-Null
  Start-Sleep -Seconds 2
  DeskClick 1300 700 | Out-Null
  $a = WinOf '左'; $b = WinOf '右'
  $ra = Rect $a; $rb = Rect $b
  # the left edge of 右, 1 px inside it: 2 px from 左, under 左's strip
  [G]::MoveTo($rb.L + 1, $rb.T + 120); Start-Sleep -Milliseconds 400
  MDown; Start-Sleep -Milliseconds 120
  foreach ($s in 1..10) { [G]::MoveTo($rb.L + 1 + 4 * $s, $rb.T + 120); Start-Sleep -Milliseconds 25 }
  Start-Sleep -Milliseconds 300; MUp; Start-Sleep -Milliseconds 800
  $ra1 = Rect $a; $rb1 = Rect $b
  Check 'C a press on the left edge of 右 moves that edge; 左 stays as it was' ($rb1.L -ge $rb.L + 30 -and $ra1.R -eq $ra.R -and $ra1.L -eq $ra.L) "右 left edge $($rb.L) to $($rb1.L); 左 $($ra.L) to $($ra.R) before, $($ra1.L) to $($ra1.R) after"
  Pf fence move '左' --rect '420,100,300,220' | Out-Null; Pf fence move '右' --rect '722,100,300,220' | Out-Null; Start-Sleep -Seconds 1
  $ra = Rect $a; $rb = Rect $b
  # the right edge of 左, 1 px inside it: under 右's strip
  [G]::MoveTo($ra.R - 2, $ra.T + 120); Start-Sleep -Milliseconds 400
  MDown; Start-Sleep -Milliseconds 120
  foreach ($s in 1..10) { [G]::MoveTo($ra.R - 2 - 4 * $s, $ra.T + 120); Start-Sleep -Milliseconds 25 }
  Start-Sleep -Milliseconds 300; MUp; Start-Sleep -Milliseconds 800
  $ra2 = Rect $a; $rb2 = Rect $b
  Check 'C a press on the right edge of 左 moves that edge; 右 stays as it was' ($ra2.R -le $ra.R - 30 -and $rb2.L -eq $rb.L -and $rb2.R -eq $rb.R) "左 right edge $($ra.R) to $($ra2.R); 右 $($rb.L) to $($rb.R) before, $($rb2.L) to $($rb2.R) after"
  Pf fence delete '右' | Out-Null; Start-Sleep -Milliseconds 800; [G]::Press(0x1B)
}

if ($Part -match 'D') {
  Case 'D T6: the other buttons on the strip outside an edge'
  if (-not (WinOf '左')) { Pf fence create --title '左' --rect '420,100,300,220' | Out-Null; Start-Sleep -Seconds 2 }
  Pf fence move '左' --rect '420,100,300,320' | Out-Null; Start-Sleep -Seconds 1
  DeskClick 1300 700 | Out-Null
  $a = WinOf '左'; $ra = Rect $a
  [G]::MoveTo($ra.L - 2, $ra.T + 150); Start-Sleep -Milliseconds 500
  [G]::RClick($ra.L - 2, $ra.T + 150)
  $m = MenuWin 3
  $texts = if ($m -ne [IntPtr]::Zero) { MenuTexts $m } else { 'no menu' }
  CloseMenus
  Check 'D a right-click 2 px outside the left edge opens the fence''s menu' ($texts -match '重命名') "menu: $texts"
  # an empty fence 320 px high fits to less; 2 px under its bottom edge
  $h0 = $ra.B - $ra.T
  DblClick ($ra.L + 150) ($ra.B + 1); Start-Sleep -Milliseconds 1500
  $ra1 = Rect $a
  Check 'D a double-click 2 px under the bottom edge fits the height, as on the edge itself' (($ra1.B - $ra1.T) -lt $h0 -and (VisFences) -ge 1) "height $h0 px to $($ra1.B - $ra1.T) px; fences on screen $(VisFences)"
  if ((VisFences) -eq 0) { DblClick 1300 700; Start-Sleep -Seconds 1 }
}

if ($Part -match 'E') {
  Case 'E T11: a 「桌面」 with a few loose icons'
  $desk = (@(PfJson fence list) | Where-Object { $_ -and $_.kind -eq 'inbox' } | Select-Object -First 1)
  $loose = @(@(PfJson item list --fence '桌面') | Where-Object { $_ -and $_.name }).Count
  $p1 = ItemPt '桌面' 'loose1.pf3'; $p2 = ItemPt '桌面' 'loose2.pf3'
  [G]::MoveTo(1300, 760); Start-Sleep -Milliseconds 800
  $since = (Get-Date).ToUniversalTime()
  foreach ($hp in @($p1, $p2, $p1, $p2)) { [G]::MoveTo($hp[0], $hp[1]); Start-Sleep -Milliseconds 450 }
  [G]::MoveTo(1300, 760); Start-Sleep -Milliseconds 800
  $d = Draws $desk.id $since
  Check 'E the pointer going between two of its icons draws parts, not the whole surface' ($loose -lt 8 -and $d.cells -ge 6 -and $d.all -le 2) "$loose icons on 「桌面」; draws: cells $($d.cells), all $($d.all)"
}

if ($Part -match 'F') {
  Case 'F the strip outside an edge after the fence was resized'
  Pf fence create --title '改大小' --rect '700,520,300,220' | Out-Null
  Start-Sleep -Seconds 2
  DeskClick 1300 700 | Out-Null
  $a = WinOf '改大小'
  function EdgeCls() { $r = Rect $a; return [W]::RootClassAt($r.L - 2, $r.T + 110) }
  # A press $dx px from the left edge (negative: outside), dragged 30 px to the left.
  function EdgeDrag($dx) {
    $r = Rect $a
    [G]::MoveTo($r.L + $dx, $r.T + 110); Start-Sleep -Milliseconds 300
    MDown; Start-Sleep -Milliseconds 120
    foreach ($s in 1..6) { [G]::MoveTo($r.L + $dx - 5 * $s, $r.T + 110); Start-Sleep -Milliseconds 30 }
    MUp; Start-Sleep -Milliseconds 400
  }
  $rest = EdgeCls; $r0 = Rect $a
  EdgeDrag -2
  $c1 = EdgeCls; $r1 = Rect $a
  EdgeDrag -2
  $r2 = Rect $a
  Check 'F a press on the strip resizes the fence, and 0.4 s later a second press on the strip resizes it again' ($r1.L -le $r0.L - 25 -and $r2.L -le $r1.L - 25) "left edge $($r0.L), $($r1.L) after the first drag, $($r2.L) after the second; 2 px outside the edge: $rest at rest, $c1 after the first drag"
  # the same after a resize by the fence's own edge, 2 px inside it
  EdgeDrag 2
  $c3 = EdgeCls; $r3 = Rect $a
  EdgeDrag -2
  $r4 = Rect $a
  Check 'F after a resize by the edge itself a press on the strip resizes the fence too' ($r3.L -le $r2.L - 25 -and $r4.L -le $r3.L - 25) "left edge $($r2.L), $($r3.L) after the drag by the edge, $($r4.L) after the press on the strip; 2 px outside the edge after the drag by the edge: $c3"
}

if ($Part -match 'G') {
  Case 'G the strips of the other fences while a fence is raised'
  if (-not (WinOf '左')) { Pf fence create --title '左' --rect '420,100,300,220' | Out-Null }
  Pf fence create --title '另一个' --rect '1100,480,300,220' | Out-Null
  Start-Sleep -Seconds 2
  $a = WinOf '左'; $b = WinOf '另一个'
  $ra = Rect $a; $rb = Rect $b
  # 左 comes to the top first, so the press on 另一个 puts the windows in order again
  [G]::Click($ra.L + 150, $ra.T + 12); Start-Sleep -Milliseconds 700
  [G]::MoveTo($rb.L + 150, $rb.T + 12); Start-Sleep -Milliseconds 400
  $rest = [W]::RootClassAt($ra.L - 2, $ra.T + 110)
  # 另一个 is dragged a little by its title (the drag raises it); the strip of 左 is looked
  # at every few milliseconds for 0.3 s from then on
  MDown; Start-Sleep -Milliseconds 60
  foreach ($s in 1..4) { [G]::MoveTo($rb.L + 150 + 3 * $s, $rb.T + 12); Start-Sleep -Milliseconds 15 }
  $n = 0; $gone = 0
  $sw = [Diagnostics.Stopwatch]::StartNew()
  while ($sw.ElapsedMilliseconds -lt 300) { $n++; if ([W]::RootClassAt($ra.L - 2, $ra.T + 110) -ne 'PecoFence.GrabEdge') { $gone++ }; Start-Sleep -Milliseconds 5 }
  MUp; Start-Sleep -Milliseconds 500
  $after = [W]::RootClassAt($ra.L - 2, $ra.T + 110)
  Check 'G while another fence is raised by a drag of its title the strip outside this fence''s edge is there all the time' ($rest -eq 'PecoFence.GrabEdge' -and $gone -eq 0 -and $after -eq 'PecoFence.GrabEdge') "2 px outside the left edge of 左: $rest before 另一个 was dragged; of $n looks in the 0.3 s from its first move on $gone found no strip; $after half a second later"
  Pf fence delete '另一个' | Out-Null
}

Case 'cleanup'
PfQuit
foreach ($p in $made) { Remove-Item -LiteralPath $p -Force -ErrorAction SilentlyContinue }
Check 'cleanup' $true ''
