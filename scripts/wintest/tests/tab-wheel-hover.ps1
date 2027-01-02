# GitHub #374: with 「鼠标悬停时切换标签页」 on, which is the default, the wheel over the tabs of a
# fence only flickered: a hand on the wheel moves the pointer by a pixel, and the hover switched
# back to the tab under the pointer 50 ms after every notch. The tab under a resting pointer takes
# no hover after a switch that the pointer did not make, until the pointer has left it.
#   A  the title row: the wheel, slow and quick, there and back; then the hover works as before; and the
#      pointer in the gap between two tabs, where a hand that moves it by 3 px comes to either
#   B  Ctrl+Tab with the pointer on a tab
#   C  the tabs in a column at the left (标签栏位置)
#   D  a rolled-up fence
# On 0.5.7 every part fails.   run.sh tests/tab-wheel-hover.ps1
trap { PfTrap $_; continue }
$Tabs = 'Java', 'NET', 'IDE', 'Terms', 'DB', 'Ops'
function Notch([int]$n) { [G]::mouse_event(0x800, 0, 0, [BitConverter]::ToUInt32([BitConverter]::GetBytes([int](120 * $n)), 0), [UIntPtr]::Zero) }
# The pixel or two that a hand on the wheel moves the pointer, and back.
function Tremble() { foreach ($d in 1, 1, -1, -1) { [G]::mouse_event(1, $d, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 25 } }
function ActiveTab() { $q = DumpOf 'Java'; return [array]::IndexOf(@($q.tabs), $IdTitle[$q.active]) }
# Screen point of the middle of tab $i: along the row, or down the column at the left.
function TabMid([int]$i, [switch]$Column) {
  $q = DumpOf 'Java'; $m = $q.rects[$i][0] + $q.rects[$i][1] / 2
  if ($Column) { return @([int]($q.l + $q.ox + 30), [int]($q.t + $q.oy + $m)) }
  return @([int]($q.l + $q.ox + $m), [int]($q.t + $q.oy + 18))
}
# From another place onto tab $i, and the hover has had its time.
function RestOn([int]$i, [switch]$Column) {
  $p = TabMid $i -Column:$Column
  [G]::MoveTo($p[0], $p[1] + $(if ($Column) { 0 } else { 60 })); Start-Sleep -Milliseconds 300
  Glide ($p[0] - 6) $p[1] $p[0] $p[1] 3 20
  Start-Sleep -Milliseconds 900
}
# Notches one by one with a trembling hand; the tab shown 0.7 s after each.
function Turn([int]$dir, [int]$times) { $seen = @(); foreach ($k in 1..$times) { Notch $dir; Start-Sleep -Milliseconds 40; Tremble; Start-Sleep -Milliseconds 600; $seen += ActiveTab }; return ($seen -join ',') }

Case 'setup'
CloseWindows
PfStart -Script (DumpScript 250)
Pf settings set featureTips false | Out-Null
Pf settings set rollUp.switchTabOnHover true | Out-Null
ClearFences | Out-Null
$x = 300
foreach ($n in $Tabs) { Pf fence create --title $n --rect "$x,300,520,300" | Out-Null; $x += 15 }
foreach ($n in $Tabs[1..5]) { Pf fence merge $n --into Java | Out-Null; Start-Sleep -Milliseconds 300 }
Start-Sleep -Seconds 1
FenceIds
Check 'the fence has six tabs' (@((DumpOf 'Java').tabs).Count -eq 6) "$((DumpOf 'Java').tabs -join ',')"

Case 'A the wheel over the title row'
RestOn 0
$start = ActiveTab
$down = Turn -1 4
Shot 'A-after-four-notches'
$up = Turn 1 4
Check 'A four notches down with a hand that moves by a pixel show four tabs, one after the other, and four up go back' ($start -eq 0 -and $down -eq '1,2,3,4' -and $up -eq '3,2,1,0') "from $start, down $down, up $up"
foreach ($k in 1..3) { Notch -1; Start-Sleep -Milliseconds 70; Tremble }
Start-Sleep -Milliseconds 700
$quick = ActiveTab
Check 'A three quick notches go three tabs on' ($quick -eq 3) "tab $quick"
RestOn 5
$to5 = ActiveTab
RestOn 0
$to0 = ActiveTab
Check 'A the pointer moved to another tab switches to it, and back on the first one to that' ($to5 -eq 5 -and $to0 -eq 0) "on the last tab: $to5, on the first again: $to0"
Notch -1; Start-Sleep -Milliseconds 300
$p = TabMid 0; Glide $p[0] $p[1] $p[0] ($p[1] + 70) 6 25; Start-Sleep -Milliseconds 300
Glide $p[0] ($p[1] + 70) $p[0] $p[1] 6 25; Start-Sleep -Milliseconds 900
Check 'A the tab the wheel left takes the hover again once the pointer has been away from it' ((ActiveTab) -eq 0) "tab $(ActiveTab)"

$p = TabMid 0; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 500
$q = DumpOf 'Java'; $gap = [int]($q.l + $q.ox + $q.rects[0][0] + $q.rects[0][1] + 2)
[G]::MoveTo($gap, $p[1] + 60); Start-Sleep -Milliseconds 1300; [G]::MoveTo($gap, $p[1]); Start-Sleep -Milliseconds 300
$seen = @()
foreach ($k in 1..3) { Notch -1; Start-Sleep -Milliseconds 60; foreach ($d in 3, -3, 3) { [G]::MoveTo($gap + $d, $p[1]); Start-Sleep -Milliseconds 40 }; Start-Sleep -Milliseconds 900; $seen += ActiveTab; [G]::MoveTo($gap, $p[1]); Start-Sleep -Milliseconds 60 }
Check 'A the same with the pointer in the gap between the first two tabs (#391)' (($seen -join ',') -eq '1,2,3') "$($seen -join ',')"

Case 'B Ctrl+Tab with the pointer on a tab'
RestOn 0
$p = TabMid 0; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 500
$seen = @()
foreach ($k in 1..3) { Chord 0x11 0x09; Start-Sleep -Milliseconds 60; Tremble; Start-Sleep -Milliseconds 600; $seen += ActiveTab }
Check 'B three times Ctrl+Tab go three tabs on while the pointer trembles on the first' (($seen -join ',') -eq '1,2,3') "$($seen -join ',')"

Case 'C the tabs in a column at the left'
Pf settings set tabBar left | Out-Null; Start-Sleep -Seconds 1
[G]::MoveTo(1100, 700); Start-Sleep -Milliseconds 400
RestOn 0 -Column
$start = ActiveTab
$down = Turn -1 4
Shot 'C-after-four-notches'
Check 'C four notches down over the column show four tabs, one after the other' ($start -eq 0 -and $down -eq '1,2,3,4') "from $start, down $down; settings: $((Pf settings get tabBar) -replace '\s+', ' ')"
Pf settings set tabBar top | Out-Null; Start-Sleep -Seconds 1

Case 'D a rolled-up fence'
[G]::MoveTo(1100, 700); Start-Sleep -Milliseconds 400
Pf settings set rollUp.hoverPeek false | Out-Null
Pf fence roll Java | Out-Null; Start-Sleep -Milliseconds 1000
RestOn 0
$start = ActiveTab
$down = Turn -1 4
Shot 'D-after-four-notches'
Check 'D four notches down over the row of a rolled-up fence show four tabs, and it stays rolled up' ($start -eq 0 -and $down -eq '1,2,3,4' -and (DumpOf 'Java').rolled) "from $start, down $down, rolled $((DumpOf 'Java').rolled)"
Pf settings set rollUp.hoverPeek true | Out-Null
[G]::MoveTo(1100, 700); Start-Sleep -Milliseconds 900
RestOn 0; Start-Sleep -Milliseconds 700
$start = ActiveTab
$down = Turn -1 3
Check 'D the same while the pointer keeps the fence open' ($start -eq 0 -and $down -eq '1,2,3') "from $start, down $down"
PfQuit
