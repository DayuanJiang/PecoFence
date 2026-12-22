# PR #333 (GitHub #332): Ctrl+F and the menu row 筛选… filter an ordinary fence, as they filter a
# folder fence and a smart fence: pinyin initials, a part of a name, no filter in other fences,
# Enter keeps the filter, Esc clears it, nothing moves. Typing without Ctrl+F filters the fence
# from the first letter. An icon dragged among the matches of a fence in manual order goes where
# it is let go. Needs the smart.ps1 helpers (lib.ps1 loads them).
Case 'Ctrl+F in an ordinary fence'
$one = DeskFile 'qa 会议记录 A.txt'
$two = DeskFile 'qa 会议记录 B.txt'
$other = DeskFile 'qa summary.txt'
PfStart -Lang en
Pf fence create --title LocalSearch --rect '160,140,480,320' | Out-Null
Pf item move $one $two $other --to LocalSearch | Out-Null
Start-Sleep -Milliseconds 700
FocusFence LocalSearch
Chord 0x11 0x46
Start-Sleep -Milliseconds 400
Check 'Ctrl+F opens the filter box' (FilterBoxOpen) (Fg)
[G]::Type('hyjl')
Check 'initials find both names' (WaitFilterShown LocalSearch 2) (FilterOf LocalSearch)
Check 'the other fence has no filter' ($null -eq (FilterOf inbox)) (FilterOf inbox)
Chord 0x11 0x41
[G]::Type('umm')
Check 'a part of a name finds the third file' (WaitFilterShown LocalSearch 1) (FilterOf LocalSearch)
[G]::Press(0x0D)
Start-Sleep -Milliseconds 400
Check 'Enter keeps the filter' (-not (FilterBoxOpen) -and (FilterOf LocalSearch).shown -eq 1) (FilterOf LocalSearch)
FocusFence LocalSearch
[G]::Press(0x1B)
Check 'Esc from the fence clears the filter' (WaitFilterGone LocalSearch) (FilterOf LocalSearch)
Check 'membership is unchanged' ((FenceGet LocalSearch).itemCount -eq 3) (FenceGet LocalSearch).itemCount

Case 'the menu row'
$m = FenceMenuOf LocalSearch
$texts = if ($m -ne [IntPtr]::Zero) { MenuTexts $m } else { '(no menu)' }
Check 'the menu of an ordinary fence has Filter…' ($texts -match 'Filter…') "$texts"
$picked = MenuPick '^Filter…' $m
Start-Sleep -Milliseconds 600
Check 'the row opens the filter box' (FilterBoxOpen) "picked '$picked'; $(Fg)"
[G]::Type('zz999')
Check 'no matches' (WaitFilterShown LocalSearch 0) (FilterOf LocalSearch)
[G]::Press(0x1B)
Check 'Esc in the box clears the filter' (WaitFilterGone LocalSearch) (FilterOf LocalSearch)

Case 'typing without Ctrl+F filters the fence'
FocusFence LocalSearch
[G]::Type('hyjl')
Check 'initials find both names' (WaitFilterShown LocalSearch 2) (FilterOf LocalSearch)
Check 'the edit kept the first letter' ((FilterOf LocalSearch).text -eq 'hyjl') (FilterOf LocalSearch)
[G]::Type('zz999')
Check 'no matches' (WaitFilterShown LocalSearch 0) (FilterOf LocalSearch)
[G]::Press(0x0D)
Start-Sleep -Milliseconds 300
Check 'no result to open, the box stays up' (FilterBoxOpen) (Fg)
[G]::Press(0x1B)
Check 'Esc clears the filter' (WaitFilterGone LocalSearch) (FilterOf LocalSearch)

Case 'icons dragged among the matches go where they are let go'
# 报告 A, another file, 报告 B in this order: the filter leaves the two reports. The first one
# dragged behind the second changes places with it (the hidden file keeps its place). Then an
# icon of another fence let go between the two matches stands between them among all the icons
# too, once the filter is gone (the place the window counts is among the shown icons).
CloseWindows
$ra = DeskFile 'zz 报告 A.txt'
$rx = DeskFile 'zz other.txt'
$rb = DeskFile 'zz 报告 B.txt'
$rn = DeskFile 'zz in.txt'
# The desktop's new files are known a moment later.
Start-Sleep -Seconds 2
Pf fence create --title DragSearch --rect '700,140,480,300' | Out-Null
Pf fence create --title DragFrom --rect '700,480,300,200' | Out-Null
foreach ($f in $ra, $rx, $rb) { Pf item move $f --to DragSearch | Out-Null }
Pf item move $rn --to DragFrom | Out-Null
Start-Sleep -Milliseconds 700
function DragOrder() { return (@(@(PfJson item list --fence DragSearch) | ForEach-Object { $_.name }) -join ' | ') }
$was = DragOrder
Check 'the three files are in the fence in the order they were moved' ($was -eq 'zz 报告 A | zz other | zz 报告 B') $was
FocusFence DragSearch
Chord 0x11 0x46
Start-Sleep -Milliseconds 400
[G]::Type('bg')
Check 'the initials leave the two reports' (WaitFilterShown DragSearch 2) (FilterOf DragSearch)
$a = CellPt DragSearch 0; $b = CellPt DragSearch 1
DragTo $a[0] $a[1] ($b[0] + 34) $b[1]
Start-Sleep -Milliseconds 1000
Check 'the filter stays after the drag' ((FilterOf DragSearch).shown -eq 2) (FilterOf DragSearch)
Check 'the two reports changed places, the hidden file kept its own' ((DragOrder) -eq 'zz 报告 B | zz other | zz 报告 A') "was $was, now $(DragOrder)"
$from = CellPt DragFrom 0
DragTo $from[0] $from[1] ($b[0] - 40) $b[1]
Start-Sleep -Milliseconds 1200
Check 'the icon of the other fence is in this fence now, and the filter still shows the two reports' ((FenceGet DragSearch).itemCount -eq 4 -and (FilterOf DragSearch).shown -eq 2) "items $((FenceGet DragSearch).itemCount) $(FilterOf DragSearch)"
FocusFence DragSearch
[G]::Press(0x1B)
Check 'Esc clears the filter' (WaitFilterGone DragSearch) (FilterOf DragSearch)
Check 'it stands between the two reports, where it was let go' ((DragOrder) -eq 'zz 报告 B | zz other | zz in | zz 报告 A') "now $(DragOrder)"
