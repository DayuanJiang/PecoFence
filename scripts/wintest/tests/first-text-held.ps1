# The first tooltip of a run while Windows keeps the open of its font fallback data waiting. GDI opens
# C:\Windows\Fonts\staticcache.dat at the first text of a process that it lays out, with a lock held that every
# later text needs; inside the first tooltip that open kept the UI thread 2.1 s once, on a box just started.
# PecoFence has a thread of its own make Windows do it at the start (platform tooltip::prepare_text), and a
# tooltip that is due before that is over comes when it is.
# Run it with tests/first-text-held.sh (a manual line of the suite): an Administrator's helper beside the job
# points GDI's data file at a copy and holds the copy's next open HoldMs with an oplock (assets\held-admin.ps1,
# assets\hold-open.ps1); pf may not change that value. The steps ask for the hold, start PecoFence with the
# pointer where the first icon of the fence Programs comes up and read from the log how long the UI thread
# stood. One row in text-held.txt. Measured 2026-12-07 with a hold of 2,000 ms: before the change the UI thread
# stood 2,003 ms inside the tooltip; after it no record, the tooltip there 2 s after the start.
trap { PfTrap $_; continue }
if (-not (Get-Variable HoldMs -ErrorAction SilentlyContinue)) { $HoldMs = '2000' }
Case 'the first tooltip while the open of the font fallback data is held'
$out = "$PfRun\hold.txt"
[G]::MoveTo(1392, 84)
# The Administrator's helper (assets\held-admin.ps1, started beside this job) points GDI at the copy and holds it
# now, so that no other program opens the copy before PecoFence does.
[IO.File]::WriteAllText("$PfRun\want-hold.txt", 'now')
for ($i = 0; $i -lt 200 -and -not (Test-Path $out); $i++) { Start-Sleep -Milliseconds 50 }
PfStart -Lang ''
$tipLine = $null
for ($i = 0; $i -lt 60 -and -not $tipLine; $i++) {
  Start-Sleep -Milliseconds 250
  $tipLine = @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'infotip shown' })[0]
  if (-not $tipLine -and $i -eq 12) { [G]::MoveTo(1393, 85); Start-Sleep -Milliseconds 60; [G]::MoveTo(1392, 84) }
}
Start-Sleep -Seconds 4
$log = @(Get-Content (PfLogPath) -Encoding UTF8)
$hold = @(Get-Content $out -ErrorAction SilentlyContinue)
$doneLine = @($log -match 'startup done ms=')[0]
$ts = { param($l) [DateTimeOffset]::Parse(($l -split '\s+')[0]).ToUnixTimeMilliseconds() }
$tip = 'no tip'
if ($tipLine) {
  $after = if ($doneLine) { (& $ts $tipLine) - (& $ts $doneLine) } else { '?' }
  $made = if ($tipLine -match 'made_ms=([0-9.]+)') { [int][double]$Matches[1] } else { 'not logged' }
  $show = if ($tipLine -match 'show_ms=([0-9.]+)') { [int][double]$Matches[1] } else { 'not logged' }
  $tip = "tip $after ms after the start's end: window $made ms, show $show ms"
}
$prep = @($log | ForEach-Object { if ($_ -match 'first-text preparation done.* ms=([0-9.]+)') { "$([int][double]$Matches[1]) ms on its thread" } })[0]
if (-not $prep) { $prep = 'none (the build has no preparation)' }
$putOff = @($log -match 'infotip put off').Count
$slow = @($log | ForEach-Object { if ($_ -match 'slow message ms=([0-9.]+) msg=(0x[0-9a-f]+)') { if ([double]$Matches[1] -ge 100) { "$($Matches[2]) $([int][double]$Matches[1])" } } }) -join ', '
$stalls = @($log | ForEach-Object { if ($_ -match 'UI thread responding again ms=(\d+)') { [int]$Matches[1] } })
$row = "held $HoldMs ms ($(($hold | ForEach-Object { ($_ -split ' ', 2)[1] -replace ' C:.*', '' -replace ':.*', '' }) -join ', ')) | $tip | preparation: $prep | tip put off: $putOff | messages of 100 ms or more: $slow | hang records: $($stalls -join ', ')"
Log $row
[IO.File]::WriteAllLines("$PfRun\text-held.txt", [string[]]@($row))
Copy-Item $out "$PfShots\hold.txt" -ErrorAction SilentlyContinue
Check 'the held open was met (the oplock broke)' (@($hold -match 'broke').Count -ge 1) ($hold -join ' / ')
Check 'a tooltip showed' ([bool]$tipLine) $tip
Check 'the UI thread answered within 300 ms while the open was held' ($stalls.Count -eq 0) "hang records: $($stalls -join ', ')"
