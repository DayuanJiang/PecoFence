# The start while Windows keeps the open of a file it reads waiting, as an antivirus or a busy disk does
# right after a sign-in. The start read three things on the UI thread before any fence showed: the
# targets of the desktop's new shortcuts (.lnk), the addresses of its new internet shortcuts (.url) and
# the wallpaper. A thread reads the desktop and the targets now, the wallpaper's thread is no longer
# waited for on the UI thread, and the start goes on to the fences when both are in, with the message
# loop running meanwhile. What a person sees is the same: the fences come when the reads are done.
#   Part=lnk        a new shortcut to a program on the desktop, its open held
#   Part=url        a new internet shortcut on the desktop, its open held
#   Part=wallpaper  the wallpaper's file (PecoFence is started with --wallpaper and a PNG the steps draw)
# The open is held HoldMs with an oplock (assets\hold-open.ps1). One start per part, one row each in
# start-held.txt and the job's log: the start's own time on the UI thread (startup done ms=), the time it
# waited with the message loop running (waited_ms), when the first fence showed, the hang records.
#   run.sh start-held.ps1 --var Part=lnk,url,wallpaper --var HoldMs=1500
# Measured 2026-12-07 with a hold of 1,500 ms: before the change the UI thread stood 1,606 to 1,671 ms in each part
# and the start took 1,654 to 1,729 ms; after it no hang record, the start's own time 133 to 187 ms, and the first
# fence on screen when the held read was done, as before.
trap { PfTrap $_; continue }
if (-not $Part) { $Part = 'lnk,url,wallpaper' }
if (-not (Get-Variable HoldMs -ErrorAction SilentlyContinue)) { $HoldMs = '1500' }
$HoldMs = [int]$HoldMs
$script:ShRows = @()
Add-Type -AssemblyName System.Drawing
function ShPicture([string]$path) {
  $bmp = New-Object Drawing.Bitmap 1920, 1080
  $g = [Drawing.Graphics]::FromImage($bmp)
  $rnd = New-Object Random 7
  $g.Clear([Drawing.Color]::FromArgb(255, 40, 110, 200))
  for ($i = 0; $i -lt 200; $i++) {
    $b = New-Object Drawing.SolidBrush ([Drawing.Color]::FromArgb(255, $rnd.Next(256), $rnd.Next(256), $rnd.Next(256)))
    $g.FillRectangle($b, $rnd.Next(1920), $rnd.Next(1080), $rnd.Next(40, 500), $rnd.Next(40, 400)); $b.Dispose()
  }
  $g.Dispose(); $bmp.Save($path, [Drawing.Imaging.ImageFormat]::Png); $bmp.Dispose()
}
function ShPart([string]$part) {
  Case "the start while the open of the $part file is held $HoldMs ms"
  if (PfAlive) { PfQuit }
  $cur = PfLogPath
  if (Test-Path $cur) {
    New-Item -ItemType Directory -Force "$PfRun\logs" | Out-Null
    $n = @(Get-ChildItem "$PfRun\logs\app-*.log" -ErrorAction SilentlyContinue).Count + 1
    Copy-Item $cur "$PfRun\logs\app-$n.log"
  }
  # Fences and items as at a first run: every file on the desktop is new to this start.
  Remove-Item -Recurse -Force "$PfApp\config" -ErrorAction SilentlyContinue
  Get-ChildItem -LiteralPath $PfDesk -Filter 'sh-*' -ErrorAction SilentlyContinue | Remove-Item -Force -ErrorAction SilentlyContinue
  $nl = [Environment]::NewLine
  $sh = New-Object -ComObject WScript.Shell
  foreach ($i in 1..3) { $s = $sh.CreateShortcut("$PfDesk\sh-prog$i.lnk"); $s.TargetPath = "$env:WINDIR\System32\mspaint.exe"; $s.Save() }
  foreach ($i in 1..3) { [IO.File]::WriteAllText("$PfDesk\sh-site$i.url", "[InternetShortcut]" + $nl + "URL=https://example.com/$i" + $nl) }
  foreach ($i in 1..3) { [IO.File]::WriteAllText("$PfDesk\sh-doc$i.txt", "x $i") }
  $wall = "$PfRun\sh-wall.png"
  if (-not (Test-Path $wall)) { ShPicture $wall }
  $held = switch ($part) { 'lnk' { "$PfDesk\sh-prog2.lnk" } 'url' { "$PfDesk\sh-site2.url" } default { $wall } }
  # Explorer looks at the new files first; the hold is for PecoFence's open.
  Start-Sleep -Seconds 6
  $out = "$PfRun\hold-$part.txt"
  Remove-Item $out -ErrorAction SilentlyContinue
  Start-Process powershell -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', 'C:\pf\kit\assets\hold-open.ps1', '-Path', $held, '-HoldMs', "$HoldMs", '-WaitSec', '40', '-Out', $out -WindowStyle Hidden
  for ($i = 0; $i -lt 150 -and -not (Test-Path $out); $i++) { Start-Sleep -Milliseconds 100 }
  $armed = "$(Get-Content $out -ErrorAction SilentlyContinue | Select-Object -First 1)"
  if (-not (Test-Path "$PfApp\pecofence.exe")) { New-Item -ItemType Directory -Force $PfApp | Out-Null; Copy-Item "$PfBin\*" $PfApp -Force }
  $env:PECOFENCE_INSTANCE = $PfInst; $env:RUST_LOG = 'pecofence=debug'
  [IO.File]::WriteAllLines("$PfRun\script.txt", [string[]]@('sleep 3600000'), (New-Object Text.UTF8Encoding($false)))
  $t = [Diagnostics.Stopwatch]::StartNew()
  Start-Process "$PfApp\pecofence.exe" -ArgumentList '--portable', '--test-script', "$PfRun\script.txt", '--wallpaper', $wall -WorkingDirectory $PfApp
  $fw = [IntPtr]::Zero
  while ($t.Elapsed.TotalSeconds -lt 60 -and $fw -eq [IntPtr]::Zero) {
    $fw = @([W]::Tops('PecoFence.Fence') | Where-Object { [G]::IsWindowVisible($_) }) | Select-Object -First 1
    if (-not $fw) { $fw = [IntPtr]::Zero; Start-Sleep -Milliseconds 20 }
  }
  $shown = $t.ElapsedMilliseconds
  # Asked through the command line right after the fences show: where the held shortcut was filed.
  $inFence = "$(ItemFence ([IO.Path]::GetFileName($held)))"
  $others = @('sh-prog1.lnk', 'sh-site1.url', 'sh-doc1.txt' | ForEach-Object { "$_ in '$(ItemFence $_)'" }) -join ', '
  Start-Sleep -Seconds 5
  $log = @(Get-Content (PfLogPath) -Encoding UTF8)
  $hold = @(Get-Content $out -ErrorAction SilentlyContinue)
  $doneLine = "$(@($log -match ': startup done ms=') | Select-Object -First 1)"
  $done = if ($doneLine -match ' ms=(\d+)') { [int]$Matches[1] } else { -1 }
  $waited = if ($doneLine -match ' waited_ms=(\d+)') { [int]$Matches[1] } else { 0 }
  $stalls = @($log | ForEach-Object { if ($_ -match 'UI thread responding again ms=(\d+)') { [int]$Matches[1] } })
  $slow = @($log | ForEach-Object { if ($_ -match 'slow message ms=([0-9.]+) msg=(0x[0-9a-f]+)') { if ([double]$Matches[1] -ge 100) { "$($Matches[2]) $([int][double]$Matches[1])" } } }) -join ', '
  $onUi = @($log -match "a shortcut's target took long to read on the UI thread").Count
  $heldBack = @($log -match 'start: (commands or requests|folder changes) came before').Count
  $states = ($hold | ForEach-Object { ($_ -split ' ', 2)[1] -replace ' C:.*', '' -replace ':.*', '' }) -join ', '
  $row = "$part held $HoldMs ms ($states) | start: own $done ms, waited $waited ms with the loop running, first fence after $shown ms | hang records: $(if ($stalls.Count) { $stalls -join ', ' } else { 'none' }) | messages of 100 ms and more: $(if ($slow) { $slow } else { 'none' }) | shortcut targets read on the UI thread: $onUi | held back meanwhile: $heldBack | the held file is in '$inFence'; $others"
  Log $row
  $script:ShRows += $row
  Copy-Item $out "$PfShots\hold-$part.txt" -ErrorAction SilentlyContinue
  Check "$part the hold was armed before the start" ($armed -match 'armed') "$armed"
  Check "$part the held open was met (the oplock broke)" (@($hold -match 'broke').Count -ge 1) ($hold -join ' / ')
  Check "$part the fences came up" ($done -ge 0 -and $fw -ne [IntPtr]::Zero) "$doneLine"
  Check "$part the fences show when the held read is done, as before" ($shown -ge $HoldMs) "first fence after $shown ms; held $HoldMs ms"
  if ($part -ne 'wallpaper') { Check "$part the held shortcut is in a fence when the fences show" ($inFence -ne '') "in '$inFence'; $others" }
  Check "$part the UI thread answered within 300 ms throughout the start (new)" ($stalls.Count -eq 0) "hang records: $($stalls -join ', ')"
  Check "$part the start's own time on the UI thread is under 1 s (new)" ($done -ge 0 -and $done -lt 1000) "own $done ms, waited $waited ms"
  PfQuit
  Get-ChildItem -LiteralPath $PfDesk -Filter 'sh-*' -ErrorAction SilentlyContinue | Remove-Item -Force -ErrorAction SilentlyContinue
}
foreach ($p in ($Part -split ',')) { ShPart $p.Trim() }
[IO.File]::WriteAllLines("$PfRun\start-held.txt", [string[]]$script:ShRows)
Copy-Item "$PfRun\start-held.txt" "$PfShots\start-held.txt" -ErrorAction SilentlyContinue
