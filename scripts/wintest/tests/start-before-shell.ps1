# A start by the Store edition's sign-in task comes before the shell: the task runs 0.3 to 0.8 s after
# the sign-in, Explorer's desktop is there 0.5 to 1 s after it on a fast PC and much later on a slow one.
# A start with --autostart waits for Explorer's desktop with nothing on screen, however long, and the
# fences, the tray icon, the wallpaper and the hidden Windows icons come within seconds of it.
# No task, no sign-in and no package here: the steps let Explorer leave, start the build under test with
# --autostart and start Explorer again after 8 s and, in a second start, after 70 s (a start that went on
# without the desktop tried to hide the Windows icons for 30 s and then left them).
# On the code before (the argument had no meaning): four fences on a bare screen 0.8 s after the start,
# the read of Windows' icon places not answered, dozens of warnings in the log.
trap { PfTrap $_; continue }
$PfAllowLogErrors = $true
if (-not $Aways) { $Aways = '8,70' }
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Sb {
  [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern IntPtr GetShellWindow();
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
}
'@
function SbLines($regex) { return @(Get-Content (PfLogPath) -Encoding UTF8 -ErrorAction SilentlyContinue | Where-Object { $_ -match $regex }) }
function SbAt($regex) { $l = SbLines $regex | Select-Object -First 1; if ($l) { return (LogTime $l) }; return $null }
function SbSince($t, $t0) { if ($t -and $t0) { return ('{0:n1}' -f ($t - $t0).TotalSeconds) }; return 'never' }
function SbExplorerBack() {
  if ([Sb]::GetShellWindow() -eq [IntPtr]::Zero) { Start-Process explorer.exe }
  for ($i = 0; $i -lt 60 -and ([Sb]::GetShellWindow() -eq [IntPtr]::Zero); $i++) { Start-Sleep -Milliseconds 500 }
}
function SbStart([int]$away) {
  Case "Explorer away for $away s"
  if (Get-Process pecofence -ErrorAction SilentlyContinue) { PfQuit }
  SbExplorerBack; Start-Sleep -Seconds 6
  # Explorer leaves by itself (the message of its own exit command), so Windows does not start it again.
  $tray = [G]::FindWindowW('Shell_TrayWnd', [NullString]::Value)
  # The shell's own process is the one that has to leave: the one the taskbar's window belongs to. Another
  # explorer.exe may stay (a folder window's process, the one Windows starts for a file dialog or a drop:
  # an earlier job leaves such a one for minutes; the whole-suite round of 2026-12-09 failed here twice on a
  # box that had one, with the shell's window gone). Its id is read before the message goes out: an
  # Explorer that leaves quickly takes the taskbar's window with it.
  $shellPid = [uint32]0; [Sb]::GetWindowThreadProcessId($tray, [ref]$shellPid) | Out-Null
  [Sb]::PostMessageW($tray, 0x5B4, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
  $leave = [Diagnostics.Stopwatch]::StartNew()
  for ($i = 0; $i -lt 40 -and $shellPid -and (Get-Process -Id $shellPid -ErrorAction SilentlyContinue); $i++) { Start-Sleep -Milliseconds 250 }
  $how = "left by itself after $([int]$leave.ElapsedMilliseconds) ms"
  # A shell that has had a folder window does not leave: Windows keeps its process, with no shell window and
  # no folder window, for seven minutes and more (measured 2026-12-19 on Server 2025 with no PecoFence on the
  # box: a folder opened by a double-click's ShellExecute and closed by its X, then the exit command; with
  # no folder window before, the process leaves in 0.7 s). A line that opens a folder from a fence's menu
  # leaves a box that way (o2-hardening before this line: three checks failed here). The steps end that
  # process then: the state under test is the one of a sign-in, no Explorer at all, and a new Explorer
  # beside the old process starts otherwise (a folder window "Home", the tray icon after 7 s).
  # It is ended by taskkill: Windows takes its exit code 1 for a shell that left on purpose. After
  # Stop-Process (exit code -1) Windows had a new shell on screen within a second.
  if ($shellPid -and (Get-Process -Id $shellPid -ErrorAction SilentlyContinue) -and [Sb]::GetShellWindow() -eq [IntPtr]::Zero) {
    & taskkill.exe /f /pid $shellPid 2>&1 | Out-Null
    for ($i = 0; $i -lt 20 -and (Get-Process -Id $shellPid -ErrorAction SilentlyContinue); $i++) { Start-Sleep -Milliseconds 250 }
    $how = "its shell window went, the process stayed 10 s (Windows keeps a shell that has had a folder window) and was ended by the steps"
  }
  $left = [bool]$shellPid -and -not (Get-Process -Id $shellPid -ErrorAction SilentlyContinue)
  $others = @(Get-CimInstance Win32_Process -Filter "Name='explorer.exe'" -ErrorAction SilentlyContinue | ForEach-Object { "$($_.ProcessId): $($_.CommandLine)" })
  Check "$away s: Explorer left and there is no shell window" ($left -and [Sb]::GetShellWindow() -eq [IntPtr]::Zero) "the shell's process $($shellPid): $how; shell window $([Sb]::GetShellWindow()); other explorer.exe: $($others -join ' | ')"
  $cur = PfLogPath
  if (Test-Path $cur) { New-Item -ItemType Directory -Force "$PfRun\logs" | Out-Null; Copy-Item $cur "$PfRun\logs\app-$(@(Get-ChildItem "$PfRun\logs\app-*.log" -ErrorAction SilentlyContinue).Count + 1).log" }
  if (-not (Test-Path "$PfApp\pecofence.exe")) { Copy-Item "$PfBin\*" $PfApp -Force }
  $env:PECOFENCE_INSTANCE = $PfInst; $env:RUST_LOG = 'pecofence=debug'
  [IO.File]::WriteAllLines("$PfRun\script.txt", @('sleep 3600000'), (New-Object Text.UTF8Encoding($false)))
  $started = (Get-Date).ToUniversalTime()
  Start-Process "$PfApp\pecofence.exe" -ArgumentList '--portable', '--autostart', '--test-script', "$PfRun\script.txt" -WorkingDirectory $PfApp
  # What is on screen while Explorer is away: PecoFence's fences and its control window, five times a second.
  $most = 0; $control = $false; $boxes = @(); $sw = [Diagnostics.Stopwatch]::StartNew(); $shot = $false
  while ($sw.Elapsed.TotalSeconds -lt $away) {
    $most = [Math]::Max($most, (VisFences))
    # A message box of anyone (an error box of Windows about a program that could not start is one).
    foreach ($b in @([W]::Tops('#32770') | Where-Object { [G]::IsWindowVisible($_) })) { $said = "$([L]::Text($b))"; if ($boxes -notcontains $said) { $boxes += $said } }
    if ([G]::FindWindowW('PecoFence.Control', [NullString]::Value) -ne [IntPtr]::Zero) { $control = $true }
    if (-not $shot -and $sw.Elapsed.TotalSeconds -gt ($away / 2)) { Shot "sb-away-$away"; $shot = $true }
    Start-Sleep -Milliseconds 200
  }
  $alive = [bool](Get-Process pecofence -ErrorAction SilentlyContinue)
  Check "$away s: PecoFence runs and has no window at all while Explorer is away" ($alive -and $most -eq 0 -and -not $control) "running $alive, fences on screen at most $most, control window $control"
  Check "$away s: no message box came up while Explorer was away" ($boxes.Count -eq 0) "boxes: $($boxes -join '; ')"
  $waits = @(SbLines "sign-in start: Explorer's desktop is not there yet").Count
  Check "$away s: the log says that the start waits for the desktop" ($waits -eq 1) "lines: $waits"
  Start-Process explorer.exe
  $shellAt = $null
  for ($i = 0; $i -lt 300 -and -not $shellAt; $i++) { if ([Sb]::GetShellWindow() -ne [IntPtr]::Zero) { $shellAt = (Get-Date).ToUniversalTime() } else { Start-Sleep -Milliseconds 50 } }
  $fencesMs = -1; $sw2 = [Diagnostics.Stopwatch]::StartNew()
  while ($sw2.Elapsed.TotalSeconds -lt 30 -and $fencesMs -lt 0) { if ((VisFences) -gt 0) { $fencesMs = [int]$sw2.ElapsedMilliseconds } else { Start-Sleep -Milliseconds 100 } }
  Start-Sleep -Seconds 8
  $went = SbAt "sign-in start: Explorer's desktop is there, the start goes on"; $done = SbAt 'startup done'; $trayOk = SbAt 'tray: the taskbar answered what="?add"? ok=true'; $hid = SbAt 'pecofence::anchor: desktop icons hidden'; $wall = SbAt 'backdrops ready'
  $waited = ''; $l = SbLines "sign-in start: Explorer's desktop is there, the start goes on" | Select-Object -First 1; if ($l -match 'waited_ms=(\d+)') { $waited = $Matches[1] }
  Log "$away s away: the start waited $waited ms; seconds after the shell's window was there: the start goes on $(SbSince $went $shellAt), startup done $(SbSince $done $shellAt), fences on screen $(if ($fencesMs -ge 0) { '{0:n1}' -f ($fencesMs / 1000) } else { 'never' }), tray icon added $(SbSince $trayOk $shellAt), Windows icons hidden $(SbSince $hid $shellAt), wallpaper read $(SbSince $wall $shellAt)"
  Check "$away s: the fences are on screen within 10 s of the shell's window" ($fencesMs -ge 0 -and $fencesMs -le 10000) "after $fencesMs ms"
  Check "$away s: the start waited about as long as Explorer was away" ($waited -and [int]$waited -ge ($away - 2) * 1000) "waited_ms=$waited"
  Check "$away s: the tray icon is added, the Windows icons are hidden, the wallpaper is read" ($trayOk -and $hid -and $wall) "tray $(SbSince $trayOk $shellAt) s, icons $(SbSince $hid $shellAt) s, wallpaper $(SbSince $wall $shellAt) s after the shell's window"
  $procs = @(Get-Process pecofence -ErrorAction SilentlyContinue).Count
  Check "$away s: one PecoFence runs" ($procs -eq 1) "processes: $procs"
  # Hidden soon, and not given up. The hide's own two short waits (100 ms for Explorer's answer, 30 ms for
  # its marker file) may run out right after Explorer's start: the log then says "desktop icons hide is on
  # its way" and the icons are hidden at the next look, a tenth of a second later (bin-101: 2 of 9 runs).
  # The warning "desktop icons not hidden yet" is written only when the hide could not be sent at all, as
  # in a start without the desktop: it is one of the signs below.
  $hidS = if ($hid -and $shellAt) { ($hid - $shellAt).TotalSeconds } else { -1 }
  $gaveUp = @(SbLines 'hiding desktop icons kept failing').Count
  Check "$away s: the Windows icons are hidden within 10 s of the shell's window, and the hide is not given up" ($hidS -ge -1 -and $hid -and $hidS -le 10 -and $gaveUp -eq 0) "hidden after $(SbSince $hid $shellAt) s; given up: $gaveUp; lines 'hide is on its way': $(@(SbLines 'desktop icons hide is on its way').Count)"
  $bare = @(SbLines 'no icon host found|wallpaper unavailable at startup|generation probes disagree|desktop icons not hidden yet|answered=false')
  Check "$away s: nothing of a start without the desktop is in the log" ($bare.Count -eq 0) "$($bare.Count) lines, the first: $("$($bare | Select-Object -First 1)" -replace '^\S+\s+', '')"
  $warn = @(SbLines ' WARN | ERROR ')
  Log "$away s away: WARN and ERROR lines: $($warn.Count)$(if ($warn.Count) { ': ' + ((@($warn | Select-Object -First 4) | ForEach-Object { ($_ -replace '^\S+\s+', '') }) -join ' // ') })"
  Shot "sb-back-$away"
  PfQuit
}
foreach ($n in 1..6) { Set-Content "$PfDesk\sb-file-$n.txt" -Value 'x' }
foreach ($a in ($Aways -split ',')) { SbStart ([int]$a) }
Case 'cleanup'
SbExplorerBack
Remove-Item "$PfDesk\sb-file-*.txt" -Force -ErrorAction SilentlyContinue
Check 'Explorer runs again' ([Sb]::GetShellWindow() -ne [IntPtr]::Zero) "shell window $([Sb]::GetShellWindow())"
