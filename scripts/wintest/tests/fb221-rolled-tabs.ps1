# Feedback #221: a rolled fence with more tabs than its title row holds cut the strip off 64 DIPs
# before the chevron, where the item count stood (half way along a 240 DIP fence), and the rest
# of the tabs showed only once the fence opened. The strip now takes the count's room when it has
# to scroll: every tab is where it is in the open fence. Tabs that fit keep the count beside them.
# With rollUp.compactRolled (a rolled row only as wide as it needs) on and off.
trap { PfTrap $_; continue }
# A strip that fills its row ends 24 DIPs before the chevron's room: the row keeps a handle to
# move the fence by (feedback #286 point 7). --var Handle=0 for a build without the handle.
if (-not (Get-Variable Handle -ErrorAction SilentlyContinue)) { $Handle = 24 }
$Handle = [int]$Handle

function RtRects($d) { return (@($d.rects) | ForEach-Object { "$([math]::Round($_[0]))+$([math]::Round($_[1]))" }) -join ' ' }
function RtCount($d) { return ($d.raw -match ' rolled_count=true') }
function RtRow($d, $name) { return (Crop $name $d.l $d.t ($d.r - $d.l) 40) }
# The last tab becomes the shown one (the wheel over the strip, hover switching off).
function RtLastTab($name) {
  $d = DumpOf $name
  Wheel ($d.l + $d.ox + 20) ($d.t + $d.oy + 18) -15; Start-Sleep -Milliseconds 700
  ParkMouse 1100 700
}
function RtRoll($name, $on) {
  if ($on) { Pf fence roll $name | Out-Null } else { Pf fence unroll $name | Out-Null }
  Start-Sleep -Milliseconds 1200
}

PfStart -Script (DumpScript)
ClearFences | Out-Null
Pf settings set rollUp.switchTabOnHover false | Out-Null
Pf settings set rollUp.hoverPeek false | Out-Null
Pf settings set rollUp.compactRolled false | Out-Null
Pf fence create --title Alpha --rect '200,160,300,240' | Out-Null
foreach ($t in 'Bravo', 'Charlie', 'Delta', 'Echo') {
  Pf fence create --title $t --rect '700,500,300,200' | Out-Null
  Pf fence merge $t --into Alpha | Out-Null
}
Pf fence create --title Wide --rect '560,160,600,240' | Out-Null
Pf fence create --title Wide2 --rect '700,500,300,200' | Out-Null
Pf fence merge Wide2 --into Wide | Out-Null
DeskFile 'rt one.txt' | Out-Null; DeskFile 'rt two.txt' | Out-Null
Start-Sleep -Seconds 2
Pf item move "$PfDesk\rt one.txt" "$PfDesk\rt two.txt" --to Echo | Out-Null
ParkMouse 1100 700
Start-Sleep -Seconds 1

Case 'five tabs in a 300 px fence: the strip scrolls'
RtLastTab 'Alpha'
$open = DumpOf 'Alpha'
$last = $open.rects[4][0] + $open.rects[4][1]
# 28 for the view button's place (GitHub #310) and 44 for the chevron's.
Check "open: the strip is longer than its room and ends $(72 + $Handle) px before the right edge" ($open.ntabs -eq 5 -and $open.rects[0][0] -lt 8 -and [math]::Abs($last - ($open.cw - 72 - $Handle)) -lt 1.5) "rects=$(RtRects $open) cw=$($open.cw)"
RtRow $open 'crowded-open' | Out-Null
RtRoll 'Alpha' $true
$rolled = DumpOf 'Alpha'
RtRow $rolled 'crowded-rolled' | Out-Null
Check 'rolled: every tab is where it is in the open fence' ($rolled.rolled -and (RtRects $rolled) -eq (RtRects $open)) "rolled=$(RtRects $rolled) open=$(RtRects $open)"
Check 'rolled: the strip has the room of the item count' (-not (RtCount $rolled)) "rolled_count=$(RtCount $rolled)"

Case 'the same fence with rollUp.compactRolled on'
Pf settings set rollUp.compactRolled true | Out-Null
Start-Sleep -Milliseconds 1200
$compact = DumpOf 'Alpha'
RtRow $compact 'crowded-rolled-compact' | Out-Null
Check 'the row stays as wide as the fence: the tabs need all of it' ($compact.cw -eq $open.cw) "rolled cw=$($compact.cw) open cw=$($open.cw)"
Check 'rolled: every tab is where it is in the open fence' ((RtRects $compact) -eq (RtRects $open)) "rolled=$(RtRects $compact) open=$(RtRects $open)"
RtRoll 'Alpha' $false
$again = DumpOf 'Alpha'
Check 'opened again: the tabs have not moved' ((RtRects $again) -eq (RtRects $open)) "again=$(RtRects $again) open=$(RtRects $open)"
Pf settings set rollUp.compactRolled false | Out-Null
Start-Sleep -Milliseconds 600

Case 'two tabs in a 600 px fence: they fit, the count stays'
$wopen = DumpOf 'Wide'
RtRoll 'Wide' $true
$wrolled = DumpOf 'Wide'
RtRow $wrolled 'fits-rolled' | Out-Null
Check 'rolled: the item count shows beside the tabs' ($wrolled.rolled -and (RtCount $wrolled)) "rolled_count=$(RtCount $wrolled)"
Check 'rolled: the tabs are where they are in the open fence' ((RtRects $wrolled) -eq (RtRects $wopen)) "rolled=$(RtRects $wrolled) open=$(RtRects $wopen)"
Pf settings set rollUp.compactRolled true | Out-Null
Start-Sleep -Milliseconds 1200
$wcompact = DumpOf 'Wide'
RtRow $wcompact 'fits-rolled-compact' | Out-Null
$need = 8 + $wopen.rects[1][0] + $wopen.rects[1][1] - 8 + 44 + 64 + $Handle
Check 'compactRolled: the row is as wide as the tabs, the handle after them, the count and the chevron' ((RtCount $wcompact) -and [math]::Abs($wcompact.cw - $need) -le 2) "cw=$($wcompact.cw) tabs + handle + count + chevron=$need"
Check 'compactRolled: both tabs are where they are in the open fence, none is cut' ((RtRects $wcompact) -eq (RtRects $wopen)) "rolled=$(RtRects $wcompact) open=$(RtRects $wopen)"
Pf settings set rollUp.compactRolled false | Out-Null