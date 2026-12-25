# A light plugin's main.js is read off the UI thread: the plugin starts when the text is in, and the
# fences answer meanwhile. Windows can keep the open of a file waiting (an antivirus reads a file that
# was just written, a disk is busy); App::start_light read main.js on the UI thread, and every fence
# stood that long: 1,666 ms and 442 ms at a plugin's first start on boxes fresh from their image
# (2026-12-18), and with this hold 1,494 ms on the released 0.5.6 and 1,496 ms on the build before the
# change (the job's end check: "stall of 1496 ms").
# Here the open of the plugin's main.js is kept waiting $HoldMs by assets\hold-open.ps1 (an exclusive
# oplock), the plugin fence is made, and a command is asked of PecoFence during the hold.
#   run.sh --bin target/wintest-bin tests/plugin-start-held.ps1
trap { PfTrap $_; continue }
if (-not (Get-Variable HoldMs -ErrorAction SilentlyContinue)) { $HoldMs = '1500' }
$HoldMs = [int]$HoldMs

Case 'a plugin fence starts while the open of its main.js is held'
CloseWindows
PfPlacePlugin 'C:\pf\kit\assets\clock-sample' 'clock-sample'
PfStart -Lang zh-CN
Pf settings set tools.enabled true | Out-Null
ClearFences | Out-Null
$main = (Get-ChildItem "$PfApp\config\plugins\clock-sample" -Recurse -Filter main.js | Select-Object -First 1).FullName
$out = "$PfRun\hold-main.txt"
Start-Process powershell -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', 'C:\pf\kit\assets\hold-open.ps1', '-Path', $main, '-HoldMs', "$HoldMs", '-Out', $out -WindowStyle Hidden
for ($i = 0; $i -lt 100 -and -not (Test-Path $out); $i++) { Start-Sleep -Milliseconds 100 }
Start-Sleep -Milliseconds 300
$t = [Diagnostics.Stopwatch]::StartNew(); $fid = PfPluginFence 'Held' '300,100,360,300' 'clock-sample'; $made = $t.ElapsedMilliseconds
$t = [Diagnostics.Stopwatch]::StartNew(); $version = "$(Pf --version)"; $status = PfJson fence get $fid; $asked = $t.ElapsedMilliseconds
$line = PfWaitLog 'plugin fence starts its main.js' ([int]($HoldMs / 1000) + 8)
Start-Sleep -Seconds 2
$hold = (Get-Content $out -ErrorAction SilentlyContinue) -join ' / '
$read = if ("$line" -match 'read_ms=(\d+)') { [int]$Matches[1] } else { -1 }
Check 'the open of main.js was held: armed, another program waited, released' ($hold -match 'armed' -and $hold -match 'broke' -and $hold -match 'released after') $hold
Check 'the two calls that make the fence come back while the open still waits' ($made -lt $HoldMs - 300) "$made ms of a hold of $HoldMs ms"
Check 'PecoFence answers a command during the hold' ($status -and $asked -lt 800) "two calls of the CLI in $asked ms; $version"
Check 'the plugin starts when its main.js is in, after the hold' ($read -ge $HoldMs - 400) "read_ms=$read | $line"
Check 'and shows its view' ("$(FenceOut $fid)".Trim().Length -gt 0) ((FenceOut $fid) -replace "\r?\n", ' / ')
Pf fence delete $fid | Out-Null
