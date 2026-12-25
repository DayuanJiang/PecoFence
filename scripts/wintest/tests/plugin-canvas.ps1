# 插件的轻量层, SVG's shapes in a light plugin's canvas (PecoFence 0.5.7). With the kit's test
# plugin assets/plugin-canvas/canvas: a ring of 65 % (a dashed circle that starts at 3 o'clock
# and runs clockwise) with a text in its middle, a filled polygon, a path with a hole by the
# even-odd rule, a bar filled with a gradient, a bar turned by a transform, two circles with an id that overlap (a click goes to the one painted last, a
# point in a circle's box and outside the circle is no click), and a canvas of 200 paths that
# is drawn again every second; SVG's groups in a third canvas (a group cut to a circle, one cut
# by inset over it, a faded group, a group's transform, a circle with an id in a group that is
# moved and cut: the half that shows takes the click, a group in a group), and the frames of the
# fence while 96 of the 200 paths stand in 8 groups that are a layer each, against the same
# paths without groups. With the test plugin assets/plugin-canvas/chart: charts by
# Chart.js's configuration (four bars whose heights are their values on an axis to 100, a
# filled line with axes and a legend, two stacked datasets, in the light theme and after a switch to the dark one, a key that is not read
# named in the log).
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
Add-Type -ReferencedAssemblies System.Drawing @'
using System; using System.Drawing;
public static class PxBox {
  // The pixels of rows y0 to y1 of a picture that are within tol of a colour: how many, and
  // their box (left, top, right, bottom).
  public static int[] Of(Bitmap g, int r, int gr, int b, int tol, int y0, int y1) {
    int n = 0, l = int.MaxValue, t = int.MaxValue, rt = -1, bt = -1;
    for (int y = Math.Max(0, y0); y < Math.Min(g.Height, y1); y++) for (int x = 0; x < g.Width; x++) {
      Color c = g.GetPixel(x, y);
      if (Math.Abs(c.R - r) > tol || Math.Abs(c.G - gr) > tol || Math.Abs(c.B - b) > tol) continue;
      n++; if (x < l) l = x; if (x > rt) rt = x; if (y < t) t = y; if (y > bt) bt = y;
    }
    return new int[] { n, l, t, rt, bt };
  }
  // The grey pixels of those rows (the three channels within 24 of each other) with a
  // lightness from lo to hi: the ink of the axes' texts (the faint lines at the ticks are
  // nearer the background).
  public static int Grey(Bitmap g, int lo, int hi, int y0, int y1) {
    int n = 0;
    for (int y = Math.Max(0, y0); y < Math.Min(g.Height, y1); y++) for (int x = 0; x < g.Width; x++) {
      Color c = g.GetPixel(x, y);
      int max = Math.Max(c.R, Math.Max(c.G, c.B)), min = Math.Min(c.R, Math.Min(c.G, c.B));
      if (max - min <= 24 && min >= lo && max <= hi) n++;
    }
    return n;
  }
}
'@

Case 'setup'
CloseWindows
PfPlacePlugin "$Assets\canvas" 'canvas'
PfPlacePlugin "$Assets\chart" 'chart'
PfStart -Lang en -Script (DumpScript 400 30 3000) -LogLevel 'pecofence=debug,pecofence::script_frame=trace'
Pf settings set tools.enabled true | Out-Null
Pf settings set theme light | Out-Null
ClearFences | Out-Null
$script:Fence = PfPluginFence 'Canvas' "60,20,$([int](400 * $K)),$([int](330 * $K))" 'canvas'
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
# Two green squares: the pixels of the left edge of the one with color "transparent" are the
# fill's; the one with a colour that is not read has its outline in the fence's text colour there.
$clear = At $g $o 173 31; $inked = At $g $o 253 69
Check 'an outline in "transparent" does not show; a colour that is not read is the text colour and is named in the log' ((Green $clear) -and -not (Green $inked) -and [bool](PfWaitLog 'canvas\.color' 5)) "transparent=$clear not read=$inked"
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

Case 'groups: turned, cut to a shape and faded'
# The fence's content as a picture with where its top left is, and the top left of the third
# canvas in it: the first pixel of the yellow square there.
function GrabGroups() {
  $w = DumpOf 'Canvas' 5
  $x = [int]($w.l + [double](DumpVal $w 'content_x')); $y = [int]($w.t + [double](DumpVal $w 'content_y'))
  return @([Px]::Grab($x, $y, [int](380 * $K), [int](262 * $K)), $x, $y)
}
function Origin3($g) {
  for ($y = [int](150 * $K); $y -lt $g.Height; $y++) { for ($x = 0; $x -lt [int](40 * $K); $x++) {
    $c = $g.GetPixel($x, $y); if ($c.R -gt 200 -and $c.G -gt 200 -and $c.B -lt 80) { return @($x, $y) } } }
  return $null
}
function Blue($c) { return $c.B -gt 200 -and $c.R -lt 80 -and $c.G -lt 80 }
function Olive($c) { return [math]::Abs($c.R - 128) -lt 30 -and [math]::Abs($c.G - 128) -lt 30 -and $c.B -lt 50 }
$grab = GrabGroups; $g = $grab[0]; $o = Origin3 $g
Check 'the third canvas is drawn (the yellow square at its top left)' ($null -ne $o) "origin=$o"
$disc = At $g $o 30 35; $corner = At $g $o 24 9
Check 'a group cut to a circle: the middle of its square shows, the square''s corner is cut' ((Red $disc) -and -not (Red $corner)) "middle=$disc corner=$corner"
$over = At $g $o 70 35; $band = At $g $o 100 35; $top = At $g $o 100 12
Check 'a group cut by inset() over it: its band shows, over the disc too, and its top is cut' ((Blue $over) -and (Blue $band) -and -not (Blue $top)) "over the disc=$over band=$band top=$top"
$faded = At $g $o 160 25
Check 'a group at half strength: its black over the green square is a dark green' ($faded.G -gt 100 -and $faded.G -lt 156 -and $faded.R -lt 40 -and $faded.B -lt 40) "faded=$faded"
Check 'a group''s transform moves what it holds' ((Magenta (At $g $o 210 30)) -and -not (Magenta (At $g $o 10 30))) "moved=$(At $g $o 210 30) where it was=$(At $g $o 10 30)"
$half = At $g $o 252 35; $cut = At $g $o 268 35
Check 'a circle in a group that is moved and cut to its left half shows that half' ((Olive $half) -and -not (Olive $cut)) "left=$half right=$cut"
Check 'a group in a group adds its own transform: its square stands moved by both and twice as large' ((Red (At $g $o 309 19)) -and (Red (At $g $o 321 31)) -and -not (Red (At $g $o 12 12)) -and -not (Red (At $g $o 331 25))) "inside=$(At $g $o 309 19),$(At $g $o 321 31) by its own transform alone=$(At $g $o 12 12) past it=$(At $g $o 331 25)"
$g.Dispose()
function Click3($x, $y) {
  $px = $grab[1] + $o[0] + [int]($x * $K); $py = $grab[2] + $o[1] + [int]($y * $K)
  [G]::MoveTo($px, $py); Start-Sleep -Milliseconds 400; [G]::Click($px, $py); Start-Sleep -Milliseconds 900
}
Click3 268 35
$none = -not ((FenceOut $script:Fence) -match 'clicked=in\b')
Click3 252 35
Check 'the half that is cut takes no click; a click on the half that shows is a click with the circle''s id' ($none -and (Clicked 'in')) (FenceOut $script:Fence)

Case 'the 200 paths, 96 of them in 8 groups that are a layer each'
# The "script frame" lines of the fence in the log from byte pos on: the frames' times (ms).
function Frames([long]$pos) {
  Start-Sleep -Milliseconds 600
  $fs = [IO.File]::Open((PfLogPath), 'Open', 'Read', 'ReadWrite'); $fs.Position = $pos
  $sr = New-Object IO.StreamReader($fs, [Text.Encoding]::UTF8); $buf = $sr.ReadToEnd(); $sr.Close()
  return @([regex]::Matches($buf, "script frame fence=$($script:Fence) ms=([\d.]+) rows=[1-9]") | ForEach-Object { [double]$_.Groups[1].Value })
}
function Stat($list) {
  $a = @($list | Sort-Object); if (-not $a.Count) { return 'n=0' }
  return "n=$($a.Count) median=$($a[[int][math]::Floor(($a.Count - 1) / 2)]) p95=$($a[[int][math]::Floor(($a.Count - 1) * 0.95)]) worst=$($a[-1])"
}
function Median($list) { $a = @($list | Sort-Object); if ($a.Count) { return $a[[int][math]::Floor(($a.Count - 1) / 2)] }; return 99 }
# Two turns of 20 s without the groups and 20 s with them, one after the other: a slow moment of
# the PC falls on both. The plugin shows a view a second, so each side has about 40 frames.
$plain = @(); $layers = @(); $on = $true; $blue = 0; $orange = 0
foreach ($turn in 1, 2) {
  ParkMouse; Start-Sleep -Seconds 1
  $pos = StepPos; Start-Sleep -Seconds 20; $plain += @(Frames $pos)
  Click3 30 82
  $there = $false; for ($n = 0; $n -lt 25 -and -not $there; $n++) { $there = (FenceOut $script:Fence) -match 'grouped=true'; Start-Sleep -Milliseconds 200 }
  $on = $on -and $there
  ParkMouse; Start-Sleep -Seconds 1
  $pos = StepPos; Start-Sleep -Seconds 20; $layers += @(Frames $pos)
  if ($turn -eq 1) {
    $grab2 = GrabContent; $g = $grab2[0]; $o1 = Origin $g
    if ($o1) { for ($y = 104; $y -le 124; $y += 2) { for ($x = 0; $x -lt 290; $x++) { $c = At $g $o1 $x $y; if ($c.B -gt 130 -and $c.R -lt 110) { $blue++ }; if ($c.R -gt 130 -and $c.B -lt 110) { $orange++ } } } }
    $g.Dispose()
  }
  Click3 30 82
  for ($n = 0; $n -lt 25 -and (FenceOut $script:Fence) -notmatch 'grouped=false'; $n++) { Start-Sleep -Milliseconds 200 }
}
Check 'a click on the row "groups" puts 96 of the 200 paths into 8 groups, and all are drawn (those a little fainter)' ($on -and $blue -gt 20 -and $orange -gt 20) "grouped=$on blue=$blue orange=$orange"
# The gates are on the median. Four runs on test boxes, 2026-12-16 (three at 100 %, one at 150 %),
# 41 frames a side: the median 1.19 to 1.21 ms without the groups and 1.51 to 1.55 ms with the 8
# layers, 0.32 to 0.35 ms over (about 40 microseconds a layer; with all 200 paths in the 8 groups
# it was 0.21 to 0.26 ms). The 95th percentile was 1.25 to 1.70 ms without and 1.76 to 2.18 ms
# with them, and their difference 0.09 to 0.93 ms: a few slow frames of the box decide it.
$over = [math]::Round((Median $layers) - (Median $plain), 2)
Check 'the frames of the fence without the groups, drawn again every second: the median stays under 1.7 ms' ($plain.Count -ge 20 -and (Median $plain) -lt 1.7) "plain: $(Stat $plain)"
Check 'with the 8 layers the median is at most 0.5 ms over the same paths without groups' ($layers.Count -ge 20 -and $over -le 0.5) "plain: $(Stat $plain); in 8 groups: $(Stat $layers); the median over by $over ms"

Case 'charts by Chart.js'
$script:Chart = PfPluginFence 'Chart' "$([int](80 + 400 * $K)),20,$([int](400 * $K)),$([int](450 * $K))" 'chart'
$shown = $false; for ($n = 0; $n -lt 75 -and -not $shown; $n++) { $shown = (Views $script:Chart) -ge 0; Start-Sleep -Milliseconds 200 }
Check 'the chart plugin runs and its view shows' $shown (FenceOut $script:Chart)
ParkMouse; Start-Sleep -Seconds 1
# The content's width in pixels.
function ChartWidth() { $w = DumpOf 'Chart' 5; if ($w.raw -match ' content=\((\d+), (\d+)\)') { return [int]$Matches[1] }; return 0 }
function GrabChart() {
  $w = DumpOf 'Chart' 5
  $x = [int]($w.l + [double](DumpVal $w 'content_x')); $y = [int]($w.t + [double](DumpVal $w 'content_y'))
  return [Px]::Grab($x, $y, [int](380 * $K), [int](336 * $K))
}
# The bars stand in the first 100 of the content, the line's chart in the 120 after them.
$split = [int](102 * $K); $end = [int](224 * $K)
function Bars($g) { return @(@(255, 0, 0), @(0, 255, 0), @(0, 0, 255), @(255, 0, 255) | ForEach-Object { , [PxBox]::Of($g, $_[0], $_[1], $_[2], 40, 0, $split) }) }
$g = GrabChart
$bars = Bars $g
$tall = @($bars | ForEach-Object { $_[4] - $_[2] + 1 }); $wide = @($bars | ForEach-Object { $_[3] - $_[1] + 1 }); $mid = @($bars | ForEach-Object { ($_[1] + $_[3]) / 2 })
$said = "tall=$($tall -join ',') wide=$($wide -join ',') middle=$($mid -join ',') bottom=$(@($bars | ForEach-Object { $_[4] }) -join ',')"
$heights = [math]::Abs($tall[2] - 96 * $K) -le 3 -and [math]::Abs($tall[0] - 24 * $K) -le 2 -and [math]::Abs($tall[1] - 48 * $K) -le 2 -and [math]::Abs($tall[3] - 72 * $K) -le 2
Check 'four bars in their colours, as tall as their values on an axis that ends at 100' ($heights -and @($bars | Where-Object { [math]::Abs($_[4] - $bars[0][4]) -gt 1 }).Count -eq 0) $said
$step = $mid[1] - $mid[0]
$even = [math]::Abs(($mid[2] - $mid[1]) - $step) -le 2 -and [math]::Abs(($mid[3] - $mid[2]) - $step) -le 2 -and @($wide | Where-Object { [math]::Abs($_ - 0.72 * $step) -gt 3 }).Count -eq 0
$before = $mid[0] - $step / 2; $after = (ChartWidth) - ($mid[3] + $step / 2)
Check 'the bars stand evenly, each 0.72 of its share wide, the four shares in the middle of the fence' ($even -and $before -ge 0 -and [math]::Abs($before - $after) -le 3) "$said before=$before after=$after"
$red = [PxBox]::Of($g, 255, 0, 0, 40, $split, $end); $green = [PxBox]::Of($g, 0, 255, 0, 40, $split, $end); $ink = [PxBox]::Grey($g, 0, 150, $split, $end)
# The third chart, under the line's: two datasets stacked.
$cyan = [PxBox]::Of($g, 0, 255, 255, 40, $end, [int](336 * $K)); $yellow = [PxBox]::Of($g, 255, 255, 0, 40, $end, [int](336 * $K))
$g.Dispose()
Check 'the line is drawn across the chart, with the area under it filled down to the axis' ($red[0] -gt 100 -and ($red[3] - $red[1]) -gt 250 * $K -and $green[0] -gt 1000 -and $green[4] -gt $red[2] + 20 * $K) "red=$($red -join ',') green=$($green -join ',')"
Check 'the legend and the axes have their texts in the dark ink of the light theme' ($ink -gt 60) "ink=$ink"
$stood = [math]::Abs(($cyan[4] - $cyan[2] + 1) - 48 * $K) -le 2 -and [math]::Abs(($cyan[4] - $yellow[4]) - 24 * $K) -le 2 -and [math]::Abs(($cyan[4] - $yellow[2] + 1) - 72 * $K) -le 2
Check 'two stacked datasets: the second one''s bars stand on the first one''s, in the same places' ($stood -and [math]::Abs($cyan[1] - $yellow[1]) -le 1 -and [math]::Abs($cyan[3] - $yellow[3]) -le 1) "cyan=$($cyan -join ',') yellow=$($yellow -join ',')"
Check 'a key that PecoFence does not read is named in the log' ([bool](PfWaitLog 'chart.options.animation' 5)) ''
# The dark theme: PecoFence picks the ink of a fence's texts by its plate, which stays light
# over the boxes' light wallpaper, so the texts may be dark or light here.
Pf settings set theme dark | Out-Null
Start-Sleep -Seconds 2
$g = GrabChart
$bars = Bars $g
$light = [PxBox]::Grey($g, 170, 255, $split, $end); $dark = [PxBox]::Grey($g, 0, 150, $split, $end)
$g.Dispose()
Check 'in the dark theme the chart is drawn again: the bars keep their colours and the texts have their ink' (@($bars | Where-Object { $_[0] -lt 100 }).Count -eq 0 -and [math]::Max($light, $dark) -gt 60) "bars=$(@($bars | ForEach-Object { $_[0] }) -join ',') light ink=$light dark ink=$dark"
Pf settings set theme light | Out-Null
Check 'no errors in the log' (@(PfLogErrors).Count -eq 0) ((PfLogErrors) -join ' | ')
