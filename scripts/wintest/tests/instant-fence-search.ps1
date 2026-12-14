# Run in the project's isolated Windows test desktop with the smart.ps1 helpers.
Case 'ordinary fence search'
$one = DeskFile 'qa 会议记录 A.txt'
$two = DeskFile 'qa 会议记录 B.txt'
$other = DeskFile 'qa summary.txt'
PfStart -Lang en
Pf fence create --title LocalSearch --rect '160,140,480,320' | Out-Null
Pf item move $one $two $other --to LocalSearch | Out-Null
Start-Sleep -Milliseconds 700
FocusFence LocalSearch
[G]::Type('hyjl')
Check 'initials find both names' (WaitFilterShown LocalSearch 2) (FilterOf LocalSearch)
Check 'the edit kept the first letter' ((FilterOf LocalSearch).text -eq 'hyjl') (FilterOf LocalSearch)
Check 'the other fence has no filter' ($null -eq (FilterOf inbox)) (FilterOf inbox)
[G]::Type('zz999')
Check 'no matches' (WaitFilterShown LocalSearch 0) (FilterOf LocalSearch)
[G]::Press(0x0D)
Start-Sleep -Milliseconds 300
Check 'no result to open, the box stays up' (FilterBoxOpen) (Fg)
[G]::Press(0x1B)
Check 'Esc clears the filter' (WaitFilterGone LocalSearch) (FilterOf LocalSearch)
Check 'membership is unchanged' ((FenceGet LocalSearch).itemCount -eq 3) (FenceGet LocalSearch).itemCount

Case 'Ctrl+F keeps its original Enter behaviour'
FocusFence LocalSearch
Chord 0x11 0x46
Start-Sleep -Milliseconds 400
[G]::Type('umm')
Check 'substring matches' (WaitFilterShown LocalSearch 1) (FilterOf LocalSearch)
[G]::Press(0x0D)
Start-Sleep -Milliseconds 400
Check 'Enter keeps the filter' (-not (FilterBoxOpen) -and (FilterOf LocalSearch).shown -eq 1) (FilterOf LocalSearch)
FocusFence LocalSearch
[G]::Press(0x1B)
Check 'Esc from the fence clears the filter' (WaitFilterGone LocalSearch) (FilterOf LocalSearch)
Case 'an icon dragged among the matches goes where it is let go'
# 报告 A, another file, 报告 B in this order: the filter leaves the two reports. The first one
# dragged behind the second stands behind it, also among all the icons once the filter is gone
# (the place the window counts is among the shown icons; it went nowhere near before).
CloseWindows
$ra = DeskFile 'zz 报告 A.txt'
$rx = DeskFile 'zz other.txt'
$rb = DeskFile 'zz 报告 B.txt'
# The desktop's new files are known a moment later.
Start-Sleep -Seconds 2
Pf fence create --title DragSearch --rect '700,140,480,320' | Out-Null
foreach ($f in $ra, $rx, $rb) { Pf item move $f --to DragSearch | Out-Null }
Start-Sleep -Milliseconds 700
function DragOrder() { return (@(@(PfJson item list --fence DragSearch) | ForEach-Object { $_.name }) -join ' | ') }
$was = DragOrder
Check 'the three files are in the fence in the order they were moved' ($was -eq 'zz 报告 A | zz other | zz 报告 B') $was
FocusFence DragSearch
[G]::Type('bg')
Check 'the initials leave the two reports' (WaitFilterShown DragSearch 2) (FilterOf DragSearch)
$a = CellPt DragSearch 0; $b = CellPt DragSearch 1
DragTo $a[0] $a[1] ($b[0] + 34) $b[1]
Start-Sleep -Milliseconds 1000
Check 'the filter stays after the drag' ((FilterOf DragSearch).shown -eq 2) (FilterOf DragSearch)
FocusFence DragSearch
[G]::Press(0x1B)
Check 'Esc clears the filter' (WaitFilterGone DragSearch) (FilterOf DragSearch)
Check 'the dragged report stands behind the other one, the third file before them' ((DragOrder) -eq 'zz other | zz 报告 B | zz 报告 A') "was $was, now $(DragOrder)"
