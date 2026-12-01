# GitHub #283: a fence with 显示标题栏 → 不显示 has no title row while it is open: its plate and its
# icons start at the window's top edge, so two fences stand one gap apart (0.5.3 kept the row's
# place, 36 DIP of nothing above the plate). The row shows where the fence is nothing but its
# row (rolled up), while the title is renamed and under a fence dragged over it to merge.
# The top edge moves the fence (the place of the row did, 0.5.1 to 0.5.3).
# Parts (run.sh --var Part=...): A place and stacking, B rolled / hover / rename, C tabs and
# the other choices, D Liquid Glass, a clock, Peek, a restart, a merge drag. Default: all.
if (-not $Part) { $Part = 'ABCD' }
trap { PfTrap $_; continue }
Add-Type @"
using System; using System.Runtime.InteropServices;
public class Dpi283 { [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h); }
"@
function K283($t) { return ([Dpi283]::GetDpiForWindow([G]::FindWindowW('PecoFence.Fence', $t)) / 96.0) }
# The window of fence $t: rect, where its content and its plate start (px below its top edge).
function D283($t) {
  $d = DumpOf $t
  $cy = -1; $inset = -1; $peek = $false
  if ($d.raw -match ' content_y=(-?\d+)') { $cy = [int]$Matches[1] }
  if ($d.raw -match ' plate_inset=(-?\d+)') { $inset = [int]$Matches[1] }
  if ($d.raw -match ' peeking=(\w+)') { $peek = $Matches[1] -eq 'true' }
  return [pscustomobject]@{ d = $d; cy = $cy; inset = $inset; peeking = $peek; h = $d.b - $d.t; text = "window=$($d.l),$($d.t) $($d.r - $d.l)x$($d.b - $d.t) content_y=$cy plate_inset=$inset rolled=$($d.rolled) peeking=$peek" }
}
# The first point down the fence's middle, 3 to 30 px under its top edge, where a press moves
# it (WM_NCHITTEST answers caption, 2); 0 when there is none.
function Handle283($d) {
  $x = [int](($d.l + $d.r) / 2)
  foreach ($dy in 3, 14, 24) { if ((NcHit $d.hwnd $x ($d.t + $dy)) -eq 2) { return @($x, ($d.t + $dy)) } }
  return $null
}

Case 'setup'
CloseWindows
foreach ($i in 1..4) { Set-Content "$PfDesk\ht-$i.txt" "ht$i" }
$AnimWas = [Anim]::Get(); [Anim]::Set($true)
# Windows drags the whole window while it is dragged (an RDP session shows an outline).
[G]::SystemParametersInfoW(0x25, 1, [NullString]::Value, 3) | Out-Null
PfStart -Script (DumpScript 250 20)
ClearFences | Out-Null
Pf settings set rollUp.hoverPeek false | Out-Null
$wa = [Windows.Forms.Screen]::PrimaryScreen.WorkingArea
$x0 = $wa.Left + [int]($wa.Width * 0.4); $y0 = $wa.Top + 80
function Park283() { [G]::MoveTo($x0 - 220, $y0 + 300); Start-Sleep -Milliseconds 500 }
Pf fence create --title Upper --rect "$x0,$y0,420,200" | Out-Null
Pf fence create --title Lower --rect "$x0,$($y0 + 330),420,240" | Out-Null
Pf fence set Upper autoHeight false | Out-Null
Pf fence set Lower autoHeight false | Out-Null
Pf item move "$PfDesk\ht-1.txt" "$PfDesk\ht-2.txt" --to Lower | Out-Null
Pf item move "$PfDesk\ht-3.txt" --to Upper | Out-Null
Start-Sleep -Milliseconds 800; Park283
$k = K283 'Lower'; $th = [int][math]::Round(36 * $k); $gap = [int][math]::Round(8 * $k)

if ($Part -match 'A') {
  Case 'A: 始终显示, then 不显示'
  $a = D283 'Lower'
  Check 'A with its title row the content starts under it' ($a.cy -eq $th -and $a.inset -eq 0) "$($a.text) title row=$th px"
  Shot '283-A-shown'
  Pf fence set Lower titleOnHover never | Out-Null; Start-Sleep -Milliseconds 900; Park283
  $n = D283 'Lower'
  Check 'A 不显示: the plate and the content start at the top edge of the window' ($n.cy -eq 0 -and $n.inset -eq 0) "$($n.text)"
  Check 'A 不显示: the window keeps its place and size' ($n.d.t -eq $a.d.t -and $n.h -eq $a.h -and $n.d.l -eq $a.d.l) "before $($a.text) | after $($n.text)"
  # The first icon stands where the title row was; a press on it is the icon's.
  $ix = $n.d.l + [int](48 * $k); $iy = $n.d.t + [int](34 * $k)
  Check 'A 不显示: the first icon is at the top of the fence and takes the press' ((NcHit $n.d.hwnd $ix $iy) -eq 1 -and $n.cy -eq 0) "hit at $ix,$iy = $(NcHit $n.d.hwnd $ix $iy) (1 = the fence's content)"
  Shot '283-A-hidden'

  Case 'A: dragged under another fence'
  $hp = Handle283 $n.d
  Check 'A a press near the top edge moves the fence' ($null -ne $hp) "handle=$($hp -join ',') hits: $((3, 14, 24 | ForEach-Object { "+$_=" + (NcHit $n.d.hwnd ([int](($n.d.l + $n.d.r) / 2)) ($n.d.t + $_)) }) -join ' ')"
  if ($hp) {
    $u = Rect ([G]::FindWindowW('PecoFence.Fence', 'Upper'))
    # Dropped 12 px under the upper fence: the gap snaps.
    $dy = ($u.B + 12) - $n.d.t
    DragTo $hp[0] $hp[1] $hp[0] ($hp[1] + $dy) 20
    Start-Sleep -Milliseconds 600; Park283
    $u = Rect ([G]::FindWindowW('PecoFence.Fence', 'Upper'))
    $s = D283 'Lower'
    $apart = ($s.d.t + [math]::Max($s.cy, $s.inset)) - $u.B
    Check 'A the fence snapped under the upper one' ($s.d.t -eq $u.B + $gap -and $s.d.l -eq $u.L) "upper bottom=$($u.B) $($s.text) gap=$gap"
    Check 'A the two plates are one gap apart' ($apart -eq $gap) "from the upper fence's bottom edge to where the lower fence's plate and icons start: $apart px (gap $gap, title row $th)"
    Shot '283-A-stacked'
  }
  # Saved and read again: the same place, still no row.
  $saved = FenceGet 'Lower'
  Check 'A fence get reports titleOnHover never' ("$($saved.titleOnHover)" -eq 'never') "titleOnHover=$($saved.titleOnHover)"
}

if ($Part -match 'B') {
  Case 'B: rolled up it is its title row'
  Pf fence set Lower titleOnHover never | Out-Null; Start-Sleep -Milliseconds 700; Park283
  $o = D283 'Lower'
  Pf fence roll Lower | Out-Null; Start-Sleep -Milliseconds 1000; Park283
  $r = D283 'Lower'
  Check 'B rolled: the window is the title row, where the top of the fence was' ($r.d.rolled -and $r.h -eq $th -and $r.d.t -eq $o.d.t) "$($r.text)"
  $word = OcrText $r.d.l $r.d.t ($r.d.r - $r.d.l) $r.h '283-rolled'
  Check 'B rolled: the row shows the name' ($word -match 'Lower') "ocr='$word'"
  Shot '283-B-rolled'
  Pf fence unroll Lower | Out-Null; Start-Sleep -Milliseconds 1200; Park283
  $b = D283 'Lower'
  Check 'B opened again: the same rect, no title row' (-not $b.d.rolled -and $b.cy -eq 0 -and $b.inset -eq 0 -and $b.d.t -eq $o.d.t -and $b.h -eq $o.h) "before $($o.text) | after $($b.text)"

  Case 'B: a rolled fence opened by the pointer'
  Pf settings set rollUp.hoverPeek true | Out-Null
  Pf fence roll Lower | Out-Null; Start-Sleep -Milliseconds 1000; Park283
  $r = D283 'Lower'
  $mx = [int](($r.d.l + $r.d.r) / 2); $my = $r.d.t + [int]($th / 2)
  Glide ($x0 - 220) ($y0 + 300) $mx $my 12 20
  Start-Sleep -Milliseconds 1800
  $p = D283 'Lower'
  Check 'B hover: the fence opens to its own rect' ($p.peeking -and $p.d.t -eq $o.d.t -and $p.h -eq $o.h) "$($p.text) own rect top=$($o.d.t) h=$($o.h)"
  Check 'B hover: it shows its icons from the top edge, as it does when open' ($p.cy -eq 0 -and $p.inset -eq 0) "$($p.text)"
  Shot '283-B-hover'
  Glide $mx $my ($x0 - 220) ($y0 + 300) 12 20
  Start-Sleep -Milliseconds 1800
  $c = D283 'Lower'
  Check 'B the pointer leaves: rolled up again, its row' ($c.d.rolled -and $c.h -eq $th -and $c.d.t -eq $o.d.t) "$($c.text)"
  Pf settings set rollUp.hoverPeek false | Out-Null
  Pf fence unroll Lower | Out-Null; Start-Sleep -Milliseconds 1200; Park283

  Case 'B: rename from the fence menu'
  $b = D283 'Lower'
  [G]::RClick($b.d.r - [int](30 * $k), $b.d.b - [int](30 * $k)); Start-Sleep -Milliseconds 700
  $picked = MenuPick '^Rename'
  $ed = WaitWin 'PecoFence.Rename' 8
  Check 'B rename: the name box opens' ($ed -ne [IntPtr]::Zero) "picked='$picked' box=$ed"
  if ($ed -ne [IntPtr]::Zero) {
    Start-Sleep -Milliseconds 500
    $e = Rect $ed; $w = D283 'Lower'
    Check 'B rename: the title row is there for the box, the icons under it' ($w.cy -eq $th -and $e.T -ge $w.d.t -and $e.B -le $w.d.t + $th + 2) "box=$($e.T)..$($e.B) $($w.text)"
    Shot '283-B-rename'
    [G]::Type('Renamed'); Start-Sleep -Milliseconds 200; [G]::Press(0x0D); Start-Sleep -Milliseconds 900; Park283
    $w = D283 'Renamed'
    Check 'B rename done: the new name is kept and the row is gone again' ($null -ne $w.d -and $w.cy -eq 0 -and $w.d.t -eq $b.d.t -and $w.h -eq $b.h) "$($w.text)"
    Pf fence rename Renamed Lower | Out-Null; Start-Sleep -Milliseconds 600
  }
}

if ($Part -match 'C') {
  Case 'C: the other choices keep the row'
  Pf fence set Lower titleOnHover hover | Out-Null; Start-Sleep -Milliseconds 900; Park283
  $h = D283 'Lower'
  Check 'C 鼠标悬停时显示: the row keeps its place, folded away' ($h.cy -eq $th -and $h.inset -eq $th) "$($h.text)"
  Pf fence set Lower titleOnHover always | Out-Null; Start-Sleep -Milliseconds 900; Park283
  $s = D283 'Lower'
  Check 'C 始终显示: the row is back' ($s.cy -eq $th -and $s.inset -eq 0) "$($s.text)"

  Case 'C: tabs along the top keep their row with 不显示'
  Pf fence create --title TabA --rect "$($wa.Left + 60),$($wa.Top + 80),360,220" | Out-Null
  Pf fence create --title TabB --rect "$($wa.Left + 60),$($wa.Top + 340),300,200" | Out-Null
  Pf fence merge TabB --into TabA | Out-Null; Start-Sleep -Milliseconds 700
  Pf fence set TabA autoHeight false | Out-Null
  Pf fence set TabA titleOnHover never | Out-Null; Start-Sleep -Milliseconds 900; Park283
  $t = D283 'TabA'
  Check 'C a tab strip along the top: the row keeps its place (the tabs are in it)' ($t.cy -eq $th) "$($t.text)"

  Case 'C: auto height fits the icons without the row'
  Pf fence create --title Auto --rect "$($wa.Left + 60),$($wa.Top + 600),360,200" | Out-Null
  Pf item move "$PfDesk\ht-4.txt" --to Auto | Out-Null
  Pf fence set Auto autoHeight true | Out-Null; Start-Sleep -Milliseconds 1200; Park283
  $a1 = D283 'Auto'
  Pf fence set Auto titleOnHover never | Out-Null; Start-Sleep -Milliseconds 1200; Park283
  $a2 = D283 'Auto'
  Check 'C auto height: the fence is one title row shorter, the top edge stays' ($a2.h -eq $a1.h - $th -and $a2.d.t -eq $a1.d.t -and $a2.cy -eq 0) "shown $($a1.text) | hidden $($a2.text)"
}

if ($Part -match 'D') {
  Case 'D: Liquid Glass'
  Pf fence set Lower titleOnHover never | Out-Null
  Pf settings set themeStyle liquidGlass | Out-Null; Start-Sleep -Milliseconds 1200; Park283
  $g = D283 'Lower'
  Check 'D Liquid Glass: the plate and the content start at the top edge' ($g.cy -eq 0 -and $g.inset -eq 0) "$($g.text)"
  Shot '283-D-glass'
  Pf settings set themeStyle fluent | Out-Null; Start-Sleep -Milliseconds 1200; Park283

  Case 'D: a clock without its title row'
  Pf fence create --tool clock --title Clock --rect "$($wa.Left + 60),$($wa.Top + 80),260,150" | Out-Null; Start-Sleep -Seconds 2
  Pf fence set Clock titleOnHover never | Out-Null; Start-Sleep -Milliseconds 900; Park283
  $c = D283 'Clock'
  $cx = [int](($c.d.l + $c.d.r) / 2)
  Check 'D clock: its face starts at the top edge, a press under the edge is the face''s' ($c.cy -eq 0 -and (NcHit $c.d.hwnd $cx ($c.d.t + [int](20 * $k))) -eq 1 -and (NcHit $c.d.hwnd $cx ($c.d.t + 2)) -eq 2) "$($c.text) hit +20=$(NcHit $c.d.hwnd $cx ($c.d.t + [int](20 * $k))) +2=$(NcHit $c.d.hwnd $cx ($c.d.t + 2))"
  Shot '283-D-clock'

  Case 'D: Peek (the fences float above the windows)'
  $l = D283 'Lower'
  PeekKey; Start-Sleep -Milliseconds 1200
  [G]::MoveTo([int](($l.d.l + $l.d.r) / 2), $l.d.t + [int](60 * $k)); Start-Sleep -Milliseconds 900
  $p = D283 'Lower'
  Check 'D Peek: the pointer over the fence brings no title row' ($p.cy -eq 0 -and $p.inset -eq 0 -and $p.h -eq $l.h) "$($p.text)"
  Shot '283-D-peek'
  PeekKey; Start-Sleep -Milliseconds 1200; Park283

  Case 'D: after a restart'
  $before = D283 'Lower'
  PfStart -Script (DumpScript 250 20)
  Start-Sleep -Seconds 3; Park283
  $after = D283 'Lower'
  Check 'D restart: the same place, still no title row' ($after.cy -eq 0 -and $after.inset -eq 0 -and $after.d.t -eq $before.d.t -and $after.h -eq $before.h -and $after.d.l -eq $before.d.l) "before $($before.text) | after $($after.text)"

  Case 'D: a fence dragged onto its top strip joins it as a tab'
  Pf fence create --title Mover --rect "$($x0 + 480),$($y0),300,200" | Out-Null; Start-Sleep -Milliseconds 900; Park283
  $m = D283 'Mover'; $l = D283 'Lower'
  $sx = $m.d.l + [int](120 * $k); $sy = $m.d.t + [int](14 * $k)
  $tx = $l.d.l + [int](200 * $k); $ty = $l.d.t + [int](16 * $k)
  [G]::MoveTo($sx, $sy); Start-Sleep -Milliseconds 200; MDown; Start-Sleep -Milliseconds 200
  Glide $sx $sy $tx $ty 20 30
  Start-Sleep -Milliseconds 800
  $held = D283 'Lower'
  Check 'D merge: while the fence is held over the top strip the title row is out as the place to drop' ($held.cy -eq $th) "$($held.text)"
  Shot '283-D-merge-held'
  MUp; Start-Sleep -Milliseconds 1200; Park283
  $j = D283 'Lower'
  Check 'D merge: dropped there it is a tab of the fence, whose tabs are in the title row' ($j.d.ntabs -eq 2 -and $j.cy -eq $th) "tabs=$($j.d.ntabs) $($j.text)"
}

Case 'end'
[Anim]::Set($AnimWas)
