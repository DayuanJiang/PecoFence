# 插件的轻量层, a CSS grid in a light plugin's view (PecoFence 0.5.7), with the kit's test plugin
# assets/plugin-grid/grid: fourteen days in seven equal columns stand in two lines of seven; a
# badge placed by hand (position: absolute) that is written first lies over the first day and
# takes the click there; a box with aspectRatio has its height from its width.
#   run.sh --bin target/wintest-bin-debug [--var Scale=150] tests/plugin-grid.ps1
$Assets = 'C:\pf\kit\assets\plugin-grid'
if (-not "$Scale") { $Scale = '100' }
$K = [double]$Scale / 100.0

function Ev([string]$fid) { return @((FenceOut $fid) -split [char]10 | Where-Object { $_ -like 'event:*' })[0] }
function WaitEv([string]$fid, $pattern, $sec = 8) {
  for ($n = 0; $n -lt $sec * 5; $n++) { if ("$(Ev $fid)".TrimEnd() -match $pattern) { return $true }; Start-Sleep -Milliseconds 200 }
  return $false
}
function CellRects($w) {
  $v = DumpVal $w 'script_cells'
  if (-not $v -or $v -eq '-') { return @() }
  return @($v -split ';' | ForEach-Object { $pair = $_ -split ':'; $n = $pair[1] -split ','
    [pscustomobject]@{ i = [int]$pair[0]; l = [double]$n[0]; t = [double]$n[1]; r = [double]$n[2]; b = [double]$n[3] } })
}
# The area of row row of the Grid fence, and a click at the point fx, fy across it.
function Area($row) { return @(CellRects (DumpOf 'Grid' 5) | Where-Object { $_.i -eq $row * 100 }) | Select-Object -First 1 }
function ClickIn($r, $fx = 0.5, $fy = 0.5) {
  $w = DumpOf 'Grid' 5
  $x = [int]($w.l + [double](DumpVal $w 'content_x') + ($r.l + ($r.r - $r.l) * [double]$fx) * $K); $y = [int]($w.t + [double](DumpVal $w 'content_y') + ($r.t + ($r.b - $r.t) * [double]$fy) * $K)
  [G]::MoveTo($x, $y); Start-Sleep -Milliseconds 400; [G]::Click($x, $y); Start-Sleep -Milliseconds 900
}

Case 'setup'
CloseWindows
PfPlacePlugin "$Assets\grid" 'grid'
PfStart -Lang en -Script (DumpScript 400 30 3000) -LogLevel 'pecofence=debug'
Pf settings set tools.enabled true | Out-Null
Pf settings set theme light | Out-Null
ClearFences | Out-Null
$script:Grid = PfPluginFence 'Grid' "60,20,$([int](420 * $K)),$([int](300 * $K))" 'grid'
Check 'the test plugin runs and its view shows' (WaitEv $script:Grid 'event: -' 15) (Ev $script:Grid)
ParkMouse; Start-Sleep -Seconds 1

Case 'a grid, a row placed by hand, a ratio'
$days = @(3..16 | ForEach-Object { Area $_ })
$areas = DumpVal (DumpOf 'Grid' 5) 'script_cells'
$w = $days[0].r - $days[0].l
$line1 = @($days[0..6] | Where-Object { [math]::Abs($_.t - $days[0].t) -lt 0.6 -and [math]::Abs(($_.r - $_.l) - $w) -lt 0.6 }).Count
$line2 = @($days[7..13] | Where-Object { [math]::Abs($_.t - $days[7].t) -lt 0.6 -and [math]::Abs(($_.r - $_.l) - $w) -lt 0.6 }).Count
$pitch = $days[1].l - $days[0].l
Check 'fourteen days stand in two lines of seven equal columns, 2 apart' ($days.Count -eq 14 -and $line1 -eq 7 -and $line2 -eq 7 -and [math]::Abs($pitch - $w - 2) -lt 0.6 -and [math]::Abs($days[7].l - $days[0].l) -lt 0.6 -and $days[7].t -ge $days[0].b + 1.4) $areas
$badge = Area 2
Check 'the badge placed by hand stands in the grid''s top left corner, over the first day' ($badge -and [math]::Abs($badge.l - $days[0].l) -lt 0.6 -and [math]::Abs($badge.t - $days[0].t) -lt 0.6 -and $badge.r -lt $days[0].r) "badge=$($badge.l),$($badge.t),$($badge.r),$($badge.b) day=$($days[0].l),$($days[0].t),$($days[0].r),$($days[0].b)"
ClickIn $badge
Check 'a click where the badge lies over the first day goes to the badge' (WaitEv $script:Grid 'event: click badge') (Ev $script:Grid)
ClickIn $days[0] 0.85 0.5
Check 'a click on the first day beside the badge goes to the day' (WaitEv $script:Grid 'event: click d1$') (Ev $script:Grid)
ClickIn $days[8]
Check 'a click on a day of the second line goes to that day' (WaitEv $script:Grid 'event: click d9') (Ev $script:Grid)
$ratio = Area 18
Check 'a box 160 wide with the ratio 16 / 9 is 90 tall' ($ratio -and [math]::Abs(($ratio.r - $ratio.l) - 160) -lt 0.6 -and [math]::Abs(($ratio.b - $ratio.t) - 90) -lt 0.6) "ratio=$($ratio.l),$($ratio.t),$($ratio.r),$($ratio.b)"
Check 'no errors in the log' (@(PfLogErrors).Count -eq 0) ((PfLogErrors) -join ' | ')
