# GitHub #326 (pull request #328): the order by hand inside a folder. A folder fence on a folder
# of five files; every order is read from the cells (a click and Ctrl+C on each).
#   A  shown by size, then 手动: the files stay where they are on screen
#   B  a drag puts the last file first; a new file stands after the others; a restart keeps it
#   C  a save the way Word does it (the document renamed to a temporary name, the new copy
#      renamed to the document's name) leaves the document in its place
#   D  a file deleted and written again under its name stands where it stood
#   E  by name and 手动 again: the order by hand is still there
trap { PfTrap $_; continue }
function Sel() {
  [Windows.Forms.Clipboard]::Clear(); Start-Sleep -Milliseconds 40
  Chord 0x11 0x43; Start-Sleep -Milliseconds 200
  return ((@(ClipFiles) | ForEach-Object { [IO.Path]::GetFileNameWithoutExtension($_) }) -join '+')
}
function CellNames($fence, $n) {
  $names = @()
  foreach ($i in 0..($n - 1)) { $p = CellPt $fence $i; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 250; $names += (Sel) }
  return ($names -join ' ')
}
function SortOf($fence) { return "$((FenceGet $fence).sort)" }
# The icon of cell $from let go at the left edge of the first cell.
function DragToFirst($fence, $from) {
  $c0 = CellPt $fence 0; $c1 = CellPt $fence 1; $c = CellPt $fence $from
  $x = $c0[0] - [int](($c1[0] - $c0[0]) / 3)
  [G]::MoveTo($c[0], $c[1]); Start-Sleep -Milliseconds 200
  MDown; Start-Sleep -Milliseconds 120
  Glide $c[0] $c[1] $x $c0[1] 14 30
  Start-Sleep -Milliseconds 700
  MUp; Start-Sleep -Milliseconds 900
}
$box = Join-Path $PfDesk 'Order'
New-Item -ItemType Directory -Path $box | Out-Null
foreach ($f in @(@('a.txt', 10), @('b.txt', 4000), @('c.docx', 200), @('d.txt', 1))) { Set-Content -LiteralPath (Join-Path $box $f[0]) -Value ('x' * $f[1]) -Encoding ASCII -NoNewline }
PfStart
Start-Sleep -Seconds 5
[void](ClearFences)
Pf fence create --portal $box --rect '300,150,560,300' | Out-Null
Start-Sleep -Seconds 3
$id = (@(@(PfJson fence list) | Where-Object { $_ -and $_.kind -eq 'portal' }) | Select-Object -First 1).id

Case 'A shown by size, then by hand'
Pf fence set $id sort size | Out-Null; Start-Sleep -Seconds 1
$size = CellNames $id 4
Check 'A by size the largest file is first' ($size -eq 'b c a d') "cells: $size"
Pf fence set $id sort manual | Out-Null; Start-Sleep -Seconds 1
$hand = CellNames $id 4
Check 'A 手动 chosen there keeps the files where they are' ($hand -eq 'b c a d' -and (SortOf $id) -eq 'manual') "cells: $hand; fence get: $(SortOf $id)"

Case 'B a drag, a new file, a restart'
DragToFirst $id 3
$drag = CellNames $id 4
Check 'B the last file dragged before the first is first' ($drag -eq 'd b c a') "cells: $drag"
Set-Content -LiteralPath (Join-Path $box 'e.txt') -Value 'e' -Encoding ASCII
Start-Sleep -Seconds 3
$new = CellNames $id 5
Check 'B a new file stands after the others' ($new -eq 'd b c a e') "cells: $new"
PfQuit
PfStart
Start-Sleep -Seconds 5
$again = CellNames $id 5
Check 'B after a restart the order is the same' ($again -eq 'd b c a e' -and (SortOf $id) -eq 'manual') "cells: $again; fence get: $(SortOf $id)"

Case 'C a save by rename'
Rename-Item -LiteralPath (Join-Path $box 'c.docx') -NewName '~WRL0001.tmp'
Start-Sleep -Milliseconds 300
Set-Content -LiteralPath (Join-Path $box '~WRD0002.tmp') -Value 'saved' -Encoding ASCII
Rename-Item -LiteralPath (Join-Path $box '~WRD0002.tmp') -NewName 'c.docx'
Start-Sleep -Milliseconds 300
Remove-Item -LiteralPath (Join-Path $box '~WRL0001.tmp')
Start-Sleep -Seconds 3
$saved = CellNames $id 5
Check 'C the document saved by rename is in its place' ($saved -eq 'd b c a e') "cells: $saved"

Case 'D deleted and written again'
Remove-Item -LiteralPath (Join-Path $box 'b.txt')
Start-Sleep -Seconds 3
$gone = CellNames $id 4
Set-Content -LiteralPath (Join-Path $box 'b.txt') -Value 'back' -Encoding ASCII
Start-Sleep -Seconds 3
$back = CellNames $id 5
Check 'D the file that came back under its name stands where it stood' ($gone -eq 'd c a e' -and $back -eq 'd b c a e') "without it: $gone; with it again: $back"

Case 'E by name and by hand again'
Pf fence set $id sort name | Out-Null; Start-Sleep -Seconds 1
$name = CellNames $id 5
Pf fence set $id sort manual | Out-Null; Start-Sleep -Seconds 1
$hand2 = CellNames $id 5
Check 'E the order by hand is still there after another order' ($name -eq 'a b c d e' -and $hand2 -eq 'd b c a e') "by name: $name; by hand: $hand2"
[void](ClearFences)
