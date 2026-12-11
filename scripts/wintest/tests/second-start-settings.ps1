# A second start of pecofence.exe while PecoFence runs (crates/core/src/second_start.rs, crates/app/src/main.rs):
#   without an argument it asks the running copy for its settings window, but not in that copy's first 30 s
#   (two autostart entries at a sign-in);
#   with --open-settings alone it asks whatever the running copy's age (the Store package's second Start menu
#   entry starts PecoFence so);
#   with any other argument it ends quietly.
# And a first start with --open-settings opens the settings window once PecoFence is up.
function SsCloseSettings() {
  $r = [IntPtr]::Zero; $w = [G]::FindWindowW('PecoFence.Settings', [NullString]::Value)
  if ($w -ne [IntPtr]::Zero) { [G]::SendMessageTimeoutW($w, 0x10, [IntPtr]::Zero, [IntPtr]::Zero, 2, 5000, [ref]$r) | Out-Null }
  for ($i = 0; $i -lt 40; $i++) { $w = [G]::FindWindowW('PecoFence.Settings', [NullString]::Value); if ($w -eq [IntPtr]::Zero -or -not [G]::IsWindowVisible($w)) { return $true }; Start-Sleep -Milliseconds 250 }
  return $false
}
function SsShown() { $w = [G]::FindWindowW('PecoFence.Settings', [NullString]::Value); return ($w -ne [IntPtr]::Zero -and [G]::IsWindowVisible($w)) }
# Starts pecofence.exe again with these arguments and waits until that process has ended.
function SsAgain([string[]]$Arguments) {
  $p = if ($Arguments.Count) { Start-Process "$PfApp\pecofence.exe" -ArgumentList $Arguments -WorkingDirectory $PfApp -PassThru } else { Start-Process "$PfApp\pecofence.exe" -WorkingDirectory $PfApp -PassThru }
  $ended = $p.WaitForExit(15000)
  return [pscustomobject]@{ ended = $ended; code = $(if ($ended) { $p.ExitCode } else { 'still running' }) }
}
function SsOne() { return @(Get-Process pecofence -ErrorAction SilentlyContinue).Count }

Case 'in the running copy''s first 30 s'
PfStart
$started = Get-Date
$first = @(Get-Process pecofence)[0].Id
Check 'no settings window after the start' (-not (SsShown)) ''
$r = SsAgain @()
Start-Sleep -Seconds 4
Check 'a second start without an argument opens nothing yet and ends with 0' (-not (SsShown) -and $r.ended -and $r.code -eq 0 -and (SsOne) -eq 1) "ended=$($r.ended) code=$($r.code) processes=$(SsOne) age $([int]((Get-Date) - $started).TotalSeconds) s"
$r = SsAgain @('--open-settings')
$w = WaitWin 'PecoFence.Settings' 20
$age = [int]((Get-Date) - $started).TotalSeconds
Check 'a second start with --open-settings opens the settings window of the running copy at once' ($w -ne [IntPtr]::Zero -and $age -lt 30 -and $r.ended -and $r.code -eq 0 -and (SsOne) -eq 1 -and @(Get-Process pecofence)[0].Id -eq $first) "window=$w, the running copy was $age s old; second process ended=$($r.ended) code=$($r.code); processes=$(SsOne)"
Check 'the settings window closes' (SsCloseSettings) ''

Case 'other arguments'
foreach ($a in @('--light'), @('--open-settings', '--light'), @('--portable', '--open-settings')) {
  $r = SsAgain $a
  Start-Sleep -Seconds 4
  Check "a second start with '$($a -join ' ')' opens nothing and ends with 0" (-not (SsShown) -and $r.ended -and $r.code -eq 0 -and (SsOne) -eq 1) "ended=$($r.ended) code=$($r.code) processes=$(SsOne)"
}

Case 'after the first 30 s'
$wait = 32 - ((Get-Date) - $started).TotalSeconds
if ($wait -gt 0) { Start-Sleep -Seconds ([int]$wait + 1) }
$r = SsAgain @()
$w = WaitWin 'PecoFence.Settings' 20
Check 'a second start without an argument opens the settings window, as before' ($w -ne [IntPtr]::Zero -and (SsOne) -eq 1 -and @(Get-Process pecofence)[0].Id -eq $first) "window=$w processes=$(SsOne)"
SsCloseSettings | Out-Null
$r = SsAgain @('--open-settings')
$w = WaitWin 'PecoFence.Settings' 20
Check 'and so does one with --open-settings' ($w -ne [IntPtr]::Zero -and (SsOne) -eq 1) "window=$w processes=$(SsOne)"
SsCloseSettings | Out-Null

Case 'a first start with --open-settings'
PfQuit
Start-Sleep -Seconds 2
$env:PECOFENCE_INSTANCE = $PfInst
Start-Process "$PfApp\pecofence.exe" -ArgumentList '--portable', '--open-settings' -WorkingDirectory $PfApp
$c = WaitWin 'PecoFence.Control' 20 -Hidden
$w = WaitWin 'PecoFence.Settings' 40
Check 'PecoFence starts and its settings window opens' ($c -ne [IntPtr]::Zero -and $w -ne [IntPtr]::Zero -and (SsOne) -eq 1) "control=$c settings=$w processes=$(SsOne)"
SsCloseSettings | Out-Null
PfQuit
