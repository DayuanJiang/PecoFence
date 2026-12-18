# 插件的轻量层, the combinations no single part of the light view owns (PecoFence 0.5.7). It
# grows with the parts. With the kit's test plugin assets/plugin-combos/combos:
#   a press follows its row, its cell and its text box when a new view moves them in the view
#   under the pointer (they are found by kind and id); a row pressed while the view changes ten
#   times a second is clicked; a press on a row that a new view takes away ends as
#   pointercancel with the row's id and clicks nothing, also not the row that stands there now;
#   a turn of the wheel names its row in a view that came before the turn's own turn in the app
#   (the wheel waits in the window for that: PECOFENCE_TEST_WHEEL_HOLD_MS); turns of the wheel
#   that a handler of 30 ms cannot keep up with, beside a timer, do not stop the plugin, and
#   every turn is counted; a colour with alpha in a row, in a cell and in a drawing step shows
#   between the opaque colour and none, and a fill that is not read leaves the outline.
#   run.sh --bin target/wintest-bin-debug [--var Scale=150] tests/plugin-combos.ps1
$Assets = 'C:\pf\kit\assets\plugin-combos'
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
# The area of row row, cell cell of the fence as drawn now (content DIPs).
function Hit($row, $cell = 0) { $w = DumpOf 'Combos' 5; return @(CellRects $w | Where-Object { $_.i -eq $row * 100 + $cell }) | Select-Object -First 1 }
# A point of the fence's content (DIPs) on screen (px).
function Pt($x, $y) {
  $w = DumpOf 'Combos' 5
  return @([int]($w.l + [double](DumpVal $w 'content_x') + $x * $K), [int]($w.t + [double](DumpVal $w 'content_y') + $y * $K))
}
# Row row as the steps name it (the header of the test plugin's main.js): after the container, a row stands one further down in the view while two hidden rows are in it (an odd count of turns).
function At($row, $cell = 0) { return Hit ($row + (Count $script:D 'flips') % 2) $cell }
function Mid($r) { return Pt (($r.l + $r.r) / 2) (($r.t + $r.b) / 2) }
# The button goes down on p, the wheel turns over it (the view changes), the button is let go.
function PressTurnRelease($p, [int]$turns = 1, [int]$apart = 90) {
  [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 500
  MDown; Start-Sleep -Milliseconds 150
  for ($i = 0; $i -lt $turns; $i++) { [CW]::Wheel(1); Start-Sleep -Milliseconds $apart }
  Start-Sleep -Milliseconds 450
  MUp; Start-Sleep -Milliseconds 600
}
# How red the pixels of a rectangle of the screen are: the mean of red less the mean of green and blue.
function Redness($x, $y, $w, $h) {
  $b = [Px]::Grab($x, $y, $w, $h); $sum = 0.0
  for ($j = 0; $j -lt $b.Height; $j++) { for ($i = 0; $i -lt $b.Width; $i++) { $c = $b.GetPixel($i, $j); $sum += $c.R - ($c.G + $c.B) / 2.0 } }
  $n = $b.Width * $b.Height; $b.Dispose()
  return [math]::Round($sum / $n, 2)
}
function AreaRedness($r) { if (-not $r) { return 0 }; $a = Pt $r.l $r.t; $z = Pt $r.r $r.b; return Redness $a[0] $a[1] ($z[0] - $a[0]) ($z[1] - $a[1]) }
# Of three areas with the same text (opaque red, half opaque red, the fence's own colour): the half one stands between the two, a quarter to three quarters of the way.
function Between($opaque, $half, $plain) { $d = $opaque - $plain; return $d -gt 4 -and ($half - $plain) -gt 0.25 * $d -and ($half - $plain) -lt 0.75 * $d }

Case 'setup'
CloseWindows
PfPlacePlugin "$Assets\combos" 'combos'
PfStart -Lang en -Script (DumpScript 400 30 3000) -LogLevel 'pecofence=debug'
Pf settings set tools.enabled true | Out-Null
# The boxes of this file are the popup's, the small window with Windows' edit control that the
# setting tools.ownEditor off brings back (it is on by default since 0.5.7): the box typed in on
# the fence itself is plugin-editor.ps1's and plugin-editor-keys.ps1's.
Pf settings set tools.ownEditor false | Out-Null
Pf settings set theme light | Out-Null
ClearFences | Out-Null
$script:D = PfPluginFence 'Combos' "60,20,$([int](440 * $K)),$([int]([math]::Min(560 * $K, 840)))" 'combos'
Check 'the test plugin runs and its view shows' (WaitOut $script:D 'event: - \| flips=0' 15) (Ev $script:D)
ParkMouse; Start-Sleep -Seconds 1
# Where the rows stand; they stay there on the screen while their places in the view change.
$go = Hit 2; $a = Hit 3 0; $b = Hit 3 1; $q = Hit 4; $gone = Hit 5; $back = Hit 6; $slow = Hit 7
Check 'go, the two cells, the box, gone, back and slow are drawn' ($go -and $a -and $b -and $q -and $gone -and $back -and $slow) (DumpVal (DumpOf 'Combos' 5) 'script_cells')
$pGo = Mid $go; $pA = Mid $a; $pQ = Mid $q; $pGone = Mid $gone; $pBack = Mid $back; $pSlow = Mid $slow

Case 'a press follows its row, its cell and its box to their new place in the view'
PressTurnRelease $pGo
Check 'pressed on "go", the view turned over under the button, let go: "go" is clicked' ((WaitOut $script:D 'event: click go \| flips=1 clicks=1') -and -not (Hit 2) -and (Hit 3)) "$(Ev $script:D); its place in the view: $(if (Hit 3) { 3 } else { 2 })"
PressTurnRelease $pA
Check 'the same on cell "a": "a" is clicked' (WaitOut $script:D 'event: click a \| flips=2 clicks=2') (Ev $script:D)
PressTurnRelease $pQ
$ed = WaitWin 'PecoFence.Rename' 5
Check 'the same on the text box: its editor opens' ($ed -ne [IntPtr]::Zero -and (Count $script:D 'flips') -eq 3) (Ev $script:D)
[G]::Type('typed'); Start-Sleep -Milliseconds 300
[G]::Press(0x0D); Start-Sleep -Milliseconds 800
Check 'Enter: the plugin gets the text with the box''s id' ((WaitOut $script:D 'event: text q \|.*box=typed') -and (WaitGoneWin 'PecoFence.Rename' 3)) (Ev $script:D)

Case 'a row is clicked while the view changes ten times a second'
$before = Count $script:D 'clicks'; $flips = Count $script:D 'flips'
for ($n = 0; $n -lt 5; $n++) { PressTurnRelease $pGo 5 90 }
Check 'five presses on "go", five turns of the view during each (the button is at its other place when it is let go): five clicks on "go"' ((WaitOut $script:D 'event: click go') -and (Count $script:D 'clicks') -eq $before + 5) "$(Ev $script:D) (clicks before: $before)"
Check 'the view did change during the presses' ((Count $script:D 'flips') -ge $flips + 15) "flips $flips -> $(Count $script:D 'flips')"

Case 'a press on a row that a new view takes away is cancelled'
$before = Count $script:D 'clicks'
PressTurnRelease $pGone
Check 'pressed on "gone", the wheel took it out of the view, let go: pointercancel with the id of the pressed row, and no click (also not on "back", which stands there now)' ((WaitOut $script:D 'event: pointercancel gone \|.* cancels=1 gone=1') -and (Count $script:D 'clicks') -eq $before) "$(Ev $script:D) (clicks before: $before)"
[G]::Click($pGone[0], $pGone[1]); Start-Sleep -Milliseconds 700
Check 'a click on "back" (where "gone" was) puts the row back' (WaitOut $script:D 'event: click back \|.* gone=0') (Ev $script:D)

Case 'turns of the wheel that the plugin cannot keep up with do not stop it'
$ticks = Count $script:D 'ticks'
[G]::MoveTo($pSlow[0], $pSlow[1]); Start-Sleep -Milliseconds 500
# 40 turns in two seconds: 30 ms each is 600 ms a second, beside the timer's 20 ms.
for ($i = 0; $i -lt 40; $i++) { [CW]::Wheel(1); Start-Sleep -Milliseconds 50 }
$all = WaitOut $script:D 'slow=40 ' 15
$stopped = @(Get-Content (PfLogPath) | Where-Object { $_ -match 'plugin stopped by PecoFence' }).Count
Check 'every turn is counted and the plugin was not stopped' ($all -and $stopped -eq 0) "$(Ev $script:D); stops in the log: $stopped"
Start-Sleep -Seconds 2
Check 'its timer went on' ((Count $script:D 'ticks') -ge $ticks + 3) "ticks $ticks -> $(Count $script:D 'ticks')"

Case 'a colour with alpha shows between the opaque colour and none'
ParkMouse; Start-Sleep -Seconds 1
$r1 = AreaRedness (At 8); $r2 = AreaRedness (At 9); $r3 = AreaRedness (At 10)
Check 'a row''s text in half opaque red is between the opaque red and the fence''s own colour' (Between $r1 $r2 $r3) "redness $r1, $r2, $r3"
$c1 = AreaRedness (At 11 0); $c2 = AreaRedness (At 11 1); $c3 = AreaRedness (At 11 2)
Check 'a cell''s text: the same' (Between $c1 $c2 $c3) "redness $c1, $c2, $c3"
# The drawing's squares: 20 DIPs wide at 10, 50 and 90 from the fence's left edge, 5 under the row's top.
$cv = At 12
$sq = { param($x) $p = Pt ($cv.l + $x + 6) ($cv.t + 11); Redness $p[0] $p[1] ([int](8 * $K)) ([int](8 * $K)) }
$s1 = & $sq 10; $s2 = & $sq 50; $s3 = & $sq 90; $s0 = & $sq 130
Check 'a drawing''s squares: red, half red, and one whose fill is not read keeps its inside empty' ($s1 -gt 200 -and (Between $s1 $s2 $s0) -and [math]::Abs($s3 - $s0) -lt 15) "redness $s1, $s2, $s3, beside them $s0"
# The outline of the third square: the pixel of a strip across its left edge that is furthest from the pixel beside the squares.
$strip = { param($x) $p = Pt ($cv.l + $x - 2) ($cv.t + 11); $b = [Px]::Grab($p[0], $p[1], [int](5 * $K), 2); $bgp = Pt ($cv.l + 130) ($cv.t + 11); $g = [Px]::Grab($bgp[0], $bgp[1], 2, 2); $bg = $g.GetPixel(0, 0); $g.Dispose()
  $far = 0; for ($i = 0; $i -lt $b.Width; $i++) { $c = $b.GetPixel($i, 0); $d = [math]::Abs($c.R - $bg.R) + [math]::Abs($c.G - $bg.G) + [math]::Abs($c.B - $bg.B); if ($d -gt $far) { $far = $d } }
  $b.Dispose(); $far }
$line = & $strip 90
Check 'and has its outline' ($line -gt 60) "the strip across its left edge is at most $line levels from the background"

Case 'a turn of the wheel names its row in a view that came before its turn'
# Two turns over "go" at once. Each waits 300 ms in the window before it is handed to the app
# (PECOFENCE_TEST_WHEEL_HOLD_MS, debug builds): the view the plugin shows for the first turn, in
# which "go" stands one row further down, is there before the second turn's own turn. By its
# place the second turn would be a hidden row's and be dropped.
PfQuit
$env:PECOFENCE_TEST_WHEEL_HOLD_MS = '300'
PfStart -Lang en -Script (DumpScript 400 30 3000) -LogLevel 'pecofence=debug'
Remove-Item Env:PECOFENCE_TEST_WHEEL_HOLD_MS
$again = WaitOut $script:D 'event: - \| flips=0' 15
[G]::MoveTo($pGo[0], $pGo[1]); Start-Sleep -Milliseconds 800
[CW]::Wheel(1); [CW]::Wheel(1)
$both = WaitOut $script:D 'event: wheel go \| flips=2 ' 8
$dropped = @(Get-Content (PfLogPath) | Where-Object { $_ -match 'wheel over a part that' }).Count
Check 'two turns over "go", the first one''s view shown before the second one''s turn: both are told as "go"' ($again -and $both -and $dropped -eq 0) "$(Ev $script:D); turns dropped in the log: $dropped"
