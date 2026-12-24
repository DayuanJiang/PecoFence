# Where an icon lands that is dragged out of a fence onto the desktop.
#   W  Windows shows its own desktop icons: the icon goes to the cell in which Windows puts an icon of its own
#      dragged to the same point (up to 0.5.6 it was one cell to the left or above for five of ten points)
#   F  Windows' icons hidden, 自由摆放: the icon goes to the cell under the pointer, out of a fence that shows
#      icons, a list or details (up to 0.5.6 out of a list half the width of the fence to the right of it)
if (-not (Get-Variable Part -ErrorAction SilentlyContinue)) { $Part = 'WF' }
. C:\pf\kit\deskicons.ps1
trap { PfTrap $_; continue }
$ours = 'da.fpx'; $theirs = 'dw.fpx'
$points = @(@(910, 330), @(1000, 500), @(840, 610), @(1040, 300), @(960, 420), @(1120, 640), @(870, 460), @(1190, 370), @(930, 605), @(1070, 540))
function Pos($n) { $a = @([DeskIcons]::List() | Where-Object { $_ -match [regex]::Escape($n) })[0] -split '\|'; return "$($a[1]),$($a[2])" }
# The middle of the icon's picture in the fence Box.
function PictureAt($layout) {
  if ($layout -eq 'icons') { return (ItemPt 'Box' $ours) }
  $f = (FenceGet Box).windowRect
  return @(($f.x + 26), ($f.y + $(if ($layout -eq 'details') { 74 } else { 52 })))
}
function DragOut($layout, $t) {
  Pf item move $ours --to Box | Out-Null; Start-Sleep -Milliseconds 900
  $p = PictureAt $layout; DragTo $p[0] $p[1] $t[0] $t[1] 20; Start-Sleep -Milliseconds 1500
}

Case 'setup'
CloseWindows
foreach ($n in $ours, $theirs) { DeskFile $n | Out-Null }; Start-Sleep -Seconds 3
[DeskIcons]::SetFlags(1, 0) | Out-Null
$own = @()
if ($Part -match 'W') {
  # Windows' own drag of its icon, held in the middle of the picture (48 px), before PecoFence runs.
  foreach ($t in $points) {
    [DeskIcons]::Place($theirs, 700, 200) | Out-Null; Start-Sleep -Milliseconds 1500
    $p = (Pos $theirs) -split ','
    DragTo ([int]$p[0] + 24) ([int]$p[1] + 24) $t[0] $t[1] 20; Start-Sleep -Milliseconds 1500
    $own += (Pos $theirs)
  }
}
Remove-Item -LiteralPath (Join-Path $PfDesk $theirs) -Force
PfStart; ClearFences | Out-Null
Pf fence create --title Box --rect '300,120,420,260' | Out-Null

foreach ($layout in 'icons', 'list', 'details') {
  Pf fence set Box layout $layout | Out-Null; Start-Sleep -Milliseconds 700
  if ($Part -match 'W') {
    Case "W out of $layout, Windows' icons shown"
    Pf settings set hideRealIcons false | Out-Null; Start-Sleep -Seconds 2
    $off = @()
    foreach ($i in 0..($points.Count - 1)) { DragOut $layout $points[$i]; $at = Pos $ours; if ($at -ne $own[$i]) { $off += "$($points[$i] -join ','): Windows $($own[$i]), here $at" } }
    Check "W out of $($layout): the icon stands where Windows puts its own" (-not $off.Count) "$($off.Count) of $($points.Count) elsewhere: $($off -join ' | ')"
    Pf settings set hideRealIcons true | Out-Null; Start-Sleep -Seconds 2
  }
  if ($Part -match 'F') {
    Case "F out of $layout, 自由摆放"
    $off = @()
    foreach ($t in $points[0..5]) {
      DragOut $layout $t
      $it = @(PfJson item list --fence inbox | Where-Object { $_.fileName -eq $ours })[0]
      $c = if ($it) { (FenceGet inbox).desktopCells."$($it.id)" -join ',' } else { 'not on the desktop' }
      # (The middle of the picture is 16 DIPs above that of the cell; at the pointer it can be the cell above.)
      $want = @(foreach ($dy in 0, 16) { "$([math]::Floor(($t[0] - 4) / 80)),$([math]::Floor(($t[1] + $dy - 4) / 96))" })
      if ($want -notcontains $c) { $off += "$($t -join ','): cell $c, wanted $($want -join ' or ')" }
    }
    Check "F out of $($layout): the icon is in the cell under the pointer" (-not $off.Count) "$($off.Count) of 6 elsewhere: $($off -join ' | ')"
  }
}
Case 'end'
PfQuit
Remove-Item -LiteralPath (Join-Path $PfDesk $ours) -Force -ErrorAction SilentlyContinue
