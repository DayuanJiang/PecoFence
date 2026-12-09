# Liquid Glass and a lost graphics device (round 2026-12-07). The wallpaper's full pictures leave
# memory with their upload; a rebuilt device needs them again, and the first draw on it decoded
# the wallpaper once more on the UI thread (the recovery's command took 90 to 106 ms on a test box,
# under 20 ms with Fluent). A worker thread decodes them before the device is rebuilt now.
# The device is lost three times by the test-script line device-lost (a debug build), the third
# time with two rebuilds that fail first, as while a driver still resets.
#   --var Style=fluent   the same with the Fluent look (nothing to decode: the comparison)
# On the code before, the check marked (new) fails.
trap { PfTrap $_; continue }
# The rebuilds that fail on purpose write "render stack recovery failed".
$PfAllowLogErrors = $true
Case 'Liquid Glass: the graphics device is lost three times'
CloseWindows
Set-Culture en-US
PfStart
if (-not $Style) { $Style = 'liquidGlass' }
Pf settings set themeStyle $Style | Out-Null
Start-Sleep -Seconds 2
PfQuit
# The third loss comes with two rebuilds that fail first (a driver still resetting).
PfStart -Script @('sleep 12000', 'device-lost 0', 'sleep 5000', 'device-lost 0', 'sleep 5000', 'device-lost 2', 'sleep 9000', 'device-state', 'sleep 3600000')
Start-Sleep -Seconds 34
$log = @(Get-Content (PfLogPath) -Encoding UTF8)
$styleNow = "$((PfJson settings get).themeStyle)"
$cmds = @($log | ForEach-Object { if ($_ -match 'slow command ms=([\d.]+) command="?(\w+)') { if ([double]$Matches[1] -ge 20) { "$($Matches[2]) $([int][double]$Matches[1])" } } }) -join ', '
$msgs = @($log | ForEach-Object { if ($_ -match 'slow message ms=([\d.]+) msg=(\S+)') { if ([double]$Matches[1] -ge 30) { "$([int][double]$Matches[1]) ($($Matches[2]))" } } }) -join ', '
$stalls = @($log | ForEach-Object { if ($_ -match 'UI thread responding again ms=(\d+) command="?(\w+)') { "$($Matches[1]) in $($Matches[2])" } }) -join ', '
$ready = @($log | ForEach-Object { if ($_ -match 'backdrops ready.* (?:elapsed|waited)_ms=(\d+)') { $Matches[1] } }) -join ', '
$worker = @($log | Where-Object { $_ -match 'the wallpaper is decoded on a worker thread' }).Count
$lost = @($log | Where-Object { $_ -match '>> device-lost' }).Count
$rebuilt = @($log | Where-Object { $_ -match 'wallpaper rebuild|render stack|device' } | ForEach-Object { $_ -replace '^\S+\s+\S+\s+', '' } | Select-Object -First 12) -join ' / '
$state = @($log | Where-Object { $_ -match 'device-state lost=' } | ForEach-Object { if ($_ -match '(device-state lost=\S+)') { $Matches[1] } }) -join ', '
$restored = @($log | Where-Object { $_ -match 'full pictures were decoded on a worker thread first' } | ForEach-Object { if ($_ -match 'restored=(\w+)') { $Matches[1] } }) -join ', '
$row = "$state | pictures restored by the worker: $restored | style $styleNow | device lost $lost times | commands of 20 ms and more: $cmds | messages of 30 ms and more: $msgs | hang records: $stalls | backdrops ready (ms): $ready | decodes on a worker thread: $worker"
Log "GD $row"
Log "GD lines: $rebuilt"
[IO.File]::WriteAllLines("$PfRun\glass-device.txt", [string[]]@($row))
Check 'the look is the one asked for, the device was lost three times and every fence has a device again' ($styleNow -eq "$Style" -and $lost -eq 3 -and $state -match 'lost=0/') $row
$long = @($log | ForEach-Object { if ($_ -match 'slow command ms=([\d.]+) command="?DeviceLost') { [int][double]$Matches[1] } } | Where-Object { $_ -ge 50 })
Check '(new) no recovery of the device keeps the UI thread 50 ms or more' ($long.Count -eq 0) "recoveries of 50 ms and more: $($long -join ', ') ms"
if ($Style -eq 'liquidGlass') { Check '(new) the wallpaper''s full pictures were decoded on a worker thread before each rebuild' ($restored -eq 'true, true, true') "restored: $restored" }
Shot 'after'
