# Settings closed, opened again at once and closed again (round 2026-12-07, found by real clicks in a
# Hyper-V guest whose browser started slowly: 1 of 59 clicks of settings-close-click left the window).
# A close while the page loads hides the window and lets it go when the page is in it; a close after
# that hides it and waits a second for the page to finish an edit. Opened again in that time the window
# shows again, and the next close did nothing: the window stayed until it was closed once more.
# The close 40 ms after the window showed (the page loads), the next open at once, a real click on the
# close box as soon as the window shows again. (A close once the page is drawn waits for the page's
# answer some 30 ms only: an open by the command line never met it in 10 tries.)
#   --var Count=10
# One row per try in reopen.tsv: how the try went by the log, and how long after the click the window
# was gone (3000: it stayed).
trap { PfTrap $_; continue }
if (-not (Get-Variable Count -ErrorAction SilentlyContinue)) { $Count = '10' }
function SettingsWin() { return [G]::FindWindowW('PecoFence.Settings', [NullString]::Value) }
function Gone($h) { return ($h -eq [IntPtr]::Zero -or -not [G]::IsWindowVisible($h)) }
function OpenUi() { Start-Process "$PfApp\pecofence-cli.exe" -ArgumentList 'settings', 'open-ui' -WindowStyle Hidden | Out-Null }
function SendClose($h) { $res = [IntPtr]::Zero; [G]::SendMessageTimeoutW($h, 0x10, [IntPtr]0, [IntPtr]0, 2, 5000, [ref]$res) | Out-Null }
function WaitShown([int]$ms) {
  $h = [IntPtr]::Zero; $sw = [Diagnostics.Stopwatch]::StartNew()
  while ($sw.ElapsedMilliseconds -lt $ms -and ($h -eq [IntPtr]::Zero -or -not [G]::IsWindowVisible($h))) { $h = SettingsWin; Start-Sleep -Milliseconds 5 }
  return $h
}
function Reopen([string]$way) {
  trap { PfTrap $_; continue }
  Case "$way closed, opened again at once, the close box clicked"
  $rows = @(); $stayed = 0; $both = 0
  for ($k = 0; $k -lt [int]$Count -and (PfAlive); $k++) {
    ParkMouse
    $n0 = @(Get-Content (PfLogPath) -Encoding UTF8).Count
    OpenUi
    $h = WaitShown 4000
    Start-Sleep -Milliseconds 40
    SendClose $h
    OpenUi
    $h2 = WaitShown 3000
    $r = Rect $h2
    [G]::MoveTo($r.R - 30, $r.T + 15); Start-Sleep -Milliseconds 30
    [G]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 60; [G]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
    $sw = [Diagnostics.Stopwatch]::StartNew()
    while (-not (Gone $h2) -and $sw.ElapsedMilliseconds -lt 3000) { Start-Sleep -Milliseconds 5 }
    $ms = [int]$sw.ElapsedMilliseconds
    Start-Sleep -Milliseconds 1500
    $log = @(Get-Content (PfLogPath) -Encoding UTF8 | Select-Object -Skip $n0)
    $first = if (@($log -match 'close asked while the page loads').Count) { 'loading' } elseif (@($log -match 'close asked; hidden while the page finishes its edit').Count) { 'drawn' } else { 'other' }
    $again = @($log -match 'the open window is asked to the front').Count
    $kept = @($log -match '(goes now unless it was opened again|the wait for the page is over) reopened=true').Count
    if ($again -gt 0) { $both++ }
    if ($ms -ge 3000) { $stayed++ }
    $rows += "$k`t$first`t$again`t$kept`t$ms"
    if (-not (Gone (SettingsWin))) { SendClose (SettingsWin); Start-Sleep -Milliseconds 1500 }
    if (-not (Gone (SettingsWin))) { SendClose (SettingsWin); Start-Sleep -Milliseconds 1500 }
  }
  @("try`tfirst close`tshown again`tkept by the log`tgone after") + $rows | Add-Content "$PfShots\reopen-$way.tsv" -Encoding ASCII
  $said = "tries $($rows.Count); the window was shown again before the first close was over in $both; the click left the window (3 s) in $stayed"
  Log "RESULT $way $said"
  Check "$way the second open came while the first close was still under way (the case is met)" ($both -gt 0) $said
  Check "$way a click on the close box closes the window that was opened again" ($stayed -eq 0 -and $rows.Count -eq [int]$Count) $said
}
PfStart -Lang 'zh-CN'
Start-Sleep -Seconds 6
# One open before the measured ones: the browser's own first start on this box.
OpenUi
PfWaitLog 'settings: page drawn' 12 | Out-Null
SendClose (SettingsWin)
Start-Sleep -Seconds 3
Reopen 'L'
