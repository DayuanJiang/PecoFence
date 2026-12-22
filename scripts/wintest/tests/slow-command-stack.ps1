# A command that keeps the UI thread from its messages for over a second is written down with where
# the thread stands (feedback #310: a user's log had "slow command ms=1818.7 command=MarqueeOffer"
# and nothing said where; the hang watch writes a stack only after 5 s). Run with --var GuardMs=0,
# so that PecoFence runs with the watch a user has (no PECOFENCE_HANG_MS). The command here is a
# fence's menu, which runs for as long as the menu is open and takes its messages meanwhile; the
# steps stop the UI thread inside it for a while (SuspendThread), as a call that does not come back
# would.
#   A  the menu open for 3.5 s, the thread never stopped: no line (the command waits for the user)
#   B  the thread stopped for 0.6 s inside the command: no line
#   C  stopped for 1.8 s: one line "UI thread took no message for a second inside a command" with
#      the command's name and a stack that has PecoFence's own frames, also in the shareable log
#   D  with the tests' own time (PECOFENCE_HANG_MS=300) the watch writes its record as before and
#      this line is not written
# The lines of the running instance's own log (PfLogAll would count the shareable log's copy too).
function StallLines() { return @(Get-Content (PfLogPath) -Encoding UTF8 -ErrorAction SilentlyContinue | Where-Object { $_ -match 'UI thread took no message for a second inside a command' }) }
function MenuOpen() {
  $fw = @([W]::Tops('PecoFence.Fence')) | Select-Object -First 1
  $r = Rect $fw
  [G]::RClick($r.L + 60, $r.T + 12); Start-Sleep -Milliseconds 900
  return ((MenuWin 2) -ne [IntPtr]::Zero)
}
Case 'A a menu left open'
Check 'this job runs with the watch a user has' (-not $env:PECOFENCE_HANG_MS) "PECOFENCE_HANG_MS='$($env:PECOFENCE_HANG_MS)' (run with --var GuardMs=0)"
PfStart
Start-Sleep -Seconds 5
$ui = [Th]::UiThread([G]::FindWindowW('PecoFence.Control', [NullString]::Value))
$n0 = @(StallLines).Count
$open = MenuOpen
Start-Sleep -Milliseconds 3500
Check 'A a fence menu open for 3.5 s writes no line' ($open -and @(StallLines).Count -eq $n0) "menu shown: $open; new lines $(@(StallLines).Count - $n0)"

# (Case closes the menus that are open: each part opens its own.)
Case 'B stopped for 0.6 s inside the command'
$open = MenuOpen
[void][Th]::Freeze($ui, 600); Start-Sleep -Milliseconds 1500
Check 'B a stall of 0.6 s inside a command writes no line' ((MenuWin 1) -ne [IntPtr]::Zero -and @(StallLines).Count -eq $n0) "menu still open: $((MenuWin 1) -ne [IntPtr]::Zero); new lines $(@(StallLines).Count - $n0)"

Case 'C stopped for 1.8 s inside the command'
$open = MenuOpen
[void][Th]::Freeze($ui, 1800); Start-Sleep -Milliseconds 1500
$lines = @(StallLines | Select-Object -Skip $n0)
$all = @(Get-Content (PfLogPath) -Encoding UTF8)
$at = -1; for ($i = 0; $i -lt $all.Count; $i++) { if ($all[$i] -match 'UI thread took no message for a second inside a command') { $at = $i } }
$stack = if ($at -ge 0) { @($all[$at..([math]::Min($all.Count - 1, $at + 80))] | Where-Object { $_ -match '\S+\+0x[0-9a-f]+' }) } else { @() }
$cmd = ''; $ms = -1
if ($lines.Count -and $lines[0] -match 'running_ms=(\d+) command="?(\w+)') { $ms = [int]$Matches[1]; $cmd = $Matches[2] }
Check 'C one line, with the name of the command that runs' ($open -and $lines.Count -eq 1 -and $cmd -eq 'FenceMenu' -and $ms -ge 1000) "lines $($lines.Count), command '$cmd', running_ms $ms"
$own = @($stack | Where-Object { $_ -match 'pecofence\.exe\+0x' }).Count
Check 'C the stack has frames of PecoFence itself' ($own -ge 1) "stack lines $($stack.Count), of pecofence.exe $own"
$share = @(Get-Content (ShareLog) -Encoding UTF8 -ErrorAction SilentlyContinue | Where-Object { $_ -match 'UI thread took no message for a second inside a command: where it stands running_ms=\d+ command=FenceMenu stack=' })
$first = "$($share | Select-Object -First 1)"
Check 'C the shareable log has the line with the command''s name and the stack' ($share.Count -eq 1 -and $first -match 'stack=\s*\S+\+0x') "lines $($share.Count): $($first.Substring(0, [math]::Min(200, $first.Length)))"
# A second stall of the same command is a line of its own; no line while the thread only waits.
Start-Sleep -Milliseconds 1500
$n1 = @(StallLines).Count
[void][Th]::Freeze($ui, 1800); Start-Sleep -Milliseconds 1500
Check 'C a second stall writes a second line, and none came between the two' ($n1 -eq $n0 + 1 -and @(StallLines).Count -eq $n0 + 2) "lines after the first stall $($n1 - $n0), after the second $(@(StallLines).Count - $n0)"
CloseMenus; Start-Sleep -Milliseconds 600
PfQuit

Case 'D the tests'' own time'
$env:PECOFENCE_HANG_MS = '300'
PfStart
Start-Sleep -Seconds 5
$ui = [Th]::UiThread([G]::FindWindowW('PecoFence.Control', [NullString]::Value))
$n0 = @(StallLines).Count
$h0 = LogCount 'UI thread not responding'
$open = MenuOpen
[void][Th]::Freeze($ui, 1800); Start-Sleep -Milliseconds 1500
CloseMenus; Start-Sleep -Milliseconds 600
Check 'D with PECOFENCE_HANG_MS set the watch writes its own record and this line is not written' ($open -and (LogCount 'UI thread not responding') -gt $h0 -and @(StallLines).Count -eq $n0) "menu shown: $open; records $((LogCount 'UI thread not responding') - $h0), new lines $(@(StallLines).Count - $n0)"
Remove-Item Env:\PECOFENCE_HANG_MS -ErrorAction SilentlyContinue
