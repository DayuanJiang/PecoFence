# Stress round 2026-11-27, agent "fence": 拖动栅栏换位置 and 点击收起或展开栅栏. One part per finding
# (run.sh --var Part=...); every check states the fixed behaviour, so on the build from before the
# round (run.sh --bin <df3bcdc6's build>) a FAIL is the finding showing.
#   c01  a hover-expanded fence's arrow keeps the glyph of a rolled fence and turns when a click
#        keeps the fence open (the click changed nothing on screen)
#   c02  收起时缩到标题的宽度: rolled up by a click on its title row, the row keeps its width
#        until the pointer leaves, so the second click at the same place opens it again
#   c04  Ctrl+Z after a title drag: the fence travels back to its place (167 ms), it does not jump;
#        pressed while the fence opens under the pointer, it is one step (the opening ended on the
#        way back, and the place there became a step of its own)
#   c05  a column of rolled fences opened one after another by their arrows: no open fence
#        covers the title row of the next, every arrow can be clicked
#   c07  a fence let go right over another one's title (a merge): the fence it joined has the
#        keyboard, so Ctrl+Z takes the merge back at once
#   c08  a title drag begun while the fence opens and cancelled (Esc, right button) after it has
#        opened: the fence is back with its own height, and the drag left no step for Ctrl+Z
#   c09  a hover expansion that pushes a fence over hand-placed desktop icons leaves them in
#        their cells
#   c10  a click on a tab of a fence that rests rolled up opens it on that tab (单击标题时 and
#        只在双击标题或点箭头时; the click only moved the highlight)
#   c11  a drag the lock refuses turns the pointer into the "not allowed" sign while the button
#        is held over the fence (only the far lock glyph dimmed)
#   c12  a fence dragged over another fence's title shows through while the drop would merge
#        (the merge and the landing place showed the same white outline)
#   c13  one Esc ends a Peek also after a fence's title was clicked, dragged or double-clicked
#   c16  a hover expansion that takes the arrow away from under the resting pointer (a row
#        pushed to the bottom of the screen, 向上展开): the click meant for the arrow keeps
#        the fence open (it fell on the icons' area and did nothing)
#   c03  a click on the arrow that opens the fence and takes the arrow away from under the
#        pointer (向上展开, a row at the bottom of the screen): the second click at the same
#        place rolls the fence up again (it fell on the icons' area and did nothing)
#   c15  Ctrl+Z after a fence was let go on hand-placed desktop icons: the fence goes back and
#        the icons it sent to other cells go back to theirs (they stayed where it sent them)
#   p14  (not in the default list: it measures time) the UI thread's work per frame while a
#        fence pushes eight fences, against the same fence pushing none
#   p09  (not in the default list: a measurement, --var Style=liquidGlass for that look) motion-09:
#        while a fence rolls, the pictures in which bare desktop shows between its plate and
#        its shadow
#   r01 ... recordings for the before / after clips (--var Tag=before|after), no checks
# Default: every c part. 1600 x 900 at 100 %.
#   --var Speed=fast  (or instant) at another 展开动画快慢: c03 and c04 have a run at each
if (-not $Part) { $Part = 'c01 c02 c04 c05 c16 c03 c07 c08 c09 c10 c11 c12 c13 c15' }
if (-not $Tag) { $Tag = 'after' }
trap { PfTrap $_; continue }
. C:\pf\kit\pixels.ps1
. C:\pf\kit\rec.ps1
Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @'
using System; using System.Collections.Generic; using System.Diagnostics; using System.Drawing; using System.Globalization; using System.Runtime.InteropServices; using System.Text; using System.Threading;
public static class SfTk {
  [StructLayout(LayoutKind.Sequential)] struct RECT { public int L, T, R, B; }
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("winmm.dll")] static extern uint timeBeginPeriod(uint ms);
  [DllImport("winmm.dll")] static extern uint timeEndPeriod(uint ms);
  static Thread t; static volatile bool on; static List<string> rows = new List<string>(); static Stopwatch sw;
  // Every rect one window has, read about once a millisecond: "ms L T W H" per change.
  public static void Start(IntPtr h) {
    if (on) Stop();
    rows = new List<string>(); sw = Stopwatch.StartNew(); on = true;
    t = new Thread(() => {
      timeBeginPeriod(1); string last = null;
      while (on) {
        RECT r; if (!GetWindowRect(h, out r)) { r.L = r.T = r.R = r.B = -1; }
        string v = r.L + " " + r.T + " " + (r.R - r.L) + " " + (r.B - r.T);
        if (v != last) { last = v; lock (rows) rows.Add(sw.Elapsed.TotalMilliseconds.ToString("F0", CultureInfo.InvariantCulture) + " " + v); }
        Thread.Sleep(1);
      }
      timeEndPeriod(1);
    });
    t.IsBackground = true; t.Priority = ThreadPriority.AboveNormal; t.Start();
  }
  [StructLayout(LayoutKind.Sequential)] struct CI { public int cb; public int flags; public IntPtr h; public int x, y; }
  [DllImport("user32.dll")] static extern bool GetCursorInfo(ref CI ci);
  [DllImport("user32.dll")] static extern IntPtr LoadCursorW(IntPtr inst, IntPtr id);
  [DllImport("user32.dll")] static extern bool DrawIconEx(IntPtr dc, int x, int y, IntPtr icon, int w, int h, uint step, IntPtr brush, uint flags);
  // The pointer's shape now: "no" (the not-allowed sign), "arrow", "move" or "other".
  public static string Pointer() {
    var ci = new CI(); ci.cb = Marshal.SizeOf(typeof(CI)); if (!GetCursorInfo(ref ci)) return "unknown";
    if (ci.h == LoadCursorW(IntPtr.Zero, (IntPtr)32648)) return "no";
    if (ci.h == LoadCursorW(IntPtr.Zero, (IntPtr)32512)) return "arrow";
    if (ci.h == LoadCursorW(IntPtr.Zero, (IntPtr)32646)) return "move";
    return "other";
  }
  // The pointer's picture (a screen copy has none in it), four times its size on white.
  public static void PointerPng(string path) {
    var ci = new CI(); ci.cb = Marshal.SizeOf(typeof(CI)); if (!GetCursorInfo(ref ci)) return;
    using (var b = new Bitmap(160, 160)) {
      using (var g = Graphics.FromImage(b)) { g.Clear(Color.White); var dc = g.GetHdc(); DrawIconEx(dc, 16, 16, ci.h, 128, 128, 0, IntPtr.Zero, 3); g.ReleaseHdc(dc); }
      b.Save(path);
    }
  }
  // How far apart the dark and the light of a picture are (5th to 95th percentile of brightness).
  public static int Contrast(Bitmap b) {
    var hist = new int[256]; int n = b.Width * b.Height;
    for (int y = 0; y < b.Height; y++) for (int x = 0; x < b.Width; x++) { var c = b.GetPixel(x, y); hist[(c.R * 3 + c.G * 6 + c.B) / 10]++; }
    int lo = 0, hi = 255, s = 0;
    for (int i = 0; i < 256; i++) { s += hist[i]; if (s * 20 >= n) { lo = i; break; } }
    s = 0; for (int i = 255; i >= 0; i--) { s += hist[i]; if (s * 20 >= n) { hi = i; break; } }
    return hi - lo;
  }
  // motion-09: pictures of a strip (x, y, w, h) taken as fast as they come while a fence rolls.
  static List<int[]> roll = new List<int[]>(); static List<double> rollT = new List<double>(); static List<int> rollH = new List<int>(); static int rw, rh;
  static int[] Pixels(Bitmap b) { var d = b.LockBits(new Rectangle(0, 0, b.Width, b.Height), System.Drawing.Imaging.ImageLockMode.ReadOnly, System.Drawing.Imaging.PixelFormat.Format32bppArgb); var p = new int[b.Width * b.Height]; Marshal.Copy(d.Scan0, p, 0, p.Length); b.UnlockBits(d); return p; }
  public static int RollWatch(IntPtr fence, int x, int y, int w, int h, int ms) {
    roll.Clear(); rollT.Clear(); rollH.Clear(); rw = w; rh = h; var watch = Stopwatch.StartNew(); int[] prev = null; int taken = 0;
    while (watch.ElapsedMilliseconds < ms) {
      RECT r; GetWindowRect(fence, out r); double t = watch.Elapsed.TotalMilliseconds; int[] f;
      using (var b = new Bitmap(w, h, System.Drawing.Imaging.PixelFormat.Format32bppArgb)) { using (var g = Graphics.FromImage(b)) g.CopyFromScreen(x, y, 0, 0, new Size(w, h)); f = Pixels(b); }
      taken++;
      bool same = prev != null; if (same) for (int k = 0; k < f.Length; k++) if (f[k] != prev[k]) { same = false; break; }
      if (same) continue; prev = f; roll.Add(f); rollT.Add(t); rollH.Add(r.B - r.T);
    }
    return taken;
  }
  // Per distinct picture, against the picture of the same strip without the fence: the bare rows (mean
  // difference of a row at most 0.5 of 255; a run of 3 or more) between the plate and the shadow under it.
  // Returns "pictures with such a band / distinct pictures / most bare rows" and one line per picture.
  public static string RollReport(Bitmap background, int skipTop) {
    var bg = Pixels(background); var sb = new StringBuilder(); int bands = 0, most = 0;
    for (int i = 0; i < roll.Count; i++) {
      var f = roll[i]; var d = new double[rh];
      for (int y = 0; y < rh; y++) { long s = 0; for (int x = 0; x < rw; x++) { int p = f[y * rw + x], q = bg[y * rw + x]; s += Math.Max(Math.Abs((p & 255) - (q & 255)), Math.Max(Math.Abs(((p >> 8) & 255) - ((q >> 8) & 255)), Math.Abs(((p >> 16) & 255) - ((q >> 16) & 255)))); } d[y] = (double)s / rw; }
      int end = -1; for (int y = rh - 1; y >= 0; y--) if (d[y] > 0.5) { end = y; break; }
      int gapTop = -1, gapBottom = -1, run = 0;
      for (int y = end; y >= skipTop; y--) { if (d[y] <= 0.5) { if (run == 0) gapBottom = y; run++; gapTop = y; } else { if (run >= 3) break; run = 0; gapTop = gapBottom = -1; } }
      if (run < 3) { gapTop = gapBottom = -1; }
      int bare = gapTop >= 0 ? gapBottom - gapTop + 1 : 0; if (bare > 0) { bands++; if (bare > most) most = bare; }
      sb.Append("t=" + rollT[i].ToString("F0") + " window_h=" + rollH[i] + " last_drawn_row=" + end + " bare_rows=" + bare + (gapTop >= 0 ? " from_row=" + gapTop : "") + (char)10);
    }
    string head = bands + " / " + roll.Count + " / " + most;
    roll.Clear();
    return head + (char)10 + sb.ToString();
  }
  public static double Now() { return sw == null ? 0 : sw.Elapsed.TotalMilliseconds; }
  public static string[] Stop() { on = false; if (t != null) t.Join(1000); lock (rows) return rows.ToArray(); }
  // Which way a chevron in the picture points: "up" (the tip above: an open fence), "down" (a
  // rolled one), "none". Ink is what differs from the picture's most common brightness; the
  // tip is the end where the two strokes meet (the narrow end).
  public static string Chevron(Bitmap b) {
    int w = b.Width, h = b.Height; var lum = new int[w * h]; var hist = new int[256];
    for (int y = 0; y < h; y++) for (int x = 0; x < w; x++) { var c = b.GetPixel(x, y); int l = (c.R * 3 + c.G * 6 + c.B) / 10; lum[y * w + x] = l; hist[l]++; }
    int bg = 0; for (int i = 1; i < 256; i++) if (hist[i] > hist[bg]) bg = i;
    var spans = new List<int>();
    for (int y = 0; y < h; y++) {
      int lo = -1, hi = -1;
      for (int x = 0; x < w; x++) if (Math.Abs(lum[y * w + x] - bg) > 30) { if (lo < 0) lo = x; hi = x; }
      if (lo >= 0) spans.Add(hi - lo);
    }
    if (spans.Count < 3) return "none";
    int top = spans[0] + spans[1], bottom = spans[spans.Count - 1] + spans[spans.Count - 2];
    if (top + 4 < bottom) return "up";
    if (bottom + 4 < top) return "down";
    return "none";
  }
}
'@
$SfFiles = @('季度报告 2026 第三季度.docx', '预算表.xlsx', '会议纪要（修订版）.txt', '读书笔记.md', '发票.pdf', '旅行计划.txt', 'a.txt', '合同.docx', '清单.txt')
function Park() { ParkMouse 1450 300; Start-Sleep -Milliseconds 400 }
function Hw($t) { return [G]::FindWindowW('PecoFence.Fence', $t) }
function Win($t) { return (Rect (Hw $t)) }
function WinS($t) { $r = Win $t; return "$($r.L),$($r.T),$($r.R - $r.L),$($r.B - $r.T)" }
function WinH($t) { $r = Win $t; return $r.B - $r.T }
function TitlePt($t) { $r = Win $t; return @(($r.L + 100), ($r.T + 18)) }
function ChevronPt($t) { $r = Win $t; return @(($r.R - 20), ($r.T + 18)) }
function Saved($t) { $f = FenceGet $t; return "rect=$($f.rect.x),$($f.rect.y),$($f.rect.w),$($f.rect.h) window=$($f.windowRect.x),$($f.windowRect.y),$($f.windowRect.w),$($f.windowRect.h) rolled=$($f.rolledUp)" }
function RDown() { [G]::mouse_event(8, 0, 0, 0, [UIntPtr]::Zero) }
function RUp() { [G]::mouse_event(16, 0, 0, 0, [UIntPtr]::Zero) }
function Steps($x, $y, $dx, $dy, $n, $ms) { for ($i = 1; $i -le $n; $i++) { [G]::MoveTo($x + $dx * $i, $y + $dy * $i); if ($ms -gt 0) { Start-Sleep -Milliseconds $ms } } }
# The arrow of a fence, as a picture of its 24 x 24 px middle, and which way it points.
function ChevronDir($t) { $r = Win $t; $b = [Px]::Grab($r.R - 32, $r.T + 6, 24, 24); $d = [SfTk]::Chevron($b); $b.Dispose(); return $d }
function HoverArrow($t) { $c = ChevronPt $t; [G]::MoveTo($c[0] - 3, $c[1]); [G]::MoveTo($c[0], $c[1]) }

Case 'setup'
CloseWindows
foreach ($n in $SfFiles) { Set-Content -LiteralPath (Join-Path $PfDesk $n) 'stress' }
[Anim]::Set($true)
# An RDP session shows only an outline while a window is dragged: show the window itself.
[G]::SystemParametersInfoW(0x25, 1, [NullString]::Value, 3) | Out-Null
PfStart -Script @('sleep 3600000')
ClearFences | Out-Null
# 普通: the steps look at a fence on its way, and it is there for twice as long as with 快, the default.
Pf settings set rollUp.rollSpeed $(if ($Speed) { $Speed } else { 'normal' }) | Out-Null
# --var Style=liquidGlass runs the parts under that look (default: Fluent).
if ($Style) { Pf settings set themeStyle $Style | Out-Null; Start-Sleep -Milliseconds 2500 }

if ($Part -match 'c01|r01') {
  Pf fence create --title 资料 --rect '300,160,320,300' | Out-Null
  Pf item move "$PfDesk\预算表.xlsx" "$PfDesk\发票.pdf" "$PfDesk\a.txt" "$PfDesk\合同.docx" "$PfDesk\清单.txt" --to 资料 | Out-Null
  Start-Sleep -Seconds 1
}
if ($Part -match 'c01') {
  Case '01 the arrow of a hover-expanded fence'
  # What the arrow looks like at rest: open (pointer on it) and rolled.
  HoverArrow 资料; Start-Sleep -Milliseconds 700
  $open = ChevronDir 资料
  $c = ChevronPt 资料; [G]::Click($c[0], $c[1]); Start-Sleep -Milliseconds 900
  $rolled = ChevronDir 资料
  Check '01 the kit reads the arrow: up on an open fence, down on a rolled one' ($open -eq 'up' -and $rolled -eq 'down') "open '$open', rolled '$rolled'"
  Park; Start-Sleep -Milliseconds 600
  foreach ($k in 1, 2) {
    HoverArrow 资料; Start-Sleep -Milliseconds 1300
    $h = WinH 资料; $peek = ChevronDir 资料
    Check "01 hover-expanded ($k): the fence is open and its arrow is still the one of a rolled fence" ($h -gt 200 -and $peek -eq 'down' -and (FenceGet 资料).rolledUp) "window height $h, arrow '$peek', rolledUp=$((FenceGet 资料).rolledUp)"
    $c = ChevronPt 资料; [G]::Click($c[0], $c[1]); Start-Sleep -Milliseconds 700
    $kept = ChevronDir 资料
    Check "01 a click on the arrow ($k): the fence is kept open and the arrow has turned" ((WinH 资料) -gt 200 -and $kept -eq 'up' -and -not (FenceGet 资料).rolledUp) "window height $(WinH 资料), arrow '$kept', rolledUp=$((FenceGet 资料).rolledUp)"
    Park; Start-Sleep -Milliseconds 1200
    Check "01 the pointer leaves ($k): it stays open" ((WinH 资料) -gt 200) "window height $(WinH 资料)"
    # rolled up again by its arrow, the pointer leaves
    $c = ChevronPt 资料; [G]::Click($c[0], $c[1]); Start-Sleep -Milliseconds 900; Park; Start-Sleep -Milliseconds 600
  }
  # A hover expansion that ends by itself: the arrow is the rolled one before, during and after.
  HoverArrow 资料; Start-Sleep -Milliseconds 1300
  $during = ChevronDir 资料
  $c = ChevronPt 资料; [G]::MoveTo($c[0], $c[1] - 60)
  $seen = @()
  foreach ($i in 1..14) { Start-Sleep -Milliseconds 50; $seen += (ChevronDir 资料) }
  Start-Sleep -Milliseconds 600
  Check '01 a hover expansion that ends by itself never shows the arrow of an open fence' ($during -eq 'down' -and ($seen -notcontains 'up') -and (ChevronDir 资料) -eq 'down' -and (WinH 资料) -lt 60) "during '$during', while it rolls up: $($seen -join ' '), after '$(ChevronDir 资料)', height $(WinH 资料)"
  # The double-click on the title of a hover-expanded fence keeps it open too: the arrow turns.
  $p = TitlePt 资料; [G]::MoveTo($p[0] - 3, $p[1]); [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 1300
  DblClick $p[0] $p[1]; Start-Sleep -Milliseconds 700
  Check '01 a double-click on the title of a hover-expanded fence keeps it open and turns the arrow' ((WinH 资料) -gt 200 -and (ChevronDir 资料) -eq 'up' -and -not (FenceGet 资料).rolledUp) "height $(WinH 资料), arrow '$(ChevronDir 资料)'"
  Park
  # Animations off: the same glyphs, at once.
  [Anim]::Set($false); Start-Sleep -Milliseconds 800
  $c = ChevronPt 资料; [G]::Click($c[0], $c[1]); Start-Sleep -Milliseconds 600; Park; Start-Sleep -Milliseconds 500
  HoverArrow 资料; Start-Sleep -Milliseconds 900
  $peek = ChevronDir 资料
  $c = ChevronPt 资料; [G]::Click($c[0], $c[1]); Start-Sleep -Milliseconds 200
  Check '01 with animations off: rolled arrow while hover-expanded, open arrow 0.2 s after the click' ($peek -eq 'down' -and (ChevronDir 资料) -eq 'up') "hover-expanded '$peek', after the click '$(ChevronDir 资料)'"
  [Anim]::Set($true); Start-Sleep -Milliseconds 800
  Park
}
if ($Part -match 'r01') {
  Pf fence roll 资料 | Out-Null; Start-Sleep -Milliseconds 900; Park
  RecStart "01-$Tag" -X 300 -Y 90 -W 340 -H 300 -Fps 30
  RecMark '鼠标停在收起栅栏的箭头上，栅栏自动展开'
  # at the lower right corner of the arrow's box, so the clip's pointer leaves the glyph in view
  $r = Win 资料; $c = @(($r.R - 9), ($r.T + 30))
  [G]::MoveTo($c[0] - 3, $c[1]); [G]::MoveTo($c[0], $c[1]); Start-Sleep -Milliseconds 1700
  RecMark '点一下箭头'
  [G]::Click($c[0], $c[1]); Start-Sleep -Milliseconds 1500
  RecMark '再点一下箭头'
  [G]::Click($c[0], $c[1]); Start-Sleep -Milliseconds 1500
  RecStop
  Park
}
if ($Part -match 'c01|r01') { Pf fence delete 资料 | Out-Null; Start-Sleep -Milliseconds 600 }


if ($Part -match 'c02|r02') {
  Pf fence create --title 资料夹 --rect '300,160,320,300' | Out-Null
  Pf item move "$PfDesk\预算表.xlsx" "$PfDesk\发票.pdf" "$PfDesk\a.txt" --to 资料夹 | Out-Null
  Pf settings set rollUp.compactRolled true | Out-Null
  Start-Sleep -Seconds 1; Park
}
if ($Part -match 'c02') {
  Case '02 收起时缩到标题的宽度: rolled up by a click on the arrow'
  foreach ($k in 1, 2) {
    $c = ChevronPt 资料夹; [G]::MoveTo($c[0] - 30, $c[1]); Start-Sleep -Milliseconds 400
    [G]::Click($c[0], $c[1]); Start-Sleep -Milliseconds 1000
    $rolled = WinS 资料夹
    Check "02 rolled up by its arrow ($k): the row keeps its width while the pointer rests on it" ($rolled -eq '300,160,320,36' -and (FenceGet 资料夹).rolledUp) "window $rolled"
    # the second click at the same place opens it again
    [G]::Click($c[0], $c[1]); Start-Sleep -Milliseconds 1000
    Check "02 a second click at the same place ($k) opens the fence" ((WinS 资料夹) -eq '300,160,320,300' -and -not (FenceGet 资料夹).rolledUp) "window $(WinS 资料夹)"
    # rolled up again, the pointer leaves: now the row narrows
    [G]::Click($c[0], $c[1]); Start-Sleep -Milliseconds 800
    [G]::MoveTo($c[0], $c[1] - 80); Start-Sleep -Milliseconds 700
    $r = Win 资料夹
    Check "02 the pointer leaves ($k): the rolled row narrows to its title" (($r.R - $r.L) -lt 260 -and ($r.B - $r.T) -eq 36 -and $r.L -eq 300) "window $(WinS 资料夹)"
    Pf fence unroll 资料夹 | Out-Null; Start-Sleep -Milliseconds 900; Park
  }
  # the pointer leaves while it still rolls up
  $c = ChevronPt 资料夹; [G]::Click($c[0], $c[1]); Start-Sleep -Milliseconds 40; [G]::MoveTo($c[0], $c[1] - 80); Start-Sleep -Milliseconds 900
  $r = Win 资料夹
  Check '02 the pointer leaves during the roll-up: narrow when it has landed' (($r.R - $r.L) -lt 260 -and ($r.B - $r.T) -eq 36) "window $(WinS 资料夹)"
  Pf fence unroll 资料夹 | Out-Null; Start-Sleep -Milliseconds 900; Park
  # rolled by the command line with the pointer away: narrow at once, as before
  Pf fence roll 资料夹 | Out-Null; Start-Sleep -Milliseconds 900
  $r = Win 资料夹
  Check '02 rolled by the command line: narrow' (($r.R - $r.L) -lt 260) "window $(WinS 资料夹)"
  Pf fence unroll 资料夹 | Out-Null; Start-Sleep -Milliseconds 900
}
if ($Part -match 'r02') {
  RecStart "02-$Tag" -X 280 -Y 130 -W 400 -H 360 -Fps 25
  $r = Win 资料夹; $c = @(($r.R - 9), ($r.T + 30))
  RecMark '点箭头收起'
  [G]::MoveTo($c[0] - 30, $c[1]); Start-Sleep -Milliseconds 400; [G]::MoveTo($c[0], $c[1]); Start-Sleep -Milliseconds 300
  [G]::Click($c[0], $c[1]); Start-Sleep -Milliseconds 1400
  RecMark '鼠标不动，再点一下'
  [G]::Click($c[0], $c[1]); Start-Sleep -Milliseconds 1500
  RecStop
  Park
}
if ($Part -match 'c02|r02') { Pf settings set rollUp.compactRolled false | Out-Null; Pf fence delete 资料夹 | Out-Null; Start-Sleep -Milliseconds 600 }


if ($Part -match 'c04|r04') {
  Pf fence create --title 撤销 --rect '300,200,300,260' | Out-Null
  Pf item move "$PfDesk\预算表.xlsx" "$PfDesk\发票.pdf" "$PfDesk\a.txt" --to 撤销 | Out-Null
  Start-Sleep -Seconds 1; Park
}
# Ctrl+Z after a title drag: how many places the window took on its way back and how long it took.
function UndoTrip($t) {
  [SfTk]::Start((Hw $t)); Start-Sleep -Milliseconds 60
  Chord 0x11 0x5A; Start-Sleep -Milliseconds 800
  $rows = @([SfTk]::Stop() | ForEach-Object { $p = $_ -split ' '; [pscustomobject]@{ ms = [int]$p[0]; x = [int]$p[1]; y = [int]$p[2] } })
  $ms = if ($rows.Count -gt 1) { $rows[-1].ms - $rows[1].ms } else { 0 }
  return [pscustomobject]@{ places = $rows.Count - 1; ms = $ms; path = (($rows | Select-Object -First 8 | ForEach-Object { "$($_.ms):$($_.x),$($_.y)" }) -join ' ') }
}
if ($Part -match 'c04') {
  Case '04 Ctrl+Z after a move: the fence travels back'
  foreach ($k in 1, 2) {
    $p = TitlePt 撤销; DragTo $p[0] $p[1] ($p[0] + 500) ($p[1] + 120) 16
    $moved = WinS 撤销
    $u = UndoTrip 撤销
    Check "04 Ctrl+Z ($k): the fence is back at its place" ((WinS 撤销) -eq '300,200,300,260' -and (FenceGet 撤销).rect.x -eq 300) "moved to $moved, now $(Saved 撤销)"
    # (Windows Server 2022 on a test box draws a picture every 31 ms: five places.)
    Check "04 Ctrl+Z ($k): it travels there (4 places or more in 100 to 300 ms), it does not jump" ($u.places -ge 4 -and $u.ms -ge 100 -and $u.ms -le 300) "$($u.places) places in $($u.ms) ms: $($u.path)"
  }
  # a rolled fence travels back too
  Pf fence roll 撤销 | Out-Null; Start-Sleep -Milliseconds 900; Park
  $p = TitlePt 撤销; DragTo $p[0] $p[1] ($p[0] + 400) ($p[1] + 200) 16
  [G]::MoveTo(1450, 300); Start-Sleep -Milliseconds 900
  $u = UndoTrip 撤销
  Check '04 Ctrl+Z on a rolled fence: back at its place, by a glide' ((WinS 撤销) -eq '300,200,300,36' -and $u.places -ge 4) "$(Saved 撤销); $($u.places) places in $($u.ms) ms"
  # (review 2, S13) a rolled fence made narrower at its left edge: Ctrl+Z gives the width back
  $r = Win 撤销; DragTo ($r.L + 2) ($r.T + 18) ($r.L + 82) ($r.T + 18) 10; Start-Sleep -Milliseconds 600
  $narrow = Saved 撤销
  [G]::MoveTo(1450, 300); Start-Sleep -Milliseconds 900
  $u = UndoTrip 撤销
  Check '04 Ctrl+Z after a rolled fence was made narrower at its left edge: place and width are back' ($narrow -match 'rect=3[5-9]\d,200,2\d\d,260' -and (WinS 撤销) -eq '300,200,300,36' -and (FenceGet 撤销).rect.w -eq 300) "resized to $narrow; now $(Saved 撤销)"
  # a rolled fence moved and then opened by its arrow: Ctrl+Z takes it back open
  $p = TitlePt 撤销; DragTo $p[0] $p[1] ($p[0] + 400) ($p[1] + 200) 16
  $c = ChevronPt 撤销; [G]::Click($c[0], $c[1]); Start-Sleep -Milliseconds 1200; [G]::MoveTo(1450, 300); Start-Sleep -Milliseconds 600
  $opened = Saved 撤销
  $u = UndoTrip 撤销
  Check '04 Ctrl+Z after a rolled fence was moved and then opened: back at its place, open and saved as open' ((WinS 撤销) -eq '300,200,300,260' -and -not (FenceGet 撤销).rolledUp) "moved and opened: $opened; now $(Saved 撤销)"
  # a rolled fence moved twice, Ctrl+Z while it opens under the pointer: the opening ends while the fence is on
  # its way back. The next Ctrl+Z takes the first move back.
  Pf fence move 撤销 --x 300 --y 200 | Out-Null; Pf fence roll 撤销 | Out-Null; Start-Sleep -Milliseconds 900; Park
  $p = TitlePt 撤销; DragTo $p[0] $p[1] ($p[0] + 200) ($p[1] + 40) 16; Park; Start-Sleep -Milliseconds 1200; $first = WinS 撤销
  $p = TitlePt 撤销; DragTo $p[0] $p[1] ($p[0] + 400) ($p[1] + 200) 16
  # (a click on the title row begins the wait of the hover again)
  Park; Start-Sleep -Milliseconds 900; $p = TitlePt 撤销; [G]::Click($p[0], $p[1])
  for ($i = 0; $i -lt 200 -and (WinH 撤销) -le 36; $i++) { Start-Sleep -Milliseconds 5 }
  if ($Speed -ne 'fast') { Start-Sleep -Milliseconds 200 }
  $h = WinH 撤销; Chord 0x11 0x5A; Start-Sleep -Milliseconds 1200; Park; Start-Sleep -Milliseconds 900
  $one = WinS 撤销; Chord 0x11 0x5A; Start-Sleep -Milliseconds 900; $two = WinS 撤销
  Check '04 Ctrl+Z while a moved fence opens under the pointer, then once more: each takes one move back' ($h -gt 36 -and $one -eq $first -and $two -eq '300,200,300,36') "$h px high at Ctrl+Z; after it $one, was $first; after the next $two"
  Pf fence unroll 撤销 | Out-Null; Start-Sleep -Milliseconds 900; Park
  # a resize is put back at once (another size)
  $r = Win 撤销; DragTo ($r.L + 150) ($r.B - 2) ($r.L + 150) ($r.B + 96) 8
  $u = UndoTrip 撤销
  Check '04 Ctrl+Z after a resize: the size is back' ((WinS 撤销) -eq '300,200,300,260') "$(Saved 撤销); $($u.places) places"
  # animations off: one step
  [Anim]::Set($false); Start-Sleep -Milliseconds 800
  $p = TitlePt 撤销; DragTo $p[0] $p[1] ($p[0] + 500) ($p[1] + 120) 16
  $u = UndoTrip 撤销
  Check '04 with animations off Ctrl+Z puts the fence back in one step' ((WinS 撤销) -eq '300,200,300,260' -and $u.places -eq 1) "$($u.places) places: $($u.path)"
  [Anim]::Set($true); Start-Sleep -Milliseconds 800
}
if ($Part -match 'r04') {
  RecStart "04-$Tag" -X 250 -Y 150 -W 1000 -H 480 -Fps 30
  RecMark '把栅栏拖到右边 500 px 处放下'
  $p = TitlePt 撤销; DragTo $p[0] $p[1] ($p[0] + 500) ($p[1] + 120) 16
  [G]::MoveTo($p[0] + 560, $p[1] + 300); Start-Sleep -Milliseconds 500
  RecMark '按 Ctrl+Z 撤销'
  Chord 0x11 0x5A; Start-Sleep -Milliseconds 1200
  RecStop
}
if ($Part -match 'c04|r04') { Pf fence delete 撤销 | Out-Null; Start-Sleep -Milliseconds 600 }


if ($Part -match 'c05|r05|c16|r16|c03') {
  # Four fences (each 300 x 260 with icons) rolled up and stacked by hand as a column of title
  # rows 44 px apart from y = 408, on a work area that ends at 852 (from y = 400 on Windows Server
  # 2022, whose work area ends at 860).
  $SfCol = @('甲', '乙', '丙', '丁')
  $k = 0
  foreach ($n in $SfCol) { Pf fence create --title $n --rect "$(60 + $k * 320),40,300,260" | Out-Null; Pf item move (Join-Path $PfDesk $SfFiles[$k + 1]) (Join-Path $PfDesk $SfFiles[$k + 5]) --to $n | Out-Null; $k++ }
  Start-Sleep -Milliseconds 800
  foreach ($n in $SfCol) { Pf fence roll $n | Out-Null }
  Start-Sleep -Milliseconds 900; Park
  $y = 400
  foreach ($n in $SfCol) {
    $p = TitlePt $n
    [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 120; MDown; Start-Sleep -Milliseconds 120
    Glide $p[0] $p[1] 1100 ($y + 18) 20 16
    Start-Sleep -Milliseconds 300; MUp; Start-Sleep -Milliseconds 900
    [G]::MoveTo(1450, 200); Start-Sleep -Milliseconds 900
    $y += 44
  }
}
function ColState() { return (($SfCol | ForEach-Object { "$_ $(WinS $_)" }) -join ' | ') }
# No fence of the column covers another one and none ends under the work area.
function ColClean() {
  $wb = [Windows.Forms.Screen]::PrimaryScreen.WorkingArea.Bottom
  $bad = @()
  for ($i = 0; $i -lt $SfCol.Count; $i++) {
    $a = Win $SfCol[$i]
    if ($a.B -gt $wb) { $bad += "$($SfCol[$i]) ends at $($a.B)" }
    for ($j = $i + 1; $j -lt $SfCol.Count; $j++) { $b = Win $SfCol[$j]; if ($a.T -lt $b.B -and $b.T -lt $a.B) { $bad += "$($SfCol[$i]) and $($SfCol[$j]) overlap" } }
  }
  return ($bad -join '; ')
}
if ($Part -match 'c05') {
  Case '05 a column of rolled fences opened one after another'
  $ColStart = ColState; $top = (Win '甲').T; $i = 0
  $want = ($SfCol | ForEach-Object { "$_ 1000,$($top + 44 * $i++),300,36" }) -join ' | '
  Check '05 setup: the four title rows stand 44 px apart' ($ColStart -eq $want -and $top -in 400, 408) $ColStart
  foreach ($n in $SfCol) {
    $c = ChevronPt $n; [G]::Click($c[0], $c[1]); Start-Sleep -Milliseconds 1300
    [G]::MoveTo(1450, 200); Start-Sleep -Milliseconds 900
    $f = FenceGet $n
    Check "05 the arrow of $n clicked: it is open, and no fence of the column covers another" (-not $f.rolledUp -and (WinH $n) -ge 76 -and (ColClean) -eq '') "rolledUp=$($f.rolledUp); $(ColState); $(ColClean)"
  }
  Check '05 all four open: every one keeps its saved height of 260' ((($SfCol | ForEach-Object { (FenceGet $_).rect.h }) -join ',') -eq '260,260,260,260') (($SfCol | ForEach-Object { (FenceGet $_).rect.h }) -join ',')
  # rolled up again from the top: the rows are back where they stood
  foreach ($n in $SfCol) { $c = ChevronPt $n; [G]::Click($c[0], $c[1]); Start-Sleep -Milliseconds 1100; [G]::MoveTo(1450, 200); Start-Sleep -Milliseconds 700 }
  Check '05 all four rolled up again: the column is as it was' ((ColState) -eq $ColStart) (ColState)
  # one alone still opens in full
  $c = ChevronPt 乙; [G]::Click($c[0], $c[1]); Start-Sleep -Milliseconds 1300; [G]::MoveTo(1450, 200); Start-Sleep -Milliseconds 900
  Check '05 one of them opened alone has its full height' ((WinH 乙) -eq 260 -and (ColClean) -eq '') (ColState)
  $c = ChevronPt 乙; [G]::Click($c[0], $c[1]); Start-Sleep -Milliseconds 1100; [G]::MoveTo(1450, 200); Start-Sleep -Milliseconds 700
}
if ($Part -match 'r05') {
  RecStart "05-$Tag" -X 960 -Y 370 -W 400 -H 500 -Fps 20
  $i = 0
  foreach ($n in $SfCol) {
    $i++
    RecMark "点第 $i 个栅栏的箭头"
    # clicked as the pointer arrives, before the hover time: a row pushed to the bottom of the
    # screen rises as a whole when a hover expansion opens it, and the arrow leaves the pointer
    $c = ChevronPt $n; [G]::Click($c[0], $c[1]); Start-Sleep -Milliseconds 1500
    [G]::MoveTo(1380, 420); Start-Sleep -Milliseconds 700
  }
  RecStop
}
# Rests on the arrow of a rolled fence until the hover expansion has taken the row away, then clicks there.
function RestThenClick($t, $restMs, $dx = 0) {
  $c = ChevronPt $t; [G]::MoveTo($c[0] - 3, $c[1]); [G]::MoveTo($c[0], $c[1]); Start-Sleep -Milliseconds $restMs
  $r = Win $t
  if ($dx) { [G]::MoveTo($c[0] + $dx, $c[1]); Start-Sleep -Milliseconds 80 }
  MDown; Start-Sleep -Milliseconds 40; MUp
  return "row at $($r.T) when clicked at $($c[0] + $dx),$($c[1])"
}
if ($Part -match 'c16') {
  Case '16 the click a pointer resting on the arrow was there for, after a hover expansion moved the row'
  # the two upper fences opened: the two lower rows stand at the bottom of the screen
  foreach ($n in '甲', '乙') { $c = ChevronPt $n; [G]::Click($c[0], $c[1]); Start-Sleep -Milliseconds 1300; [G]::MoveTo(1450, 200); Start-Sleep -Milliseconds 900 }
  $row = (Win 丙).T
  $how = RestThenClick 丙 700
  Start-Sleep -Milliseconds 700; $arrow = ChevronDir 丙
  [G]::MoveTo(1450, 200); Start-Sleep -Milliseconds 1500
  $f = FenceGet 丙
  Check '16 a row at the bottom of the screen: the hover expansion lifted it, and the click where the arrow was keeps the fence open' ((Win 丙).T -lt $row -and -not $f.rolledUp -and (WinH 丙) -ge 76 -and (ColClean) -eq '') "row was at $row, $how; rolledUp=$($f.rolledUp); $(ColState); $(ColClean)"
  foreach ($n in $SfCol) { if (-not (FenceGet $n).rolledUp) { Pf fence roll $n | Out-Null } }
  Start-Sleep -Milliseconds 1200; Park
  # 向上展开: the row stays where it is, at the bottom of the fence that opens upward (up to 0.5.6 it went to the top of the fence)
  Pf fence create --title 向上 --rect '500,500,300,260' | Out-Null
  Pf item move (Join-Path $PfDesk 'a.txt') --to 向上 | Out-Null
  Pf fence set 向上 expandUpward true | Out-Null; Start-Sleep -Milliseconds 600
  Pf fence roll 向上 | Out-Null; Start-Sleep -Milliseconds 1200; Park
  $row = (Win 向上).T
  $how = RestThenClick 向上 700
  [G]::MoveTo(1450, 200); Start-Sleep -Milliseconds 1500
  $f = FenceGet 向上
  Check '16 向上展开: the hover expansion leaves the row where it is, and the click on the arrow keeps the fence open' ((Win 向上).B -eq ($row + 36) -and -not $f.rolledUp -and (WinH 向上) -eq 260) "row was at $row, $how; rolledUp=$($f.rolledUp), window $(WinS 向上)"
  # the arrow is still under a pointer that rested longer than a second: its click keeps the fence open; a pointer that moved on to the title clicks no arrow
  Pf fence roll 向上 | Out-Null; Start-Sleep -Milliseconds 1200; Park
  $how = RestThenClick 向上 1900
  [G]::MoveTo(1450, 200); Start-Sleep -Milliseconds 1500
  Check '16 向上展开: a click two seconds after the fence opened is still a click on its arrow: the fence stays open' (-not (FenceGet 向上).rolledUp -and (WinH 向上) -eq 260) "$how; rolledUp=$((FenceGet 向上).rolledUp), window $(WinS 向上)"
  Pf fence roll 向上 | Out-Null; Start-Sleep -Milliseconds 1200; Park; $how = RestThenClick 向上 700 (-60)
  [G]::MoveTo(1450, 200); Start-Sleep -Milliseconds 1500
  Check '16 向上展开: a click on the title 60 px beside the arrow is no click on the arrow: the fence rolls up again when the pointer leaves' ((FenceGet 向上).rolledUp -and (WinH 向上) -eq 36) "$how; rolledUp=$((FenceGet 向上).rolledUp), window $(WinS 向上)"
  Pf fence delete 向上 | Out-Null; Start-Sleep -Milliseconds 600
}
if ($Part -match 'r16') {
  foreach ($n in '甲', '乙') { $c = ChevronPt $n; [G]::Click($c[0], $c[1]); Start-Sleep -Milliseconds 1300; [G]::MoveTo(1450, 200); Start-Sleep -Milliseconds 900 }
  RecStart "16-$Tag" -X 960 -Y 370 -W 400 -H 500 -Fps 20
  RecMark '上面两个栅栏已点开，鼠标停在第三个栅栏的箭头上'
  $c = ChevronPt 丙; [G]::MoveTo($c[0] - 3, $c[1]); [G]::MoveTo($c[0], $c[1]); Start-Sleep -Milliseconds 700
  RecMark '半秒后在原处点一下，再把鼠标移开'
  MDown; Start-Sleep -Milliseconds 40; MUp; Start-Sleep -Milliseconds 900
  [G]::MoveTo(1380, 420); Start-Sleep -Milliseconds 1800
  RecStop
}
function SameSpotClick() { MDown; Start-Sleep -Milliseconds 40; MUp }
if ($Part -match 'c03|r03') {
  Pf fence create --title 向上 --rect '500,500,300,260' | Out-Null
  Pf item move (Join-Path $PfDesk 'a.txt') --to 向上 | Out-Null
  Pf fence set 向上 expandUpward true | Out-Null; Start-Sleep -Milliseconds 600
  Pf fence roll 向上 | Out-Null; Start-Sleep -Milliseconds 1200; Park
}
if ($Part -match 'c03') {
  Case '03 the second click at the place of the arrow, after the first one opened the fence and moved the row'
  foreach ($n in $SfCol) { if (-not (FenceGet $n).rolledUp) { Pf fence roll $n | Out-Null } }
  Start-Sleep -Milliseconds 1200; Park
  # 向上展开: the arrow clicked three times without a move of the pointer
  $c = ChevronPt 向上; [G]::MoveTo($c[0] - 3, $c[1]); [G]::MoveTo($c[0], $c[1]); Start-Sleep -Milliseconds 120
  $seen = @()
  foreach ($k in 1..3) { SameSpotClick; Start-Sleep -Milliseconds 1100; $seen += "$((FenceGet 向上).rolledUp) $(WinS 向上)" }
  Check '03 向上展开: three clicks at one place open the fence, roll it up and open it again' ($seen[0] -eq 'False 500,500,300,260' -and $seen[1] -eq 'True 500,724,300,36' -and $seen[2] -eq 'False 500,500,300,260') ($seen -join ' | ')
  # six seconds later the arrow is still under the pointer (up to 0.5.6 the row had left, and the click was one on the icons' area)
  Start-Sleep -Seconds 6
  SameSpotClick; Start-Sleep -Milliseconds 1100
  Check '03 向上展开: a click at the same place six seconds later is a click on the arrow still: the fence rolls up' ((FenceGet 向上).rolledUp -and (WinS 向上) -eq '500,724,300,36') "rolledUp=$((FenceGet 向上).rolledUp), window $(WinS 向上)"
  # the pointer moved away and came back to the same place: the arrow again
  [G]::MoveTo($c[0] - 80, $c[1]); Start-Sleep -Milliseconds 200; [G]::MoveTo($c[0], $c[1]); Start-Sleep -Milliseconds 200
  SameSpotClick; Start-Sleep -Milliseconds 1100
  Check '03 向上展开: after the pointer moved away and back, a click there is a click on the arrow: the fence opens' (-not (FenceGet 向上).rolledUp -and (WinS 向上) -eq '500,500,300,260') "rolledUp=$((FenceGet 向上).rolledUp), window $(WinS 向上)"
  Pf fence roll 向上 | Out-Null; Start-Sleep -Milliseconds 1200; Park
  # a row at the bottom of the screen (the two fences above it are open)
  foreach ($n in '甲', '乙') { $c = ChevronPt $n; [G]::Click($c[0], $c[1]); Start-Sleep -Milliseconds 1300; [G]::MoveTo(1450, 200); Start-Sleep -Milliseconds 900 }
  $row = (Win 丙).T
  $c = ChevronPt 丙; [G]::MoveTo($c[0], $c[1]); Start-Sleep -Milliseconds 80
  $seen = @()
  foreach ($k in 1..2) { SameSpotClick; Start-Sleep -Milliseconds 1300; $seen += "$((FenceGet 丙).rolledUp) row at $((Win 丙).T)" }
  # the same two clicks, but the pointer goes away while the row slides back: resting on the row later, it opens the fence
  SameSpotClick; Start-Sleep -Milliseconds 1300; SameSpotClick; Start-Sleep -Milliseconds 60; [G]::MoveTo(1450, 200); Start-Sleep -Milliseconds 1300
  $away = WinH 丙; HoverArrow 丙; Start-Sleep -Milliseconds 1300; $back = WinH 丙; [G]::MoveTo(1450, 200); Start-Sleep -Milliseconds 1300
  # the pointer rested on the arrow until the hover expansion had opened the fence (the row stays under it), then two clicks
  Pf fence roll 向上 | Out-Null; Start-Sleep -Milliseconds 1200; Park
  $c = ChevronPt 向上; [G]::MoveTo($c[0] - 3, $c[1]); [G]::MoveTo($c[0], $c[1]); Start-Sleep -Milliseconds 700
  $rest = @()
  foreach ($k in 1..2) { SameSpotClick; Start-Sleep -Milliseconds 1100; $rest += "$((FenceGet 向上).rolledUp) $(WinS 向上)" }
  Check '03 向上展开, hover-expanded under the resting pointer: the first click on the arrow keeps it open, the second rolls it up' ($rest[0] -eq 'False 500,500,300,260' -and $rest[1] -eq 'True 500,724,300,36') ($rest -join ' | ')
  Park
  Check '03 the pointer left while that row slid back: resting on it later opens the fence' ($away -eq 36 -and $back -gt 36) "$away px high with the pointer away, $back px under it"
  Check '03 a row at the bottom of the screen: the first click opens it and the row rises, the second at the same place rolls it up' ($seen[0] -match '^False' -and (($seen[0] -split ' ')[-1] -as [int]) -lt $row -and $seen[1] -eq "True row at $row") "row at $row; $($seen -join ' | ')"
  Park
}
if ($Part -match 'r03') {
  RecStart "03-$Tag" -X 440 -Y 220 -W 420 -H 360 -Fps 25
  RecMark '「向上展开」的栅栏：点一下箭头'
  $c = ChevronPt 向上; [G]::MoveTo($c[0] - 3, $c[1]); [G]::MoveTo($c[0], $c[1]); Start-Sleep -Milliseconds 400
  SameSpotClick; Start-Sleep -Milliseconds 1300
  RecMark '鼠标不动，在原处再点一下'
  SameSpotClick; Start-Sleep -Milliseconds 1500
  RecStop
}
if ($Part -match 'c03|r03') { Pf fence delete 向上 | Out-Null; Start-Sleep -Milliseconds 600 }
if ($Part -match 'c05|r05|c16|r16|c03') { foreach ($n in $SfCol) { Pf fence delete $n | Out-Null }; Start-Sleep -Milliseconds 600 }


function MergePair() {
  foreach ($t in '合并甲', '合并乙') { Pf fence delete $t | Out-Null }
  Start-Sleep -Milliseconds 500
  Pf fence create --title 合并甲 --rect '300,200,300,260' | Out-Null
  Pf fence create --title 合并乙 --rect '900,300,300,260' | Out-Null
  Pf item move "$PfDesk\预算表.xlsx" "$PfDesk\发票.pdf" --to 合并甲 | Out-Null
  Pf item move "$PfDesk\读书笔记.md" --to 合并乙 | Out-Null
  Start-Sleep -Seconds 1; Park
}
# 合并甲 dragged by its title and let go right over 合并乙 (same place and size), the pointer on its title.
function MergeOver() {
  $p = TitlePt 合并甲; $q = TitlePt 合并乙
  [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 300; MDown; Start-Sleep -Milliseconds 200
  Glide $p[0] $p[1] $q[0] $q[1] 30 16
  Start-Sleep -Milliseconds 500; MUp; Start-Sleep -Milliseconds 1200
}
if ($Part -match 'c07') {
  Case '07 merged by a drop on a title: the keyboard and Ctrl+Z'
  foreach ($k in 1, 2, 3) {
    MergePair
    # the desktop in front, as after a start: neither fence was clicked before
    DeskClick 700 760 | Out-Null
    MergeOver
    $merged = -not (FenceGet 合并甲).windowRect.w
    $fg = Fg
    Check "07 merge $($k): the fence it merged into has the keyboard" ($merged -and $fg -match 'PecoFence\.Fence') "merged=$merged, foreground $fg"
    Chord 0x11 0x5A; Start-Sleep -Milliseconds 1200
    Check "07 merge $($k): Ctrl+Z right away takes the merge back" ((WinS 合并甲) -eq '300,200,300,260') "$(Saved 合并甲); foreground $(Fg)"
  }
}
if ($Part -match 'r07') {
  MergePair
  DeskClick 700 760 | Out-Null
  RecStart "07-$Tag" -X 250 -Y 150 -W 1000 -H 480 -Fps 25
  RecMark '把一个栅栏拖到另一个栅栏的标题上松手，合并成标签页'
  MergeOver
  [G]::MoveTo(760, 600); Start-Sleep -Milliseconds 400
  RecMark '马上按 Ctrl+Z'
  Chord 0x11 0x5A; Start-Sleep -Milliseconds 1600
  RecStop
}
if ($Part -match 'c07|r07') { foreach ($t in '合并甲', '合并乙') { Pf fence delete $t | Out-Null }; Start-Sleep -Milliseconds 600 }


if ($Part -match 'c08|r08') {
  Pf fence create --title 展开中 --rect '300,200,300,260' | Out-Null
  Pf item move "$PfDesk\预算表.xlsx" "$PfDesk\发票.pdf" "$PfDesk\a.txt" "$PfDesk\合同.docx" "$PfDesk\清单.txt" --to 展开中 | Out-Null
  Pf settings set rollUp.hoverPeek false | Out-Null
  Start-Sleep -Seconds 1; Park
}
# The rolled fence is opened by its arrow, its title pressed 0.2 s later (it is still opening),
# dragged and held until it has opened, then the drag is cancelled.
function GrabWhileOpening($t, $how) {
  Pf fence roll $t | Out-Null; Start-Sleep -Milliseconds 900; Park
  $c = ChevronPt $t; $p = TitlePt $t
  [G]::MoveTo($c[0], $c[1]); Start-Sleep -Milliseconds 80; MDown; Start-Sleep -Milliseconds 20; MUp
  [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 140; MDown; Start-Sleep -Milliseconds 20
  Steps $p[0] $p[1] 20 8 6 30
  Start-Sleep -Milliseconds 250
  if ($how -eq 'Esc') { [G]::Press(0x1B) } else { RDown; Start-Sleep -Milliseconds 30; RUp }
  Start-Sleep -Milliseconds 80; MUp; Start-Sleep -Milliseconds 1200
  CloseMenus
}
if ($Part -match 'c08') {
  Case '08 a title drag begun while the fence opens, cancelled after it has opened'
  foreach ($how in 'Esc', 'the right button', 'Esc') {
    GrabWhileOpening 展开中 $how
    $f = FenceGet 展开中
    Check "08 cancelled by $($how): back at its place with its own height" ((WinS 展开中) -eq '300,200,300,260' -and $f.rect.h -eq 260 -and -not $f.rolledUp) (Saved 展开中)
    Park
    # nothing of the cancelled drag is a step of Ctrl+Z
    Chord 0x11 0x5A; Start-Sleep -Milliseconds 900
    Check "08 cancelled by $($how): Ctrl+Z afterwards moves nothing" ((WinS 展开中) -eq '300,200,300,260') (Saved 展开中)
  }
  # the same drag let go (not cancelled): the fence rests where it was dropped, at its own height
  Pf fence roll 展开中 | Out-Null; Start-Sleep -Milliseconds 900; Park
  $c = ChevronPt 展开中; $p = TitlePt 展开中
  [G]::MoveTo($c[0], $c[1]); Start-Sleep -Milliseconds 80; MDown; Start-Sleep -Milliseconds 20; MUp
  [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 140; MDown; Start-Sleep -Milliseconds 20
  Steps $p[0] $p[1] 20 8 6 30
  Start-Sleep -Milliseconds 400; MUp; Start-Sleep -Milliseconds 1200; Park
  $f = FenceGet 展开中
  Check '08 the same drag let go: the fence rests where it was dropped, 260 px tall' ($f.rect.x -eq 420 -and $f.rect.h -eq 260 -and (WinH 展开中) -eq 260) (Saved 展开中)
  Chord 0x11 0x5A; Start-Sleep -Milliseconds 900
  Check '08 and one Ctrl+Z puts it back' ((WinS 展开中) -eq '300,200,300,260') (Saved 展开中)
}
if ($Part -match 'r08') {
  Pf fence roll 展开中 | Out-Null; Start-Sleep -Milliseconds 900; Park
  RecStart "08-$Tag" -X 280 -Y 180 -W 520 -H 320 -Fps 30
  $c = ChevronPt 展开中; $p = TitlePt 展开中
  RecMark '点箭头展开，还没展开完就按住标题拖动'
  [G]::MoveTo($c[0], $c[1]); Start-Sleep -Milliseconds 400; MDown; Start-Sleep -Milliseconds 20; MUp
  [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 140; MDown; Start-Sleep -Milliseconds 20
  Steps $p[0] $p[1] 20 8 6 30
  Start-Sleep -Milliseconds 600
  RecMark '按 Esc 取消拖动，松开鼠标'
  [G]::Press(0x1B); Start-Sleep -Milliseconds 80; MUp; Start-Sleep -Milliseconds 400
  [G]::MoveTo(700, 470); Start-Sleep -Milliseconds 1200
  RecStop
}
if ($Part -match 'c08|r08') { Pf settings set rollUp.hoverPeek true | Out-Null; Pf fence delete 展开中 | Out-Null; Start-Sleep -Milliseconds 600 }


function Cells() { $j = (Pf fence get inbox) | ConvertFrom-Json; if ($j.fence) { $j = $j.fence }; return $j.desktopCells }
function ItemId($name) { foreach ($it in @(PfJson item list)) { if ($it -and "$($it.path)" -match [regex]::Escape($name)) { return "$($it.id)" } }; return '' }
function CellOf($id) { $c = Cells; $v = $c.$id; if ($v) { return "$($v[0]),$($v[1])" }; return 'none' }
function CellPx($cell) { $p = $cell -split ','; return @((44 + 80 * [int]$p[0]), (44 + 96 * [int]$p[1])) }
if ($Part -match 'c09|r09') {
  # 「桌面」 like the desktop with 自由摆放 (a new install's defaults): two files placed by hand on
  # the bare desktop under a fence that a rolled fence above pushes down when it opens.
  Set-Content -LiteralPath (Join-Path $PfDesk 'zeta.txt') 'x'; Set-Content -LiteralPath (Join-Path $PfDesk 'omega.txt') 'x'
  Start-Sleep -Seconds 2
  $zid = ItemId 'zeta.txt'; $oid = ItemId 'omega.txt'
  Pf fence create --title 上面 --rect '700,100,320,300' | Out-Null
  Pf item move "$PfDesk\预算表.xlsx" "$PfDesk\发票.pdf" "$PfDesk\a.txt" --to 上面 | Out-Null
  Start-Sleep -Milliseconds 600
  Pf fence roll 上面 | Out-Null; Start-Sleep -Milliseconds 900
  Pf fence create --title 下面 --rect '700,144,320,160' | Out-Null
  Start-Sleep -Seconds 1; Park
  $z = CellPx (CellOf $zid); DragTo $z[0] $z[1] 764 428 20; Start-Sleep -Milliseconds 600
  $o = CellPx (CellOf $oid); DragTo $o[0] $o[1] 924 524 20; Start-Sleep -Milliseconds 600
  Park
  $z1 = CellOf $zid; $o1 = CellOf $oid
}
if ($Part -match 'c09') {
  Case '09 a hover expansion that pushes a fence over hand-placed desktop icons'
  Check '09 setup: both icons stand where they were put, under where the lower fence is pushed to' ($z1 -eq '9,4' -and $o1 -eq '11,5') "zeta $z1, omega $o1"
  foreach ($k in 1, 2) {
    $p = TitlePt 上面; [G]::MoveTo($p[0] - 2, $p[1]); [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 1500
    $pushed = WinS 下面
    $zd = CellOf $zid; $od = CellOf $oid
    Park; Start-Sleep -Milliseconds 1500
    Check "09 hover expansion ($k): the lower fence was pushed over the icons and is back" ($pushed -eq '700,408,320,160' -and (WinS 下面) -eq '700,144,320,160') "pushed to $pushed, now $(WinS 下面)"
    Check "09 hover expansion ($k): the icons kept their cells, during it and after it" ($zd -eq $z1 -and $od -eq $o1 -and (CellOf $zid) -eq $z1 -and (CellOf $oid) -eq $o1) "zeta $z1 -> $zd -> $(CellOf $zid), omega $o1 -> $od -> $(CellOf $oid)"
  }
  # kept open by a click, the fence above rests open: the icons under the pushed fence make room
  # (they could not be reached there), as before
  $p = TitlePt 上面; [G]::MoveTo($p[0] - 2, $p[1]); [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 1300
  $c = ChevronPt 上面; [G]::Click($c[0], $c[1]); Start-Sleep -Milliseconds 1500; Park
  Check '09 kept open by a click: the icons under the pushed fence make room' ((CellOf $zid) -ne $z1 -and (CellOf $oid) -ne $o1) "zeta $z1 -> $(CellOf $zid), omega $o1 -> $(CellOf $oid)"
}
if ($Part -match 'r09') {
  RecStart "09-$Tag" -X 640 -Y 60 -W 460 -H 640 -Fps 25
  RecMark '鼠标停在收起的栅栏上：它展开，把下面的栅栏推下去'
  $p = TitlePt 上面; [G]::MoveTo($p[0] - 2, $p[1]); [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 2000
  RecMark '鼠标移开：栅栏收起，下面的栅栏回到原位'
  [G]::MoveTo(1060, 300); Start-Sleep -Milliseconds 2200
  RecStop
}
if ($Part -match 'c09|r09') {
  Pf fence delete 上面 | Out-Null; Pf fence delete 下面 | Out-Null
  Remove-Item -LiteralPath (Join-Path $PfDesk 'zeta.txt'), (Join-Path $PfDesk 'omega.txt') -Force -ErrorAction SilentlyContinue
  Start-Sleep -Milliseconds 800
}


if ($Part -match 'c10|r10') {
  Pf fence create --title T1 --rect '300,160,360,300' | Out-Null
  Pf fence create --title T2 --rect '700,160,300,300' | Out-Null
  Pf fence create --title T3 --rect '1050,160,300,300' | Out-Null
  Pf item move "$PfDesk\预算表.xlsx" "$PfDesk\发票.pdf" --to T1 | Out-Null
  Pf item move "$PfDesk\读书笔记.md" --to T2 | Out-Null
  Pf item move "$PfDesk\旅行计划.txt" "$PfDesk\清单.txt" "$PfDesk\合同.docx" --to T3 | Out-Null
  Pf fence merge T2 --into T1 | Out-Null; Pf fence merge T3 --into T1 | Out-Null
  Start-Sleep -Seconds 1; Park
  $script:SfTabs = [IntPtr]::Zero; foreach ($t in 'T1', 'T2', 'T3') { if ($script:SfTabs -eq [IntPtr]::Zero) { $script:SfTabs = Hw $t } }
}
# The tabbed fence rolled up by its arrow with the pointer away; then a click on tab $n (1 to 3).
function TabsRolled() {
  $r = Rect $script:SfTabs
  if ($r.B - $r.T -gt 100) { [G]::Click($r.R - 20, $r.T + 18); Start-Sleep -Milliseconds 900 }
  Park; Start-Sleep -Milliseconds 700
}
function TabClick($n) { $r = Rect $script:SfTabs; [G]::Click($r.L + 8 + 52 * ($n - 1) + 24, $r.T + 18); Start-Sleep -Milliseconds 1100 }
function TabsH() { $r = Rect $script:SfTabs; return $r.B - $r.T }
if ($Part -match 'c10') {
  Case '10 a click on a tab of a rolled-up fence'
  foreach ($mode in @(@('只在双击标题或点箭头时', 'false', 'false'), @('单击标题时', 'false', 'true'))) {
    Pf settings set rollUp.hoverPeek $mode[1] | Out-Null; Pf settings set rollUp.clickToExpand $mode[2] | Out-Null; Start-Sleep -Milliseconds 400
    foreach ($tab in 1, 3) {
      TabsRolled
      $before = TabsH
      TabClick $tab
      Check "10 $($mode[0]): a click on tab $tab opens the fence on that tab" ($before -lt 60 -and (TabsH) -gt 200) "height $before -> $(TabsH)"
      Park; Start-Sleep -Milliseconds 900
      Check "10 $($mode[0]): and it stays open when the pointer leaves (tab $tab)" ((TabsH) -gt 200) "height $(TabsH)"
    }
    # a double-click on a tab of the rolled fence opens it once (it does not roll up again)
    TabsRolled
    $r = Rect $script:SfTabs; DblClick ($r.L + 8 + 52 + 24) ($r.T + 18); Start-Sleep -Milliseconds 1100
    Check "10 $($mode[0]): a double-click on a tab of the rolled fence leaves it open" ((TabsH) -gt 200) "height $(TabsH)"
    # and a double-click on a tab of the open fence still rolls it up
    Park; $r = Rect $script:SfTabs; DblClick ($r.L + 8 + 52 + 24) ($r.T + 18); Start-Sleep -Milliseconds 1100; Park; Start-Sleep -Milliseconds 600
    Check "10 $($mode[0]): a double-click on a tab of the open fence rolls it up" ((TabsH) -lt 60) "height $(TabsH)"
  }
  # the default (hover): the click on a tab of the hover-expanded fence switches, the fence rolls up when the pointer leaves
  Pf settings set rollUp.hoverPeek true | Out-Null; Pf settings set rollUp.clickToExpand false | Out-Null; Start-Sleep -Milliseconds 400
  TabsRolled
  $r = Rect $script:SfTabs; [G]::MoveTo($r.L + 8 + 24 - 2, $r.T + 18); [G]::MoveTo($r.L + 8 + 24, $r.T + 18); Start-Sleep -Milliseconds 1300
  TabClick 1
  $open = TabsH
  Park; Start-Sleep -Milliseconds 1300
  Check '10 鼠标停在上面时: a tab clicked in the hover-expanded fence, it rolls up again when the pointer leaves' ($open -gt 200 -and (TabsH) -lt 60) "height while hovered $open, after the pointer left $(TabsH)"
}
if ($Part -match 'r10') {
  Pf settings set rollUp.hoverPeek false | Out-Null; Start-Sleep -Milliseconds 400
  TabsRolled
  RecStart "10-$Tag" -X 280 -Y 130 -W 420 -H 360 -Fps 25
  RecMark '收起的栅栏有三个标签页，点第三个'
  $r = Rect $script:SfTabs; [G]::MoveTo($r.L + 8 + 104 + 30, $r.T + 26); Start-Sleep -Milliseconds 600
  [G]::Click($r.L + 8 + 104 + 30, $r.T + 26); Start-Sleep -Milliseconds 1600
  RecStop
  Pf settings set rollUp.hoverPeek true | Out-Null
}
if ($Part -match 'c10|r10') { Pf settings set rollUp.hoverPeek true | Out-Null; Pf settings set rollUp.clickToExpand false | Out-Null; foreach ($t in 'T1', 'T2', 'T3') { Pf fence delete $t | Out-Null }; Start-Sleep -Milliseconds 600 }


# The app's tooltip windows that show now: "L,T,R,B" each.
function TipsShown() { return @(ProcTops 'tooltips_class32' 'pecofence' | Where-Object { [G]::IsWindowVisible($_) } | ForEach-Object { $r = Rect $_; "$($r.L),$($r.T),$($r.R),$($r.B)" }) }
if ($Part -match 'c11|r11') {
  Pf fence create --title 锁住的 --rect '300,200,300,260' | Out-Null
  Pf item move "$PfDesk\预算表.xlsx" "$PfDesk\发票.pdf" "$PfDesk\a.txt" --to 锁住的 | Out-Null
  Pf fence set 锁住的 locked true | Out-Null
  Start-Sleep -Seconds 1; Park
}
if ($Part -match 'c11') {
  Case '11 a locked fence dragged by its title'
  foreach ($anim in $true, $false) {
    [Anim]::Set($anim); Start-Sleep -Milliseconds 700
    $p = TitlePt 锁住的; [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 300
    $rest = [SfTk]::Pointer()
    MDown; Start-Sleep -Milliseconds 150
    $pressed = [SfTk]::Pointer()
    Steps $p[0] $p[1] 8 4 12 16
    Start-Sleep -Milliseconds 300
    $held = [SfTk]::Pointer()
    Shot "11-held-anim-$anim"
    Check "11 animations $($anim): the fence stays, and the pointer turns into the not-allowed sign" ((WinS 锁住的) -eq '300,200,300,260' -and $rest -eq 'arrow' -and $pressed -eq 'arrow' -and $held -eq 'no') "pointer at rest '$rest', pressed '$pressed', dragged '$held'; window $(WinS 锁住的)"
    Steps ($p[0] + 96) ($p[1] + 48) 6 3 10 16
    Start-Sleep -Milliseconds 200
    Check "11 animations $($anim): the sign stays while the button is held over the fence" ([SfTk]::Pointer() -eq 'no') "pointer '$([SfTk]::Pointer())'"
    MUp; Start-Sleep -Milliseconds 200
    Steps ($p[0] + 156) ($p[1] + 78) 5 5 8 16
    Start-Sleep -Milliseconds 400
    Check "11 animations $($anim): released and moved on, the pointer is the arrow again" ([SfTk]::Pointer() -eq 'arrow') "pointer '$([SfTk]::Pointer())'"
    Check "11 animations $($anim): no tip came up" (@(TipsShown).Count -eq 0) "tips: $((TipsShown) -join ' | ')"
    Park
  }
  [Anim]::Set($true); Start-Sleep -Milliseconds 700
  # a plain click on the title of a locked fence, and a press held without a move: the arrow
  $p = TitlePt 锁住的; [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 300
  MDown; Start-Sleep -Milliseconds 400; $still = [SfTk]::Pointer(); MUp; Start-Sleep -Milliseconds 300
  Check '11 a press on the title of a locked fence without a move keeps the arrow' ($still -eq 'arrow') "pointer '$still'"
  # after a refused drag, a drag of an icon of the same fence has its own pointer
  $p = TitlePt 锁住的; [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 300
  MDown; Start-Sleep -Milliseconds 150; Steps $p[0] $p[1] 8 4 6 16; Start-Sleep -Milliseconds 200; MUp; Start-Sleep -Milliseconds 300
  $r = Win 锁住的; [G]::MoveTo($r.L + 40, $r.T + 76); Start-Sleep -Milliseconds 300
  $over = [SfTk]::Pointer()
  Check '11 after a refused drag the pointer over an icon of the fence is the arrow' ($over -eq 'arrow') "pointer '$over'"
  Park
}
if ($Part -match 'r11') {
  RecStart "11-$Tag" -X 280 -Y 180 -W 560 -H 300 -Fps 25
  RecMark '按住已锁定栅栏的标题，想把它拖走'
  $p = TitlePt 锁住的; [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 500
  MDown; Start-Sleep -Milliseconds 150
  Steps $p[0] $p[1] 6 3 30 20
  Start-Sleep -Milliseconds 300
  [SfTk]::PointerPng("$PfShots\pointer-11-$Tag.png")
  Start-Sleep -Milliseconds 300
  MUp; Start-Sleep -Milliseconds 300
  RecStop
  Park
}
if ($Part -match 'c11|r11') { Pf fence delete 锁住的 | Out-Null; Start-Sleep -Milliseconds 600 }


if ($Part -match 'c12|r12') {
  Pf fence create --title 拖着的 --rect '300,200,300,260' | Out-Null
  Pf fence create --title 目标 --rect '900,300,300,260' | Out-Null
  Pf item move "$PfDesk\预算表.xlsx" "$PfDesk\发票.pdf" --to 拖着的 | Out-Null
  Pf item move "$PfDesk\读书笔记.md" "$PfDesk\a.txt" --to 目标 | Out-Null
  Start-Sleep -Seconds 1; Park
}
# How sharp the title text of a fence stands on its plate (0 to 255): a fence that shows through loses about half.
function TitleInk($t) { $r = Win $t; $b = [Px]::Grab($r.L + 12, $r.T + 6, 64, 24); $c = [SfTk]::Contrast($b); $b.Dispose(); return $c }
if ($Part -match 'c12') {
  Case '12 a title drag over another fence: what the drop will do'
  $home0 = TitleInk 拖着的
  $p = TitlePt 拖着的; $q = TitlePt 目标
  [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 300; MDown; Start-Sleep -Milliseconds 200
  # just under the other fence's title row: it will land beside it, and it is solid
  Glide $p[0] $p[1] ($q[0] + 40) ($q[1] + 24) 30 16
  Start-Sleep -Milliseconds 600
  $body = TitleInk 拖着的
  # 24 px up, onto the title row: the drop merges, and the dragged fence shows through
  Glide ($q[0] + 40) ($q[1] + 24) ($q[0] + 40) $q[1] 8 16
  Start-Sleep -Milliseconds 600
  $title = TitleInk 拖着的
  Shot '12-over-title'
  Check '12 just under the title of the other fence the dragged fence is solid, over the title it shows through' ($body -gt 20 -and $title -le $body * 0.75) "title text against its plate: at home $home0, under the title $body, over the title $title"
  # down again: solid; let go there: no merge
  Glide ($q[0] + 40) $q[1] ($q[0] + 40) ($q[1] + 24) 8 16
  Start-Sleep -Milliseconds 600
  $again = TitleInk 拖着的
  MUp; Start-Sleep -Milliseconds 1200
  Check '12 back under the title it is solid again, and the drop there merges nothing' ($again -ge $body * 0.9 -and [bool](FenceGet 拖着的).windowRect.w) "title text against its plate $again (was $body); $(Saved 拖着的)"
  # Esc on the title: the fence is back, and solid
  Pf fence move 拖着的 --rect '300,200,300,260' | Out-Null; Start-Sleep -Milliseconds 800; Park
  $p = TitlePt 拖着的; $q = TitlePt 目标
  [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 300; MDown; Start-Sleep -Milliseconds 200
  Glide $p[0] $p[1] ($q[0] + 40) $q[1] 30 16
  Start-Sleep -Milliseconds 600
  $on = TitleInk 拖着的
  [G]::Press(0x1B); Start-Sleep -Milliseconds 600
  MUp; Start-Sleep -Milliseconds 800; Park
  $esc = TitleInk 拖着的
  Check '12 Esc over the title: nothing is merged, the fence is back and solid' ($on -le $home0 * 0.75 -and $esc -ge $home0 * 0.9 -and (WinS 拖着的) -eq '300,200,300,260') "title text against its plate: over the title $on, after Esc $esc, at home before $home0; $(Saved 拖着的)"
  # let go on the title: merged; Ctrl+Z brings the fence back, solid
  $p = TitlePt 拖着的; $q = TitlePt 目标
  [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 300; MDown; Start-Sleep -Milliseconds 200
  Glide $p[0] $p[1] ($q[0] + 40) $q[1] 30 16
  Start-Sleep -Milliseconds 400; MUp; Start-Sleep -Milliseconds 1200
  $merged = -not (FenceGet 拖着的).windowRect.w
  Chord 0x11 0x5A; Start-Sleep -Milliseconds 1200; Park
  $undone = TitleInk 拖着的
  Check '12 let go on the title: merged; after Ctrl+Z the fence is back and solid' ($merged -and (WinS 拖着的) -eq '300,200,300,260' -and $undone -ge $home0 * 0.9) "merged $merged; after Ctrl+Z $(Saved 拖着的), title text against its plate $undone (at home before $home0)"
}
if ($Part -match 'r12') {
  RecStart "12-$Tag" -X 560 -Y 240 -W 700 -H 380 -Fps 25
  $p = TitlePt 拖着的; $q = TitlePt 目标
  RecMark '把栅栏拖到另一个栅栏的图标区上：会落到旁边的空位'
  [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 300; MDown; Start-Sleep -Milliseconds 200
  Glide $p[0] $p[1] ($q[0] + 40) ($q[1] + 110) 30 16
  Start-Sleep -Milliseconds 1200
  RecMark '指针上移到对方的标题上：会合并成标签页'
  Glide ($q[0] + 40) ($q[1] + 110) ($q[0] + 40) $q[1] 12 16
  Start-Sleep -Milliseconds 1600
  RecStop
  [G]::Press(0x1B); Start-Sleep -Milliseconds 300; MUp; Start-Sleep -Milliseconds 600
}
if ($Part -match 'c12|r12') { Pf fence delete 拖着的 | Out-Null; Pf fence delete 目标 | Out-Null; Start-Sleep -Milliseconds 600 }


function PeekDim() { return [G]::IsWindowVisible([G]::FindWindowW('PecoFence.PeekDimmer', [NullString]::Value)) }
function PeekOverNotepad() { [G]::SetForegroundWindow($script:SfNp) | Out-Null; Start-Sleep -Milliseconds 500; [G]::MoveTo(800, 700); Start-Sleep -Milliseconds 200; PeekKey; Start-Sleep -Milliseconds 1200 }
if ($Part -match 'c13|r13') {
  Pf fence create --title 速览里 --rect '300,200,300,260' | Out-Null
  Pf item move "$PfDesk\预算表.xlsx" "$PfDesk\发票.pdf" "$PfDesk\a.txt" --to 速览里 | Out-Null
  Start-Process notepad; Start-Sleep -Seconds 3
  $script:SfNp = [IntPtr]::Zero
  foreach ($pr in @(Get-Process notepad -ErrorAction SilentlyContinue)) { if ($pr.MainWindowHandle -ne [IntPtr]::Zero) { $script:SfNp = $pr.MainWindowHandle } }
  [L]::MoveWindow($script:SfNp, 100, 60, 1400, 760, $true) | Out-Null; Start-Sleep -Milliseconds 800
}
if ($Part -match 'c13') {
  Case '13 Esc during a Peek after the title of a fence was used'
  $n = 0
  foreach ($what in 'nothing touched', 'a click on the title', 'the fence dragged by its title', 'a double-click on the title (rolled up)', 'a click on an icon') {
    $n++
    PeekOverNotepad
    $on = PeekDim
    $p = TitlePt 速览里
    if ($n -eq 2) { [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 500 }
    if ($n -eq 3) { DragTo $p[0] $p[1] ($p[0] + 200) ($p[1] + 100) 12 }
    if ($n -eq 4) { DblClick $p[0] $p[1]; Start-Sleep -Milliseconds 900 }
    if ($n -eq 5) { $r = Win 速览里; [G]::Click($r.L + 50, $r.T + 90); Start-Sleep -Milliseconds 500 }
    [G]::Press(0x1B); Start-Sleep -Milliseconds 900
    Check "13 after $($what): one Esc ends the Peek" ($on -and -not (PeekDim)) "Peek on before: $on, after Esc: $(PeekDim), foreground $(Fg)"
    if (PeekDim) { PeekKey; Start-Sleep -Milliseconds 900 }
    Pf fence unroll 速览里 | Out-Null; Pf fence move 速览里 --rect '300,200,300,260' | Out-Null; Start-Sleep -Milliseconds 900
  }
  # Esc with a selection in a fence that is in front, no Peek: the selection ends, nothing else
  CloseWindows; Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep -Milliseconds 800
  $r = Win 速览里; [G]::Click($r.L + 50, $r.T + 90); Start-Sleep -Milliseconds 400; [G]::Press(0x1B); Start-Sleep -Milliseconds 500
  Check '13 without a Peek, Esc in a fence only ends the selection' ((Fg) -match '速览里' -and -not (PeekDim)) "foreground $(Fg)"
}
if ($Part -match 'r13') {
  PeekOverNotepad
  RecStart "13-$Tag" -X 0 -Y 0 -W 1600 -H 900 -Fps 12
  RecMark '速览中（窗口被压暗），拖动一个栅栏换位置'
  $p = TitlePt 速览里; DragTo $p[0] $p[1] ($p[0] + 300) ($p[1] + 160) 12
  [G]::MoveTo(1200, 700); Start-Sleep -Milliseconds 500
  RecMark '按 Esc'
  [G]::Press(0x1B); Start-Sleep -Milliseconds 1800
  RecStop
  if (PeekDim) { PeekKey; Start-Sleep -Milliseconds 900 }
}
if ($Part -match 'c13|r13') { CloseWindows; Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force; Pf fence delete 速览里 | Out-Null; Start-Sleep -Milliseconds 600 }


if ($Part -match 'c15|r15') {
  # 「桌面」 like the desktop with 自由摆放 (a new install's defaults): two files placed by hand on
  # the bare desktop, and a fence that will be let go on them.
  Set-Content -LiteralPath (Join-Path $PfDesk 'zeta.txt') 'x'; Set-Content -LiteralPath (Join-Path $PfDesk 'omega.txt') 'x'
  Start-Sleep -Seconds 2
  $zid = ItemId 'zeta.txt'; $oid = ItemId 'omega.txt'
  Pf fence create --title 搬家 --rect '300,200,300,260' | Out-Null
  Pf item move "$PfDesk\预算表.xlsx" "$PfDesk\发票.pdf" "$PfDesk\a.txt" --to 搬家 | Out-Null
  Start-Sleep -Seconds 1; Park
  $z = CellPx (CellOf $zid); DragTo $z[0] $z[1] 764 428 20; Start-Sleep -Milliseconds 600
  $o = CellPx (CellOf $oid); DragTo $o[0] $o[1] 924 524 20; Start-Sleep -Milliseconds 600
  Park
  $z1 = CellOf $zid; $o1 = CellOf $oid
}
if ($Part -match 'c15') {
  Case '15 Ctrl+Z after a fence was let go on hand-placed desktop icons'
  Check '15 setup: both icons stand where they were put' ($z1 -eq '9,4' -and $o1 -eq '11,5') "zeta $z1, omega $o1"
  foreach ($anim in $true, $false) {
    [Anim]::Set($anim); Start-Sleep -Milliseconds 700
    $p = TitlePt 搬家; DragTo $p[0] $p[1] 800 398 20; Start-Sleep -Milliseconds 1500
    $there = WinS 搬家; $zd = CellOf $zid; $od = CellOf $oid
    Check "15 animations $($anim): let go on the icons, the fence covers their cells and they made room" ($there -eq '700,380,300,260' -and $zd -ne $z1 -and $od -ne $o1) "fence $there; zeta $z1 -> $zd, omega $o1 -> $od"
    Chord 0x11 0x5A; Start-Sleep -Milliseconds 1800
    Shot "15-undone-anim-$anim"
    Check "15 animations $($anim): Ctrl+Z: the fence is back and both icons are back in their cells" ((WinS 搬家) -eq '300,200,300,260' -and (CellOf $zid) -eq $z1 -and (CellOf $oid) -eq $o1) "fence $(WinS 搬家); zeta $zd -> $(CellOf $zid) (was $z1), omega $od -> $(CellOf $oid) (was $o1)"
    Park
  }
  [Anim]::Set($true); Start-Sleep -Milliseconds 700
  # an icon the user put elsewhere by hand after the fence had sent it away: that move is the
  # newest step, so the first Ctrl+Z takes it back and the second one the fence's move
  $p = TitlePt 搬家; DragTo $p[0] $p[1] 800 398 20; Start-Sleep -Milliseconds 1500
  $zd = CellOf $zid
  $z = CellPx $zd; DragTo $z[0] $z[1] 1244 716 20; Start-Sleep -Milliseconds 800
  $zh = CellOf $zid
  $p = TitlePt 搬家; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 400
  Chord 0x11 0x5A; Start-Sleep -Milliseconds 1800
  $one = "fence $(WinS 搬家), zeta $(CellOf $zid), omega $(CellOf $oid)"
  Chord 0x11 0x5A; Start-Sleep -Milliseconds 1800
  Check '15 an icon moved by hand since then: Ctrl+Z takes that move back first, the next one the fence with both icons' ($zh -eq '15,7' -and $one -eq "fence 700,380,300,260, zeta $zd, omega 13,5" -and (WinS 搬家) -eq '300,200,300,260' -and (CellOf $zid) -eq $z1 -and (CellOf $oid) -eq $o1) "zeta sent to $zd, by hand to $zh; after one Ctrl+Z: $one; after two: fence $(WinS 搬家), zeta $(CellOf $zid) (was $z1), omega $(CellOf $oid) (was $o1)"
  Park
}
if ($Part -match 'r15') {
  RecStart "15-$Tag" -X 240 -Y 160 -W 840 -H 520 -Fps 25
  RecMark '把栅栏放到桌面上手摆的两个图标上：图标让到旁边'
  $p = TitlePt 搬家; DragTo $p[0] $p[1] 800 398 24; [G]::MoveTo(1040, 200); Start-Sleep -Milliseconds 1600
  RecMark '点一下栅栏的标题，按 Ctrl+Z 撤销'
  $p = TitlePt 搬家; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 400
  Chord 0x11 0x5A; [G]::MoveTo(1040, 200); Start-Sleep -Milliseconds 2200
  RecStop
}
if ($Part -match 'c15|r15') {
  Pf fence delete 搬家 | Out-Null
  Remove-Item -LiteralPath (Join-Path $PfDesk 'zeta.txt'), (Join-Path $PfDesk 'omega.txt') -Force -ErrorAction SilentlyContinue
  Start-Sleep -Milliseconds 800
}


# Work of the UI thread per frame in the animation runs the log has from line $from on ("animation run" lines of 8 frames or more).
function RunWork([int]$from) {
  $rows = @(); $all = @(PfLogAll)
  for ($i = $from; $i -lt $all.Count; $i++) {
    if ($all[$i] -match 'animation run' -and $all[$i] -match ' frames=(\d+)') { $f = [int]$Matches[1]; if ($f -ge 8 -and $all[$i] -match 'work_ms=([\d.]+)') { $rows += [math]::Round([double]$Matches[1] / $f, 2) } }
  }
  return $rows
}
if ($Part -match 'p14') {
  Case '14 the work of a frame while a fence pushes eight fences'
  Pf fence create --title 顶 --rect '300,40,400,330' | Out-Null
  Pf item move (Join-Path $PfDesk $SfFiles[0]) (Join-Path $PfDesk $SfFiles[1]) (Join-Path $PfDesk $SfFiles[2]) --to 顶 | Out-Null
  Pf fence roll 顶 | Out-Null; Start-Sleep -Milliseconds 900
  $from = @(PfLogAll).Count
  foreach ($rep in 1..4) { $c = ChevronPt 顶; [G]::Click($c[0], $c[1]); Start-Sleep -Milliseconds 1200; [G]::Click($c[0], $c[1]); Start-Sleep -Milliseconds 1200; Park }
  $alone = @(RunWork $from)
  $names = @()
  foreach ($k in 0..7) { $n = "推$k"; $names += $n; Pf fence create --title $n --rect "$(300 + ($k % 2) * 204),$(84 + [math]::Floor($k / 2) * 108),196,100" | Out-Null }
  Start-Sleep -Seconds 1; Park
  $from = @(PfLogAll).Count
  foreach ($rep in 1..4) { $c = ChevronPt 顶; [G]::Click($c[0], $c[1]); Start-Sleep -Milliseconds 1200; [G]::Click($c[0], $c[1]); Start-Sleep -Milliseconds 1200; Park }
  $eight = @(RunWork $from)
  $a = ($alone | Measure-Object -Average).Average; $e = ($eight | Measure-Object -Average).Average
  Check '14 a frame with eight fences pushed costs at most 4 times a frame with none (it was 4.3 to 4.7 times)' ($alone.Count -ge 4 -and $eight.Count -ge 4 -and $e -le $a * 4.0) ("alone {0:N2} ms a frame ({1}); eight pushed {2:N2} ms a frame ({3}); {4:N1} times" -f $a, ($alone -join ' '), $e, ($eight -join ' '), ($e / [math]::Max($a, 0.01)))
  foreach ($n in $names) { Pf fence delete $n | Out-Null }
  Pf fence delete 顶 | Out-Null; Start-Sleep -Milliseconds 800
}


if ($Part -match 'p09') {
  Case '09 motion: bare desktop between the plate and its shadow while a fence rolls'
  Pf fence create --title 带子 --rect '40,160,600,640' | Out-Null
  foreach ($k in 0..5) { Pf item move (Join-Path $PfDesk $SfFiles[$k]) --to 带子 | Out-Null }
  Start-Sleep -Seconds 2; Park
  $r = Win 带子; $sx = $r.L + 250; $sy = $r.T; $sw = 64; $sh = ($r.B - $r.T) + 70
  Pf fence move 带子 --rect '820,160,600,640' | Out-Null; Start-Sleep -Milliseconds 1500
  $bg = [Px]::Grab($sx, $sy, $sw, $sh)
  Pf fence move 带子 --rect '40,160,600,640' | Out-Null; Start-Sleep -Milliseconds 1800
  $h = Hw 带子
  $n = [SfTk]::RollWatch($h, $sx, $sy, $sw, $sh, 150)
  $rest = ([SfTk]::RollReport($bg, 70) -split "\n")[0]
  $tot = @{ roll = @(0, 0, 0); unroll = @(0, 0, 0) }
  foreach ($rep in 1..4) {
    foreach ($g in 'roll', 'unroll') {
      Start-Process "$PfApp\pecofence-cli.exe" -ArgumentList 'fence', $g, '带子' -WindowStyle Hidden
      $n = [SfTk]::RollWatch($h, $sx, $sy, $sw, $sh, 900)
      $lines = [SfTk]::RollReport($bg, 70) -split "\n"
      $v = $lines[0] -split ' / '
      $tot[$g][0] += [int]$v[0]; $tot[$g][1] += [int]$v[1]; $tot[$g][2] = [math]::Max($tot[$g][2], [int]$v[2])
      Log "p09 $g $rep ($n pictures): $($lines[0])"
      foreach ($l in $lines | Select-Object -Skip 1) { if ($l -match 'bare_rows=[1-9]') { Log "p09   $l" } }
      Start-Sleep -Milliseconds 500
    }
  }
  # one picture in the middle of a roll, for the eye
  Start-Process "$PfApp\pecofence-cli.exe" -ArgumentList 'fence', 'roll', '带子' -WindowStyle Hidden
  Start-Sleep -Milliseconds 110; [G]::Shot("$PfShots\09-mid-roll.png"); Start-Sleep -Milliseconds 900
  Pf fence unroll 带子 | Out-Null; Start-Sleep -Milliseconds 900
  $bg.Dispose()
  $all = $tot.roll[0] + $tot.unroll[0]; $pics = $tot.roll[1] + $tot.unroll[1]
  Check '09 while a fence rolls, at most one picture in twenty shows bare desktop between the plate and its shadow' ($pics -ge 20 -and $all * 20 -le $pics) ("at rest: $rest; rolling up: $($tot.roll[0]) of $($tot.roll[1]) pictures, most $($tot.roll[2]) rows; opening: $($tot.unroll[0]) of $($tot.unroll[1]) pictures, most $($tot.unroll[2]) rows")
  Pf fence delete 带子 | Out-Null; Start-Sleep -Milliseconds 800
}
