# 插件的轻量层, the inputs of a light plugin's view (PecoFence 0.5.7). It grows with the inputs.
# With the kit's test plugin assets/plugin-inputs/inputs:
#   a drop-down (input type "select"): a click opens its choices as a menu under the field, the
#   plugin's new views are shown while the menu is open, a choice goes to the plugin as
#   change {id, value} and shows in the field, a choice that cannot be chosen takes nothing, Esc
#   chooses nothing, a drop-down inside a container, the menu in dark mode.
#   run.sh --bin target/wintest-bin-debug [--var Scale=150] tests/plugin-inputs.ps1
$Assets = 'C:\pf\kit\assets\plugin-inputs'
if (-not "$Scale") { $Scale = '100' }
$K = [double]$Scale / 100.0

function WaitOut([string]$fid, $pattern, $sec = 8) {
  for ($n = 0; $n -lt $sec * 5; $n++) { if ((FenceOut $fid) -match $pattern) { return $true }; Start-Sleep -Milliseconds 200 }
  return $false
}
function Ev([string]$fid) { return @((FenceOut $fid) -split "`n" | Where-Object { $_ -like 'event:*' })[0] }
function Count([string]$fid, [string]$name) { if ((Ev $fid) -match "\b$name=(\d+)") { return [int]$Matches[1] }; return -1 }
function CellRects($w) {
  $v = DumpVal $w 'script_cells'
  if (-not $v -or $v -eq '-') { return @() }
  return @($v -split ';' | ForEach-Object { $pair = $_ -split ':'; $n = $pair[1] -split ','
    [pscustomobject]@{ i = [int]$pair[0]; l = [double]$n[0]; t = [double]$n[1]; r = [double]$n[2]; b = [double]$n[3] } })
}
function Hit($row) { $w = DumpOf 'Inputs' 5; return @(CellRects $w | Where-Object { $_.i -eq $row * 100 }) | Select-Object -First 1 }
function Mid($r) {
  $w = DumpOf 'Inputs' 5
  return @([int]($w.l + [double](DumpVal $w 'content_x') + ($r.l + $r.r) / 2 * $K), [int]($w.t + [double](DumpVal $w 'content_y') + ($r.t + $r.b) / 2 * $K))
}
# A click on the field of row row: its menu (Windows' popup menu window), or zero.
function OpenMenu($row) {
  $p = Mid (Hit $row)
  [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 400
  [G]::Click($p[0], $p[1])
  return (WaitWin '#32768' 5)
}
# A click on entry number of count in the open menu (its entries are equally tall).
function ClickEntry($menu, [int]$number, [int]$count) {
  $r = Rect $menu
  $x = [int](($r.L + $r.R) / 2); $y = [int]($r.T + ($r.B - $r.T) * ($number - 0.5) / $count)
  [G]::MoveTo($x, $y); Start-Sleep -Milliseconds 300
  [G]::Click($x, $y); Start-Sleep -Milliseconds 700
}

Case 'setup'
CloseWindows
PfPlacePlugin "$Assets\inputs" 'inputs'
PfStart -Lang en -Script (DumpScript 400 30 3000) -LogLevel 'pecofence=debug'
Pf settings set tools.enabled true | Out-Null
Pf settings set theme light | Out-Null
ClearFences | Out-Null
$script:D = PfPluginFence 'Inputs' "60,20,$([int](420 * $K)),$([int](260 * $K))" 'inputs'
Check 'the test plugin runs and its view shows' (WaitOut $script:D 'event: - \| to=ja in=a' 15) (Ev $script:D)
ParkMouse; Start-Sleep -Seconds 1
Check 'the two drop-downs are drawn: one at top level, one inside the card' ((Hit 1) -and (Hit 4) -and (Hit 4).l -gt (Hit 1).l + 40 -and (Hit 4).t -gt (Hit 1).b) (DumpVal (DumpOf 'Inputs' 5) 'script_cells')
$r = (FenceGet $script:D).windowRect
(Crop 'drop-downs' ($r.x - 8) ($r.y - 8) ($r.w + 16) ($r.h + 16)).Dispose()

Case 'a drop-down: its menu, a choice, Esc'
$menu = OpenMenu 1
$field = Mid (Hit 1); $m = if ($menu -ne [IntPtr]::Zero) { Rect $menu } else { $null }
Check 'a click on the field opens its choices as a menu under it' ($m -and $m.T -ge $field[1] -and $m.T -le $field[1] + [int](30 * $K) -and [math]::Abs($m.L - (Mid (Hit 1))[0]) -lt [int](230 * $K)) "menu $($m.L),$($m.T),$($m.R),$($m.B); the field's middle $($field[0]),$($field[1])"
$n = Count $script:D 'n'
Start-Sleep -Milliseconds 2600
$open = @([W]::Tops('#32768')).Count -gt 0
Check 'the plugin''s new views are shown while the menu is open' ($open -and (Count $script:D 'n') -ge $n + 2) "n $n -> $(Count $script:D 'n'); the menu is open: $open"
if ($m) { Shot 'menu-light' }
ClickEntry $menu 4 4
Check 'the fourth choice: the plugin gets change with the drop-down''s id and the value, and the menu is gone' ((WaitOut $script:D 'event: change to=fr \| to=fr') -and (WaitGoneWin '#32768' 3)) (Ev $script:D)
$menu = OpenMenu 1
ClickEntry $menu 3 4
$still = @([W]::Tops('#32768')).Count -gt 0
[G]::Press(0x1B); Start-Sleep -Milliseconds 600
Check 'a click on the choice that cannot be chosen takes nothing, and Esc closes the menu without a choice' ($still -and (WaitGoneWin '#32768' 3) -and (Ev $script:D) -match 'event: change to=fr \| to=fr') "$(Ev $script:D); the menu stayed open: $still"
Check 'the log says so' ([bool](PfWaitLog 'its drop-down closed without a choice' 3)) ''

Case 'a drop-down inside a container'
$menu = OpenMenu 4
ClickEntry $menu 2 2
Check 'the second choice of the drop-down in the card' (WaitOut $script:D 'event: change in=b \| to=fr in=b') (Ev $script:D)

Case 'the menu in dark mode'
Pf settings set theme dark | Out-Null; Start-Sleep -Seconds 2
$menu = OpenMenu 1
$m = if ($menu -ne [IntPtr]::Zero) { Rect $menu } else { $null }
$dark = $false
if ($m) {
  $b = [Px]::Grab($m.L + 4, $m.T + 4, 6, 6); $c = $b.GetPixel(1, 1); $b.Dispose()
  $dark = ($c.R + $c.G + $c.B) -lt 300
  Shot 'menu-dark'
}
[G]::Press(0x1B); Start-Sleep -Milliseconds 600
Check 'the menu is dark, as PecoFence''s menus' $dark "its corner pixel: $($c.R),$($c.G),$($c.B)"
Pf settings set theme light | Out-Null
Check 'no errors in the log' (@(PfLogErrors).Count -eq 0) ((PfLogErrors) -join ' | ')
