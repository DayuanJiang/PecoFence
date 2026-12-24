# Liquid Glass and the idle rebuild of the graphics device (2026-12-07, r8-merge: the two changes that met in
# App::finish_idle_rebuild). The device is made ahead on its own thread (3a5061f3); under Liquid Glass the
# wallpaper's full pictures are decoded on a worker thread before the new device needs them (a51d3b98). Merged:
# the device made ahead waits in PendingDevice.arrived while the pictures are decoded, then goes in.
trap { PfTrap $_; continue }
Case 'Liquid Glass: the idle rebuild with a device made ahead'
CloseWindows
Set-Culture en-US
PfStart
if (-not $Style) { $Style = 'liquidGlass' }
Pf settings set themeStyle $Style | Out-Null
Start-Sleep -Seconds 2
PfQuit
PfStart -Script @('sleep 16000', 'hand-back-gpu', 'sleep 14000', 'hand-back-gpu', 'sleep 3600000')
Start-Sleep -Seconds 44
$log = @(Get-Content (PfLogPath) -Encoding UTF8)
$styleNow = "$((PfJson settings get).themeStyle)"
$asked = @($log -match 'idle rebuild: the new graphics device is being made').Count
$swaps = @($log -match 'render stack rebuilt to hand back')
$restored = @($log | Where-Object { $_ -match 'full pictures were decoded on a worker thread first' } | ForEach-Object { if ($_ -match 'restored=(\w+)') { $Matches[1] } }) -join ', '
$gone = @($log | Where-Object { $_ -match 'render stack rebuild: are the wallpaper' } | ForEach-Object { if ($_ -match '(gone=\w+ same=\w+)') { $Matches[1] } }) -join ', '
$stalls = @($log | ForEach-Object { if ($_ -match 'UI thread responding again ms=(\d+)') { [int]$Matches[1] } })
# The shadows of the texts are drawn on the new device by its own thread; until 2026-12-25 the UI thread drew
# them one after another between these two lines, 18 to 33 ms of the swap.
$inSwap = $false; $drawn = 0; foreach ($l in $log) { if ($l -match 'GPU device rebuilt generation') { $inSwap = $true } elseif ($l -match 'render stack rebuilt to hand back') { $inSwap = $false } elseif ($inSwap -and $l -match 'caption shadow masks made') { $drawn++ } }
$from = 0; for ($i = 0; $i -lt $log.Count; $i++) { if ($log[$i] -match 'idle rebuild: the new graphics device is being made') { $from = $i; break } }
$slow = @($log[$from..($log.Count - 1)] | ForEach-Object { if ($_ -match 'slow message ms=([0-9.]+) msg=(0x[0-9a-f]+)') { if ([double]$Matches[1] -ge 50) { "$($Matches[2]) $([int][double]$Matches[1])" } } }) -join ', '
$times = @($swaps | ForEach-Object { $l = $_; $t = @('ms', 'device_ms', 'waited_ms' | ForEach-Object { if ($l -match " $_=([0-9.]+)") { "$_ $([int][double]$Matches[1])" } }); $t -join ' ' }) -join ' / '
$drops = @($log -match 'the device made ahead is dropped|was not made|ended without one|rebuild for GPU memory failed').Count
$row = "style $styleNow | asked $asked | swaps $($swaps.Count): $times | pictures: $gone | restored by the worker: $restored | messages of 50 ms and more after the first ask: $slow | hang records: $($stalls -join ', ') | dropped or failed: $drops | shadows drawn in the swaps: $drawn"
Log "GI $row"
[IO.File]::WriteAllLines("$PfRun\glass-idle.txt", [string[]]@($row))
Check 'the look is the one asked for and both idle rebuilds put a device made ahead in' ($styleNow -eq "$Style" -and $asked -eq 2 -and $swaps.Count -eq 2 -and $drops -eq 0) $row
Check 'the UI thread answered within 300 ms all along' ($stalls.Count -eq 0) "hang records: $($stalls -join ', ')"
if ($Style -eq 'liquidGlass') { Check 'the wallpaper''s full pictures were decoded on a worker thread before each swap' ($restored -eq 'true, true') "restored: $restored; $gone" }
Check 'no shadow of a text is drawn in the swap' ($swaps.Count -eq 2 -and $drawn -eq 0) "$drawn"
# The swap itself takes 19 to 25 ms on a test box, which draws by software; a device made on this thread took 0.4 s
# and more when Windows was slow with it.
Check 'no window message of 50 ms or more from the first ask on' (-not $slow) "$slow"
Shot 'after'
