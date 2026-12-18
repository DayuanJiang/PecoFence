# 插件的轻量层, regions that scroll by themselves in a light plugin's view (overflowY: "auto",
# PecoFence 0.5.7) and overflow: "hidden", with the kit's test plugin assets/plugin-scroll/scroll:
# the wheel over a region moves its rows and not the fence; the areas follow, a click goes to
# the row that stands there; the place is kept over the plugin's new views; a shorter view is
# held to its content; the thumb moves the content; a box that is typed in goes with its row
# when its region is scrolled, keeps the keyboard out of the region's view and comes back into
# view at the next letter or caret key, as a focused field of a web page does (the popup, which
# opens while a screen reader runs, closes with its text there); the same when the fence's own
# rows scroll; a region whose row is followed stays at its end as lines are added; a
# container that hides what overflows it cuts the click, one that does not lets it through; a
# region in a region: Shift and the wheel, and Windows' sideways wheel, move the inner one
# sideways, a click goes to the day that stands there, and the wheel over the inner one, which
# has nothing to scroll up and down, moves the outer one.
#   run.sh --bin target/wintest-bin-debug [--var Scale=150] tests/plugin-scroll.ps1
$Assets = 'C:\pf\kit\assets\plugin-scroll'
if (-not "$Scale") { $Scale = '100' }
$K = [double]$Scale / 100.0

function Ev([string]$fid) { return @((FenceOut $fid) -split [char]10 | Where-Object { $_ -like 'event:*' })[0] }
function WaitEv([string]$fid, $pattern, $sec = 8) {
  for ($n = 0; $n -lt $sec * 5; $n++) { if ("$(Ev $fid)".TrimEnd() -match $pattern) { return $true }; Start-Sleep -Milliseconds 200 }
  return $false
}
function Count([string]$fid, [string]$name) { if ((Ev $fid) -match " $name=(\d+)") { return [int]$Matches[1] }; return -1 }
function CellRects($w) {
  $v = DumpVal $w 'script_cells'
  if (-not $v -or $v -eq '-') { return @() }
  return @($v -split ';' | ForEach-Object { $pair = $_ -split ':'; $n = $pair[1] -split ','
    [pscustomobject]@{ i = [int]$pair[0]; l = [double]$n[0]; t = [double]$n[1]; r = [double]$n[2]; b = [double]$n[3] } })
}
# The part that shows of row row (cell cell) of the Scroll fence, or nothing; a point of it
# on the screen; a click there.
function Area($row, $cell = 0) { return @(CellRects (DumpOf 'Scroll' 5) | Where-Object { $_.i -eq $row * 100 + $cell }) | Select-Object -First 1 }
function Pt($x, $y) {
  $w = DumpOf 'Scroll' 5
  return @([int]($w.l + [double](DumpVal $w 'content_x') + [double]$x * $K), [int]($w.t + [double](DumpVal $w 'content_y') + [double]$y * $K))
}
function ClickArea($r) { $p = Pt (($r.l + $r.r) / 2) (($r.t + $r.b) / 2); [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 400; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 900 }
# The wheel, notches at a time, over the middle of an area; then the dump has the new places.
function WheelOver($r, $notches) {
  $p = Pt (($r.l + $r.r) / 2) (($r.t + $r.b) / 2); [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 300
  [CW]::Wheel($notches); Start-Sleep -Milliseconds 1000
}

Case 'setup'
CloseWindows
PfPlacePlugin "$Assets\scroll" 'scroll'
PfStart -Lang en -Script (DumpScript 400 30 3000) -LogLevel 'pecofence=debug'
Pf settings set tools.enabled true | Out-Null
Pf settings set theme light | Out-Null
ClearFences | Out-Null
$script:Fence = PfPluginFence 'Scroll' "60,20,$([int](420 * $K)),$([int](520 * $K))" 'scroll'
Check 'the test plugin runs and its view shows' (WaitEv $script:Fence 'event: - \| n=\d+ logs=3' 15) (Ev $script:Fence)
ParkMouse; Start-Sleep -Seconds 1

Case 'the wheel over a region'
$list = Area 1; $first = Area 2; $status = Area 15
Check 'the region shows its first lines; the twelfth is under its edge and has no area' ($list -and $first -and [math]::Abs($first.t - $list.t) -lt 3 -and -not (Area 14)) (DumpVal (DumpOf 'Scroll' 5) 'script_cells')
# A notch is three rows of the fence, a top-level row of text: a line and the 6 DIPs between
# two (fence_chrome.rs: twice SCRIPT_ROW_PAD_Y). In the region a line's box is its text's, so
# the last line that shows now and the lines under it stand six such rows higher after two.
$line = (Area 3).t - (Area 2).t; $cut = @(5..14 | Where-Object { Area $_ })[-1]; $was = (Area $cut).t
WheelOver $list -2
$buttons = Area 15
$now = @(5..14 | Where-Object { Area $_ })[0]
$moved = $now -and [math]::Abs((Area $now).b - ($was + ($now - $cut + 1) * $line - 6 * ($line + 6))) -lt 1.5
Check 'two notches down: the first line is gone, the lines moved up by six rows of the fence, the fence did not scroll' (-not (Area 2) -and $moved -and [math]::Abs($buttons.t - $status.t) -lt 0.6) "a line is $line tall; line $($cut - 2) stood at $was, line $($now - 2) ends at $((Area $now).b) now; $(DumpVal (DumpOf 'Scroll' 5) 'script_cells')"
$seen = @(5..14 | ForEach-Object { $row = $_; $a = Area $row; if ($a -and ($a.b - $a.t) -gt 12) { [pscustomobject]@{ row = $row; a = $a } } }) | Select-Object -First 1
ClickArea $seen.a
Check 'a click goes to the line that stands there now' (WaitEv $script:Fence "event: click l$($seen.row - 2) ") (Ev $script:Fence)
$top = (Area $seen.row).t
Start-Sleep -Milliseconds 2300
Check 'the region keeps its place over the plugin''s new views' ([math]::Abs((Area $seen.row).t - $top) -lt 0.6) "$((Area $seen.row).t) was $top"
WheelOver $list -20
$last = Area 14
Check 'at its end the last line stands at the region''s bottom edge' ($last -and [math]::Abs($last.b - ($list.b - 1)) -lt 2.5) "line=$($last.t),$($last.b) region=$($list.t),$($list.b)"

Case 'a shorter view, the thumb, an open box'
ClickArea (Area 15 1)
Check 'a view with two lines: the region is held to its content, the first line is back at its top' ((WaitEv $script:Fence 'event: click short ') -and (Area 2) -and [math]::Abs((Area 2).t - $first.t) -lt 0.6) (DumpVal (DumpOf 'Scroll' 5) 'script_cells')
ClickArea (Area 5 1)
$ok = WaitEv $script:Fence 'event: click short '
Start-Sleep -Milliseconds 800
$list = Area 1
$from = Pt ($list.r - 4) ($list.t + 8); $to = Pt ($list.r - 4) ($list.t + 48)
[G]::MoveTo($from[0], $from[1]); Start-Sleep -Milliseconds 400
MDown; Start-Sleep -Milliseconds 200
for ($s = 1; $s -le 8; $s++) { [G]::MoveTo($from[0], [int]($from[1] + ($to[1] - $from[1]) * $s / 8)); Start-Sleep -Milliseconds 50 }
MUp; Start-Sleep -Milliseconds 800
Check 'the thumb dragged down moves the lines up: the first line is gone' (-not (Area 2) -and (Area 9)) (DumpVal (DumpOf 'Scroll' 5) 'script_cells')
WheelOver $list 20
# The caret of the box that is typed in, in screen px: x, y, height (nothing while its row is
# not drawn); the box's text in code units.
function Caret() { return @("$(DumpVal (DumpOf 'Scroll' 5) 'box_caret')" -split ',' | Where-Object { $_ -match '^-?\d+$' } | ForEach-Object { [int]$_ }) }
function Units([string]$s) { return (@($s.ToCharArray() | ForEach-Object { '{0:x}' -f [int]$_ }) -join ',') }
ClickArea (Area 4)
$ed = OwnBox 'Scroll' 5
[G]::Type('ab'); Start-Sleep -Milliseconds 300
$c0 = Caret; $under = Area 6
# The wheel over the line under the box moves the region by a notch (three rows of the fence).
WheelOver (Area 5) -1
$c1 = Caret; $moved = $under.t - (Area 6).t
Check 'the region scrolled under a box that is typed in: the box stays open, goes up with its row, and the plugin hears nothing' ($ed -eq '4' -and (OwnBox 'Scroll' 1) -eq '4' -and $moved -gt 20 -and $c0.Count -eq 3 -and $c1.Count -eq 3 -and [math]::Abs(($c0[1] - $c1[1]) - $moved * $K) -lt 2.5 -and (Ev $script:Fence) -notmatch 'event: text box') "the open box's row '$(OwnBox 'Scroll' 1)'; the lines moved up by $moved, the caret from $($c0 -join ',') to $($c1 -join ','); $(Ev $script:Fence)"
WheelOver $list -3
$out = -not (Area 4)
[G]::Type('c'); Start-Sleep -Milliseconds 600
$list = Area 1; $back = Area 4
Check 'out of the region''s view the box keeps the keyboard: a letter typed there stands in it and brings it back into view, whole' ($out -and (OwnBoxText 'Scroll') -eq (Units 'abc') -and $back -and $back.t -ge $list.t - 0.6 -and $back.b -le $list.b + 0.6 -and ($back.b - $back.t) -gt 20) "out of view before the letter: $out; the box's text '$(OwnBoxText 'Scroll')'; its row $($back.t)..$($back.b) in the region $($list.t)..$($list.b)"
WheelOver $list -3
$out = -not (Area 4)
[G]::Press(0x25); Start-Sleep -Milliseconds 600
$list = Area 1; $back = Area 4
Check 'a caret key does the same, and moves the caret' ($out -and $back -and $back.t -ge $list.t - 0.6 -and $back.b -le $list.b + 0.6 -and "$(DumpVal (DumpOf 'Scroll' 5) 'box_sel')" -eq '2..2') "out of view before the key: $out; its row $($back.t)..$($back.b) in the region $($list.t)..$($list.b); the caret's place $(DumpVal (DumpOf 'Scroll' 5) 'box_sel')"
[G]::Press(0x0D); Start-Sleep -Milliseconds 600
Check 'Enter closes it with its text' ((WaitEv $script:Fence 'event: text box \|.* box=abc') -and (NoOwnBox 'Scroll' 3)) (Ev $script:Fence)
# The fence's own rows: the fence made short, the wheel over a row outside the regions.
Pf fence move $script:Fence --rect "60,20,$([int](420 * $K)),$([int](230 * $K))" | Out-Null; Start-Sleep -Seconds 2
WheelOver (Area 1) 20
ClickArea (Area 4)
$ed = OwnBox 'Scroll' 5
$at0 = [double](DumpVal (DumpOf 'Scroll' 5) 'scroll')
WheelOver (Area 0) -3
$at1 = [double](DumpVal (DumpOf 'Scroll' 5) 'scroll'); $out = -not (Area 4)
[G]::Type('z'); Start-Sleep -Milliseconds 600
$at2 = [double](DumpVal (DumpOf 'Scroll' 5) 'scroll'); $back = Area 4
Check 'the fence''s own rows scrolled under the box: it stays open, and a letter brings the rows back so that it shows' ($ed -eq '4' -and $at1 -gt $at0 + 20 -and $out -and (OwnBox 'Scroll' 1) -eq '4' -and $back -and ($back.b - $back.t) -gt 20 -and $at2 -lt $at1) "the rows' offset $at0, $at1 after the wheel, $at2 after the letter; the box out of view after the wheel: $out; its row now $($back.t)..$($back.b)"
[G]::Press(0x1B); Start-Sleep -Milliseconds 500
Pf fence move $script:Fence --rect "60,20,$([int](420 * $K)),$([int](520 * $K))" | Out-Null; Start-Sleep -Seconds 2
WheelOver (Area 1) 20
# The popup, as it opens while a screen reader runs (the steps set Windows' flag): it cannot go
# with its row, and closes with its text when its region is scrolled.
[G]::SystemParametersInfoW(0x47, 1, [NullString]::Value, 2) | Out-Null
ClickArea (Area 4)
$pop = WaitWin 'PecoFence.Rename' 5
[G]::Type('pq'); Start-Sleep -Milliseconds 300
WheelOver (Area 5) -1
Check 'the popup: it closes with its text when its region is scrolled' ($pop -ne [IntPtr]::Zero -and (WaitGoneWin 'PecoFence.Rename' 3) -and (WaitEv $script:Fence 'event: text box \|.* box=pq')) (Ev $script:Fence)
[G]::SystemParametersInfoW(0x47, 0, [NullString]::Value, 2) | Out-Null
WheelOver (Area 1) 20

Case 'a region that follows its end, and overflow hidden'
$log = Area 16
$shows = $true
foreach ($line in 4..8) {
  ClickArea (Area 15 0)
  $null = WaitEv $script:Fence "logs=$line" 5
  Start-Sleep -Milliseconds 500
  $newest = Area (16 + $line)
  if (-not $newest -or [math]::Abs($newest.b - $log.b) -gt 2.5) { $shows = $false }
}
Check 'as lines are added the region stays at its end: the newest line stands at its bottom edge' ($shows -and (Count $script:Fence 'logs') -eq 8) "newest=$((Area 24).t),$((Area 24).b) region=$($log.t),$($log.b)"
$base = 16 + 8
$h1 = Area ($base + 2); $h3 = Area ($base + 4); $v3 = Area ($base + 8)
Check 'a container that hides what overflows it cuts the row under its edge; one that does not shows it whole' ($h1 -and -not $h3 -and $v3 -and ($v3.b - $v3.t) -gt 14) (DumpVal (DumpOf 'Scroll' 5) 'script_cells')
ClickArea $v3
Check 'the row that overflows a container without the cut takes its click' (WaitEv $script:Fence 'event: click v3 ') (Ev $script:Fence)

Case 'a region in a region, and sideways'
# The wheel with Shift held, and Windows' sideways wheel (to the right when positive), over
# the middle of an area.
function ShiftWheelOver($r, $notches) {
  $p = Pt (($r.l + $r.r) / 2) (($r.t + $r.b) / 2); [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 300
  [G]::KeyDown(0x10); Start-Sleep -Milliseconds 150; [CW]::Wheel($notches); Start-Sleep -Milliseconds 250; [G]::KeyUp(0x10); Start-Sleep -Milliseconds 900
}
function TiltOver($r, $notches) {
  $p = Pt (($r.l + $r.r) / 2) (($r.t + $r.b) / 2); [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 300
  [G]::mouse_event(0x1000, 0, 0, [uint32](([int64]$notches * 120) -band 0xFFFFFFFFL), [UIntPtr]::Zero); Start-Sleep -Milliseconds 1000
}
# After the row without the cut and the empty row: the outer region, the week in it, its eight
# days, the four rows under it.
$outer = $base + 10; $week = $outer + 1; $day = $week; $under = $week + 8
$w0 = Area $week; $d1 = Area ($day + 1); $u1 = Area ($under + 1)
Check 'the two regions are drawn: the week''s first days show and its last is out of sight; the first row under it shows, the fourth is under the outer region''s edge' ((Area $outer) -and $w0 -and $d1 -and $u1 -and -not (Area ($day + 8)) -and -not (Area ($under + 4))) (DumpVal (DumpOf 'Scroll' 5) 'script_cells')
ShiftWheelOver $w0 -2
$d5 = Area ($day + 5)
Check 'Shift and the wheel move the week sideways: its first day is gone, a later one shows, the outer region stayed' (-not (Area ($day + 1)) -and $d5 -and [math]::Abs((Area ($under + 1)).t - $u1.t) -lt 0.6) (DumpVal (DumpOf 'Scroll' 5) 'script_cells')
ClickArea $d5
Check 'a click goes to the day that stands there now' (WaitEv $script:Fence 'event: click d5 ') (Ev $script:Fence)
TiltOver (Area $week) 1
$far = -not (Area ($day + 2)) -and (Area ($day + 7))
TiltOver (Area $week) -6
$back = Area ($day + 1)
Check 'the sideways wheel of Windows moves the week on to the right, and back to its start' ($far -and $back -and [math]::Abs($back.l - $d1.l) -lt 0.6) "far=$far first day=$($back.l) was $($d1.l)"
WheelOver (Area $week) -1
Check 'the wheel over the week, which has nothing to scroll up and down, moves the outer region: its fourth row shows, the week is gone' ((Area ($under + 4)) -and -not (Area $week)) (DumpVal (DumpOf 'Scroll' 5) 'script_cells')
Check 'no errors in the log' (@(PfLogErrors).Count -eq 0) ((PfLogErrors) -join ' | ')
