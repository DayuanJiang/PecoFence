# The desktop anchor looks at every top-level window when the window in front changes (is every fence still
# right above the desktop?). Round 2026-12-07: a record of 335 ms on a Windows 11 guest named that look
# (DesktopAnchor::on_timer, desktop::top_level_windows). The look took 5 ms of it: the record's stack is taken
# at the limit, when the stall was over (248 ms inside WebView2's own code while a Settings page loaded, 81 ms
# in the hiding of its window). The calls the anchor makes per window (visible, minimized, cloaked, rectangle,
# class, process id) ask Windows, never the window's own thread. This line keeps that so: a helper
# (assets/deaf-windows.ps1) shows --var Count=200 windows whose thread then takes no message, the first of
# them over the fence Programs; the window in front changes thirty times, and the UI thread takes every message
# meanwhile. With --var GuardMs=60 the end of the helper shows:
# its 200 windows go at once, Windows tells the anchor of 200 changes of the window in front in a row, and
# those take 0.75 ms each with the log at debug (152 ms in one stretch).
trap { PfTrap $_; continue }
if (-not (Get-Variable Count -ErrorAction SilentlyContinue)) { $Count = '200' }
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Deaf { [DllImport("user32.dll")] public static extern bool IsHungAppWindow(IntPtr h); }
'@
Case 'setup'
CloseWindows
PfStart -Lang en
Start-Sleep -Seconds 4
Remove-Item C:\pf\run\deaf-ready.txt -Force -ErrorAction SilentlyContinue
Start-Process powershell -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', 'C:\pf\kit\assets\deaf-windows.ps1', '-Count', "$Count", '-Seconds', '50' -WindowStyle Hidden
for ($i = 0; $i -lt 600 -and -not (Test-Path C:\pf\run\deaf-ready.txt); $i++) { Start-Sleep -Milliseconds 100 }
$helper = [int]"$(Get-Content C:\pf\run\deaf-ready.txt -ErrorAction SilentlyContinue)"
$first = [G]::FindWindowW([NullString]::Value, 'deaf 0')
Check 'the helper''s windows are there' ($helper -gt 0 -and $first -ne [IntPtr]::Zero) "helper process $helper, first window $first"
Start-Sleep -Seconds 6
$n0 = @(Get-Content (PfLogPath) -Encoding UTF8).Count
Case "the window in front changes while $Count windows take no message"
function DeafNow() { $res = [IntPtr]::Zero; return ([G]::SendMessageTimeoutW($first, 0, [IntPtr]::Zero, [IntPtr]::Zero, 2, 300, [ref]$res) -eq [IntPtr]::Zero) }
$deaf0 = DeafNow; $shown = [G]::IsWindowVisible($first)
Shot 'deaf-windows'
PfStallBegin 'no stall is expected: the mark only names this stretch in the log'
PfStallEnd
foreach ($round in 1..10) {
  [G]::Click(1330, 200); Start-Sleep -Milliseconds 350
  DeskClick; Start-Sleep -Milliseconds 350
  [G]::Click(1470, 420); Start-Sleep -Milliseconds 350
}
# No Win+D here: pressed while windows take no message, it left the Win key held down in the session, and
# Peek's hotkey did nothing in the jobs that followed on that box (2026-12-07).
$log = @(Get-Content (PfLogPath) -Encoding UTF8 | Select-Object -Skip $n0)
$stalls = @($log | ForEach-Object { if ($_ -match 'UI thread responding again ms=(\d+)') { [int]$Matches[1] } })
$looks = @($log -match 'anchor: foreground changed').Count
$re = @($log | ForEach-Object { if ($_ -match 'anchor: reanchor reason=.* ms=([0-9.]+)') { [double]$Matches[1] } })
$longest = if ($re.Count) { [math]::Round(($re | Measure-Object -Maximum).Maximum, 1) } else { 0 }
$alive = $helper -gt 0 -and [bool](Get-Process -Id $helper -ErrorAction SilentlyContinue)
$deaf1 = DeafNow; $hung = [Deaf]::IsHungAppWindow($first)
$said = "windows of the helper $Count, its first one on screen: $shown, it took no message within 300 ms at the start: $deaf0 and at the end: $deaf1, hung by Windows' own word: $hung, the helper still there at the end: $alive; foreground changes the anchor saw: $looks; fences put in place again $($re.Count) times, $longest ms at the longest; times the UI thread took no message for the limit: $($stalls.Count) ($($stalls -join ', '))"
Log "RESULT $said"
Check 'the windows were on screen and took no message all the while' ($shown -and $deaf0 -and $deaf1 -and $alive) $said
Check 'the anchor looked at the windows many times' ($looks -ge 6) $said
Check 'the UI thread took every message within the limit' ($stalls.Count -eq 0) $said
Case 'end'
if ($helper -gt 0) { Stop-Process -Id $helper -Force -ErrorAction SilentlyContinue }
Start-Sleep -Seconds 1
PfQuit
