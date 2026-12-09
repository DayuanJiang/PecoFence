# Which steps of the Settings page's set-up wait for the browser. From the moment WebView2 hands over the page's
# controller, PecoFence makes eight calls into WebView2's library on the UI thread (SettingsHost::load: the
# web view, its bounds, its background colour, its settings, the message handlers, the document, the
# navigation, visible, the keyboard's hand-over). A debug build with PECOFENCE_TEST_HOLD_AFTER=<step>:<ms> has
# every process of the browser stand still when that step has ended (web_plugin::test_hold_browser); the log's
# line "page set up, step by step" then says which of the steps after it took the time.
# Measured 2026-12-08 on a test box, 0.5 s holds at nine points, the window open and closed while it loads:
# the keyboard's hand-over is the one step that waits (488 to 543 ms); the background colour and the navigation
# return within 11 ms with the browser standing still. (A Windows 11 guest once had 199 ms in the background
# colour and 154 ms in the navigation in one set-up, with every other step 2 to 8 times its usual time.)
# The hand-over stays as it is until Settings has a UI thread of its own; this line fails when another step
# begins to wait.
#   --var After=start,webview,...   the points   --var HoldMs=500
# run.sh with the debug build. About 3 minutes.
if (-not (Get-Variable After -ErrorAction SilentlyContinue)) { $After = 'start,webview,bounds,background,settings,message handler,document,navigation,visible' }
if (-not (Get-Variable HoldMs -ErrorAction SilentlyContinue)) { $HoldMs = 500 }
trap { PfTrap $_; continue }
function PsRound([string]$a, [bool]$closed) {
  $env:PECOFENCE_TEST_HOLD_AFTER = "$($a):$HoldMs"
  PfStart -Lang ''
  Start-Sleep -Seconds 2
  PfStallBegin "the browser's processes stand still for $HoldMs ms during the page's set-up (the steps' own doing)"
  Start-Process "$PfApp\pecofence-cli.exe" -ArgumentList 'settings', 'open-ui' -WindowStyle Hidden | Out-Null
  $h = WaitWin 'PecoFence.Settings' 15
  if ($closed -and $h -ne [IntPtr]::Zero) { $res = [IntPtr]::Zero; [G]::SendMessageTimeoutW($h, 0x10, [IntPtr]0, [IntPtr]0, 2, 5000, [ref]$res) | Out-Null }
  Start-Sleep -Seconds 4
  # The browser's own start can take longer than these 4 s (a fleet box, twice in the rounds of 0.5.6: the page's
  # set-up had not reached the held step yet, and the check read an empty list of steps): the line of the set-up
  # is waited for, 16 s more at most.
  for ($w = 0; $w -lt 64 -and -not @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'settings: page set up, step by step' }).Count; $w++) { Start-Sleep -Milliseconds 250 }
  if ($w -gt 0) { Log "the page's set-up was waited for $($w * 250) ms more" }
  PfStallEnd
  $log = @(Get-Content (PfLogPath) -Encoding UTF8)
  $held = @($log | Where-Object { $_ -match 'test: the browser.s processes stand still' }).Count
  $line = @($log | Where-Object { $_ -match 'settings: page set up, step by step' } | Select-Object -Last 1)
  $text = if ("$line" -match 'steps=(.*)$') { $Matches[1].Trim() } else { '' }
  $worst = 0; $focus = 0
  foreach ($m in [regex]::Matches($text, '([a-z ]+)=(\d+)')) { $name = $m.Groups[1].Value.Trim(); $ms = [int]$m.Groups[2].Value; if ($name -eq 'focus') { $focus = $ms } elseif ($ms -gt $worst) { $worst = $ms } }
  $how = if ($closed) { 'closed while it loads' } else { 'open' }
  Log "HELD after '$a', the window $($how): steps $text; the keyboard's hand-over $focus ms, the longest other step $worst ms; holds $held"
  Check "held after '$a', the window $($how): no step but the keyboard's hand-over waits for the browser" ($held -eq 1 -and "$line" -and $worst -lt 100) "steps: $text"
  PfQuit
}
$n = 0
foreach ($closed in @($false, $true)) {
  foreach ($a in ($After -split ',')) {
    $n++
    Case "$n the browser stands still for $HoldMs ms after the step '$a'$(if ($closed) { ', the window closed while it loads' })"
    PsRound $a $closed
  }
}
Remove-Item Env:\PECOFENCE_TEST_HOLD_AFTER -ErrorAction SilentlyContinue
