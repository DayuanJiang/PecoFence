# The first start of PecoFence after a cold boot of the machine, with the first tooltip and the first
# Settings open of that run (round 2026-12-07: the first tooltip kept the UI thread 2.1 s once on a box
# just started; Settings' first open loaded WebView2's library on the UI thread). A Hyper-V guest:
#   run-hyperv.sh --vm PF-Win11-2 <copy with $Part = 'prep'> @restart <copy with $Part = 'first'>
#   Part=prep   a first run: where the first icon of a fence comes up is kept in C:\pf\cold-point.txt
#   Part=first  the pointer rests there, PecoFence starts as soon as the job does, the tooltip comes,
#               then Settings is opened. One row in cold-first.txt and in the job's log: how long the
#               machine was up, the start, the tooltip, Settings' frame and page, the UI thread's
#               longest message, every message of 100 ms or more, the hang watch's records.
# With the web plugin fence at the start: tests/web-library-load.ps1, parts P and W with Plain=0, the
# same way around an @restart.
trap { PfTrap $_; continue }
if (-not (Get-Variable Part -ErrorAction SilentlyContinue)) { $Part = 'first' }
$PointFile = 'C:\pf\cold-point.txt'
if ($Part -eq 'prep') {
  Case 'prep: where the first icon of a fence comes up in a first run'
  PfStart -Lang ''
  Start-Sleep -Seconds 3
  $f = @(PfJson fence list) | ForEach-Object { $_ } | Where-Object { $_ -and $_.kind -ne 'inbox' -and $_.itemCount -gt 0 } | Select-Object -First 1
  $wr = if ($f) { (FenceGet $f.id).windowRect } else { $null }
  if ($wr) { [IO.File]::WriteAllText($PointFile, "$([int]($wr.x + 48)) $([int]($wr.y + 80))") }
  Shot 'prep'
  Check 'prep: a fence with an icon is there and its place is kept' ([bool]$wr) "fence '$($f.title)' at $($wr.x),$($wr.y),$($wr.w),$($wr.h); point $(Get-Content $PointFile -ErrorAction SilentlyContinue)"
  PfQuit
}
if ($Part -eq 'first') {
  Case 'the first start after a cold boot: the first tooltip and the first Settings open'
  $up = [int]((Get-Date) - (Get-CimInstance Win32_OperatingSystem).LastBootUpTime).TotalSeconds
  $desk = [int]((Get-Date) - (Get-Process explorer | Sort-Object StartTime | Select-Object -First 1).StartTime).TotalSeconds
  $pt = @("$(Get-Content $PointFile -ErrorAction SilentlyContinue)" -split ' ' | Where-Object { $_ } | ForEach-Object { [int]$_ })
  if ($pt.Count -ne 2) { $pt = @(1392, 84) }
  [G]::MoveTo($pt[0], $pt[1])
  PfStart -Lang ''
  $tipLine = $null
  for ($i = 0; $i -lt 60 -and -not $tipLine; $i++) {
    Start-Sleep -Milliseconds 250
    $tipLine = @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'infotip shown' })[0]
    if (-not $tipLine -and ($i % 12) -eq 11) { [G]::MoveTo($pt[0] + 1, $pt[1] + 1); Start-Sleep -Milliseconds 60; [G]::MoveTo($pt[0], $pt[1]) }
  }
  Shot 'tip'
  ParkMouse
  Start-Process "$PfApp\pecofence-cli.exe" -ArgumentList 'settings', 'open-ui' -WindowStyle Hidden | Out-Null
  $h = WaitWin 'PecoFence.Settings' 40
  $drawn = PfWaitLog 'settings: page drawn' 40
  Start-Sleep -Seconds 4
  Shot 'settings'
  $log = @(Get-Content (PfLogPath) -Encoding UTF8)
  $ts = { param($l) [DateTimeOffset]::Parse(($l -split '\s+')[0]).ToUnixTimeMilliseconds() }
  $t0 = @($log -match ': process started')[0]
  $since = { param($pattern) $l = @($log -match $pattern)[0]; if ($l -and $t0) { (& $ts $l) - (& $ts $t0) } else { 'none' } }
  $start = if ("$(@($log -match ': startup done ms=')[0])" -match 'startup done ms=(\d+)') { $Matches[1] } else { '?' }
  $tip = 'no tip'
  if ($tipLine) {
    $made = if ($tipLine -match 'made_ms=([0-9.]+)') { [int][double]$Matches[1] } else { 'not logged' }
    $show = if ($tipLine -match 'show_ms=([0-9.]+)') { [int][double]$Matches[1] } else { 'not logged' }
    $tip = "$(& $since 'infotip shown') ms after the process started: window $made ms, show $show ms"
  }
  $prep = @($log | ForEach-Object { if ($_ -match 'first-text preparation done.* ms=([0-9.]+)') { "$([int][double]$Matches[1]) ms on its thread" } })[0]
  $longest = 0; $longestMsg = ''
  foreach ($one in $log) { if ($one -match 'slow message ms=([0-9.]+) msg=(\S+)') { if ([double]$Matches[1] -gt $longest) { $longest = [int][double]$Matches[1]; $longestMsg = $Matches[2] } } }
  $slow = @($log | ForEach-Object { if ($_ -match 'slow message ms=([0-9.]+) msg=(0x[0-9a-f]+)') { if ([double]$Matches[1] -ge 100) { "$($Matches[2]) $([int][double]$Matches[1])" } } }) -join ', '
  $stalls = @($log | ForEach-Object { if ($_ -match 'UI thread responding again ms=(\d+) command="?(\w+)') { "$($Matches[1]) in $($Matches[2])" } })
  $asked = if ("$(@($log -match 'settings: WebView2 environment asked for')[0])" -match ' ms=(\d+)') { $Matches[1] } else { 'not logged' }
  $row = "machine up $up s, desktop $desk s | start $start ms | first tooltip $tip | first-text preparation: $prep | Settings: frame $(& $since 'settings: window frame shown') ms, page drawn $(& $since 'settings: page drawn') ms after the process started; the ask for WebView2 kept the UI thread $asked ms | longest message of the UI thread $longest ms ($longestMsg) | messages of 100 ms or more: $slow | hang records: $($stalls -join ', ')"
  Log "COLD $row"
  [IO.File]::WriteAllLines("$PfRun\cold-first.txt", [string[]]@($row))
  Copy-Item "$PfRun\cold-first.txt" "$PfShots\cold-first.txt" -ErrorAction SilentlyContinue
  Check 'the first tooltip showed' ([bool]$tipLine) $tip
  Check 'Settings came up with its page' ($h -ne [IntPtr]::Zero -and [bool]$drawn) "window=$h"
  Check 'the UI thread''s longest message is under 300 ms' ($longest -lt 300) "longest $longest ms ($longestMsg); 100 ms or more: $slow; hang records: $($stalls -join ', ')"
  CloseWindows
}
