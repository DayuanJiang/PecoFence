# 插件的轻量层, SVG's shapes in a light plugin's canvas (PecoFence 0.5.7). With the kit's test
# plugin assets/plugin-canvas/canvas: a ring of 65 % (a dashed circle that starts at 3 o'clock
# and runs clockwise) with a text in its middle, a filled polygon, a path with a hole by the
# even-odd rule, a bar filled with a gradient, a bar turned by a transform, two circles with an id that overlap (a click goes to the one painted last, a
# point in a circle's box and outside the circle is no click), and a canvas of 200 paths that
# is drawn again every second.
#   run.sh --bin target/wintest-bin-debug [--var Scale=150] tests/plugin-canvas.ps1
$Assets = 'C:\pf\kit\assets\plugin-canvas'
if (-not "$Scale") { $Scale = '100' }
$K = [double]$Scale / 100.0

function Views([string]$fid) { if ((FenceOut $fid) -match 'views: (\d+)') { return [int]$Matches[1] }; return -1 }
# The fence's content on the screen as a picture, and where its top left is.
function GrabContent() {
  $w = DumpOf 'Canvas' 5
  $x = [int]($w.l + [double](DumpVal $w 'content_x')); $y = [int]($w.t + [double](DumpVal $w 'content_y'))
  return @([Px]::Grab($x, $y, [int](300 * $K), [int](130 * $K)), $x, $y)
}
# The top left of the first canvas in the picture: the first pixel of the blue square there.
function Origin($g) {
  for ($y = 0; $y -lt [int](40 * $K); $y++) { for ($x = 0; $x -lt [int](40 * $K); $x++) {
    $c = $g.GetPixel($x, $y); if ($c.B -gt 200 -and $c.R -lt 60 -and $c.G -lt 60) { return @($x, $y) } } }
  return $null
}
# The pixel at a point of the first canvas (in the canvas' units).
function At($g, $o, $x, $y) { return $g.GetPixel([int]($o[0] + $x * $K), [int]($o[1] + $y * $K)) }
function Green($c) { return $c.G -gt 200 -and $c.R -lt 80 -and $c.B -lt 80 }
function Red($c) { return $c.R -gt 200 -and $c.G -lt 80 -and $c.B -lt 80 }
function Magenta($c) { return $c.R -gt 200 -and $c.B -gt 200 -and $c.G -lt 80 }

Case 'setup'
CloseWindows
PfPlacePlugin "$Assets\canvas" 'canvas'
PfStart -Lang en -Script (DumpScript 400 30 3000) -LogLevel 'pecofence=debug'
Pf settings set tools.enabled true | Out-Null
Pf settings set theme light | Out-Null
ClearFences | Out-Null
$script:Fence = PfPluginFence 'Canvas' "60,20,$([int](400 * $K)),$([int](300 * $K))" 'canvas'
$shown = $false; for ($n = 0; $n -lt 75 -and -not $shown; $n++) { $shown = (Views $script:Fence) -ge 0; Start-Sleep -Milliseconds 200 }
Check 'the test plugin runs and its view shows' $shown (FenceOut $script:Fence)
ParkMouse; Start-Sleep -Seconds 1

Case 'the shapes of SVG'
$grab = GrabContent; $g = $grab[0]; $o = Origin $g
Check 'the first canvas is drawn (the blue square at its top left)' ($null -ne $o) "origin=$o"
# The ring: 65 % of a circle of radius 36 round (50, 50), from 3 o'clock clockwise. Points on
# it 10 degrees after its start and before its end are green; 10 degrees before its start and
# after its end they are not.
function Ring($deg) { $a = [double]$deg * [math]::PI / 180; return At $g $o (50 + 36 * [math]::Cos($a)) (50 + 36 * [math]::Sin($a)) }
$inside = @((Ring 10), (Ring 120), (Ring 224)); $outside = @((Ring -10), (Ring 244), (Ring 300))
Check 'the ring starts at 3 o clock, runs clockwise and ends after 65 % of the circle' (@($inside | Where-Object { Green $_ }).Count -eq 3 -and @($outside | Where-Object { Green $_ }).Count -eq 0) "in=$($inside -join ' ') out=$($outside -join ' ')"
# The text's ink (dark pixels inside the ring) is around the ring's middle.
$xs = @(); $ys = @()
for ($y = 30; $y -le 70; $y++) { for ($x = 26; $x -le 74; $x++) { $c = At $g $o $x $y; if (($c.R + $c.G + $c.B) -lt 300) { $xs += $x; $ys += $y } } }
$mx = if ($xs.Count) { (($xs | Measure-Object -Minimum).Minimum + ($xs | Measure-Object -Maximum).Maximum) / 2 } else { -1 }
$my = if ($ys.Count) { (($ys | Measure-Object -Minimum).Minimum + ($ys | Measure-Object -Maximum).Maximum) / 2 } else { -1 }
Check 'the text stands with its middle at the middle of the ring' ($xs.Count -gt 20 -and [math]::Abs($mx - 50) -le 3 -and [math]::Abs($my - 50) -le 4) "ink=$($xs.Count) middle=$mx,$my"
Check 'the polygon is filled in its colour' ((Red (At $g $o 140 70)) -and -not (Red (At $g $o 115 30))) "inside=$(At $g $o 140 70) outside=$(At $g $o 115 30)"
Check 'the path with two squares has its hole by the even-odd rule' ((Magenta (At $g $o 197 27)) -and -not (Magenta (At $g $o 220 50))) "frame=$(At $g $o 197 27) hole=$(At $g $o 220 50)"
$gl = At $g $o 20 96; $gm = At $g $o 150 96; $gr = At $g $o 280 96
Check 'a gradient runs from red on the left to blue on the right' ($gl.R -gt $gl.B + 100 -and $gr.B -gt $gr.R + 100 -and [math]::Abs($gm.R - $gm.B) -lt 70) "left=$gl middle=$gm right=$gr"
$tin = At $g $o 270 53; $tout = At $g $o 264 47
Check 'a step with a transform is drawn turned about its point' (($tin.G -gt 200 -and $tin.B -gt 200 -and $tin.R -lt 80) -and -not ($tout.G -gt 200 -and $tout.B -gt 200 -and $tout.R -lt 80)) "turned=$tin where it was=$tout"
$g.Dispose()

Case 'shapes that answer the pointer'
# A click at a point of the first canvas (in its units).
function ClickCanvas($x, $y) {
  $sx = [int]($grab[1] + $o[0] + [double]$x * $K); $sy = [int]($grab[2] + $o[1] + [double]$y * $K)
  [G]::MoveTo($sx, $sy); Start-Sleep -Milliseconds 400; [G]::Click($sx, $sy); Start-Sleep -Milliseconds 300
}
function Clicked($id, $sec = 5) { for ($n = 0; $n -lt $sec * 5; $n++) { if ((FenceOut $script:Fence) -match "clicked=$id\b") { return $true }; Start-Sleep -Milliseconds 200 }; return $false }
ClickCanvas 290 30
Check 'a click on the lower circle alone is a click with its id' (Clicked 'under') (FenceOut $script:Fence)
ClickCanvas 310 30
Check 'where the two overlap the click goes to the one painted last' (Clicked 'over') (FenceOut $script:Fence)
ClickCanvas 290 30
$back = Clicked 'under'
ClickCanvas 284 13; Start-Sleep -Milliseconds 800
Check 'a point in the lower circle''s box and outside the circle is no click' ($back -and (FenceOut $script:Fence) -match 'clicked=under\b') (FenceOut $script:Fence)

Case 'a canvas of 200 paths drawn again every second'
$v = Views $script:Fence
Start-Sleep -Seconds 5
$more = (Views $script:Fence) - $v
$grab = GrabContent; $g = $grab[0]; $o = Origin $g
# The second canvas stands under the first (100 tall): its paths are blue and orange in turn
# (a negative number in a call arrives as text, so Ring casts it).
$blue = 0; $orange = 0
for ($y = 104; $y -le 124; $y += 2) { for ($x = 0; $x -lt 290; $x++) { $c = At $g $o $x $y; if ($c.B -gt 150 -and $c.R -lt 90) { $blue++ }; if ($c.R -gt 150 -and $c.B -lt 90) { $orange++ } } }
$g.Dispose()
Check 'the plugin showed new views and the 200 paths are drawn' ($more -ge 3 -and $blue -gt 20 -and $orange -gt 20) "views=$more blue=$blue orange=$orange"
Check 'no errors in the log' (@(PfLogErrors).Count -eq 0) ((PfLogErrors) -join ' | ')
