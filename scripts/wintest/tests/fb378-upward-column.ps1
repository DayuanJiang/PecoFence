# Feedback #378: fences with 向上展开 that stand in a column on the taskbar, 展开时把下面的栅栏推开 on
# (the default). Up to 0.5.6 a fence with 向上展开 was never moved by another fence, so the fences above
# the one that opens stayed, it had 38 px of room, and of such a column only the top fence could open.
# A fence with the option is now lifted and pushed like any other, never past the work area, and all are
# back where they rest when the fence rolls up.
# Three rolled fences with the option, 10 px apart, the lowest on the taskbar: each is opened by the
# command line, by the pointer resting on its row and by a click on its arrow; the middle one is opened
# where the open lowest one holds it; the lowest is given more height than there is room; a fence without
# the option opens downward over a rolled one with it. The saved places are the same at the end.
# On 0.5.6 the checks marked (new) fail.
#   --var Scale=125   at 125 %, run by tests/free-placement.sh --part A --steps fb378-upward-column.ps1
#                     (the session is 2000x1125 then; every place and length of the steps times 1.25)
trap { PfTrap $_; continue }
if (-not $Scale) { $Scale = 100 }
$Q = [int]$Scale / 100
function S($v) { return [int]($v * $Q) }
if ($Scale -ne 100) {
  Case "the desktop at $Scale %"
  Set-Content C:\pf\resize-want.txt "$(S 1600)x$(S 900)@$Scale" -Encoding ASCII
  for ($k = 0; $k -lt 150 -and (Test-Path C:\pf\resize-want.txt); $k++) { Start-Sleep -Seconds 1 }
  Start-Sleep -Seconds 6
}

Case 'setup'
CloseWindows
$AnimWas = [Anim]::Get(); [Anim]::Set($true)
PfStart -Script (DumpScript 250 25)
Pf settings set featureTips false | Out-Null
ClearFences | Out-Null
$wa = [Windows.Forms.Screen]::PrimaryScreen.WorkingArea
$X = $wa.Left + (S 500); $W = S 300; $H = S 260
function Away() { [G]::MoveTo($wa.Left + (S 1250), $wa.Top + (S 300)); Start-Sleep -Milliseconds 900 }
function Txt($d) { if (-not $d) { return 'none' }; return "$($d.t)..$($d.b)$(if ($d.rolled) { ' rolled' })" }
function All() { return "Top $(Txt (DumpOf 'Top')); Mid $(Txt (DumpOf 'Mid')); Low $(Txt (DumpOf 'Low'))" }
function Same($d, $e) { return ($d -and $e -and $d.t -eq $e.t -and $d.b -eq $e.b -and $d.l -eq $e.l -and $d.rolled -eq $e.rolled) }
function Near($v, $w, $by = 1) { return ([math]::Abs($v - $w) -le $by) }
function Geo($t) { $g = (FenceGet $t).geometry; return "$($g.x),$($g.y),$($g.w),$($g.h)" }
# A fence with 向上展开, made beside the column, rolled, and placed while rolled: its title row rests with
# its bottom edge at $rowBottom.
function MakeUp([string]$t, [int]$rowBottom) {
  Pf fence create --title $t --rect "$($X + (S 420)),$($wa.Top + (S 60)),$W,$H" | Out-Null
  Pf fence set $t autoHeight false | Out-Null
  Pf fence set $t expandUpward true | Out-Null
  Pf fence roll $t | Out-Null; Start-Sleep -Milliseconds 900
  Pf fence move $t --x $X --y ($rowBottom - $H) | Out-Null; Start-Sleep -Milliseconds 900
  return (DumpOf $t)
}
# The pointer comes to rest on a rolled fence's title row (two moves: the second one is what a hand does).
function RestOn([string]$t) {
  $d = DumpOf $t; $y = [int](($d.t + $d.b) / 2)
  [G]::MoveTo($d.l + (S 60), $y); Start-Sleep -Milliseconds 300; [G]::MoveTo($d.l + (S 62), $y); Start-Sleep -Milliseconds 1900
}
# A click on the arrow at the right end of the title row (an open fence has its row at its top; one that
# opened upward has it at its bottom, where the dump says title_below). An open fence shows its arrow once
# the pointer is on the row; on a rolled one the click comes before the pointer has rested long enough to
# open it.
function ClickArrow([string]$t) {
  $d = DumpOf $t
  $y = if ($d.rolled) { [int](($d.t + $d.b) / 2) } elseif ((DumpVal $d 'title_below') -eq 'true') { $d.b - (S 18) } else { $d.t + (S 18) }
  if (-not $d.rolled) { [G]::MoveTo($d.r - (S 16), $y); Start-Sleep -Milliseconds 300; [G]::MoveTo($d.r - (S 14), $y); Start-Sleep -Milliseconds 500 }
  [G]::Click($d.r - (S 14), $y); Start-Sleep -Milliseconds 1600
}
Away
$c0 = MakeUp 'Low' $wa.Bottom
$b0 = MakeUp 'Mid' ($c0.t - (S 10))
$a0 = MakeUp 'Top' ($b0.t - (S 10))
Away
$c0 = DumpOf 'Low'; $b0 = DumpOf 'Mid'; $a0 = DumpOf 'Top'
$Th = $c0.b - $c0.t
$Gap = S 8
$geo0 = "Top $(Geo 'Top'); Mid $(Geo 'Mid'); Low $(Geo 'Low')"
Log "work area $($wa.Left),$($wa.Top),$($wa.Right),$($wa.Bottom); title row $Th px; saved: $geo0"
Check 'three rolled fences with 向上展开 rest in a column, 10 px apart, the lowest on the taskbar' ($c0.rolled -and $b0.rolled -and $a0.rolled -and $c0.b -eq $wa.Bottom -and (Near $b0.b ($c0.t - (S 10))) -and (Near $a0.b ($b0.t - (S 10)))) (All)
function AtRest() { return ((Same (DumpOf 'Low') $c0) -and (Same (DumpOf 'Mid') $b0) -and (Same (DumpOf 'Top') $a0)) }
# The lowest is open upward in full and the two above it stand over it, rolled, 8 px apart.
function LowOpen([string]$how) {
  $c = DumpOf 'Low'; $b = DumpOf 'Mid'; $a = DumpOf 'Top'
  Check "(new) $how, the lowest opens upward in full and keeps its bottom edge on the taskbar" (-not $c.rolled -and $c.b -eq $wa.Bottom -and (Near ($c.b - $c.t) $H 2)) (All)
  Check "(new) $how, the two fences above it go up out of its way, rolled, 8 px apart" ($b.rolled -and $a.rolled -and (Near $b.b ($c.t - $Gap)) -and (Near $a.b ($b.t - $Gap)) -and $a.t -ge $wa.Top) (All)
}

Case 'the lowest, by the command line'
Pf fence unroll Low | Out-Null; Start-Sleep -Milliseconds 1600
LowOpen 'by the command line'
Shot '378-low-open'
Pf fence roll Low | Out-Null; Start-Sleep -Milliseconds 1600
Check 'rolled up again, all three are where they rested' (AtRest) (All)

Case 'each of the three, by the pointer resting on its row'
RestOn 'Low'
LowOpen 'by the pointer'
Away; Start-Sleep -Milliseconds 900
Check 'the pointer gone, all three are where they rested' (AtRest) (All)
RestOn 'Mid'
$c = DumpOf 'Low'; $b = DumpOf 'Mid'; $a = DumpOf 'Top'
Check '(new) the middle one opens upward in full from its row; the top one goes up, the lowest stays' (-not $b.rolled -and $b.b -eq $b0.b -and (Near ($b.b - $b.t) $H 2) -and $a.rolled -and (Near $a.b ($b.t - $Gap)) -and (Same $c $c0)) (All)
Shot '378-mid-open'
Away; Start-Sleep -Milliseconds 900
Check 'the pointer gone, all three are where they rested' (AtRest) (All)
RestOn 'Top'
$c = DumpOf 'Low'; $b = DumpOf 'Mid'; $a = DumpOf 'Top'
Check 'the top one opens upward in full from its row; the two under it stay' (-not $a.rolled -and $a.b -eq $a0.b -and (Near ($a.b - $a.t) $H 2) -and (Same $b $b0) -and (Same $c $c0)) (All)
Away; Start-Sleep -Milliseconds 900
Check 'the pointer gone, all three are where they rested' (AtRest) (All)

Case 'the lowest by a click on its arrow, then the middle one where it is held'
ClickArrow 'Low'
Away
LowOpen 'by a click on the arrow'
$c1 = DumpOf 'Low'; $b1 = DumpOf 'Mid'; $a1 = DumpOf 'Top'
RestOn 'Mid'
$c = DumpOf 'Low'; $b = DumpOf 'Mid'; $a = DumpOf 'Top'
Check '(new) held over the open lowest one, the middle one opens upward from where it stands and the top one goes up with it' (-not $b.rolled -and $b.b -eq $b1.b -and (Near ($b.b - $b.t) $H 2) -and $a.rolled -and (Near $a.b ($b.t - $Gap)) -and $a.t -ge $wa.Top -and (Same $c $c1)) (All)
Shot '378-mid-open-held'
Away; Start-Sleep -Milliseconds 900
Check 'the pointer gone, the middle one and the top one are back over the open lowest one' ((Same (DumpOf 'Mid') $b1) -and (Same (DumpOf 'Top') $a1) -and (Same (DumpOf 'Low') $c1)) (All)
ClickArrow 'Low'
Away
Check 'the lowest rolled up by a click on its arrow, all three are where they rested' (AtRest) (All)

Case 'more height than there is room'
Pf fence resize Low --h ($wa.Height - (S 40)) | Out-Null; Start-Sleep -Milliseconds 900
Pf fence unroll Low | Out-Null; Start-Sleep -Milliseconds 1800
$c = DumpOf 'Low'; $b = DumpOf 'Mid'; $a = DumpOf 'Top'
Check '(new) the lowest opens as far as the two rows above it can go: they stand at the top of the work area, none past it, none covered' (-not $c.rolled -and $c.b -eq $wa.Bottom -and $a.t -eq $wa.Top -and (Near $b.t ($a.b + $Gap)) -and (Near $c.t ($b.b + $Gap)) -and $a.rolled -and $b.rolled) (All)
Shot '378-low-tall'
Pf fence roll Low | Out-Null; Start-Sleep -Milliseconds 1600
Pf fence resize Low --h $H | Out-Null; Start-Sleep -Milliseconds 900
Check 'rolled up again, all three are where they rested' (AtRest) (All)
$geo1 = "Top $(Geo 'Top'); Mid $(Geo 'Mid'); Low $(Geo 'Low')"
Check 'the saved places of the three are the ones from before' ($geo1 -eq $geo0) "before: $geo0 | now: $geo1"

Case 'a fence that opens downward over a rolled fence with 向上展开'
$X2 = $wa.Left + (S 900); $Y2 = $wa.Top + (S 80)
Pf fence create --title Plain --rect "$X2,$Y2,$W,$H" | Out-Null
Pf fence set Plain autoHeight false | Out-Null
Pf fence roll Plain | Out-Null; Start-Sleep -Milliseconds 900
$p0 = DumpOf 'Plain'
# Under it, with room below and none above: it would open downward, its row is its top edge.
Pf fence create --title Under --rect "$X2,$($p0.b + (S 10)),$W,$H" | Out-Null
Pf fence set Under autoHeight false | Out-Null
# Rolled up first: switched on while open, its row would go to the bottom of the rect at once.
Pf fence roll Under | Out-Null; Start-Sleep -Milliseconds 1200
Pf fence set Under expandUpward true | Out-Null; Start-Sleep -Milliseconds 400
Away
$p0 = DumpOf 'Plain'; $u0 = DumpOf 'Under'
Pf fence unroll Plain | Out-Null; Start-Sleep -Milliseconds 1600
$p = DumpOf 'Plain'; $u = DumpOf 'Under'
Check '(new) the fence without the option opens in full, and the rolled one with it goes down out of its way' (-not $p.rolled -and (Near ($p.b - $p.t) $H 2) -and $p.t -eq $p0.t -and $u.rolled -and (Near $u.t ($p.b + $Gap))) "at rest: Plain $(Txt $p0); Under $(Txt $u0) | open: Plain $(Txt $p); Under $(Txt $u)"
Shot '378-pushed-down'
Pf fence roll Plain | Out-Null; Start-Sleep -Milliseconds 1600
Check 'rolled up again, both are where they rested' ((Same (DumpOf 'Plain') $p0) -and (Same (DumpOf 'Under') $u0)) "Plain $(Txt (DumpOf 'Plain')); Under $(Txt (DumpOf 'Under'))"

Case 'end'
ClearFences | Out-Null
PfQuit
[Anim]::Set($AnimWas)
if ($Scale -ne 100) {
  Set-Content C:\pf\resize-want.txt '1600x900' -Encoding ASCII
  for ($k = 0; $k -lt 150 -and (Test-Path C:\pf\resize-want.txt); $k++) { Start-Sleep -Seconds 1 }
}