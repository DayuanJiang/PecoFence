# The number beside the icon size slider in Settings (GitHub #408, #382), with real keys on a fence of its own: what is
# typed is the size the fence gets, 42 too; the up key counts by one in the box; Enter takes the number, Esc the one
# before, a click elsewhere takes it; 300 gives the largest size. Then every size from 41 to 55 with "whole rows and
# columns when resizing" on: the fence keeps its columns.
#   run.sh scripts/wintest/tests/icon-size-box.ps1
trap { PfTrap $_; continue }
Case 'setup'
CloseWindows
PfStart
Pf settings set featureTips false | Out-Null
Pf settings set snapping.sizeToCells false | Out-Null
ClearFences | Out-Null
$f = PfJson fence create --title 'Sizes' --rect '20,20,300,330'; $id = $(if ($f.fence) { $f.fence.id } else { $f.id })
1..8 | ForEach-Object { DeskFile "gh408 $_.txt" | Out-Null }; Start-Sleep -Seconds 2
Pf item move --glob 'gh408 *' --to $id | Out-Null
Pf settings open-ui | Out-Null
$sw = WaitWin 'PecoFence.Settings' 40; Start-Sleep -Seconds 6
$r = Rect $sw; [void][L]::MoveWindow($sw, 620, 20, ($r.R - $r.L), ($r.B - $r.T), $true); Start-Sleep -Seconds 1
# The middle of an element of the page. (The browser builds the tree for UI Automation once it is asked for: again.)
function Mid($type, $name) {
  $root = [Windows.Automation.AutomationElement]::FromHandle($sw); $script:El = $null
  for ($i = 0; $i -lt 20 -and -not $script:El; $i++) { if ($i) { Start-Sleep -Milliseconds 500 }; $script:El = @($root.FindAll([Windows.Automation.TreeScope]::Descendants, [Windows.Automation.Condition]::TrueCondition) | Where-Object { $_.Current.ControlType.ProgrammaticName -match $type -and $_.Current.Name -match $name })[0] }
  if (-not $script:El) { Log "not found: $type $name"; return $null }
  $b = $script:El.Current.BoundingRectangle; return @([int]($b.X + $b.Width / 2), [int]($b.Y + $b.Height / 2))
}
function ClickOn($type, $name) { $p = Mid $type $name; if ($p) { [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 1200 } }
function Size() { return [int](FenceGet $id).iconSize }
ClickOn 'Hyperlink|ListItem|TabItem|Button' 'Fences$'
ClickOn 'ListItem|CheckBox|DataItem|Text' '^Sizes$'
[void](Mid 'Edit|Spinner' '^Icon size'); if ($script:El) { $script:El.SetFocus(); Start-Sleep -Milliseconds 700 }
$p = Mid 'Edit|Spinner' '^Icon size'

Case 'typed'
Check 'the box is there' ([bool]$p) ''
[G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 200
Chord 0x11 0x41; [G]::Type('42'); [G]::Press(0x0D); Start-Sleep -Milliseconds 900
Check '42 and Enter: the fence has 42' ((Size) -eq 42) "is $(Size)"; Shot 'typed-42'
[G]::Press(0x26); [G]::Press(0x0D); Start-Sleep -Milliseconds 900
Check 'the up key and Enter: 43' ((Size) -eq 43) "is $(Size)"
Chord 0x11 0x41; [G]::Type('90'); [G]::Press(0x1B); Start-Sleep -Milliseconds 800
Check 'Esc: 43 stays' ((Size) -eq 43) "is $(Size)"
Chord 0x11 0x41; [G]::Type('51'); $r = Rect $sw; [G]::Click(($r.L + 300), ($r.B - 30)); Start-Sleep -Milliseconds 900
Check 'a click elsewhere takes 51' ((Size) -eq 51) "is $(Size)"
[G]::Click($p[0], $p[1]); Chord 0x11 0x41; [G]::Type('300'); [G]::Press(0x0D); Start-Sleep -Milliseconds 900
Check '300: the largest size, 128' ((Size) -eq 128) "is $(Size)"

Case 'whole columns'
Pf settings set snapping.sizeToCells true | Out-Null
Pf fence set $id iconSize 41 | Out-Null; Start-Sleep -Milliseconds 800
$first = [int](FenceGet $id).fit.columns
$all = @(42..55 | ForEach-Object { Pf fence set $id iconSize $_ | Out-Null; Start-Sleep -Milliseconds 250; [int](FenceGet $id).fit.columns })
Check 'the fence keeps its columns from 41 to 55' ($first -ge 1 -and @($all | Where-Object { $_ -ne $first }).Count -eq 0) "at 41: $first, then $($all -join ' ')"

Case 'end'
Check 'no error in the log' (@(PfLogErrors).Count -eq 0) "$(@(PfLogErrors) | Select-Object -First 2)"
Get-ChildItem $PfDesk -Filter 'gh408 *' | Remove-Item -Force
PfQuit
