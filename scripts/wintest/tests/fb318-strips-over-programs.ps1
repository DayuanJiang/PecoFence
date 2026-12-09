# Feedback #316 and #318: "the pointer grabs the resize edges of fences although another program is
# maximized on top" / "unlocked fences can be resized from inside other programs". The strips just
# outside a fence's edges (PecoFence.GrabEdge, since 0.5.2) are a window of their own with nothing to
# show. It got its place among the windows only when it was put around its fence; put there while the
# fences stood above the other programs (Windows shows the desktop, a Peek, a docked fence in front
# for a hover) it was always on top like its shadow, and stayed so when the fences went back to the
# desktop: over every other program's window the pointer became a resize arrow along the fence's
# edges and a press there resized the fence underneath.
#   A  Windows shows the desktop (Win+D), then the other program comes back with Alt+Tab; while the
#      fences float: 1 hidden fences shown again, 2 a fence resized by its edge, 3 moved by its
#      title, 4 rolled up and opened, 5 a new fence made
#   B  the same during a Peek (2 to 5), ended with Esc
#   C  a fence docked at the top with 「悬停展开时显示在窗口前面」, opened by a hover over the other
#      program's window and left again, five times (skipped on a build without the option)
#   D  A1 with a live wallpaper player's window in the wallpaper layer (the stand-in for
#      Wallpaper Engine's WPEDesktopDX11Window, assets/live-wallpaper-standin.cs)
# Each case ends with the same three looks: no strip stands above the other program's window, the
# point 2 px outside the fence's left edge belongs to that program, and a press and drag there
# leaves the fence as it was. Without --var Part all parts run.
Add-Type @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class Eg {
  delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc f, IntPtr l);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", EntryPoint = "GetWindowLongW")] static extern int GetWindowLong(IntPtr h, int i);
  [DllImport("user32.dll")] static extern IntPtr GetShellWindow();
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int c);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr h, int a, out int v, int s);
  [StructLayout(LayoutKind.Sequential)] struct CURSORINFO { public int cb, flags; public IntPtr cursor; public int x, y; }
  [DllImport("user32.dll")] static extern bool GetCursorInfo(ref CURSORINFO c);
  [DllImport("user32.dll")] static extern IntPtr LoadCursorW(IntPtr inst, IntPtr name);
  static string Cls(IntPtr h) { var s = new StringBuilder(256); GetClassNameW(h, s, 256); return s.ToString(); }
  // Top of the z-order first. g a strip window that takes the pointer (G always on top; x hidden,
  // c cloaked), f a fence (F always on top), s a shadow (S), A the other program's window (m
  // minimized), T the taskbar, P Progman, W a WorkerW of Explorer.
  public static string Order() {
    var sb = new StringBuilder(); IntPtr shell = GetShellWindow();
    EnumProc cb = (h, l) => {
      string cls = Cls(h);
      bool vis = IsWindowVisible(h);
      int c; bool cloaked = DwmGetWindowAttribute(h, 14, out c, 4) == 0 && c != 0;
      bool top = (GetWindowLong(h, -20) & 8) != 0;
      if (cls == "PecoFence.GrabEdge") { sb.Append(!vis ? 'x' : cloaked ? 'c' : top ? 'G' : 'g'); return true; }
      if (!vis || cloaked) return true;
      if (cls == "PecoFence.Fence") sb.Append(top ? 'F' : 'f');
      else if (cls == "PecoFence.Shadow") sb.Append(top ? 'S' : 's');
      else if (h == shell) sb.Append('P');
      else if (cls == "WorkerW") sb.Append('W');
      else if (cls == "Shell_TrayWnd") sb.Append('T');
      else if (cls == "Notepad") sb.Append(IsIconic(h) ? 'm' : 'A');
      return true;
    };
    EnumWindows(cb, IntPtr.Zero); GC.KeepAlive(cb);
    return sb.ToString();
  }
  // How many strip windows that take the pointer stand above the other program's window.
  public static int Over(string order) {
    int a = order.IndexOf('A'); if (a < 0) return -1;
    int n = 0; for (int i = 0; i < a; i++) if (order[i] == 'g' || order[i] == 'G') n++;
    return n;
  }
  // The pointer's shape now: "we" the left-right resize arrow, "arrow", "ibeam", or its handle.
  public static string Pointer() {
    var c = new CURSORINFO(); c.cb = Marshal.SizeOf(typeof(CURSORINFO)); GetCursorInfo(ref c);
    if (c.cursor == LoadCursorW(IntPtr.Zero, (IntPtr)32644)) return "we";
    if (c.cursor == LoadCursorW(IntPtr.Zero, (IntPtr)32512)) return "arrow";
    if (c.cursor == LoadCursorW(IntPtr.Zero, (IntPtr)32513)) return "ibeam";
    return c.cursor.ToString();
  }
}
'@
function EgNotepad() { return [G]::FindWindowW('Notepad', [NullString]::Value) }
function EgWin($left) { return @([W]::Tops('PecoFence.Fence')) | Where-Object { (Rect $_).L -eq $left } | Select-Object -First 1 }
# Two fresh fences on the bare desktop, a maximized Notepad over them.
function EgFresh() {
  CloseMenus
  Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force
  Start-Sleep -Milliseconds 400
  [void](ClearFences)
  Pf fence create --title 'Edge' --rect '420,160,320,240' | Out-Null
  Pf fence create --title 'Other' --rect '900,420,300,220' | Out-Null
  Start-Sleep -Milliseconds 1500
  $script:EgH = EgWin 420
  Start-Process notepad.exe; Start-Sleep -Seconds 2
  [void][Eg]::ShowWindow((EgNotepad), 3); Start-Sleep -Milliseconds 800
  [G]::MoveTo(800, 700); Start-Sleep -Milliseconds 300
}
function EgBack() { Chord 0x12 0x09; Start-Sleep -Milliseconds 1500 }
# The three looks, 1.5 s after the other program came back and once more 4 s later.
function EgLook($what) {
  foreach ($when in 'at once', '4 s later') {
    if ($when -ne 'at once') { Start-Sleep -Seconds 4 }
    $r = Rect $script:EgH
    $o = [Eg]::Order(); $n = [Eg]::Over($o)
    $x = $r.L - 2; $y = [int](($r.T + $r.B) / 2)
    $cls = [W]::RootClassAt($x, $y)
    [G]::MoveTo($x + 30, $y); Start-Sleep -Milliseconds 150
    [G]::MoveTo($x, $y); Start-Sleep -Milliseconds 350
    $ptr = [Eg]::Pointer()
    if ($cls -eq 'PecoFence.GrabEdge' -or $ptr -eq 'we') { Shot "strip-over-notepad-$($script:EgN)"; $script:EgN++ }
    MDown; Start-Sleep -Milliseconds 80
    foreach ($s in 1..6) { [G]::MoveTo($x - 6 * $s, $y); Start-Sleep -Milliseconds 25 }
    MUp; Start-Sleep -Milliseconds 500
    $r2 = Rect $script:EgH
    $same = ($r2.L -eq $r.L -and $r2.R -eq $r.R -and $r2.T -eq $r.T -and $r2.B -eq $r.B)
    Check "$what, $($when): no strip takes the pointer over the other program's window" ($n -eq 0 -and $cls -eq 'Notepad' -and $ptr -ne 'we' -and $same) "strips above Notepad: $n; 2 px outside the fence's left edge: $cls, pointer $ptr; the fence after a press and drag there: $($r.L),$($r.T),$($r.R),$($r.B) -> $($r2.L),$($r2.T),$($r2.R),$($r2.B); order $o"
  }
}
# What a person does to a fence that floats above the other programs: $what is 2 to 5 as in the header.
function EgTouch($what) {
  $r = Rect $script:EgH
  switch ($what) {
    2 { DragTo ($r.R - 2) ($r.T + 120) ($r.R + 40) ($r.T + 120) }
    3 { DragTo ($r.L + 100) ($r.T + 12) ($r.L + 160) ($r.T + 42) }
    4 { Pf fence roll Edge | Out-Null; Start-Sleep -Milliseconds 900; Pf fence unroll Edge | Out-Null }
    5 { Pf fence create --title 'Made' --rect '420,480,300,200' | Out-Null }
  }
  Start-Sleep -Milliseconds 1200
}
$names = @{ 1 = 'hidden fences shown again'; 2 = 'a fence resized by its edge'; 3 = 'a fence moved by its title'; 4 = 'a fence rolled up and opened'; 5 = 'a new fence made' }
if (-not $Part) { $Part = 'ABCD' }
$script:EgN = 0
# An RDP session shows only an outline while a window is sized: full window drag on.
[void][G]::SystemParametersInfoW(0x25, 1, [NullString]::Value, 3)
PfStart
Start-Sleep -Seconds 5

Case 'setup'
EgFresh
[void][Eg]::ShowWindow((EgNotepad), 6); Start-Sleep -Milliseconds 800
$r = Rect $script:EgH
$bare = [W]::RootClassAt($r.L - 2, [int](($r.T + $r.B) / 2))
Check 'on the bare desktop the point 2 px outside the left edge is the strip' ($bare -eq 'PecoFence.GrabEdge') "$bare; order $([Eg]::Order())"

if ($Part -match 'A') {
  Case 'A Windows shows the desktop'
  foreach ($t in 1..5) {
    EgFresh
    if ($t -eq 1) { Pf fence hide-all | Out-Null; Start-Sleep -Milliseconds 1200 }
    Chord 0x5B 0x44; Start-Sleep -Milliseconds 2000
    if ($t -eq 1) { Pf fence show-all | Out-Null; Start-Sleep -Milliseconds 1500 } else { EgTouch $t }
    Log "A$t while the fences float: $([Eg]::Order())"
    EgBack
    EgLook "A$t $($names[$t])"
  }
}

if ($Part -match 'B') {
  Case 'B a Peek'
  foreach ($t in 2..5) {
    EgFresh
    PeekKey; Start-Sleep -Milliseconds 2000
    EgTouch $t
    Log "B$t during the Peek: $([Eg]::Order())"
    [G]::Press(0x1B); Start-Sleep -Milliseconds 1500
    if ((Fg) -notmatch '^Notepad') { [void][Eg]::SetForegroundWindow((EgNotepad)); Start-Sleep -Milliseconds 800 }
    EgLook "B$t $($names[$t])"
  }
}

if ($Part -match 'C') {
  Case 'C a docked fence in front for a hover'
  EgFresh
  [void][Eg]::ShowWindow((EgNotepad), 6); Start-Sleep -Milliseconds 600
  Pf fence dock-top Edge | Out-Null; Start-Sleep -Milliseconds 1800
  $known = "$((PfJson fence get Edge) | ConvertTo-Json -Depth 3)" -match 'raiseOnHover'
  if (-not $known) {
    Log 'this build has no raiseOnHover: part C is skipped'
  } else {
    Pf fence set Edge raiseOnHover true | Out-Null
    $script:EgH = @([W]::Tops('PecoFence.Fence')) | Where-Object { (Rect $_).T -eq 0 } | Select-Object -First 1
    $r = Rect $script:EgH
    # The other program's window under the docked fence's title row, which stays free for the hover.
    [void][Eg]::ShowWindow((EgNotepad), 1); [void][L]::MoveWindow((EgNotepad), ($r.L - 120), ($r.B + 20), 700, 500, $true)
    [void][Eg]::SetForegroundWindow((EgNotepad)); Start-Sleep -Milliseconds 800
    ParkMouse 1200 820; Start-Sleep -Milliseconds 600
    $raises = 0; $worst = 0; $seen = ''
    foreach ($round in 1..5) {
      $before = LogCount 'docked fence raised above the windows for a hover'
      [G]::MoveTo($r.L + 100, $r.T + 18); Start-Sleep -Milliseconds 300; [G]::MoveTo($r.L + 102, $r.T + 18)
      Start-Sleep -Milliseconds 1600
      if ((LogCount 'docked fence raised above the windows for a hover') -gt $before) { $raises++ }
      $open = [Eg]::Order()
      ParkMouse 1200 820
      # The fence rolls up and goes back to the desktop: the strips are put around it again meanwhile.
      Start-Sleep -Milliseconds 2500
      $o = [Eg]::Order(); $n = [Eg]::Over($o)
      if ($n -gt $worst) { $worst = $n }
      $seen += " $($round): open $open, after $o"
    }
    Check 'C the fence came in front of the other program for each of the five hovers' ($raises -eq 5) "raised $raises of 5"
    Check 'C after each hover no strip stands above the other program''s window' ($worst -eq 0) "most strips above Notepad after a hover: $worst; orders$seen"
  }
}

if ($Part -match 'D') {
  Case 'D a live wallpaper player''s window in the wallpaper layer'
  $exe = "$PfRun\pflive.exe"
  $cp = New-Object System.CodeDom.Compiler.CompilerParameters
  $cp.GenerateExecutable = $true; $cp.OutputAssembly = $exe
  $cp.CompilerOptions = '/target:winexe /win32manifest:C:\pf\kit\assets\live-wallpaper-standin.manifest'
  [void]$cp.ReferencedAssemblies.Add('System.dll')
  Add-Type -TypeDefinition (Get-Content 'C:\pf\kit\assets\live-wallpaper-standin.cs' -Raw) -CompilerParameters $cp
  Start-Process $exe -ArgumentList '--log', "$PfRun\pflive.log"
  $found = PfWaitLog 'live wallpaper found' 30
  Check 'D PecoFence found the player''s window' ([bool]$found) "$found"
  EgFresh
  Pf fence hide-all | Out-Null; Start-Sleep -Milliseconds 1200
  Chord 0x5B 0x44; Start-Sleep -Milliseconds 2000
  Pf fence show-all | Out-Null; Start-Sleep -Milliseconds 1500
  Log "D while the fences float: $([Eg]::Order())"
  EgBack
  EgLook 'D hidden fences shown again'
  $quit = New-Object Threading.EventWaitHandle($false, 'ManualReset', 'Local\PfLiveQuit'); [void]$quit.Set()
  Start-Sleep -Milliseconds 800
  Get-Process pflive -ErrorAction SilentlyContinue | Stop-Process -Force
}

Case 'cleanup'
Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force
[void][G]::SystemParametersInfoW(0x25, 0, [NullString]::Value, 3)
