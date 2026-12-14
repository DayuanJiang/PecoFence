# 插件的轻量层: rows side by side (a row's beside, PecoFence 0.5.7), with the test plugin of
# assets/plugin-beside (besidedemo). Two text boxes in one line: one top, equal widths, the row
# after them under the taller one; the edit box opens over the box that was clicked, in its
# column, and the plugin gets what was typed; a line of three (buttons, a clickable row, a
# blurred row): a click reaches the plugin with the right id; the same fence made narrow stacks
# the rows as a PecoFence before 0.5.7 does, and wide again puts them side by side; a line in
# the scrolling rows scrolls as one. Pictures of the wide and the narrow fence.
#   run.sh --bin target/wintest-bin-debug scripts/wintest/tests/plugin-beside.ps1
$Assets = 'C:\pf\kit\assets\plugin-beside'

function CellRects($w, $field = 'script_cells') {
  $v = DumpVal $w $field
  if (-not $v -or $v -eq '-') { return @() }
  return @($v -split ';' | ForEach-Object {
    $pair = $_ -split ':'; $n = $pair[1] -split ','
    [pscustomobject]@{ i = [int]$pair[0]; l = [double]$n[0]; t = [double]$n[1]; r = [double]$n[2]; b = [double]$n[3] }
  })
}
# Row row, cell cell of the fence titled title as drawn now (content DIPs).
function Hit($title, $row, $cell = 0) {
  $w = DumpOf $title 5
  return @(CellRects $w | Where-Object { $_.i -eq $row * 100 + $cell }) | Select-Object -First 1
}
# The display scale of a dumped window: its title row is 36 DIPs tall.
function Dpi($w) { return [double](DumpVal $w 'content_y') / 36.0 }
function ContentPt($w, $x, $y) {
  $sc = Dpi $w
  return @([int]($w.l + [double](DumpVal $w 'content_x') + $x * $sc), [int]($w.t + [double](DumpVal $w 'content_y') + $y * $sc))
}
function HitPt($title, $row, $cell = 0) {
  $w = DumpOf $title 5
  $r = @(CellRects $w | Where-Object { $_.i -eq $row * 100 + $cell }) | Select-Object -First 1
  if (-not $r) { Log "no hit $row/$cell in $(DumpVal $w 'script_cells')"; return $null }
  return ContentPt $w (($r.l + $r.r) / 2) (($r.t + $r.b) / 2)
}
function ClickHit($title, $row, $cell = 0) {
  $p = HitPt $title $row $cell
  if (-not $p) { return $false }
  [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 700
  return $true
}
function WaitOut([string]$fid, $pattern, $sec = 8) {
  for ($k = 0; $k -lt $sec * 4; $k++) { if ((FenceOut $fid) -match $pattern) { return $true }; Start-Sleep -Milliseconds 250 }
  return $false
}
function Ev([string]$fid) { return @((FenceOut $fid) -split "`n" | Where-Object { $_ -like 'event:*' })[0] }
# The screen rectangle (px) of row row of the fence titled title, from its drawn area.
function HitScreen($title, $row) {
  $w = DumpOf $title 5; $r = @(CellRects $w | Where-Object { $_.i -eq $row * 100 }) | Select-Object -First 1
  if (-not $r) { return $null }
  $a = ContentPt $w $r.l $r.t; $b = ContentPt $w $r.r $r.b
  return [pscustomobject]@{ L = $a[0]; T = $a[1]; R = $b[0]; B = $b[1] }
}
function Near($a, $b, $by = 1.0) { return [math]::Abs($a - $b) -le $by }
function Places($title, [int[]]$rows) { return (@($rows | ForEach-Object { $h = Hit $title $_; if ($h) { "$_=$($h.l),$($h.t),$($h.r),$($h.b)" } else { "$_=none" } }) -join ' ') }
function FenceShot([string]$fid, [string]$name) { $r = (FenceGet $fid).windowRect; ParkMouse; Start-Sleep -Milliseconds 500; (Crop $name ($r.x - 8) ($r.y - 8) ($r.w + 16) ($r.h + 16)).Dispose() }

Case 'setup'
CloseWindows
$script:Config = "$PfApp\config"
PfPlacePlugin "$Assets\besidedemo" 'besidedemo'
PfStart -Lang en -Script (DumpScript 400 30 3000)
Pf settings set tools.enabled true | Out-Null
Pf settings set theme light | Out-Null
ClearFences | Out-Null
$script:B = PfPluginFence 'Beside' '60,20,520,520' 'besidedemo'
$ok = WaitOut $script:B 'event: -' 15
# Fences sized for the scale: 520 x 520 px at 100 %.
$k = Dpi (DumpOf 'Beside' 8); if (-not $k) { $k = 1.0 }
$fw = [int](520 * $k); $fh = [int][math]::Min(520 * $k, 820)
if ($k -ne 1.0) { Pf fence move $script:B --rect "60,20,$fw,$fh" | Out-Null; Start-Sleep -Seconds 2 }
Check 'the plugin fence shows the plugin''s view' $ok "scale=$k $(Ev $script:B)"

Case 'two text boxes in one line'
$l = Hit 'Beside' 1; $r = Hit 'Beside' 2; $u = Hit 'Beside' 3
Check 'both boxes are drawn, the right one right of the left one' ($l -and $r -and $r.l -gt $l.r) (Places 'Beside' 1, 2, 3)
Check 'they start at one top' (Near $l.t $r.t 0.1) "left top $($l.t), right top $($r.t)"
Check 'they are equally wide, 12 DIPs apart' ((Near ($l.r - $l.l) ($r.r - $r.l) 0.1) -and (Near ($r.l - $l.r) 12 0.6)) "left $($l.r - $l.l), right $($r.r - $r.l), gap $($r.l - $l.r)"
# A row alone has its plate 6 DIPs past the text's edges on both sides.
Check 'together they take the width a row alone takes' ((Near $l.l ($u.l + 6) 0.6) -and (Near $r.r ($u.r - 6) 1.1)) "boxes $($l.l) to $($r.r), the row under them $($u.l) to $($u.r)"
Check 'the right box (5 lines) is taller than the left one (3 lines)' ($r.b - $r.t -gt $l.b - $l.t + 20) "left $($l.b - $l.t), right $($r.b - $r.t)"
Check 'the row after the line starts under the taller box, across the fence' ($u.t -ge $r.b -and $u.t -lt $r.b + 12 -and $u.r - $u.l -gt 2 * ($l.r - $l.l)) "row top $($u.t), right box bottom $($r.b), left box bottom $($l.b)"

Case 'the edit box opens over the box that was clicked, and the plugin gets the text'
$want = HitScreen 'Beside' 2; $leftBox = HitScreen 'Beside' 1
ClickHit 'Beside' 2 | Out-Null
$box = WaitWin 'PecoFence.Rename' 5
$e = if ($box -ne [IntPtr]::Zero) { Rect $box } else { $null }
Check 'a click on the right box opens its editor' ($box -ne [IntPtr]::Zero) "box=$box"
Check 'the editor lies over the right box: its place and its size' ($e -and (Near $e.L $want.L 4) -and (Near $e.R $want.R 4) -and (Near $e.T $want.T 4) -and (Near $e.B $want.B 4) -and $e.L -gt $leftBox.R) "editor $($e.L),$($e.T),$($e.R),$($e.B); box $($want.L),$($want.T),$($want.R),$($want.B); left box ends at $($leftBox.R)"
Shot 'editor-right'
[G]::Type('hello right'); Start-Sleep -Milliseconds 300
Chord 0x11 0x0D; Start-Sleep -Milliseconds 800
Check 'Ctrl+Enter: the plugin gets change and submit with the right box''s id and text' ((WaitOut $script:B 'event: submit right') -and (FenceOut $script:B) -match 'right=hello right') (Ev $script:B)
ClickHit 'Beside' 1 | Out-Null
$box = WaitWin 'PecoFence.Rename' 5
$e = if ($box -ne [IntPtr]::Zero) { Rect $box } else { $null }
Check 'the left box''s editor lies over the left box' ($e -and (Near $e.L $leftBox.L 4) -and (Near $e.R $leftBox.R 4) -and $e.R -lt $want.L) "editor $($e.L),$($e.T),$($e.R),$($e.B); box $($leftBox.L),$($leftBox.T),$($leftBox.R),$($leftBox.B)"
[G]::Type('hello left'); Start-Sleep -Milliseconds 300
[G]::Press(0x1B); Start-Sleep -Milliseconds 800
Check 'Esc ends it: the plugin gets the left box''s text, the right one keeps its own' ((WaitOut $script:B 'event: change left') -and (FenceOut $script:B) -match 'left=hello left right=hello right') (Ev $script:B)
$l2 = Hit 'Beside' 1; $r2 = Hit 'Beside' 2
Check 'the boxes stand where they stood' ((Near $l2.l $l.l 0.1) -and (Near $r2.l $r.l 0.1) -and (Near $r2.b $r.b 0.1)) (Places 'Beside' 1, 2)

Case 'a line of three: two buttons, a clickable row, a blurred row'
$b1 = Hit 'Beside' 4 0; $b2 = Hit 'Beside' 4 1; $mid = Hit 'Beside' 5; $sec = Hit 'Beside' 6
Check 'all four are drawn from left to right' ($b1 -and $b2 -and $mid -and $sec -and $b1.l -lt $b2.l -and $b2.r -le $mid.l + 6 -and $mid.r -le $sec.l + 12) "b1 $($b1.l)-$($b1.r) b2 $($b2.l)-$($b2.r) mid $($mid.l)-$($mid.r) secret $($sec.l)-$($sec.r)"
Check 'in one line, under the row before them' ((Near $mid.t $sec.t 0.1) -and [math]::Abs($b1.t - $mid.t) -lt 8 -and $mid.t -gt $u.t) "tops: b1 $($b1.t) mid $($mid.t) secret $($sec.t); the row before $($u.t)"
ClickHit 'Beside' 4 1 | Out-Null
Check 'a click on the second button reaches the plugin as b2' (WaitOut $script:B 'event: click b2') (Ev $script:B)
ClickHit 'Beside' 5 | Out-Null
Check 'a click on the row in the middle column reaches it as mid' (WaitOut $script:B 'event: click mid') (Ev $script:B)
ClickHit 'Beside' 3 | Out-Null
Check 'a click on the row under the boxes reaches it as under' (WaitOut $script:B 'event: click under') (Ev $script:B)
ParkMouse
FenceShot $script:B 'beside-wide'

Case 'a line in the rows that scroll'
$pa = Hit 'Beside' 8; $pb = Hit 'Beside' 9
# The plates of two clickable rows meet between the columns.
Check 'the first row that scrolls and the row beside it stand in one line' ($pa -and $pb -and (Near $pa.t $pb.t 0.1) -and $pb.l -ge $pa.r - 0.6 -and $pb.l -gt $pa.l + 100) (Places 'Beside' 8, 9)
$w = DumpOf 'Beside' 5; $before = [double](DumpVal $w 'scroll')
$p = HitPt 'Beside' 10
Wheel $p[0] $p[1] -1; Start-Sleep -Seconds 1; ParkMouse
$w2 = DumpOf 'Beside' 5; $after = [double](DumpVal $w2 'scroll')
$pa2 = Hit 'Beside' 8; $pb2 = Hit 'Beside' 9
Check 'the wheel scrolls the rows under the pinned ones' ($after -gt $before) "scroll $before -> $after"
Check 'the two rows of the line moved together (or left together)' ((-not $pa2 -and -not $pb2) -or ($pa2 -and $pb2 -and (Near $pa2.t $pb2.t 0.1) -and (Near $pa2.b $pb2.b 0.1))) (Places 'Beside' 8, 9)
Check 'the boxes above the pane stayed' (Near (Hit 'Beside' 2).t $r.t 0.1) (Places 'Beside' 1, 2)
Wheel $p[0] $p[1] 3; Start-Sleep -Seconds 1; ParkMouse

Case 'a narrow fence stacks the rows, a wide one puts them side by side again'
Pf fence move $script:B --rect "60,20,$([int](250 * $k)),$fh" | Out-Null; Start-Sleep -Seconds 2
$nl = Hit 'Beside' 1; $nr = Hit 'Beside' 2; $nu = Hit 'Beside' 3
Check 'the right box stands under the left one' ($nl -and $nr -and $nr.t -ge $nl.b -and (Near $nr.l $nl.l 0.1)) (Places 'Beside' 1, 2, 3)
Check 'each box is as wide as a row alone' ((Near ($nr.r - $nr.l) ($nl.r - $nl.l) 0.1) -and (Near $nl.l ($nu.l + 6) 0.6) -and (Near $nl.r ($nu.r - 6) 1.1)) "left $($nl.l)-$($nl.r) right $($nr.l)-$($nr.r) the row after $($nu.l)-$($nu.r)"
$nm = Hit 'Beside' 5; $nb = Hit 'Beside' 4 0
Check 'the line of three is stacked too' ($nm -and $nb -and $nm.t -ge $nb.b - 1) "button $($nb.t)-$($nb.b), the row after it $($nm.t)"
$want = HitScreen 'Beside' 2
ClickHit 'Beside' 2 | Out-Null
$box = WaitWin 'PecoFence.Rename' 5
$e = if ($box -ne [IntPtr]::Zero) { Rect $box } else { $null }
Check 'the editor of the stacked box lies over it' ($e -and (Near $e.L $want.L 4) -and (Near $e.R $want.R 4) -and (Near $e.T $want.T 4)) "editor $($e.L),$($e.T),$($e.R),$($e.B); box $($want.L),$($want.T),$($want.R),$($want.B)"
[G]::Press(0x1B); Start-Sleep -Milliseconds 800
FenceShot $script:B 'beside-narrow'
Pf fence move $script:B --rect "60,20,$fw,$fh" | Out-Null; Start-Sleep -Seconds 2
$l3 = Hit 'Beside' 1; $r3 = Hit 'Beside' 2
Check 'wide again: side by side at the places of before' ($l3 -and $r3 -and (Near $l3.t $r3.t 0.1) -and (Near $r3.l $r.l 0.1) -and (Near $r3.r $r.r 0.1)) (Places 'Beside' 1, 2)
Check 'no errors in the log' (@(PfLogErrors).Count -eq 0) ((PfLogErrors) -join ' | ')
