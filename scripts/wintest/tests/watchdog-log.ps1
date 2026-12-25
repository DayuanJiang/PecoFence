# The watchdog keeps a log of its own (feedback #328 point 2, #276 point 2: after PecoFence was ended from outside
# nothing came back, and nobody could read what the watchdog had done: it wrote nothing). The file is
# pecofence[.name].watchdog.log beside PecoFence's log: a line when it starts, PecoFence's end with its exit code,
# started again or the rule that said no, and what became of the desktop icons. A problem report carries its
# last lines.
#   1 a log of 100 KB loses its older half at the watchdog's start, from a whole line on
#   2 PecoFence ended with Task Manager's exit code 1: not started again, and why; Windows' icons shown again
#   3 a crash (0xC0000005) after a minute: started again, with the new process's id
#   4 the 反馈 form's log begins with the watchdog's last lines, and none of them holds a path
# 0.5.6 writes no such file: every check fails there.
trap { PfTrap $_; continue }
$WdLog = "$env:LOCALAPPDATA\PecoFence\pecofence.$PfInst.watchdog.log"
function Wd() { return @(Get-Content $WdLog -Encoding UTF8 -ErrorAction SilentlyContinue) }
function WaitWd($re, $sec = 20) { for ($i = 0; $i -lt $sec * 5; $i++) { if (@(Wd | Where-Object { $_ -match $re }).Count) { return $true }; Start-Sleep -Milliseconds 200 }; return $false }
# A start as a user's: no test script (the watchdog does not start a test run again), the instance's own data.
function Plain() {
  $env:PECOFENCE_INSTANCE = $PfInst
  Start-Process "$PfApp\pecofence.exe" -ArgumentList '--portable' -WorkingDirectory $PfApp
  WaitWin 'PecoFence.Control' 20 -Hidden | Out-Null
  Start-Sleep -Seconds 4
  return (Get-Process pecofence -ErrorAction SilentlyContinue | Select-Object -First 1)
}

Case '1 a long log keeps its newer half'
CloseWindows
if (PfAlive) { PfQuit }
if (-not (Test-Path "$PfApp\pecofence.exe")) { New-Item -ItemType Directory -Force $PfApp | Out-Null; Copy-Item "$PfBin\*" $PfApp -Force }
New-Item -ItemType Directory -Force (Split-Path $WdLog) | Out-Null
$old = (1..5000 | ForEach-Object { "old line $_ of a watchdog log" }) -join "`n"
[IO.File]::WriteAllText($WdLog, $old + "`n", (New-Object Text.UTF8Encoding($false)))
$before = (Get-Item $WdLog).Length
$p1 = Plain
$said = WaitWd "started: it waits for the end of PecoFence pid=$($p1.Id)$"
$lines = Wd
Check 'the watchdog says that it started and whose end it waits for' ($p1 -and $said) "PecoFence pid $($p1.Id); last line: $($lines | Select-Object -Last 1)"
Check 'a log of over 64 KB keeps its newer half, from a whole line on' ($before -gt 100000 -and (Get-Item $WdLog).Length -lt 34000 -and $lines[0] -match '^old line \d+ of a watchdog log$' -and @($lines -match '^old line 5000 ').Count -eq 1) "before $before bytes, now $((Get-Item $WdLog).Length); first line: $($lines[0])"

Case '2 ended from outside with exit code 1'
$hidden = -not [W]::IconsVisible()
$n = (Wd).Count
$ended = [Th]::Terminate($p1.Id, 1)
$done = WaitWd 'desktop icons: .*the watchdog ends$' 30
$new = @(Wd | Select-Object -Skip $n)
Check 'the log has the exit code and says that it is no crash' ($ended -eq 1 -and @($new -match 'PecoFence ended: exit_code=0x00000001 ran_s=\d+ crash=false dump_stuck=false$').Count -eq 1) ($new -join ' | ')
Check 'not started again, with the rule that said no' (@($new -match 'not started again: the exit code is no crash').Count -eq 1 -and -not (Get-Process pecofence -ErrorAction SilentlyContinue)) ($new -join ' | ')
Check 'Windows'' icons, which PecoFence had hidden, are shown again and the log says so' ($hidden -and $done -and [W]::IconsVisible() -and @($new -match 'desktop icons: shown again, tries=\d+; the watchdog ends$').Count -eq 1) "hidden before: $hidden; visible now: $([W]::IconsVisible()); $($new | Select-Object -Last 1)"

Case '3 a crash after a minute: started again'
$p1 = Plain
# Past the first minute: a run that crashes sooner is started again only once in ten minutes.
Start-Sleep -Seconds 58
$n = (Wd).Count
$ended = [Th]::Terminate($p1.Id, [uint32]3221225477)
$p2 = $null
for ($i = 0; $i -lt 150 -and -not $p2; $i++) { $p2 = Get-Process pecofence -ErrorAction SilentlyContinue | Where-Object { $_.Id -ne $p1.Id } | Select-Object -First 1; Start-Sleep -Milliseconds 100 }
$done = WaitWd 'a PecoFence runs and takes the hidden icons over; the watchdog ends$' 30
$new = @(Wd | Select-Object -Skip $n)
Check 'the log has the crash''s exit code' ($ended -eq 1 -and @($new -match 'PecoFence ended: exit_code=0xC0000005 ran_s=\d+ crash=true dump_stuck=false$').Count -eq 1) ($new -join ' | ')
Check 'PecoFence is started again and the log names the new process' ($p2 -and @($new -match "PecoFence started again pid=$($p2.Id)$").Count -eq 1) "new pid $($p2.Id); $($new -join ' | ')"
Check 'the icons are left to the PecoFence that runs' ($done -and -not [W]::IconsVisible()) "$($new | Select-Object -Last 1); Windows' icons visible: $([W]::IconsVisible())"

Case '4 a problem report carries the watchdog''s last lines'
PfQuit
PfStart @('sleep 5000', 'feedback-info', 'sleep 3600000')
$fi = FeedbackInfo 30
$log = "$($fi.log)"
$head = @($log -split "`n" | Select-Object -First 30)
Check 'the form''s log begins with the watchdog''s last lines' ($head[0] -eq "--- the watchdog's last lines ---" -and @($head -match 'PecoFence started again pid=\d+$').Count -ge 1 -and @($head -match 'exit_code=0xC0000005').Count -ge 1) ($head[0..3] -join ' | ')
Check 'the watchdog''s lines hold no path' (@(Wd | Where-Object { $_ -notmatch '^old line' -and $_ -match '[A-Za-z]:\\|\\\\' }).Count -eq 0 -and (Wd).Count -gt 8) "$((Wd | Where-Object { $_ -notmatch '^old line' }).Count) lines of the watchdog"
PfQuit
Remove-Item $WdLog -ErrorAction SilentlyContinue
