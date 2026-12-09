# The idle rebuild of the graphics device while Windows keeps an open inside D3D11CreateDevice waiting. Windows
# looks the program up in its DirectX database at every device it makes and opens the program's own file for
# that; in the rebuild that hands memory back at an idle point (App::hand_back_gpu_memory) that open kept the UI
# thread 0.4 s once. The device is now made on a thread of its own and put in at the next idle point.
# The steps hold the next open of pecofence.exe HoldMs with an oplock (assets\hold-open.ps1) and have the test
# script ask for the rebuild (hand-back-gpu). One row in device-held.txt. Measured 2026-12-07 with a hold of
# 1,500 ms: before the change the UI thread stood 1,508 ms in the rebuild; after it the rebuild takes 14 ms on
# the UI thread and the device 1,513 ms on its own.
trap { PfTrap $_; continue }
if (-not (Get-Variable HoldMs -ErrorAction SilentlyContinue)) { $HoldMs = '1500' }
Case 'the idle rebuild while an open inside the device creation is held'
PfStart -Lang '' -Script @('sleep 16000', 'hand-back-gpu', 'sleep 3600000')
$out = "$PfRun\hold.txt"
Start-Process powershell -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', 'C:\pf\kit\assets\hold-open.ps1', '-Path', "$PfApp\pecofence.exe", '-HoldMs', $HoldMs, '-WaitSec', '40', '-Out', $out -WindowStyle Hidden
for ($i = 0; $i -lt 100 -and -not (Test-Path $out); $i++) { Start-Sleep -Milliseconds 100 }
$rebuilt = PfWaitLog 'render stack rebuilt to hand back' 30
Start-Sleep -Seconds 3
$log = @(Get-Content (PfLogPath) -Encoding UTF8)
$hold = @(Get-Content $out -ErrorAction SilentlyContinue)
$line = @($log -match 'render stack rebuilt to hand back')[0]
$f = { param($k) if ($line -match " $k=([0-9.]+)") { [int][double]$Matches[1] } else { 'not logged' } }
$asked = @($log -match 'idle rebuild: the new graphics device is being made').Count
$slow = @($log | ForEach-Object { if ($_ -match 'slow message ms=([0-9.]+) msg=(0x[0-9a-f]+)') { if ([double]$Matches[1] -ge 100) { "$($Matches[2]) $([int][double]$Matches[1])" } } }) -join ', '
$stalls = @($log | ForEach-Object { if ($_ -match 'UI thread responding again ms=(\d+)') { [int]$Matches[1] } })
$row = "held $HoldMs ms ($(($hold | ForEach-Object { ($_ -split ' ', 2)[1] -replace ' C:.*', '' -replace ':.*', '' }) -join ', ')) | rebuild: on the UI thread $(& $f 'ms') ms, the device $(& $f 'device_ms') ms, from the ask to the swap $(& $f 'waited_ms') ms | device asked of a thread: $asked | messages of 100 ms or more: $slow | hang records: $($stalls -join ', ')"
Log $row
[IO.File]::WriteAllLines("$PfRun\device-held.txt", [string[]]@($row))
Copy-Item $out "$PfShots\hold.txt" -ErrorAction SilentlyContinue
Check 'the held open was met (the oplock broke)' (@($hold -match 'broke').Count -ge 1) ($hold -join ' / ')
Check 'the render stack was rebuilt' ([bool]$line) "$line"
Check 'the UI thread answered within 300 ms while the open was held' ($stalls.Count -eq 0) "hang records: $($stalls -join ', ')"
