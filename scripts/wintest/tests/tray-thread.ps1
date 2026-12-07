# Tray calls off the UI thread (2026-12-07). PecoFence adds, changes and removes its tray icon and
# shows its notices with Shell_NotifyIcon, and that call waits for Explorer's taskbar. A thread
# of its own makes those calls, in the order they were asked for, so the fences answer while the
# taskbar does not (on c3c2b6a3 the UI thread stood for as long as the taskbar: 425 ms in
# stress-fileops-L, 410 ms in smart-editor-B, each once). The steps stop the taskbar's thread on
# purpose and never PecoFence's: in parts N and S no stretch is marked for the guard, so a stall
# of PecoFence's UI thread fails the job. --var Part=N|S|Q|R (default all).
#   N  a notice asked for while the taskbar is stopped 3 s: the command line is answered
#      meanwhile, and the notice shows once the taskbar runs again.
#   S  a start while the taskbar is stopped 3 s: the fences are there in the usual time, the icon
#      comes once the taskbar runs again.
#   Q  a quit: the icon is out of the notification area when the process has ended; with the
#      taskbar stopped 6 s the end waits 2 s for it and no longer.
#   R  a start while there is no taskbar (Explorer ended): the add the taskbar did not take is
#      tried again, and the icon is there once Explorer runs.
trap { PfTrap $_; continue }
if (-not $Part) { $Part = 'NSQR' }

Add-Type @'
using System; using System.Threading; using System.Runtime.InteropServices;
public static class Tb {
  [DllImport("kernel32.dll")] static extern IntPtr OpenThread(uint a, bool i, uint id);
  [DllImport("kernel32.dll")] static extern uint SuspendThread(IntPtr h);
  [DllImport("kernel32.dll")] static extern uint ResumeThread(IntPtr h);
  [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
  [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
  [StructLayout(LayoutKind.Sequential)] public struct NII { public uint cbSize; public IntPtr hWnd; public uint uID; public Guid guidItem; }
  [StructLayout(LayoutKind.Sequential)] public struct R { public int L, T, R_, B; }
  [DllImport("shell32.dll")] static extern int Shell_NotifyIconGetRect(ref NII id, out R r);
  public static volatile bool Stopped;
  // The thread stops for ms and runs again, whatever the steps do meanwhile.
  public static bool Stop(uint tid, int ms) {
    var h = OpenThread(0x0002, false, tid); if (h == IntPtr.Zero) return false;
    Stopped = true;
    var t = new Thread(() => { SuspendThread(h); Thread.Sleep(ms); ResumeThread(h); CloseHandle(h); Stopped = false; });
    t.IsBackground = true; t.Start(); return true;
  }
  // A job that ended inside a stop leaves the thread stopped for good: runs it again; the
  // suspend count it had.
  public static int Thaw(uint tid) {
    var h = OpenThread(0x0002, false, tid); if (h == IntPtr.Zero) return -1;
    int first = -1; uint prev;
    do { prev = ResumeThread(h); if (first < 0) first = (int)prev; } while (prev > 1 && prev != 0xFFFFFFFF);
    CloseHandle(h); return first;
  }
  // Whether the icon of this window with this id is in the notification area (asks the taskbar).
  public static bool There(IntPtr hwnd, uint id) {
    var n = new NII(); n.cbSize = (uint)Marshal.SizeOf(typeof(NII)); n.hWnd = hwnd; n.uID = id;
    R r; return Shell_NotifyIconGetRect(ref n, out r) >= 0;
  }
}
'@
function TtTaskbarThread() { return [Th]::UiThread([G]::FindWindowW('Shell_TrayWnd', [NullString]::Value)) }
function TtThere() { return [Tb]::There([G]::FindWindowW('PecoFence.Control', [NullString]::Value), 1) }
# Waits until the icon is there; the milliseconds it took, -1 = never.
function TtWaitThere($sec = 8) {
  $sw = [Diagnostics.Stopwatch]::StartNew()
  while ($sw.Elapsed.TotalSeconds -lt $sec) { if (TtThere) { return [int]$sw.ElapsedMilliseconds }; Start-Sleep -Milliseconds 100 }
  return -1
}
function TtLogCount() { return @(Get-Content (PfLogPath) -Encoding UTF8).Count }
function TtLines($regex, $skip = 0) { return @(Get-Content (PfLogPath) -Encoding UTF8 | Select-Object -Skip $skip | Where-Object { $_ -match $regex }) }
# The tray thread's lines since log line $skip, as "call took_ms (queued_ms)".
function TtCalls($skip = 0) {
  return (@(TtLines 'tray: the taskbar answered' $skip | ForEach-Object { if ($_ -match 'what="?([^"]+)"? ok=(\w+) error=(\S+) queued_ms=(\d+) took_ms=(\d+)') { "$($Matches[1]) ok=$($Matches[2]) $($Matches[5]) ms (queued $($Matches[4]) ms)" } }) -join '; ')
}
# status asked again and again for $ms: the longest answer and how many. A command of the
# command line is posted to the UI thread, so it waits when that thread waits (a sent message is
# answered even inside Shell_NotifyIcon and is no measure).
function TtAnswers($ms) {
  $all = [Diagnostics.Stopwatch]::StartNew(); $max = 0; $n = 0
  while ($all.ElapsedMilliseconds -lt $ms) {
    $sw = [Diagnostics.Stopwatch]::StartNew()
    & "$PfApp\pecofence-cli.exe" status 2>&1 | Out-Null
    $one = [int]$sw.ElapsedMilliseconds; $n++; if ($one -gt $max) { $max = $one }
  }
  return @($max, $n)
}
# The tray menu's "Apply sorting rules now" with nothing to sort: a notice says so. The menu is
# opened by the message Explorer sends for a right-click on the icon (WM_CONTEXTMENU of icon 1);
# with $stopMs the taskbar's thread stops right before the row is clicked.
function TtNotice($stopMs) {
  $ctl = [G]::FindWindowW('PecoFence.Control', [NullString]::Value)
  [void][Tb]::PostMessageW($ctl, 0x8003, [IntPtr](1400 -bor (850 -shl 16)), [IntPtr](0x7B -bor (1 -shl 16)))
  $m = MenuWin 5
  if ($m -eq [IntPtr]::Zero) { Log 'tray menu did not open'; return $false }
  Start-Sleep -Milliseconds 300
  $p = MenuPoint $m 'Apply sorting rules now'
  if (-not $p) { Log "no such row among: $(MenuTexts $m)"; return $false }
  if ($stopMs -gt 0) { [void][Tb]::Stop((TtTaskbarThread), $stopMs); Start-Sleep -Milliseconds 100 }
  [G]::Click($p[0], $p[1])
  return $true
}
# Ends PecoFence like a sign-out, as PfQuit does; the milliseconds until the process is gone.
function TtQuit() {
  if ($ModGuard -gt 0) { ModLook 'a quit' }
  $h = [G]::FindWindowW('PecoFence.Control', [NullString]::Value); $r = [IntPtr]::Zero
  $sw = [Diagnostics.Stopwatch]::StartNew()
  [G]::SendMessageTimeoutW($h, 0x11, [IntPtr]0, [IntPtr]1, 2, 5000, [ref]$r) | Out-Null
  [G]::SendMessageTimeoutW($h, 0x16, [IntPtr]1, [IntPtr]1, 2, 5000, [ref]$r) | Out-Null
  while ((Get-Process pecofence -ErrorAction SilentlyContinue) -and $sw.ElapsedMilliseconds -lt 15000) { Start-Sleep -Milliseconds 50 }
  return [int]$sw.ElapsedMilliseconds
}

$thawed = [Tb]::Thaw((TtTaskbarThread))
if ($thawed -gt 0) { Log "the taskbar's thread was still stopped by an earlier job (count $thawed): running again" }

if ($Part -match 'N') {
  Case 'N a notice while the taskbar is stopped'
  PfStart
  $there = TtWaitThere
  Check 'N0 the icon is in the notification area after the start' ($there -ge 0) "there after $there ms; tray thread: $(TtCalls)"
  ClearPfNotices
  $n0 = TtLogCount
  $clicked = TtNotice 3000
  $a = @(TtAnswers 3300)
  while ([Tb]::Stopped) { Start-Sleep -Milliseconds 50 }
  $toast = ToastOcr 'Nothing to sort' 8
  Start-Sleep -Milliseconds 500
  $stalls = @(TtLines 'UI thread not responding' $n0)
  $slow = @(TtLines 'slow command ms=' $n0 | Where-Object { $_ -match 'slow command ms=([\d.]+)' -and [double]$Matches[1] -ge 300 } | ForEach-Object { if ($_ -match '(slow command ms=\S+ command=\S+)') { $Matches[1] } })
  $call = @(TtLines 'tray: the taskbar answered what="?notice' $n0) | Select-Object -Last 1
  $callMs = if ("$call" -match 'took_ms=(\d+)') { [int]$Matches[1] } else { -1 }
  Check 'N1 the command line is answered while the taskbar is stopped 3 s and a notice is asked for' ($clicked -and $a[0] -lt 300 -and $stalls.Count -eq 0 -and $slow.Count -eq 0) "the longest answer of status: $($a[0]) ms of $($a[1]) asks; stall records: $($stalls.Count); slow commands: $($slow -join ', ')"
  Check 'N2 the notice shows once the taskbar runs again' ("$toast" -match 'Nothing to sort') "notice: [$toast]"
  Check 'N3 the call waited on the tray thread' ($callMs -ge 2000) "tray thread: $(TtCalls $n0)"
  PfQuit
}

if ($Part -match 'S') {
  Case 'S a start while the taskbar is stopped'
  if (Get-Process pecofence -ErrorAction SilentlyContinue) { PfQuit }
  [void][Tb]::Stop((TtTaskbarThread), 3000); Start-Sleep -Milliseconds 100
  PfStart
  while ([Tb]::Stopped) { Start-Sleep -Milliseconds 50 }
  $there = TtWaitThere
  $done = PfWaitLog 'startup done ms=' 10
  $startMs = if ("$done" -match 'startup done ms=(\d+)') { [int]$Matches[1] } else { -1 }
  Check 'S1 the start does not wait for the taskbar' ($startMs -ge 0 -and $startMs -lt 1000) "startup done ms=$startMs"
  Check 'S2 the icon is in the notification area once the taskbar runs again' ($there -ge 0) "there $there ms after the taskbar ran again; tray thread: $(TtCalls)"
  PfQuit
}

if ($Part -match 'Q') {
  Case 'Q a quit while the taskbar is stopped'
  PfStart
  $there = TtWaitThere
  $q0 = TtQuit
  $icon0 = [bool](TrayIconRect)
  $drop0 = @(TtLines 'tray: icon dropped') | Select-Object -Last 1
  Check 'Q0 after a quit the icon is out of the notification area' ($there -ge 0 -and -not $icon0) "the quit took $q0 ms; icon still there: $icon0; tray thread: $(TtCalls); $(if ("$drop0" -match '(ended=.*)') { $Matches[1] })"
  PfStart
  $there = TtWaitThere
  # The end waits for the tray thread to take the icon out, 2 s at most, by design: the steps
  # stop the thread that call waits for.
  PfStallBegin 'the steps stop the taskbar''s thread and quit: the end waits for the tray thread to take the icon out, 2 s at most, by design'
  [void][Tb]::Stop((TtTaskbarThread), 6000); Start-Sleep -Milliseconds 100
  $q1 = TtQuit
  $stoppedAtEnd = [Tb]::Stopped
  PfStallEnd
  $drop1 = @(TtLines 'tray: icon dropped') | Select-Object -Last 1
  while ([Tb]::Stopped) { Start-Sleep -Milliseconds 50 }
  Start-Sleep -Seconds 1
  $icon1 = [bool](TrayIconRect)
  Check 'Q1 the end waits 2 s at most for a taskbar that does not answer' ($there -ge 0 -and $stoppedAtEnd -and $q1 -lt $q0 + 2600) "the quit took $q1 ms (with the taskbar running: $q0 ms); the taskbar was still stopped at the end: $stoppedAtEnd; $(if ("$drop1" -match '(ended=.*)') { $Matches[1] })"
  Log "Q after the taskbar ran again, the ended program's icon is in the notification area: $icon1"
}

if ($Part -match 'R') {
  Case 'R a start while there is no taskbar'
  if (Get-Process pecofence -ErrorAction SilentlyContinue) { PfQuit }
  # Explorer ends, and PecoFence starts before Windows has started it again (the steps start it
  # after 6 s when Windows does not): as at a sign-in where PecoFence is there before the taskbar.
  PfStallBegin 'the steps end Explorer and start PecoFence before there is a desktop and a taskbar again'
  $sw = [Diagnostics.Stopwatch]::StartNew()
  Get-Process explorer -ErrorAction SilentlyContinue | Stop-Process -Force
  PfStart
  for ($i = 0; $i -lt 6 -and -not (Get-Process explorer -ErrorAction SilentlyContinue); $i++) { Start-Sleep -Milliseconds 500 }
  if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer.exe; Log 'Explorer started by the steps' }
  $there = TtWaitThere 40
  $backMs = [int]$sw.ElapsedMilliseconds
  PfStallEnd
  Start-Sleep -Seconds 3
  $refused = @(TtLines 'tray: the taskbar answered what="?add"? ok=false').Count
  $retry = @(TtLines 'tray icon not added yet; retrying').Count
  $created = @(TtLines 'TaskbarCreated: adding the tray icon again').Count
  Check 'R1 the icon is in the notification area once there is a taskbar' ($there -ge 0) "there $backMs ms after Explorer was ended; tray thread: $(TtCalls)"
  Check 'R2 an add the taskbar did not take is tried again' ($retry -ge $refused -and ($refused -eq 0 -or $retry -ge 1)) "adds the taskbar did not take: $refused (0: Explorer was back before PecoFence asked); retries armed: $retry; TaskbarCreated heard: $created"
  PfQuit
}
