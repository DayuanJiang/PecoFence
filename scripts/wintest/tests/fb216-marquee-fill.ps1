# Feedback #216: with Windows' own desktop icons hidden, PecoFence draws the rectangle of a drag
# on the empty desktop itself: a white wash inside a white border. The wash was a window that
# Windows repaints when the message queue is idle, and the border is presented at once, so while
# the pointer kept moving the wash stayed at its old size: dragged up and to the left, the
# corner where the drag began had the border and no wash.
# These steps drag in the four diagonal directions with a move every millisecond (a 1000 Hz
# mouse), grab the rectangle's region as fast as the box allows, and read every frame: inside
# the white border, how much is washed.
#   run.sh tests/fb216-marquee-fill.ps1                 about 1 minute, release build
#   run.sh --var Record=1 tests/fb216-marquee-fill.ps1  also records rec-fb216 (rec.ps1)
. C:\pf\kit\rec.ps1
Add-Type -ReferencedAssemblies System.Drawing @'
using System; using System.Collections.Generic; using System.Diagnostics; using System.Drawing;
using System.Drawing.Imaging; using System.Runtime.InteropServices; using System.Text; using System.Threading;
public static class Band216 {
  [DllImport("user32.dll")] static extern void mouse_event(uint f, int dx, int dy, uint d, UIntPtr e);
  [DllImport("user32.dll")] static extern int GetSystemMetrics(int i);
  public static Bitmap Worst; public static string Frames = "";
  static void MoveTo(int x, int y) {
    int w = GetSystemMetrics(0), h = GetSystemMetrics(1);
    mouse_event(0x8001, x * 65535 / (w - 1), y * 65535 / (h - 1), 0, UIntPtr.Zero);
  }
  // The pointer glides from x0,y0 to x1,y1 in ms milliseconds, one move per millisecond, on a
  // thread of its own.
  public static Thread Glide(int x0, int y0, int x1, int y1, int ms) {
    var t = new Thread(() => {
      var sw = Stopwatch.StartNew(); long last = -1;
      while (true) {
        long now = sw.ElapsedMilliseconds;
        if (now == last) { Thread.SpinWait(200); continue; }
        last = now;
        double k = Math.Min(1.0, now / (double)ms);
        MoveTo((int)Math.Round(x0 + (x1 - x0) * k), (int)Math.Round(y0 + (y1 - y0) * k));
        if (k >= 1.0) break;
      }
    });
    t.IsBackground = true; t.Start(); return t;
  }
  static Bitmap Grab(int x, int y, int w, int h) {
    var b = new Bitmap(w, h, PixelFormat.Format32bppArgb);
    using (var g = Graphics.FromImage(b)) g.CopyFromScreen(x, y, 0, 0, new Size(w, h));
    return b;
  }
  static int[] Pixels(Bitmap b) {
    var d = b.LockBits(new Rectangle(0, 0, b.Width, b.Height), ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
    var a = new int[b.Width * b.Height]; Marshal.Copy(d.Scan0, a, 0, a.Length); b.UnlockBits(d); return a;
  }
  static int Lum(int c) { return (((c >> 16) & 255) * 299 + ((c >> 8) & 255) * 587 + (c & 255) * 114) / 1000; }
  // Grabs the region while the pointer glides (and 120 ms more), then reads each frame on a
  // grey (128) wallpaper: the box of the white border (brightness 200 or more), and the share
  // of the pixels 3 px inside it that carry the wash (brightness 138 or more).
  // A frame counts as late when under 98 % is washed and more is missing than one row and
  // one column of pixels. The border is four windows that get their pictures one after the
  // other: a frame composed in between shows the top and bottom edges at the new size and a
  // side edge still where the report before put it, 3 or 4 px inside, and that edge's dark
  // hairline is one column without wash. In a 50 x 38 rectangle one column is 3 % (the
  // first frame of a drag, 97 %: the whole suite on ff32b6a5); the fault of #216 left the
  // corner where the drag began without wash, a tenth of the rectangle or more.
  // Returns "frames with a rectangle, late frames, lowest share in %".
  public static int[] Run(int rx, int ry, int rw, int rh, int x0, int y0, int x1, int y1, int ms) {
    var shots = new List<Bitmap>(); var at = new List<long>();
    var sw = Stopwatch.StartNew();
    var t = Glide(x0, y0, x1, y1, ms);
    while (t.IsAlive || sw.ElapsedMilliseconds < ms + 120) { at.Add(sw.ElapsedMilliseconds); shots.Add(Grab(rx, ry, rw, rh)); }
    int seen = 0, bad = 0, low = 100; var sb = new StringBuilder(); Worst = null;
    for (int f = 0; f < shots.Count; f++) {
      var px = Pixels(shots[f]);
      int l = rw, tp = rh, r = -1, b = -1;
      for (int y = 0; y < rh; y++) for (int x = 0; x < rw; x++) {
        if (Lum(px[y * rw + x]) < 200) continue;
        if (x < l) l = x; if (x > r) r = x; if (y < tp) tp = y; if (y > b) b = y;
      }
      if (r - l < 30 || b - tp < 30) { sb.Append(at[f] + ":- "); continue; }
      int n = 0, washed = 0;
      for (int y = tp + 3; y <= b - 3; y++) for (int x = l + 3; x <= r - 3; x++) { n++; if (Lum(px[y * rw + x]) >= 138) washed++; }
      int share = n == 0 ? 100 : washed * 100 / n;
      seen++; if (share < 98 && n - washed > (r - l - 5) + (b - tp - 5)) bad++;
      if (share < low) { low = share; Worst = shots[f]; }
      sb.Append(at[f] + ":" + (r - l + 1) + "x" + (b - tp + 1) + ":" + share + " ");
    }
    Frames = sb.ToString().Trim();
    return new int[] { seen, bad, low };
  }
}
'@

Case 'setup'
CloseWindows
GreyWallpaper
PfStart
Start-Sleep -Seconds 6
ClearFences | Out-Null
Start-Sleep -Seconds 1
Check 'Windows desktop icons are hidden, so PecoFence draws the rectangle' (-not [W]::IconsVisible()) "visible=$([W]::IconsVisible())"
$fr = FreeRect 480 380 600 200
Check 'an empty 480 x 380 piece of desktop' ($null -ne $fr) "rect=$fr"
$L = $fr[0] + 30; $T = $fr[1] + 30; $Rt = $fr[2] - 30; $B = $fr[3] - 30

# One drag: press at the first corner, glide to the other in 700 ms, hold, let go, and a click
# on the desktop that sends the new-fence buttons away.
function Drag216($name, $x0, $y0, $x1, $y1) {
  [G]::Click($x0, $y0); Start-Sleep -Milliseconds 500
  [G]::MoveTo($x0, $y0); Start-Sleep -Milliseconds 150
  MDown; Start-Sleep -Milliseconds 120
  $r = [Band216]::Run($fr[0], $fr[1], 480, 380, $x0, $y0, $x1, $y1, 700)
  Start-Sleep -Milliseconds 200
  MUp; Start-Sleep -Milliseconds 300
  Log "$name frames (ms:size:washed %): $([Band216]::Frames)"
  if ([Band216]::Worst) { [Band216]::Worst.Save("$PfShots\worst-$name.png") }
  [G]::Press(0x1B); Start-Sleep -Milliseconds 700
  return $r
}

Case 'the wash keeps up with the border'
$dirs = @(
  @('up-left', $Rt, $B, $L, $T),
  @('up-right', $L, $B, $Rt, $T),
  @('down-left', $Rt, $T, $L, $B),
  @('down-right', $L, $T, $Rt, $B)
)
foreach ($d in $dirs) {
  $r = Drag216 $d[0] $d[1] $d[2] $d[3] $d[4]
  Check "dragged $($d[0]): the rectangle is washed to its border in every frame" ($r[0] -ge 10 -and $r[1] -eq 0) "frames with a rectangle=$($r[0]) late (under 98 % washed and more than a row and a column missing)=$($r[1]) lowest=$($r[2]) %"
}

if ($Record) {
  Case 'recording'
  RecStart 'fb216' -X $fr[0] -Y $fr[1] -W 480 -H 380 -Fps 60 -InMemory
  Start-Sleep -Milliseconds 300
  foreach ($d in $dirs) {
    [G]::Click($d[1], $d[2]); Start-Sleep -Milliseconds 400
    [G]::MoveTo($d[1], $d[2]); Start-Sleep -Milliseconds 150
    RecMark $d[0]
    MDown; Start-Sleep -Milliseconds 120
    $t = [Band216]::Glide($d[1], $d[2], $d[3], $d[4], 900); $t.Join()
    Start-Sleep -Milliseconds 250
    MUp; Start-Sleep -Milliseconds 300
    [G]::Press(0x1B); Start-Sleep -Milliseconds 600
  }
  RecStop
  Check 'recorded' $true 'rec-fb216'
}

PfQuit
