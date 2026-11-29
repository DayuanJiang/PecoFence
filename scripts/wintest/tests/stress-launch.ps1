# Stress round 2026-11-27, opening from a fence (the most used feature): the fixes of the launch findings.
# One part per call, each with a check that fails on df3bcdc6 and passes after:
#   --var Part=A  a program, a batch file and a shortcut without "Start in" start in the folder they are in (launch-01)
#   --var Part=B  a fence sorted by open count keeps its order while the pointer is on it (launch-06)
#   --var Part=C  Enter on 16 selected icons asks first, 15 open without a question (launch-02)
#   --var Part=D  Alt + double-click shows the properties (launch-10)
#   --var Part=E  four presses on a folder that opens inside its fence start nothing in it (launch-07)
#   --var Part=F  the pointer over the fences while a shortcut to a computer that does not answer opens (launch-04; 2 minutes)
#                 --var Fresh=1: Explorer starts again first, as after a job that restarted it. PecoFence then
#                 takes its start for one at sign-in and asks every icon again 30 s later (3 to 4 minutes)
#   --var Part=G  a box Windows shows for an open has no taskbar button of its own (launch-08)
#   --var Part=P  the icon that is opened dips to 86 % and is back within 0.25 s; one cell drawn per frame (launch-12)
#   --var UiScale=1.5 for parts A, B, D, E, G on a box at 150 %
#   --var Rec=before|after records the clip of parts B, C, D, E and P (shots\rec-<part>-<Rec>).
# The opens are counted by a small test program the steps compile (C:\pf\run\probe.exe): it writes its
# start (QPC ticks), folder and arguments to C:\pf\run\probe.log, and shows a window with its arguments
# unless they hold --quick.
if (-not $Part) { $Part = 'A' }
. C:\pf\kit\rec.ps1
$TAB = [string][char]9
$ProbeLog = 'C:\pf\run\probe.log'
Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @'
using System; using System.Collections.Generic; using System.Diagnostics; using System.Drawing; using System.Drawing.Imaging; using System.Runtime.InteropServices; using System.Text; using System.Threading;
public static class LW {
  [DllImport("user32.dll")] static extern void mouse_event(uint f, int dx, int dy, uint d, UIntPtr e);
  [DllImport("user32.dll")] static extern int GetSystemMetrics(int i);
  [DllImport("winmm.dll")] public static extern uint timeBeginPeriod(uint ms);
  [StructLayout(LayoutKind.Sequential)] struct CURSORINFO { public int cbSize; public int flags; public IntPtr hCursor; public int x; public int y; }
  [DllImport("user32.dll")] static extern bool GetCursorInfo(ref CURSORINFO ci);
  [DllImport("user32.dll")] static extern IntPtr LoadCursorW(IntPtr inst, IntPtr id);
  [DllImport("user32.dll")] public static extern uint GetDoubleClickTime();
  [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern bool SetDoubleClickTime(uint ms);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern uint GetGuiResources(IntPtr proc, uint flags);
  [DllImport("user32.dll")] public static extern IntPtr GetWindow(IntPtr h, uint cmd);
  [DllImport("user32.dll")] static extern IntPtr SendMessageTimeoutW(IntPtr h, uint m, IntPtr w, IntPtr l, uint f, uint t, out IntPtr r);
  public static int Settle = 150;
  public static long Q() { return Stopwatch.GetTimestamp(); }
  public static int Metric(int i) { return GetSystemMetrics(i); }
  public static double Ms(long a, long b) { return (b - a) * 1000.0 / Stopwatch.Frequency; }
  public static void MoveTo(int x, int y) { int w = GetSystemMetrics(0), h = GetSystemMetrics(1); mouse_event(0x8001, x * 65535 / (w - 1), y * 65535 / (h - 1), 0, UIntPtr.Zero); }
  static void Until(long t0, double ms) { while (Ms(t0, Q()) < ms) { double left = ms - Ms(t0, Q()); if (left > 3) Thread.Sleep(1); } }
  // n presses at (x, y): each held for hold ms, the next press 'interval' ms after the one before
  // (press to press, what Windows compares with the double-click time), moved by (dx, dy) before
  // every later press and by (hx, hy) while a button is held. Returns the QPC of the last press.
  public static long Clicks(int x, int y, int n, int hold, int interval, int dx, int dy, int hx, int hy) {
    timeBeginPeriod(1);
    MoveTo(x, y); Thread.Sleep(Settle); long t = 0;
    for (int i = 0; i < n; i++) {
      if (i > 0) { if (dx != 0 || dy != 0) { Until(t, interval - 12); MoveTo(x + dx * i, y + dy * i); } Until(t, interval); }
      t = Q(); mouse_event(2, 0, 0, 0, UIntPtr.Zero);
      if (hx != 0 || hy != 0) { Until(t, hold / 2.0); MoveTo(x + dx * i + hx, y + dy * i + hy); }
      Until(t, hold); mouse_event(4, 0, 0, 0, UIntPtr.Zero);
    }
    return t;
  }
  static string Kind(IntPtr h) {
    if (h == arrow) return "arrow"; if (h == starting) return "appstarting"; if (h == wait) return "wait"; if (h == hand) return "hand";
    return "0x" + h.ToInt64().ToString("X");
  }
  static IntPtr arrow = LoadCursorW(IntPtr.Zero, (IntPtr)32512), starting = LoadCursorW(IntPtr.Zero, (IntPtr)32650), wait = LoadCursorW(IntPtr.Zero, (IntPtr)32514), hand = LoadCursorW(IntPtr.Zero, (IntPtr)32649);
  public static string CursorNow() { var ci = new CURSORINFO(); ci.cbSize = Marshal.SizeOf(typeof(CURSORINFO)); GetCursorInfo(ref ci); return Kind(ci.hCursor); }
  [StructLayout(LayoutKind.Sequential)] struct PT { public int x; public int y; }
  [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(PT p);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowTextW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  // The pointer now, for a check's detail: its shape with the handle Windows gave, and the window
  // it is over (class, title, process): "appstarting (0x10019) over PecoFence.Fence 'LT' of pecofence".
  public static string PointerNow() {
    var ci = new CURSORINFO(); ci.cbSize = Marshal.SizeOf(typeof(CURSORINFO)); GetCursorInfo(ref ci);
    var p = new PT(); p.x = ci.x; p.y = ci.y; IntPtr w = WindowFromPoint(p);
    var c = new StringBuilder(256); GetClassNameW(w, c, 256); var t = new StringBuilder(256); GetWindowTextW(w, t, 256);
    uint pid; GetWindowThreadProcessId(w, out pid); string proc; try { proc = Process.GetProcessById((int)pid).ProcessName; } catch { proc = "?"; }
    return Kind(ci.hCursor) + " (0x" + ci.hCursor.ToInt64().ToString("X") + ") over " + c + " '" + t + "' of " + proc;
  }
  static Thread worker; static volatile bool running; static List<string> events; static List<Bitmap> kept; static List<long> keptQ;
  static int rx, ry, rw, rh;
  static int[] Px(Bitmap b) { var d = b.LockBits(new Rectangle(0, 0, b.Width, b.Height), ImageLockMode.ReadOnly, PixelFormat.Format32bppRgb); var a = new int[b.Width * b.Height]; Marshal.Copy(d.Scan0, a, 0, a.Length); b.UnlockBits(d); return a; }
  static int Differ(int[] a, int[] b) { int n = 0; for (int i = 0; i < a.Length; i++) { int p = a[i], q = b[i]; if (p == q) continue; if (Math.Abs((p & 255) - (q & 255)) > 6 || Math.Abs(((p >> 8) & 255) - ((q >> 8) & 255)) > 6 || Math.Abs(((p >> 16) & 255) - ((q >> 16) & 255)) > 6) n++; } return n; }
  // Watches the cursor's shape and a screen region until WatchStop: one line per change,
  // "qpc <tab> cursor|pixels <tab> value" (pixels: how many differ from the grab before).
  public static void WatchStart(int x, int y, int w, int h) {
    rx = x; ry = y; rw = w; rh = h; events = new List<string>(); kept = new List<Bitmap>(); keptQ = new List<long>(); running = true;
    worker = new Thread(Loop); worker.IsBackground = true; worker.Start(); Thread.Sleep(60);
  }
  static void Loop() {
    string cur = ""; int[] prev = null;
    while (running) {
      string c = CursorNow(); if (c != cur) { cur = c; lock (events) events.Add(Q() + "\tcursor\t" + c); }
      if (rw > 0) {
        var b = new Bitmap(rw, rh, PixelFormat.Format32bppRgb);
        using (var g = Graphics.FromImage(b)) g.CopyFromScreen(rx, ry, 0, 0, new Size(rw, rh));
        long q = Q(); var px = Px(b);
        int d = prev == null ? -1 : Differ(px, prev);
        if (d != 0) { lock (events) events.Add(q + "\tpixels\t" + d); if (kept.Count < 60) { kept.Add(b); keptQ.Add(q); } else b.Dispose(); } else b.Dispose();
        prev = px;
      } else Thread.Sleep(2);
    }
  }
  public static string[] WatchStop() { running = false; worker.Join(2000); return events.ToArray(); }
  // A place of the screen now, and how many pixels of two such grabs differ (by more than 6 levels).
  public static int[] Grab(int x, int y, int w, int h) { using (var b = new Bitmap(w, h, PixelFormat.Format32bppRgb)) { using (var g = Graphics.FromImage(b)) g.CopyFromScreen(x, y, 0, 0, new Size(w, h)); return Px(b); } }
  public static int Diff(int[] a, int[] b) { return Differ(a, b); }
  // The grabs that changed, in a row, each with its time after t0 under it.
  public static void Strip(string path, long t0, int max) {
    int n = Math.Min(max, kept.Count); if (n == 0) return;
    using (var s = new Bitmap(n * (rw + 4), rh + 16)) {
      using (var g = Graphics.FromImage(s)) { g.Clear(Color.White);
        for (int i = 0; i < n; i++) { g.DrawImage(kept[i], i * (rw + 4), 0); g.DrawString(((int)Ms(t0, keptQ[i])) + " ms", new Font("Segoe UI", 8), Brushes.Black, i * (rw + 4), rh + 1); } }
      s.Save(path, ImageFormat.Png);
    }
  }
  // The longest a window took to answer WM_NULL during ms, and how many asks timed out at 5 s.
  public static string Ping(IntPtr h, int ms) {
    var all = Stopwatch.StartNew(); int max = 0, n = 0, slow = 0;
    while (all.ElapsedMilliseconds < ms) { var sw = Stopwatch.StartNew(); IntPtr r; SendMessageTimeoutW(h, 0, IntPtr.Zero, IntPtr.Zero, 2, 5000, out r); int e = (int)sw.ElapsedMilliseconds; max = Math.Max(max, e); n++; if (e > 100) slow++; Thread.Sleep(15); }
    return "max=" + max + " asks=" + n + " over100ms=" + slow;
  }
}
'@
[LW]::timeBeginPeriod(1) | Out-Null


$ProbeSrc = @'
using System; using System.IO; using System.Diagnostics; using System.Drawing; using System.Threading; using System.Windows.Forms;
static class P {
  static void Append(string line) {
    using (var m = new Mutex(false, "pf-probe-log")) { m.WaitOne(3000);
      try { using (var fs = new FileStream(@"C:\pf\run\probe.log", FileMode.Append, FileAccess.Write, FileShare.ReadWrite)) using (var w = new StreamWriter(fs)) w.WriteLine(line); }
      finally { m.ReleaseMutex(); } }
  }
  [STAThread] static void Main(string[] args) {
    long q = Stopwatch.GetTimestamp();
    var me = Process.GetCurrentProcess();
    string exe = Path.GetFileNameWithoutExtension(Application.ExecutablePath);
    string a = string.Join(" ", args);
    Append("main\t" + exe + "\t" + me.Id + "\t" + q + "\t0\t" + Environment.CurrentDirectory + "\t" + a);
    if (a.Contains("--quick")) return;
    var f = new Form(); f.Text = a.Length > 0 ? a.Replace("--spread", "").Replace("--stay", "").Trim() : exe; f.Width = 300; f.Height = 150; f.StartPosition = FormStartPosition.Manual;
    f.Left = a.Contains("--spread") ? 300 + (me.Id * 37) % 700 : 620; f.Top = a.Contains("--spread") ? 400 + (me.Id * 53) % 200 : 470;
    var l = new Label(); l.Text = a.Replace("--spread", "").Replace("--stay", "").Replace("--id", "").Trim(); l.Font = new Font("Microsoft YaHei UI", 20); l.Dock = DockStyle.Fill; l.TextAlign = ContentAlignment.MiddleCenter; f.Controls.Add(l);
    var t = new System.Windows.Forms.Timer(); t.Interval = a.Contains("--stay") ? 600000 : 2500; t.Tick += (s, e) => f.Close(); t.Start();
    Application.Run(f);
  }
}
'@
function ProbeBuild() {
  $script:ProbeExe = 'C:\pf\run\probe.exe'
  if (-not (Test-Path $ProbeExe)) { Add-Type -TypeDefinition $ProbeSrc -OutputAssembly $ProbeExe -OutputType WindowsApplication -ReferencedAssemblies System.Windows.Forms, System.Drawing }
  return (Test-Path $ProbeExe)
}
function ProbeLines() {
  if (-not (Test-Path 'C:\pf\run\probe.log')) { return @() }
  $fs = [IO.File]::Open('C:\pf\run\probe.log', 'Open', 'Read', 'ReadWrite'); $sr = New-Object IO.StreamReader($fs); $t = $sr.ReadToEnd(); $sr.Close()
  return @($t -split "[\r\n]+" | Where-Object { $_ -like "main$TAB*" })
}
function ProbeCount() { return @(ProbeLines).Count }
function ProbeWait($n, $sec = 6) { for ($i = 0; $i -lt $sec * 20; $i++) { if ((ProbeCount) -ge $n) { return $true }; Start-Sleep -Milliseconds 50 }; return $false }
# What started since $n0: the arguments of each, in order.
function Started($n0) { return @(ProbeLines | Select-Object -Skip $n0 | ForEach-Object { ($_ -split $TAB)[6] }) }
function StartedIn($n0) { return @(ProbeLines | Select-Object -Skip $n0 | ForEach-Object { ($_ -split $TAB)[5] }) }
function KillProbes() { Get-Process | Where-Object { $_.Path -and ($_.Path -like 'C:\pf\run\*' -or $_.Path -like "$PfDesk\*") -and $_.ProcessName -notlike 'pecofence*' } | Stop-Process -Force -ErrorAction SilentlyContinue }
function MkLnk($path, $target, $arg = '', $wd = '') {
  $s = (New-Object -ComObject WScript.Shell).CreateShortcut($path)
  $s.TargetPath = $target; if ($arg) { $s.Arguments = $arg }; if ($wd) { $s.WorkingDirectory = $wd }; $s.Save()
}
# Shortcuts 'lt-app 1.lnk' ... to the test program, each with its number as the argument.
function Apps($n, $more = '') { for ($i = 1; $i -le $n; $i++) { MkLnk ("$PfDesk\lt-app {0:D2}.lnk" -f $i) $ProbeExe ("--id {0}$more" -f $i) } }
# PecoFence in Chinese with one fence 'LT' that holds every lt-* item of the desktop.
function LtStart($rect = '420,60,560,330') {
  PfStart -Lang 'zh-CN'
  Start-Sleep -Seconds 3
  CloseNotice | Out-Null
  ClearFences
  Pf fence create --title LT --rect $rect | Out-Null
  Start-Sleep -Milliseconds 800
  Pf item move --glob 'lt-*' --to LT | Out-Null
  Start-Sleep -Milliseconds 1200
  CloseNotice | Out-Null
}
# Where an item of a fence is on screen (by file name), in the order the fence shows them.
function LPt($fence, $name) {
  $items = @(@(PfJson item list --fence $fence) | Where-Object { $_ -and $_.id })
  $i = -1; for ($k = 0; $k -lt $items.Count; $k++) { if ($items[$k].fileName -eq $name) { $i = $k; break } }
  if ($i -lt 0) { Log "LPt: '$name' not in '$fence'"; return $null }
  return (CellPt $fence $i)
}
# Another desktop scale (--var UiScale=1.5, a box started with WINTEST_SCALE=150): the kit's CellPt
# assumes 100 %. Parts A, B, D, E and G run at 150 % with it.
if ($UiScale) {
  function CellPt($fence, $i) {
    $s = [double]$UiScale; $f = FenceGet $fence; $wr = $f.windowRect
    $cols = if ($f.fit -and $f.fit.columns) { [int]$f.fit.columns } else { [math]::Max(1, [math]::Floor($wr.w / (80 * $s))) }
    $pitch = $wr.w / $cols
    return @([int]($wr.x + ($i % $cols) * $pitch + $pitch / 2), [int]($wr.y + (36 + 8) * $s + [math]::Floor($i / $cols) * 96 * $s + 32 * $s))
  }
}
function Boxes() { return @([W]::Tops('#32770') | Where-Object { [W]::ProcOf($_) -eq 'pecofence' }) }
function CloseBoxes() { foreach ($d in @([W]::Tops('#32770'))) { [LW]::PostMessageW($d, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null } }
$animWas = [Anim]::Get(); [Anim]::Set($true)
CloseWindows
ProbeBuild | Out-Null

if ($Part -eq 'A') {
  Case 'A the folder a program starts in'
  New-Item -ItemType Directory -Force C:\pf\run\wd | Out-Null
  Copy-Item $ProbeExe "$PfDesk\lt-exe.exe"
  MkLnk "$PfDesk\lt-plain.lnk" $ProbeExe '--quick --id plain'
  MkLnk "$PfDesk\lt-own.lnk" $ProbeExe '--quick --id own' 'C:\pf\run\wd'
  Set-Content "$PfDesk\lt-bat.bat" '@echo %CD%>> C:\pf\run\bat.log' -Encoding ASCII
  LtStart
  foreach ($t in @(@('lt-plain.lnk', $PfDesk, 'a shortcut without "Start in"'), @('lt-own.lnk', 'C:\pf\run\wd', 'a shortcut with its own "Start in"'), @('lt-exe.exe', $PfDesk, 'a program'))) {
    foreach ($way in 'double-click', 'Enter') {
      $p = LPt LT $t[0]; $n0 = ProbeCount
      if ($way -eq 'double-click') { [LW]::Clicks($p[0], $p[1], 2, 40, 130, 0, 0, 0, 0) | Out-Null } else { [LW]::Clicks($p[0], $p[1], 1, 40, 0, 0, 0, 0, 0) | Out-Null; Start-Sleep -Milliseconds 700; [G]::Press(0x0D) }
      ProbeWait ($n0 + 1) | Out-Null; Start-Sleep -Milliseconds 400
      $in = @(StartedIn $n0) -join ' ; '
      Check "A $($t[2]) opened by $way starts in $($t[1])" ($in -eq $t[1]) "started in '$in'"
      KillProbes; Start-Sleep -Milliseconds 600
    }
  }
  $p = LPt LT 'lt-bat.bat'
  [LW]::Clicks($p[0], $p[1], 2, 40, 130, 0, 0, 0, 0) | Out-Null; Start-Sleep -Seconds 3
  $in = if (Test-Path C:\pf\run\bat.log) { @(Get-Content C:\pf\run\bat.log) | Select-Object -Last 1 } else { 'did not run' }
  Check 'A a batch file starts in the folder it is in' ($in -eq $PfDesk) "started in '$in'"
}

if ($Part -eq 'B') {
  Case 'B sorted by open count: the same spot double-clicked again'
  Apps 6
  LtStart '420,60,560,230'
  Pf fence set LT sort openCount | Out-Null; Start-Sleep -Milliseconds 900
  $p = CellPt LT 3
  ParkMouse; Start-Sleep -Milliseconds 500
  if ($Rec) { RecStart "B-$Rec" -X 400 -Y 40 -W 600 -H 600 -Fps 30; Start-Sleep -Milliseconds 400; RecMark '栅栏按「打开次数」排序。双击第四个图标' }
  $n0 = ProbeCount
  [LW]::Clicks($p[0], $p[1], 2, 40, 130, 0, 0, 0, 0) | Out-Null
  ProbeWait ($n0 + 1) | Out-Null; Start-Sleep -Milliseconds 1500
  if ($Rec) { RecMark '指针不动，在同一个位置再双击一次' }
  [LW]::Settle = 0; [LW]::Clicks($p[0], $p[1], 2, 40, 130, 0, 0, 0, 0) | Out-Null; [LW]::Settle = 150
  ProbeWait ($n0 + 2) | Out-Null; Start-Sleep -Milliseconds 1500
  $two = @(Started $n0) -join ' ; '
  if ($Rec) { RecMark '指针移出栅栏' }
  ParkMouse; Start-Sleep -Milliseconds 1800
  if ($Rec) { RecStop }
  Check 'B two double-clicks on one spot open the same program twice' ($two -eq '--id 4 ; --id 4') "opened: $two"
  KillProbes
  # the new order came when the pointer left: the first place now holds the icon opened twice
  $first = CellPt LT 0; $n1 = ProbeCount
  [LW]::Clicks($first[0], $first[1], 2, 40, 130, 0, 0, 0, 0) | Out-Null; ProbeWait ($n1 + 1) | Out-Null
  Check 'B after the pointer left, the icon opened most stands first' ((@(Started $n1) -join ';') -eq '--id 4') "the first place opened: $(@(Started $n1) -join ';')"
  KillProbes; ParkMouse; Start-Sleep -Milliseconds 800
  # an open by the keyboard with the pointer elsewhere sorts at once
  $third = CellPt LT 2
  [LW]::Clicks($third[0], $third[1], 1, 40, 0, 0, 0, 0, 0) | Out-Null; Start-Sleep -Milliseconds 600
  ParkMouse; Start-Sleep -Milliseconds 900
  $n2 = ProbeCount; [G]::Press(0x0D); ProbeWait ($n2 + 1) | Out-Null; $kb = @(Started $n2) -join ';'
  Start-Sleep -Milliseconds 900; KillProbes
  $second = CellPt LT 1; $n3 = ProbeCount
  [LW]::Clicks($second[0], $second[1], 2, 40, 130, 0, 0, 0, 0) | Out-Null; ProbeWait ($n3 + 1) | Out-Null
  Check 'B an open by Enter with the pointer elsewhere sorts at once: that icon is second now' ((@(Started $n3) -join ';') -eq $kb -and $kb) "Enter opened '$kb'; the second place opened '$(@(Started $n3) -join ';')'"
  $lines = @(PfLogAll | Where-Object { $_ -match 'sorted by open count|take the order by open count' })
  Check 'B the log says when the order waited and when it came' ($lines.Count -ge 2) "$($lines.Count) lines"
}

if ($Part -eq 'C') {
  Case 'C Enter on many selected icons'
  # For the clip the programs show windows that stay, spread out; counted alone they end at once.
  Apps 16 $(if ($Rec) { ' --spread --stay' } else { ' --quick' })
  LtStart '420,60,720,330'
  $p = CellPt LT 0
  ParkMouse; Start-Sleep -Milliseconds 400
  if ($Rec) { RecStart "C-$Rec" -X 280 -Y 30 -W 1040 -H 740 -Fps 20; Start-Sleep -Milliseconds 400; RecMark '点一个图标，按 Ctrl+A 选中 16 个' }
  [LW]::Clicks($p[0], $p[1], 1, 40, 0, 0, 0, 0, 0) | Out-Null; Start-Sleep -Milliseconds 600
  Chord 0x11 0x41; Start-Sleep -Milliseconds 900
  $n0 = ProbeCount
  if ($Rec) { RecMark '按 Enter' }
  [G]::Press(0x0D); Start-Sleep -Milliseconds 2500
  $box = @(Boxes); $asked = if ($box.Count) { "$([W]::Title($box[0])): $([W]::Statics($box[0])) [$(([W]::Buttons($box[0]) -split "[\r\n]+" | ForEach-Object { ($_ -split $TAB)[1] }) -join '/')]" } else { 'no box' }
  $before = (ProbeCount) - $n0
  if (-not $Rec) { Shot 'C-16-enter' }
  Check 'C Enter on 16 selected icons asks first and opens nothing yet' ($box.Count -eq 1 -and $before -eq 0) "box: $asked; started $before"
  Check 'C the box asks in Chinese with the count' ($asked -match '要打开这 16 个项目吗') $asked
  if ($Rec) { RecMark $(if ($box.Count) { '选「否」' } else { '等一会儿' }) }
  if ($box.Count) { [G]::Press(0x0D) }
  Start-Sleep -Milliseconds 2500
  if ($Rec) { RecStop }
  Check 'C Enter in the box is 否: nothing opens' (((ProbeCount) - $n0) -eq 0 -and @(Boxes).Count -eq 0) "started $((ProbeCount) - $n0), boxes $(@(Boxes).Count)"
  KillProbes; Start-Sleep -Milliseconds 800
  if (-not $Rec) {
    # 是 opens all 16
    [LW]::Clicks($p[0], $p[1], 1, 40, 0, 0, 0, 0, 0) | Out-Null; Start-Sleep -Milliseconds 600; Chord 0x11 0x41; Start-Sleep -Milliseconds 600
    $n1 = ProbeCount; [G]::Press(0x0D); Start-Sleep -Milliseconds 1500
    if (@(Boxes).Count) { [G]::Press(0x59) }
    Start-Sleep -Seconds 4
    Check 'C 是 opens all 16' (((ProbeCount) - $n1) -eq 16) "started $((ProbeCount) - $n1)"
    # 15 selected: no question
    DeskClick 1200 760; Start-Sleep -Milliseconds 600
    [LW]::Clicks($p[0], $p[1], 1, 40, 0, 0, 0, 0, 0) | Out-Null; Start-Sleep -Milliseconds 600
    $p15 = CellPt LT 14
    [G]::KeyDown(0x10); Start-Sleep -Milliseconds 60; [LW]::Clicks($p15[0], $p15[1], 1, 40, 0, 0, 0, 0, 0) | Out-Null; Start-Sleep -Milliseconds 60; [G]::KeyUp(0x10); Start-Sleep -Milliseconds 500
    $n2 = ProbeCount; [G]::Press(0x0D); Start-Sleep -Seconds 4
    Check 'C 15 selected icons open without a question' (((ProbeCount) - $n2) -eq 15 -and @(Boxes).Count -eq 0) "started $((ProbeCount) - $n2), boxes $(@(Boxes).Count)"
    # the menu's entry asks too
    DeskClick 1200 760; Start-Sleep -Milliseconds 600
    [LW]::Clicks($p[0], $p[1], 1, 40, 0, 0, 0, 0, 0) | Out-Null; Start-Sleep -Milliseconds 600; Chord 0x11 0x41; Start-Sleep -Milliseconds 600
    $n3 = ProbeCount
    [G]::RClick($p[0], $p[1]); $m = MenuWin 6; MenuPick '^打开(\s|$)' $m | Out-Null; Start-Sleep -Milliseconds 2000
    Check 'C the menu entry 打开 for 16 selected icons asks first' (@(Boxes).Count -eq 1 -and ((ProbeCount) - $n3) -eq 0) "boxes $(@(Boxes).Count), started $((ProbeCount) - $n3)"
    if (@(Boxes).Count) { [G]::Press(0x4E) }; Start-Sleep -Milliseconds 800
    CloseMenus
    Check 'C the log says that it asked' (@(PfLogAll | Where-Object { $_ -match 'many items opened at once: asked first' }).Count -ge 3) ''
  }
  CloseBoxes; KillProbes
}

if ($Part -eq 'D') {
  Case 'D Alt + double-click'
  Apps 3 $(if ($Rec) { ' --stay' } else { '' })
  LtStart '420,60,560,230'
  $p = CellPt LT 1
  ParkMouse; Start-Sleep -Milliseconds 400
  if ($Rec) { RecStart "D-$Rec" -X 400 -Y 40 -W 640 -H 700 -Fps 30; Start-Sleep -Milliseconds 400; RecMark '按住 Alt，双击一个图标' }
  $n0 = ProbeCount
  [G]::KeyDown(0x12); Start-Sleep -Milliseconds 80
  [LW]::Clicks($p[0], $p[1], 2, 40, 130, 0, 0, 0, 0) | Out-Null
  Start-Sleep -Milliseconds 80; [G]::KeyUp(0x12)
  Start-Sleep -Milliseconds 3000
  $box = @(Boxes); $title = if ($box.Count) { [W]::Title($box[0]) } else { 'no box' }
  if ($Rec) { RecStop } else { Shot 'D-alt-double-click' }
  Check 'D Alt + double-click shows the properties and starts nothing' ($title -match 'Properties|属性' -and ((ProbeCount) - $n0) -eq 0) "box: $title; started $((ProbeCount) - $n0)"
  CloseBoxes; KillProbes; Start-Sleep -Milliseconds 800
  # a plain double-click still opens
  $n1 = ProbeCount; [LW]::Clicks($p[0], $p[1], 2, 40, 130, 0, 0, 0, 0) | Out-Null; ProbeWait ($n1 + 1) | Out-Null
  Check 'D a plain double-click still opens it' (((ProbeCount) - $n1) -eq 1) "started $((ProbeCount) - $n1)"
  KillProbes
}

if ($Part -eq 'E') {
  Case 'E four presses on a folder that opens inside its fence'
  # WScript.Shell cannot save a shortcut on a path with Chinese in it: made first, renamed then.
  New-Item -ItemType Directory -Force 'C:\pf\run\port\asub' | Out-Null
  MkLnk 'C:\pf\run\port\b.lnk' $ProbeExe '--id root'
  MkLnk 'C:\pf\run\port\asub\1 Setup.lnk' $ProbeExe $(if ($Rec) { '--id Setup.exe --stay' } else { '--id Setup.exe' })
  MkLnk 'C:\pf\run\port\asub\d.lnk' $ProbeExe '--id other'
  Rename-Item 'C:\pf\run\port\asub' 'a 项目资料'
  PfStart -Lang 'zh-CN'; Start-Sleep -Seconds 3; CloseNotice | Out-Null; ClearFences
  Pf fence create --portal C:\pf\run\port --title Docs --rect '420,60,560,230' | Out-Null; Start-Sleep -Seconds 2
  $p0 = CellPt Docs 0
  ParkMouse; Start-Sleep -Milliseconds 400
  if ($Rec) { RecStart "E-$Rec" -X 400 -Y 40 -W 600 -H 600 -Fps 30; Start-Sleep -Milliseconds 400; RecMark '在文件夹上快速连按四下' }
  $n0 = ProbeCount
  [LW]::Clicks($p0[0], $p0[1], 4, 30, 110, 0, 0, 0, 0) | Out-Null
  Start-Sleep -Milliseconds 3000
  if ($Rec) { RecStop }
  $got = @(Started $n0) -join ' ; '
  $names = (@(PfJson item list --fence Docs) | Where-Object { $_ -and $_.id } | ForEach-Object { $_.fileName }) -join ','
  Check 'E four presses show the folder and start nothing in it' (((ProbeCount) - $n0) -eq 0 -and $names -match 'Setup') "started: '$got'; the fence shows: $names"
  KillProbes
  # a double-click on the same spot later opens what stands there
  Start-Sleep -Milliseconds 300
  $n1 = ProbeCount; [LW]::Clicks($p0[0], $p0[1], 2, 30, 110, 0, 0, 0, 0) | Out-Null; ProbeWait ($n1 + 1) 3 | Out-Null
  Check 'E a double-click on that spot a second later opens the file there' (((ProbeCount) - $n1) -eq 1) "started: '$(@(Started $n1) -join ' ; ')'"
  KillProbes
  # and a double-click on another icon right after going in opens it
  Pf fence up Docs | Out-Null; Start-Sleep -Milliseconds 900; DeskClick 1200 760; Start-Sleep -Milliseconds 500
  $p1 = CellPt Docs 1
  $n2 = ProbeCount
  [LW]::Clicks($p0[0], $p0[1], 2, 30, 110, 0, 0, 0, 0) | Out-Null
  [LW]::Settle = 60; [LW]::Clicks($p1[0], $p1[1], 2, 30, 110, 0, 0, 0, 0) | Out-Null; [LW]::Settle = 150
  ProbeWait ($n2 + 1) 3 | Out-Null
  Check 'E a double-click on another icon right after going in opens that one' ((@(Started $n2) -join ';') -eq '--id other') "started: '$(@(Started $n2) -join ' ; ')'"
  Check 'E the log says which double-click was left out' (@(PfLogAll | Where-Object { $_ -match 'double-click on an icon ignored' }).Count -eq 1) "$(@(PfLogAll | Where-Object { $_ -match 'double-click on an icon ignored' }).Count) lines"
  KillProbes
}

if ($Part -eq 'F') {
  Case 'F the pointer while an open is under way'
  # Windows takes 21 s to give up on the address, also while the shortcut is made, and remembers
  # for 20 to 30 s that it failed: an open in that time gets the box at once (no wait, the plain
  # arrow). So the double-click comes 70 s after the shortcut was made.
  MkLnk "$PfDesk\lt-nas.lnk" '\\10.255.255.1\share\tool.exe'
  $made = [LW]::Q()
  Copy-Item $ProbeExe C:\pf\run\gone.exe; MkLnk "$PfDesk\lt-broken.lnk" 'C:\pf\run\gone.exe'; Remove-Item C:\pf\run\gone.exe
  Apps 1 ' --quick'
  if ($Fresh) {
    Get-Process explorer -ErrorAction SilentlyContinue | Stop-Process -Force
    for ($i = 0; $i -lt 40 -and -not @([W]::Tops('Shell_TrayWnd')).Count; $i++) { Start-Sleep -Milliseconds 500; if ($i -eq 12 -and -not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer.exe } }
    Start-Sleep -Seconds 4
  }
  LtStart
  $pn = LPt LT 'lt-nas.lnk'; $pb = LPt LT 'lt-broken.lnk'; $pq = LPt LT 'lt-app 01.lnk'
  # a box of Windows that waits for an answer: the plain arrow
  [LW]::Clicks($pb[0], $pb[1], 2, 40, 130, 0, 0, 0, 0) | Out-Null; Start-Sleep -Milliseconds 2500
  [G]::MoveTo($pq[0], $pq[1]); Start-Sleep -Milliseconds 200; [G]::MoveTo($pq[0] + 2, $pq[1]); Start-Sleep -Milliseconds 300
  $withBox = [LW]::CursorNow()
  Check 'F while Windows asks about a broken shortcut the pointer over the fence is the plain arrow' (@(Boxes).Count -eq 1 -and $withBox -eq 'arrow') "boxes $(@(Boxes).Count), pointer $withBox"
  CloseBoxes; Start-Sleep -Milliseconds 800
  while ([LW]::Ms($made, [LW]::Q()) -lt 70000) { Start-Sleep -Milliseconds 500 }
  # The wait is there only when nothing went to the address in the half minute before. PecoFence
  # itself does when it started within five minutes of Explorer (a start at sign-in; a job before
  # this one restarted Explorer): it asks every icon again 30 and 120 s after its start, the shell
  # goes to the dead computer for this shortcut's icon, and Windows remembers the failure anew
  # (st-launch-pointer after o6-tray, 2026-11-29: box 13 ms after the double-click, plain arrow).
  # A try in which Windows' box came before the last reading does not count; the next is 45 s later.
  $tries = @()
  for ($try = 1; $try -le 4; $try++) {
    $since = [math]::Round([LW]::Ms($made, [LW]::Q()) / 1000)
    $t0 = [LW]::Clicks($pn[0], $pn[1], 2, 40, 130, 0, 0, 0, 0)
    $seen = @(); $box = -1
    foreach ($at in 300, 1000, 3000, 3300) {
      while ([LW]::Ms($t0, [LW]::Q()) -lt $at) { if ($box -lt 0 -and @(Boxes).Count) { $box = [math]::Round([LW]::Ms($t0, [LW]::Q())) }; Start-Sleep -Milliseconds 20 }
      $seen += [pscustomobject]@{ at = $(if ($at -eq 3300) { 'over another icon' } else { "$at ms" }); what = [LW]::PointerNow() }
      if ($at -eq 3000) { [G]::MoveTo($pq[0], $pq[1]) }
    }
    if ($box -lt 0 -and @(Boxes).Count) { $box = [math]::Round([LW]::Ms($t0, [LW]::Q())) }
    # equal readings as one: "appstarting (0x10019) over PecoFence.Fence 'LT' of pecofence at 300 ms, 1000 ms, ..."
    $read = @($seen | Group-Object what | ForEach-Object { "$($_.Name) at $(@($_.Group | ForEach-Object { $_.at }) -join ', ')" }) -join '; '
    if ($box -lt 0) { $tries += "try $try, $since s after the shortcut was made: $read"; break }
    $tries += "try $try, $since s after: Windows' box after $box ms (the address still remembered), not counted"
    Log "try $($try): $read"
    CloseBoxes; Start-Sleep -Seconds 45
  }
  $n0 = ProbeCount
  [LW]::Clicks($pq[0], $pq[1], 2, 40, 130, 0, 0, 0, 0) | Out-Null; ProbeWait ($n0 + 1) 3 | Out-Null
  $other = (ProbeCount) - $n0
  Check 'F while the shortcut waits for its computer the pointer is the "working in background" arrow' ($box -lt 0 -and @($seen | Where-Object { $_.what -match '^appstarting .* over PecoFence\.Fence ' }).Count -eq 4) ($tries -join ' | ')
  Check 'F another icon opens meanwhile' ($other -eq 1) "started $other"
  $box = -1
  while ([LW]::Ms($t0, [LW]::Q()) -lt 40000) { if (@(Boxes).Count) { $box = [math]::Round([LW]::Ms($t0, [LW]::Q())); break }; Start-Sleep -Milliseconds 200 }
  [G]::MoveTo($pq[0] + 3, $pq[1]); Start-Sleep -Milliseconds 300
  $atBox = [LW]::PointerNow()
  CloseBoxes; Start-Sleep -Milliseconds 1200
  [G]::MoveTo($pq[0], $pq[1]); Start-Sleep -Milliseconds 300
  $after = [LW]::PointerNow()
  Check 'F the plain arrow is back when Windows shows its box and after it' ($box -gt 3000 -and $atBox -match '^arrow ' -and $after -match '^arrow ') "box after $box ms; pointer with the box: $atBox; after it: $after"
  $PfAllowLogErrors = $true
  CloseBoxes
}

if ($Part -eq 'G') {
  Case 'G the box Windows shows for a broken shortcut'
  Copy-Item $ProbeExe C:\pf\run\gone.exe; MkLnk "$PfDesk\lt-broken.lnk" 'C:\pf\run\gone.exe'; Remove-Item C:\pf\run\gone.exe
  Apps 1 ' --quick'
  LtStart '420,60,560,230'
  $pb = LPt LT 'lt-broken.lnk'; $pq = LPt LT 'lt-app 01.lnk'
  ParkMouse; Start-Sleep -Milliseconds 400
  if ($Rec) { RecStart "G-$Rec" -X 380 -Y 40 -W 840 -H 860 -Fps 20; Start-Sleep -Milliseconds 400; RecMark '双击一个目标已经删除的快捷方式' }
  [LW]::Clicks($pb[0], $pb[1], 2, 40, 130, 0, 0, 0, 0) | Out-Null; Start-Sleep -Milliseconds 3000
  $box = @(Boxes)
  $owner = if ($box.Count) { [LW]::GetWindow($box[0], 4) } else { [IntPtr]::Zero }
  $front = [L]::GetForegroundWindow()
  if ($Rec) { RecStop } else { Shot 'G-box' }
  Check 'G the box belongs to PecoFence''s own window: no taskbar button of its own' ($box.Count -eq 1 -and $owner -ne [IntPtr]::Zero) "boxes $($box.Count), owner $owner ($(if ($owner -ne [IntPtr]::Zero) { [L]::Cls($owner) }))"
  Check 'G the box is in front' ($box.Count -eq 1 -and $front -eq $box[0]) "front: $(Fg)"
  # the fences work on while the box waits
  $n0 = ProbeCount
  [LW]::Clicks($pq[0], $pq[1], 2, 40, 130, 0, 0, 0, 0) | Out-Null; ProbeWait ($n0 + 1) 3 | Out-Null
  Check 'G another icon opens while the box waits' (((ProbeCount) - $n0) -eq 1) "started $((ProbeCount) - $n0)"
  CloseBoxes; Start-Sleep -Milliseconds 800
  Check 'G the box closes' (@(Boxes).Count -eq 0) "boxes $(@(Boxes).Count)"
  $PfAllowLogErrors = $true
}

if ($Part -eq 'P') {
  # launch-12: the icon that is opened dips to 86 % and is back within 0.25 s.
  if ($Rec) {
    Case 'P the icon answers the double-click (recorded)'
    Apps 3
    LtStart '420,60,560,230'
    $p = CellPt LT 1
    ParkMouse; Start-Sleep -Milliseconds 500
    # The pointer comes and presses at once (a rest of 0.4 s would bring the icon's tip over it).
    RecStart "P-$Rec" -X 500 -Y 96 -W 130 -H 110 -Fps 60; Start-Sleep -Milliseconds 300; RecMark '双击图标，打开程序'
    $n0 = ProbeCount
    [LW]::Settle = 60; [LW]::Clicks($p[0], $p[1], 2, 40, 130, 0, 0, 0, 0) | Out-Null; [LW]::Settle = 150
    Start-Sleep -Milliseconds 350; ParkMouse
    Start-Sleep -Milliseconds 1100
    RecStop
    Check 'P the program opens' (((ProbeCount) - $n0) -eq 1) "opened $((ProbeCount) - $n0)"
  } else {
    # The programs end at once and show no window, so the fence keeps the keyboard and nothing
    # but the dip changes its picture. 40 icons: a frame of the dip must draw one cell of them.
    Apps 3 ' --quick'
    4..40 | ForEach-Object { Set-Content ("$PfDesk\lt-doc {0:D2}.txt" -f $_) 'x' }
    LtStart '300,60,900,520'
    function LogCount() { return @(Get-Content (PfLogPath) -Encoding UTF8).Count }
    # What the app log says of the last open since line $from: the decision, and the content
    # draws of this fence in the 400 ms after it.
    function Dip($from) {
      Start-Sleep -Milliseconds 1500
      $all = @(Get-Content (PfLogPath) -Encoding UTF8 | Select-Object -Skip $from)
      $d = @($all | Where-Object { $_ -match 'open: whether the opened icon dips' }) | Select-Object -Last 1
      $r = [pscustomobject]@{ line = "$d"; dips = ("$d" -match 'dips=true'); draws = @(); text = '' }
      if (-not $d -or "$d" -notmatch 'fence=([0-9a-f-]+)') { return $r }
      $id = $Matches[1]; $t0 = [datetimeoffset]::Parse(($d -split ' ')[0])
      $r.draws = @($all | Where-Object { $_ -match 'content draw' -and $_ -match $id } | ForEach-Object {
          $t = ([datetimeoffset]::Parse(($_ -split ' ')[0]) - $t0).TotalMilliseconds
          if ($t -ge 0 -and $t -le 400) {
            [pscustomobject]@{ at = [int]$t; part = $(if ($_ -match 'part="?(\w+)') { $Matches[1] }); pieces = $(if ($_ -match 'pieces=(\d+)') { [int]$Matches[1] }); cost = $(if ($_ -match ' ms=([\d.]+)') { [double]$Matches[1] }) }
          } })
      $r.text = "draws $($r.draws.Count): $(@($r.draws | ForEach-Object { "$($_.at):$($_.part)/$($_.pieces)" }) -join ' '); longest $(@($r.draws | ForEach-Object { $_.cost } | Sort-Object | Select-Object -Last 1)) ms; $($d -replace '^.*open: ', '')"
      return $r
    }
    # The changes of the watched place after $t0, as "ms:pixels".
    function Changes($t0) { return @([LW]::WatchStop() | Where-Object { $_ -match 'pixels' } | ForEach-Object { $f = $_ -split $TAB; [pscustomobject]@{ at = [int][LW]::Ms($t0, [long]$f[0]); n = [int]$f[2] } } | Where-Object { $_.at -ge 0 }) }
    function ChText($c) { if (-not $c) { return 'none' }; return (@($c | ForEach-Object { "$($_.at):$($_.n)" }) -join ' ') }

    Case 'P a double-click: the icon dips and comes back'
    $p = CellPt LT 1
    ParkMouse; Start-Sleep -Milliseconds 500
    $from = LogCount; $n0 = ProbeCount
    [LW]::WatchStart($p[0] - 40, $p[1] - 32, 80, 100)
    [LW]::Settle = 60; $t0 = [LW]::Clicks($p[0], $p[1], 2, 40, 130, 0, 0, 0, 0); [LW]::Settle = 150
    Start-Sleep -Milliseconds 340
    $ch = Changes $t0
    [LW]::Strip("$PfShots\P-strip.png", $t0, 20)
    ParkMouse
    $d = Dip $from
    Check 'P the double-click opens the program' (((ProbeCount) - $n0) -eq 1) "opened $((ProbeCount) - $n0)"
    Check 'P the log says that the icon dips, by the double-click' ($d.dips -and $d.line -match 'by="?double-click') $d.text
    Check 'P the icon changes on screen in the quarter second after the second press' (@($ch | Where-Object { $_.at -le 330 }).Count -ge 4) "changes of the icon's place (ms:pixels): $(ChText $ch)"
    $dip = @($d.draws | Where-Object { $_.at -le 300 })
    Check 'P every frame of the dip draws the opened icon''s cell and no other (40 icons in the fence)' ($dip.Count -ge 6 -and @($dip | Where-Object { $_.part -ne 'cells' -or $_.pieces -gt 2 }).Count -eq 0) $d.text
    Check 'P a frame of the dip takes under 2 ms of work' ($dip.Count -gt 0 -and @($dip | Where-Object { $_.cost -ge 2 }).Count -eq 0) $d.text

    Case 'P Enter on one icon: the same, and the icon stands as before afterwards'
    $p = CellPt LT 2
    [G]::Click($p[0], $p[1]); ParkMouse; Start-Sleep -Milliseconds 900
    $box = @(($p[0] - 40), ($p[1] - 32), 80, 100)
    $g0 = [LW]::Grab($box[0], $box[1], $box[2], $box[3])
    $from = LogCount; $n0 = ProbeCount
    [LW]::WatchStart($box[0], $box[1], $box[2], $box[3])
    $t0 = [LW]::Q(); [G]::Press(0x0D)
    Start-Sleep -Milliseconds 700
    $ch = Changes $t0
    $g1 = [LW]::Grab($box[0], $box[1], $box[2], $box[3])
    $d = Dip $from
    Check 'P Enter opens the program' (((ProbeCount) - $n0) -eq 1) "opened $((ProbeCount) - $n0)"
    Check 'P the log says that the icon dips, by Enter' ($d.dips -and $d.line -match 'by="?Enter') $d.text
    Check 'P the icon changes on screen and is still again 0.35 s after Enter' (@($ch | Where-Object { $_.at -le 350 }).Count -ge 4 -and @($ch | Where-Object { $_.at -gt 350 }).Count -eq 0) "changes (ms:pixels): $(ChText $ch)"
    Check 'P after the dip the icon looks as before Enter' ([LW]::Diff($g0, $g1) -eq 0) "pixels that differ: $([LW]::Diff($g0, $g1))"

    Case 'P Enter on two icons: both open, none dips'
    $q = CellPt LT 0
    [G]::KeyDown(0x11); [G]::Click($q[0], $q[1]); [G]::KeyUp(0x11); ParkMouse; Start-Sleep -Milliseconds 900
    $wr = (FenceGet LT).windowRect
    $from = LogCount; $n0 = ProbeCount
    [LW]::WatchStart($wr.x + 4, $wr.y + 40, 280, 100)
    $t0 = [LW]::Q(); [G]::Press(0x0D)
    Start-Sleep -Milliseconds 700
    $ch = Changes $t0
    $d = Dip $from
    Check 'P Enter on two icons opens both' (((ProbeCount) - $n0) -eq 2) "opened $((ProbeCount) - $n0)"
    Check 'P two icons opened at once: the log says no dip, and nothing moves' ($d.line -match 'icons=2' -and -not $d.dips -and $ch.Count -eq 0) "changes (ms:pixels): $(ChText $ch); $($d.text)"

    Case 'P the list and the details view'
    foreach ($view in 'list', 'details') {
      Pf fence set LT layout $view | Out-Null; Start-Sleep -Seconds 2
      $wr = (FenceGet LT).windowRect
      # The title takes the press, Home goes to the first row.
      [G]::Click($wr.x + 200, $wr.y + 14); Start-Sleep -Milliseconds 400; [G]::Press(0x24); ParkMouse; Start-Sleep -Milliseconds 900
      $from = LogCount; $n0 = ProbeCount
      [LW]::WatchStart($wr.x + 4, $wr.y + 40, 60, 90)
      $t0 = [LW]::Q(); [G]::Press(0x0D)
      Start-Sleep -Milliseconds 700
      $ch = Changes $t0
      $d = Dip $from
      Check "P $view view: Enter opens the first row's program and its icon dips" ((((ProbeCount) - $n0) -eq 1) -and $d.dips -and @($ch | Where-Object { $_.at -le 350 }).Count -ge 4 -and @($ch | Where-Object { $_.at -gt 350 }).Count -eq 0) "opened $((ProbeCount) - $n0); changes (ms:pixels): $(ChText $ch); $($d.text)"
    }
    Pf fence set LT layout icons | Out-Null; Start-Sleep -Seconds 2

    Case 'P Windows'' single click to open'
    [Th]::SetSingleClick($true); Start-Sleep -Seconds 2
    $seen = PfWaitLog 'click to open setting changed' 4
    DeskClick | Out-Null
    $p = CellPt LT 1
    $from = LogCount; $n0 = ProbeCount
    [LW]::WatchStart($p[0] - 40, $p[1] - 32, 80, 100)
    [LW]::Settle = 60; $t0 = [LW]::Clicks($p[0], $p[1], 1, 40, 0, 0, 0, 0, 0); [LW]::Settle = 150
    Start-Sleep -Milliseconds 340
    $ch = Changes $t0
    ParkMouse
    $d = Dip $from
    [Th]::SetSingleClick($false); Start-Sleep -Seconds 2
    Check 'P one click opens the program and its icon dips' ([bool]$seen -and (((ProbeCount) - $n0) -eq 1) -and $d.dips -and $d.line -match 'by="?single click' -and @($ch | Where-Object { $_.at -le 330 }).Count -ge 4) "setting seen: $([bool]$seen); opened $((ProbeCount) - $n0); changes (ms:pixels): $(ChText $ch); $($d.text)"

    Case 'P with Windows'' animations off nothing moves'
    [Anim]::Set($false); Start-Sleep -Milliseconds 1200
    DeskClick | Out-Null
    $p = CellPt LT 1
    [G]::Click($p[0], $p[1]); ParkMouse; Start-Sleep -Milliseconds 900
    $from = LogCount; $n0 = ProbeCount
    [LW]::WatchStart($p[0] - 40, $p[1] - 32, 80, 100)
    $t0 = [LW]::Q(); [G]::Press(0x0D)
    Start-Sleep -Milliseconds 700
    $ch = Changes $t0
    $d = Dip $from
    [Anim]::Set($true); Start-Sleep -Milliseconds 800
    Check 'P animations off: the program opens, the log says no dip, the icon stands still' ((((ProbeCount) - $n0) -eq 1) -and $d.line -match 'animations=false' -and -not $d.dips -and $ch.Count -eq 0) "opened $((ProbeCount) - $n0); changes (ms:pixels): $(ChText $ch); $($d.text)"
  }
  KillProbes
}
[Anim]::Set($animWas)
KillProbes
