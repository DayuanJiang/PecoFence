# GitHub #344 (pull request #351 by HamiyaYui): with 收起时缩到标题的宽度 on, a rolled-up fence at the right
# of the screen keeps its right edge (0.5.6 kept the left edge everywhere, so its row left the screen
# edge); one at the left or in the middle keeps its left edge as before.
# Parts (run.sh --var Part=...): A the row, the opening under the pointer and the arrow, B a row that is
# dragged, C the other ways a row gets its place (name, switch, command line, undo, tabs on the left,
# restart), D the frames on the screen of a fence at the right that rolls up and opens. Default: all.
#   --var Scale=150   at 150 %, run by tests/free-placement.sh --part A --steps gh344-compact-side.ps1
#   --var Speed=fast  (or instant) at another 展开动画快慢: part C has a run at each
if (-not $Part) { $Part = 'ABCD' }
if (-not $Scale) { $Scale = 100 }
$Fac = [int]$Scale / 100
function S($v) { return [int]($v * $Fac) }
trap { PfTrap $_; continue }
Add-Type @"
using System; using System.Runtime.InteropServices;
public class Edges344 {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
  static System.Threading.Thread t; static volatile bool on; static System.Collections.Generic.List<int[]> rows;
  // Every place the window has while it moves: left, right.
  public static void Watch(IntPtr h) {
    rows = new System.Collections.Generic.List<int[]>(); on = true;
    t = new System.Threading.Thread(() => { while (on) { RECT r; GetWindowRect(h, out r); int n = rows.Count; if (n == 0 || rows[n - 1][0] != r.L || rows[n - 1][1] != r.R) rows.Add(new int[] { r.L, r.R }); System.Threading.Thread.Sleep(1); } });
    t.IsBackground = true; t.Start();
  }
  public static int[][] Stop() { on = false; t.Join(2000); return rows.ToArray(); }
}
"@
Add-Type -ReferencedAssemblies System.Drawing @"
using System; using System.Drawing;
public class Ends344 {
  // The first and last x in line y whose brightness is not that of the line's first pixel (the desktop).
  public static int[] Of(Bitmap b, int y, int thr) {
    int first = -1, last = -1; Color c = b.GetPixel(0, y); int desk = c.R + c.G + c.B;
    for (int x = 0; x < b.Width; x++) { c = b.GetPixel(x, y); if (Math.Abs(c.R + c.G + c.B - desk) > thr) { if (first < 0) first = x; last = x; } }
    return new int[] { first, last };
  }
}
"@
if ($Scale -ne 100) {
  Case "the desktop at $Scale %"
  Set-Content C:\pf\resize-want.txt "$(S 1600)x$(S 900)@$Scale" -Encoding ASCII
  for ($k = 0; $k -lt 150 -and (Test-Path C:\pf\resize-want.txt); $k++) { Start-Sleep -Seconds 1 }
  Start-Sleep -Seconds 6
}
# After the new session of the line above: it starts with Windows' animations off.
$AnimWas = [Anim]::Get(); [Anim]::Set($true)
[G]::SystemParametersInfoW(0x25, 1, [NullString]::Value, 3) | Out-Null
$wa = [Windows.Forms.Screen]::PrimaryScreen.WorkingArea
function Park() { ParkMouse ($wa.Left + (S 420)) ($wa.Top + (S 760)); Start-Sleep -Milliseconds 500 }
function Hw($t) { return [G]::FindWindowW('PecoFence.Fence', $t) }
function Win($t) { return (Rect (Hw $t)) }
function Rs($r) { return "$($r.L),$($r.T) $($r.R - $r.L)x$($r.B - $r.T)" }
function RollIt($t) { Pf fence roll $t | Out-Null; Park; Start-Sleep -Milliseconds 900; return (Win $t) }
function OpenIt($t) { Pf fence unroll $t | Out-Null; Park; Start-Sleep -Milliseconds 900; return (Win $t) }
function Mid($r) { return ($r.L + $r.R) / 2 }
# The row dragged by its title so that its left edge comes to x, y; where it is after the drop.
function DragRow($t, $x, $y) {
  $r = Win $t; $gx = $r.L + (S 40); $gy = $r.T + (S 14)
  [G]::MoveTo($gx, $gy); Nap 120; MDown; Nap 60
  # Alt held: no snapping, the row lands where the pointer lets it go.
  [G]::KeyDown(0x12)
  Glide $gx $gy ($x + (S 40)) ($y + (S 14)) 14 20
  Nap 150; MUp; Nap 60; [G]::KeyUp(0x12); Park; Start-Sleep -Milliseconds 700
  return (Win $t)
}
$W = S 520; $H = S 300; $G8 = S 8
$xr = $wa.Right - $G8 - $W; $xc = [int](($wa.Left + $wa.Right - $W) / 2); $xl = $wa.Left + (S 110)
function Fresh() {
  PfFresh | Out-Null
  ClearFences | Out-Null
  Pf settings set rollUp.compactRolled true | Out-Null
  # 普通: the steps look at a fence on its way, and it is there for twice as long as with 快, the default.
  Pf settings set rollUp.rollSpeed $(if ($Speed) { $Speed } else { 'normal' }) | Out-Null
  Start-Sleep -Milliseconds 400
}

if ($Part -match 'A') {
  foreach ($style in 'fluent', 'liquidGlass') {
    Case "A $style setup"
    Fresh
    Pf settings set themeStyle $style | Out-Null
    Pf fence create --title 'RightTop' --rect "$xr,$($wa.Top + $G8),$W,$H" | Out-Null
    Pf fence create --title 'RightLow' --rect "$xr,$($wa.Bottom - $G8 - $H),$W,$H" | Out-Null
    Pf fence set 'RightLow' expandUpward true | Out-Null
    Pf fence create --title 'Middle' --rect "$xc,$($wa.Top + $G8),$W,$H" | Out-Null
    Pf fence create --title 'Left' --rect "$xl,$($wa.Top + $G8),$W,$H" | Out-Null
    Start-Sleep -Seconds 1; Park
    foreach ($t in 'RightTop', 'RightLow', 'Middle', 'Left') {
      Case "A $style $t"
      $o = Win $t
      [Edges344]::Watch((Hw $t))
      $r = RollIt $t
      $seen = [Edges344]::Stop()
      $want = if ($t -like 'Right*') { 'right' } else { 'left' }
      $off = if ($want -eq 'right') { [math]::Abs($r.R - $o.R) } else { [math]::Abs($r.L - $o.L) }
      Check "A $style ${t}: rolled up, the row is narrow and keeps its $want" (($r.R - $r.L) -lt (S 300) -and $off -le 1) "open $(Rs $o), rolled $(Rs $r)"
      $worst = 0
      foreach ($s in $seen) { $v = if ($want -eq 'right') { [math]::Abs($s[1] - $o.R) } else { [math]::Abs($s[0] - $o.L) }; if ($v -gt $worst) { $worst = $v } }
      Check "A $style ${t}: its $want stands still in every step of the roll-up" ($seen.Count -ge 4 -and $worst -le 1) "$($seen.Count) places, off by $worst at most"
      if ($t -eq 'RightLow') { Check "A $style ${t}: the row stays at the bottom" ([math]::Abs($r.B - $o.B) -le 1) "open bottom $($o.B), row bottom $($r.B)" }
      # The pointer rests on the row: the fence opens to its own place and goes back.
      [G]::MoveTo([int](Mid $r), $r.T + (S 14))
      [Edges344]::Watch((Hw $t)); Start-Sleep -Milliseconds 1500; $seen = [Edges344]::Stop()
      $p = Win $t
      Check "A $style ${t}: the pointer on the row opens the fence where it was" ($p.L -eq $o.L -and $p.R -eq $o.R -and ($p.B - $p.T) -gt (S 200)) "opened $(Rs $p), was $(Rs $o)"
      Park; Start-Sleep -Milliseconds 1100
      $q = Win $t
      Check "A $style ${t}: back in its row when the pointer has left" ($q.L -eq $r.L -and $q.R -eq $r.R -and $q.T -eq $r.T) "$(Rs $q), before $(Rs $r)"
      $f = FenceGet $t
      Check "A $style ${t}: the saved rect is the open fence's" ($f.rect.x -eq $o.L -and $f.rect.w -eq ($o.R - $o.L)) "saved $($f.rect.x) w $($f.rect.w), open $(Rs $o)"
      OpenIt $t | Out-Null
    }
    Shot "A-$style-open"
    # The names of a column stay in one line: at the right edge there, at the left edge in the middle.
    if ($style -eq 'fluent') {
      Case "A columns"
      Pf fence rename 'RightLow' 'RightLow with a longer name' | Out-Null
      Pf fence create --title 'Middle with a longer name' --rect "$xc,$($wa.Top + 2 * $G8 + $H),$W,$H" | Out-Null; Start-Sleep -Milliseconds 700
      $c = @{}; foreach ($t in 'RightTop', 'RightLow with a longer name', 'Middle', 'Middle with a longer name') { $c[$t] = RollIt $t }
      Check 'A: rows of different widths at the right end at the same edge' ($c['RightTop'].R -eq $c['RightLow with a longer name'].R -and $c['RightTop'].L -ne $c['RightLow with a longer name'].L) "$(Rs $c['RightTop']) and $(Rs $c['RightLow with a longer name'])"
      Check 'A: rows of different widths in the middle begin at the same edge' ($c['Middle'].L -eq $c['Middle with a longer name'].L -and $c['Middle'].R -ne $c['Middle with a longer name'].R) "$(Rs $c['Middle']) and $(Rs $c['Middle with a longer name'])"
      Shot 'A-columns'
      Pf fence delete 'Middle with a longer name' | Out-Null
      Pf fence rename 'RightLow with a longer name' 'RightLow' | Out-Null
      foreach ($t in 'RightTop', 'RightLow', 'Middle') { OpenIt $t | Out-Null }
    }
    # The arrow at the right end of the row: a right fence's row stays under the pointer when it
    # narrows, so a click in place opens it again; a middle fence's row waits for the pointer to go.
    foreach ($t in 'RightTop', 'Middle') {
      Case "A $style $t arrow"
      $o = Win $t; $ax = $o.R - (S 20); $ay = $o.T + (S 16)
      [G]::MoveTo($ax, $ay); Start-Sleep -Milliseconds 500; [G]::Click($ax, $ay); Start-Sleep -Milliseconds 900
      $r = Win $t; $narrow = ($r.R - $r.L) -lt (S 300)
      Check "A $style ${t}: the arrow rolls it up and stays under the pointer" (($r.B - $r.T) -lt (S 60) -and $ax -lt $r.R -and $ax -ge $r.L) "row $(Rs $r), pointer at $ax; narrow at once: $narrow"
      if ($t -eq 'RightTop') { Check "A $style ${t}: it narrows at once, its right edge does not move" ($narrow -and $r.R -eq $o.R) "row $(Rs $r), open $(Rs $o)" }
      [G]::Click($ax, $ay); Start-Sleep -Milliseconds 900
      $u = Win $t
      Check "A $style ${t}: a second click in place opens it" ($u.L -eq $o.L -and $u.R -eq $o.R -and $u.B -eq $o.B) "$(Rs $u), was $(Rs $o)"
      # A double click on the name at the left end: a right fence's row would narrow away from the pointer
      # and holds its width until the pointer goes, a middle fence's row narrows under it at once.
      [G]::MoveTo($o.L + (S 30), $ay); Start-Sleep -Milliseconds 400; DblClick ($o.L + (S 30)) $ay; Start-Sleep -Milliseconds 900
      $r = Win $t
      $wide = $r.L -eq $o.L -and $r.R -eq $o.R
      Check "A $style ${t}: rolled up by a double click on its name, the row stays under the pointer" (($r.B - $r.T) -lt (S 60) -and $r.L -eq $o.L -and $wide -eq ($t -eq 'RightTop')) "row $(Rs $r), open $(Rs $o)"
      Park; Start-Sleep -Milliseconds 900
      $r = Win $t
      $off = if ($t -eq 'RightTop') { [math]::Abs($r.R - $o.R) } else { [math]::Abs($r.L - $o.L) }
      Check "A $style ${t}: then it narrows to its side" (($r.R - $r.L) -lt (S 300) -and $off -le 1) "row $(Rs $r), open $(Rs $o)"
      OpenIt $t | Out-Null
    }
  }
}

if ($Part -match 'B') {
  Case 'B setup'
  Fresh
  Pf fence create --title 'Row' --rect "$xr,$($wa.Top + (S 200)),$W,$H" | Out-Null
  Start-Sleep -Seconds 1; Park
  $r = RollIt 'Row'; $rw = $r.R - $r.L
  $free = ($wa.Right - $wa.Left) - $rw
  # Places over the whole width: near an edge, and around the thirds, where the row alone and the open
  # fence would each be given another side.
  $xs = @((S 110), [int]($free / 3 - (S 70)), [int]($free / 3 - (S 20)), [int]($free / 3 + (S 25)), [int]($free / 2), [int]($free * 2 / 3 - (S 25)), [int]($free * 2 / 3 + (S 20)), [int]($free * 2 / 3 + (S 70)), ($free - $G8))
  foreach ($x in $xs) {
    Case "B the row dragged to x $x"
    $d = DragRow 'Row' ($wa.Left + $x) ($wa.Top + (S 200))
    Check "B ${x}: the row lands where it was let go" ([math]::Abs($d.L - $wa.Left - $x) -le 2 -and ($d.R - $d.L) -eq $rw) "row $(Rs $d)"
    # The pointer opens it and it comes back.
    [G]::MoveTo([int](Mid $d), $d.T + (S 14)); Start-Sleep -Milliseconds 1300; $p = Win 'Row'; Park; Start-Sleep -Milliseconds 1000; $q = Win 'Row'
    Check "B ${x}: opened by the pointer it is on the screen, and the row is back in its place" (($p.R - $p.L) -eq $W -and $p.L -ge $wa.Left -and $p.R -le $wa.Right -and $q.L -eq $d.L -and $q.R -eq $d.R) "opened $(Rs $p), row $(Rs $q), let go at $(Rs $d)"
    # Opened to stay and rolled up again.
    $o = OpenIt 'Row'; $q = RollIt 'Row'
    Check "B ${x}: opened and rolled up again, the row is in the same place" ($q.L -eq $d.L -and $q.R -eq $d.R) "open $(Rs $o), row $(Rs $q), let go at $(Rs $d)"
    # A restart.
    PfQuit; PfStart; Park; Start-Sleep -Seconds 1
    $q = Win 'Row'
    Check "B ${x}: after a restart the row is in the same place" ([math]::Abs($q.L - $d.L) -le 1 -and [math]::Abs($q.R - $d.R) -le 1) "row $(Rs $q), let go at $(Rs $d)"
  }
}

if ($Part -match 'C') {
  Case 'C setup'
  Fresh
  Pf fence create --title 'Side' --rect "$xr,$($wa.Top + (S 120)),$W,$H" | Out-Null
  Start-Sleep -Seconds 1; Park
  $o = Win 'Side'
  $r = RollIt 'Side'
  Case 'C a longer name'
  Pf fence rename 'Side' 'Side with a much longer name' | Out-Null; Start-Sleep -Milliseconds 900
  $n = Win 'Side with a much longer name'
  Check 'C: a longer name widens the row away from the screen edge' ($n.R -eq $o.R -and $n.L -lt $r.L - (S 20)) "row $(Rs $n), before $(Rs $r)"
  Pf fence rename 'Side with a much longer name' 'Side' | Out-Null; Start-Sleep -Milliseconds 900
  Case 'C the switch'
  Pf settings set rollUp.compactRolled false | Out-Null; Start-Sleep -Milliseconds 900
  $f = Win 'Side'
  Check 'C: switched off, the row has the fence''s width and place' ($f.L -eq $o.L -and $f.R -eq $o.R) "row $(Rs $f), open $(Rs $o)"
  Pf settings set rollUp.compactRolled true | Out-Null; Start-Sleep -Milliseconds 900
  $f = Win 'Side'
  Check 'C: switched on, it narrows to the right edge again' ($f.R -eq $o.R -and $f.L -eq $r.L) "row $(Rs $f), before $(Rs $r)"
  Case 'C the command line moves a rolled fence'
  Pf fence move 'Side' --x ($wa.Left + (S 110)) --y ($wa.Top + (S 120)) | Out-Null; Start-Sleep -Milliseconds 700
  $m = Win 'Side'
  Check 'C: moved to the left, the row is at the left of its rect' ($m.L -eq $wa.Left + (S 110)) "row $(Rs $m)"
  Pf fence move 'Side' --x $o.L --y $o.T | Out-Null; Start-Sleep -Milliseconds 700
  $m = Win 'Side'
  Check 'C: moved back, the row is at the right of its rect' ($m.R -eq $o.R) "row $(Rs $m)"
  Case 'C undo of a drag'
  $d = DragRow 'Side' ($wa.Left + (S 200)) ($wa.Top + (S 420))
  [G]::Click($d.L + (S 40), $d.T + (S 14)); Start-Sleep -Milliseconds 400
  Chord 0x11 0x5A; Start-Sleep -Milliseconds 1200; Park
  $u = Win 'Side'
  Check 'C: Ctrl+Z puts the dragged row back at the right edge' ($u.R -eq $o.R -and $u.T -eq $o.T) "row $(Rs $u), dragged to $(Rs $d), first $(Rs $r)"
  # Let go where the row alone is at the right and the open fence would be in the middle: the side the row
  # was let go at is part of its place, for a name that gets much longer and for Ctrl+Z as well.
  Case 'C a row at the right third: a longer name, undo'
  $d = DragRow 'Side' ($wa.Left + (S 1000)) ($wa.Top + (S 420))
  $s0 = (FenceGet 'Side').rect; $long = 'Side with a much, much longer name than it had before today'
  Pf fence rename 'Side' $long | Out-Null; Start-Sleep -Milliseconds 900
  $n = Win $long; $s1 = (FenceGet $long).rect
  Check 'C: a longer name leaves the right end of the row and the open fence where they are' ($n.R -eq $d.R -and $n.L -lt $d.L - (S 100) -and $s1.x -eq $s0.x -and $s1.w -eq $s0.w) "row $(Rs $n), before $(Rs $d); saved x $($s1.x) w $($s1.w), before x $($s0.x) w $($s0.w)"
  Pf fence rename $long 'Side' | Out-Null; Start-Sleep -Milliseconds 900
  $d2 = DragRow 'Side' ($wa.Left + (S 200)) ($wa.Top + (S 200))
  [G]::Click($d2.L + (S 40), $d2.T + (S 14)); Start-Sleep -Milliseconds 400
  Chord 0x11 0x5A; Start-Sleep -Milliseconds 1200; Park
  $u = Win 'Side'
  Check 'C: Ctrl+Z puts the row back where it stood' ([math]::Abs($u.L - $d.L) -le 1 -and $u.T -eq $d.T) "row $(Rs $u), stood at $(Rs $d), dragged to $(Rs $d2)"
  # Ctrl+Z while the fence opens under the pointer (its left edge moves at every step then).
  $d3 = DragRow 'Side' ($wa.Left + (S 1300)) ($wa.Top + (S 200))
  [G]::MoveTo([int](Mid $d3), $d3.T + (S 14)); Nap 60; [G]::Click([int](Mid $d3), $d3.T + (S 14))
  for ($i = 0; $i -lt 100; $i++) { $v = Win 'Side'; if (($v.B - $v.T) -gt ($d3.B - $d3.T)) { break }; Nap 8 }
  Chord 0x11 0x5A; Start-Sleep -Milliseconds 1200; Park; Start-Sleep -Milliseconds 700
  $u = Win 'Side'
  Check 'C: Ctrl+Z while the fence opens under the pointer puts it back as well' ([math]::Abs($u.L - $d.L) -le 1 -and $u.T -eq $d.T) "row $(Rs $u), stood at $(Rs $d), dragged to $(Rs $d3), opening at $(Rs $v)"
  # Two rolled-up fences selected and dragged together.
  Case 'C two rows dragged together'
  Pf fence move 'Side' --x $o.L --y $o.T | Out-Null
  Pf fence create --title 'Second' --rect "$($wa.Right - $G8 - (S 400)),$($o.T + (S 60)),$(S 400),$(S 200)" | Out-Null; Start-Sleep -Milliseconds 700
  $e = RollIt 'Second'; $a = Win 'Side'
  DragTo ($a.L - (S 60)) ($e.B + (S 40)) ($wa.Right - (S 30)) ($a.T + (S 4)) 12
  Start-Sleep -Milliseconds 300
  $a1 = Win 'Side'; $e1 = Win 'Second'
  [G]::MoveTo($a1.L + (S 40), $a1.T + (S 14)); Nap 150; MDown; Nap 60; [G]::KeyDown(0x12)
  Glide ($a1.L + (S 40)) ($a1.T + (S 14)) ($a1.L + (S 40) - (S 900)) ($a1.T + (S 14) + (S 120)) 16 20
  Nap 150; MUp; Nap 60; [G]::KeyUp(0x12); [G]::Press(0x1B); Park; Start-Sleep -Milliseconds 900
  $a2 = Win 'Side'; $e2 = Win 'Second'
  Check 'C: both rows moved by the same way' (($a2.L - $a1.L) -eq ($e2.L - $e1.L) -and ($a2.L - $a1.L) -lt - (S 800)) "Side $(Rs $a1) to $(Rs $a2), Second $(Rs $e1) to $(Rs $e2)"
  $a3 = OpenIt 'Side'; $a4 = RollIt 'Side'; $e3 = OpenIt 'Second'; $e4 = RollIt 'Second'
  Check 'C: opened and rolled up again, both are where they were let go' ($a4.L -eq $a2.L -and $e4.L -eq $e2.L -and $a3.L -ge $wa.Left -and $e3.L -ge $wa.Left) "Side $(Rs $a4) (open $(Rs $a3)), Second $(Rs $e4) (open $(Rs $e3))"
  Pf fence delete 'Second' | Out-Null
  # Opened by the pointer and dragged while it is open: its row is at the side it was let go at.
  Case 'C a fence opened by the pointer is dragged to the other side'
  Pf fence move 'Side' --x $o.L --y $o.T | Out-Null; Start-Sleep -Milliseconds 700
  $r5 = Win 'Side'; [G]::MoveTo([int](Mid $r5), $r5.T + (S 14)); Start-Sleep -Milliseconds 1400
  $p = Win 'Side'
  $gx = [int](Mid $r5); $gy = $p.T + (S 14)
  MDown; Nap 80; [G]::KeyDown(0x12); Glide $gx $gy ($wa.Left + (S 60) + $gx - $p.L) ($gy + (S 60)) 16 20; Nap 150; MUp; Nap 60; [G]::KeyUp(0x12); Start-Sleep -Milliseconds 400
  $m = Win 'Side'; Park; Start-Sleep -Milliseconds 1300
  $q = Win 'Side'
  $sv = (FenceGet 'Side').rect
  if (($q.B - $q.T) -gt (S 60)) { $q = RollIt 'Side' }
  Check 'C: its row is at the left of the place it was dragged to' ([math]::Abs($q.L - $sv.x) -le 1 -and $q.L -lt ($wa.Left + (S 200))) "row $(Rs $q), open $(Rs $m), saved x $($sv.x)"
  Pf fence move 'Side' --x $o.L --y $o.T | Out-Null; Start-Sleep -Milliseconds 700
  Case 'C tabs in a column on the left'
  Pf fence create --title 'Tab2' --rect "$($wa.Left + (S 200)),$($wa.Top + (S 500)),$(S 300),$(S 200)" | Out-Null; Start-Sleep -Milliseconds 700
  OpenIt 'Side' | Out-Null
  Pf fence merge 'Tab2' --into 'Side' | Out-Null
  Pf settings set tabBar left | Out-Null; Start-Sleep -Seconds 1; Park
  $o2 = Win 'Side'; $r2 = RollIt 'Side'
  Check 'C: a tab column rolls up to its column, at the left' ($r2.L -eq $o2.L -and ($r2.R - $r2.L) -lt ($o2.R - $o2.L)) "row $(Rs $r2), open $(Rs $o2)"
  Pf settings set tabBar top | Out-Null; Start-Sleep -Milliseconds 1200; Park
  $r3 = Win 'Side'
  Check 'C: the tabs back on top, the row is at the right edge' ($r3.R -eq $o2.R -and ($r3.R - $r3.L) -lt (S 400)) "row $(Rs $r3), open $(Rs $o2)"
  Pf settings set tabBar left | Out-Null; Start-Sleep -Milliseconds 1200; Park
  $r4 = Win 'Side'
  Check 'C: in a column again, at the left of the fence' ($r4.L -eq $o2.L) "row $(Rs $r4), open $(Rs $o2)"
  $o5 = OpenIt 'Side'
  Check 'C: opened, the fence is where it was' ($o5.L -eq $o2.L -and $o5.R -eq $o2.R) "$(Rs $o5), was $(Rs $o2)"
}
if ($Part -match 'D') {
  # The window's size and the picture drawn for it do not reach the screen together: before the picture
  # stood on the right edge (Motion::anchor_far) the row's right end drew back by up to 62 px in each roll-up. The
  # second round leaves the first six pictures of every animation out (PECOFENCE_HOLD_STEPS). The line that is
  # read: near the top edge in Fluent (lower down the shadow hides a gap), in the middle of the row in Liquid
  # Glass (its round corner is 16 px deep).
  GreyWallpaper
  foreach ($held in 0, 6) {
    if ($held) { $env:PECOFENCE_HOLD_STEPS = "$held" }
    Fresh
    $x0 = $wa.Right - (S 60) - $W
    Pf fence create --title 'Row' --rect "$x0,$($wa.Top + (S 60)),$W,$H" | Out-Null; Start-Sleep -Seconds 1
    # Liquid Glass draws its plate also in a step whose picture is left out: only Fluent there.
    foreach ($style in $(if ($held) { @('fluent') } else { @('fluent', 'liquidGlass') })) {
      Case "D $style, $held pictures left out"
      Pf settings set themeStyle $style | Out-Null; Start-Sleep -Milliseconds 700; Park
      $o = Win 'Row'; $line = if ($style -eq 'fluent') { S 3 } else { S 17 }; $all = 0; $moving = 0; $off = 0; $bad = @()
      foreach ($n in 1..3) {
        foreach ($act in 'roll', 'unroll') {
          ShownStart ($x0 - (S 40)) ($o.T + $line) ($W + (S 80)) 4
          Pf fence $act 'Row' | Out-Null; ShownStop 450
          for ($i = 0; $i -lt [Px]::Frames.Count; $i++) {
            $e = [Ends344]::Of([Px]::Frames[$i], 1, 24); $l = $e[0] - (S 40); $r = $e[1] - (S 40) - $W + 1
            $all++; if ($l -gt 2 -and [math]::Abs($l - ($W - (S 188))) -gt 4) { $moving++ }
            if ([math]::Abs($r) -gt 3) { $off++; if ($bad.Count -lt 6) { $bad += "$act $([Px]::Times[$i]) ms: $l..$r" } }
          }
          Start-Sleep -Milliseconds 400
        }
      }
      Check "D $style, $held pictures left out: the right end of the row and of the fence stays in its place in every frame" ($moving -ge 12 -and $off -eq 0) "$all frames, $moving of them on the way, the right end elsewhere in $off; $($bad -join ', ')"
    }
    PfQuit; Remove-Item Env:PECOFENCE_HOLD_STEPS -ErrorAction SilentlyContinue
  }
}
Case 'end'
PfQuit
[Anim]::Set($AnimWas)
if ($Scale -ne 100) {
  Set-Content C:\pf\resize-want.txt '1600x900' -Encoding ASCII
  for ($k = 0; $k -lt 150 -and (Test-Path C:\pf\resize-want.txt); $k++) { Start-Sleep -Seconds 1 }
}
