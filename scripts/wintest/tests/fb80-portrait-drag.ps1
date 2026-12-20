# Feedback #80 (0.2.3 Microsoft Store, three monitors: 1920x1080 primary and two turned to portrait,
# 1080x1920, all at 100 %, RTX 5080, Fluent light, 20 fences): "Right extended vertical view monitor
# goes black when dragging a 2nd fence to it. becomes visible again when it's dragged away."
# Not reproduced on a test box (round 2026-12-20: 0.2.3, 0.5.6 and the build of that day, each with
# Fluent and Liquid Glass, the picture as Fill, Fit and Span, under Peek, two fences dragged
# together, three fences on the monitor beforehand): a box draws by software, and what is left is
# the graphics driver with a turned monitor. What the round added is the monitor's rotation in the
# log's "monitor" line, so that the next report says whether the monitor is turned by Windows (90
# or 270) or has a portrait mode of its own (0), and a line for a fence the user dragged onto
# another monitor (a user's own drag had no line): which monitor, how it is turned, how many
# fences stand there, whether Peek is on, how many of PecoFence's windows are as large as the
# monitor. The checks marked (new) fail on 0.5.6.
# The steps: 20 small fences, four of them dragged by real mouse input from the primary monitor
# onto the right portrait one (the fourth half onto it), the second dragged away again. At each
# step, with the button held and after the drop, the whole virtual screen is grabbed: the right
# monitor keeps its brightness, no window of PecoFence is as large as a monitor (but the three of
# Peek's dimming), and with PecoFence ended the monitor is as bright as before. "LOOK", "WINS" and
# "DESK" lines in job.log hold the brightness per monitor, PecoFence's windows and Explorer's
# desktop windows at each step; shots/look-*.png the pictures.
#   --var Style=fluent|liquidGlass   --var Pos=Fill|Fit|Span   --var Peek=1 (the drags under Peek)
#   --var Group=1 (two fences selected by a rectangle and dragged together)
#   --var Pre=N (N fences on the right monitor before the first drag)
# Manual: the box needs three monitors, two of them turned. An EC2 box: no RDP link, pf signed in
# on the console session, hyperv/vdd-prep.ps1 over ssh as Administrator with the virtual display
# driver's files and a vdd_settings.xml of count 3 that lists 1920x1080 in C:\pf\extra\vdd, then
#   WINTEST_NO_RDP=1 run.sh --box <console box> --var "Spec=1920x1080@100@0,0;1080x1920@100@1920,0@90;1080x1920@100@-1080,-135@90" scripts/wintest/hyperv/vdd-monitors.ps1
#   WINTEST_NO_RDP=1 run.sh --box <console box> scripts/wintest/tests/fb80-portrait-drag.ps1      (about 80 s)
trap { PfTrap $_; continue }
. C:\pf\kit\mon2.ps1
if (-not $Style) { $Style = 'fluent' }
if (-not $Pos) { $Pos = 'Fill' }
if (-not $Pre) { $Pre = 0 }
$PfAllowLogErrors = $true
Add-Type -ReferencedAssemblies System.Drawing @'
using System; using System.Collections.Generic; using System.Drawing; using System.Drawing.Imaging; using System.Runtime.InteropServices; using System.Text;
[ComImport, Guid("B92B56A9-8B55-4E14-9A89-0199BBB6F93B"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface IDw80 {
  [PreserveSig] int SetWallpaper([MarshalAs(UnmanagedType.LPWStr)] string monitorID, [MarshalAs(UnmanagedType.LPWStr)] string wallpaper);
  [PreserveSig] int GetWallpaper([MarshalAs(UnmanagedType.LPWStr)] string monitorID, out IntPtr wallpaper);
  [PreserveSig] int GetMonitorDevicePathAt(uint monitorIndex, out IntPtr monitorID);
  [PreserveSig] int GetMonitorDevicePathCount(out uint count);
  [PreserveSig] int GetMonitorRECT([MarshalAs(UnmanagedType.LPWStr)] string monitorID, out F80.RECT rect);
  [PreserveSig] int SetBackgroundColor(uint color);
  [PreserveSig] int GetBackgroundColor(out uint color);
  [PreserveSig] int SetPosition(int position);
  [PreserveSig] int GetPosition(out int position);
}
public static class F80 {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] struct MONITORINFOEX { public int cbSize; public RECT rc, work; public int flags; [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string dev; }
  delegate bool MonProc(IntPtr h, IntPtr dc, IntPtr rc, IntPtr p);
  delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumDisplayMonitors(IntPtr dc, IntPtr clip, MonProc cb, IntPtr p);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool GetMonitorInfoW(IntPtr h, ref MONITORINFOEX mi);
  [DllImport("user32.dll")] static extern void mouse_event(uint f, int dx, int dy, uint data, UIntPtr extra);
  [DllImport("user32.dll")] static extern int GetSystemMetrics(int i);
  [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr ctx);
  [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc f, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr p, EnumProc f, IntPtr l);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] static extern int GetWindowLongW(IntPtr h, int i);
  [DllImport("user32.dll")] static extern bool GetLayeredWindowAttributes(IntPtr h, out uint key, out byte alpha, out uint flags);
  [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr h, int attr, out int v, int size);
  public static void Aware() { SetThreadDpiAwarenessContext(new IntPtr(-4)); }
  // "left top right bottom primary" per monitor, physical px, ordered by left edge.
  public static string Mons() {
    var l = new List<string>();
    EnumDisplayMonitors(IntPtr.Zero, IntPtr.Zero, delegate(IntPtr h, IntPtr dc, IntPtr rc, IntPtr p) {
      var mi = new MONITORINFOEX(); mi.cbSize = Marshal.SizeOf(typeof(MONITORINFOEX));
      if (GetMonitorInfoW(h, ref mi)) l.Add((mi.rc.L + 100000).ToString("D7") + " " + mi.rc.L + " " + mi.rc.T + " " + mi.rc.R + " " + mi.rc.B + " " + (mi.flags & 1));
      return true; }, IntPtr.Zero);
    l.Sort(StringComparer.Ordinal);
    for (int i = 0; i < l.Count; i++) l[i] = l[i].Substring(8);
    return string.Join(";", l.ToArray());
  }
  public static void Move(int x, int y) {
    int vx = GetSystemMetrics(76), vy = GetSystemMetrics(77), vw = GetSystemMetrics(78), vh = GetSystemMetrics(79);
    mouse_event(0xC001, (int)Math.Round((x - vx) * 65535.0 / (vw - 1)), (int)Math.Round((y - vy) * 65535.0 / (vh - 1)), 0, UIntPtr.Zero);
  }
  public static void Btn(uint f) { mouse_event(f, 0, 0, 0, UIntPtr.Zero); }
  static string Cls(IntPtr h) { var s = new StringBuilder(256); GetClassNameW(h, s, 256); return s.ToString(); }
  static string One(IntPtr h) {
    RECT r; GetWindowRect(h, out r); int ex = GetWindowLongW(h, -20); int cloaked = 0; DwmGetWindowAttribute(h, 14, out cloaked, 4);
    string a = "";
    if ((ex & 0x80000) != 0) { uint key, fl; byte al; if (GetLayeredWindowAttributes(h, out key, out al, out fl)) a = " alpha=" + ((fl & 2) != 0 ? al.ToString() : "-") + ((fl & 1) != 0 ? " key=" + key.ToString("X") : ""); else a = " layered"; }
    return Cls(h) + " " + r.L + "," + r.T + " " + (r.R - r.L) + "x" + (r.B - r.T) + ((ex & 8) != 0 ? " topmost" : "") + a + (cloaked != 0 ? " cloaked" : "");
  }
  // Visible top-level windows of a process, front to back: "class l,t wxh [topmost] [alpha=N] [cloaked]" per line.
  public static string Wins(uint pid) {
    var l = new List<string>();
    EnumProc cb = (h, p) => { uint q; GetWindowThreadProcessId(h, out q); if (q == pid && IsWindowVisible(h)) l.Add(One(h)); return true; };
    EnumWindows(cb, IntPtr.Zero); GC.KeepAlive(cb);
    return string.Join("\n", l.ToArray());
  }
  // Explorer's desktop windows (Progman, WorkerW) with their visible children, front to back.
  public static string Desk() {
    var l = new List<string>();
    EnumProc cb = (h, p) => {
      string c = Cls(h);
      if (c == "Progman" || c == "WorkerW") {
        l.Add((IsWindowVisible(h) ? "" : "(hidden) ") + One(h));
        EnumProc cc = (k, q) => { if (IsWindowVisible(k)) l.Add("  > " + One(k)); return true; };
        EnumChildWindows(h, cc, IntPtr.Zero); GC.KeepAlive(cc);
      }
      return true; };
    EnumWindows(cb, IntPtr.Zero); GC.KeepAlive(cb);
    return string.Join("\n", l.ToArray());
  }
  static Bitmap shot; static int sx, sy;
  // Grabs the whole virtual screen (the thread is per-monitor aware) and keeps it for Luma; saves it when a path is given.
  public static void Grab(string path) {
    int vx = GetSystemMetrics(76), vy = GetSystemMetrics(77), vw = GetSystemMetrics(78), vh = GetSystemMetrics(79);
    if (shot != null) shot.Dispose();
    shot = new Bitmap(vw, vh, PixelFormat.Format32bppArgb); sx = vx; sy = vy;
    using (var g = Graphics.FromImage(shot)) g.CopyFromScreen(vx, vy, 0, 0, new Size(vw, vh));
    if (path != null) shot.Save(path, ImageFormat.Png);
  }
  // Of the kept grab, in the rectangle l,t,r,b (virtual screen px), sampled every 8 px: "mean luma of all points, share of points darker than 16, mean luma of the points outside the rectangles of `skip` (l,t,r,b per entry), share of those darker than 16, count outside".
  public static string Luma(int l, int t, int r, int b, int[] skip) {
    var d = shot.LockBits(new Rectangle(0, 0, shot.Width, shot.Height), ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
    double sum = 0, sumOut = 0; long n = 0, dark = 0, nOut = 0, darkOut = 0;
    try {
      for (int y = t; y < b; y += 8) for (int x = l; x < r; x += 8) {
        int px = Marshal.ReadInt32(d.Scan0, (y - sy) * d.Stride + (x - sx) * 4);
        double lu = 0.299 * ((px >> 16) & 255) + 0.587 * ((px >> 8) & 255) + 0.114 * (px & 255);
        sum += lu; n++; if (lu < 16) dark++;
        bool inside = false;
        for (int i = 0; i + 3 < skip.Length; i += 4) if (x >= skip[i] && x < skip[i + 2] && y >= skip[i + 1] && y < skip[i + 3]) { inside = true; break; }
        if (!inside) { sumOut += lu; nOut++; if (lu < 16) darkOut++; }
      }
    } finally { shot.UnlockBits(d); }
    return string.Format("all={0:F1} dark={1:F3} outside={2:F1} darkOutside={3:F3} nOutside={4}", sum / Math.Max(1, n), dark / (double)Math.Max(1, n), sumOut / Math.Max(1, nOut), darkOut / (double)Math.Max(1, nOut), nOut);
  }
  public static string Position(int position) {
    var dw = (IDw80)Activator.CreateInstance(Type.GetTypeFromCLSID(new Guid("C2CF3110-460E-4fc1-B9D0-8A1C0C9CC4BD")));
    int hr = dw.SetPosition(position); Marshal.ReleaseComObject(dw); return "0x" + hr.ToString("X");
  }
  // A picture on each monitor (IDesktopWallpaper), one position for all: "index: hr path" per line.
  public static string Wallpapers(string[] paths, int position) {
    var dw = (IDw80)Activator.CreateInstance(Type.GetTypeFromCLSID(new Guid("C2CF3110-460E-4fc1-B9D0-8A1C0C9CC4BD")));
    var sb = new StringBuilder(); uint n; dw.GetMonitorDevicePathCount(out n);
    if (position == 5) {
      // Span: one picture over all monitors (Windows leaves Span when a monitor gets a picture of its own).
      string one = paths[0].Substring(paths[0].IndexOf('|') + 1);
      sb.Append("span: position hr=0x" + dw.SetPosition(5).ToString("X") + " picture hr=0x" + dw.SetWallpaper(null, one).ToString("X") + " " + one + "\n");
      Marshal.ReleaseComObject(dw);
      return sb.ToString();
    }
    for (uint i = 0; i < n; i++) {
      IntPtr p; dw.GetMonitorDevicePathAt(i, out p); string id = Marshal.PtrToStringUni(p); Marshal.FreeCoTaskMem(p);
      RECT r; dw.GetMonitorRECT(id, out r);
      if (r.R <= r.L) continue;
      int k = 0; for (int j = 0; j < paths.Length; j++) { if (paths[j].StartsWith(r.L + "|")) k = j; }
      string path = paths[k].Substring(paths[k].IndexOf('|') + 1);
      sb.Append(i + ": " + r.L + "," + r.T + " hr=0x" + dw.SetWallpaper(id, path).ToString("X") + " " + path + "\n");
    }
    sb.Append("position hr=0x" + dw.SetPosition(position).ToString("X") + "\n");
    Marshal.ReleaseComObject(dw);
    return sb.ToString();
  }
}
'@
[F80]::Aware()
function AppProc() { return Get-Process pecofence -ErrorAction SilentlyContinue | Where-Object { $_.Path -like "$PfApp\*" } | Select-Object -First 1 }
$script:LookN = 0
# One look at the screen: brightness of each monitor, our windows, Explorer's desktop windows.
function Look([string]$step, [switch]$Save) {
  $script:LookN++
  $ap = AppProc
  $wins = @()
  if ($ap) { $wins = @(([F80]::Wins([uint32]$ap.Id)) -split "`n" | Where-Object { $_ }) }
  $skip = New-Object Collections.Generic.List[int]
  foreach ($w in $wins) { if ($w -match '^(\S+) (-?\d+),(-?\d+) (\d+)x(\d+)' -and $Matches[1] -ne 'PecoFence.Sentinel') { $skip.Add([int]$Matches[2]); $skip.Add([int]$Matches[3]); $skip.Add([int]$Matches[2] + [int]$Matches[4]); $skip.Add([int]$Matches[3] + [int]$Matches[5]) } }
  $path = $null; if ($Save) { $path = "$PfShots\look-{0:D2}-$($step -replace '[^A-Za-z0-9]+', '-').png" -f $script:LookN }
  [F80]::Grab($path)
  $parts = @()
  foreach ($m in $MonAll) { $parts += "$($m.name)[$([F80]::Luma($m.l, $m.t, $m.r, $m.b, $skip.ToArray()))]" }
  # A window of ours as large as a monitor (or larger).
  $big = @($wins | Where-Object { $_ -match ' (\d+)x(\d+)' -and [int]$Matches[1] -ge 1000 -and [int]$Matches[2] -ge 1000 })
  Log "LOOK $step :: $($parts -join ' ') :: ours=$($wins.Count) monitor-sized=$($big.Count) $(if ($big.Count) { '{' + ($big -join ' | ') + '}' })"
  Log "WINS $step :: $($wins -join ' | ')"
  Log "DESK $step :: $((([F80]::Desk()) -split "`n") -join ' | ')"
  return ($parts -join ' ')
}
function RightLuma([string]$look, [string]$field = 'outside') { if ($look -match "R\[[^\]]*\b$field=([\d.]+)") { return [double]$Matches[1] }; return -1 }
function FenceRect($t) { $f = FenceGet $t; $r = $f.rect; if ($r.width) { return @([int]$r.x, [int]$r.y, [int]$r.width, [int]$r.height) }; return @([int]$r.x, [int]$r.y, [int]$r.w, [int]$r.h) }
function Mk($title, $x, $y, $w, $h) { Pf fence create --title $title "--rect=$x,$y,$w,$h" | Out-Null; Start-Sleep -Milliseconds 300 }
# A fence dragged by its title to the point x,y (where the pointer ends); looks in the middle of the drag (button held) and after the drop.
function DragFence([string]$t, [int]$x, [int]$y, [string]$step, [switch]$Half) {
  $r = FenceRect $t
  $x0 = $r[0] + [int]($r[2] / 2); $y0 = $r[1] + 12
  [F80]::Move($x0, $y0); Nap 300; [F80]::Btn(2); Nap 150
  for ($i = 1; $i -le 40; $i++) { [F80]::Move([int]($x0 + ($x - $x0) * $i / 40), [int]($y0 + ($y - $y0) * $i / 40)); Nap 25 }
  Nap 700
  $held = Look "$step held" -Save
  [F80]::Btn(4); Start-Sleep -Seconds 2
  $dropped = Look "$step dropped" -Save
  $r2 = FenceRect $t
  Log "drag $t from $($r -join ',') to $($r2 -join ',')"
  return @($held, $dropped, ($r2 -join ','))
}

Case 'setup'
[Anim]::Set($true)
[G]::SystemParametersInfoW(0x25, 1, [NullString]::Value, 3) | Out-Null
$raw = @(([F80]::Mons()) -split ';')
Log "monitors: $($raw -join ' ; ')"
$MonAll = @()
foreach ($e in $raw) { $a = $e -split ' '; $MonAll += [pscustomobject]@{ l = [int]$a[0]; t = [int]$a[1]; r = [int]$a[2]; b = [int]$a[3]; prim = ($a[4] -eq '1'); name = '' } }
$MonPrim = $MonAll | Where-Object { $_.prim } | Select-Object -First 1
$MonRight = $MonAll | Where-Object { $_.l -ge $MonPrim.r } | Select-Object -First 1
$MonLeft = $MonAll | Where-Object { $_.r -le $MonPrim.l } | Select-Object -First 1
$MonPrim.name = 'P'; if ($MonRight) { $MonRight.name = 'R' }; if ($MonLeft) { $MonLeft.name = 'L' }
Check 'three monitors: the primary one, a portrait one to its right and one to its left' ($MonRight -and $MonLeft -and ($MonRight.b - $MonRight.t) -gt ($MonRight.r - $MonRight.l)) "$($raw -join ' ; ')"
# A bright picture of its own on each monitor.
$cols = @{ P = @(70, 130, 200); R = @(210, 150, 60); L = @(90, 180, 110) }
$paths = @()
foreach ($m in $MonAll) {
  $w = $m.r - $m.l; $h = $m.b - $m.t
  # Fit: a picture of another shape than the monitor, so that Windows draws bars beside it. Span: one picture as large as all monitors.
  if ("$Pos" -eq 'Fit') { $w = 1600; $h = 1200 }
  if ("$Pos" -eq 'Span') { $w = [int](($MonAll | Measure-Object r -Maximum).Maximum - ($MonAll | Measure-Object l -Minimum).Minimum); $h = [int](($MonAll | Measure-Object b -Maximum).Maximum - ($MonAll | Measure-Object t -Minimum).Minimum) }
  $bmp = New-Object Drawing.Bitmap $w, $h; $g = [Drawing.Graphics]::FromImage($bmp)
  $c = $cols[$m.name]; $g.Clear([Drawing.Color]::FromArgb($c[0], $c[1], $c[2]))
  $rnd = New-Object Random 5
  for ($i = 0; $i -lt 60; $i++) { $b2 = New-Object Drawing.SolidBrush ([Drawing.Color]::FromArgb(110, (128 + $rnd.Next(128)), (128 + $rnd.Next(128)), (128 + $rnd.Next(128)))); $g.FillEllipse($b2, $rnd.Next($w), $rnd.Next($h), 60 + $rnd.Next(240), 60 + $rnd.Next(240)); $b2.Dispose() }
  $g.Dispose(); $f = "$PfRun\wall-$($m.name).png"; $bmp.Save($f, [Drawing.Imaging.ImageFormat]::Png); $bmp.Dispose()
  $paths += "$($m.l)|$f"
}
$posNo = @{ Center = 0; Tile = 1; Stretch = 2; Fit = 3; Fill = 4; Span = 5 }["$Pos"]
Log "wallpapers: $((([F80]::Wallpapers([string[]]$paths, [int]$posNo)) -split "`n") -join ' / ')"
Start-Sleep -Seconds 3
$base = Look 'no PecoFence' -Save
# Files for the fences.
for ($i = 1; $i -le 24; $i++) { DeskFile ("f80-{0:D2}.txt" -f $i) | Out-Null }
PfStart
Pf settings set themeStyle $Style | Out-Null; Start-Sleep -Seconds 1
Pf settings set theme light | Out-Null; Start-Sleep -Seconds 1
ClearFences
# 20 small fences: D1..D4 in a column at the right edge of the primary monitor (the ones dragged), ten more on the primary one, six on the left one.
$px = $MonPrim.l; $py = $MonPrim.t
for ($i = 0; $i -lt 4; $i++) { Mk "D$($i + 1)" ($px + 1660) ($py + 60 + 220 * $i) 220 180 }
for ($i = 0; $i -lt 10; $i++) { Mk "P$($i + 1)" ($px + 180 + 280 * ($i % 5)) ($py + 60 + 440 * [math]::Floor($i / 5)) 240 180 }
for ($i = 0; $i -lt 6; $i++) { Mk "L$($i + 1)" ($MonLeft.l + 80 + 320 * ($i % 3)) ($MonLeft.t + 200 + 300 * [math]::Floor($i / 3)) 260 200 }
for ($i = 0; $i -lt [int]$Pre; $i++) { Mk "R$($i + 1)" ($MonRight.l + 60 + 330 * ($i % 3)) ($MonRight.t + 1300 + 250 * [math]::Floor($i / 3)) 280 200 }
Start-Sleep -Seconds 1
for ($i = 1; $i -le 4; $i++) { Pf item move ("f80-{0:D2}.txt" -f (2 * $i - 1)) ("f80-{0:D2}.txt" -f (2 * $i)) --to "D$i" | Out-Null }
for ($i = 1; $i -le 10; $i++) { Pf item move ("f80-{0:D2}.txt" -f (8 + $i)) --to "P$i" | Out-Null }
Start-Sleep -Seconds 2
$fl = @(PfJson fence list | Where-Object { $_ -and $_.id -and $_.kind -ne 'inbox' })
Check "20 fences are there ($Style, wallpaper $Pos, $Pre on the right monitor)" ($fl.Count -eq (20 + [int]$Pre)) "fences $($fl.Count)"
$ap = AppProc
foreach ($l in @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'composition stack ready|backdrops ready|monitor name|process started' })) { Log "APP $($l -replace '^\S+\s+', '')" }
# (new) The log tells a monitor that Windows turns from one whose own mode is taller than wide.
$rot = @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match ' monitor name=' -and $_ -notmatch 'feedback-info \{' } | ForEach-Object { if ($_ -match 'size=\((\d+), (\d+)\).*\brotation=(\d+)') { "$($Matches[1])x$($Matches[2]) rotation=$($Matches[3])" } else { ($_ -replace '^.* monitor ', '') + ' (no rotation)' } })
Check '(new) the log says how far each monitor is turned: 0 for the primary one, 90 or 270 for the two portrait ones' (@($rot | Where-Object { $_ -match '^1920x1080 rotation=0$' }).Count -eq 1 -and @($rot | Where-Object { $_ -match '^1080x1920 rotation=(90|270)$' }).Count -eq 2) "$($rot -join ' | ')"
$start = Look 'start' -Save
$b0 = RightLuma $start 'all'; $dk0 = RightLuma $start 'darkOutside'
Check 'the right monitor shows its picture before any drag' ($b0 -gt 40 -and [math]::Abs($b0 - (RightLuma $base 'all')) -lt 12) "right monitor: $start"

Case 'drags'
if ("$Peek" -eq '1') { Pf peek start | Out-Null; Start-Sleep -Seconds 2; $pk = Look 'peek on' -Save; $b0 = RightLuma $pk 'all'; $dk0 = RightLuma $pk 'darkOutside'; Log "under Peek the right monitor's brightness is $b0" }
$R = $MonRight
if ("$Group" -eq '1') {
  # D1 and D2 selected by a rectangle drawn on bare desktop around them, then D1 dragged: both go.
  [F80]::Move($px + 1640, $py + 40); Nap 300; [F80]::Btn(2); Nap 120
  for ($i = 1; $i -le 20; $i++) { [F80]::Move([int]($px + 1640 + 260 * $i / 20), [int]($py + 40 + 420 * $i / 20)); Nap 25 }
  Nap 200; [F80]::Btn(4); Start-Sleep -Seconds 1
  Look 'two fences selected' -Save | Out-Null
}
$d1 = DragFence 'D1' ($R.l + 300) ($R.t + 200) 'first fence onto the right monitor'
$d2 = DragFence 'D2' ($R.l + 700) ($R.t + 700) 'second fence onto the right monitor'
$d3 = DragFence 'D3' ($R.l + 400) ($R.t + 1300) 'third fence onto the right monitor'
# Half on it: the pointer ends 60 px left of the monitor's edge.
$d4 = DragFence 'D4' ($R.l - 60) ($R.t + 1000) 'fourth fence half onto the right monitor'
$limit = $b0 * 0.6
foreach ($d in @(@('first', $d1), @('second', $d2), @('third', $d3), @('fourth (half)', $d4))) {
  Check "the right monitor keeps its picture while the $($d[0]) fence is held over it and after the drop" ((RightLuma $d[1][0] 'all') -gt $limit -and (RightLuma $d[1][1] 'all') -gt $limit -and (RightLuma $d[1][0] 'darkOutside') -lt ($dk0 + 0.15) -and (RightLuma $d[1][1] 'darkOutside') -lt ($dk0 + 0.15)) "before $b0; held: $((($d[1][0]) -split ' ' | Where-Object { $_ -match '^R\[|^outside|^dark|^all' }) -join ' '); dropped at $($d[1][2])"
}
$on = @('D1', 'D2', 'D3') | Where-Object { $r = FenceRect $_; $r[0] -ge $R.l }
Check 'the dragged fences are on the right monitor' (@($on).Count -eq 3) "on it: $($on -join ' ')"
# (new) A user's own drag that ends on another monitor has a line in the log.
$cross = @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'fence dragged onto another monitor' -and $_ -notmatch 'feedback-info \{' } | ForEach-Object { $_ -replace '^.*fence dragged onto another monitor ', '' })
$onto = @($cross | Where-Object { $_ -match 'rotation=90 ' })
$pk = if ("$Peek" -eq '1') { 'true' } else { 'false' }; $cov = if ("$Peek" -eq '1') { 1 } else { 0 }
$last = 0; if ($onto.Count -and $onto[-1] -match 'fences_there=(\d+)') { $last = [int]$Matches[1] }
Check "(new) the log has a line for each fence dragged onto the right monitor: turned by 90, $(3 + [int]$Pre) fences there at the end, peek=$pk, $cov of PecoFence's windows as large as the monitor" ($onto.Count -ge 3 -and $last -eq (3 + [int]$Pre) -and @($onto | Where-Object { $_ -notmatch "peek=$pk covering=$cov$" }).Count -eq 0) "$($cross -join ' | ')"
# Away again.
$back = DragFence 'D2' ($px + 1500) ($py + 990) 'second fence dragged away'
Check 'the right monitor shows its picture after the second fence left' ((RightLuma $back[1] 'all') -gt $limit) "$($back[1])"
$cross = @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'fence dragged onto another monitor' -and $_ -notmatch 'feedback-info \{' } | ForEach-Object { $_ -replace '^.*fence dragged onto another monitor ', '' })
Check '(new) and a line for the fence dragged back onto the primary monitor, which is not turned' ("$($cross[-1])" -match 'monitor_to=0 rotation=0 ') "$($cross[-1])"
if ("$Peek" -eq '1') { Pf peek end | Out-Null; Start-Sleep -Seconds 2 }
# With the fences hidden: is the wallpaper itself as it was?
Pf fence list | Out-Null
$ap = AppProc
PfQuit
Start-Sleep -Seconds 2
$after = Look 'PecoFence ended' -Save
Check 'with PecoFence ended the right monitor is as bright as before it started' ([math]::Abs((RightLuma $after 'all') - (RightLuma $base 'all')) -lt 6) "before: $(RightLuma $base 'all'); after: $(RightLuma $after 'all')"
[Anim]::Set($false)
# The box's wallpaper position as the other steps expect it.
if ("$Pos" -ne 'Fill') { Log "wallpaper position back to Fill: $([F80]::Position(4))" }
foreach ($f in @(Get-ChildItem $PfDesk -Filter 'f80-*' -Force)) { Remove-Item -LiteralPath $f.FullName -Force -ErrorAction SilentlyContinue }
