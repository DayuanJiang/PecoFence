# A key pressed right after Delete. Windows made the progress window of the delete at once,
# hidden, and it had the foreground for about a quarter of a second: Esc pressed then went to
# it and ended PecoFence (an access violation inside Windows' DUI70.dll), any other key was
# lost. Found on build 26100 with fb-peek-keys.ps1 (round 2026-11-27); 0.5.1 fails every case.
#   none   a fence in front, Delete, Esc 150 ms later
#   peek   the same in a Peek over Notepad: the Esc ends the Peek
#   twice  Delete, Delete 150 ms later on two selected... the second file goes too
function Peeking() { $h = [G]::FindWindowW('PecoFence.PeekDimmer', [NullString]::Value); return ($h -ne [IntPtr]::Zero -and [G]::IsWindowVisible($h)) }
function Crashes() { return @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'CRASH \(unhandled' }).Count }
function Running() { return $null -ne (Get-Process pecofence -ErrorAction SilentlyContinue) }
foreach ($v in 'none', 'peek', 'twice') {
  Case "Delete, then a key 150 ms later ($v)"
  Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force
  $files = @(1..3 | ForEach-Object { $f = "$PfDesk\dk$v-$_.txt"; Set-Content $f 'x'; $f })
  PfStart
  ClearFences | Out-Null
  Pf fence create --title Keys --rect '660,30,600,300' | Out-Null
  Start-Sleep -Seconds 2
  Pf item move $files --to Keys | Out-Null
  Start-Sleep -Seconds 2
  if ($v -eq 'peek') {
    Start-Process notepad.exe -WorkingDirectory C:\pf; Start-Sleep -Seconds 2
    $np = [G]::FindWindowW('Notepad', [NullString]::Value)
    [L]::MoveWindow($np, 10, 40, 600, 500, $true) | Out-Null; Start-Sleep -Milliseconds 500
    TitleClick $np
    PeekKey; Start-Sleep -Milliseconds 1200
  } else { DeskClick | Out-Null }
  $pt = ItemPt 'Keys' "dk$v-1"
  [G]::Click($pt[0], $pt[1]); Start-Sleep -Milliseconds 700
  [G]::Press(0x2E); Start-Sleep -Milliseconds 150
  $front = Fg
  if ($v -eq 'twice') {
    # The keyboard is on the next file by now (the focus moves to the neighbour): Space
    # selects it, the second Delete takes it.
    [G]::Press(0x20); Start-Sleep -Milliseconds 150; [G]::Press(0x2E)
  } else { [G]::Press(0x1B) }
  Start-Sleep -Seconds 5
  $gone = -not (Test-Path $files[0])
  Check 'the file is in the Recycle Bin and PecoFence still runs' ($gone -and (Running) -and (Crashes) -eq 0) "gone=$gone running=$(Running) crash lines=$(Crashes) in front at the key: $front"
  if ($v -eq 'peek') { Check 'the Esc ended the Peek' (-not (Peeking)) "peeking=$(Peeking)" }
  if ($v -eq 'twice') { Check 'the second Delete took the next file' (-not (Test-Path $files[1])) "second gone=$(-not (Test-Path $files[1])) third there=$(Test-Path $files[2])" }
  if (Peeking) { [G]::Press(0x1B); Start-Sleep -Seconds 1 }
  if (Running) { PfQuit }
}
# A 0.5.1 run ends with the crash line in its log: that is the failure the checks name.
$PfAllowLogErrors = $true
Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force
