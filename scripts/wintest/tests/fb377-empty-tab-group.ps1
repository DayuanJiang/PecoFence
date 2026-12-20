# Feedback #377: 为空时自动隐藏 on the fences of a group of tabs. Up to 0.5.6 the option did nothing for a
# tab or for a fence with tabs: the group's window stayed, however empty. The window of a group now goes
# while every tab of it is empty and has the option, and is back, where it stood and with every tab, with
# the first icon that comes into any of them. A tab never leaves the strip, and a tab without the option
# keeps the window.
# On 0.5.6 the checks marked (new) fail.
trap { PfTrap $_; continue }
Case 'setup'
CloseWindows
PfStart -Script (DumpScript 250 25)
Pf settings set featureTips false | Out-Null
ClearFences | Out-Null
$wa = [Windows.Forms.Screen]::PrimaryScreen.WorkingArea
function Wins() { return (@(PfDump 5) | ForEach-Object { "$($_.title) [tabs: $(@($_.tabs) -join ', ')]" }) -join ' | ' }
# The window that shows the group, or nothing; with both tabs in its strip.
function GroupWin() { return (DumpOf 'Host') }
function Whole($w) { return ($w -and (@($w.tabs) -join ',') -eq 'Host,Tab2') }
function Place($w) { if (-not $w) { return 'no window' }; return "$($w.l),$($w.t),$($w.r),$($w.b)" }
$f1 = DeskFile 'fb377-a.txt'; $f2 = DeskFile 'fb377-b.txt'
Start-Sleep -Seconds 2

Case 'a fence of its own, as before'
Pf fence create --title Solo --rect "$($wa.Left + 900),$($wa.Top + 100),300,200" | Out-Null
Pf fence set Solo hideWhenEmpty true | Out-Null
Start-Sleep -Seconds 2
Check 'empty and with the option, it has no window' (-not (DumpOf 'Solo')) (Wins)
Pf item move $f2 --to Solo | Out-Null; Start-Sleep -Seconds 2
Check 'with a file, its window is there' ([bool](DumpOf 'Solo')) (Wins)
Pf item move $f2 --to inbox | Out-Null; Start-Sleep -Seconds 2
Check 'empty again, the window is gone' (-not (DumpOf 'Solo')) (Wins)

Case 'a group of two tabs'
Pf fence create --title Host --rect "$($wa.Left + 300),$($wa.Top + 100),400,260" | Out-Null
Pf fence create --title Tab2 --rect "$($wa.Left + 300),$($wa.Top + 420),300,200" | Out-Null
Pf item move $f1 --to Host | Out-Null
Pf fence merge Tab2 --into Host | Out-Null
Start-Sleep -Seconds 2
$w0 = GroupWin
Check 'the group shows both tabs' (Whole $w0) (Wins)
Pf fence set Tab2 hideWhenEmpty true | Out-Null; Start-Sleep -Seconds 2
Check 'an empty tab with the option stays in the strip while the other tab holds a file' (Whole (GroupWin)) (Wins)
Pf fence set Host hideWhenEmpty true | Out-Null; Start-Sleep -Seconds 2
Check 'both tabs with the option, one holds a file: the window is there' (Whole (GroupWin)) (Wins)
Pf item move $f1 --to inbox | Out-Null; Start-Sleep -Seconds 2
Check '(new) every tab empty and with the option: the group''s window is gone' (-not (GroupWin)) (Wins)
Shot '377-all-empty'
$titles = @((PfJson fence list) | ForEach-Object { $_.title })
Check 'both fences of the group are still there' (($titles -contains 'Host') -and ($titles -contains 'Tab2')) ($titles -join ', ')
Pf item move $f1 --to Tab2 | Out-Null; Start-Sleep -Seconds 2
$w = GroupWin
Check 'a file in the second tab: the window is back where it stood, with both tabs' ((Whole $w) -and (Place $w) -eq (Place $w0)) "now $(Place $w) | before $(Place $w0) | $(Wins)"
Shot '377-back'
Pf item move $f1 --to inbox | Out-Null; Start-Sleep -Seconds 2
Check '(new) empty again: gone again' (-not (GroupWin)) (Wins)
Pf fence set Tab2 hideWhenEmpty false | Out-Null; Start-Sleep -Seconds 2
Check 'a tab without the option keeps the window of an empty group' (Whole (GroupWin)) (Wins)
Pf fence set Tab2 hideWhenEmpty true | Out-Null; Start-Sleep -Seconds 2
Check '(new) with the option on that tab again: gone' (-not (GroupWin)) (Wins)
Pf item move $f1 --to Host | Out-Null; Start-Sleep -Seconds 2
Check 'a file in the first tab: back with both tabs' (Whole (GroupWin)) (Wins)

Case 'end'
ClearFences | Out-Null
Remove-Item $f1, $f2 -Force -ErrorAction SilentlyContinue
PfQuit
