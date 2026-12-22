# Feedback #310, the offer after a rectangle on two monitors with different scales: the smallest fence
# the rectangle grows to is 160 x 128 DIPs at the scale of the monitor the rectangle is on, the added
# part stays inside that monitor's work area, and the fence made is where the pale rectangle stood.
# On each monitor: a row in the middle, a column next to the shared edge, a column next to the outer
# edge, a row next to the taskbar and a row next to the top edge (where the added part is pushed back
# from an edge, the fence keeps the snapping gap from it, and so does the pale rectangle); then
# rectangles drawn across the shared edge (--var Only=across runs these alone).
# Needs a console session with two monitors side by side, the left one the primary: a box prepared
# with hyperv/vdd-prep.ps1 and hyperv/vdd-two-monitors.ps1 (an RDP session gives every monitor one
# scale). Run by hand, not in suite.txt.
#   WINTEST_NO_RDP=1 run.sh --box <console box> scripts/wintest/tests/fb310-offer-two-monitors.ps1      (about 3 minutes)
trap { PfTrap $_; continue }
. C:\pf\kit\mon2.ps1
Add-Type @'
using System; using System.Collections.Generic; using System.Diagnostics; using System.Runtime.InteropServices; using System.Text; using System.Threading;
public static class V2 {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] struct MONITORINFOEX { public int cbSize; public RECT rc, work; public int flags; [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string dev; }
  delegate bool MonProc(IntPtr h, IntPtr dc, IntPtr rc, IntPtr p);
  delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumDisplayMonitors(IntPtr dc, IntPtr clip, MonProc cb, IntPtr p);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool GetMonitorInfoW(IntPtr h, ref MONITORINFOEX mi);
  [DllImport("shcore.dll")] static extern int GetDpiForMonitor(IntPtr h, int type, out uint x, out uint y);
  [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc f, IntPtr l);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern void mouse_event(uint f, int dx, int dy, uint data, UIntPtr extra);
  [DllImport("user32.dll")] static extern int GetSystemMetrics(int i);
  // "left top right bottom  work-left work-top work-right work-bottom  dpi  primary" per monitor, physical px, left to right, one per ';'.
  public static string Mons() {
    var l = new List<string>();
    EnumDisplayMonitors(IntPtr.Zero, IntPtr.Zero, delegate(IntPtr h, IntPtr dc, IntPtr rc, IntPtr p) {
      var mi = new MONITORINFOEX(); mi.cbSize = Marshal.SizeOf(typeof(MONITORINFOEX));
      uint dx = 96, dy = 96; GetDpiForMonitor(h, 0, out dx, out dy);
      if (GetMonitorInfoW(h, ref mi)) l.Add((mi.rc.L + 100000).ToString("D7") + " " + mi.rc.L + " " + mi.rc.T + " " + mi.rc.R + " " + mi.rc.B + " " + mi.work.L + " " + mi.work.T + " " + mi.work.R + " " + mi.work.B + " " + dx + " " + (mi.flags & 1));
      return true; }, IntPtr.Zero);
    l.Sort(StringComparer.Ordinal);
    return string.Join(";", l.ToArray());
  }
  // The pointer to a point of the virtual screen (physical px, any monitor), as real mouse input.
  public static void Move(int x, int y) {
    int vx = GetSystemMetrics(76), vy = GetSystemMetrics(77), vw = GetSystemMetrics(78), vh = GetSystemMetrics(79);
    mouse_event(0xC001, (int)Math.Round((x - vx) * 65535.0 / (vw - 1)), (int)Math.Round((y - vy) * 65535.0 / (vh - 1)), 0, UIntPtr.Zero);
  }
  static string Cls(IntPtr h) { var s = new StringBuilder(256); GetClassNameW(h, s, 256); return s.ToString(); }
  public static IntPtr Vis(string cls) {
    IntPtr found = IntPtr.Zero;
    EnumProc cb = (h, l) => { if (IsWindowVisible(h) && Cls(h) == cls) { found = h; return false; } return true; };
    EnumWindows(cb, IntPtr.Zero); GC.KeepAlive(cb);
    return found;
  }
  public static int WaitVis(string cls, int ms) { var sw = Stopwatch.StartNew(); while (sw.ElapsedMilliseconds < ms) { if (Vis(cls) != IntPtr.Zero) return (int)sw.ElapsedMilliseconds; Thread.Sleep(5); } return -1; }
  public static int WaitGone(string cls, int ms) { var sw = Stopwatch.StartNew(); while (sw.ElapsedMilliseconds < ms) { if (Vis(cls) == IntPtr.Zero) return (int)sw.ElapsedMilliseconds; Thread.Sleep(5); } return -1; }
  // "left,top wxh" of a window, physical px ("none" for no window).
  public static string Win(IntPtr h) { RECT r; if (h == IntPtr.Zero || !GetWindowRect(h, out r)) return "none"; return r.L + "," + r.T + " " + (r.R - r.L) + "x" + (r.B - r.T); }
  public static int[] WinRect(IntPtr h) { RECT r; if (h == IntPtr.Zero || !GetWindowRect(h, out r)) return new int[0]; return new[] { r.L, r.T, r.R, r.B }; }
}
'@
$OFFER = 'PecoFence.MarqueeOffer'
function VMarq($x0, $y0, $x1, $y1) {
  [V2]::Move($x0, $y0); Nap 200
  MDown; Nap 70
  for ($i = 1; $i -le 16; $i++) { [V2]::Move([int]($x0 + ($x1 - $x0) * $i / 16), [int]($y0 + ($y1 - $y0) * $i / 16)); Nap 22 }
  Nap 80
  MUp
}
function EscOffer() { [G]::Press(0x1B); [void][V2]::WaitGone($OFFER, 1500); Start-Sleep -Milliseconds 250 }
function Made() { return @(@(PfJson fence list) | Where-Object { $_ -and $_.kind -ne 'inbox' }) }
function Unmake() { foreach ($f in Made) { Pf fence delete $f.id | Out-Null }; Start-Sleep -Milliseconds 700 }
# The rectangle the buttons were shown for (the pale rectangle stands there), "x,y wxh" px, from the log.
function Pale() { $l = @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'marquee offer shown' }) | Select-Object -Last 1; if ($l -match 'rect=RECT \{ left: (-?\d+), top: (-?\d+), right: (-?\d+), bottom: (-?\d+) \}') { return "$($Matches[1]),$($Matches[2]) $([int]$Matches[3] - [int]$Matches[1])x$([int]$Matches[4] - [int]$Matches[2])" }; return 'none' }
function LastOffer() { $l = @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'the fence it offers' }) | Select-Object -Last 1; if ($l -match '(w=\d+ h=\d+ fence_w=.*)$') { return $Matches[1] }; return "$l" }
# One rectangle from x0,y0 to x1,y1 (px of the virtual screen) on monitor $m: the buttons, the pale
# rectangle, the log line and the fence made are compared with $want ("x,y wxh" px).
function One($m, [string]$name, $x0, $y0, $x1, $y1, [string]$want) {
  $n0 = LogCount 'the fence it offers'
  VMarq $x0 $y0 $x1 $y1
  $shown = [V2]::WaitVis($OFFER, 900)
  Start-Sleep -Milliseconds 1000
  $band = if ($shown -ge 0) { Pale } else { 'none' }
  $oh = [V2]::Vis($OFFER); $at = [V2]::Win($oh); $offerDpi = [V2]::GetDpiForWindow($oh); $or = [V2]::WinRect($oh)
  ShotAll "$($m.name)-$name-released"
  $line = LastOffer
  $got = 'no buttons'
  if ($shown -ge 0) {
    [Mon2]::Click($or[2] - [int](40 * $m.s), [int](($or[1] + $or[3]) / 2), $false); Start-Sleep -Milliseconds 1400
    [G]::Press(0x0D); Start-Sleep -Milliseconds 900
    $f = Made | Select-Object -First 1
    $got = 'buttons, no fence'
    if ($f) { $wr = (FenceGet $f.id).windowRect; $got = "$($wr.x),$($wr.y) $($wr.w)x$($wr.h)" }
    ShotAll "$($m.name)-$name-fence"
  }
  $inWork = $false; $offerOn = $false
  if ($got -match '^(-?\d+),(-?\d+) (\d+)x(\d+)$') { $fl = [int]$Matches[1]; $ft = [int]$Matches[2]; $fr = $fl + [int]$Matches[3]; $fb = $ft + [int]$Matches[4]; $inWork = ($fl -ge $m.wl -and $ft -ge $m.wt -and $fr -le $m.wr -and $fb -le $m.wb) }
  if ($or.Count -eq 4) { $offerOn = ($or[0] -ge $m.l -and $or[1] -ge $m.t -and $or[2] -le $m.r -and $or[3] -le $m.b) }
  $lineDpi = if ($line -match 'dpi=(\d+)') { [int]$Matches[1] } else { 0 }
  $detail = "drawn $x0,$y0 to $x1,$y1; buttons after $shown ms at $at (window dpi $offerDpi, on the monitor: $offerOn); pale rectangle $band; fence $got, wanted $want; inside the work area: $inWork; log: $line (new lines $((LogCount 'the fence it offers') - $n0))"
  Log "OBS $($m.name) $($name): $detail"
  Check "$($m.name) ($([int]($m.s * 100)) %) $($name): the fence is $want, where the pale rectangle stood, inside the work area, at the monitor's scale" ($got -eq $want -and $band -eq $got -and $inWork -and $lineDpi -eq $m.dpi -and $offerOn) $detail
  Unmake
  EscOffer
}

PfStart
Start-Sleep -Seconds 6
$mons = @(([V2]::Mons()) -split ';' | ForEach-Object { $p = $_.Trim() -split ' '; [pscustomobject]@{ l = [int]$p[1]; t = [int]$p[2]; r = [int]$p[3]; b = [int]$p[4]; wl = [int]$p[5]; wt = [int]$p[6]; wr = [int]$p[7]; wb = [int]$p[8]; dpi = [int]$p[9]; s = [int]$p[9] / 96.0; primary = ($p[10] -eq '1'); name = '' } })
Case 'two monitors'
Log "monitors: $(($mons | ForEach-Object { "$($_.l),$($_.t) to $($_.r),$($_.b) work $($_.wl),$($_.wt) to $($_.wr),$($_.wb) dpi $($_.dpi) primary=$($_.primary)" }) -join ' | ')"
Log "PecoFence's monitors: $((PfJson monitor list | ConvertTo-Json -Compress -Depth 5))"
$two = ($mons.Count -eq 2 -and $mons[0].primary -and $mons[0].r -eq $mons[1].l -and $mons[0].dpi -ne $mons[1].dpi)
Check 'two monitors side by side with different scales, the left one the primary' $two "$($mons.Count) monitors; dpi $(($mons | ForEach-Object { $_.dpi }) -join ', ')"
if ($two) {
  $mons[0].name = 'left'; $mons[1].name = 'right'
  $L = $mons[0]; $R = $mons[1]
  [void](ClearFences)
  # The rectangles of one monitor: what is drawn (from x0,y0 to x1,y1) and the fence expected
  # (left, top, width, height).
  function Plan($m) {
    $s = $m.s
    function P($dip) { return [int][math]::Round($dip * $s) }
    $mw = P 160; $mh = P 128; $gap = P 8   # the snapping gap a new fence keeps from a work-area edge
    # A fence let go within 10 DIPs of the middle of the work area goes there (the centre
    # lines): a rectangle that would start so near to it starts 30 DIPs earlier (a column 525
    # px high from 400 on a work area 1356 high came up at 416).
    function Off($at, $from, $to, $size) { $mid = [int](($from + $to) / 2 - $size / 2); if ([math]::Abs($at - $mid) -le (P 12)) { return $at - (P 30) }; return $at }
    $list = @()
    # a row 400 x 110 in the middle, drawn from its top-left corner
    $x = Off ($m.wl + 600) $m.wl $m.wr (P 400); $y = Off ($m.wt + 500) $m.wt $m.wb $mh
    $list += [pscustomobject]@{ name = 'a row in the middle'; d = @($x, $y, ($x + (P 400)), ($y + (P 110))); f = @($x, $y, (P 400), $mh) }
    # a column 100 x 300 that ends 10 before the shared edge, drawn towards that edge: the smallest
    # fence would cross the edge, so the added part comes back onto this monitor (300 DIPs
    # high, or as high as the work area leaves under 400: a monitor 900 high at 150 % has 828,
    # and a column of 450 from 400 was moved up to fit); the same at the outer edge
    $ch = [math]::Min((P 300), $m.wb - $m.wt - 400 - (P 40))
    $y = Off ($m.wt + 400) $m.wt $m.wb $ch
    $atRight = @(($m.wr - (P 110)), $y, ($m.wr - (P 10)), ($y + $ch)); $fRight = @(($m.wr - $gap - $mw), $y, $mw, $ch)
    $atLeft = @(($m.wl + (P 110)), $y, ($m.wl + (P 10)), ($y + $ch)); $fLeft = @(($m.wl + $gap), $y, $mw, $ch)
    if ($m.name -eq 'left') {
      $list += [pscustomobject]@{ name = 'a column at the shared edge'; d = $atRight; f = $fRight }
      $list += [pscustomobject]@{ name = 'a column at the outer edge'; d = $atLeft; f = $fLeft }
    } else {
      $list += [pscustomobject]@{ name = 'a column at the shared edge'; d = $atLeft; f = $fLeft }
      $list += [pscustomobject]@{ name = 'a column at the outer edge'; d = $atRight; f = $fRight }
    }
    # a row 400 x 80 that ends 10 over the taskbar, drawn downwards; one that ends 10 under the top
    # edge, drawn upwards
    $list += [pscustomobject]@{ name = 'a row over the taskbar'; d = @($x, ($m.wb - (P 90)), ($x + (P 400)), ($m.wb - (P 10))); f = @($x, ($m.wb - $gap - $mh), (P 400), $mh) }
    $list += [pscustomobject]@{ name = 'a row under the top edge'; d = @($x, ($m.wt + (P 90)), ($x + (P 400)), ($m.wt + (P 10))); f = @($x, ($m.wt + $gap), (P 400), $mh) }
    return $list
  }
  $plans = @{ left = @(Plan $L); right = @(Plan $R) }
  # 桌面 holds the desktop's icons, as small as a fence can be, on the left monitor: right of
  # the rows (which begin at 600 and are 400 DIPs wide) and under the row in the middle, at
  # the first height at which it is clear of every expected fence and level with none of
  # them. A new fence lines up with another fence's edge, on either monitor, when that pull is
  # shorter than the one to the gap from a work-area edge, and a rectangle drawn over a fence
  # selects it and offers nothing. With 桌面 moved by fixed numbers (made for 3840 x 2160) a
  # monitor of 2560 x 1440 refused the move, the resize put 桌面 into the work area's corner,
  # and the fences next to the shared edge and the taskbar stood level with it, at the edge,
  # without the gap; on monitors 1920 wide the column at the shared edge was drawn over it
  # (release test of 0.5.6, five arrangements).
  $iw = [int][math]::Round(160 * $L.s); $ih = [int][math]::Round(128 * $L.s)
  $ix = $L.wl + 600 + [int](480 * $L.s); $iy = -1
  $far = [int](18 * [math]::Max($L.s, $R.s)) + 4   # farther than a fence is pulled: the gap of 8 DIPs and the reach of 10
  for ($try = $L.wt + 500 + [int](168 * $L.s); $try + $ih -le $L.wb - $far -and $iy -lt 0; $try += $far) {
    $level = $false
    foreach ($c in @($plans.left) + @($plans.right)) {
      $f = $c.f
      if ([math]::Abs($try - $f[1]) -le $far -or [math]::Abs($try + $ih - $f[1] - $f[3]) -le $far -or [math]::Abs($ix - $f[0]) -le $far -or [math]::Abs($ix + $iw - $f[0] - $f[2]) -le $far) { $level = $true }
      if ($ix -lt $f[0] + $f[2] + $far -and $ix + $iw -gt $f[0] - $far -and $try -lt $f[1] + $f[3] + $far -and $try + $ih -gt $f[1] - $far) { $level = $true }
    }
    if (-not $level) { $iy = $try }
  }
  Pf fence set inbox desktopLayout false | Out-Null
  Pf fence resize inbox --w $iw --h $ih | Out-Null
  if ($iy -ge 0) { Pf fence move inbox --x $ix --y $iy | Out-Null }
  Start-Sleep -Seconds 1
  $ir = (FenceGet 'inbox').windowRect
  Check '桌面 stands where the steps put it, clear of the rectangles and level with none of their fences' ($iy -ge 0 -and $ir.x -eq $ix -and $ir.y -eq $iy -and $ir.w -eq $iw -and $ir.h -eq $ih) "asked $ix,$iy $($iw)x$ih (-1: no such place on this left monitor, which is smaller than 1920 x 1080); it stands at $($ir.x),$($ir.y) $($ir.w)x$($ir.h)"
  # A click on the bare desktop, left of the rows and above the columns.
  [Mon2]::Click($L.wl + 300, $L.wt + 300, $false); Start-Sleep -Milliseconds 500
  foreach ($m in $mons) {
    if ($Only -eq 'across') { continue }
    Case "$($m.name) monitor at $([int]($m.s * 100)) %"
    foreach ($c in $plans[$m.name]) {
      One $m $c.name $c.d[0] $c.d[1] $c.d[2] $c.d[3] "$($c.f[0]),$($c.f[1]) $($c.f[2])x$($c.f[3])"
    }
  }
  Case 'rectangles across the shared edge'
  # A new fence stands on one monitor, the one that holds the rectangle's centre (an older rule: the
  # fence of a rectangle that did not grow is moved there too). A row 192 px high grows to the
  # smallest fence of that monitor: 400 px of it on the left monitor, then 400 px of it on the right
  # one; last a rectangle 300 px high, which a fence fits in.
  $seen = @()
  foreach ($c in @(@(400, 200, 192, $L), @(200, 400, 192, $R), @(300, 300, 300, $R))) {
    # At a height both monitors have, with room under it for the tallest of the three.
    $y = [math]::Min($L.wb, $R.wb) - 420; $h = $c[2]; $on = $c[3]
    VMarq ($L.wr - $c[0]) $y ($R.wl + $c[1]) ($y + $h)
    $shown = [V2]::WaitVis($OFFER, 900)
    Start-Sleep -Milliseconds 1000
    $band = if ($shown -ge 0) { Pale } else { 'none' }
    $oh = [V2]::Vis($OFFER); $at = [V2]::Win($oh); $or = [V2]::WinRect($oh)
    ShotAll "across-$($c[0])-$h-released"
    $got = 'no buttons'
    if ($shown -ge 0) {
      [Mon2]::Click($or[2] - [int](40 * [V2]::GetDpiForWindow($oh) / 96.0), [int](($or[1] + $or[3]) / 2), $false); Start-Sleep -Milliseconds 1400
      [G]::Press(0x0D); Start-Sleep -Milliseconds 900
      $f = Made | Select-Object -First 1
      $got = 'buttons, no fence'
      if ($f) { $wr = (FenceGet $f.id).windowRect; $got = "$($wr.x),$($wr.y) $($wr.w)x$($wr.h)" }
      ShotAll "across-$($c[0])-$h-fence"
    }
    $wantH = [math]::Max($h, [int][math]::Round(128 * $on.s))
    $ok = $false
    if ($got -match '^(-?\d+),(-?\d+) (\d+)x(\d+)$') { $fl = [int]$Matches[1]; $fr = $fl + [int]$Matches[3]; $ok = ([int]$Matches[4] -eq $wantH -and $fl -ge $on.wl -and $fr -le $on.wr -and $band -match "x$wantH$") }
    $line = LastOffer
    Log "OBS across, $($c[0]) px on the left and $($c[1]) on the right, $h high: buttons after $shown ms at $at; pale rectangle $band; fence $got; wanted height $wantH on the $($on.name) monitor: $ok; log: $line"
    $seen += [pscustomobject]@{ text = "$($c[0])+$($c[1]) x $($h): pale rectangle $band, fence $got, wanted height $wantH on the $($on.name) monitor"; ok = $ok }
    Unmake
    EscOffer
  }
  Check 'a row across the shared edge grows to the smallest fence of the monitor that holds its centre, where its fence is made' (@($seen | Where-Object { -not $_.ok }).Count -eq 0) (($seen | ForEach-Object { $_.text }) -join '; ')
}
Case 'cleanup'
[void](ClearFences)
