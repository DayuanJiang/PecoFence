# 插件的轻量层, the events of a light plugin's view (PecoFence 0.5.7). It grows with the events.
# With the kit's test plugin assets/plugin-events/events:
#   rows put in order by dragging (draggable, the event "reorder" {id, before}): a row dragged
#   down, up and to the end; a line shows the gap while it is dragged; let go outside the fence
#   nothing moves; Esc ends the drag; a view that comes during the drag does not end it; a click
#   that does not move is a click; a row with drag and draggable is dragged out.
# With the kit's test plugin assets/plugin-events/pieces:
#   a piece of a text that takes a click (id: the event "click"; href: its address opens in the
#   browser when its host is declared): a click on the piece and beside it, a piece on two
#   lines, the hand pointer, an address that is not declared; and the text styles (italic,
#   underlined, struck through, a piece in a size, weight and colour of its own).
# With the kit's test plugin assets/plugin-events/pointer: where a click fell (offsetX, offsetY
#   from the row's top left, the modifier keys), pointerdown and pointerup, a press that ends
#   off its row (pointerup, no click), a view between the press and the release, and the
#   event contextmenu when the fence's menu opens by the mouse and by the menu key; an entry of
#   a submenu chosen two views after the menu opened.
# With the kit's test plugin assets/plugin-events/counter, which has no handler for dblclick:
#   two quick presses on a plain row, on a to-do and on a button are two presses, two releases
#   and two clicks (a plugin with a handler gets pointerdown, pointerup, dblclick for the second).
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
PfPlacePlugin "$Assets\pieces" 'pieces'
PfPlacePlugin "$Assets\pointer" 'pointer'
PfPlacePlugin "$Assets\counter" 'counter'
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
Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices;
public static class EvCur {
  [StructLayout(LayoutKind.Sequential)] struct CI { public int cb; public int flags; public IntPtr h; public int x; public int y; }
  [DllImport("user32.dll")] static extern bool GetCursorInfo(ref CI ci);
  [DllImport("user32.dll")] static extern IntPtr LoadCursorW(IntPtr inst, IntPtr id);
  // The pointer's shape: hand, arrow or other.
  public static string Shape() {
    var ci = new CI(); ci.cb = Marshal.SizeOf(typeof(CI)); GetCursorInfo(ref ci);
    if (ci.h == LoadCursorW(IntPtr.Zero, (IntPtr)32649)) return "hand";
    if (ci.h == LoadCursorW(IntPtr.Zero, (IntPtr)32512)) return "arrow";
    return "other";
  }
}
'@
# The areas of the Pieces fence with number i (a row's is its place times 100, a piece's that
# plus one plus its place among the pieces; a piece on two lines has two), from the top.
function PieceRects($i) { return @(CellRects (DumpOf 'Pieces' 5) | Where-Object { $_.i -eq $i } | Sort-Object t) }
# A point of an area of the Pieces fence on the screen: fx across it, dx DIPs right of that.
function PiecePt($r, $fx = 0.5, $dx = 0) {
  $w = DumpOf 'Pieces' 5; $dx = [double]$dx
  return @([int]($w.l + [double](DumpVal $w 'content_x') + ($r.l + ($r.r - $r.l) * $fx + $dx) * $K), [int]($w.t + [double](DumpVal $w 'content_y') + ($r.t + $r.b) / 2 * $K))
}
# The picture of an area of the Pieces fence: its ink (the pixels far from the first pixel of
# their column: the area's first row is the plate over the text, and the plate changes along a
# row where the fence stands over an edge in the wallpaper) as
# a text of 0 and 1, the longest run of ink along one pixel row with that row's place (0 at
# the top, 1 at the bottom), how many pixels are red, and its height in pixels.
function Ink($r) {
  $w = DumpOf 'Pieces' 5
  $x = [int]($w.l + [double](DumpVal $w 'content_x') + $r.l * $K); $y = [int]($w.t + [double](DumpVal $w 'content_y') + $r.t * $K)
  $gw = [int](($r.r - $r.l) * $K); $gh = [int](($r.b - $r.t) * $K)
  $g = [Px]::Grab($x, $y, $gw, $gh); $ground = @(0..($gw - 1) | ForEach-Object { $g.GetPixel($_, 0) })
  $best = 0; $at = 0.0; $red = 0; $sig = New-Object System.Text.StringBuilder
  for ($py = 0; $py -lt $gh; $py++) {
    $run = 0
    for ($px = 0; $px -lt $gw; $px++) {
      $c = $g.GetPixel($px, $py); $bg = $ground[$px]
      $far = ([math]::Abs($c.R - $bg.R) + [math]::Abs($c.G - $bg.G) + [math]::Abs($c.B - $bg.B)) -gt 150
      if ($far) { $run++; if ($run -gt $best) { $best = $run; $at = $py / $gh } } else { $run = 0 }
      if ($c.R -gt 170 -and $c.G -lt 100 -and $c.B -lt 100) { $red++ }
      [void]$sig.Append($(if ($far) { '1' } else { '0' }))
    }
  }
  $g.Dispose()
  return [pscustomobject]@{ run = $best; at = [math]::Round($at, 2); red = $red; h = $gh; sig = $sig.ToString() }
}
# How many pixels of two pictures of one size differ in ink.
function InkDiff($a, $b) {
  if ($a.sig.Length -ne $b.sig.Length) { return -1 }
  $n = 0; for ($i = 0; $i -lt $a.sig.Length; $i++) { if ($a.sig[$i] -ne $b.sig[$i]) { $n++ } }
  return $n
}

Case 'a piece of text takes a click'
$script:Pieces = PfPluginFence 'Pieces' "$([int](60 + 420 * $K + 30)),20,$([int](360 * $K)),$([int](460 * $K))" 'pieces'
Check 'the test plugin runs and its view shows' (WaitEv $script:Pieces 'event: - \| asked=0 wrap=0' 15) (Ev $script:Pieces)
ParkMouse; Start-Sleep -Seconds 1
$link = @(PieceRects 102); $ask = @(PieceRects 103); $wrapped = @(PieceRects 302); $far = @(PieceRects 502)
$areas = DumpVal (DumpOf 'Pieces' 5) 'script_cells'
Check 'each piece that takes a click has its area, and the piece on two lines has two, one under the other' ($link.Count -eq 1 -and $ask.Count -eq 1 -and $far.Count -eq 1 -and $wrapped.Count -ge 2 -and $wrapped[-1].t -ge $wrapped[0].b - 1) $areas
$p = PiecePt $ask[0]
[G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 500
$over = [EvCur]::Shape()
$beside = PiecePt $link[0] 0 -12
[G]::MoveTo($beside[0], $beside[1]); Start-Sleep -Milliseconds 500
$off = [EvCur]::Shape()
Check 'the pointer is a hand over the piece and an arrow on the text beside it' ($over -eq 'hand' -and $off -eq 'arrow') "over=$over beside=$off"
[G]::Click($p[0], $p[1])
Check 'a click on the piece is a click with its id' (WaitEv $script:Pieces 'event: click ask \| asked=1 wrap=0') (Ev $script:Pieces)
[G]::Click($beside[0], $beside[1]); Start-Sleep -Milliseconds 1200
Check 'a click on the text beside it is none' ((Ev $script:Pieces) -match 'event: click ask \| asked=1 wrap=0') (Ev $script:Pieces)
$p = PiecePt $wrapped[0]
[G]::Click($p[0], $p[1])
Check 'a click on the first line of the piece on two lines is a click with its id' (WaitEv $script:Pieces 'event: click wrap \| asked=1 wrap=1') (Ev $script:Pieces)
$p = PiecePt $wrapped[-1]
[G]::Click($p[0], $p[1])
Check 'and so is a click on its last line' (WaitEv $script:Pieces 'event: click wrap \| asked=1 wrap=2') (Ev $script:Pieces)

Case 'a piece with an address'
# A link answers the pointer: under it it stands on a faint plate, as WinUI's HyperlinkButton; a piece
# with an id alone keeps its ground. The area's pixels with the pointer on the text beside the piece and
# with it on the piece: how many differ, of how many.
function Answer($r) {
  $w = DumpOf 'Pieces' 5
  $x = [int]($w.l + [double](DumpVal $w 'content_x') + $r.l * $K); $y = [int]($w.t + [double](DumpVal $w 'content_y') + $r.t * $K)
  $gw = [int](($r.r - $r.l) * $K); $gh = [int](($r.b - $r.t) * $K)
  $off = PiecePt $r 0 -12; [G]::MoveTo($off[0], $off[1]); Start-Sleep -Milliseconds 600
  $g = [Px]::Grab($x, $y, $gw, $gh); $a = [Px]::Pixels($g); $g.Dispose()
  $on = PiecePt $r; [G]::MoveTo($on[0], $on[1]); Start-Sleep -Milliseconds 600
  $g = [Px]::Grab($x, $y, $gw, $gh); $b = [Px]::Pixels($g); $g.Dispose()
  $n = 0; for ($i = 0; $i -lt $a.Count; $i++) { if ($a[$i] -ne $b[$i]) { $n++ } }
  return @($n, $a.Count)
}
# (The piece with an id in the second sentence: the text before it is plain. The one beside the link has the
# link's plate at its edge while the pointer is on the link.)
$lk = Answer $link[0]; $ak = Answer $wrapped[0]
Check 'a link under the pointer stands on a faint plate; a piece with an id alone keeps its ground' ($lk[0] -gt $lk[1] / 2 -and $ak[0] -eq 0) "the link: $($lk[0]) of $($lk[1]) pixels differ; the piece with an id: $($ak[0]) of $($ak[1])"
$edge = @(Get-Process msedge -ErrorAction SilentlyContinue).Id
$p = PiecePt $link[0]
[G]::Click($p[0], $p[1])
$opened = PfWaitLog "a piece's address opened in the browser" 10
Check 'a click on a piece with an address of a declared host opens it in the browser' ($opened -match 'ok=true') "$opened"
Start-Sleep -Seconds 2
Get-Process msedge -ErrorAction SilentlyContinue | Where-Object { $edge -notcontains $_.Id } | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Seconds 1
Check 'the plugin hears nothing of it (the piece has no id)' ((Ev $script:Pieces) -match 'event: click wrap \| asked=1 wrap=2') (Ev $script:Pieces)
$edge = @(Get-Process msedge -ErrorAction SilentlyContinue).Id
$p = PiecePt $far[0]
[G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 400
[G]::Click($p[0], $p[1])
$refused = PfWaitLog "a piece's address is not opened" 6
Start-Sleep -Seconds 2
$new = @(Get-Process msedge -ErrorAction SilentlyContinue | Where-Object { $edge -notcontains $_.Id }).Count
Check 'an address whose host the plugin does not declare is not opened, and the log says why' ($refused -match 'elsewhere.example.org' -and $new -eq 0) "$refused new=$new"

Case 'text styles'
ParkMouse; Start-Sleep -Seconds 1
$plain = Ink (PieceRects 600)[0]; $italic = Ink (PieceRects 800)[0]; $under = Ink (PieceRects 1000)[0]; $struck = Ink (PieceRects 1200)[0]; $mixed = Ink (PieceRects 1400)[0]
$long = 30 * $K
Check 'the text as it is has no long line of ink' ($plain.run -gt 0 -and $plain.run -lt $long / 2) "run=$($plain.run)"
Check 'italic: the letters lean (other pixels than the plain text, no line)' ((InkDiff $plain $italic) -gt 20 * $K -and $italic.run -lt $long / 2) "diff=$(InkDiff $plain $italic) run=$($italic.run)"
Check 'underline: a line under the text' ($under.run -ge $long -and $under.at -gt 0.68) "run=$($under.run) at=$($under.at)"
Check 'line-through: a line through the middle of the text' ($struck.run -ge $long -and $struck.at -gt 0.3 -and $struck.at -le 0.68) "run=$($struck.run) at=$($struck.at)"
Check 'a piece in a larger size makes its row taller, and a red piece is red with its two lines' ($mixed.h -gt $plain.h * 1.2 -and $mixed.red -gt 30 * $K -and $mixed.run -ge $long / 2) "h=$($mixed.h) plain=$($plain.h) red=$($mixed.red) run=$($mixed.run)"
# The point of the Pointer fence's first row that is dx, dy DIPs from the row's top left, on
# the screen.
function PtrPt($dx, $dy) {
  $w = DumpOf 'Pointer' 5; $r = @(CellRects $w | Where-Object { $_.i -eq 0 }) | Select-Object -First 1
  return @([int]($w.l + [double](DumpVal $w 'content_x') + ($r.l + [double]$dx) * $K), [int]($w.t + [double](DumpVal $w 'content_y') + ($r.t + [double]$dy) * $K))
}

Case 'where a click fell, press and release'
$script:Ptr = PfPluginFence 'Pointer' "60,$([int](20 + 300 * $K + 24)),$([int](420 * $K)),$([int](150 * $K))" 'pointer'
Check 'the test plugin runs and its view shows' (WaitEv $script:Ptr 'event:  \| pointerdown=0 pointerup=0 click=0 contextmenu=0' 15) (Ev $script:Ptr)
ParkMouse; Start-Sleep -Seconds 1
$p = PtrPt 20 6
[G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 400
[G]::Click($p[0], $p[1])
Check 'a click tells the press, the release and the click, each with where it fell from the row''s top left' (WaitEv $script:Ptr 'event: pointerdown row (19|20|21),(5|6|7) --- ; pointerup row (19|20|21),(5|6|7) --- ; click row (19|20|21),(5|6|7) --- \| pointerdown=1 pointerup=1 click=1') (Ev $script:Ptr)
# (Past the double-click time: the second press of a double-click on a row is no press of
# its own.)
Start-Sleep -Milliseconds 800
[G]::KeyDown(0x10); Start-Sleep -Milliseconds 150
[G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 300
[G]::KeyUp(0x10)
Check 'with Shift held the three say so' (WaitEv $script:Ptr 'event: pointerdown row \d+,\d+ -S- ; pointerup row \d+,\d+ -S- ; click row \d+,\d+ -S- \| pointerdown=2 pointerup=2 click=2') (Ev $script:Ptr)
$off = PtrPt 20 70
Start-Sleep -Milliseconds 800
[G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 300
MDown; Start-Sleep -Milliseconds 300
for ($s = 1; $s -le 6; $s++) { [G]::MoveTo($p[0], [int]($p[1] + ($off[1] - $p[1]) * $s / 6)); Start-Sleep -Milliseconds 50 }
MUp; Start-Sleep -Milliseconds 500
Check 'a press that ends off its row: the release is told with where it was, and there is no click' (WaitEv $script:Ptr 'pointerup row (19|20|21),(69|70|71) --- \| pointerdown=3 pointerup=3 click=2') (Ev $script:Ptr)
$views = Count $script:Ptr 'n'
[G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 300
MDown
Start-Sleep -Milliseconds 2300
$more = (Count $script:Ptr 'n') - $views
MUp; Start-Sleep -Milliseconds 500
Check 'two new views between the press and the release: the click arrives' ($more -ge 2 -and (WaitEv $script:Ptr 'click row \d+,\d+ --- \| pointerdown=4 pointerup=4 click=3')) "$(Ev $script:Ptr); views meanwhile: $more"
# A double-click: the second press and its release are told before the double-click, as the
# DOM tells them (down, up, click, down, up, dblclick; a plain row's second click is the
# double-click itself).
Start-Sleep -Milliseconds 800
[G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 90; [G]::Click($p[0], $p[1])
Check 'a double-click: the second press and its release are told before dblclick' (WaitEv $script:Ptr 'event: pointerdown row \d+,\d+ --- ; pointerup row \d+,\d+ --- ; dblclick row \d+,\d+ --- \| pointerdown=6 pointerup=6 click=4 contextmenu=0 dblclick=1') (Ev $script:Ptr)
Start-Sleep -Milliseconds 800

Case 'the right-click event beside the menu'
[G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 300
[G]::RClick($p[0], $p[1])
$menu = WaitWin '#32768' 5
# (PecoFence answers no question while its menu is open: the menu is closed first.)
[G]::Press(0x1B); Start-Sleep -Milliseconds 500
$told = WaitEv $script:Ptr 'contextmenu row \| .* contextmenu=1' 5
Check 'a right-click on the row opens the fence''s menu and tells the plugin which row' ($menu -ne [IntPtr]::Zero -and $told) (Ev $script:Ptr)
[G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 500
[G]::Press(0x5D)
$menu = WaitWin '#32768' 5
[G]::Press(0x1B); Start-Sleep -Milliseconds 500
$told = WaitEv $script:Ptr 'contextmenu=2' 5
Check 'the menu key opens the menu and tells the plugin too' ($menu -ne [IntPtr]::Zero -and $told) (Ev $script:Ptr)
Case 'a choice in a submenu while the plugin shows other menus'
$views = Count $script:Ptr 'n'
[G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 300
[G]::RClick($p[0], $p[1])
$menu = WaitWin '#32768' 5
$more = MenuPick '^More$' $menu
Start-Sleep -Milliseconds 2300
$sub = MenuWin 3
$picked = MenuPick '^Pick$' $sub
Start-Sleep -Milliseconds 800
$chosen = -1; if ((Ev $script:Ptr) -match 'command pick-(\d+) menu row') { $chosen = [int]$Matches[1] }
$now = Count $script:Ptr 'n'
Check 'the entry chosen in the submenu is the one that was shown when the menu opened, two views ago' ($more -eq 'More' -and $picked -eq 'Pick' -and $chosen -ge $views -and $chosen -le $views + 1 -and $now -ge $views + 2) "$(Ev $script:Ptr); n at the opening: $views"
Check 'no errors in the log' (@(PfLogErrors).Count -eq 0) ((PfLogErrors) -join ' | ')

# The middle of the Counter fence's area i (row * 100 + cell), on the screen.
function CntPt($i) {
  $w = DumpOf 'Counter' 5; $r = @(CellRects $w | Where-Object { $_.i -eq $i }) | Select-Object -First 1
  return @([int]($w.l + [double](DumpVal $w 'content_x') + ($r.l + $r.r) / 2 * $K), [int]($w.t + [double](DumpVal $w 'content_y') + ($r.t + $r.b) / 2 * $K))
}
# Two presses 90 ms apart at the middle of area i.
function Twice($i) { $p = CntPt $i; [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 400; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 90; [G]::Click($p[0], $p[1]) }

Case 'quick presses on a plugin without a handler for dblclick'
$script:Cnt = PfPluginFence 'Counter' "$([int](60 + 420 * $K + 24)),20,$([int](300 * $K)),$([int](200 * $K))" 'counter'
Check 'the test plugin runs and its view shows' (WaitEv $script:Cnt 'event: plus=0 todo=0 cell=0 down=0 up=0' 15) (Ev $script:Cnt)
ParkMouse; Start-Sleep -Seconds 1
Twice 0
Check 'two quick presses on a plain row are two clicks, each with its press and its release' (WaitEv $script:Cnt 'event: plus=2 todo=0 cell=0 down=2 up=2') (Ev $script:Cnt)
Start-Sleep -Milliseconds 800
Twice 100
Check 'two quick presses on a to-do turn it over twice' (WaitEv $script:Cnt 'event: plus=2 todo=2 cell=0 down=4 up=4') (Ev $script:Cnt)
Start-Sleep -Milliseconds 800
Twice 200
Check 'two quick presses on a button of a row of cells are two clicks' (WaitEv $script:Cnt 'event: plus=2 todo=2 cell=2 down=6 up=6') (Ev $script:Cnt)
