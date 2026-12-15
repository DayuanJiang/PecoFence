# GitHub #339 ("Win+D 后从栅栏启动 WorkBuddy，栅栏仍浮在它上面约 7 秒", reported on 0.2.5): a program
# started from a fence while Windows shows the desktop (Win+D), whose window comes seconds later.
# With 「保持栅栏可见」 the fences float in the always-on-top band until another window is in front.
# Each trial: a Notepad in front, Win+D, a real double-click on a shortcut in the fence "Run", and a
# thread that samples every 3 ms where the program's window stands: whether the desktop's window is
# above it (under_desktop=1: show desktop keeps the desktop raised and nothing of the window is on
# screen), how many fences are above it, how many fences are always on top, which window has the
# foreground and which window Windows names at two points inside fences.
#   a3 a8  the window shows 3 s / 8 s after the start and asks for the foreground
#   b3     the window shows after 3 s without asking for the foreground (SW_SHOWNOACTIVATE): the
#          case of 0.4.0's entry. 0.2.5 leaves the fences over it (7 s, as long as was looked)
#   s3     a splash window comes to the front after 3 s and closes 0.5 s later, the main window 0.3 s after that
#   k3 p3  as a3, with one more press on an icon of "Run" after the double-click: held while the
#          window arrives (k3), or one click 1 s after the double-click (p3). Windows then refuses
#          the new program the foreground (the user's last input went elsewhere) and, under show
#          desktop, leaves its window below the raised desktop; the log has the report's lines
#          ("foreground moved to or from the desktop class=... raised=true" and no "show desktop ended")
#   kt pt  the same two with a window that is raised the way Chromium raises its window
#          (SetWindowPos to the top of the ordinary windows, then SetForegroundWindow)
#   ct     an icon is dragged from "Run" and dropped on the fence "Two", that window shows right
#          after the drop (the order of the report's first log)
#   e1 ep eq  Microsoft Edge as an app window (class Chrome_WidgetWin_1, a new profile): no other
#          input; the button held on an icon of "Run" from 0.3 s on (Edge's first window is in
#          front by then on the test boxes); one click on that icon right after the double-click
#          (before Edge has a window)
#   n1 n2  PecoFence not running: the same program started by a double-click on Windows' own desktop
#          icon after Win+D, without and with a click on the bare desktop 1 s later (Windows alone
#          leaves the window below the raised desktop too)
# In the trials with one more press (k3 p3 kt pt ct eq, and ep when Edge is slower than the press)
# the window stays below the raised desktop until its taskbar button is clicked: recorded in the
# job's log (SUMMARY lines), not checked.
# run.sh --var Only=eq,b3 runs those trials alone; --var Repeat=8 runs eq that many times (a window
# that Windows refuses the foreground lands above the raised desktop in some starts of Edge and
# below it in others).
. C:\pf\kit\deskicons.ps1
Add-Type @'
using System; using System.Collections.Generic; using System.Diagnostics; using System.Runtime.InteropServices; using System.Text; using System.Threading;
public static class Ov {
  delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc f, IntPtr l);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowTextW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", EntryPoint = "GetWindowLongW")] static extern int GetWindowLong(IntPtr h, int i);
  [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(POINT p);
  [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr h, uint f);
  [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr h, int a, out int v, int s);
  [DllImport("user32.dll")] static extern IntPtr GetShellWindow();
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindowExW(IntPtr p, IntPtr a, string c, string t);
  [StructLayout(LayoutKind.Sequential)] struct POINT { public int X, Y; }
  static string Cls(IntPtr h) { var s = new StringBuilder(128); GetClassNameW(h, s, 128); return s.ToString(); }
  static string Txt(IntPtr h) { var s = new StringBuilder(256); GetWindowTextW(h, s, 256); return s.ToString(); }
  // The program's window: the first visible top-level window whose title has this text.
  public static string Title = "PFLate";
  public static int X1, Y1, X2, Y2;
  static string At(int x, int y) { POINT p; p.X = x; p.Y = y; var h = WindowFromPoint(p); if (h == IntPtr.Zero) return "-"; var r = GetAncestor(h, 2); return Txt(r).Contains(Title) ? "TARGET" : Cls(r); }
  public static string Sig() {
    int fences = 0, top = 0, above = -1; bool shown = false, desk = false, under = false;
    uint shellPid; GetWindowThreadProcessId(GetShellWindow(), out shellPid);
    EnumProc cb = (h, l) => {
      if (!IsWindowVisible(h)) return true;
      string c = Cls(h);
      if (c == "PecoFence.Fence") { fences++; if ((GetWindowLong(h, -20) & 8) != 0) top++; return true; }
      if (c == "Progman" || c == "WorkerW") {
        uint pid; GetWindowThreadProcessId(h, out pid);
        if (pid == shellPid && FindWindowExW(h, IntPtr.Zero, "SHELLDLL_DefView", null) != IntPtr.Zero) desk = true;
        return true;
      }
      if (!shown && !IsIconic(h) && Txt(h).Contains(Title)) {
        int ck; bool cloaked = DwmGetWindowAttribute(h, 14, out ck, 4) == 0 && ck != 0;
        if (!cloaked) { shown = true; above = fences; under = desk; }
      }
      return true;
    };
    EnumWindows(cb, IntPtr.Zero); GC.KeepAlive(cb);
    var fg = GetForegroundWindow();
    string fgs = "none";
    if (fg != IntPtr.Zero) { var r = GetAncestor(fg, 2); fgs = Txt(r).Contains(Title) ? "TARGET" : Cls(r); }
    return "shown=" + (shown ? 1 : 0) + " under_desktop=" + (under ? 1 : 0) + " above=" + above + " fences=" + fences + " topmost=" + top + " fg=" + fgs + " p1=" + At(X1, Y1) + " p2=" + At(X2, Y2);
  }
  static Thread th; static volatile bool stop; static Stopwatch sw; static List<string> lines;
  public static void Start() {
    lines = new List<string>(); sw = Stopwatch.StartNew(); stop = false;
    th = new Thread(() => {
      string last = null;
      while (!stop) { string s = Sig(); if (s != last) { lock (lines) lines.Add(sw.ElapsedMilliseconds + " " + s); last = s; } Thread.Sleep(3); }
      lock (lines) lines.Add(sw.ElapsedMilliseconds + " END " + Sig());
    });
    th.Priority = ThreadPriority.AboveNormal; th.Start();
  }
  public static void Mark(string m) { lock (lines) lines.Add(sw.ElapsedMilliseconds + " MARK " + m); }
  public static string[] End() { stop = true; th.Join(); return lines.ToArray(); }
}
'@

# From the sampler's lines: when the window showed (ms after the double-click), for how long
# fences stood above it in the z-order (in all, and the longest stretch), for how long Windows named
# a fence at one of the two points while the window was shown, when the window got the foreground.
function OvStats($lines) {
  $rows = @(); $launch = 0.0
  foreach ($l in $lines) {
    $t, $rest = $l -split ' ', 2
    if ($rest -like 'MARK launch*') { $launch = [double]$t }
    if ($rest -like 'MARK*') { continue }
    $rows += [pscustomobject]@{ t = [double]$t; sig = ($rest -replace '^END ', '') }
  }
  $shownAt = -1.0; $over = 0.0; $longest = 0.0; $run = 0.0; $screen = 0.0; $fgAt = -1.0; $underMs = 0.0
  for ($i = 0; $i -lt $rows.Count - 1; $i++) {
    $s = $rows[$i].sig; $d = $rows[$i + 1].t - $rows[$i].t
    if ($s -notmatch 'shown=1') { $run = 0; continue }
    if ($shownAt -lt 0) { $shownAt = $rows[$i].t }
    $ab = 0; if ($s -match 'above=(\d+)') { $ab = [int]$Matches[1] }
    # Under the raised desktop nothing of the window is on screen: no fence covers it there.
    if ($s -match 'under_desktop=1') { $underMs += $d; $ab = 0 }
    if ($ab -gt 0) { $over += $d; $run += $d; if ($run -gt $longest) { $longest = $run } } else { $run = 0 }
    if ($s -match 'p[12]=PecoFence\.Fence') { $screen += $d }
    if ($fgAt -lt 0 -and $s -match 'fg=TARGET') { $fgAt = $rows[$i].t }
  }
  $end = $rows[-1].sig
  $endAbove = 0; if ($end -match 'shown=1' -and $end -notmatch 'under_desktop=1' -and $end -match 'above=(\d+)') { $endAbove = [int]$Matches[1] }
  return [pscustomobject]@{
    shown = [int]$(if ($shownAt -lt 0) { -1 } else { $shownAt - $launch }); over = [int]$over; longest = [int]$longest; screen = [int]$screen
    fg = [int]$(if ($fgAt -lt 0 -or $shownAt -lt 0) { -1 } else { $fgAt - $shownAt }); endAbove = $endAbove; end = $end
    sampled = [int]$(if ($shownAt -lt 0) { 0 } else { $rows[-1].t - $shownAt }); under = [int]$underMs; endUnder = ($end -match 'under_desktop=1')
  }
}

function TargetGone() {
  Set-Content "$PfRun\late.stop" 1
  Get-CimInstance Win32_Process -Filter "Name='msedge.exe'" -ErrorAction SilentlyContinue | Where-Object { $_.CommandLine -like '*late-edge-profile*' } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
  for ($i = 0; $i -lt 40 -and ([Ov]::Sig() -match 'shown=1'); $i++) { Start-Sleep -Milliseconds 150 }
  Get-Process late -ErrorAction SilentlyContinue | Stop-Process -Force
  Remove-Item "$PfRun\late.stop", "$PfRun\late.go" -ErrorAction SilentlyContinue
}

$script:Results = @()
if (-not (Test-Path variable:Only)) { $Only = '' }
if (-not (Test-Path variable:Repeat)) { $Repeat = 1 }
function Trial([string]$Name, [int]$WaitMs, [scriptblock]$During = $null, $Pt = $null, [bool]$Front = $true) {
  if ($Only -and (($Only -split ',') -notcontains $Name)) { return }
  Log "---- trial $Name"
  Remove-Item "$PfRun\late.stop", "$PfRun\late.go" -ErrorAction SilentlyContinue
  $log0 = @(Get-Content (PfLogPath) -Encoding UTF8).Count
  Start-Process notepad.exe
  for ($i = 0; $i -lt 40 -and -not (@([W]::Tops('Notepad')).Count); $i++) { Start-Sleep -Milliseconds 200 }
  Start-Sleep -Milliseconds 1000
  $before = [Ov]::Sig()
  Chord 0x5B 0x44
  for ($i = 0; $i -lt 30; $i++) { $s0 = [Ov]::Sig(); if (($Pt -or $s0 -match 'topmost=[1-9]') -and $s0 -match 'fg=(Progman|WorkerW)') { break }; Start-Sleep -Milliseconds 100 }
  Start-Sleep -Milliseconds 700
  $s0 = [Ov]::Sig()
  Log "before Win+D: $before; after: $s0"
  $p = if ($Pt) { $Pt } else { ItemPt 'Run' $Name }
  [Ov]::Start(); [Ov]::Mark('launch')
  DblClick $p[0] $p[1]
  $sw = [Diagnostics.Stopwatch]::StartNew()
  if ($During) { & $During $sw }
  while ($sw.ElapsedMilliseconds -lt $WaitMs) { Start-Sleep -Milliseconds 100 }
  $lines = [Ov]::End()
  $st = OvStats $lines
  foreach ($l in $lines) { Log "  z $l" }
  Shot "$Name-end"
  $new = @(Get-Content (PfLogPath) -Encoding UTF8 | Select-Object -Skip $log0 | Where-Object { $_ -match 'show desktop|foreground moved|foreground changed|fences covered|slow command|drag-out finished|window shows over|LaunchItem' })
  foreach ($l in ($new | Select-Object -First 40)) { Log "  app $($l.Substring(0, [Math]::Min(300, $l.Length)))" }
  Log "RESULT $Name floating_before=$($s0 -match 'topmost=[1-9]') shown_ms=$($st.shown) foreground_after_ms=$($st.fg) over_ms=$($st.over) longest_ms=$($st.longest) on_screen_ms=$($st.screen) under_desktop_ms=$($st.under) sampled_ms=$($st.sampled) end_above=$($st.endAbove) end: $($st.end)"
  Check "$($Name): the fences floated after Win+D and the program's window showed" (($Pt -or $s0 -match 'topmost=[1-9]') -and $st.shown -ge 0) "after Win+D: $s0; window $($st.shown) ms after the double-click"
  Check "$($Name): no fence stands above the program's window for more than 600 ms while it is above the desktop, none at the end" ($st.shown -ge 0 -and $st.longest -le 600 -and $st.endAbove -eq 0) "above it for $($st.over) ms in all (longest stretch $($st.longest) ms), the window under the raised desktop for $($st.under) ms, in $($st.sampled) ms after it showed; foreground $($st.fg) ms after it showed; at the end: $($st.end)"
  if ($Front) {
    Check "$($Name): the program's window is in front within 2.5 s of showing and stays there" ($st.fg -ge 0 -and $st.fg -le 2500 -and $st.end -match 'fg=TARGET' -and -not $st.endUnder) "foreground $($st.fg) ms after it showed, under the raised desktop for $($st.under) ms; at the end: $($st.end)"
  }
  $script:Results += "$Name shown=$($st.shown) fg=$($st.fg) over=$($st.over) longest=$($st.longest) under_desktop=$($st.under) sampled=$($st.sampled) endAbove=$($st.endAbove) endUnderDesktop=$($st.endUnder)"
  TargetGone
  Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force
  Start-Sleep -Milliseconds 500
  DesktopBack "after $Name" | Out-Null
  ParkMouse 1300 700
  Start-Sleep -Milliseconds 800
}

Case 'setup'
CloseWindows
Set-Content "$PfRun\late.cs" -Encoding ASCII -Value @'
using System; using System.Drawing; using System.IO; using System.Runtime.InteropServices; using System.Threading; using System.Windows.Forms;
public static class Late {
  [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr h, int c);
  [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int w, int hh, uint f);
  static void Note(string s) { try { File.AppendAllText(@"C:\pf\run\late.log", DateTime.UtcNow.ToString("HH:mm:ss.fff") + " " + s + "\r\n"); } catch (Exception) { } }
  static void Pump(int ms) { var until = DateTime.UtcNow.AddMilliseconds(ms); while (DateTime.UtcNow < until) { Application.DoEvents(); Thread.Sleep(10); } }
  [STAThread] public static void Main(string[] a) {
    string mode = a.Length > 0 ? a[0] : "front";
    int delay = a.Length > 1 ? int.Parse(a[1]) : 3000;
    bool go = a.Length > 2 && a[2] == "go";
    Note("start " + string.Join(" ", a));
    Thread.Sleep(delay);
    if (go) { for (int i = 0; i < 3000 && !File.Exists(@"C:\pf\run\late.go"); i++) Thread.Sleep(10); }
    if (mode == "splash") {
      var sp = new Form(); sp.Text = "PFSplash"; sp.FormBorderStyle = FormBorderStyle.None; sp.StartPosition = FormStartPosition.CenterScreen; sp.Size = new Size(420, 260); sp.BackColor = Color.DarkOrange;
      sp.Show(); sp.Activate(); Application.DoEvents();
      Note("splash shown front=" + (GetForegroundWindow() == sp.Handle));
      Pump(500); sp.Close(); Pump(300);
      Note("splash closed");
    }
    var f = new Form();
    f.Text = "PFLate " + mode; f.StartPosition = FormStartPosition.Manual; f.Bounds = Screen.PrimaryScreen.WorkingArea; f.BackColor = Color.SteelBlue;
    f.FormClosed += (s, e) => Application.ExitThread();
    var t = new System.Windows.Forms.Timer(); t.Interval = 200; int n = 0;
    t.Tick += (s, e) => { n++; if (File.Exists(@"C:\pf\run\late.stop") || n > 600) { t.Stop(); f.Close(); } };
    if (mode == "noact") { ShowWindow(f.Handle, 4); }
    // As Chromium shows and activates its window (HWNDMessageHandler::Activate): to the top of the
    // ordinary windows first, then the request for the foreground.
    else if (mode == "top") { ShowWindow(f.Handle, 1); SetWindowPos(f.Handle, IntPtr.Zero, 0, 0, 0, 0, 3); SetForegroundWindow(f.Handle); }
    else { f.Show(); f.Activate(); }
    Application.DoEvents();
    Note("shown front=" + (GetForegroundWindow() == f.Handle));
    t.Start();
    Application.Run();
  }
}
'@
Add-Type -TypeDefinition (Get-Content "$PfRun\late.cs" -Raw) -ReferencedAssemblies System.Windows.Forms, System.Drawing -OutputAssembly "$PfRun\late.exe" -OutputType WindowsApplication
Set-Content "$PfRun\late.html" -Encoding ASCII -Value '<html><head><title>PFLateEdge</title></head><body style="background:#4682b4"><h1>PFLateEdge</h1></body></html>'
PfStart
Start-Sleep -Seconds 4
ClearFences | Out-Null
Pf fence create --title Run --rect '100,120,420,380' | Out-Null
Pf fence create --title Two --rect '900,150,320,240' | Out-Null
$ws = New-Object -ComObject WScript.Shell
$edge = "C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"
$defs = [ordered]@{ a3 = 'front 3000'; a8 = 'front 8000'; b3 = 'noact 3000'; ct = 'top 1500 go'; k3 = 'front 3000'; kt = 'top 3000'; p3 = 'front 3000'; pt = 'top 3000'; s3 = 'splash 3000' }
foreach ($n in $defs.Keys) { $s = $ws.CreateShortcut((Join-Path $PfDesk "$n.lnk")); $s.TargetPath = "$PfRun\late.exe"; $s.Arguments = $defs[$n]; $s.Save() }
foreach ($n in 'n1', 'n2') { $s = $ws.CreateShortcut((Join-Path $PfDesk "$n.lnk")); $s.TargetPath = "$PfRun\late.exe"; $s.Arguments = 'front 3000'; $s.Save() }
foreach ($n in 'e1', 'ep', 'eq') { $s = $ws.CreateShortcut((Join-Path $PfDesk "$n.lnk")); $s.TargetPath = $edge; $s.Arguments = "--app=file:///C:/pf/run/late.html --user-data-dir=$PfRun\late-edge-profile-$n --no-first-run --no-default-browser-check --window-position=0,0 --window-size=1500,800"; $s.Save() }
DeskFile 'zz.txt' | Out-Null
Start-Sleep -Seconds 4
foreach ($n in 'a3', 'a8', 'b3', 'ct', 'e1', 'ep', 'eq', 'k3', 'kt', 'p3', 'pt', 's3') { Pf item move (Join-Path $PfDesk "$n.lnk") --to Run | Out-Null }
Pf item move (Join-Path $PfDesk 'zz.txt') --to Run | Out-Null
Pf fence set Run sort name | Out-Null
Start-Sleep -Seconds 2
$names = @(@(PfJson item list --fence Run) | Where-Object { $_ -and $_.name } | ForEach-Object { $_.name })
Log "Run holds: $($names -join ', ')"
$zz = ItemPt 'Run' 'zz'
$two = @(1060, 300)
[Ov]::X1 = 310; [Ov]::Y1 = 134; [Ov]::X2 = 1060; [Ov]::Y2 = 330
Shot 'layout'
ParkMouse 1300 700
Check 'setup: the fence Run holds the twelve shortcuts and the file' ($names.Count -eq 13 -and (Test-Path "$PfRun\late.exe") -and (Test-Path $edge)) "items: $($names -join ', '); late.exe $(Test-Path "$PfRun\late.exe"); Edge $(Test-Path $edge)"

Case 'a window that comes late and asks for the foreground'
Trial 'a3' 10000
Trial 'a8' 15000

Case 'a window that comes late without the foreground'
Trial 'b3' 10000 $null $null $false

Case 'a splash window first'
Trial 's3' 11000

$Held = {
  param($sw)
  while ($sw.ElapsedMilliseconds -lt 2400) { Nap 20 }
  [G]::MoveTo($zz[0], $zz[1]); Nap 100
  MDown; [Ov]::Mark('press')
  while ($sw.ElapsedMilliseconds -lt 4600) { Nap 20 }
  MUp; [Ov]::Mark('release')
}
$OneClick = {
  param($sw)
  while ($sw.ElapsedMilliseconds -lt 1000) { Nap 20 }
  [G]::MoveTo($zz[0], $zz[1]); Nap 100
  MDown; Nap 40; MUp; [Ov]::Mark('click')
}

Case 'a press on a fence after the double-click: a window shown and activated the plain way'
Trial 'k3' 10000 $Held $null $false
Trial 'p3' 10000 $OneClick $null $false

Case 'a press on a fence after the double-click: a window raised as Chromium raises its window'
Trial 'kt' 10000 $Held $null $false
Trial 'pt' 10000 $OneClick $null $false

Case 'an icon dropped on another fence, that window shows right after the drop'
Trial 'ct' 10000 {
  param($sw)
  while ($sw.ElapsedMilliseconds -lt 1200) { Nap 20 }
  [G]::MoveTo($zz[0], $zz[1]); Nap 100
  MDown; Nap 150; [Ov]::Mark('press')
  Glide $zz[0] $zz[1] $two[0] $two[1] 30 40
  Nap 300; MUp; [Ov]::Mark('release')
  Set-Content "$PfRun\late.go" 1
} $null $false
Pf item move (Join-Path $PfDesk 'zz.txt') --to Run | Out-Null
Start-Sleep -Milliseconds 800
$zz = ItemPt 'Run' 'zz'

Case 'Microsoft Edge as an app window'
[Ov]::Title = 'PFLateEdge'
Trial 'e1' 14000
Trial 'ep' 14000 {
  param($sw)
  while ($sw.ElapsedMilliseconds -lt 250) { Nap 20 }
  [G]::MoveTo($zz[0], $zz[1]); Nap 50
  MDown; [Ov]::Mark('press')
  while ($sw.ElapsedMilliseconds -lt 2600) { Nap 20 }
  MUp; [Ov]::Mark('release')
} $null $false
foreach ($round in 1..([int]$Repeat)) { Trial 'eq' 14000 {
  param($sw)
  Nap 40
  [G]::MoveTo($zz[0], $zz[1]); Nap 40
  MDown; Nap 40; MUp; [Ov]::Mark('click')
} $null $false }
[Ov]::Title = 'PFLate'

Case 'without PecoFence: Windows alone'
PfQuit
Start-Sleep -Seconds 3
function IconPt($name) {
  foreach ($l in @([DeskIcons]::List())) { $q = $l -split '\|'; if ($q[0] -like "*\$name") { return @(([int]$q[1] + 24), ([int]$q[2] + 24)) } }
  return $null
}
$n1 = IconPt 'n1.lnk'; $n2 = IconPt 'n2.lnk'
Log "Windows' icons: n1 at $($n1 -join ','), n2 at $($n2 -join ','); icons visible $([W]::IconsVisible())"
Trial 'n1' 10000 $null $n1 $false
$bare = FreeSpot 1300 600
Trial 'n2' 10000 {
  param($sw)
  while ($sw.ElapsedMilliseconds -lt 1000) { Nap 20 }
  [G]::MoveTo($bare[0], $bare[1]); Nap 100
  MDown; Nap 40; MUp; [Ov]::Mark('click')
} $n2 $false

Case 'end'
foreach ($r in $script:Results) { Log "SUMMARY $r" }
Log "late.log: $((Get-Content "$PfRun\late.log" -ErrorAction SilentlyContinue) -join ' | ')"
Check 'every trial ran' ($script:Results.Count -eq ($(if ($Only) { @($Only -split ',').Count } else { 14 }) + $(if (-not $Only -or (($Only -split ',') -contains 'eq')) { [int]$Repeat - 1 } else { 0 }))) "$($script:Results.Count) trials"
PfQuit
