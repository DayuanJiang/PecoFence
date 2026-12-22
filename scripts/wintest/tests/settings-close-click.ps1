# Real clicks on the close box of Settings right after the window appeared: 40 ms long, the pointer still
# afterwards, as a touchpad's tap makes them. The browser is another process whose window is a child of the
# Settings window; a release that came while the page took the keyboard stayed in the input queue, Windows' own
# loop for the pressed button was not given it until the pointer moved, the window stayed and no fence
# answered (0.5.5: 18 of 1,298 such clicks; with the hand-over put off while the pointer is on the title bar:
# 3 of 354 clicks of a pointer that arrives on the close box 10 ms before the press). While Windows follows a
# pressed title bar button, a thread now sets the pointer to where it is every 30 ms once the button is up,
# which makes Windows hand the release out (settings_host::TitlePress).
#   --var Pointer=flick|late|before   the pointer is put on the close box 10 ms (flick, the default) or 100 ms
#                                     (late) before the press, or stands there before the window appears
#   --var First=235 --var Span=110    the waits before the press, ms after the window showed
#   --var Count=59
#   --var Hold=40                     how long the button is held, ms (120: a slow mouse click)
# Measured 2026-12-07, each group 59 clicks on a box of its own: flick 0 of 531 windows stayed, late 0 of 59,
# before 0 of 59.
trap { PfTrap $_; continue }
foreach ($v in 'Pointer=flick', 'First=235', 'Span=110', 'Count=59', 'Hold=40') {
  $k, $d = $v -split '=', 2
  if (-not (Get-Variable $k -ErrorAction SilentlyContinue)) { Set-Variable $k $d }
}
$lastX = 0; $lastY = 0
function SettingsWin() { return [G]::FindWindowW('PecoFence.Settings', [NullString]::Value) }
function Gone($h) { return ($h -eq [IntPtr]::Zero -or -not [G]::IsWindowVisible($h)) }
Case "clicks on the close box of Settings right after it showed (pointer $Pointer, held $Hold ms)"
PfStart -Lang 'zh-CN'
Start-Sleep -Seconds 6
# One open before the measured ones: the browser's own first start on this box.
Start-Process "$PfApp\pecofence-cli.exe" -ArgumentList 'settings', 'open-ui' -WindowStyle Hidden | Out-Null
PfWaitLog 'settings: page drawn' 12 | Out-Null
$h = SettingsWin; $res = [IntPtr]::Zero
if ($h -ne [IntPtr]::Zero) { [G]::SendMessageTimeoutW($h, 0x10, [IntPtr]0, [IntPtr]0, 2, 5000, [ref]$res) | Out-Null }
Start-Sleep -Seconds 3
$n0 = @(Get-Content (PfLogPath) -Encoding UTF8).Count
$rows = @(); $alive = $true; $stayed = 0; $longest = 0
for ($k = 0; $k -lt [int]$Count -and $alive; $k++) {
  $d = [int]$First + [int]([double]$Span * $k / [math]::Max(1, [int]$Count - 1))
  if ($Pointer -eq 'before' -and $lastX) { [G]::MoveTo($lastX, $lastY) } elseif ($Pointer -ne 'before') { ParkMouse }
  Start-Process "$PfApp\pecofence-cli.exe" -ArgumentList 'settings', 'open-ui' -WindowStyle Hidden | Out-Null
  $h = [IntPtr]::Zero
  for ($i = 0; $i -lt 800 -and ($h -eq [IntPtr]::Zero -or -not [G]::IsWindowVisible($h)); $i++) { $h = SettingsWin; Start-Sleep -Milliseconds 5 }
  $r = Rect $h
  if ($Pointer -eq 'before' -and -not $lastX) { [G]::MoveTo($r.R - 30, $r.T + 15) }
  $lastX = $r.R - 30; $lastY = $r.T + 15
  Start-Sleep -Milliseconds $d
  if ($Pointer -ne 'before') { [G]::MoveTo($lastX, $lastY); Start-Sleep -Milliseconds $(if ($Pointer -eq 'flick') { 10 } else { 100 }) }
  [G]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds ([int]$Hold); [G]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
  $sw = [Diagnostics.Stopwatch]::StartNew()
  while (-not (Gone $h) -and $sw.ElapsedMilliseconds -lt 3000) { Start-Sleep -Milliseconds 2 }
  $ms = [int]$sw.ElapsedMilliseconds
  if ($ms -ge 1000) { $stayed++ }
  if ($ms -gt $longest) { $longest = $ms }
  $rows += "$d`t$ms"
  Start-Sleep -Milliseconds 1200
  $alive = PfAlive
  if ($alive -and -not (Gone (SettingsWin))) { $res = [IntPtr]::Zero; [G]::SendMessageTimeoutW((SettingsWin), 0x10, [IntPtr]0, [IntPtr]0, 2, 5000, [ref]$res) | Out-Null; Start-Sleep -Milliseconds 800 }
}
@("wait`tgone after") + $rows | Set-Content "$PfShots\clicks.tsv" -Encoding ASCII
$log = @(Get-Content (PfLogPath) -Encoding UTF8 | Select-Object -Skip $n0)
$went = @($log -match "Windows' loop for a pressed title bar button went on after the release").Count
$said = "clicks $($rows.Count); the window stayed a second or more after: $stayed; gone after $longest ms at the longest; the loop went on after the release (logged): $went"
Log "RESULT $said"
Check 'PecoFence goes on through the clicks' ($alive) $said
Check 'every click closed the window within a second' ($stayed -eq 0 -and $rows.Count -eq [int]$Count) $said
