# Feedback 2026-11-23 (hover expand "jumps", 0.5.1): what the screen shows follows the window while
# a fence opens, also when a frame takes longer than the display's interval.
# Windows.UI.Composition sends a frame's drawing to the screen from a message of low priority; a
# frame that overran found the next frame's message already posted, and nothing reached the screen
# until the animation was over: the plate and the icons stood still, then jumped to the end.
# The box draws without a graphics card, so two things make its frames long enough:
#   G  a fence as large as the work area opens on hover
#   M  24 fences open at once (fence unroll --all) beside the one that is watched
# For each opening the icons must be on screen down to 80 % of the fence's height before the window
# has its full height (they are drawn once, at the start, and the growing window shows them).
# Runs on a 1600x900 box at 100 %. --var Part=G|M (default both), --var Style=fluent|liquidGlass
if (-not $Part) { $Part = 'GM' }
if (-not $Style) { $Style = 'fluent' }
trap { PfTrap $_; continue }
. C:\pf\kit\pixels.ps1

Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @'
using System; using System.Collections.Generic; using System.Diagnostics; using System.Drawing; using System.Drawing.Imaging; using System.Runtime.InteropServices; using System.Threading;
// What the screen shows of one fence: a narrow column of pixels from its top to the bottom of the
// screen, as often as the copy allows; per copy the lowest row that differs from the picture taken
// while the fence was rolled up (the plate's lower edge) and the lowest row that differs strongly
// (an icon or its name).
public static class HvSee {
  static Thread t; static volatile bool on; public static List<string> Rows = new List<string>();
  static byte[] Read(int x, int y, int w, int h) {
    using (var bmp = new Bitmap(w, h, PixelFormat.Format24bppRgb)) {
      using (var g = Graphics.FromImage(bmp)) g.CopyFromScreen(x, y, 0, 0, new Size(w, h));
      var d = bmp.LockBits(new Rectangle(0, 0, w, h), ImageLockMode.ReadOnly, PixelFormat.Format24bppRgb);
      var buf = new byte[d.Stride * h]; Marshal.Copy(d.Scan0, buf, 0, buf.Length); bmp.UnlockBits(d);
      var o = new byte[w * h * 3];
      for (int r = 0; r < h; r++) Buffer.BlockCopy(buf, r * d.Stride, o, r * w * 3, w * 3);
      return o;
    }
  }
  public static void Start(int[] xs, int y, int w, int h, Stopwatch clock) {
    if (on) Stop();
    Rows = new List<string>(); on = true;
    // One copy of the screen per round, from the first column to the last: a copy waits for the
    // next picture Windows composes, so three copies would see every third one.
    int x0 = xs[0], span = xs[xs.Length - 1] + w - x0;
    var baseline = Read(x0, y, span, h);
    t = new Thread(() => {
      var lastP = new int[xs.Length]; var lastC = new int[xs.Length]; long n = 0;
      while (on) {
        n++;
        double ms = clock.ElapsedTicks * 1000.0 / Stopwatch.Frequency;
        var cur = Read(x0, y, span, h);
        for (int k = 0; k < xs.Length; k++) {
          int off = (xs[k] - x0) * 3;
          int plate = 0, content = 0;
          for (int r = h - 1; r >= 0 && (plate == 0 || content == 0); r--) {
            int worst = 0; int at = r * span * 3 + off;
            for (int i = at; i < at + w * 3; i++) { int dd = Math.Abs(cur[i] - baseline[i]); if (dd > worst) worst = dd; }
            if (plate == 0 && worst > 6) plate = r + 1;
            if (content == 0 && worst > 70) content = r + 1;
          }
          if (plate != lastP[k] || content != lastC[k]) { lastP[k] = plate; lastC[k] = content; lock (Rows) Rows.Add(ms.ToString("F1") + "\tV\t" + k + "\t" + plate + "\t" + content); }
        }
      }
      lock (Rows) Rows.Add("0\tM\tscreen copies " + n);
    });
    t.IsBackground = true; t.Start();
  }
  public static string[] Stop() { on = false; if (t != null) t.Join(800); lock (Rows) return Rows.ToArray(); }
}
'@


Add-Type -TypeDefinition @'
using System; using System.Collections.Generic; using System.Diagnostics; using System.Runtime.InteropServices; using System.Threading;
public static class HvTrack {
  [StructLayout(LayoutKind.Sequential)] struct RECT { public int L, T, R, B; }
  [StructLayout(LayoutKind.Sequential)] struct POINT { public int X, Y; }
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] static extern bool GetCursorPos(out POINT p);
  [DllImport("user32.dll")] static extern int GetSystemMetrics(int n);
  [DllImport("user32.dll")] static extern void mouse_event(uint f, int dx, int dy, uint d, UIntPtr e);
  [DllImport("winmm.dll")] static extern uint timeBeginPeriod(uint ms);
  static Thread t; static volatile bool on; static List<string> rows; static Stopwatch sw;
  static string Ms() { return (sw.ElapsedTicks * 1000.0 / Stopwatch.Frequency).ToString("F1"); }
  public static void Start(IntPtr[] hs) {
    if (on) Stop();
    timeBeginPeriod(1);
    rows = new List<string>(); sw = Stopwatch.StartNew(); on = true;
    rows.Add("0\tM\tstart " + DateTime.UtcNow.ToString("o"));
    t = new Thread(() => {
      var last = new int[hs.Length]; int lx = -1, ly = -1; double prev = 0, worst = 0;
      while (on) {
        double now = sw.ElapsedTicks * 1000.0 / Stopwatch.Frequency;
        if (now - prev > worst) worst = now - prev;
        prev = now;
        for (int i = 0; i < hs.Length; i++) {
          RECT r;
          if (GetWindowRect(hs[i], out r)) { int h = r.B - r.T; if (h != last[i]) { last[i] = h; lock (rows) rows.Add(Ms() + "\tH\t" + i + "\t" + h); } }
        }
        POINT p; GetCursorPos(out p);
        if (p.X != lx || p.Y != ly) { lx = p.X; ly = p.Y; lock (rows) rows.Add(Ms() + "\tC\t" + p.X + "\t" + p.Y); }
        Thread.Sleep(1);
      }
      lock (rows) rows.Add(Ms() + "\tM\tlongest sampling gap ms " + worst.ToString("F1"));
    });
    t.IsBackground = true; t.Priority = ThreadPriority.AboveNormal; t.Start();
  }
  public static Stopwatch Clock() { return sw; }
  public static void Mark(string m) { if (rows == null) return; lock (rows) rows.Add(Ms() + "\tM\t" + m); }
  public static string[] Stop() { on = false; if (t != null) t.Join(500); lock (rows) return rows.ToArray(); }
  public static void Wiggle(int x, int y, int span, int ms) {
    int w = GetSystemMetrics(0), h = GetSystemMetrics(1);
    var c = Stopwatch.StartNew(); int i = 0;
    while (c.ElapsedMilliseconds < ms) {
      int cx = x + (int)(span * Math.Sin(i / 40.0)); i++;
      mouse_event(0x8001, cx * 65535 / (w - 1), y * 65535 / (h - 1), 0, UIntPtr.Zero);
      Thread.Sleep(1);
    }
  }
  public static int[] Cursor() { POINT p; GetCursorPos(out p); return new[] { p.X, p.Y }; }
  // A hand's move: from where the pointer is to (x, y) in ms milliseconds, one report every stepMs.
  public static void Move(int x, int y, int ms, int stepMs) {
    POINT p; GetCursorPos(out p);
    int w = GetSystemMetrics(0), h = GetSystemMetrics(1);
    int n = Math.Max(1, ms / Math.Max(1, stepMs));
    var c = Stopwatch.StartNew();
    for (int i = 1; i <= n; i++) {
      int cx = p.X + (x - p.X) * i / n, cy = p.Y + (y - p.Y) * i / n;
      mouse_event(0x8001, cx * 65535 / (w - 1), cy * 65535 / (h - 1), 0, UIntPtr.Zero);
      long due = (long)i * ms / n;
      while (c.ElapsedMilliseconds < due) Thread.Sleep(1);
    }
  }
}
'@


function Hw($t) { return [G]::FindWindowW('PecoFence.Fence', $t) }
function WinH($t) { $r = Rect (Hw $t); return $r.B - $r.T }
function Away() { [HvTrack]::Move(1500, 880, 120, 8); Start-Sleep -Milliseconds 300 }
# One opening of the fence $t, started by $how: when its window was at full height and when the
# screen showed its icons down to 80 % of that (ms from the window's first step).
function Opening($t, [scriptblock]$how, $name) {
  $h = Hw $t; $r = Rect $h
  $fid = "$((FenceGet $t).id)"; $sp = StepPos
  [HvTrack]::Start([IntPtr[]]@($h))
  $u0 = [DateTime]::UtcNow; $m0 = [HvTrack]::Clock().Elapsed.TotalMilliseconds
  [HvSee]::Start([int[]]@(($r.L + 130)), 0, 6, $ScreenB, [HvTrack]::Clock())
  & $how
  Start-Sleep -Milliseconds 1600
  $see = [HvSee]::Stop(); $rows = [HvTrack]::Stop()
  [IO.File]::WriteAllLines("$PfShots\track-$name.tsv", [string[]]($rows + $see))
  # The height the fence shows, from the program's steps: the window is at its full height from the first one.
  $hs = @(StepsSince $sp $fid | ForEach-Object { [pscustomobject]@{ ms = $m0 + ($_.utc - $u0).TotalMilliseconds; h = $_.h } })
  $vs = @($see | Where-Object { $_ -match "\tV\t0\t" } | ForEach-Object { $p = $_ -split "\t"; [pscustomobject]@{ ms = [double]$p[0]; plate = [int]$p[3]; icons = [int]$p[4] } })
  $full = ($hs | Measure-Object h -Maximum).Maximum
  $first = $hs | Where-Object { $_.h -gt 60 } | Select-Object -First 1
  $done = $hs | Where-Object { $_.h -ge $full - 1 } | Select-Object -First 1
  $seen = $vs | Where-Object { $_.ms -ge $first.ms -and $_.icons -ge 0.8 * $full } | Select-Object -First 1
  $steps = @($vs | Where-Object { $_.ms -ge $first.ms -and $_.ms -le $done.ms + 50 }).Count
  return [pscustomobject]@{ full = $full; window = [int]($done.ms - $first.ms); icons = $(if ($seen) { [int]($seen.ms - $first.ms) } else { 9999 }); pictures = $steps; windowSteps = @($hs | Where-Object { $_.ms -ge $first.ms -and $_.ms -le $done.ms }).Count }
}

Case 'setup'
CloseWindows
$AnimWas = [Anim]::Get(); [Anim]::Set($true)
$sh = New-Object -ComObject WScript.Shell
$exes = @(Get-ChildItem "$env:WINDIR\System32\*.exe" | Select-Object -First 60)
$made = @()
for ($i = 0; $i -lt 48; $i++) {
  $p = Join-Path $PfDesk ("fo{0:00}.lnk" -f $i)
  $s = $sh.CreateShortcut($p); $s.TargetPath = $exes[$i].FullName; $s.Save()
  $made += $p
}
PfStart -Script @('sleep 3600000')
ClearFences | Out-Null
# 普通: the steps look at a fence on its way, and it is there for twice as long as with 快, the default.
Pf settings set rollUp.rollSpeed normal | Out-Null
Pf settings set themeStyle $Style | Out-Null; Start-Sleep -Seconds 2
$WorkB = [Windows.Forms.Screen]::PrimaryScreen.WorkingArea.Bottom
$ScreenB = [Windows.Forms.Screen]::PrimaryScreen.Bounds.Bottom

if ($Part -match 'G') {
  Case 'G a fence as large as the work area opens on hover'
  Pf fence create --title Wide --rect "0,0,1600,$WorkB" | Out-Null
  Pf item move @made --to Wide | Out-Null
  Start-Sleep -Seconds 2
  Pf fence roll Wide | Out-Null; Start-Sleep -Seconds 2; Away
  Check 'G the fence is rolled up at the top edge' ((WinH Wide) -lt 60) "height $(WinH Wide)"
  $r = Rect (Hw Wide)
  foreach ($k in 1..4) {
    $o = Opening Wide { [HvTrack]::Move($r.L + 90, $r.T + 16, 120, 8) } "G-$k"
    Check "G $k the icons are on screen to 80 % of the height before the window is at its full height" ($o.full -ge $WorkB - 2 -and $o.icons -lt $o.window) "window full ($($o.full) px) after $($o.window) ms in $($o.windowSteps) steps; icons down to 80 % on screen after $($o.icons) ms; pictures of the screen meanwhile: $($o.pictures)"
    if ($k -eq 1) { Shot 'G-open' }
    Away; Start-Sleep -Milliseconds 1300
  }
  Pf fence delete Wide | Out-Null; Start-Sleep -Milliseconds 800
}

if ($Part -match 'M') {
  Case 'M 24 fences open at once beside the watched one'
  Pf fence create --title Seen --rect "610,0,360,$WorkB" | Out-Null
  Pf item move @made --to Seen | Out-Null
  $n = 0
  foreach ($y in 0, 284, 568) { foreach ($x in 0, 150, 300, 450, 980, 1130, 1280, 1430) { $n++; Pf fence create --title "m$n" --rect "$x,$y,145,274" | Out-Null } }
  Start-Sleep -Seconds 2
  Away
  foreach ($k in 1..4) {
    Pf fence roll --all | Out-Null; Start-Sleep -Milliseconds 1500
    $o = Opening Seen { Pf fence unroll --all | Out-Null } "M-$k"
    Check "M $k the icons are on screen to 80 % of the height before the window is at its full height" ($o.full -ge $WorkB - 2 -and $o.icons -lt $o.window) "window full ($($o.full) px) after $($o.window) ms in $($o.windowSteps) steps; icons down to 80 % on screen after $($o.icons) ms; pictures of the screen meanwhile: $($o.pictures)"
    if ($k -eq 1) { Shot 'M-open' }
  }
}

Case 'end'
[Anim]::Set($AnimWas)
$runs = @(PfLogAll | Where-Object { $_ -match 'animation run' -and $_ -match 'max_frame_ms=(\d+)' -and [int]$Matches[1] -ge 16 })
Log "animation runs with a frame of 16 ms or more: $($runs.Count)"
foreach ($l in ($runs | Select-Object -Last 12)) { Log "  $($l.Substring(0, [Math]::Min(230, $l.Length)))" }
PfQuit
foreach ($p in $made) { Remove-Item -LiteralPath $p -Force -ErrorAction SilentlyContinue }
