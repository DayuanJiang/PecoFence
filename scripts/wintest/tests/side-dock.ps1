# Docking a fence at the left or right edge of the screen (停靠到屏幕两侧; feedback #192, #98, #297,
# GitHub #353: 「文件夹自动隐藏侧边框，只漏出一个竖线或者半圆点」). Rolled up, a docked fence shows a strip of 14 x 64
# DIPs at that edge, at the fence's upper corner, and opens sideways and down from it.
#   A  left and right: the strip's place, the saved rect, hover opens, leaving closes, crossing opens nothing
#   B  a press on the strip opens and keeps open; a double-click on the title, the arrow; 点击展开
#   C  dragged along the edge, off it, Ctrl+Z, to the other edge, resized; locked
#   D  a file dragged onto the strip: dropped at once, and after it opened; the fence's menu, 重命名
#   E  several docked at one edge, 自动高度 while the strip shows, the desktop's icons beside a strip
#   F  tabs: a fence dropped on the open one, not on the strip; a tab torn off; 标签栏位置 左侧
#   I  with 收起时缩到标题的宽度: docked from the narrow row, hover, the setting switched, a restart, undocked
#   H  (free-placement.sh, which can change the screen) another resolution and another scale while docked
#   G  双击隐藏, 速览, a search in it; a restart with the strip and with it open; dock-top and fence move
# --var Scale=150 runs at 150 % (free-placement.sh --part ... --steps side-dock.ps1 --var Scale=150).
# Not in 0.5.6: there `fence set dock` is refused and every part fails at its first check.
if (-not $Scale) { $Scale = 100 }
if (-not $Part) { $Part = 'ABCDEFGI' }
$Zoom = [int]$Scale / 100
function S($v) { return [int]($v * $Zoom) }
function FWin($t) { return [G]::FindWindowW('PecoFence.Fence', $t) }
function At($t) { $w = Rect (FWin $t); return "$($w.L),$($w.T),$($w.R - $w.L),$($w.B - $w.T)" }
function Saved($t) { $j = (FenceGet $t).rect; return "$($j.x),$($j.y),$($j.w),$($j.h)" }
function Want($x, $y, $w, $h) { return "$x,$y,$w,$h" }
# (Read from PecoFence: the steps' own process keeps the work area it began with.)
function WorkNow() { $m = @(PfJson monitor list)[0].workArea; return [pscustomobject]@{ Right = $m.x + $m.w; Bottom = $m.y + $m.h; Width = $m.w } }
$StripW = S 14; $StripH = S 64
function StripAt($side, $y) { if ($side -eq 'left') { return (Want 0 $y $StripW $StripH) }; return (Want ($work.Right - $StripW) $y $StripW $StripH) }
function OpenAt($side, $y, $w, $h) { if ($side -eq 'left') { return (Want 0 $y $w $h) }; return (Want ($work.Right - $w) $y $w $h) }
function EdgeX($side) { if ($side -eq 'left') { return (S 4) }; return ($work.Right - (S 5)) }
function HoverStrip($side, $y) { [G]::MoveTo((EdgeX $side), $y); Start-Sleep -Milliseconds 120; [G]::MoveTo((EdgeX $side), $y + 1); Start-Sleep -Milliseconds 1300 }
function Away() { ParkMouse ($work.Right / 2) ($work.Bottom - (S 60)); Start-Sleep -Milliseconds 1300 }
function Dock($t, $side) { Pf fence set $t dock $side | Out-Null; Start-Sleep -Milliseconds 1100 }
function Start-Pf([switch]$Keep) { PfStart -Script (DumpScript) -Lang 'zh-CN'; Start-Sleep -Seconds 3 }
$FW = S 340; $FH = S 260; $FY = S 160
function FreshWork() {
  Pf fence set 工作 dock none 2>$null | Out-Null
  Pf fence set 工作 locked false 2>$null | Out-Null
  Pf fence unroll 工作 2>$null | Out-Null; Start-Sleep -Milliseconds 700
  Pf fence move 工作 --x (S 500) --y $FY | Out-Null
  Pf fence resize 工作 --w $FW --h $FH | Out-Null
  Away
}
trap { PfTrap $_; continue }

Case 'setup'
CloseWindows
if ($Scale -ne 100) {
  Set-Content C:\pf\resize-want.txt "$(S 1600)x$(S 900)@$Scale" -Encoding ASCII
  for ($k = 0; $k -lt 150 -and (Test-Path C:\pf\resize-want.txt); $k++) { Start-Sleep -Seconds 1 }
  Start-Sleep -Seconds 3
}
$AnimWas = [Anim]::Get(); [Anim]::Set($true)
Start-Pf
$work = WorkNow
Pf settings set snapping.sizeToCells false | Out-Null
ClearFences | Out-Null
Pf fence create --title 工作 --rect "$(S 500),$FY,$FW,$FH" | Out-Null
Pf fence create --title 照片 --rect "$(S 950),$(S 420),$(S 260),$(S 200)" | Out-Null
$names = '季度报告.docx', '预算表.xlsx', '会议记录.txt'
foreach ($n in $names) { DeskFile $n | Out-Null }
DeskFile '合影.jpg' | Out-Null
Start-Sleep -Seconds 2
foreach ($n in $names) { Pf item move $n --to 工作 2>$null | Out-Null }
Pf item move '合影.jpg' --to 照片 2>$null | Out-Null
Away
if ($Part -match 'E') {
  Case 'E desktop icons'
  # Before any other step has moved them: icons stand in the first column, where the fence docks.
  function Cells() { return ((FenceGet inbox).desktopCells | ConvertTo-Json -Compress) }
  $cells = Cells
  Log "icon in the first column under the open fence: $([W]::RootClassAt((S 44), $FY + (S 60)))"
  Dock 工作 left; Away
  $docked = Cells
  [G]::Click((EdgeX left), $FY + (S 40)); Start-Sleep -Milliseconds 900; Shot 'E-over-icons'
  $open = Cells
  Pf fence roll 工作 | Out-Null; Start-Sleep -Milliseconds 900
  Check 'E the desktop''s icons at the edge stay in their cells: docked, open over them, rolled up' ($cells -and $cells -eq $docked -and $cells -eq $open -and $cells -eq (Cells)) "$cells | docked $docked | open $open | rolled $(Cells)"
  Pf fence move 工作 --x (S 500) --y $FY | Out-Null; Pf fence unroll 工作 | Out-Null; Start-Sleep -Milliseconds 700
}

if ($Part -match 'A') {
  foreach ($side in 'left', 'right') {
    Case "A $side"
    FreshWork
    Dock 工作 $side
    $strip = StripAt $side $FY; $open = OpenAt $side $FY $FW $FH
    Check "A $side the fence rests as a small strip at its edge, where its upper corner was" ((At 工作) -eq $strip) "window $(At 工作), wanted $strip"
    $j = FenceGet 工作
    Check "A $side it is rolled up, docked, and saved as the open fence flush with the edge" ($j.dock -eq $side -and $j.rolledUp -and (Saved 工作) -eq $open) "dock=$($j.dock) rolled=$($j.rolledUp) saved $(Saved 工作), wanted $open"
    # Across the strip and back without a rest.
    [G]::MoveTo((S 700), $FY + (S 40)); Start-Sleep -Milliseconds 200
    Glide (S 700) ($FY + (S 40)) (EdgeX $side) ($FY + (S 40)) 6 12
    Glide (EdgeX $side) ($FY + (S 40)) (S 700) ($FY + (S 44)) 6 12
    Start-Sleep -Milliseconds 900
    Check "A $side the pointer crossing the strip opens nothing" ((At 工作) -eq $strip) "window $(At 工作)"
    HoverStrip $side ($FY + (S 58))
    Check "A $side a rest low on the strip opens the fence to its own size, flush with the edge" ((At 工作) -eq $open) "window $(At 工作), wanted $open"
    $j = FenceGet 工作
    Check "A $side opened by the pointer it is still a rolled fence, saved where it was" ($j.rolledUp -and (Saved 工作) -eq $open) "rolled=$($j.rolledUp) saved $(Saved 工作)"
    $pt = ItemPt 工作 '会议记录'
    [G]::Click($pt[0], $pt[1]); Start-Sleep -Milliseconds 500
    $sel = DumpVal (DumpOf 工作 3) 'selected'
    Check "A $side a click on an icon of the open fence selects it" ($sel -eq '1') "selected=$sel"
    Shot "A-$side-open"
    Away
    Check "A $side the pointer gone, it is the strip again" ((At 工作) -eq $strip -and (Saved 工作) -eq $open) "window $(At 工作) saved $(Saved 工作)"
    Shot "A-$side-rest"
  }
}

if ($Part -match 'B') {
  Case 'B a press on the strip'
  FreshWork; Dock 工作 right
  $strip = StripAt right $FY; $open = OpenAt right $FY $FW $FH
  [G]::Click((EdgeX right), $FY + (S 40)); Start-Sleep -Milliseconds 900
  Away
  Check 'B a click on the strip opens the fence, and it stays open with the pointer gone' ((At 工作) -eq $open -and -not (FenceGet 工作).rolledUp) "window $(At 工作) rolled=$((FenceGet 工作).rolledUp)"
  $w = Rect (FWin 工作)
  DblClick ($w.L + (S 120)) ($w.T + (S 18)); Start-Sleep -Milliseconds 500; Away
  Check 'B a double-click on its title rolls it up to the strip' ((At 工作) -eq $strip -and (FenceGet 工作).rolledUp) "window $(At 工作)"
  [G]::Click((EdgeX right), $FY + (S 50)); Start-Sleep -Milliseconds 900
  [G]::MoveTo($w.R - (S 20), $w.T + (S 18)); Start-Sleep -Milliseconds 400
  [G]::Click($w.R - (S 20), $w.T + (S 18)); Start-Sleep -Milliseconds 700; Away
  Check 'B the arrow at the end of the title row rolls it up too' ((At 工作) -eq $strip) "window $(At 工作)"
  DblClick (EdgeX right) ($FY + (S 40)); Start-Sleep -Milliseconds 900; Away
  Check 'B a double-click on the strip opens it once: its second click does nothing to the open fence' ((At 工作) -eq $open) "window $(At 工作), wanted $open"
  Pf fence roll 工作 | Out-Null; Start-Sleep -Milliseconds 900
  Case 'B 点击展开'
  Pf settings set rollUp.clickToExpand true | Out-Null
  HoverStrip right ($FY + (S 40))
  Check 'B with 单击标题时 the pointer alone opens nothing' ((At 工作) -eq $strip) "window $(At 工作)"
  [G]::Click((EdgeX right), $FY + (S 40)); Start-Sleep -Milliseconds 900
  Check 'B with 单击标题时 a click on the strip opens it' ((At 工作) -eq $open) "window $(At 工作)"
  Start-Sleep -Milliseconds 600
  [G]::Click($w.L + (S 120), $w.T + (S 18)); Start-Sleep -Milliseconds 900; Away
  Check 'B with 单击标题时 a click on the title rolls it up to the strip' ((At 工作) -eq $strip) "window $(At 工作)"
  Pf settings set rollUp.clickToExpand false | Out-Null
}

if ($Part -match 'C') {
  Case 'C drags'
  FreshWork; Dock 工作 left
  HoverStrip left ($FY + (S 40))
  DragTo (S 120) ($FY + (S 18)) (S 121) ($FY + (S 118)); Away
  $y2 = $FY + (S 100)
  Check 'C dragged down along the edge the fence is docked there, at the new height' ((At 工作) -eq (StripAt left $y2) -and (FenceGet 工作).dock -eq 'left') "window $(At 工作), wanted $(StripAt left $y2), dock=$((FenceGet 工作).dock)"
  HoverStrip left ($y2 + (S 40))
  DragTo (S 120) ($y2 + (S 18)) (S 520) ($y2 + (S 38)); Away
  $j = FenceGet 工作
  $w = Rect (FWin 工作)
  Check 'C dragged off the edge it is an ordinary fence and stays open where it was let go' (-not $j.dock -and -not $j.rolledUp -and ($w.R - $w.L) -eq $FW -and ($w.B - $w.T) -eq $FH -and [math]::Abs($w.L - (S 400)) -le (S 12)) "dock=$($j.dock) rolled=$($j.rolledUp) window $(At 工作)"
  [G]::Click($w.L + (S 150), $w.T + (S 18)); Start-Sleep -Milliseconds 500
  Chord 0x11 0x5A; Start-Sleep -Milliseconds 900; Away
  Check 'C Ctrl+Z puts it back at the edge, docked' ((At 工作) -eq (StripAt left $y2) -and (FenceGet 工作).dock -eq 'left') "window $(At 工作) dock=$((FenceGet 工作).dock)"
  HoverStrip left ($y2 + (S 40))
  DragTo (S 120) ($y2 + (S 18)) ($work.Right - $FW + (S 122)) ($y2 + (S 18)) 25; Away
  Check 'C let go at the other side edge it is docked there' ((FenceGet 工作).dock -eq 'right' -and (At 工作) -eq (StripAt right $y2)) "dock=$((FenceGet 工作).dock) window $(At 工作)"
  Case 'C Ctrl+Z more than once'
  HoverStrip right ($y2 + (S 40))
  $w = Rect (FWin 工作)
  DragTo ($w.L + (S 120)) ($y2 + (S 18)) ($w.L - (S 200)) ($y2 + (S 18)); Away
  Chord 0x11 0x5A; Start-Sleep -Milliseconds 900; Away
  $one = At 工作
  Chord 0x11 0x5A; Start-Sleep -Milliseconds 1100; Away
  Check 'C Ctrl+Z twice: back at the right edge, then at the left one, docked at each' ($one -eq (StripAt right $y2) -and (At 工作) -eq (StripAt left $y2) -and (FenceGet 工作).dock -eq 'left') "$one then $(At 工作) dock=$((FenceGet 工作).dock)"
  Pf fence set 工作 dock right | Out-Null; Start-Sleep -Milliseconds 1100; Away
  Case 'C sizes'
  HoverStrip right ($y2 + (S 40))
  $w = Rect (FWin 工作)
  Check 'C the edge at the side of the screen is no sizing edge, the free one is' ((NcHit (FWin 工作) ($w.R - 2) ($w.T + (S 120))) -ne 11 -and (NcHit (FWin 工作) ($w.L + 2) ($w.T + (S 120))) -eq 10) "right $(NcHit (FWin 工作) ($w.R - 2) ($w.T + (S 120))) left $(NcHit (FWin 工作) ($w.L + 2) ($w.T + (S 120)))"
  DragTo ($w.L + 2) ($w.T + (S 120)) ($w.L + 2 - (S 90)) ($w.T + (S 120)); Away
  HoverStrip right ($y2 + (S 40))
  $w2 = Rect (FWin 工作)
  Check 'C made wider by its free edge it opens to the new width, still flush' ($w2.R -eq $work.Right -and ($w2.R - $w2.L) -gt ($FW + (S 20))) "window $(At 工作), before $($w.R - $w.L) wide"
  Away
  Case 'C locked'
  Pf fence set 工作 locked true | Out-Null
  HoverStrip right ($y2 + (S 40))
  $was = At 工作
  DragTo ($w2.L + (S 120)) ($w2.T + (S 18)) ($w2.L - (S 300)) ($w2.T + (S 18)); Away
  Check 'C locked it opens and closes, and a drag of its title leaves it docked' ((FenceGet 工作).dock -eq 'right' -and $was -match "^$($w2.L)," -and (At 工作) -eq (StripAt right $y2)) "open $was then $(At 工作) dock=$((FenceGet 工作).dock)"
  Pf fence set 工作 locked false | Out-Null
}

if ($Part -match 'D') {
  Case 'D files'
  FreshWork; Dock 工作 left
  $src = ItemPt 照片 '合影'
  # Let go on the strip before it opens.
  DragTo $src[0] $src[1] (EdgeX left) ($FY + (S 40)) 8; Away
  Check 'D a file let go on the strip is in the fence' ((ItemFence '合影') -eq '工作') "in $(ItemFence '合影')"
  Check 'D and the fence is its strip again' ((At 工作) -eq (StripAt left $FY)) "window $(At 工作)"
  Pf item move '合影.jpg' --to 照片 | Out-Null; Start-Sleep -Milliseconds 600
  $src = ItemPt 照片 '合影'
  [G]::MoveTo($src[0], $src[1]); Start-Sleep -Milliseconds 200; MDown; Nap 200
  Glide $src[0] $src[1] (EdgeX left) ($FY + (S 40)) 12 25
  for ($i = 0; $i -lt 12; $i++) { [G]::MoveTo((EdgeX left), $FY + (S 40) + ($i % 2)); Nap 100 }
  $opened = At 工作
  Glide (EdgeX left) ($FY + (S 40)) (S 200) ($FY + (S 40)) 6 25; Nap 300
  MUp; Start-Sleep -Milliseconds 900; Away
  Check 'D a file held over the strip opens the fence, and it takes the file let go inside' ($opened -eq (OpenAt left $FY $FW $FH) -and (ItemFence '合影') -eq '工作') "while held $opened, in $(ItemFence '合影')"
  Check 'D after the drop it goes back to its strip' ((At 工作) -eq (StripAt left $FY)) "window $(At 工作)"
  Case 'D menu and rename'
  Pf item move '合影.jpg' --to 照片 | Out-Null
  [G]::RClick((EdgeX left), $FY + (S 40))
  $m = MenuWin 6
  $texts = MenuTexts $m
  Check 'D a right-click on the strip opens the fence''s menu' ($texts -match '栅栏选项') $texts
  $picked = MenuPick '^重命名' $m
  Start-Sleep -Milliseconds 900
  Shot 'D-rename'
  $w = Rect (FWin 工作)
  Check 'D 重命名 opens the fence for the name box' ($picked -and ($w.R - $w.L) -eq $FW) "picked '$picked' window $(At 工作)"
  [G]::Press(0x1B); Start-Sleep -Milliseconds 400
}

if ($Part -match 'E') {
  Case 'E several at one edge'
  FreshWork
  Pf fence set 照片 dock none 2>$null | Out-Null; Pf fence unroll 照片 2>$null | Out-Null
  Pf fence move 照片 --x (S 950) --y ($FY + (S 40)) | Out-Null; Start-Sleep -Milliseconds 300
  Dock 工作 left; Dock 照片 left
  $a = Rect (FWin 工作); $b = Rect (FWin 照片)
  Check 'E the second fence''s strip finds a free place beside the first one''s' ($b.L -eq 0 -and ($b.T -ge $a.B -or $b.B -le $a.T)) "first $(At 工作) second $(At 照片)"
  HoverStrip left ($b.T + (S 40))
  Check 'E each opens from its own strip' ((At 照片) -eq (OpenAt left $b.T (S 260) (S 200)) -and (At 工作) -eq (StripAt left $a.T)) "照片 $(At 照片) 工作 $(At 工作)"
  Shot 'E-second-open'
  Away
  Case 'E all at once'
  Pf fence set 工作 dock none | Out-Null; Pf fence set 照片 dock none | Out-Null; Start-Sleep -Milliseconds 900
  Pf fence unroll 照片 | Out-Null
  Pf fence move 工作 --x (S 400) --y $FY | Out-Null; Pf fence move 照片 --x (S 900) --y ($FY + (S 20)) | Out-Null; Start-Sleep -Milliseconds 400
  Pf fence set 工作 dock left | Out-Null; Pf fence set 照片 dock left | Out-Null; Start-Sleep -Milliseconds 1600; Away
  $a = Rect (FWin 工作); $b = Rect (FWin 照片)
  Check 'E two docked in one breath are two strips, one beside the other' (($a.R - $a.L) -eq $StripW -and ($b.R - $b.L) -eq $StripW -and ($b.T -ge $a.B -or $b.B -le $a.T)) "$(At 工作) and $(At 照片)"
  Case 'E at the lower end of the edge'
  HoverStrip left ($a.T + (S 40))
  DragTo (S 120) ($a.T + (S 18)) (S 120) ($work.Bottom - (S 60)); Away
  Check 'E let go at the bottom of the screen it rests where it opens in full' ((At 工作) -eq (StripAt left ($work.Bottom - $FH))) "$(At 工作), wanted $(StripAt left ($work.Bottom - $FH))"
  Case 'E 自动高度'
  Pf fence set 照片 autoHeight true | Out-Null; Start-Sleep -Milliseconds 700
  foreach ($k in 1..4) { DeskFile "照片 $k.jpg" | Out-Null }; Start-Sleep -Seconds 2
  foreach ($k in 1..4) { Pf item move "照片 $k.jpg" --to 照片 2>$null | Out-Null }; Start-Sleep -Milliseconds 900
  $r1 = Rect (FWin 照片)
  Check 'E with 自动高度 more icons leave the strip as it is' ((At 照片) -eq (StripAt left $r1.T)) "$(At 照片)"
  HoverStrip left ($r1.T + (S 40))
  $r2 = Rect (FWin 照片)
  $fit = (FenceGet 照片).fit
  Check 'E and it opens as tall as its rows, counted at its own width' (($r2.R - $r2.L) -eq (S 260) -and $fit.columns -eq 3 -and ($r2.B - $r2.T) -eq $fit.fittingHeight) "open $(At 照片), $($fit.columns) columns, fitting $($fit.fittingHeight)"
  Away
  Pf fence set 照片 autoHeight false | Out-Null; Pf fence set 照片 dock none | Out-Null; Start-Sleep -Milliseconds 900
  Pf fence move 照片 --x (S 950) --y (S 420) | Out-Null
}

if ($Part -match 'F') {
  Case 'F tabs'
  FreshWork; Dock 工作 left
  $p = Rect (FWin 照片)
  DragTo ($p.L + (S 120)) ($p.T + (S 18)) (EdgeX left) ($FY + (S 18)); Away
  Check 'F a fence let go on the strip does not become a tab' (@((FenceGet 工作).tabs).Count -eq 0) "tabs $(@((FenceGet 工作).tabs).Count) 照片 $(At 照片)"
  Pf fence move 照片 --x (S 950) --y (S 420) | Out-Null; Start-Sleep -Milliseconds 400
  Pf fence merge 照片 --into 工作 | Out-Null; Start-Sleep -Milliseconds 900; Away
  Check 'F merged, the window is still the docked strip' ((At 工作) -eq (StripAt left $FY) -or (At 照片) -eq (StripAt left $FY)) "工作 $(At 工作) 照片 $(At 照片)"
  HoverStrip left ($FY + (S 40)); Shot 'F-tabs-open'
  Away
  Pf settings set tabBar left | Out-Null; Start-Sleep -Milliseconds 900
  $h = @([W]::Tops('PecoFence.Fence')) | Where-Object { $z = Rect $_; $z.L -eq 0 -and $z.T -eq $FY } | Select-Object -First 1
  $z = Rect $h
  Check 'F with 标签栏位置 左侧 it rolls up to the strip, not to the tabs' (($z.R - $z.L) -eq $StripW -and ($z.B - $z.T) -eq $StripH) "$($z.R - $z.L) x $($z.B - $z.T)"
  HoverStrip left ($FY + (S 40)); Shot 'F-rail-open'
  $z = Rect $h
  Check 'F and opens to its width with the tabs at its left' (($z.R - $z.L) -eq $FW) "$($z.R - $z.L) wide"
  Away
  Pf settings set tabBar top | Out-Null; Start-Sleep -Milliseconds 600
  Pf fence detach 照片 | Out-Null; Start-Sleep -Milliseconds 900
  $d = FenceGet 照片; $k = FenceGet 工作
  Check 'F the tab taken out is not docked, the window it left is' (-not $d.dock -and $k.dock -eq 'left' -and (At 工作) -eq (StripAt left $FY)) "照片 dock=$($d.dock) $(At 照片); 工作 dock=$($k.dock) $(At 工作)"
  Pf fence unroll 照片 | Out-Null; Start-Sleep -Milliseconds 600
  Pf fence move 照片 --x (S 950) --y (S 420) | Out-Null
}

if ($Part -match 'G') {
  Case 'G hiding and 速览'
  FreshWork; Dock 工作 right
  $spot = FreeSpot (S 700) (S 700)
  DblClick $spot[0] $spot[1]; Start-Sleep -Milliseconds 900
  $hid = -not [G]::IsWindowVisible((FWin 工作))
  DblClick $spot[0] $spot[1]; Start-Sleep -Milliseconds 900
  Check 'G 双击桌面 hides the strip and brings it back' ($hid -and [G]::IsWindowVisible((FWin 工作)) -and (At 工作) -eq (StripAt right $FY)) "hidden=$hid then $(At 工作)"
  PeekKey; Start-Sleep -Milliseconds 700
  HoverStrip right ($FY + (S 40))
  $inPeek = At 工作
  ParkMouse (S 700) (S 700); Start-Sleep -Milliseconds 900
  Check 'G in 速览 the strip opens under the pointer' ($inPeek -eq (OpenAt right $FY $FW $FH)) "window $inPeek"
  [G]::Press(0x1B); Start-Sleep -Milliseconds 700
  PeekKey; Start-Sleep -Milliseconds 900
  [Windows.Forms.SendKeys]::SendWait('docx'); Start-Sleep -Milliseconds 1500
  $found = At 工作; Shot 'G-search'
  [G]::Press(0x1B); Start-Sleep -Milliseconds 400; [G]::Press(0x1B); Start-Sleep -Milliseconds 1300
  Check 'G a search that finds an icon in it opens it, and its end closes it' ($found -eq (OpenAt right $FY $FW $FH) -and (At 工作) -eq (StripAt right $FY)) "while searching $found then $(At 工作)"
  Case 'G restarts'
  Start-Sleep -Milliseconds 1500
  PfQuit; Start-Pf; Away
  Check 'G after a restart the strip is where it was' ((At 工作) -eq (StripAt right $FY) -and (Saved 工作) -eq (OpenAt right $FY $FW $FH)) "window $(At 工作) saved $(Saved 工作)"
  [G]::Click((EdgeX right), $FY + (S 40)); Start-Sleep -Milliseconds 900; Away; Start-Sleep -Milliseconds 1500
  PfQuit; Start-Pf; Away
  Check 'G left open it is open after a restart, docked' ((At 工作) -eq (OpenAt right $FY $FW $FH) -and (FenceGet 工作).dock -eq 'right') "window $(At 工作) dock=$((FenceGet 工作).dock)"
  Pf snapshot save 停靠 | Out-Null
  FreshWork
  $sid = @(Snaps | Where-Object { $_.name -eq '停靠' })[0].id
  Pf snapshot restore $sid | Out-Null; Start-Sleep -Milliseconds 1500
  Check 'G a snapshot brings the dock back' ((At 工作) -eq (OpenAt right $FY $FW $FH) -and (FenceGet 工作).dock -eq 'right') "window $(At 工作) dock=$((FenceGet 工作).dock)"
  Case 'G other ways out'
  Pf fence roll 工作 | Out-Null; Start-Sleep -Milliseconds 900
  Pf fence dock-top 工作 | Out-Null; Start-Sleep -Milliseconds 1200
  $w = Rect (FWin 工作)
  Check 'G 停靠到屏幕顶部 takes the strip to the top as its title row' (-not (FenceGet 工作).dock -and $w.T -eq 0 -and ($w.R - $w.L) -eq $FW -and ($w.B - $w.T) -le (S 40)) "window $(At 工作) dock=$((FenceGet 工作).dock)"
  FreshWork; Dock 工作 left
  Pf fence move 工作 --x (S 600) --y (S 200) | Out-Null; Start-Sleep -Milliseconds 900
  $w = Rect (FWin 工作)
  Check 'G fence move off the edge ends the dock' (-not (FenceGet 工作).dock -and $w.L -eq (S 600) -and ($w.R - $w.L) -eq $FW) "window $(At 工作) dock=$((FenceGet 工作).dock)"
  # Animations off, and another fence stands where the strip opens to: it moves clear of it.
  FreshWork
  Pf fence move 照片 --x ($work.Right - (S 300)) --y ($FY + (S 100)) | Out-Null; Dock 工作 right
  [Anim]::Set($false); Start-Sleep -Milliseconds 500
  Pf fence set 工作 dock none | Out-Null; Start-Sleep -Milliseconds 900
  Check 'G without animations 不停靠 moves it off the fence under it, and saves where it lies' ((At 工作) -eq (Saved 工作) -and (At 工作) -ne (OpenAt right $FY $FW $FH)) "window $(At 工作) saved $(Saved 工作)"
  [Anim]::Set($true); Start-Sleep -Milliseconds 500
  Pf fence move 照片 --x (S 950) --y (S 420) | Out-Null
  FreshWork; Dock 工作 right
  Pf fence set 工作 dock none | Out-Null; Start-Sleep -Milliseconds 1200
  Check 'G 不停靠 opens it where it is' (-not (FenceGet 工作).dock -and (At 工作) -eq (OpenAt right $FY $FW $FH) -and -not (FenceGet 工作).rolledUp) "window $(At 工作) dock=$((FenceGet 工作).dock)"
}

if ($Part -match 'I') {
  Pf settings set rollUp.compactRolled true | Out-Null; Start-Sleep -Milliseconds 700
  foreach ($side in 'left', 'right') {
    Case "I $side with 收起时缩到标题的宽度"
    FreshWork
    $strip = StripAt $side $FY; $open = OpenAt $side $FY $FW $FH
    Pf fence roll 工作 | Out-Null; Start-Sleep -Milliseconds 900
    $w = Rect (FWin 工作); $rowW = $w.R - $w.L
    Check "I $side not docked, it rolls up to a row as wide as its title" ($rowW -gt $StripW -and $rowW -lt $FW) "window $(At 工作)"
    Dock 工作 $side; Away
    Check "I $side docked from that row it is the strip, saved at its full size" ((At 工作) -eq $strip -and (Saved 工作) -eq $open) "window $(At 工作), wanted $strip; saved $(Saved 工作), wanted $open"
    HoverStrip $side ($FY + (S 40)); $at = At 工作; Away
    Check "I $side the pointer opens it to its full size, and it is the strip again" ($at -eq $open -and (At 工作) -eq $strip) "open $at then $(At 工作)"
    Pf settings set rollUp.compactRolled false | Out-Null; Start-Sleep -Milliseconds 900; $off = At 工作
    Pf settings set rollUp.compactRolled true | Out-Null; Start-Sleep -Milliseconds 900
    Check "I $side the setting switched off and on leaves the strip alone" ($off -eq $strip -and (At 工作) -eq $strip -and (Saved 工作) -eq $open) "off $off on $(At 工作) saved $(Saved 工作)"
    PfQuit; Start-Pf; Away
    Check "I $side after a restart it is the strip" ((At 工作) -eq $strip -and (Saved 工作) -eq $open) "window $(At 工作) saved $(Saved 工作)"
    HoverStrip $side ($FY + (S 40)); $at = At 工作; Away
    Check "I $side and opens to its full size" ($at -eq $open) "open $at"
    Pf fence set 工作 dock none | Out-Null; Start-Sleep -Milliseconds 1200; $at = At 工作
    Pf fence roll 工作 | Out-Null; Start-Sleep -Milliseconds 900
    $w = Rect (FWin 工作)
    $edge = if ($side -eq 'left') { $w.L -eq 0 } else { $w.R -eq $work.Right }
    Check "I $side no longer docked it opens there and rolls up to the row again, at the same edge" ($at -eq $open -and ($w.R - $w.L) -eq $rowW -and $edge) "open $at row $(At 工作), a row was $rowW wide"
    Pf fence unroll 工作 | Out-Null; Start-Sleep -Milliseconds 900
    Check "I $side and opens from the row where it was" ((At 工作) -eq $open -and (Saved 工作) -eq $open) "window $(At 工作) saved $(Saved 工作)"
  }
  Pf settings set rollUp.compactRolled false | Out-Null; Start-Sleep -Milliseconds 700
}

if ($Part -match 'H') {
  Case 'H another resolution and another scale'
  FreshWork; Dock 工作 right
  Pf fence set 照片 dock left | Out-Null; Start-Sleep -Milliseconds 1100
  $before = "$(At 工作) $(At 照片)"
  foreach ($to in @('1280x720', 100), @('1600x900@150', 150), @("$(S 1600)x$(S 900)@$Scale", [int]$Scale)) {
    Set-Content C:\pf\resize-want.txt $to[0] -Encoding ASCII
    for ($k = 0; $k -lt 150 -and (Test-Path C:\pf\resize-want.txt); $k++) { Start-Sleep -Seconds 1 }
    Start-Sleep -Seconds 4
    $wa = WorkNow
    $a = Rect (FWin 工作); $b = Rect (FWin 照片); $sw = [int](14 * $to[1] / 100)
    Check "H at $($to[0]) both strips lie at their edges" ($a.R -eq $wa.Right -and ($a.R - $a.L) -eq $sw -and $b.L -eq 0 -and ($b.R - $b.L) -eq $sw) "right $(At 工作), left $(At 照片), work area $($wa.Width) wide"
    [G]::MoveTo($wa.Right - 6, $a.T + 30); Start-Sleep -Milliseconds 120; [G]::MoveTo($wa.Right - 6, $a.T + 32); Start-Sleep -Milliseconds 1300
    $o = Rect (FWin 工作)
    Check "H at $($to[0]) it opens from there, on the screen" ($o.R -eq $wa.Right -and ($o.R - $o.L) -eq [int]($FW / $Zoom * $to[1] / 100) -and $o.B -le $wa.Bottom) "open $(At 工作)"
    [G]::MoveTo([int]($wa.Width / 2), $wa.Bottom - 40); Start-Sleep -Milliseconds 1300
  }
  Check 'H back at the first one both are where they were' ("$(At 工作) $(At 照片)" -eq $before) "$before then $(At 工作) $(At 照片)"
}

Case 'end'
[Anim]::Set($AnimWas)
if (PfAlive) { PfQuit }
if ($Scale -ne 100) {
  Set-Content C:\pf\resize-want.txt '1600x900' -Encoding ASCII
  for ($k = 0; $k -lt 150 -and (Test-Path C:\pf\resize-want.txt); $k++) { Start-Sleep -Seconds 1 }
}
