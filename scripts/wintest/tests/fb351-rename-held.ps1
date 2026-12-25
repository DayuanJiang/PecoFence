# Feedback #351 (0.5.6): Enter in an icon's name box froze every fence while Windows kept the rename waiting.
# The hang record of that report names the call: the UI thread stood inside MoveFileExW for over 40 s. The
# rename now runs on a thread of its own, for a file on a local disk as it already did for one on a share.
# The steps hold the next open of the file HoldMs with an oplock (assets\hold-open.ps1), armed while the name
# box is open with the new name typed, and press Enter: the fences answer the command line during the hold, no
# hang record is written, and the file has its new name when the hold ends. For a desktop icon in a fence and
# for a file of a folder fence on a local folder; then Ctrl+Z takes the last rename back, held the same way.
# Runs on a 1600x900 box at 100 %.
trap { PfTrap $_; continue }
if (-not (Get-Variable HoldMs -ErrorAction SilentlyContinue)) { $HoldMs = '7000' }
function RhKey($vk, $ms = 400) { [G]::Press($vk); Start-Sleep -Milliseconds $ms }
function RhBox() {
  for ($i = 0; $i -lt 60; $i++) {
    $h = [G]::FindWindowW('PecoFence.Rename', [NullString]::Value)
    if ($h -ne [IntPtr]::Zero -and [G]::IsWindowVisible($h)) { return $h }
    Start-Sleep -Milliseconds 50
  }
  return [IntPtr]::Zero
}
# The item's cell clicked, F2: the name box.
function RhOpen($fence, $name) {
  $order = @(@(PfJson item list --fence $fence) | ForEach-Object { $_.name })
  $p = CellPt $fence ([array]::IndexOf($order, $name))
  [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 500
  RhKey 0x71 600
  $box = RhBox
  # The first click of a run can go to bringing the fence forward: once more.
  if ($box -eq [IntPtr]::Zero) { [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 500; RhKey 0x71 600; $box = RhBox }
  return $box
}
function Stalls() { return @(PfLogAll | Where-Object { $_ -match 'UI thread took no message for a second|UI thread not responding' }) }
# The name box of $name in $fence takes $new while the file's next open is held: the checks of one case.
function RhHeld($tag, $fence, $name, $new, $old, $renamed) {
  $box = RhOpen $fence $name
  [G]::KeyDown(0x11); [G]::Press(0x41); [G]::KeyUp(0x11); Start-Sleep -Milliseconds 100
  [G]::Type($new); Start-Sleep -Milliseconds 300
  $out = "$PfRun\hold-$tag.txt"
  Start-Process powershell -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', 'C:\pf\kit\assets\hold-open.ps1', '-Path', $old, '-HoldMs', $HoldMs, '-WaitSec', '40', '-Out', $out -WindowStyle Hidden
  for ($i = 0; $i -lt 100 -and -not (Test-Path $out); $i++) { Start-Sleep -Milliseconds 100 }
  Start-Sleep -Milliseconds 300
  $armed = @(Get-Content $out -ErrorAction SilentlyContinue)
  $open = ((RhBox) -ne [IntPtr]::Zero)
  Check "$tag the name box is open and the file's next open is held" ($box -ne [IntPtr]::Zero -and $open -and $armed.Count -eq 1 -and $armed[0] -match 'armed') "box opened: $($box -ne [IntPtr]::Zero), still open: $open; hold: $($armed -join ' / ')"
  $stalls = (Stalls).Count
  [G]::Press(0x0D)
  Start-Sleep -Milliseconds 800
  $sw = [Diagnostics.Stopwatch]::StartNew()
  $names = @(@(PfJson item list --fence $fence) | ForEach-Object { $_.name })
  $ms = $sw.ElapsedMilliseconds
  $hold = @(Get-Content $out -ErrorAction SilentlyContinue)
  $early = Test-Path -LiteralPath $renamed
  Check "$tag the rename waits for the held open" (@($hold -match 'broke').Count -eq 1 -and @($hold -match 'released').Count -eq 0 -and -not $early) "hold: $($hold -join ' / '); new name on the disk already: $early"
  Check "$tag the fences answer the command line within 2 s while the rename waits" ($ms -lt 2000 -and $names -contains $name) "item list took $ms ms; fence $($fence): $($names -join ', ')"
  for ($i = 0; $i -lt 200 -and -not (Test-Path -LiteralPath $renamed); $i++) { Start-Sleep -Milliseconds 100 }
  Start-Sleep -Milliseconds 1500
  ParkMouse
  $names = @(@(PfJson item list --fence $fence) | ForEach-Object { $_.name })
  Copy-Item $out "$PfShots\hold-$tag.txt" -ErrorAction SilentlyContinue
  Shot "$tag-renamed"
  Check "$tag the hold ended: the file has its new name and the fence shows it" ((Test-Path -LiteralPath $renamed) -and -not (Test-Path -LiteralPath $old) -and $names -contains $new -and $names -notcontains $name) "on the disk: $(Test-Path -LiteralPath $renamed); fence $($fence): $($names -join ', ')"
  $newStalls = @(Stalls | Select-Object -Skip $stalls)
  Check "$tag no hang record: the UI thread took its messages during the hold" ($newStalls.Count -eq 0) "$($newStalls.Count) lines: $(($newStalls | ForEach-Object { ($_ -split [char]10)[0] }) -join ' | ')"
  $said = @(PfLogAll | Where-Object { $_ -match 'rename: it waited for the disk' })
  Check "$tag the log says how long the rename waited" ($said.Count -ge 1) "$($said -join ' | ')"
}

Case 'setup'
CloseWindows
$dir = Join-Path $PfRun 'rh-folder'
New-Item -ItemType Directory -Force $dir | Out-Null
Set-Content -LiteralPath (Join-Path $PfDesk 'rh-desk.txt') -Value 'desk'
Set-Content -LiteralPath (Join-Path $dir 'rh-in.txt') -Value 'in'
PfStart -Script @('sleep 3600000')
ClearFences | Out-Null
Pf fence create --title R --rect '300,120,420,300' | Out-Null
Pf item move (Join-Path $PfDesk 'rh-desk.txt') --to R | Out-Null
Pf fence create --portal $dir --title P --rect '800,120,420,300' | Out-Null
ParkMouse; Start-Sleep -Seconds 4

Case '1 a desktop icon in a fence, its rename held'
RhHeld 'D' 'R' 'rh-desk' 'rh-desk-2' (Join-Path $PfDesk 'rh-desk.txt') (Join-Path $PfDesk 'rh-desk-2.txt')
$in = @(@(PfJson item list --fence R) | ForEach-Object { $_.name })
Check 'D the icon stayed in its fence' ($in.Count -eq 1) "fence R: $($in -join ', ')"

Case '2 a file of a folder fence, its rename held'
RhHeld 'P' 'P' 'rh-in' 'rh-in-2' (Join-Path $dir 'rh-in.txt') (Join-Path $dir 'rh-in-2.txt')

Case '3 Ctrl+Z takes the rename back, the rename back held'
$p = CellPt 'P' 0
[G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 500
$out = "$PfRun\hold-Z.txt"
Start-Process powershell -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', 'C:\pf\kit\assets\hold-open.ps1', '-Path', (Join-Path $dir 'rh-in-2.txt'), '-HoldMs', $HoldMs, '-WaitSec', '40', '-Out', $out -WindowStyle Hidden
for ($i = 0; $i -lt 100 -and -not (Test-Path $out); $i++) { Start-Sleep -Milliseconds 100 }
Start-Sleep -Milliseconds 300
$stalls = (Stalls).Count
[G]::KeyDown(0x11); [G]::Press(0x5A); [G]::KeyUp(0x11)
Start-Sleep -Milliseconds 800
$sw = [Diagnostics.Stopwatch]::StartNew()
$names = @(@(PfJson item list --fence P) | ForEach-Object { $_.name })
$ms = $sw.ElapsedMilliseconds
$hold = @(Get-Content $out -ErrorAction SilentlyContinue)
Check 'Z the rename back waits for the held open and the fences answer the command line within 2 s' (@($hold -match 'broke').Count -eq 1 -and @($hold -match 'released').Count -eq 0 -and $ms -lt 2000) "item list took $ms ms; hold: $($hold -join ' / ')"
for ($i = 0; $i -lt 200 -and -not (Test-Path -LiteralPath (Join-Path $dir 'rh-in.txt')); $i++) { Start-Sleep -Milliseconds 100 }
Start-Sleep -Milliseconds 1500
ParkMouse
$names = @(@(PfJson item list --fence P) | ForEach-Object { $_.name })
Copy-Item $out "$PfShots\hold-Z.txt" -ErrorAction SilentlyContinue
Check 'Z the old name is back on the disk and in the fence' ((Test-Path -LiteralPath (Join-Path $dir 'rh-in.txt')) -and $names -contains 'rh-in' -and $names -notcontains 'rh-in-2') "fence P: $($names -join ', ')"
$newStalls = @(Stalls | Select-Object -Skip $stalls)
Check 'Z no hang record' ($newStalls.Count -eq 0) "$($newStalls.Count) lines: $(($newStalls | ForEach-Object { ($_ -split [char]10)[0] }) -join ' | ')"

PfQuit
foreach ($n in 'rh-desk.txt', 'rh-desk-2.txt') { Remove-Item -LiteralPath (Join-Path $PfDesk $n) -Force -ErrorAction SilentlyContinue }
