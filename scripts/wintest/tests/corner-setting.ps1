# Settings › 常规 › 外观 › 栅栏圆角 with the real mouse, a debug build (the page is read over CDP):
# each row of the list is picked by a click, 自定义 opens a slider that is dragged from 8 to 28 and
# back over the named sizes, clicked on its rail and moved with the keys, after a restart the page
# shows the entry of the stored size, and it follows the command line while it is open.
# Every step is held against config.json and against the corners of an open fence, a fence with two
# tabs and a rolled one on the screen over a black wallpaper: a radius of r px cuts r - sqrt(r) px
# off the top row; a rolled fence's radius is at most half its height.
#   --var Pics=1  keeps the box's own wallpaper and takes a picture at every step instead of
#                 measuring (at another scale: box.sh up with WINTEST_SCALE=150, --var Scale=150)
if (-not $Scale) { $Scale = 100 }
$Q = [int]$Scale / 100
trap { PfTrap $_; continue }
$Sel = 'select[data-bind=fenceCorners]'
$Values = 'followTheme', '0', '4', '8', '16', 'custom'
function Px2($v) { return [int]($v * $Q) }
function CutPx($title = 'Docs') { $r = Rect ([G]::FindWindowW('PecoFence.Fence', $title)); $b = [Px]::Grab($r.L, $r.T, 80, 1); $n = 0; while ($n -lt 80) { $c = $b.GetPixel($n, 0); if ([int]$c.R + [int]$c.G + [int]$c.B -ge 24) { break }; $n++ }; $b.Dispose(); return $n }
function Cuts() { return "open $(CutPx), tabs $(CutPx 'Work'), rolled $(CutPx 'Rolled') px" }
function Want($radius) { return $radius * $Q - [math]::Sqrt($radius * $Q) }
function CutIs($radius) {
  if ($Pics) { return $true }
  for ($i = 0; $i -lt 20; $i++) {
    if (@('Docs', 'Work', 'Rolled' | Where-Object { [math]::Abs((CutPx $_) - (Want $(if ($_ -eq 'Rolled') { [math]::Min($radius, 18) } else { $radius }))) -gt 2 * $Q }).Count -eq 0) { return $true }
    Start-Sleep -Milliseconds 200
  }
  return $false
}
function Page() { return Js "(() => { const c = document.getElementById('cornerSizeCard'); return { entry: document.querySelector('$Sel').value, open: !c.hidden && c.getClientRects().length > 0, now: document.getElementById('cornerSizeNow').textContent, at: Number(document.getElementById('cornerSize').value) }; })()" }
# What config.json holds, once it agrees with what the program says (it is written a moment later).
function Stored() {
  $says = "$((PfJson settings get).fenceCorners)"
  for ($i = 0; $i -lt 20; $i++) { $has = "$((Get-Content "$PfApp\config\config.json" -Raw -Encoding UTF8 | ConvertFrom-Json).settings.fenceCorners)"; if ($has -eq $says) { return $has }; Start-Sleep -Milliseconds 200 }
  return "$says, but config.json has '$has'"
}
function Tell($p) { return "page: $($p.entry), slider $(if ($p.open) { "open at $($p.at), $($p.now)" } else { 'away' }); stored $(Stored); cut $(Cuts)" }
function Snap($name) {
  if (-not $Pics) { return }
  $b = Rect $script:Win; Start-Sleep -Milliseconds 700
  (Crop $name (Px2 10) (Px2 10) ($b.R - (Px2 10)) ($b.B - (Px2 10))).Dispose()
}
function OpenPage() {
  if (-not (PfSettings)) { return $false }
  $script:Win = [G]::FindWindowW('PecoFence.Settings', [NullString]::Value)
  $r = Rect $script:Win
  [void][L]::MoveWindow($script:Win, (Px2 420), (Px2 20), [math]::Min($r.R - $r.L, (Px2 1150)), [math]::Min($r.B - $r.T, (Px2 800)), $true); Start-Sleep -Milliseconds 800
  Js "(document.querySelector('$Sel').scrollIntoView({ block: 'center', behavior: 'instant' }), true)" | Out-Null
  Start-Sleep -Milliseconds 500
  return $true
}
# Opens the list with a click and clicks the row of $value.
function Pick($value, $picture = '') {
  PageClick $Sel
  if (-not (JsWait "document.querySelector('$Sel').matches(':open')" 3)) { throw 'the list did not open' }
  Start-Sleep -Milliseconds 400
  if ($picture) { Snap $picture }
  PageClick "$Sel option" ([array]::IndexOf($Values, $value))
  Start-Sleep -Milliseconds 900
}
# The screen point of a size on the slider (its thumb is 20 px wide).
function SizeAt($v) { $r = PageRect '#cornerSize'; $d = 10 * (Js 'devicePixelRatio'); return @([int]($r.x + $d + ($r.w - 2 * $d) * $v / 28), $r.cy) }
# Drags the thumb from size $a to size $b in steps, with the size the fence has on the way.
function DragSize($a, $b) {
  $p = SizeAt $a; [G]::MoveTo($p[0], $p[1]); Nap 300; MDown; Nap 200
  $script:Way = @(); $bad = @(); $dir = [math]::Sign($b - $a)
  for ($v = $a + 2 * $dir; $dir * ($b - $v) -ge 0; $v += 2 * $dir) {
    $to = SizeAt $v; [G]::MoveTo($to[0], $to[1]); Nap 450
    $s = Page; $ok = $s.open -and $s.entry -eq 'custom' -and $s.at -eq $v -and (CutIs $v)
    $script:Way += "$v" + ':' + (CutPx); if (-not $ok) { $bad += "at $v $(Tell $s)" }
  }
  MUp; Start-Sleep -Milliseconds 700
  return ,$bad
}

Case 'setup'
CloseWindows
Check 'a debug build (the page is reached over CDP)' $PfDebugBuild
$env:PECOFENCE_WEBVIEW_ARGS = '--remote-debugging-port=9352'
PfStart -Lang zh-CN
Pf settings set featureTips false | Out-Null; Pf settings set theme light | Out-Null; Pf settings set themeStyle liquidGlass | Out-Null
ClearFences | Out-Null
Pf fence set inbox desktopLayout false | Out-Null; Pf fence move inbox --x (Px2 40) --y (Px2 480) | Out-Null
function Make($title, $y) { Pf fence create --title $title --rect "$(Px2 40),$(Px2 $y),$(Px2 340),$(Px2 150)" | Out-Null }
Make 'Docs' 40; Make 'Work' 210; Make 'Games' 380
Pf fence merge Games --into Work | Out-Null
Make 'Rolled' 380; Pf fence roll Rolled | Out-Null
if (-not $Pics) {
  $b = New-Object Drawing.Bitmap 32, 32; $g = [Drawing.Graphics]::FromImage($b); $g.Clear([Drawing.Color]::Black); $g.Dispose()
  $b.Save("$PfRun\black.bmp", [Drawing.Imaging.ImageFormat]::Bmp); $b.Dispose()
  [G]::SystemParametersInfoW(0x14, 0, "$PfRun\black.bmp", 3) | Out-Null
}
Start-Sleep -Seconds 3
Check 'the settings page opens' (OpenPage)
$p = Page
Check 'a new configuration shows 中' ($p.entry -eq '8' -and -not $p.open -and (Stored) -eq '8' -and (CutIs 8)) (Tell $p)

Case 'the rows of the list'
foreach ($row in @(@('直角', '0', 0), @('小', '4', 4), @('大', '16', 16), @('跟随主题', 'followTheme', 16), @('中', '8', 8))) {
  Pick $row[1] $(if ($row[1] -eq '0') { 'list' } else { '' })
  $p = Page
  Check "a click on $($row[0]): the page, the configuration and the fence have it" ($p.entry -eq $row[1] -and -not $p.open -and (Stored) -eq $row[1] -and (CutIs $row[2])) (Tell $p)
  Snap "row-$($row[1])"
}
Pick 'custom'
$p = Page
Check 'a click on 自定义 opens the slider at the size in use and changes nothing' ($p.entry -eq 'custom' -and $p.open -and $p.at -eq 8 -and (Stored) -eq '8' -and (CutIs 8)) (Tell $p)
Snap 'custom-8'

Case 'the slider'
$bad = DragSize 8 28; $p = Page
Check 'dragged from 8 to 28 the fence follows and the slider stays, also over 16' ($bad.Count -eq 0) "size:cut $($Way -join ' ') $($bad -join '; ')"
Check 'let go at 28' ($p.entry -eq 'custom' -and $p.open -and $p.at -eq 28 -and (Stored) -eq '28' -and (CutIs 28)) (Tell $p)
Snap 'custom-28'
$bad = DragSize 28 8; $p = Page
Check 'dragged back to 8 the slider stays open' ($bad.Count -eq 0 -and $p.entry -eq 'custom' -and $p.open -and (Stored) -eq '8' -and (CutIs 8)) "size:cut $($Way -join ' ') $($bad -join '; ') $(Tell $p)"
$bad = DragSize 8 12; $p = Page
Check 'let go at 12' ($bad.Count -eq 0 -and (Stored) -eq '12' -and (CutIs 12)) (Tell $p)
Snap 'custom-12'

# A click on the rail takes the thumb there; the keys move it by 2, Home and End to the ends.
$to = SizeAt 20; [G]::Click($to[0], $to[1]); Start-Sleep -Milliseconds 900; $p = Page
Check 'a click on the rail at 20' ($p.entry -eq 'custom' -and $p.at -eq 20 -and (Stored) -eq '20' -and (CutIs 20)) (Tell $p)
foreach ($k in @(@('Left twice, to 16', 0x25, 2, 16), @('Left again', 0x25, 1, 14), @('Right', 0x27, 1, 16), @('Up', 0x26, 1, 18), @('Down', 0x28, 1, 16), @('Home', 0x24, 1, 0), @('End', 0x23, 1, 28))) {
  for ($i = 0; $i -lt $k[2]; $i++) { [G]::Press($k[1]); Start-Sleep -Milliseconds 120 }
  Start-Sleep -Milliseconds 900; $p = Page
  Check "the key $($k[0]): $($k[3])" ($p.entry -eq 'custom' -and $p.open -and $p.at -eq $k[3] -and (Stored) -eq "$($k[3])" -and (CutIs $k[3])) (Tell $p)
}
DragSize 28 12 | Out-Null

Case 'after a restart'
# 12 and 28 are sizes of one's own; 8 has a name, also when the slider gave it.
foreach ($row in @(@('12', 'custom', 12), @('28', 'custom', 28), @('8', '8', 8), @('0', '0', 0), @('followTheme', 'followTheme', 16))) {
  if ((Stored) -ne $row[0]) {
    if ($row[0] -in '28', '8') { $from = (Page).at; DragSize $from ([int]$row[0]) | Out-Null } else { Pick $row[1] }
  }
  $before = Tell (Page)
  PfQuit; PfStart -Lang ''
  $there = CutIs $row[2]
  if (-not (OpenPage)) { throw 'the settings page did not open after the restart' }
  $p = Page
  Check "restarted with $($row[0]): the fence has the corner before the page opens, the page shows the entry" ($there -and $p.entry -eq $row[1] -and $p.open -eq ($row[1] -eq 'custom') -and (-not $p.open -or $p.at -eq $row[2]) -and (Stored) -eq $row[0] -and (CutIs $row[2])) "before: $before; after: $(Tell $p)"
  Snap "restart-$($row[0])"
}

Case 'the command line while the page is open'
foreach ($row in @(@('5', 'custom', 5), @('8', '8', 8), @('square', '0', 0), @('followTheme', 'followTheme', 16))) {
  Pf settings set fenceCorners $row[0] | Out-Null; Start-Sleep -Milliseconds 1200; $p = Page
  Check "set to $($row[0]): the page shows the entry, the fences have the corner" ($p.entry -eq $row[1] -and $p.open -eq ($row[1] -eq 'custom') -and (-not $p.open -or $p.at -eq $row[2]) -and (Stored) -eq $row[0] -and (CutIs $row[2])) (Tell $p)
  Snap "cli-$($row[0])"
}
PfQuit
