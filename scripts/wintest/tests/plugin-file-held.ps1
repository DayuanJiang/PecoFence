# A web plugin's own files are read off the UI thread: the page's request waits (WebView2's deferral)
# and is answered when the bytes are in, and the fences answer meanwhile. Windows can keep the open of
# a file waiting (an antivirus reads a file that was just written, a disk is busy); the handler of the
# page's requests read the file on the UI thread (local_plugin::read_asset), and every fence stood that
# long: 1,005 ms at a page's first file on a box fresh from its image (2026-12-18, plugin-media-files).
# Here the open of the plugin's index.html is kept waiting $HoldMs by assets\hold-open.ps1 (an
# exclusive oplock), the web plugin's fence is made, and a command is asked of PecoFence once the page's
# request for the file waits.
#   run.sh --bin target/wintest-bin tests/plugin-file-held.ps1
trap { PfTrap $_; continue }
if (-not (Get-Variable HoldMs -ErrorAction SilentlyContinue)) { $HoldMs = '1500' }
$HoldMs = [int]$HoldMs

Case 'a web plugin fence loads while the open of its index.html is held'
CloseWindows
PfPlacePlugin 'C:\pf\kit\assets\webdemo' 'webheld'
PfStart -Lang zh-CN
Pf settings set tools.enabled true | Out-Null
ClearFences | Out-Null
$file = (Get-ChildItem "$PfApp\config\plugins\webheld" -Recurse -Filter index.html | Select-Object -First 1).FullName
$out = "$PfRun\hold-index.txt"
Start-Process powershell -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', 'C:\pf\kit\assets\hold-open.ps1', '-Path', $file, '-HoldMs', "$HoldMs", '-Out', $out -WindowStyle Hidden
for ($i = 0; $i -lt 100 -and -not (Test-Path $out); $i++) { Start-Sleep -Milliseconds 100 }
Start-Sleep -Milliseconds 300
$fid = PfPluginFence 'Held' '300,100,420,300' 'webheld'
# The page asks for index.html when its browser is there: the hold begins at that open.
for ($i = 0; $i -lt 400 -and -not ((Get-Content $out -ErrorAction SilentlyContinue) -match 'broke'); $i++) { Start-Sleep -Milliseconds 50 }
$t = [Diagnostics.Stopwatch]::StartNew(); $version = "$(Pf --version)"; $status = PfJson fence get $fid; $asked = $t.ElapsedMilliseconds
$during = -not ((Get-Content $out -ErrorAction SilentlyContinue) -match 'released')
$line = PfWaitLog 'web plugin: file asked for path="index.html" found=true' ([int]($HoldMs / 1000) + 10)
$other = PfWaitLog 'web plugin: file asked for path="app.js" found=true' 10
Start-Sleep -Seconds 2
$hold = (Get-Content $out -ErrorAction SilentlyContinue) -join ' / '
$read = if ("$line" -match 'read_ms=(\d+)') { [int]$Matches[1] } else { -1 }
$stalls = @(Get-Content (PfLogPath) -Encoding UTF8 | ForEach-Object { if ($_ -match 'UI thread responding again ms=(\d+)') { [int]$Matches[1] } })
$longest = if ($stalls.Count) { ($stalls | Measure-Object -Maximum).Maximum } else { 0 }
Log "UI thread stood $longest ms at the longest ($($stalls -join ', ')); read_ms=$read; two calls of the CLI in $asked ms, during the hold: $during"
Check 'the open of index.html was held: armed, another program waited, released' ($hold -match 'armed' -and $hold -match 'broke' -and $hold -match 'released after') $hold
Check 'PecoFence answers a command while the open still waits' ($status -and $asked -lt 800 -and $during) "two calls of the CLI in $asked ms, before the release: $during; $version"
Check 'the page gets index.html when its open comes through, after the hold' ($read -ge $HoldMs - 400) "read_ms=$read | $line"
Check 'and its other files after it' ([bool]$other) "$other"
Check 'the UI thread did not stand meanwhile' ($longest -lt 300) "$longest ms at the longest ($($stalls -join ', '))"
Pf fence delete $fid | Out-Null
