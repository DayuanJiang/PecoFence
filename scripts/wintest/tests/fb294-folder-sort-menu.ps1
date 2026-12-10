# Feedback #294: a folder opened in a manual fence starts by name, and a drag explains why
# it cannot reorder the files in that mode. Manual is available for that folder and for a
# folder fence. The selected sort in the menu agrees with "fence get".
function Sel() {
  [Windows.Forms.Clipboard]::Clear(); Start-Sleep -Milliseconds 40
  Chord 0x11 0x43; Start-Sleep -Milliseconds 200
  return ((@(ClipFiles) | ForEach-Object { [IO.Path]::GetFileNameWithoutExtension($_) }) -join '+')
}
# The names at the first $n cells of a fence, each read by a click and Ctrl+C.
function CellNames($fence, $n) {
  $names = @()
  foreach ($i in 0..($n - 1)) { $p = CellPt $fence $i; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 250; $names += (Sel) }
  return ($names -join ' ')
}
# The rows of the fence menu's 排序方式 submenu: "text[ticked][greyed]" of the first two (手动, 按名称).
function SortRows($h, [switch]$Manual) {
  $r = Rect $h
  [G]::RClick($r.L + 200, $r.T + 12); Start-Sleep -Milliseconds 900
  $m = MenuWin 3
  $row = @(MenuRows $m) | Where-Object { $_.text -match '^(Sort by|排序方式)' } | Select-Object -First 1
  if (-not $row) { $t = MenuTexts $m; CloseMenus; return "no Sort by row in: $t" }
  [G]::Click([int](($row.L + $row.R) / 2), [int](($row.T + $row.B) / 2)); Start-Sleep -Milliseconds 900
  $sub = @([W]::Tops('#32768')) | Where-Object { $_ -ne $m } | Select-Object -First 1
  $rows = if ($sub) { @(MenuRows $sub) | Where-Object { $_.text } | Select-Object -First 2 }
  $out = if ($rows) { ($rows | ForEach-Object { "$($_.text)$(if ($_.state -band 8) { '[ticked]' })$(if ($_.state -band 3) { '[greyed]' })" }) -join ' | ' } else { 'no submenu' }
  if ($Manual -and $rows) {
    $first = $rows[0]
    [G]::Click([int](($first.L + $first.R) / 2), [int](($first.T + $first.B) / 2))
  } else {
    CloseMenus
  }
  Start-Sleep -Milliseconds 500
  return $out
}
function SortOf($fence) { return "$((FenceGet $fence).sort)" }
function DragThirdBeforeFirst($fence) {
  $c0 = CellPt $fence 0; $c1 = CellPt $fence 1; $c2 = CellPt $fence 2
  $x = $c0[0] - [int](($c1[0] - $c0[0]) / 3)
  [G]::MoveTo($c2[0], $c2[1]); Start-Sleep -Milliseconds 200
  MDown; Start-Sleep -Milliseconds 120
  Glide $c2[0] $c2[1] $x $c0[1] 14 30
  Start-Sleep -Milliseconds 700
  MUp; Start-Sleep -Milliseconds 900
}
$box = Join-Path $PfDesk 'Box'
New-Item -ItemType Directory -Path $box | Out-Null
foreach ($n in 'file10.txt', 'b.txt', 'file2.txt') { Set-Content -LiteralPath (Join-Path $box $n) -Value $n -Encoding ASCII }
PfStart
Start-Sleep -Seconds 5
[void](ClearFences)
Pf fence create --title 'Mix' --rect '300,150,420,300' | Out-Null
Start-Sleep -Seconds 1
Pf item move $box --to Mix | Out-Null
Pf fence set Mix openFoldersInside true | Out-Null
Start-Sleep -Seconds 2
$mix = @([W]::Tops('PecoFence.Fence')) | Where-Object { (Rect $_).L -eq 300 } | Select-Object -First 1

Case 'A the fence''s own icons'
$rowsA = SortRows $mix
Check 'A the menu ticks the first row (手动) and does not grey it; "fence get" says manual' ($rowsA -match '^[^|]*\[ticked\] \| [^\[]*$' -and (SortOf 'Mix') -eq 'manual') "rows: $rowsA; fence get: $(SortOf 'Mix')"

Case 'B the folder opened in the fence'
$p = CellPt 'Mix' 0
DblClick $p[0] $p[1]
Start-Sleep -Seconds 3
$opened = "$((FenceGet 'Mix').openedFolder)"
$names = CellNames 'Mix' 3
Check 'B the folder shows in the fence, its files by name with 2 before 10' ($opened -match 'Box' -and $names -eq 'b file2 file10') "openedFolder '$opened'; cells: $names"
$rowsB = SortRows $mix
Check 'B the menu enables 手动 and ticks 按名称' ($rowsB -match '^[^\[|]* \| [^\[|]*\[ticked\]$') "rows: $rowsB"
Check 'B "fence get" says name' ((SortOf 'Mix') -eq 'name') "fence get: $(SortOf 'Mix')"
# An icon of the folder held over another place in it: the badge says why it cannot go there.
$n0 = LogCount 'drag badge changed image=None text=.+ about=.+'
$r0 = LogCount 'drag-out finished outcome=Some\(\(true, None\)\)'
$c0 = CellPt 'Mix' 0; $c2 = CellPt 'Mix' 2
[G]::MoveTo($c0[0], $c0[1]); Start-Sleep -Milliseconds 200
MDown; Start-Sleep -Milliseconds 120
Glide $c0[0] $c0[1] ($c2[0] + 60) $c2[1] 14 30
Start-Sleep -Milliseconds 700
$badge = @(PfLogAll | Where-Object { $_ -match 'drag badge changed image=None text=.+ about=.+' }) | Select-Object -Last 1
MUp; Start-Sleep -Milliseconds 900
$after = CellNames 'Mix' 3
Check 'B an icon dragged to another place in the folder: the badge gives the reason with the order''s name' ((LogCount 'drag badge changed image=None text=.+ about=.+') -gt $n0) "badge line: $("$badge" -replace '^.*drag badge changed', '')"
Check 'B the drag ends without an effect and the files stay as they were' ((LogCount 'drag-out finished outcome=Some\(\(true, None\)\)') -gt $r0 -and $after -eq 'b file2 file10') "drags that ended without an effect $((LogCount 'drag-out finished outcome=Some\(\(true, None\)\)') - $r0); cells: $after"

[void](SortRows $mix -Manual)
Check 'B the menu switches the opened folder to manual order' ((SortOf 'Mix') -eq 'manual') "sort: $(SortOf 'Mix')"
DragThirdBeforeFirst 'Mix'
$placed = CellNames 'Mix' 3
Check 'B a local drag reorders the icons of the opened folder' ($placed -eq 'file10 b file2') "cells: $placed"

Case 'C back at the fence''s own icons'
[G]::Click((Rect $mix).L + 200, (Rect $mix).T + 12); Start-Sleep -Milliseconds 300
[G]::Press(0x08); Start-Sleep -Seconds 2
$rowsC = SortRows $mix
Check 'C the fence''s own icons are in 手动 order again: ticked, not greyed, "fence get" says manual' ("$((FenceGet 'Mix').openedFolder)" -eq '' -and $rowsC -match '^[^|]*\[ticked\] \| [^\[]*$' -and (SortOf 'Mix') -eq 'manual') "openedFolder '$((FenceGet 'Mix').openedFolder)'; rows: $rowsC; fence get: $(SortOf 'Mix')"

Case 'D a folder fence'
Pf fence create --portal $box --rect '800,150,420,300' | Out-Null
Start-Sleep -Seconds 3
$pf = @(@(PfJson fence list) | Where-Object { $_ -and $_.kind -eq 'portal' }) | Select-Object -First 1
$pw = @([W]::Tops('PecoFence.Fence')) | Where-Object { (Rect $_).L -eq 800 } | Select-Object -First 1
[void](SortRows $pw -Manual)
$rowsD = SortRows $pw
Check 'D a folder fence set to manual ticks 手动 and reports manual' ((SortOf $pf.id) -eq 'manual' -and $rowsD -match '^[^\[|]*\[ticked\] \| [^\[|]*$') "fence get: $(SortOf $pf.id); rows: $rowsD"
DragThirdBeforeFirst $pf.id
$placed = CellNames $pf.id 3
Check 'D a local drag reorders the icons without moving the files' ($placed -eq 'file10 b file2' -and (Test-Path -LiteralPath (Join-Path $box 'file10.txt'))) "cells: $placed"
Rename-Item -LiteralPath (Join-Path $box 'b.txt') -NewName 'z.txt'
Start-Sleep -Seconds 2
$renamed = CellNames $pf.id 3
Check 'D an external rename keeps the icon in place' ($renamed -eq 'file10 z file2') "cells: $renamed"
Chord 0x11 0x5A; Start-Sleep -Milliseconds 900
$undone = CellNames $pf.id 3
Check 'D Ctrl+Z restores the original order with the new file name' ($undone -eq 'z file2 file10') "cells: $undone"

Case 'E drop onto a child folder icon'
$child = Join-Path $box 'Child'
New-Item -ItemType Directory -Path $child | Out-Null
Start-Sleep -Seconds 2
$before = CellNames $pf.id 4
Check 'E the new folder follows the manually placed files' ($before -eq 'z file2 file10 Child') "cells: $before"
$from = CellPt $pf.id 2; $to = CellPt $pf.id 3
[G]::MoveTo($from[0], $from[1]); Start-Sleep -Milliseconds 200
MDown; Start-Sleep -Milliseconds 120
Glide $from[0] $from[1] $to[0] $to[1] 14 30
Start-Sleep -Milliseconds 700
MUp; Start-Sleep -Seconds 2
Check 'E dropping directly onto the folder icon moves the file into it' ((Test-Path -LiteralPath (Join-Path $child 'file10.txt')) -and -not (Test-Path -LiteralPath (Join-Path $box 'file10.txt'))) "child: $child"
[void](ClearFences)
