# Feedback #294: a folder opened in a fence (双击文件夹或文件夹快捷方式时在此栅栏内打开) showed its
# files by name while the fence's menu ticked 「手动」 (a fence's first order, which the folder took
# over), and an icon dragged to another place in it was refused without the reason the other orders
# give. Now the order shown is the order named: the tick is on 「按名称」, 「手动」 is greyed where
# there is no order by hand (a folder's files, a smart fence's results), Settings and "fence get" say
# the same, and the refused drag says 「已按名称排序，不能调整顺序」.
#   A  the fence's own icons: 手动 ticked and not greyed, "fence get" says manual
#   B  the folder opened in it: the files by name (2 before 10), 按名称 ticked, 手动 greyed and not
#      ticked, "fence get" says name, a drag inside it shows the reason and changes nothing
#   C  back at the fence's own icons: as A
#   D  a folder fence set to manual from the command line: shown as name, 手动 greyed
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
function SortRows($h) {
  $r = Rect $h
  [G]::RClick($r.L + 200, $r.T + 12); Start-Sleep -Milliseconds 900
  $m = MenuWin 3
  $row = @(MenuRows $m) | Where-Object { $_.text -match '^(Sort by|排序方式)' } | Select-Object -First 1
  if (-not $row) { $t = MenuTexts $m; CloseMenus; return "no Sort by row in: $t" }
  [G]::Click([int](($row.L + $row.R) / 2), [int](($row.T + $row.B) / 2)); Start-Sleep -Milliseconds 900
  $sub = @([W]::Tops('#32768')) | Where-Object { $_ -ne $m } | Select-Object -First 1
  $out = if ($sub) { (@(MenuRows $sub) | Where-Object { $_.text } | Select-Object -First 2 | ForEach-Object { "$($_.text)$(if ($_.state -band 8) { '[ticked]' })$(if ($_.state -band 3) { '[greyed]' })" }) -join ' | ' } else { 'no submenu' }
  CloseMenus; Start-Sleep -Milliseconds 500
  return $out
}
function SortOf($fence) { return "$((FenceGet $fence).sort)" }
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
Check 'B the menu greys the first row (手动) without a tick and ticks the second (按名称)' ($rowsB -match '^[^\[|]*\[greyed\] \| [^\[|]*\[ticked\]$') "rows: $rowsB"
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

Case 'C back at the fence''s own icons'
[G]::Click((Rect $mix).L + 200, (Rect $mix).T + 12); Start-Sleep -Milliseconds 300
[G]::Press(0x08); Start-Sleep -Seconds 2
$rowsC = SortRows $mix
Check 'C the fence''s own icons are in 手动 order again: ticked, not greyed, "fence get" says manual' ("$((FenceGet 'Mix').openedFolder)" -eq '' -and $rowsC -match '^[^|]*\[ticked\] \| [^\[]*$' -and (SortOf 'Mix') -eq 'manual') "openedFolder '$((FenceGet 'Mix').openedFolder)'; rows: $rowsC; fence get: $(SortOf 'Mix')"

Case 'D a folder fence'
Pf fence create --portal $box --rect '800,150,420,300' | Out-Null
Start-Sleep -Seconds 3
$pf = @(@(PfJson fence list) | Where-Object { $_ -and $_.kind -eq 'portal' }) | Select-Object -First 1
Pf fence set $pf.id sort manual | Out-Null
Start-Sleep -Seconds 1
$pw = @([W]::Tops('PecoFence.Fence')) | Where-Object { (Rect $_).L -eq 800 } | Select-Object -First 1
$rowsD = SortRows $pw
Check 'D a folder fence set to manual shows by name: "fence get" says name, 手动 is greyed, 按名称 ticked' ((SortOf $pf.id) -eq 'name' -and $rowsD -match '^[^\[|]*\[greyed\] \| [^\[|]*\[ticked\]$') "fence get: $(SortOf $pf.id); rows: $rowsD"
[void](ClearFences)
