# Feedback #217, point 2: 排序方式 has 升序 and 降序 in place of 倒序, as File Explorer's Sort by.
# The ticked one says how the icons stand; a newly chosen order starts in its usual direction
# (by name with A, by size with the largest); the menu of a loose icon has the same rows.
#   run.sh sort-direction.ps1
function SortMenu([scriptblock]$open) {
  & $open | Out-Null; Start-Sleep -Milliseconds 900
  $m = MenuWin 3
  $row = @(MenuRows $m) | Where-Object { $_.text -match '^Sort by' } | Select-Object -First 1
  if (-not $row) { Log "no Sort by row in: $(MenuTexts $m)"; CloseMenus; return [IntPtr]::Zero }
  [G]::Click([int](($row.L + $row.R) / 2), [int](($row.T + $row.B) / 2)); Start-Sleep -Milliseconds 900
  return (@([W]::Tops('#32768')) | Where-Object { $_ -ne $m } | Select-Object -First 1)
}
# The ticked rows of the submenu, and whether it has the old row.
function Ticked($sub) {
  $rows = @(MenuRows $sub | Where-Object { $_.text })
  $script:AllRows = ($rows | ForEach-Object { $_.text }) -join ', '
  return (($rows | Where-Object { $_.state -band 8 } | ForEach-Object { $_.text }) -join ' + ')
}
# Opens the submenu, reads what is ticked, then chooses a row ('' chooses nothing).
function PickSort([string]$pick, [scriptblock]$open = $OpenFence) {
  $sub = SortMenu $open
  if (-not $sub -or $sub -eq [IntPtr]::Zero) { return 'no submenu' }
  $t = Ticked $sub
  if ($pick) {
    $r = @(MenuRows $sub) | Where-Object { $_.text -eq $pick } | Select-Object -First 1
    if ($r) { [G]::Click([int](($r.L + $r.R) / 2), [int](($r.T + $r.B) / 2)) } else { Log "no row $pick in $AllRows"; CloseMenus }
  } else { CloseMenus }
  Start-Sleep -Milliseconds 900
  return $t
}
function CellNames($fence, $n) {
  $names = @()
  foreach ($i in 0..($n - 1)) {
    $p = CellPt $fence $i; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 250
    [Windows.Forms.Clipboard]::Clear(); Start-Sleep -Milliseconds 40
    Chord 0x11 0x43; Start-Sleep -Milliseconds 200
    $names += ((@(ClipFiles) | ForEach-Object { [IO.Path]::GetFileNameWithoutExtension($_) }) -join '+')
  }
  return ($names -join ' ')
}
function Is($what, $ticked, $cells) {
  $t = PickSort ''
  $c = CellNames 'Mix' 3
  $f = FenceGet 'Mix'
  Check $what ($t -eq $ticked -and $c -eq $cells) "ticked '$t', cells '$c', fence get sort=$($f.sort) reverse=$($f.reverse)"
}

$sizes = @{ 'aa.txt' = 3000; 'bb.txt' = 9000; 'cc.txt' = 100 }
$files = @()
foreach ($n in $sizes.Keys) { $p = Join-Path $PfDesk $n; Set-Content -LiteralPath $p -Value ('x' * $sizes[$n]) -Encoding ASCII; $files += $p }
$loose = DeskFile 'loose.txt'
PfStart
Start-Sleep -Seconds 5
[void](ClearFences)
Pf fence create --title 'Mix' --rect '300,150,420,300' | Out-Null
Start-Sleep -Seconds 1
foreach ($p in $files) { Pf item move $p --to Mix | Out-Null }
Pf fence set Mix sort name | Out-Null
Start-Sleep -Seconds 2
$mix = @([W]::Tops('PecoFence.Fence')) | Where-Object { (Rect $_).L -eq 300 } | Select-Object -First 1
$OpenFence = { $r = Rect $mix; [G]::RClick($r.L + 200, $r.T + 12) }

Case 'the fence menu'
Is 'by name: Name and Ascending are ticked, A stands first' 'Name + Ascending' 'aa bb cc'
Check 'the menu has Ascending and Descending and no Reverse order' ($AllRows -match 'Ascending, Descending' -and $AllRows -notmatch 'Reverse') $AllRows
[void](SortMenu $OpenFence); Shot 'sort-submenu'; CloseMenus
[void](PickSort 'Descending')
Is 'Descending: the tick moves and C stands first' 'Name + Descending' 'cc bb aa'
[void](PickSort 'Descending')
Is 'Descending chosen again changes nothing' 'Name + Descending' 'cc bb aa'
[void](PickSort 'Size')
Is 'Size chosen after a descending order: Descending, the largest stands first' 'Size + Descending' 'bb aa cc'
[void](PickSort 'Ascending')
Is 'Ascending: the smallest stands first' 'Size + Ascending' 'cc aa bb'
[void](PickSort 'Name')
Is 'Name chosen after an ascending size: Ascending, A stands first' 'Name + Ascending' 'aa bb cc'

Case 'the command line and a restart'
Pf fence set Mix sort size | Out-Null
Pf fence set Mix reverse true | Out-Null
Start-Sleep -Seconds 1
Is 'reverse of the command line is Ascending for Size' 'Size + Ascending' 'cc aa bb'
PfQuit
PfStart
Start-Sleep -Seconds 5
$mix = @([W]::Tops('PecoFence.Fence')) | Where-Object { (Rect $_).L -eq 300 } | Select-Object -First 1
Is 'after a restart the order and its direction are the same' 'Size + Ascending' 'cc aa bb'

Case 'the menu of a loose icon'
Pf fence set inbox desktopLayout true | Out-Null
Start-Sleep -Seconds 2
$desk = @(@(PfJson fence list) | Where-Object { $_ -and $_.kind -eq 'inbox' }) | Select-Object -First 1
$OpenLoose = { RClickItem $desk.id 'loose' }
$was = PickSort 'Descending' $OpenLoose
$d = FenceGet $desk.id
$now = PickSort '' $OpenLoose
Check 'a loose icon: Descending is chosen and ticked' ($now -match 'Descending$' -and $was -match 'Ascending$' -and $d.reverse) "before '$was', after '$now', fence get sort=$($d.sort) reverse=$($d.reverse)"
Check 'the log has the choice' ((LogCount 'sort order chosen in a menu.*icon menu|icon menu.*sort order chosen in a menu') -ge 1 -or (LogCount 'sort order chosen in a menu') -ge 7) "lines: $(LogCount 'sort order chosen in a menu')"
[void](ClearFences)
