# GitHub #273 ("a folder opens a window that may appear behind the fences", a remark in a wish,
# 0.5.1). Someone opens a folder from a fence and presses on a fence once more before its window
# comes (a second click because nothing seemed to happen). Windows then refuses the window the
# foreground, reports the request as a foreground event all the same, and shows the window later
# at the bottom of the windows: under every fence. 0.5.6 found it there at its next anchor check
# (0.4 to 1.2 s later in these trials, 2 s at most); in a Peek the Peek stayed over the window,
# dimmed behind the fences, until it was ended by hand.
# It needs a folder window of another process than the desktop's (the desktop's own Explorer gets
# the foreground whatever was pressed since): Explorer's "Launch folder windows in a separate
# process", which these steps switch on, or any program started from a fence.
# The rig: that process is ended before each open, so each open starts explorer.exe anew, and it
# is held (suspended) for 1.2 s when Windows reports its window's request for the foreground: a
# PC on which the window shows that much later. A thread samples for 3 s where the folder window
# stands: shown or not, how many fences are above it in the z-order, how many of those lie over
# it, which window has the foreground.
#   A  one more press on a fence after the open (a third click on the icon, a click on the
#      fence's empty part, a click on another fence, a press held on another icon, a click after
#      Enter): no fence lies over the window for more than 200 ms, and the log names the request
#      and the look that found the window. The window does not get the foreground: Windows'
#      rule, and PecoFence passes the foreground on only under show desktop (GitHub #339).
#   B  the same from a Peek: the Peek ends as with any open and the window stands above the
#      fences (it is in front about a second later, when the open's hidden owner is gone)
#   C  no other press: the window is in front as it shows (as before)
#   run.sh --var HoldMs=600 holds the process that long; --var Only=A1,B1 runs those trials
Add-Type -ReferencedAssemblies System.Drawing @'
using System; using System.Collections.Generic; using System.Diagnostics; using System.Drawing; using System.Drawing.Imaging; using System.Runtime.InteropServices; using System.Text; using System.Threading;
public static class Fb273 {
  delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc f, IntPtr l);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", EntryPoint = "GetWindowLongW")] static extern int GetWindowLong(IntPtr h, int i);
  [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr h, uint f);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr h, int a, out int v, int s);
  [DllImport("winmm.dll")] static extern uint timeBeginPeriod(uint ms);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] static extern IntPtr GetShellWindow();
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr SendMessageTimeoutW(IntPtr h, uint m, IntPtr w, string l, uint f, uint t, out IntPtr r);
  [DllImport("ntdll.dll")] static extern int NtSuspendProcess(IntPtr h);
  [DllImport("ntdll.dll")] static extern int NtResumeProcess(IntPtr h);
  [DllImport("kernel32.dll")] static extern IntPtr OpenProcess(uint access, bool inherit, uint id);
  [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
  [DllImport("user32.dll")] static extern int GetSystemMetrics(int i);
  delegate void WinEventProc(IntPtr hook, uint ev, IntPtr hwnd, int obj, int child, uint thread, uint time);
  [DllImport("user32.dll")] static extern IntPtr SetWinEventHook(uint min, uint max, IntPtr mod, WinEventProc f, uint pid, uint tid, uint flags);
  [DllImport("user32.dll")] static extern bool UnhookWinEvent(IntPtr h);
  [StructLayout(LayoutKind.Sequential)] struct MSG { public IntPtr h; public uint m; public IntPtr w, l; public uint t; public int x, y; }
  [DllImport("user32.dll")] static extern bool PeekMessageW(out MSG m, IntPtr h, uint a, uint b, uint r);
  [DllImport("user32.dll")] static extern IntPtr DispatchMessageW(ref MSG m);
  [DllImport("user32.dll")] static extern uint MsgWaitForMultipleObjects(uint n, IntPtr[] h, bool all, uint ms, uint mask);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  static string Cls(IntPtr h) { var s = new StringBuilder(128); GetClassNameW(h, s, 128); return s.ToString(); }
  static bool Cloaked(IntPtr h) { int c; return DwmGetWindowAttribute(h, 14, out c, 4) == 0 && c != 0; }
  public static int ShellPid() { uint p; GetWindowThreadProcessId(GetShellWindow(), out p); return (int)p; }
  // Explorer reads its settings again at this notice.
  public static void ShellStateChanged() { IntPtr r; SendMessageTimeoutW((IntPtr)0xFFFF, 0x1A, IntPtr.Zero, "ShellState", 2, 3000, out r); }
  // Top of the z-order first: the folder window (every trial begins with none), the fences
  // above it and how many of those lie over it, other windows of PecoFence above it (a Peek's
  // dimmer), the fences that are always on top (a Peek), the window in front.
  public static string Sig() {
    int fences = 0, top = 0, above = -1, over = -1, others = 0; bool shown = false;
    var rects = new List<RECT>();
    EnumProc cb = (h, l) => {
      if (!IsWindowVisible(h) || Cloaked(h)) return true;
      string c = Cls(h);
      if (c == "PecoFence.Fence") {
        fences++; if ((GetWindowLong(h, -20) & 8) != 0) top++;
        if (!shown) { RECT r; GetWindowRect(h, out r); rects.Add(r); }
        return true;
      }
      if (!shown && c.StartsWith("PecoFence.")) { others++; return true; }
      if (!shown && c == "CabinetWClass" && !IsIconic(h)) {
        shown = true; above = fences; over = 0;
        RECT t; GetWindowRect(h, out t);
        foreach (var r in rects) if (r.L < t.R && t.L < r.R && r.T < t.B && t.T < r.B) over++;
      }
      return true;
    };
    EnumWindows(cb, IntPtr.Zero); GC.KeepAlive(cb);
    var fg = GetAncestor(GetForegroundWindow(), 2);
    string fgs = fg == IntPtr.Zero ? "none" : Cls(fg) == "CabinetWClass" ? "FOLDER" : Cls(fg);
    return "shown=" + (shown ? 1 : 0) + " above=" + above + " over=" + over + " ours_above=" + (shown ? others : 0) + " fences=" + fences + " topmost=" + top + " fg=" + fgs;
  }
  static Thread th, hk; static volatile bool stop; static Stopwatch sw; static List<string> lines;
  // Hold > 0: a folder window's process that is not the desktop's is held that many ms from
  // the moment Windows reports its window's request for the foreground.
  public static int Hold = 0;
  // The screen is saved there once, 40 ms after a fence first lies over the shown window.
  public static string Grab = null;
  static void Add(string s) { lock (lines) lines.Add(sw.Elapsed.TotalMilliseconds.ToString("0.0") + " " + s); }
  public static void Start() {
    timeBeginPeriod(1);
    lines = new List<string>(); sw = Stopwatch.StartNew(); stop = false;
    bool held = false, grabbed = false;
    hk = new Thread(() => {
      WinEventProc cb = (hook, ev, hwnd, obj, child, thread, time) => {
        string c = Cls(hwnd); uint pid; GetWindowThreadProcessId(hwnd, out pid);
        Add("EV foreground " + c + " now=" + Cls(GetAncestor(GetForegroundWindow(), 2)));
        if (Hold <= 0 || held || c != "CabinetWClass" || pid == (uint)ShellPid()) return;
        held = true; int ms = Hold;
        var p = OpenProcess(0x0800, false, pid);
        if (p == IntPtr.Zero) return;
        NtSuspendProcess(p);
        Add("MARK folder process held for " + ms + " ms");
        var t = new Thread(() => { Thread.Sleep(ms); NtResumeProcess(p); CloseHandle(p); Add("MARK folder process goes on"); });
        t.IsBackground = true; t.Start();
      };
      var h1 = SetWinEventHook(3, 3, IntPtr.Zero, cb, 0, 0, 2);
      MSG m;
      while (!stop) {
        MsgWaitForMultipleObjects(0, null, false, 5, 0x4FF);
        while (PeekMessageW(out m, IntPtr.Zero, 0, 0, 1)) DispatchMessageW(ref m);
      }
      UnhookWinEvent(h1); GC.KeepAlive(cb);
    });
    hk.Start();
    th = new Thread(() => {
      string last = null;
      while (!stop) {
        string s = Sig();
        if (s != last) { Add(s); last = s; }
        if (Grab != null && !grabbed && s.StartsWith("shown=1") && !s.Contains(" over=0 ")) {
          grabbed = true; string to = Grab;
          var gt = new Thread(() => {
            Thread.Sleep(40);
            int w = GetSystemMetrics(0), h = GetSystemMetrics(1);
            using (var bmp = new Bitmap(w, h, PixelFormat.Format24bppRgb)) {
              using (var g = Graphics.FromImage(bmp)) g.CopyFromScreen(0, 0, 0, 0, new Size(w, h));
              bmp.Save(to, ImageFormat.Png);
            }
          });
          gt.IsBackground = true; gt.Start();
        }
        Thread.Sleep(1);
      }
      Add("END " + Sig());
    });
    th.Priority = ThreadPriority.AboveNormal; th.Start();
  }
  public static void Mark(string m) { Add("MARK " + m); }
  public static long Ms() { return sw.ElapsedMilliseconds; }
  public static string[] End() { stop = true; th.Join(); hk.Join(); return lines.ToArray(); }
}
'@

# From the sampler's lines, counted from the launch mark on: when the window showed, when it got
# the foreground (ms after it showed, -1 never), for how long fences that lie over it stood above
# it (in all, and the longest stretch), and the state at the end.
function Stats273($lines) {
  $rows = @(); $launch = 0.0
  foreach ($l in $lines) {
    $t, $rest = $l -split ' ', 2
    if ($rest -like 'MARK launch*') { $launch = [double]$t }
    if ($rest -like 'MARK*' -or $rest -like 'EV *') { continue }
    $rows += [pscustomobject]@{ t = [double]$t; sig = ($rest -replace '^END ', '') }
  }
  $shownAt = -1.0; $over = 0.0; $longest = 0.0; $run = 0.0; $fgAt = -1.0
  for ($i = 0; $i -lt $rows.Count - 1; $i++) {
    $s = $rows[$i].sig
    $a = [Math]::Max($rows[$i].t, $launch); $b = $rows[$i + 1].t
    if ($b -le $a) { continue }
    if ($s -notmatch 'shown=1') { $run = 0; continue }
    if ($shownAt -lt 0) { $shownAt = $a }
    $ov = 0; if ($s -match 'over=(\d+)') { $ov = [int]$Matches[1] }
    if ($ov -gt 0) { $over += $b - $a; $run += $b - $a; if ($run -gt $longest) { $longest = $run } } else { $run = 0 }
    if ($fgAt -lt 0 -and $s -match 'fg=FOLDER') { $fgAt = $a }
  }
  $end = $rows[-1].sig
  $endOver = 0; if ($end -match 'shown=1' -and $end -match 'over=(\d+)') { $endOver = [int]$Matches[1] }
  return [pscustomobject]@{
    shown = [int]$(if ($shownAt -lt 0) { -1 } else { $shownAt - $launch })
    fg = [int]$(if ($fgAt -lt 0 -or $shownAt -lt 0) { -1 } else { $fgAt - $shownAt })
    over = [int]$over; longest = [int]$longest; endOver = $endOver; end = $end
    asked = [bool](@($lines | Where-Object { $_ -match 'EV foreground CabinetWClass' }).Count)
  }
}

if (-not (Test-Path variable:HoldMs)) { $HoldMs = 1200 }
if (-not (Test-Path variable:Only)) { $Only = '' }
$script:Results = @()
function Mk() { [Fb273]::Mark('launch') }
function CloseFolders() {
  foreach ($w in @((New-Object -ComObject Shell.Application).Windows())) { try { $w.Quit() } catch { } }
  for ($i = 0; $i -lt 30 -and @([W]::Tops('CabinetWClass')).Count; $i++) { Start-Sleep -Milliseconds 100 }
}
# The folder windows' own processes (every explorer.exe but the desktop's): ended, so that the
# next open starts one anew. taskkill: Windows starts no shell in place of a process ended so.
function EndFolderProcesses() {
  $shell = [Fb273]::ShellPid()
  foreach ($p in @(Get-Process explorer -ErrorAction SilentlyContinue | Where-Object { $_.Id -ne $shell })) { & taskkill.exe /f /pid $p.Id 2>&1 | Out-Null }
  Start-Sleep -Milliseconds 600
}
$AdvKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced'
function SepProcess([int]$on) {
  Set-ItemProperty $AdvKey -Name SeparateProcess -Value $on -Type DWord
  [Fb273]::ShellStateChanged(); Start-Sleep -Milliseconds 800
}
function NewLines([int]$from, [string]$regex) { return @(Get-Content (PfLogPath) -Encoding UTF8 | Select-Object -Skip $from | Where-Object { $_ -match $regex }) }

# One open. $Open does the user's steps and calls Mk right before the input that opens.
# $Kind: 'press' (one more press on a fence: Windows refuses the window the foreground),
# 'peek' (the same from a Peek) or 'plain' (no other press).
function Trial([string]$Name, [string]$Kind, [scriptblock]$Open) {
  if ($Only -and (($Only -split ',') -notcontains $Name)) { return }
  trap { PfTrap $_; continue }
  CloseFolders; EndFolderProcesses
  ParkMouse 1400 700
  $log0 = @(Get-Content (PfLogPath) -Encoding UTF8).Count
  [Fb273]::Grab = "$PfShots\under-$Name.png"
  [Fb273]::Start()
  & $Open
  $t0 = [Fb273]::Ms()
  while ([Fb273]::Ms() - $t0 -lt 3000 + [Fb273]::Hold) { Start-Sleep -Milliseconds 50 }
  $lines = [Fb273]::End()
  $st = Stats273 $lines
  Log "---- trial $Name"
  foreach ($l in $lines) { Log "  z $l" }
  foreach ($l in (NewLines $log0 'fences covered|asked for the foreground while a window of ours|window of ours had it shows|foreground changed during peek|peek o|peek ending|peek kept' | Select-Object -First 12)) { Log "  app $($l.Substring(0, [Math]::Min(300, $l.Length)))" }
  $asked = (NewLines $log0 'asked for the foreground while a window of ours has it').Count
  $found = (NewLines $log0 'window of ours had it shows.*shows=true').Count
  $detail = "shown $($st.shown) ms after the input, foreground $($st.fg) ms after it showed; a fence over it for $($st.over) ms (longest $($st.longest) ms); at the end: $($st.end)"
  Log "RESULT $Name $detail; log lines: asked=$asked found=$found"
  $script:Results += "$Name shown=$($st.shown) fg=$($st.fg) over=$($st.over) longest=$($st.longest) endOver=$($st.endOver) asked=$asked found=$found"
  if ($Kind -eq 'plain') {
    Check "$($Name): with no other press the folder window is in front as it shows, above every fence" ($st.shown -ge 0 -and $st.longest -le 200 -and $st.endOver -eq 0 -and $st.end -match 'fg=FOLDER') $detail
  } else {
    Check "$($Name): Windows refused the folder window the foreground: it asked and is not in front as it shows (the trial is the case)" ($st.shown -ge 0 -and $st.asked -and ($st.fg -lt 0 -or $st.fg -gt 300)) "$detail; its request reported: $($st.asked)"
    Check "$($Name): no fence lies over the folder window for more than 200 ms, none at the end" ($st.shown -ge 0 -and $st.longest -le 200 -and $st.endOver -eq 0) $detail
    Check "$($Name): the log names the refused request and the look that found the window" ($asked -ge 1 -and $found -ge 1) "lines: request $asked, window found $found"
    if ($Kind -eq 'peek') {
      Check "$($Name): the Peek ended, as with any open from it" ($st.end -match 'topmost=0') "at the end: $($st.end)"
    }
  }
  if ([Fb273]::Sig() -match 'topmost=[1-9]') { [G]::Press(0x1B); Start-Sleep -Milliseconds 500 }
  CloseMenus
  CloseFolders
  Start-Sleep -Milliseconds 300
}

Case 'setup'
CloseWindows
$sepWas = (Get-ItemProperty $AdvKey -ErrorAction SilentlyContinue).SeparateProcess
New-Item -ItemType Directory -Force "$PfDesk\PF273 Alpha" | Out-Null
Set-Content "$PfDesk\PF273 Alpha\inside.txt" 'inside'
DeskFile 'zz.txt' | Out-Null
PfStart
Start-Sleep -Seconds 4
ClearFences | Out-Null
# Three fences that cover most of the screen; the bare desktop is left at the bottom right.
Pf fence create --title Run --rect '40,40,700,420' | Out-Null
Pf fence create --title Two --rect '780,40,780,420' | Out-Null
Pf fence create --title Three --rect '40,500,1100,330' | Out-Null
Start-Sleep -Seconds 3
foreach ($n in 'PF273 Alpha', 'zz.txt') { Pf item move (Join-Path $PfDesk $n) --to Run | Out-Null }
Pf fence set Run sort name | Out-Null
Start-Sleep -Seconds 2
$names = @(@(PfJson item list --fence Run) | Where-Object { $_ -and $_.name } | ForEach-Object { $_.name })
SepProcess 1
$a = ItemPt 'Run' 'PF273 Alpha'; $z = ItemPt 'Run' 'zz'
# One open before the trials: the first open after a start of PecoFence reaches Windows later
# than the next ones (the third click of A1 came before it once, and was no press after the open).
DblClick $a[0] $a[1]
for ($i = 0; $i -lt 50 -and -not @([W]::Tops('CabinetWClass')).Count; $i++) { Start-Sleep -Milliseconds 100 }
Start-Sleep -Milliseconds 800
$warm = @([W]::Tops('CabinetWClass')).Count
CloseFolders
[Fb273]::Hold = [int]$HoldMs
Shot 'layout'
Check 'setup: the fence Run holds the folder and the file; folder windows get a process of their own' ($names -contains 'PF273 Alpha' -and $names -contains 'zz' -and (Get-ItemProperty $AdvKey).SeparateProcess -eq 1 -and $warm -eq 1) "items: $($names -join ', '); SeparateProcess=$((Get-ItemProperty $AdvKey).SeparateProcess); folder windows after the first open: $warm"

Case 'A one more press on a fence after the open, the folder window comes late'
Trial 'A1-third-click' 'press' { Mk; DblClick $a[0] $a[1]; Nap 100; MDown; Nap 30; MUp; [Fb273]::Mark('click') }
Trial 'A2-fence-empty-part' 'press' { Mk; DblClick $a[0] $a[1]; Nap 60; [G]::MoveTo(400, 380); Nap 60; MDown; Nap 40; MUp; [Fb273]::Mark('click on the fence') }
Trial 'A3-other-fence' 'press' { Mk; DblClick $a[0] $a[1]; Nap 60; [G]::MoveTo(1000, 300); Nap 60; MDown; Nap 40; MUp; [Fb273]::Mark('click on another fence') }
Trial 'A4-press-held' 'press' { Mk; DblClick $a[0] $a[1]; Nap 60; [G]::MoveTo($z[0], $z[1]); Nap 60; MDown; [Fb273]::Mark('press'); Nap 1500; MUp; [Fb273]::Mark('release') }
Trial 'A5-enter-then-click' 'press' { [G]::Click($a[0], $a[1]); Start-Sleep -Milliseconds 700; [G]::MoveTo($z[0], $z[1]); Nap 80; Mk; [G]::Press(0x0D); Nap 60; MDown; Nap 30; MUp; [Fb273]::Mark('click') }

Case 'B the same from a Peek'
Trial 'B1-peek-third-click' 'peek' { PeekKey; Start-Sleep -Milliseconds 900; Mk; DblClick $a[0] $a[1]; Nap 100; MDown; Nap 30; MUp; [Fb273]::Mark('click') }

Case 'C no other press'
Trial 'C1-double-click' 'plain' { Mk; DblClick $a[0] $a[1] }
Trial 'C2-enter' 'plain' { [G]::Click($a[0], $a[1]); Start-Sleep -Milliseconds 700; Mk; [G]::Press(0x0D) }
Trial 'C3-peek-double-click' 'plain' { PeekKey; Start-Sleep -Milliseconds 900; Mk; DblClick $a[0] $a[1] }

Case 'end'
[Fb273]::Hold = 0
if ($null -eq $sepWas) { Remove-ItemProperty $AdvKey -Name SeparateProcess -ErrorAction SilentlyContinue; [Fb273]::ShellStateChanged() } else { SepProcess ([int]$sepWas) }
CloseFolders; EndFolderProcesses
foreach ($r in $script:Results) { Log "SUMMARY $r" }
Check 'every trial ran' ($script:Results.Count -eq $(if ($Only) { @($Only -split ',').Count } else { 9 })) "$($script:Results.Count) trials"
PfQuit
