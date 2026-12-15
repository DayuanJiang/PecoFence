# 插件的轻量层, the events of a light plugin's view (PecoFence 0.5.7). It grows with the events.
# With the kit's test plugin assets/plugin-events/events:
#   rows put in order by dragging (draggable, the event "reorder" {id, before}): a row dragged
#   down, up and to the end; a line shows the gap while it is dragged; let go outside the fence
#   nothing moves; Esc ends the drag; a view that comes during the drag does not end it; a click
#   that does not move is a click; a row with drag and draggable is dragged out.
#   run.sh --bin target/wintest-bin-debug [--var Scale=150] tests/plugin-events.ps1
$Assets = 'C:\pf\kit\assets\plugin-events'
if (-not "$Scale") { $Scale = '100' }
$K = [double]$Scale / 100.0

function Ev([string]$fid) { return @((FenceOut $fid) -split "`n" | Where-Object { $_ -like 'event:*' })[0] }
function WaitEv([string]$fid, $pattern, $sec = 8) {
  for ($n = 0; $n -lt $sec * 5; $n++) { if ("$(Ev $fid)".TrimEnd() -match $pattern) { return $true }; Start-Sleep -Milliseconds 200 }
  return $false
}
function Count([string]$fid, [string]$name) { if ((Ev $fid) -match "\b$name=(\d+)") { return [int]$Matches[1] }; return -1 }
function CellRects($w) {
  $v = DumpVal $w 'script_cells'
  if (-not $v -or $v -eq '-') { return @() }
  return @($v -split ';' | ForEach-Object { $pair = $_ -split ':'; $n = $pair[1] -split ','
    [pscustomobject]@{ i = [int]$pair[0]; l = [double]$n[0]; t = [double]$n[1]; r = [double]$n[2]; b = [double]$n[3] } })
}
function Hit($row) { $w = DumpOf 'Events' 5; return @(CellRects $w | Where-Object { $_.i -eq $row * 100 }) | Select-Object -First 1 }
# A point of row row on the screen: fx across it, dy DIPs under its top (negative: over its bottom).
function RowPt($row, $fx = 0.5, $dy = $null) {
  $r = Hit $row; $w = DumpOf 'Events' 5
  # (A negative number in a call arrives as text.)
  if ($null -ne $dy) { $dy = [double]$dy }
  $y = if ($null -eq $dy) { ($r.t + $r.b) / 2 } elseif ($dy -ge 0) { $r.t + $dy } else { $r.b + $dy }
  return @([int]($w.l + [double](DumpVal $w 'content_x') + ($r.l + ($r.r - $r.l) * $fx) * $K), [int]($w.t + [double](DumpVal $w 'content_y') + $y * $K))
}
# Row from is dragged to the point to and let go there.
function DragRow($from, $to) { $a = RowPt $from; DragTo $a[0] $a[1] $to[0] $to[1]; Start-Sleep -Milliseconds 400 }

Case 'setup'
CloseWindows
PfPlacePlugin "$Assets\events" 'events'
PfStart -Lang en -Script (DumpScript 400 30 3000) -LogLevel 'pecofence=debug'
Pf settings set tools.enabled true | Out-Null
Pf settings set theme light | Out-Null
ClearFences | Out-Null
$script:D = PfPluginFence 'Events' "60,20,$([int](420 * $K)),$([int](300 * $K))" 'events'
Check 'the test plugin runs and its view shows' (WaitEv $script:D 'event: - \| order=a,b,c,d' 15) (Ev $script:D)
ParkMouse; Start-Sleep -Seconds 1
Check 'the four rows and the row with both fields are drawn' ((Hit 1) -and (Hit 4) -and (Hit 5)) (DumpVal (DumpOf 'Events' 5) 'script_cells')

Case 'a row is dragged to another place among its siblings'
DragRow 1 (RowPt 3 0.5 -3)
Check 'the first row let go on the lower half of the third: it stands before the fourth' (WaitEv $script:D 'event: reorder a before d \| order=b,c,a,d') (Ev $script:D)
DragRow 4 (RowPt 1 0.5 3)
Check 'the last row let go on the upper half of the first: it is the first' (WaitEv $script:D 'event: reorder d before b \| order=d,b,c,a') (Ev $script:D)
DragRow 1 (RowPt 4 0.5 -2)
Check 'the first row let go on the lower half of the last: it is the last of the four (before the row under them)' (WaitEv $script:D 'event: reorder d before both \| order=b,c,a,d') (Ev $script:D)

Case 'the line, a release outside, Esc, a view during the drag, a click'
$a = RowPt 1; $to = RowPt 3 0.5 -3
[G]::MoveTo($a[0], $a[1]); Start-Sleep -Milliseconds 300
MDown; Start-Sleep -Milliseconds 200
for ($s = 1; $s -le 10; $s++) { [G]::MoveTo([int]($a[0] + ($to[0] - $a[0]) * $s / 10), [int]($a[1] + ($to[1] - $a[1]) * $s / 10)); Start-Sleep -Milliseconds 40 }
Start-Sleep -Milliseconds 400
# The line stands along the top of the fourth row: accent pixels there, none while nothing is dragged.
$top = RowPt 4 0.3 0
$g = [Px]::Grab($top[0], $top[1] - 2, 40, 4); $line = $g.GetPixel(20, 2); $g.Dispose()
$n = Count $script:D 'n'
Start-Sleep -Milliseconds 2300
$views = (Count $script:D 'n') - $n
[G]::MoveTo($to[0] + 1, $to[1]); Start-Sleep -Milliseconds 300
MUp; Start-Sleep -Milliseconds 600
$g = [Px]::Grab($top[0], $top[1] - 2, 40, 4); $rest = $g.GetPixel(20, 2); $g.Dispose()
$marked = [math]::Abs($line.R - $rest.R) + [math]::Abs($line.G - $rest.G) + [math]::Abs($line.B - $rest.B)
Check 'while the row is dragged a line shows the gap it would go to, and it goes there after two new views of the plugin' ($marked -gt 60 -and $views -ge 2 -and (WaitEv $script:D 'event: reorder b before d \| order=c,a,b,d')) "$(Ev $script:D); the line differs from the row at rest by $marked levels; views during the drag: $views"
$fr = (FenceGet $script:D).windowRect
DragRow 1 @([int]($fr.x + $fr.w + 60), (RowPt 3)[1])
Start-Sleep -Milliseconds 600
Check 'let go outside the fence: nothing moves and the plugin hears nothing' ((Ev $script:D) -match 'event: reorder b before d \| order=c,a,b,d') (Ev $script:D)
$a = RowPt 1; $to = RowPt 3 0.5 -3
[G]::MoveTo($a[0], $a[1]); Start-Sleep -Milliseconds 300
MDown; Start-Sleep -Milliseconds 200
for ($s = 1; $s -le 10; $s++) { [G]::MoveTo([int]($a[0] + ($to[0] - $a[0]) * $s / 10), [int]($a[1] + ($to[1] - $a[1]) * $s / 10)); Start-Sleep -Milliseconds 40 }
# The key is held as a finger holds it (the fence need not have the keyboard: it looks for Esc itself).
[G]::KeyDown(0x1B); Start-Sleep -Milliseconds 150; [G]::KeyUp(0x1B); Start-Sleep -Milliseconds 300
MUp; Start-Sleep -Milliseconds 800
Check 'Esc during the drag ends it: nothing moves, and the release is no click' ((Ev $script:D) -match 'event: reorder b before d \| order=c,a,b,d') (Ev $script:D)
$p = RowPt 2
[G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 700
Check 'a click that does not move is a click' (WaitEv $script:D 'event: click a \| order=c,a,b,d') (Ev $script:D)

Case 'a row with drag and draggable is dragged out'
$p = RowPt 5
DragTo $p[0] $p[1] ($p[0] + [int](40 * $K)) ($p[1] + [int](160 * $K))
Check 'its plugin hears the end of the drag out, and the order stays' (WaitEv $script:D 'event: dragend both \| order=c,a,b,d') (Ev $script:D)
Check 'the log names the field that is left out' ([bool](PfWaitLog 'draggable is left out' 3)) ''
Check 'no errors in the log' (@(PfLogErrors).Count -eq 0) ((PfLogErrors) -join ' | ')
