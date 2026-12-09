# The wallpaper's decode off the UI thread (round 2026-12-07). PecoFence decoded the wallpaper,
# with its blur and tint, on the UI thread whenever the backdrops were built again: a configuration
# import, a change of the colour mode or the look, of the scale or the monitors, and a wallpaper it
# had not seen. A worker thread decodes now, and the fences take the result when it is there.
#   I  a configuration import (the same look: the backdrops are built again)
#   T  the colour mode switched to dark and back to light: the fence takes the new colours and the
#      new backdrop in one step, as before (recorded: --var Rec=before or Rec=after names the clip)
#   W  a wallpaper not seen before (the picture file is rewritten; the check every 5 s finds it)
# --var Big=0: the box's own wallpaper. Default: PecoFence is started with --wallpaper and a PNG of
# 7680x4320 the steps draw, so that the decode is long enough to see on a screen of 1600x900 (the
# box's own wallpaper takes 0.07 to 0.09 s there, a 4K monitor's about four times that).
# One row per action in decode.txt and the job's log: the command's time, the UI thread's longest
# message, the hang records, the log's "backdrops ready" time. On the code before, the checks
# marked (new) fail with the big picture.
trap { PfTrap $_; continue }
if (-not $Part) { $Part = 'ITW' }
if ($null -eq $Big) { $Big = 1 }
if (-not $Runs) { $Runs = 3 }
$script:WdRows = @()
Add-Type -AssemblyName System.Drawing
function WdPicture([string]$path, [int]$hue) {
  $bmp = New-Object Drawing.Bitmap 7680, 4320
  $g = [Drawing.Graphics]::FromImage($bmp)
  $rnd = New-Object Random $hue
  $g.Clear([Drawing.Color]::FromArgb(255, $hue, 110, 255 - $hue))
  for ($i = 0; $i -lt 900; $i++) {
    $b = New-Object Drawing.SolidBrush ([Drawing.Color]::FromArgb(255, $rnd.Next(256), $rnd.Next(256), $rnd.Next(256)))
    $g.FillRectangle($b, $rnd.Next(7680), $rnd.Next(4320), $rnd.Next(40, 900), $rnd.Next(40, 700)); $b.Dispose()
  }
  $g.Dispose()
  # A PNG: Windows decodes every pixel of it (a JPEG of this size is decoded at an eighth).
  $bmp.Save($path, [Drawing.Imaging.ImageFormat]::Png); $bmp.Dispose()
}
function WdStart() {
  if (Get-Process pecofence -ErrorAction SilentlyContinue) { PfQuit }
  $cur = PfLogPath
  if (Test-Path $cur) {
    New-Item -ItemType Directory -Force "$PfRun\logs" | Out-Null
    $n = @(Get-ChildItem "$PfRun\logs\app-*.log" -ErrorAction SilentlyContinue).Count + 1
    Copy-Item $cur "$PfRun\logs\app-$n.log"
  }
  if (-not (Test-Path "$PfApp\pecofence.exe")) { Copy-Item "$PfBin\*" $PfApp -Force }
  $env:PECOFENCE_INSTANCE = $PfInst
  $env:RUST_LOG = 'pecofence=debug'
  [IO.File]::WriteAllLines("$PfRun\script.txt", [string[]]@('sleep 3600000'), (New-Object Text.UTF8Encoding($false)))
  $a = @('--portable', '--test-script', "$PfRun\script.txt")
  if ([int]$Big) { $a += @('--wallpaper', "$PfRun\wd-wall.png") }
  Start-Process "$PfApp\pecofence.exe" -ArgumentList $a -WorkingDirectory $PfApp
  $h = WaitWin 'PecoFence.Control' 20 -Hidden
  Log "started $PfInst control=$h big=$Big"
  Start-Sleep -Seconds 3
  Pf settings set language en | Out-Null
  if ($ModGuard -gt 0) { ModLook 'the start' }
}
$script:WdFrom = 0
function WdMark() { $script:WdFrom = @(Get-Content (PfLogPath) -Encoding UTF8).Count }
function WdSince() {
  $all = @(Get-Content (PfLogPath) -Encoding UTF8)
  if ($all.Count -le $script:WdFrom) { return @() }
  return @($all[$script:WdFrom..($all.Count - 1)])
}
# Waits for a line since the mark; the line or $null.
function WdWait([string]$pattern, [int]$sec = 12) {
  for ($k = 0; $k -lt $sec * 5; $k++) { $m = @(WdSince | Where-Object { $_ -match $pattern }) | Select-Object -First 1; if ($m) { return $m }; Start-Sleep -Milliseconds 200 }
  return $null
}
function WdRow([string]$what) {
  $l = @(WdSince)
  $cmds = @($l | ForEach-Object { if ($_ -match 'slow command ms=([\d.]+) command="?(\w+)') { if ([double]$Matches[1] -ge 20) { "$($Matches[2]) $([int][double]$Matches[1])" } } })
  $worst = 0
  foreach ($c in $cmds) { $ms = [int](($c -split ' ')[1]); if ($ms -gt $worst) { $worst = $ms } }
  $msgs = @($l | ForEach-Object { if ($_ -match 'slow message ms=([\d.]+)') { [double]$Matches[1] } })
  $longest = if ($msgs.Count) { [int](($msgs | Measure-Object -Maximum).Maximum) } else { 0 }
  $stalls = @($l | ForEach-Object { if ($_ -match 'UI thread responding again ms=(\d+)') { $Matches[1] } }) -join ', '
  $ready = @($l | ForEach-Object { if ($_ -match 'backdrops ready.* elapsed_ms=(\d+)') { $Matches[1] } }) -join ', '
  $worker = @($l | Where-Object { $_ -match 'the wallpaper is decoded on a worker thread' }).Count
  $row = "$what | commands of 20 ms and more: $($cmds -join ', ') | longest message of the UI thread $longest ms | hang records: $stalls | backdrops ready after (ms): $ready | decodes on a worker thread: $worker"
  Log "WD $row"
  $script:WdRows += $row
  [IO.File]::WriteAllLines("$PfRun\decode.txt", [string[]]$script:WdRows)
  return @{ worst = $worst; longest = $longest; stalls = $stalls; ready = $ready; worker = $worker }
}

Case 'setup'
CloseWindows
Set-Culture en-US
if ([int]$Big) {
  WdPicture "$PfRun\wd-a.png" 40
  WdPicture "$PfRun\wd-b.png" 200
  Copy-Item "$PfRun\wd-a.png" "$PfRun\wd-wall.png" -Force
  Check 'setup: the two pictures of 7680x4320 are drawn' ((Test-Path "$PfRun\wd-a.png") -and (Test-Path "$PfRun\wd-b.png")) "$([int]((Get-Item "$PfRun\wd-a.png").Length / 1MB)) MB and $([int]((Get-Item "$PfRun\wd-b.png").Length / 1MB)) MB"
}
WdStart
Pf settings set featureTips false | Out-Null
Pf settings set theme light | Out-Null
Start-Sleep -Seconds 2
ClearFences
Pf fence create --title 'Look' --rect '120,110,420,230' | Out-Null
Start-Sleep -Seconds 2
$Ctl = [G]::FindWindowW('PecoFence.Control', [NullString]::Value)
Pf config export "$PfRun\wd-export.json" | Out-Null
Check 'setup: the configuration is exported' (Test-Path "$PfRun\wd-export.json") ''
ParkMouse

function WdImport([int]$n) {
  trap { PfTrap $_; continue }
  Case "I$n a configuration import"
  WdMark
  $sw = [Diagnostics.Stopwatch]::StartNew()
  $out = Pf config import "$PfRun\wd-export.json"
  $cli = [int]$sw.ElapsedMilliseconds
  $line = WdWait 'backdrops ready' 15
  $ping = [Th]::MaxPing($Ctl, 800)
  Start-Sleep -Milliseconds 600
  $r = WdRow "I$n import (the command line's call took $cli ms)"
  Check "I$n the import is taken and the backdrops are built again" ("$out" -match 'imported' -and [bool]$line) "answer: $("$out".Trim() -replace '\s+', ' ')"
  Check "I$n (new) the import's command and every message of the UI thread stay under 50 ms" ($r.worst -lt 50 -and $r.longest -lt 50 -and -not $r.stalls) "longest command $($r.worst) ms, longest message $($r.longest) ms, hang records: $($r.stalls); backdrops ready after $($r.ready) ms"
  Check "I$n (new) the decode ran on a worker thread" ($r.worker -ge 1) "decodes on a worker thread: $($r.worker)"
}

function WdTheme([int]$n) {
  trap { PfTrap $_; continue }
  Case "T$n the colour mode switched to dark and back"
  $clip = "$Rec" -and $n -eq 1
  if ($clip) { . C:\pf\kit\rec.ps1; RecStart "theme-$Rec" -X 100 -Y 90 -W 480 -H 270 -Fps 30; Start-Sleep -Milliseconds 700; RecMark 'the colour mode is switched to dark' }
  foreach ($mode in 'dark', 'light') {
    WdMark
    $out = Pf settings set theme $mode
    $line = WdWait 'theme refreshed' 15
    $ping = [Th]::MaxPing($Ctl, 800)
    Start-Sleep -Milliseconds 600
    $l = @(WdSince)
    $iReady = -1; $iTheme = -1
    for ($k = 0; $k -lt $l.Count; $k++) { if ($iReady -lt 0 -and $l[$k] -match 'backdrops ready') { $iReady = $k }; if ($iTheme -lt 0 -and $l[$k] -match 'theme refreshed') { $iTheme = $k } }
    $r = WdRow "T$n to $mode"
    Check "T$n to $($mode): the fences take the theme, with the backdrops built for it first" ([bool]$line -and $iReady -ge 0 -and $iReady -lt $iTheme) "theme refreshed logged=$([bool]$line); backdrops ready at line $iReady, theme refreshed at line $iTheme"
    Check "T$n to $($mode): (new) the command and every message of the UI thread stay under 50 ms" ($r.worst -lt 50 -and $r.longest -lt 50 -and -not $r.stalls) "longest command $($r.worst) ms, longest message $($r.longest) ms, hang records: $($r.stalls); backdrops ready after $($r.ready) ms"
    if ($clip -and $mode -eq 'dark') { Start-Sleep -Milliseconds 800; RecMark 'and back to light' }
  }
  if ($clip) { Start-Sleep -Milliseconds 800; RecStop }
  Shot "t$n-light-again"
}

function WdNew([int]$n) {
  trap { PfTrap $_; continue }
  Case "W$n a wallpaper not seen before"
  if (-not [int]$Big) { Check "W$n needs the steps' own picture (Big=1)" $false 'left out'; return }
  WdMark
  $src = if ($n % 2) { "$PfRun\wd-b.png" } else { "$PfRun\wd-a.png" }
  Copy-Item $src "$PfRun\wd-wall.png" -Force
  (Get-Item "$PfRun\wd-wall.png").LastWriteTime = Get-Date
  $line = WdWait 'wallpaper refreshed' 20
  $ping = [Th]::MaxPing($Ctl, 800)
  Start-Sleep -Milliseconds 600
  $r = WdRow "W$n new wallpaper"
  Check "W$n the fences show the new wallpaper" ([bool]$line) "$(if ($line -match '(wallpaper refreshed.*)$') { $Matches[1] } else { 'no line wallpaper refreshed in 20 s' })"
  Check "W$n (new) every message of the UI thread stays under 50 ms" ($r.longest -lt 50 -and -not $r.stalls) "longest message $($r.longest) ms, hang records: $($r.stalls); backdrops ready after $($r.ready) ms"
  # The same file with a new picture in it: the line says which part of the check's key changed.
  Check "W$n (new) the line names what changed" ($line -match 'differs="?file size or time') "$(if ($line -match '(differs=.*)$') { $Matches[1] } else { 'no differs= in the line' })"
}

if ($Part -match 'I') { for ($i = 1; $i -le [int]$Runs; $i++) { WdImport $i } }
if ($Part -match 'T') { for ($i = 1; $i -le [int]$Runs; $i++) { WdTheme $i } }
if ($Part -match 'W') { for ($i = 1; $i -le [int]$Runs; $i++) { WdNew $i } }
Case 'afterwards'
$theme = "$((PfJson settings get).theme)"
Check 'the colour mode is light again and PecoFence answers' ($theme -eq 'light') "theme=$theme"
