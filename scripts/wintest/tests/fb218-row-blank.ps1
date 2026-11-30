# Feedback #218: in the list and details views the whole row was the file, so a drag from
# anywhere in a row dragged the file and a selection rectangle had nowhere to begin in a fence
# full of rows. File Explorer's details view (measured on Server 2025, build 26100, with the
# same files): the icon, the name and the text of the other columns drag the file; the empty
# parts of a row select it on a click and draw a rectangle on a drag.
# These steps make a folder fence with six files, and in the details and the list view press
# on several places of the second row: a click selects the row everywhere; a drag down to
# under the last row drags the file from its icon, name and date, and draws a rectangle that
# selects rows 2 to 6 from the empty parts.
#   run.sh tests/fb218-row-blank.ps1        about 2 minutes, release build
Case 'setup'
CloseWindows
GreyWallpaper
$Dir = 'C:\pf\rows218'
Remove-Item $Dir -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $Dir | Out-Null
1..6 | ForEach-Object { Set-Content -LiteralPath "$Dir\r$_.txt" -Value ('x' * (100 * $_)) -Encoding ASCII }
PfStart -Script (DumpScript 250 10)
Start-Sleep -Seconds 6
ClearFences | Out-Null
Pf fence create --portal $Dir --title 'Rows218' --rect '300,150,640,330' | Out-Null
Pf fence set Rows218 sort name | Out-Null
function Sel218() { $w = DumpOf 'Rows218'; return "$(DumpVal $w 'selected')" }

foreach ($mode in 'details', 'list') {
  Case "$mode view"
  Pf fence set Rows218 layout $mode | Out-Null; Start-Sleep -Seconds 2
  $wr = (FenceGet 'Rows218').windowRect
  # 36 px title row, in the details view the 28 px header, then rows of 28 px.
  $top = $wr.y + 36; if ($mode -eq 'details') { $top += 28 }
  $y2 = [int]($top + 4 + 28 + 14); $yEnd = [int]($top + 4 + 6 * 28 + 40)
  $blankX = $wr.x + 300; $blankY = $wr.y + $wr.h - 16
  # place, x, what a drag from there does
  if ($mode -eq 'details') {
    $date = OcrFind '\bDate\b' $wr.x ($wr.y + 30) $wr.w 40
    $size = OcrFind '\bSize\b' $wr.x ($wr.y + 30) $wr.w 40
    $pts = @(@('the icon', ($wr.x + 22), 'file'), @('the name', ($wr.x + 46), 'file'), @('the Name column right of the name', ($date[0] - 80), 'rectangle'),
      @('the date', ($date[0] + 10), 'file'), @('the Size column left of the size', ($size[0] - 44), 'rectangle'))
  } else {
    $pts = @(@('the icon', ($wr.x + 22), 'file'), @('the name', ($wr.x + 46), 'file'), @('right of the name', ($wr.x + 130), 'rectangle'), @('the far end of the row', ($wr.x + $wr.w - 40), 'rectangle'))
  }
  foreach ($p in $pts) {
    [G]::Click($blankX, $blankY); Start-Sleep -Milliseconds 500
    [G]::Click($p[1], $y2); Start-Sleep -Milliseconds 700
    $click = Sel218
    Check "a click on $($p[0]) selects the row" ($click -eq '1') "selected=$click"
    [G]::Click($blankX, $blankY); Start-Sleep -Milliseconds 500
    [G]::MoveTo($p[1], $y2); Start-Sleep -Milliseconds 200
    MDown; Start-Sleep -Milliseconds 300
    Glide $p[1] $y2 ($p[1] + 30) $yEnd 14 30; Start-Sleep -Milliseconds 400
    Shot "$mode-$($p[0] -replace '\W+', '-')"
    MUp; Start-Sleep -Milliseconds 700
    $drag = Sel218
    [G]::Press(0x1B); Start-Sleep -Milliseconds 300
    if ($p[2] -eq 'rectangle') {
      Check "a drag from $($p[0]) draws a rectangle: rows 2 to 6 are selected" ($drag -eq '5') "selected=$drag"
    } else {
      Check "a drag from $($p[0]) drags the file: one row stays selected" ($drag -eq '1') "selected=$drag"
    }
  }
  # Ctrl: the rectangle adds to what was selected.
  $bx = $pts[2][1]
  [G]::Click($blankX, $blankY); Start-Sleep -Milliseconds 500
  [G]::Click($wr.x + 46, [int]($top + 4 + 14)); Start-Sleep -Milliseconds 500
  [G]::KeyDown(0x11); Start-Sleep -Milliseconds 100
  [G]::MoveTo($bx, $y2); Start-Sleep -Milliseconds 200
  MDown; Start-Sleep -Milliseconds 300
  Glide $bx $y2 ($bx + 30) ([int]($top + 4 + 3 * 28 + 14)) 10 30; Start-Sleep -Milliseconds 300
  MUp; Start-Sleep -Milliseconds 300
  [G]::KeyUp(0x11); Start-Sleep -Milliseconds 500
  $ctrl = Sel218
  Check 'Ctrl held: a rectangle from the empty part of row 2 to row 4 adds them to row 1' ($ctrl -eq '4') "selected=$ctrl"
  [G]::Click($blankX, $blankY); Start-Sleep -Milliseconds 500
}
Check 'the log says that a rectangle began in a row' (@(PfLogAll | Where-Object { $_ -match 'drag from the empty part of a row' }).Count -ge 4) ''
Pf fence delete Rows218 | Out-Null
PfQuit
Remove-Item $Dir -Recurse -Force -ErrorAction SilentlyContinue
