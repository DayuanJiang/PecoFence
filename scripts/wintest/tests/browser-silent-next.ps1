# Settings and the smart fence editor closed or minimized while their browser gives no answer: what comes next.
# The window goes out of sight at once and is closed or minimized when the browser answers (browser-silent.ps1 has
# the times of that). Here every msedgewebview2.exe is suspended for 3 to 8 seconds, and:
#   A  the next click on a fence is handled at once: Windows joins the input of PecoFence and of the browser while
#      the browser's window is inside Settings, and a right-click on an icon stood until the browser went on
#   B  opened again, or brought back after a minimize, the page has the keyboard again
#   C  the editor closed by its own cancel button: no wait either
#   D  the browser silent at the end of the wait for the page, the window opened again: the next close tells the page
#      again to finish a name that is being typed
#   E  a browser that never answers is ended, and none is started again for a window that is closed
#   F  the editor closed while Settings is open: the page of Settings keeps the keyboard
#   G  PecoFence ends while Settings is open and an open waits in a box of Windows: no wait for the browser
# The build before (404d36951) fails A, C, D, E and G. Without --var Part all of them run.
trap { PfTrap $_; continue }
if (-not (Get-Variable Part -ErrorAction SilentlyContinue)) { $Part = 'ABCDEFG' }
Add-Type @'
using System; using System.Collections.Generic; using System.Diagnostics; using System.Runtime.InteropServices; using System.Threading; using System.Text;
public static class Sc {
  [DllImport("kernel32.dll")] static extern IntPtr OpenProcess(uint access, bool inherit, int pid);
  [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
  [DllImport("ntdll.dll")] static extern int NtSuspendProcess(IntPtr h);
  [DllImport("ntdll.dll")] static extern int NtResumeProcess(IntPtr h);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern bool IsWindow(IntPtr h);
  [DllImport("user32.dll")] static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, int dx, int dy, uint d, UIntPtr e);
  [DllImport("user32.dll")] public static extern bool ShowWindowAsync(IntPtr h, int cmd);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr FindWindowExW(IntPtr p, IntPtr a, string c, string t);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
  [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr h, int a, out int v, int n);
  [StructLayout(LayoutKind.Sequential)] struct GTI { public int size, flags; public IntPtr active, focus, capture, menu, move, caret; public int l, t, r, b; }
  [DllImport("user32.dll")] static extern bool GetGUIThreadInfo(uint t, ref GTI g);
  static readonly List<IntPtr> held = new List<IntPtr>();
  static List<IntPtr> ready = new List<IntPtr>();
  // Opens the browser processes ahead, so that the suspension itself takes no time.
  public static void Prepare() { ready = new List<IntPtr>(); foreach (var p in Process.GetProcessesByName("msedgewebview2")) { var h = OpenProcess(0x0800, false, p.Id); if (h != IntPtr.Zero) ready.Add(h); } }
  public static void Suspend() { foreach (var h in ready) { NtSuspendProcess(h); held.Add(h); } ready = new List<IntPtr>(); }
  public static void SuspendOne(uint pid) { var h = OpenProcess(0x0800, false, (int)pid); if (h != IntPtr.Zero) { NtSuspendProcess(h); held.Add(h); } }
  public static IntPtr Own(int pid) { return OpenProcess(0x0800, false, pid); }
  public static void Hold(IntPtr p) { NtSuspendProcess(p); }
  public static void Go(IntPtr p) { NtResumeProcess(p); CloseHandle(p); }
  public static void Resume() { foreach (var h in held) { NtResumeProcess(h); CloseHandle(h); } held.Clear(); }
  public static string State(IntPtr h) { if (!IsWindow(h)) return "gone"; if (!IsWindowVisible(h)) return "hidden"; int v; DwmGetWindowAttribute(h, 14, out v, 4); return v != 0 ? "out of sight" : IsIconic(h) ? "minimized" : "in sight"; }
  // The class of the window that has the keyboard.
  public static string Keys() { var g = new GTI(); g.size = Marshal.SizeOf(typeof(GTI)); GetGUIThreadInfo(0, ref g); var s = new StringBuilder(80); GetClassNameW(g.focus, s, 80); return s.ToString(); }
  public static bool Hidden(IntPtr h, int ms) { var sw = Stopwatch.StartNew(); while (sw.ElapsedMilliseconds < ms) { if (!IsWindowVisible(h)) return true; } return false; }
  // Milliseconds until a menu of the process is on screen, or -1.
  public static int Menu(int pid, int ms) {
    var sw = Stopwatch.StartNew();
    while (sw.ElapsedMilliseconds < ms) {
      IntPtr h = IntPtr.Zero;
      while ((h = FindWindowExW(IntPtr.Zero, h, "#32768", null)) != IntPtr.Zero) { uint p; GetWindowThreadProcessId(h, out p); if (p == pid && IsWindowVisible(h)) return (int)sw.ElapsedMilliseconds; }
      Thread.Sleep(2);
    }
    return -1;
  }
}
'@
. C:\pf\kit\user.ps1
$SETTINGS = 'PecoFence.Settings'; $EDITOR = 'PecoFence.SmartEditor'
function PfBg() { Start-Process "$PfApp\pecofence-cli.exe" -ArgumentList @($args | ForEach-Object { "$_" }) -WindowStyle Hidden | Out-Null }
function LogCount() { return @(Get-Content (PfLogPath) -Encoding UTF8 -ErrorAction SilentlyContinue).Count }
function LogSince($n, $regex) { return @(Get-Content (PfLogPath) -Encoding UTF8 -ErrorAction SilentlyContinue | Select-Object -Skip $n | Where-Object { $_ -match $regex }) }
function Win($cls) { return [G]::FindWindowW($cls, [NullString]::Value) }
function Ask($h, $msg, $w = 0) { [L]::PostMessageW($h, $msg, [IntPtr]$w, [IntPtr]::Zero) | Out-Null }
function WaitLog($n, $regex, $ms = 20000) { $sw = [Diagnostics.Stopwatch]::StartNew(); while ($sw.ElapsedMilliseconds -lt $ms -and -not @(LogSince $n $regex).Count) { Start-Sleep -Milliseconds 100 } }
function OpenSettings() { $n = LogCount; PfBg settings open-ui; WaitLog $n 'settings: page drawn'; Start-Sleep -Milliseconds 1500; return (Win $SETTINGS) }
function OpenEditor() { $n = LogCount; $m = TrayMenu; MenuPick '^New smart fence' $m | Out-Null; WaitLog $n 'smart fence editor: page ready'; Start-Sleep -Milliseconds 1500; return (Win $EDITOR) }
function Stood($n) { $z = @(LogSince $n 'UI thread responding again' | ForEach-Object { if ($_ -match ' ms=(\d+)') { [int]$Matches[1] } }); return [int](($z | Measure-Object -Maximum).Maximum) }
function Gone($h, $ms) { $sw = [Diagnostics.Stopwatch]::StartNew(); while ($sw.ElapsedMilliseconds -lt $ms -and [Sc]::State($h) -ne 'gone') { Start-Sleep -Milliseconds 30 }; return ([Sc]::State($h) -eq 'gone') }

# The clicks go to the first icon of Programs. Windows Server 2022 has no shortcut on its desktop.
if (-not (Get-ChildItem "$env:PUBLIC\Desktop\*.lnk", "$PfDesk\*.lnk" -ErrorAction SilentlyContinue)) { DeskLink 'Notepad.lnk' | Out-Null }
PfStart -Lang ''; Start-Sleep -Seconds 5
Pf settings set featureTips false | Out-Null
$id = @(Get-Process pecofence)[0].Id
# The menu once before, so that its helper is warm.
[G]::RClick(1392, 84); Log "the menu of an icon with no window open: after $([Sc]::Menu($id, 6000)) ms"; CloseMenus; [G]::MoveTo(1100, 780)
Check 'the menu is an icon''s, not that of the empty fence' (@(LogSince 0 'fence menu built').Count -eq 0) "lines 'fence menu built': $(@(LogSince 0 'fence menu built').Count)"

if ($Part -match 'A') {
  foreach ($how in 'close', 'close, a click on the desktop', 'close, a click on the taskbar', 'minimize') {
    Case "A $how while the browser gives no answer, then a right-click on an icon of a fence"
    $h = OpenSettings; $n = LogCount
    PfStallBegin 'every browser process is suspended'
    [Sc]::Prepare(); [Sc]::Suspend(); $sw = [Diagnostics.Stopwatch]::StartNew()
    if ($how -match '^close') { Ask $h 0x10 } else { Ask $h 0x112 0xF020 }
    Start-Sleep -Milliseconds 300; $was = [Sc]::State($h)
    if ($how -match 'desktop') { [G]::Click(1100, 800) } elseif ($how -match 'taskbar') { [G]::Click(1200, 880) }
    Start-Sleep -Milliseconds 200
    [G]::RClick(1392, 84); $menu = [Sc]::Menu($id, [int](3000 - $sw.ElapsedMilliseconds))
    [Sc]::Resume(); PfStallEnd
    if ($menu -lt 0) { [Sc]::Menu($id, 3000) | Out-Null }
    CloseMenus; $gone = Gone $h 2000; $stood = Stood $n
    Check 'the menu comes within a second while the browser is still silent, and nothing waits for it' ($was -eq 'out of sight' -and $menu -ge 0 -and $menu -lt 1000 -and $stood -eq 0) "Settings after 0.3 s: $was; the menu after $menu ms (-1: not before the browser went on); the UI thread stood $stood ms"
    if ($how -match '^close') { Check 'Settings is gone once the browser answers' $gone "Settings: $([Sc]::State($h))" }
    else {
      Check 'Settings is minimized once the browser answers' ([Sc]::State($h) -eq 'minimized') "Settings: $([Sc]::State($h))"
      if ($Part -match 'B') {
        [Sc]::ShowWindowAsync($h, 9) | Out-Null; Start-Sleep -Milliseconds 300; [G]::SetForegroundWindow($h) | Out-Null; Start-Sleep -Milliseconds 900
        Check 'B brought back, its page has the keyboard' ([Sc]::State($h) -eq 'in sight' -and [Sc]::Keys() -match '^Chrome_') "Settings: $([Sc]::State($h)); the keyboard is in: $([Sc]::Keys())"
      }
      Ask $h 0x10; Gone $h 3000 | Out-Null
    }
  }
}

if ($Part -match 'B') {
  Case 'B closed while the browser gives no answer, and opened again'
  $h = OpenSettings; $n = LogCount; $before = [Sc]::Keys(); $r = Rect $h
  PfStallBegin 'every browser process is suspended'
  [Sc]::Prepare(); [Sc]::Suspend(); Ask $h 0x10; Start-Sleep -Milliseconds 500; $was = [Sc]::State($h)
  PfBg settings open-ui; Start-Sleep -Milliseconds 1200; $again = [Sc]::State($h)
  [Sc]::Resume(); PfStallEnd; Start-Sleep -Milliseconds 1200
  Check 'it is back before the browser answers, and its page has the keyboard' ($was -eq 'out of sight' -and $again -eq 'in sight' -and [Sc]::State($h) -eq 'in sight' -and [Sc]::Keys() -match '^Chrome_') "after the close: $was; opened again: $again; the keyboard was in $before and is in $([Sc]::Keys()); the UI thread stood $(Stood $n) ms"
  # Ctrl+F puts the keyboard into the page's search box: the picture shows what was typed.
  [G]::Click($r.L + 500, $r.T + 300); Start-Sleep -Milliseconds 400
  [G]::KeyDown(0x11); [G]::Press(0x46); [G]::KeyUp(0x11); Start-Sleep -Milliseconds 400; [G]::Type('icon'); Start-Sleep -Milliseconds 900; Shot 'B-typed'
  Ask $h 0x10; Check 'the next close takes it' (Gone $h 3000) "Settings: $([Sc]::State($h))"
}

if ($Part -match 'C') {
  Case "C the editor closed by its cancel button as the browser stops answering"
  # PecoFence itself is held for a moment, so that the page's message is out before the browser is suspended.
  $h = OpenEditor; $r = Rect $h; $n = LogCount
  PfStallBegin 'PecoFence, then every browser process is suspended'
  [Sc]::Prepare()
  # The cancel button: pressed first, let go while PecoFence is held (Esc is handed to PecoFence before the page has it).
  [G]::MoveTo($r.R - 176, $r.B - 34); Start-Sleep -Milliseconds 300; [Sc]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 150
  $own = [Sc]::Own($id); [Sc]::Hold($own); [Sc]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 300
  [Sc]::Suspend(); [Sc]::Go($own); $sw = [Diagnostics.Stopwatch]::StartNew(); while ($sw.ElapsedMilliseconds -lt 500 -and [Sc]::State($h) -eq 'in sight') { Start-Sleep -Milliseconds 5 }
  $at = [int]$sw.ElapsedMilliseconds; $s = [Sc]::State($h); $res = [IntPtr]::Zero; $ctl = [G]::FindWindowW('PecoFence.Control', [NullString]::Value)
  $sw.Restart(); [G]::SendMessageTimeoutW($ctl, 0, [IntPtr]0, [IntPtr]0, 0, 5000, [ref]$res) | Out-Null; $answer = [int]$sw.ElapsedMilliseconds
  $asked = @(LogSince $n 'smart fence editor closed').Count
  [Sc]::Resume(); PfStallEnd; $gone = Gone $h 2500
  if ($asked -eq 0 -and [Environment]::OSVersion.Version.Build -lt 22000) { Log 'the cancel button was not handled before the browser was suspended (2 of 2 on Server 2022): not judged here' }
  else { Check 'the editor closed by its page is out of sight at once, and nothing waits for the browser' ($asked -eq 1 -and $s -eq 'out of sight' -and $answer -lt 300) "closed by its page: $asked; $s after $at ms; PecoFence answered after $answer ms" }
  Check 'the editor is gone once the browser answers' $gone "the editor: $([Sc]::State($h))"
  $h = OpenEditor; Check 'the next editor opens, with its page' ([Sc]::State($h) -eq 'in sight' -and [Sc]::Keys() -match '^Chrome_') "the editor: $([Sc]::State($h)); the keyboard is in $([Sc]::Keys())"
  Ask $h 0x10; Gone $h 3000 | Out-Null
}

if ($Part -match 'D') {
  Case 'D the browser silent at the end of the wait for the page, the window opened again and closed again'
  $met = $false
  foreach ($try in 1..5) {
    $h = OpenSettings; $n = LogCount
    PfStallBegin 'every browser process is suspended'
    # The page's own process is held first, so that its answer to the close stays out.
    foreach ($p in @(Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" | Where-Object { $_.CommandLine -match '--type=renderer' })) { [Sc]::SuspendOne($p.ProcessId) }
    [Sc]::Prepare(); Ask $h 0x10; $hid = [Sc]::Hidden($h, 2000); Start-Sleep -Milliseconds 300; [Sc]::Suspend()
    Start-Sleep -Milliseconds 1500; $waits = @(LogSince $n 'while the browser gives no answer').Count
    PfBg settings open-ui; Start-Sleep -Milliseconds 900
    [Sc]::Resume(); PfStallEnd; Start-Sleep -Milliseconds 1500; $back = [Sc]::State($h)
    $m = LogCount; Ask $h 0x10; $gone = Gone $h 3000; $told = @(LogSince $m 'hidden while the page finishes its edit').Count
    Log "try $($try): hidden $hid, put off $waits, back $back, told $told, gone $gone"
    if ($waits -and $back -eq 'in sight') { $met = $true; Check 'the next close tells the page to finish what is being typed' ($told -eq 1 -and $gone) "told: $told; gone: $gone"; break }
  }
  Check 'the browser was silent at the end of the wait' $met
}

if ($Part -match 'E') {
  Case 'E closed, and the browser never answers'
  $h = OpenSettings; $n = LogCount
  PfStallBegin 'every browser process is suspended'
  [Sc]::Prepare(); [Sc]::Suspend(); $sw = [Diagnostics.Stopwatch]::StartNew(); Ask $h 0x10
  $gone = Gone $h 12000; $at = [int]$sw.ElapsedMilliseconds
  Start-Sleep -Seconds 3; [Sc]::Resume(); PfStallEnd; Start-Sleep -Seconds 1
  $ended = @(LogSince $n 'browser process ended: it gave no answer').Count; $new = @(LogSince $n 'WebView2 controller ready').Count
  Check 'the browser is ended, the window goes, and no new browser is started for it' ($gone -and $ended -eq 1 -and $new -eq 0) "gone: $gone after $at ms; ended: $ended; new pages made: $new; lines about the wait: $(@(LogSince $n 'while the browser gives no answer').Count)"
  $h = OpenSettings; Check 'Settings opens again with its page' ([Sc]::State($h) -eq 'in sight') "Settings: $([Sc]::State($h))"
  Ask $h 0x10; Gone $h 3000 | Out-Null
}

if ($Part -match 'F') {
  Case 'F the editor closed while Settings is open and the browser gives no answer'
  $h = OpenSettings; $e = OpenEditor; $n = LogCount
  PfStallBegin 'every browser process is suspended'
  [Sc]::Prepare(); [Sc]::Suspend(); Ask $e 0x10; Start-Sleep -Milliseconds 1500; $was = [Sc]::State($e)
  [Sc]::Resume(); PfStallEnd; $gone = Gone $e 2500; $r = Rect $h
  [G]::Click($r.L + 500, $r.T + 300); Start-Sleep -Milliseconds 600
  Check 'the editor goes, and the page of Settings has the keyboard after a click' ($was -eq 'out of sight' -and $gone -and [Sc]::Keys() -match '^Chrome_') "the editor: $was, then gone: $gone; the keyboard is in $([Sc]::Keys()); the UI thread stood $(Stood $n) ms"
  Ask $h 0x10; Check 'and Settings closes' (Gone $h 3000) "Settings: $([Sc]::State($h))"
}
Check 'PecoFence runs' (PfAlive)

if ($Part -match 'G') {
  Case 'G asked to end while Settings is open, an open waits for an answer in a box of Windows, and the browser gives none'
  # The process then outlives its windows by up to 10 s, and closed Settings first.
  $marked = DeskLink 'sc marked.lnk'; Set-Content -LiteralPath $marked -Stream Zone.Identifier -Value "[ZoneTransfer]`r`nZoneId=3"
  ClearFences; Pf fence create --title SC --rect '60,560,300,220' | Out-Null; Start-Sleep -Seconds 1
  Pf item move --glob 'sc marked*' --to SC | Out-Null; Start-Sleep -Milliseconds 2500
  $h = OpenSettings; $n = LogCount; $p = ItemPt 'SC' 'sc marked'
  DoubleClick $p[0] $p[1]; $box = WaitWin '#32770' 8; Start-Sleep -Milliseconds 500
  $proc = Get-Process pecofence | Select-Object -First 1; $null = $proc.Handle
  PfStallBegin 'every browser process is suspended'
  [Sc]::Prepare(); [Sc]::Suspend(); $res = [IntPtr]::Zero; $ctl = [G]::FindWindowW('PecoFence.Control', [NullString]::Value); $sw = [Diagnostics.Stopwatch]::StartNew()
  [G]::SendMessageTimeoutW($ctl, 0x11, [IntPtr]0, [IntPtr]1, 2, 200, [ref]$res) | Out-Null
  [G]::SendMessageTimeoutW($ctl, 0x16, [IntPtr]1, [IntPtr]1, 2, 200, [ref]$res) | Out-Null
  WaitLog $n 'exit: the pipe, the hooks and the windows' 8000; $line = @(LogSince $n 'exit: the pipe, the hooks and the windows')[0]
  $ms = if ($line -match ' ms=(\d+)') { [int]$Matches[1] } else { -1 }; $s = [Sc]::State($h)
  if ($box -ne [IntPtr]::Zero) { [L]::PostMessageW($box, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null }
  $ended = $proc.WaitForExit(12000); $all = [int]$sw.ElapsedMilliseconds
  [Sc]::Resume(); PfStallEnd; Start-Sleep -Seconds 2
  Check 'the windows of PecoFence go without a wait for the browser' ($box -ne [IntPtr]::Zero -and $ms -ge 0 -and $ms -lt 500 -and $s -ne 'in sight') "the box of Windows: $box; the end of the windows took $ms ms; Settings: $s; $($line -replace '^\S+\s+\S+\s+', '')"
  Check 'and the process ends' ($ended -and $proc.ExitCode -eq 0) "ended: $ended after $all ms; exit code $(if ($ended) { $proc.ExitCode })"
  Remove-Item -LiteralPath $marked -Force -ErrorAction SilentlyContinue
}
if (PfAlive) { PfQuit }
