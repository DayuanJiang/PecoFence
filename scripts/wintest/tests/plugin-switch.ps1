# 插件的轻量层, a check box drawn as a switch (PecoFence 0.5.7): HTML's input of type "checkbox"
# with "switch". With the kit's test plugin assets/plugin-switch/switches: the switch is drawn
# before its text, a click turns it on and off and sends what a check box sends (change with
# checked), its track is filled when it is on, and a switch with "disabled" takes no click.
#   run.sh --bin target/wintest-bin-debug [--var Scale=150] tests/plugin-switch.ps1
$Assets = 'C:\pf\kit\assets\plugin-switch'
if (-not "$Scale") { $Scale = '100' }
$K = [double]$Scale / 100.0
function Ev([string]$fid) { return @((FenceOut $fid) -split "`n" | Where-Object { $_ -like 'event:*' })[0] }
function Count([string]$fid, [string]$name) { if ((Ev $fid) -match "\b$name=(\d+)") { return [int]$Matches[1] }; return -1 }
function WaitEv([string]$fid, $pattern, $sec = 8) {
  for ($n = 0; $n -lt $sec * 5; $n++) { if ("$(Ev $fid)".TrimEnd() -match $pattern) { return $true }; Start-Sleep -Milliseconds 200 }
  return $false
}
# The area of the first row's cell (DIPs in the fence's content), and a point of the content on
# the screen.
function Cell0 {
  $v = DumpVal (DumpOf 'Switches' 5) 'script_cells'
  if (-not $v -or $v -eq '-') { return $null }
  $n = (@($v -split ';' | Where-Object { $_ -like '0:*' })[0] -split ':')[1] -split ','
  return [pscustomobject]@{ l = [double]$n[0]; t = [double]$n[1]; r = [double]$n[2]; b = [double]$n[3] }
}
function Pt($x, $y) {
  $w = DumpOf 'Switches' 5
  return @([int]($w.l + [double](DumpVal $w 'content_x') + $x * $K), [int]($w.t + [double](DumpVal $w 'content_y') + $y * $K))
}
function ClickPt($p) { [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 400; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 600 }

Case 'a switch: drawn, turned on and off, disabled'
CloseWindows
PfPlacePlugin "$Assets\switches" 'switches'
PfStart -Lang en -Script (DumpScript 400 30 3000) -LogLevel 'pecofence=debug'
Pf settings set tools.enabled true | Out-Null
Pf settings set theme light | Out-Null
ClearFences | Out-Null
$script:S = PfPluginFence 'Switches' "60,20,$([int](360 * $K)),$([int](190 * $K))" 'switches'
Check 'the test plugin runs and its view shows' (WaitEv $script:S 'event: - \| false' 15) (Ev $script:S)
ParkMouse; Start-Sleep -Seconds 1
$c = Cell0
Check 'the switch is drawn: its cell holds the track of 40, the distance of 12 and the text' ($c -and ($c.r - $c.l) -ge 60) (DumpVal (DumpOf 'Switches' 5) 'script_cells')
# The track: 40 by 20 from the cell's left edge, in the middle of its height.
$mid = ($c.t + $c.b) / 2
$track = { $p = Pt $c.l ($mid - 10); [Px]::Grab($p[0], $p[1], [int](40 * $K), [int](20 * $K)) }
$off = & $track
ClickPt (Pt ($c.l + 20) $mid)
Check 'a click on the switch turns it on: change with checked, as a check box' (WaitEv $script:S 'event: change bt true \| true') (Ev $script:S)
ParkMouse; Start-Sleep -Seconds 1
$on = & $track
$differs = [Px]::Diff($off, $on, 0, $off.Width - 1, 0, $off.Height - 1)
Check 'on, the track is filled with the accent' ($differs -gt 40) "the track's pixels differ by $([int]$differs) of 255 on average"
$r = (FenceGet $script:S).windowRect
(Crop 'switch-on' ($r.x - 8) ($r.y - 8) ($r.w + 16) ($r.h + 16)).Dispose()
ClickPt (Pt ($c.l + 20) $mid)
Check 'a second click turns it off' (WaitEv $script:S 'event: change bt false \| false') (Ev $script:S)
ParkMouse; Start-Sleep -Seconds 1
$again = & $track
$same = [Px]::Diff($off, $again, 0, $off.Width - 1, 0, $off.Height - 1)
Check 'and it is drawn as it was' ($same -lt 3) "the track's pixels differ by $([int]$same) of 255 on average"
$off.Dispose(); $on.Dispose(); $again.Dispose()
# The disabled one stands a row under it (the rows are 8 apart).
$heard = Count $script:S 'ev'
ClickPt (Pt ($c.l + 20) ($c.b + 8 + ($c.b - $c.t) / 2))
Start-Sleep -Milliseconds 800
Check 'a switch that is disabled takes no click' ((Count $script:S 'ev') -eq $heard -and $heard -eq 2) (Ev $script:S)
Check 'no errors in the log' (@(PfLogErrors).Count -eq 0) ((PfLogErrors) -join ' | ')
