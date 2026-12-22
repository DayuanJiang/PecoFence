# Settings closed by a posted WM_CLOSE while WebView2 still makes its browser (no controller yet). The window
# was destroyed at once then, and WebView2's own window procedure kept the UI thread 1.2 to 5.9 s ten
# milliseconds later on boxes whose disk the browser's start kept busy (boxes launched from the image without
# the warm-up, the close 1.3 s after the first opening: 28 of 36 closes; once 1,128 ms on a warmed box). Now
# such a close hides the window, and it goes when its page is in it, as a close after the controller's arrival
# always did (Closing::Loading): none of 10 on such boxes.
# Each round is a fresh PecoFence (no browser process of its own yet), Settings opened by the CLI and a
# WM_CLOSE posted D ms after the window showed.
#   --var Delays=50,90,130,170,210,250,290   the waits before the close, one round each
# On a warm box the browser is there after about 250 ms; for the cold case run it as the first job of a box
# launched without warm.ps1, with --var Delays=1300.
trap { PfTrap $_; continue }
if (-not (Get-Variable Delays -ErrorAction SilentlyContinue)) { $Delays = '50,90,130,170,210,250,290' }
Case 'Settings closed while its browser is being made'
$n = 0; $worst = 0; $slowHide = 0; $stayed = 0; $before = 0
foreach ($d in ($Delays -split ',')) {
  $n++
  PfStart -Lang ''
  Start-Sleep -Seconds 4
  $n0 = @(Get-Content (PfLogPath) -Encoding UTF8).Count
  Start-Process "$PfApp\pecofence-cli.exe" -ArgumentList 'settings', 'open-ui' -WindowStyle Hidden | Out-Null
  $h = [IntPtr]::Zero
  for ($i = 0; $i -lt 1500 -and ($h -eq [IntPtr]::Zero -or -not [G]::IsWindowVisible($h)); $i++) { $h = [G]::FindWindowW('PecoFence.Settings', [NullString]::Value); Start-Sleep -Milliseconds 5 }
  Start-Sleep -Milliseconds ([int]$d)
  [L]::PostMessageW($h, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
  $c = [Diagnostics.Stopwatch]::StartNew()
  while ($c.ElapsedMilliseconds -lt 3000 -and [G]::IsWindowVisible($h)) { Start-Sleep -Milliseconds 5 }
  $offMs = [int]$c.ElapsedMilliseconds
  # Hidden at once; destroyed when the page is in it (the browser's start, then the page).
  while ($c.ElapsedMilliseconds -lt 12000 -and [G]::FindWindowW('PecoFence.Settings', [NullString]::Value) -ne [IntPtr]::Zero) { Start-Sleep -Milliseconds 50 }
  $goneMs = [int]$c.ElapsedMilliseconds
  Start-Sleep -Seconds 1
  $log = @(Get-Content (PfLogPath) -Encoding UTF8 | Select-Object -Skip $n0)
  $stalls = @($log | ForEach-Object { if ($_ -match 'UI thread responding again ms=(\d+)') { [int]$Matches[1] } })
  $setups = @($log -match 'page set up, step by step').Count
  $loading = @($log -match 'close asked while the page loads').Count
  $closeMs = @($log | ForEach-Object { if ($_ -match 'slow message ms=([0-9.]+) msg=0x0010') { [int][double]$Matches[1] } } | Measure-Object -Maximum).Maximum
  $row = "close $d ms after the window showed | off the screen after $offMs ms, gone after $goneMs ms | hidden for its page: $([bool]$loading), page set up: $setups | WM_CLOSE took $([int]$closeMs) ms | hang records: $($stalls -join ', ')"
  Log $row
  [IO.File]::AppendAllText("$PfRun\close-early.txt", "$row`r`n")
  if ($stalls.Count) { $worst = [math]::Max($worst, ($stalls | Measure-Object -Maximum).Maximum) }
  if ($offMs -ge 1000) { $slowHide++ }
  if ($goneMs -ge 12000) { $stayed++ }
  if ($loading -and -not $setups) { $before++ }
  PfQuit
  Start-Sleep -Seconds 1
}
Check 'every close took the window off the screen within a second' ($slowHide -eq 0) "$slowHide of $n took longer"
Check 'every window was gone 12 s after its close' ($stayed -eq 0) "$stayed of $n still there"
Check 'no hang record in any round' ($worst -eq 0) "longest $worst ms"
Log "RESULT rounds $n; closes that came before the browser was made and waited hidden for the page: $before"
