# The title bar of a fence with 向上展开 stays at the bottom (the owner's decision of 2026-12-21; feedback
# #286, #297). Up to 0.5.6 a fence that opened upward drew its title row at the top of the open fence: the
# title, the tabs and the fold arrow left the pointer that had opened it. The row now stands along the bottom
# edge of a fence that opened upward, rolled up, opening, open and rolling back, and the content above it.
# What the steps do: a rolled fence on the taskbar is opened by the pointer and rolls back when it leaves
# (frames of both: the title is in its row in every one and nowhere above it); a click on its arrow and a
# second one without moving; a double click and a drag on the row at the bottom; a fence without room above
# opens downward with its row at the top; the switch on an open fence moves the row at once, both ways, and
# is kept over a restart; 悬停显示 folds the row away at the bottom; a tab in the row at the bottom is
# clicked and one is dragged out by the pointer; a fence that fits its content grows upward; and the same opening with the
# pictures of its first steps left out (PECOFENCE_HOLD_STEPS): the title stays in its row meanwhile.
# On 0.5.6 the checks marked (new) fail.
#   --var Scale=150   at 150 %, run by tests/free-placement.sh --part A --steps title-bottom.ps1
#                     (the session is 2400x1350 then; every place and length of the steps times 1.5)
trap { PfTrap $_; continue }
Add-Type -ReferencedAssemblies System.Drawing @'
using System; using System.Drawing; using System.Drawing.Imaging; using System.Runtime.InteropServices;
public static class TbPx {
  static int Lum(int c) { return (((c >> 16) & 255) * 299 + ((c >> 8) & 255) * 587 + (c & 255) * 114) / 1000; }
  // The longest run of consecutive rows in y0..y1 in which a pixel of the columns x0..x1 departs from the
  // row's median brightness by thr or more. Text makes a run as tall as its letters; the 1 px line of light
  // along a plate's top edge makes a run of 1.
  public static int InkRows(Bitmap b, int x0, int x1, int y0, int y1, int thr) {
    int w = b.Width, h = b.Height, best = 0, run = 0;
    var d = b.LockBits(new Rectangle(0, 0, w, h), ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
    var px = new int[w * h]; Marshal.Copy(d.Scan0, px, 0, px.Length); b.UnlockBits(d);
    var row = new int[w]; var s = new int[w];
    for (int y = Math.Max(0, y0); y <= Math.Min(h - 1, y1); y++) {
      for (int x = 0; x < w; x++) row[x] = Lum(px[y * w + x]);
      Array.Copy(row, s, w); Array.Sort(s); int med = s[w / 2]; bool ink = false;
      for (int x = Math.Max(0, x0); x <= Math.Min(w - 1, x1); x++) if (Math.Abs(row[x] - med) >= thr) { ink = true; break; }
      if (ink) { run++; if (run > best) best = run; } else run = 0;
    }
    return best;
  }
}
'@
if (-not $Scale) { $Scale = 100 }
$Q = [int]$Scale / 100
function S($v) { return [int]($v * $Q) }
if ($Scale -ne 100) {
  Case "the desktop at $Scale %"
  Set-Content C:\pf\resize-want.txt "$(S 1600)x$(S 900)@$Scale" -Encoding ASCII
  for ($k = 0; $k -lt 150 -and (Test-Path C:\pf\resize-want.txt); $k++) { Start-Sleep -Seconds 1 }
  Start-Sleep -Seconds 6
}

Case 'setup'
CloseWindows
$AnimWas = [Anim]::Get(); [Anim]::Set($true)
GreyWallpaper
PfStart -Script (DumpScript 250 25)
# 普通: the steps look at a fence on its way, and it is there for twice as long as with 快, the default.
#   --var Speed=fast  at the default speed
Pf settings set rollUp.rollSpeed $(if ($Speed) { $Speed } else { 'normal' }) | Out-Null
# A light plate can be told from the grey wallpaper; that of Windows' dark mode (125 on 128) cannot.
Pf settings set theme light | Out-Null
Pf settings set featureTips false | Out-Null
ClearFences | Out-Null
$wa = [Windows.Forms.Screen]::PrimaryScreen.WorkingArea
$X = $wa.Left + (S 420); $W = S 360; $H = S 260
function Away() { [G]::MoveTo($wa.Left + (S 1300), $wa.Top + (S 120)); Start-Sleep -Milliseconds 900 }
function Txt($d) { if (-not $d) { return 'none' }; return "$($d.l),$($d.t)..$($d.b)$(if ($d.rolled) { ' rolled' }) below=$(DumpVal $d 'title_below') row_top=$(DumpVal $d 'row_top')" }
function Same($d, $e) { return ($d -and $e -and $d.t -eq $e.t -and $d.b -eq $e.b -and $d.l -eq $e.l -and $d.rolled -eq $e.rolled) }
function Near($v, $w, $by = 1) { return ([math]::Abs($v - $w) -le $by) }
function Below($d) { return ((DumpVal $d 'title_below') -eq 'true') }
function RowTop($d) { return [int](DumpVal $d 'row_top') }
# The ink of the title's text (the columns it starts in) in the first lines of the window and in its last
# ones: @(top, bottom). Text reads 60 and more, a bare plate under 20.
function Ink2($d) {
  $wh = $d.b - $d.t
  $bmp = [Px]::Grab($d.l, $d.t, $d.r - $d.l, $wh)
  $top = [Px]::MaxInk($bmp, (S 10), (S 80), (S 8), $Th - (S 8))
  $bot = [Px]::MaxInk($bmp, (S 10), (S 80), $wh - $Th + (S 8), $wh - (S 8))
  $bmp.Dispose()
  return @($top, $bot)
}
function InkTxt($i) { return "ink in the first lines $($i[0]), in the last lines $($i[1])" }
# The frames of the last burst over the rect the open fence takes: how many, the fewest rows of text the
# title's columns show in the row at the bottom, and the most they show anywhere above that row (rows that
# follow one another, [TbPx]::InkRows: the title's letters are 7 rows and more, the line of light along the
# plate's top edge is 1).
function Track() {
  $low = 1000; $high = 0
  foreach ($f in [Px]::Frames) {
    $fh = $f.Height
    $in = [TbPx]::InkRows($f, (S 10), (S 80), $fh - $Th + (S 6), $fh - (S 6), 40)
    $out = [TbPx]::InkRows($f, (S 10), (S 80), 0, $fh - $Th - (S 2), 40)
    if ($in -lt $low) { $low = $in }; if ($out -gt $high) { $high = $out }
  }
  return [pscustomobject]@{ n = [Px]::Frames.Count; low = $low; high = $high }
}
function TrackOk($k) { return ($k.n -ge 12 -and $k.low -ge (S 5) -and $k.high -le 3) }
function TrackTxt($k) { return "$($k.n) frames; rows of text in the row at the bottom, at least $($k.low); rows of text above it, at most $($k.high)" }
# A fence with 向上展开, made open, rolled, and placed while rolled: its title row rests with its bottom
# edge at $rowBottom.
function MakeUp([string]$t, [int]$x, [int]$rowBottom) {
  Pf fence create --title $t --rect "$($wa.Left + (S 900)),$($wa.Top + (S 60)),$W,$H" | Out-Null
  Pf fence set $t autoHeight false | Out-Null
  Pf fence set $t expandUpward true | Out-Null
  Pf fence roll $t | Out-Null; Start-Sleep -Milliseconds 900
  Pf fence move $t --x $x --y ($rowBottom - $H) | Out-Null; Start-Sleep -Milliseconds 900
  return (DumpOf $t)
}
# The pointer comes onto the rolled fence's row (beside its title) and stays; the frames of the next 1.6 s
# over the rect the fence opens into.
function OpenByPointer($d) {
  $y = [int](($d.t + $d.b) / 2)
  [G]::MoveTo($d.l + (S 250), $y); Start-Sleep -Milliseconds 120; [G]::MoveTo($d.l + (S 252), $y)
  [Px]::Burst($d.l, $d.b - $H, $W, $H, 1600, 0)
}
Away
$r0 = MakeUp 'Shelf' $X $wa.Bottom
Away
$r0 = DumpOf 'Shelf'
$Th = $r0.b - $r0.t
Log "work area $($wa.Left),$($wa.Top),$($wa.Right),$($wa.Bottom); title row $Th px; Shelf $(Txt $r0)"
Check 'a rolled fence with 向上展开 rests on the taskbar: its title row is all of it' ($r0.rolled -and $r0.b -eq $wa.Bottom -and (RowTop $r0) -eq 0) (Txt $r0)

Case 'opened by the pointer, and rolled back when it leaves'
OpenByPointer $r0
$k = Track
[Px]::Strip("$PfShots\tb-opening-frames.png", 3)
$o = DumpOf 'Shelf'
Check 'it opens upward in full and keeps its bottom edge on the taskbar' (-not $o.rolled -and $o.b -eq $wa.Bottom -and (Near ($o.b - $o.t) $H 2)) (Txt $o)
Check '(new) open, its title row is at its bottom edge' ((Below $o) -and (RowTop $o) -eq ($o.b - $o.t - $Th)) (Txt $o)
Check '(new) in every frame of the opening the title is in its row on the taskbar and nowhere above it' (TrackOk $k) (TrackTxt $k)
$i = Ink2 $o
Check '(new) open, the title is drawn in the last lines of the fence' ($i[1] -ge 40 -and $i[0] -lt 30) (InkTxt $i)
$hb = NcHit $o.hwnd ($o.l + (S 180)) ($o.b - [int]($Th / 2)); $ht = NcHit $o.hwnd ($o.l + (S 180)) ($o.t + [int]($Th / 2))
Check '(new) the row at the bottom is the title (it moves the fence), the first lines are content' ($hb -eq 2 -and $ht -eq 1) "hit test in the last lines $hb, in the first lines $ht (2 title, 1 content)"
$he = NcHit $o.hwnd ($o.l + (S 180)) ($o.t + 1); $hl = NcHit $o.hwnd ($o.l + (S 180)) ($o.b - 1)
Check 'the top and bottom edges size the fence' ($he -eq 12 -and $hl -eq 15) "top edge $he (12), bottom edge $hl (15)"
Shot 'tb-open'
[G]::MoveTo($wa.Left + (S 1300), $wa.Top + (S 120))
[Px]::Burst($r0.l, $r0.b - $H, $W, $H, 1600, 0)
$k = Track
[Px]::Strip("$PfShots\tb-rollback-frames.png", 3)
Check 'the pointer gone, it is rolled up where it rested' (Same (DumpOf 'Shelf') $r0) (Txt (DumpOf 'Shelf'))
Check '(new) in every frame of the roll-up the title is in its row on the taskbar and nowhere above it' (TrackOk $k) (TrackTxt $k)

Case 'a click on the arrow, and a second one without moving'
$ax = $r0.r - (S 14); $ay = [int](($r0.t + $r0.b) / 2)
[G]::Click($ax, $ay); Start-Sleep -Milliseconds 1300
$o = DumpOf 'Shelf'
Check 'a click on the arrow of the rolled fence opens it upward, and it stays open' (-not $o.rolled -and $o.b -eq $wa.Bottom -and (Near ($o.b - $o.t) $H 2)) (Txt $o)
[G]::Click($ax, $ay); Start-Sleep -Milliseconds 1300
Check 'a second click at the same place rolls it up, onto the same row' (Same (DumpOf 'Shelf') $r0) (Txt (DumpOf 'Shelf'))

Case 'a double click and a drag on the row at the bottom'
Away
Pf fence unroll Shelf | Out-Null; Start-Sleep -Milliseconds 1300
$o = DumpOf 'Shelf'; $ry = $o.b - [int]($Th / 2)
[G]::MoveTo($o.l + (S 180), $ry); Start-Sleep -Milliseconds 200; [G]::MoveTo($o.l + (S 182), $ry); Start-Sleep -Milliseconds 800
$ww = $o.r - $o.l; $wh2 = $o.b - $o.t
$bmp = [Px]::Grab($o.l, $o.t, $ww, $wh2)
$arrow = [Px]::MaxInk($bmp, $ww - (S 30), $ww - (S 8), $wh2 - $Th + (S 8), $wh2 - (S 8)); $bmp.Dispose()
Check '(new) with the pointer on the row at the bottom of the open fence, the fold arrow shows at its right end' ($arrow -ge 40) "ink where the arrow is: $arrow"
DblClick ($o.l + (S 180)) $ry; Start-Sleep -Milliseconds 1300
Check '(new) a double click on the row at the bottom rolls the fence up, onto the same row' (Same (DumpOf 'Shelf') $r0) (Txt (DumpOf 'Shelf'))
Away
Pf fence unroll Shelf | Out-Null; Start-Sleep -Milliseconds 1300
$o = DumpOf 'Shelf'; $ry = $o.b - [int]($Th / 2)
DragTo ($o.l + (S 180)) $ry ($o.l + (S 180) - (S 200)) ($ry - (S 140)); Start-Sleep -Milliseconds 1000
$m = DumpOf 'Shelf'
Check '(new) dragged by the row at the bottom, the open fence goes with the pointer' ($m -and -not $m.rolled -and (Below $m) -and (Near ($m.l - $o.l) (-(S 200)) (S 16)) -and (Near ($m.b - $o.b) (-(S 140)) (S 16))) "from $(Txt $o) to $(Txt $m)"
Shot 'tb-dragged'
Pf fence roll Shelf | Out-Null; Start-Sleep -Milliseconds 1300
$s1 = DumpOf 'Shelf'
Check 'rolled up after the drag, its row is at the bottom of where it stood' ($s1.rolled -and $s1.b -eq $m.b) (Txt $s1)

Case 'no room above: it opens downward with its row at the top'
$X2 = $wa.Left + (S 40)
Pf fence create --title Top --rect "$X2,$($wa.Top + (S 20)),$W,$H" | Out-Null
Pf fence set Top autoHeight false | Out-Null
Pf fence roll Top | Out-Null; Start-Sleep -Milliseconds 1000
Pf fence set Top expandUpward true | Out-Null
Away
$t0 = DumpOf 'Top'
Pf fence unroll Top | Out-Null; Start-Sleep -Milliseconds 1300
$t = DumpOf 'Top'; $i = Ink2 $t
Check 'it opens downward from its row' (-not $t.rolled -and $t.t -eq $t0.t -and (Near ($t.b - $t.t) $H 2)) "rolled $(Txt $t0); open $(Txt $t)"
Check 'its title row is at the top, as before' (-not (Below $t) -and (RowTop $t) -eq 0 -and $i[0] -ge 40 -and $i[1] -lt 30) "$(Txt $t); $(InkTxt $i)"

Case 'the switch on an open fence'
$X3 = $wa.Left + (S 1100); $Y3 = $wa.Top + (S 420)
Pf fence create --title Open --rect "$X3,$Y3,$W,$H" | Out-Null
Pf fence set Open autoHeight false | Out-Null; Start-Sleep -Milliseconds 900
Away
$p0 = DumpOf 'Open'; $i = Ink2 $p0
Check 'a fence without the option has its title row at the top' (-not (Below $p0) -and $i[0] -ge 40 -and $i[1] -lt 30) "$(Txt $p0); $(InkTxt $i)"
Pf fence set Open expandUpward true | Out-Null; Start-Sleep -Milliseconds 700
$p = DumpOf 'Open'; $i = Ink2 $p; $g = FenceGet 'Open'
Check '(new) switched on, the open fence keeps its rect and its title row is at the bottom at once' ((Same $p $p0) -and (Below $p) -and $i[1] -ge 40 -and $i[0] -lt 30) "$(Txt $p); $(InkTxt $i)"
Check '(new) it is saved open, with the bottom edge as the one that stays' ($g.rolledUp -eq $false -and $g.bottomAnchored -eq $true -and $g.windowRect.y -eq $p0.t -and $g.windowRect.h -eq ($p0.b - $p0.t)) "rolledUp $($g.rolledUp) bottomAnchored $($g.bottomAnchored) window $($g.windowRect.y) + $($g.windowRect.h)"
Shot 'tb-switched-on'
Pf fence roll Open | Out-Null; Start-Sleep -Milliseconds 1100
$rolledOpen = DumpOf 'Open'
Check '(new) rolled up, its row is at the bottom of where the fence stood' ($rolledOpen.rolled -and $rolledOpen.b -eq $p0.b) (Txt $rolledOpen)
Pf fence unroll Open | Out-Null; Start-Sleep -Milliseconds 1300
Check '(new) opened again, it stands where it stood' (Same (DumpOf 'Open') $p0) (Txt (DumpOf 'Open'))
Pf fence set Open expandUpward false | Out-Null; Start-Sleep -Milliseconds 700
$p = DumpOf 'Open'; $i = Ink2 $p; $g = FenceGet 'Open'
Check '(new) switched off, the open fence keeps its rect and its title row is back at the top' ((Same $p $p0) -and -not (Below $p) -and $i[0] -ge 40 -and $i[1] -lt 30 -and $g.bottomAnchored -eq $false) "$(Txt $p); $(InkTxt $i); bottomAnchored $($g.bottomAnchored)"
Pf fence set Open expandUpward true | Out-Null; Start-Sleep -Milliseconds 700

Case 'after a restart'
Start-Sleep -Milliseconds 1500
PfQuit
PfStart -Script (DumpScript 250 25)
Start-Sleep -Seconds 2
Away
$p = DumpOf 'Open' 10; $i = Ink2 $p; $s = DumpOf 'Shelf'
Check '(new) the open fence with the option is back where it stood, its title row at the bottom' ((Same $p $p0) -and (Below $p) -and $i[1] -ge 40 -and $i[0] -lt 30) "$(Txt $p); $(InkTxt $i)"
Check 'the rolled one is back on its row' (Same $s $s1) "before $(Txt $s1), after $(Txt $s)"

Case '悬停显示: the row folds away at the bottom'
Pf fence set Open titleOnHover hover | Out-Null
Away; Start-Sleep -Milliseconds 900
$p = DumpOf 'Open'
$mx = $p.l + [int]($W / 2)
$low = MeanRgb (Crop 'tb-fold-low' ($mx - 20) ($p.b - [int]($Th / 2) - 4) 40 8)
$up = MeanRgb (Crop 'tb-fold-up' ($mx - 20) ($p.t + [int]($Th / 2) - 4) 40 8)
$inset = [int](DumpVal $p 'plate_inset')
Check '(new) with the pointer away the row is folded away at the bottom: the wallpaper shows there, the plate above' ($inset -eq $Th -and (Near $low[0] 128 6) -and (Near $low[1] 128 6) -and (Near $low[2] 128 6) -and -not ((Near $up[0] 128 6) -and (Near $up[1] 128 6) -and (Near $up[2] 128 6))) "fold $inset of $Th px; last lines rgb $($low -join ','), first lines rgb $($up -join ',') (wallpaper 128,128,128)"
Shot 'tb-folded'
[G]::MoveTo($p.l + (S 180), $p.t + (S 90)); Start-Sleep -Milliseconds 300; [G]::MoveTo($p.l + (S 182), $p.t + (S 90)); Start-Sleep -Milliseconds 900
$p = DumpOf 'Open'; $i = Ink2 $p
Check '(new) with the pointer over the fence the row is out, at the bottom' ((Below $p) -and [int](DumpVal $p 'plate_inset') -eq 0 -and $i[1] -ge 40 -and $i[0] -lt 30) "$(Txt $p); fold $(DumpVal $p 'plate_inset'); $(InkTxt $i)"
Pf fence set Open titleOnHover default | Out-Null
Away

Case 'tabs in the row at the bottom'
Pf fence create --title Guest --rect "$($wa.Left + (S 660)),$($wa.Top + (S 380)),$W,$H" | Out-Null
Pf fence merge Guest --into Open | Out-Null; Start-Sleep -Milliseconds 1200
FenceIds
$p = DumpOf 'Open'
Check '(new) merged, the two tabs are in the row at the bottom' ($p.ntabs -eq 2 -and (Below $p) -and (Same $p $p0)) "$(Txt $p); tabs $($p.ntabs)"
$gi = [array]::IndexOf(@($p.tabs), 'Guest'); $oi = [array]::IndexOf(@($p.tabs), 'Open')
$not = if ($p.active -eq $Id['Guest']) { $oi } else { $gi }
$want = if ($not -eq $gi) { 'Guest' } else { 'Open' }
$rc = $p.rects[$not]
$tx = $p.l + [int](($rc[0] + $rc[1] / 2) * $Q)
[G]::Click($tx, $p.b - [int]($Th / 2)); Start-Sleep -Milliseconds 900
$p2 = DumpOf 'Open'
Check '(new) a click on the other tab in the row at the bottom shows that tab' ($p2.active -eq $Id[$want]) "clicked $want at $tx,$($p.b - [int]($Th / 2)); shown $($IdTitle["$($p2.active)"])"
Shot 'tb-tabs'
# The tab Guest is dragged out of the row at the bottom, by the pointer, onto bare desktop.
$p2 = DumpOf 'Open'
$rc = $p2.rects[[array]::IndexOf(@($p2.tabs), 'Guest')]
$gx = $p2.l + [int](($rc[0] + $rc[1] / 2) * $Q); $gy = $p2.b - [int]($Th / 2)
$dx = $p2.l - (S 250); $dy = $p2.t + (S 100)
DragTo $gx $gy $dx $dy 20; Start-Sleep -Milliseconds 1500
Away
$gd = DumpOf 'Guest'; $p3 = DumpOf 'Open'
$i = if ($gd) { Ink2 $gd } else { @(0, 0) }
Check '(new) a tab dragged out of the row at the bottom is a fence of its own, its title row at the top, where the pointer let it go' ($gd -and $gd.ntabs -le 1 -and -not (Below $gd) -and $i[0] -ge 40 -and $i[1] -lt 30 -and (Near ($gd.t + [int]($Th / 2)) $dy (S 30)) -and (Near ([int](($gd.l + $gd.r) / 2)) $dx (S 50))) "let go at $dx,$dy; $(Txt $gd), $($gd.l)..$($gd.r); $(InkTxt $i)"
Check '(new) the fence it left keeps its row at the bottom' ($p3 -and (Below $p3) -and (Same $p3 $p0)) (Txt $p3)
Pf fence delete Guest | Out-Null

Case 'a fence that fits its content grows upward'
foreach ($n in 1..6) { Set-Content -LiteralPath (Join-Path $PfDesk "tb $n.txt") "title-bottom $n" -Encoding ASCII }
Start-Sleep -Seconds 2
Pf item move (Join-Path $PfDesk 'tb 1.txt') --to Open | Out-Null
Pf fence set Open autoHeight true | Out-Null; Start-Sleep -Milliseconds 1200
$a0 = DumpOf 'Open'
Pf item move @(2..6 | ForEach-Object { Join-Path $PfDesk "tb $_.txt" }) --to Open | Out-Null; Start-Sleep -Milliseconds 1500
Away
$a1 = DumpOf 'Open'; $i = Ink2 $a1
Check '(new) one row of icons: the fence is as tall as it needs, on the same bottom edge' ($a0.b -eq $p0.b -and ($a0.b - $a0.t) -lt $H) (Txt $a0)
Check '(new) more icons: it grows upward, the title row stays at the bottom' ($a1.b -eq $p0.b -and $a1.t -lt $a0.t -and (Below $a1) -and (RowTop $a1) -eq ($a1.b - $a1.t - $Th) -and $i[1] -ge 40) "one row $(Txt $a0); two rows $(Txt $a1); $(InkTxt $i)"
Shot 'tb-auto-height'

Case 'the pictures of the first steps come late'
PfQuit
$env:PECOFENCE_HOLD_STEPS = '8'
PfStart -Script (DumpScript 250 25)
Start-Sleep -Seconds 2
# The desktop in front: after the restart the taskbar had the keyboard, and the tip of its Start button
# stood over the fence's row where the pointer comes to rest.
DeskClick ($wa.Left + (S 1300)) ($wa.Top + (S 200)) | Out-Null
Away
# Rolled up, on the taskbar again, where no other fence stands above it.
Pf fence move Shelf --x ($wa.Left + (S 420)) --y ($wa.Bottom - $H) | Out-Null; Start-Sleep -Milliseconds 1000
$h0 = DumpOf 'Shelf' 10
$pos = StepPos
OpenByPointer $h0
$k = Track
[Px]::Strip("$PfShots\tb-held-frames.png", 1)
$o = DumpOf 'Shelf'
$held = LogCount 'height step held'; $steps = @(StepsSince $pos).Count
# Eight steps, or as many as there are: an RDP session of Windows Server 2022 draws 16 pictures a second and has
# six steps for the whole opening.
Check '(new) the first steps of the opening made no picture' ($held -ge [math]::Min(5, [math]::Max(1, $steps))) "$held lines 'height step held', $steps steps in all"
Check 'it opened upward in full all the same' (-not $o.rolled -and $o.b -eq $h0.b -and (Near ($o.b - $o.t) $H 2)) (Txt $o)
Check '(new) in every frame, also while no picture came, the title is in its row at the bottom and nowhere above it' (TrackOk $k) (TrackTxt $k)
Remove-Item Env:PECOFENCE_HOLD_STEPS

Case 'end'
Check 'nothing in the log at error level' (@(PfLogErrors).Count -eq 0) ((@(PfLogErrors) | Select-Object -First 2) -join ' | ')
ClearFences | Out-Null
Get-ChildItem -LiteralPath $PfDesk -ErrorAction SilentlyContinue | Where-Object { $_.Name -like 'tb *.txt' } | Remove-Item -Force -ErrorAction SilentlyContinue
PfQuit
[Anim]::Set($AnimWas)
if ($Scale -ne 100) {
  Set-Content C:\pf\resize-want.txt '1600x900' -Encoding ASCII
  for ($k = 0; $k -lt 150 -and (Test-Path C:\pf\resize-want.txt); $k++) { Start-Sleep -Seconds 1 }
}
