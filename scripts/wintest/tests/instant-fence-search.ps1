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
