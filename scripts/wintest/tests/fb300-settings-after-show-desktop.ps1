# Feedback #300: "opening Settings takes every fence to topmost, over the other windows". The order in
# the report's log: Windows shows the desktop (the fences float),
# a click on the taskbar (the tray icon) ends PecoFence's show desktop state while Explorer keeps the
# desktop raised, the fences wait at the top of the normal band; about a second later Settings opens,
# Explorer lowers the desktop, and the windows show desktop cannot minimize come back UNDER the fences.
# Settings is PecoFence's own window, so no foreground event made the anchor look: the fences stood
# over those windows until the 2 s check (0.5.4 and before). Explorer's z-order changes are now
# checked at once in that state (0.5.5), and a window of ours waits for Explorer to lower the desktop
# before its browser starts (0.5.6): the first start of WebView2 in a process keeps the UI thread from
# its messages for 0.1 to 0.2 s when Windows has not read its files yet, and the fences stood over
# those windows that long (the release test of 0.5.5 on a box that had just started: 173 ms).
#   A  the taskbar clicked, Settings opened 1.5 s later (command line), fences shown and hidden: a
#      fence stands over the other program's window for less than 100 ms, and the log names the check
#   B  the same through the tray icon, as in the report
#   C  Settings opened with a maximized window in front (no show desktop): no fence ever stands over it
#   D  (--var Part=D, a debug build) as A, the first Settings open of a process whose browser start
#      keeps the UI thread for 0.3 s (PECOFENCE_TEST_SLOW_WEBVIEW_MS stands in for the unread files)
# Without --var Part the parts A, B and C run.
. C:\pf\kit\user.ps1
Add-Type @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
public static class Fb300 {
  delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc f, IntPtr l);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowTextW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern IntPtr GetShellWindow();
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int c);
  [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
  static string Cls(IntPtr h) { var s = new StringBuilder(256); GetClassNameW(h, s, 256); return s.ToString(); }
  static string Title(IntPtr h) { var s = new StringBuilder(64); GetWindowTextW(h, s, 64); return s.ToString(); }
  // Top of the z-order first: f a fence (h a hidden one), S the settings window, W the other program's
  // window that cannot be minimized, A Notepad (m minimized), P Progman.
  public static string Order() {
    var sb = new StringBuilder(); IntPtr shell = GetShellWindow();
    EnumProc cb = (h, l) => {
      string cls = Cls(h);
      if (cls == "PecoFence.Fence") { sb.Append(IsWindowVisible(h) ? 'f' : 'h'); return true; }
      if (!IsWindowVisible(h)) return true;
      if (h == shell) sb.Append('P');
      else if (cls == "PecoFence.Settings") sb.Append('S');
      else if (cls == "Notepad") sb.Append(IsIconic(h) ? 'm' : 'A');
      else if (Title(h) == "PFNoMin") sb.Append('W');
      return true;
    };
    EnumWindows(cb, IntPtr.Zero); GC.KeepAlive(cb);
    return sb.ToString();
  }
  // A fence, shown or hidden, stands over the window "other" (W or A) that is itself over the desktop.
  static bool Over(string order, char other) {
    int o = order.IndexOf(other), p = order.IndexOf('P');
    if (o < 0 || p < 0 || o > p) return false;
    return order.Substring(0, o).IndexOfAny(new[] { 'f', 'h' }) >= 0;
  }
  static Thread z; static volatile bool stop; static double overMs; static List<string> lines;
  // A thread adds up how long a fence stands over "other", until Stop(); it keeps the orders it saw.
  public static void Start(char other) {
    stop = false; overMs = 0; lines = new List<string>();
    z = new Thread(() => {
      var sw = System.Diagnostics.Stopwatch.StartNew(); double last = 0; string before = null;
      while (!stop) {
        string s = Order(); double now = sw.Elapsed.TotalMilliseconds;
        if (before != null && Over(before, other)) overMs += now - last;
        if (s != before) lines.Add(now.ToString("0") + " " + s);
        before = s; last = now; Thread.Sleep(1);
      }
    });
    z.Start();
  }
  public static double Stop() { stop = true; z.Join(); return overMs; }
  public static string Seen() { return string.Join(" / ", lines.ToArray()); }
}
'@
# A window of another process that show desktop cannot minimize (no minimize box, no taskbar button),
# 420 x 300, over the left part of the fence.
Set-Content "$PfRun\pfnomin.ps1" -Encoding ASCII -Value @'
param([int]$X, [int]$Y)
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$f = New-Object Windows.Forms.Form
$f.Text = 'PFNoMin'; $f.StartPosition = 'Manual'; $f.Bounds = New-Object Drawing.Rectangle($X, $Y, 420, 300)
$f.BackColor = [Drawing.Color]::DarkOrange
$f.MinimizeBox = $false; $f.MaximizeBox = $false; $f.FormBorderStyle = 'FixedToolWindow'; $f.ShowInTaskbar = $false
$t = New-Object Windows.Forms.Timer; $t.Interval = 200; $n = 0
$t.Add_Tick({ $script:n++; if ((Test-Path C:\pf\run\pfnomin.stop) -or $script:n -gt 3000) { $t.Stop(); $f.Close() } })
$t.Start()
[Windows.Forms.Application]::Run($f)
'@
function Fb300Settings() { return [G]::FindWindowW('PecoFence.Settings', [NullString]::Value) }
function Fb300Lines() { return @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match '(desktop reordered|own window opened) after show desktop' }).Count }
# The messages Explorer sent for the tray icon, but the pointer's moves (the log has them from 0.5.6 on).
function Fb300TrayLines() { return @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'tray icon message' }).Count }
# How long the last start of the WebView2 environment kept the UI thread, from the log's two lines.
function Fb300BrowserStartMs() {
  $at = foreach ($what in 'creating WebView2 environment', 'WebView2 environment ready') {
    $line = @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match $what }) | Select-Object -Last 1
    if ($line -match '^(\S+)Z ') { [DateTime]::Parse($Matches[1] + 'Z') }
  }
  if (@($at).Count -ne 2) { return -1 }
  return [int]($at[1] - $at[0]).TotalMilliseconds
}
# Settings closed, the fences shown, a fresh maximized Notepad in front.
function Fb300Reset() {
  $s = Fb300Settings
  if ($s -ne [IntPtr]::Zero) { [void][Fb300]::PostMessageW($s, 0x10, [IntPtr]::Zero, [IntPtr]::Zero); for ($i = 0; $i -lt 30 -and (Fb300Settings) -ne [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 100 }; Start-Sleep -Milliseconds 1200 }
  CloseMenus
  Pf fence show-all | Out-Null
  Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force
  Start-Sleep -Milliseconds 500
  Start-Process notepad.exe; Start-Sleep -Seconds 2
  [void][Fb300]::ShowWindow([G]::FindWindowW('Notepad', [NullString]::Value), 3); Start-Sleep -Milliseconds 800
  [G]::MoveTo(800, 400); Start-Sleep -Milliseconds 300
}
# Waits for the settings window, then 3 s (longer than the 2 s check), and says how long a fence stood over "other".
function Fb300Watch($other) {
  for ($i = 0; $i -lt 80 -and ((Fb300Settings) -eq [IntPtr]::Zero -or -not [G]::IsWindowVisible((Fb300Settings))); $i++) { Start-Sleep -Milliseconds 100 }
  Start-Sleep -Milliseconds 250
  Shot "$($script:PfCase.Substring(0, 1))-$($script:Fb300N)-settings-just-opened"
  Start-Sleep -Milliseconds 2750
  return [int][Fb300]::Stop()
}
$b = [Windows.Forms.Screen]::PrimaryScreen.Bounds
if (-not $Part) { $Part = 'ABC' }
if ($Part -eq 'D') {
  $env:PECOFENCE_TEST_SLOW_WEBVIEW_MS = '300'
  # For the UI thread guard: these 0.3 s are the steps' own, and part D marks each Settings open.
}
PfStart
Start-Sleep -Seconds 5
$one = @(@(PfJson fence list) | Where-Object { $_ -and $_.title -and $_.kind -ne 'inbox' }) | Select-Object -First 1
$wr = (FenceGet $one.id).windowRect
Start-Process powershell.exe -WindowStyle Hidden -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-WindowStyle', 'Hidden', '-File', "$PfRun\pfnomin.ps1", '-X', ($wr.x - 300), '-Y', ($wr.y + 40)
for ($i = 0; $i -lt 100 -and [G]::FindWindowW([NullString]::Value, 'PFNoMin') -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 100 }
$script:Fb300N = 0

if ($Part -match 'A') {
  Case 'A the taskbar clicked, Settings opened 1.5 s later'
  foreach ($hidden in $false, $true, $false) {
    $script:Fb300N++
    $what = 'fences shown'; if ($hidden) { $what = 'fences hidden' }
    Fb300Reset
    if ($hidden) { Pf fence hide-all | Out-Null; Start-Sleep -Milliseconds 1200 }
    Chord 0x5B 0x44
    Start-Sleep -Milliseconds 2000
    $order = [Fb300]::Order()
    Check "$($script:Fb300N) $($what): Win+D raised the desktop over the other program's window" ($order -cmatch 'P.*W' -and $order -cmatch 'm') $order
    $lines0 = Fb300Lines
    # An empty part of the taskbar: Explorer's window is in front, the desktop stays raised.
    [G]::Click(60, $b.Height - 12)
    Start-Sleep -Milliseconds 1500
    [Fb300]::Start('W')
    Pf settings open-ui | Out-Null
    $ms = Fb300Watch 'W'
    $order = [Fb300]::Order()
    Check "$($script:Fb300N) $($what): Settings open, no fence stands over the other program's window for 100 ms or more" ($ms -lt 100) "over it for $ms ms; orders seen: $([Fb300]::Seen())"
    Check "$($script:Fb300N) $($what): 3 s later that window is over the fences" ($order -cmatch 'W[fh]+') $order
    Check "$($script:Fb300N) $($what): the log names the check that put the fences back" ((Fb300Lines) - $lines0 -ge 1) "lines $((Fb300Lines) - $lines0)"
  }
}

if ($Part -match 'B') {
  Case 'B the tray icon, as in the report'
  foreach ($rep in 1, 2) {
    $script:Fb300N++
    Fb300Reset
    Chord 0x5B 0x44
    Start-Sleep -Milliseconds 2000
    # The icon (the overflow opens for it when it is there), a pause as a person makes, the click.
    $r = TrayIconRect
    Check "$($script:Fb300N): the tray icon is found" ([bool]$r) ''
    Start-Sleep -Milliseconds 1600
    $lines0 = Fb300TrayLines
    [Fb300]::Start('W')
    if ($r) { [G]::Click([int]($r.X + $r.Width / 2), [int]($r.Y + $r.Height / 2)) }
    $ms = Fb300Watch 'W'
    # The detail says where the click went and how many messages Explorer sent PecoFence for it (three
    # for a click on the icon): a click that opens nothing is the steps' when there is none.
    Check "$($script:Fb300N): Settings open from the tray icon, no fence stands over the other program's window for 100 ms or more" ((Fb300Settings) -ne [IntPtr]::Zero -and $ms -lt 100) "over it for $ms ms; clicked at $([int]($r.X + $r.Width / 2)),$([int]($r.Y + $r.Height / 2)), tray messages in the log: $((Fb300TrayLines) - $lines0); orders seen: $([Fb300]::Seen())"
  }
}

if ($Part -match 'C') {
  Case 'C a maximized window in front, no show desktop'
  foreach ($hidden in $false, $true) {
    $script:Fb300N++
    $what = 'fences shown'; if ($hidden) { $what = 'fences hidden' }
    Fb300Reset
    if ($hidden) { Pf fence hide-all | Out-Null; Start-Sleep -Milliseconds 1200 }
    [Fb300]::Start('A')
    Pf settings open-ui | Out-Null
    $ms = Fb300Watch 'A'
    $order = [Fb300]::Order()
    Check "$($script:Fb300N) $($what): Settings open, no fence ever stands over the maximized window" ($ms -eq 0 -and $order -cmatch 'A.*[fh]') "over it for $ms ms; $order"
  }
}

if ($Part -eq 'D') {
  Case 'D the first open of a process, the browser slow to start'
  foreach ($rep in 1, 2, 3) {
    $script:Fb300N++
    # A new process each time: only its first Settings open makes the WebView2 environment.
    PfStart
    Start-Sleep -Seconds 4
    Fb300Reset
    Chord 0x5B 0x44
    Start-Sleep -Milliseconds 2000
    $order = [Fb300]::Order()
    Check "$($script:Fb300N): Win+D raised the desktop over the other program's window" ($order -cmatch 'P.*W' -and $order -cmatch 'm') $order
    [G]::Click(60, $b.Height - 12)
    Start-Sleep -Milliseconds 1500
    PfStallBegin 'the first Settings open of this process keeps the UI thread 0.3 s before WebView2 starts (the debug hook PECOFENCE_TEST_SLOW_WEBVIEW_MS): a stall of the UI thread the steps make themselves while Settings opens, as unread WebView2 files made one before the library was loaded on a worker thread'
    [Fb300]::Start('W')
    Pf settings open-ui | Out-Null
    # The 0.3 s lie inside that command line call (it returns when the UI thread answers again).
    PfStallEnd
    $ms = Fb300Watch 'W'
    $order = [Fb300]::Order()
    $slow = Fb300BrowserStartMs
    Check "$($script:Fb300N): the browser's start kept the UI thread for 300 ms or more (a debug build)" ($slow -ge 300) "$slow ms"
    Check "$($script:Fb300N): Settings open, no fence stands over the other program's window for 100 ms or more" ($ms -lt 100) "over it for $ms ms; orders seen: $([Fb300]::Seen())"
    Check "$($script:Fb300N): 3 s later that window is over the fences" ($order -cmatch 'W[fh]+') $order
  }
}
Fb300Reset
Set-Content "$PfRun\pfnomin.stop" 1
Start-Sleep -Milliseconds 800
Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force
