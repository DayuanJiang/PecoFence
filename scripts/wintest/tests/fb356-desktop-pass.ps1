# Feedback #356 ("按两次 ctrl+alt+space 后，栅栏一直在前台显示", Windows 10 build 17763; its log has the
# icons' window above PecoFence's windows at two clicks on the desktop and, in the run before, a
# show desktop that began when a window was minimized). Windows 10 and Windows 11 up to 23H2, once the
# icon view has left Progman for a WorkerW (after task view, show desktop or a program's request):
# when the desktop is activated Windows puts that WorkerW above every window and back again 2 to
# 7 ms later; Explorer's wallpaper layer stays where it is. A check of the anchor that ran in those
# ms took it for show desktop (0.5.6: the fences are always on top above the other programs' windows
# until another window is in front, also through a Peek opened and closed meanwhile); a placement
# that ran then put the fences at the top of the ordinary windows. A check meets the raise by chance
# (5 of about 140 clicks over six runs of 0.5.6), and the raise cannot be made to last from outside
# (SetWindowPos on the icons' WorkerW changes nothing; with Explorer suspended the moment the
# WorkerW is on top it is back down within a millisecond all the same: Windows does both in one
# go). So parts B and C run the anchor's 2 s check again and again through the action: its timer
# message (WM_TIMER 10) is sent to PecoFence's sentinel window, each one after the one before was
# handled. Even so a check sees the raise at one click in six to twenty (other programs can look
# at the window order only in the moments Windows lets go of it), so there are 100 clicks: 0.5.6
# began show desktop at 9 of them on build 17763, the build before this change at 16 on build 20348.
#   A  10 clicks on the bare desktop as they come: none is taken as show desktop (0.5.6 passes
#      this one most times; the line in the job's log says at how many the raise was seen)
#   B  100 clicks on the bare desktop with the check running throughout: no show desktop is begun,
#      the log names the raise at least once, no fence is always on top or above Notepad afterwards
#   C  what the feedback did: the Peek opened and closed with its key, the desktop in front, the
#      check running throughout (the end of a Peek places every fence and gives the desktop the
#      foreground back), three times: the same (0.5.6 passed this one in every run)
#   D  show desktop itself (Win+D) is begun at once as before: the fences are always on top within
#      40 ms of the desktop's raise, with the icons in a WorkerW and, with --var Fresh=1 (Explorer is
#      started again by the steps), with the icons in Progman
# A box of the Windows 10 kind (Windows Server 2022 or 2019): on Windows 11 24H2 and Server 2025 the
# icons stay in Progman and nothing is raised (the steps say so and check only D).
Add-Type @'
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
public static class Dp {
  delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc f, IntPtr l);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", EntryPoint = "GetWindowLongW")] static extern int GetWindowLong(IntPtr h, int i);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] static extern IntPtr GetShellWindow();
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindowExW(IntPtr p, IntPtr a, string c, string t);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindowW(string c, string t);
  [DllImport("user32.dll")] static extern IntPtr SendMessageTimeoutW(IntPtr h, uint msg, IntPtr w, IntPtr l, uint flags, uint ms, out IntPtr res);
  static string Cls(IntPtr h) { var s = new StringBuilder(64); GetClassNameW(h, s, 64); return s.ToString(); }
  // Top of the z-order first: f / F a fence (F: always on top; runs as f3), W the WorkerW with the
  // icons, w another WorkerW of Explorer's, P Progman, A Notepad (m: minimized).
  public static string Sig() {
    var sb = new StringBuilder(); uint shell; GetWindowThreadProcessId(GetShellWindow(), out shell);
    string run = null; int n = 0;
    EnumProc cb = (h, l) => {
      if (!IsWindowVisible(h)) return true;
      string c = Cls(h); uint pid; GetWindowThreadProcessId(h, out pid); string tok = null;
      if (c == "PecoFence.Fence") tok = (GetWindowLong(h, -20) & 8) != 0 ? "F" : "f";
      else if (pid == shell && c == "Progman") tok = "P";
      else if (pid == shell && c == "WorkerW") tok = FindWindowExW(h, IntPtr.Zero, "SHELLDLL_DefView", null) != IntPtr.Zero ? "W" : "w";
      else if (c == "Notepad") tok = IsIconic(h) ? "m" : "A";
      if (tok == null) return true;
      if (tok == run && (tok == "f" || tok == "F")) { n++; return true; }
      if (run != null) sb.Append(run).Append(n > 1 ? n.ToString() : "").Append(' ');
      run = tok; n = 1; return true;
    };
    EnumWindows(cb, IntPtr.Zero); GC.KeepAlive(cb);
    if (run != null) sb.Append(run).Append(n > 1 ? n.ToString() : "");
    return sb.ToString().Trim();
  }
  static int At(string[] t, string start) { return Array.FindIndex(t, k => k.StartsWith(start)); }
  public static bool IconsAboveNotepad(string sig) { var t = sig.Split(' '); int w = At(t, "W"), a = At(t, "A"); return w >= 0 && a >= 0 && w < a; }
  public static bool FenceAboveNotepad(string sig) { var t = sig.Split(' '); int f = Array.FindIndex(t, k => k.StartsWith("f") || k.StartsWith("F")), a = At(t, "A"); return f >= 0 && a >= 0 && f < a; }
  // A fence always on top or above Notepad.
  public static bool Wrong(string sig) { return sig.IndexOf('F') >= 0 || FenceAboveNotepad(sig); }
  static Thread z; static volatile bool stop; static List<string> lines;
  public static double FloatAt, RaisedAt, OverMs;
  // Samples the z-order without a pause: when the desktop first stood on top (RaisedAt), when a
  // fence was first always on top (FloatAt), how long the icons' WorkerW stood above Notepad (OverMs).
  public static void Start() {
    stop = false; lines = new List<string>(); FloatAt = -1; RaisedAt = -1; OverMs = 0;
    z = new Thread(() => {
      var sw = Stopwatch.StartNew(); string before = null; double last = 0;
      while (!stop) {
        string s = Sig(); double now = sw.Elapsed.TotalMilliseconds;
        if (before != null && IconsAboveNotepad(before)) OverMs += now - last;
        if (RaisedAt < 0 && s.StartsWith("W")) RaisedAt = now;
        if (FloatAt < 0 && s.StartsWith("F")) FloatAt = now;
        if (s != before) lines.Add(now.ToString("0") + " " + s);
        before = s; last = now;
      }
    });
    z.Priority = ThreadPriority.Highest; z.Start();
  }
  public static void Stop() { stop = true; z.Join(); }
  public static string Seen() { return string.Join(" / ", lines.ToArray()); }
  // The anchor's 2 s check, again and again: WM_TIMER 10 (TIMER_ANCHOR_CHECK in anchor.rs) sent to
  // the sentinel window, each one after the one before was handled.
  static Thread c; static volatile bool stopChecks; static int checks;
  public static void ChecksStart() {
    stopChecks = false; checks = 0; IntPtr s = FindWindowW("PecoFence.Sentinel", null);
    c = new Thread(() => { IntPtr r; while (!stopChecks && s != IntPtr.Zero) { SendMessageTimeoutW(s, 0x0113, (IntPtr)10, IntPtr.Zero, 2, 300, out r); checks++; } });
    c.Start();
  }
  public static int ChecksStop() { stopChecks = true; c.Join(); return checks; }
}
'@
function Lines356($re) { return @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match $re }).Count }
$floatRe = 'show desktop: floating'
$passRe = 'the icons'' window alone stands above'
function WinD() { Chord 0x5B 0x44 }
function Front() { [G]::Click(500, 600); Start-Sleep -Milliseconds 900 }
function Desk() { [G]::Click(1300, 800); Start-Sleep -Milliseconds 900 }
# Win+D under the sampler: how many ms after the desktop stood above the fences they were always on top.
function ShowDesktopOnce($name) {
  $n0 = Lines356 $floatRe
  [Dp]::Start(); WinD; Start-Sleep -Milliseconds 1500; [Dp]::Stop()
  $gap = [int]([Dp]::FloatAt - [Dp]::RaisedAt)
  $ok = ((Lines356 $floatRe) - $n0) -eq 1 -and [Dp]::FloatAt -ge 0 -and ([Dp]::RaisedAt -lt 0 -or $gap -le 40)
  Check "$($name): Win+D is taken as show desktop, the fences are always on top within 40 ms of the desktop's raise" $ok "show desktop lines $((Lines356 $floatRe) - $n0); raised at $([int][Dp]::RaisedAt) ms, fences floating at $([int][Dp]::FloatAt) ms; $([Dp]::Seen())"
  WinD; Start-Sleep -Milliseconds 1500
  Front
  Check "$($name): after Win+D again no fence is always on top or above Notepad" (-not [Dp]::Wrong([Dp]::Sig())) ([Dp]::Sig())
}

Case 'setup'
CloseWindows
if ($Fresh) {
  Get-Process explorer | Stop-Process -Force; Start-Sleep -Seconds 4
  if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer.exe }
  Start-Sleep -Seconds 8
}
PfStart
Start-Sleep -Seconds 4
ClearFences | Out-Null
Pf fence create --title One --rect '60,120,300,220' | Out-Null
Pf fence create --title Two --rect '420,120,300,220' | Out-Null
ParkMouse 1200 820
Start-Process notepad.exe
for ($i = 0; $i -lt 40 -and -not @([W]::Tops('Notepad')).Count; $i++) { Start-Sleep -Milliseconds 200 }
$np = @([W]::Tops('Notepad'))[0]
[L]::MoveWindow($np, 100, 380, 800, 400, $true) | Out-Null
Front
$legacy = [bool](Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'desktop generation generation=Legacy' })
Log "the Windows 10 kind of desktop: $legacy | at rest: $([Dp]::Sig())"
Check 'setup: Notepad in front, the fences under it' (-not [Dp]::Wrong([Dp]::Sig()) -and [Dp]::Sig() -cmatch 'A') ([Dp]::Sig())

if ($Fresh -and $legacy) {
  Case 'D show desktop with the icons in Progman'
  ShowDesktopOnce 'D icons in Progman'
}
if ($legacy) {
  # Task view once: Explorer moves the icons into a WorkerW and leaves them there.
  [G]::KeyDown(0x5B); [G]::Press(0x09); [G]::KeyUp(0x5B); Start-Sleep -Milliseconds 1800; [G]::Press(0x1B); Start-Sleep -Milliseconds 1500
  Front
  Check 'setup: after task view the icons are in a WorkerW over the wallpaper layer' ([Dp]::Sig() -cmatch 'W w P$') ([Dp]::Sig())

  Case 'A clicks on the bare desktop'
  $seen = 0; $n0 = Lines356 $floatRe; $bad = @()
  for ($k = 1; $k -le 10; $k++) {
    Front
    [Dp]::Start(); [G]::Click(1300, 800); Start-Sleep -Milliseconds 700; [Dp]::Stop()
    if ([Dp]::OverMs -gt 0) { $seen++ }
    Start-Sleep -Milliseconds 400
    if ([Dp]::Wrong([Dp]::Sig())) { $bad += "click $($k): $([Dp]::Sig()); $([Dp]::Seen())" }
  }
  $t = (Lines356 $floatRe) - $n0
  Log "10 clicks on the desktop: the sampler saw Windows' own raise at $seen; show desktop lines +$t; pass lines so far $(Lines356 $passRe)"
  Check 'A: no click on the bare desktop is taken as show desktop, no fence is always on top or above Notepad after one' ($t -eq 0 -and $bad.Count -eq 0) "taken as show desktop $t times in 10 clicks, the raise seen at $seen; $($bad -join ' || ')"
  Front

  Case 'B clicks on the bare desktop, the check running throughout'
  $n0 = Lines356 $floatRe; $p0 = Lines356 $passRe; $bad = @(); $sent = 0
  for ($k = 1; $k -le 100; $k++) {
    [G]::Click(500, 600); Start-Sleep -Milliseconds 400
    $f0 = Lines356 $floatRe
    [Dp]::ChecksStart(); Start-Sleep -Milliseconds 60; [G]::Click(1300, 800); Start-Sleep -Milliseconds 300; $sent += [Dp]::ChecksStop()
    Start-Sleep -Milliseconds 400
    $sig = [Dp]::Sig(); $t = (Lines356 $floatRe) - $f0
    if ($t -gt 0 -or [Dp]::Wrong($sig)) { $bad += "click $($k): show desktop lines $t; after it $sig" }
  }
  $t = (Lines356 $floatRe) - $n0; $p = (Lines356 $passRe) - $p0
  Log "100 clicks: $sent checks sent, show desktop lines +$t, the raise named at $p"
  Check 'B: with the check running no click on the bare desktop is taken as show desktop, no fence is always on top or above Notepad after one' ($t -eq 0 -and $bad.Count -eq 0) "taken as show desktop $t times in 100 clicks; $($bad -join ' || ')"
  Check 'B: a check met the raise and the log names it' ($p -ge 1) "named at $p of 100 clicks, $sent checks sent"
  Front

  Case 'C the Peek opened and closed, the desktop in front, the check running throughout'
  $bad = @(); $n0 = Lines356 $floatRe; $p0 = Lines356 $passRe
  for ($k = 1; $k -le 3; $k++) {
    [G]::Click(500, 600); Start-Sleep -Milliseconds 400; [G]::Click(1300, 800); Start-Sleep -Milliseconds 600
    $f0 = Lines356 $floatRe
    PeekKey; Start-Sleep -Milliseconds 700
    [Dp]::ChecksStart(); Start-Sleep -Milliseconds 60; PeekKey; Start-Sleep -Milliseconds 500; [void][Dp]::ChecksStop()
    Start-Sleep -Milliseconds 500
    $sig1 = [Dp]::Sig()
    $t = (Lines356 $floatRe) - $f0
    if ($t -gt 0 -or [Dp]::Wrong($sig1)) { $bad += "Peek $($k): show desktop lines $t; 1 s later $sig1" }
  }
  Log "3 Peeks: show desktop lines +$((Lines356 $floatRe) - $n0), the raise named at $((Lines356 $passRe) - $p0)"
  Check 'C: the Peek opened and closed with the desktop in front leaves no fence always on top or above Notepad' ($bad.Count -eq 0) ($bad -join ' || ')
  Front
} else {
  Log 'the icons stay in Progman on this Windows: nothing is raised at a click, parts A to C have nothing to check'
}

Case 'D show desktop itself'
ShowDesktopOnce 'D'
ShowDesktopOnce 'D once more'
Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force
PfQuit
