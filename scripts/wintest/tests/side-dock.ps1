# Docking a fence at the left or right edge of the screen (停靠到屏幕两侧; feedback #192, #98, #297,
# GitHub #353: 「文件夹自动隐藏侧边框，只漏出一个竖线或者半圆点」). Rolled up, a docked fence shows a strip with its
# name at that edge, 20 DIPs wide and as high as the name needs (48 to 140), and opens beside the strips.
#   A  left and right: the strip's place, the saved rect, hover opens, leaving closes, crossing opens nothing
#   B  a press on the strip opens and keeps open; a double-click on the title, the arrow; 点击展开
#   C  dragged along the edge, off it, Ctrl+Z, to the other edge, resized; locked
#   D  a file dragged onto the strip: dropped at once, and after it opened; the fence's menu, 重命名
#   E  several docked at one edge, 自动高度 while the strip shows, the desktop's icons beside a strip
#   F  tabs: a fence dropped on the open one, not on the strip; a tab torn off; 标签栏位置 左侧
#   I  with 收起时缩到标题的宽度: docked from the narrow row, hover, the setting switched, a restart, undocked
#   J  long and Latin names, strips that move apart, from one strip to the next, the strip of an open fence
#   K  a maximised window over the edge: opened from there, presses, the switch, a full-screen program, a file
#   P  the two times of docked fences (鼠标停多久滑出, 滑出用多久) at the default and at other values, and what
#      opens nothing: a pointer that passes along the strips or goes to the edge and back, slowly and fast, or
#      leaves before the wait is over, in sight and under a window; the scroll bar of that window
#   R  the first opening after a start: the icons of 60 pictures are there; a folder on another drive, and gone
#   L  show desktop, virtual desktops, a group dragged with a strip in it, a taskbar that hides itself
#   H  (free-placement.sh, which can change the screen) another resolution and another scale while docked
#   G  双击隐藏, 速览, a search in it; a restart with the strip and with it open; dock-top and fence move
# --var Scale=150 runs at 150 % (free-placement.sh --part ... --steps side-dock.ps1 --var Scale=150).
# Not in 0.5.6: there `fence set dock` is refused and every part fails at its first check.
if (-not $Scale) { $Scale = 100 }
if (-not $Part) { $Part = 'ABCDEFGIJKLPR' }
$Zoom = [int]$Scale / 100
function S($v) { return [int]($v * $Zoom) }
Add-Type -Namespace '' -Name Sdp -MemberDefinition '[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowExW(IntPtr p, IntPtr a, string c, string t); [DllImport("user32.dll")] public static extern IntPtr SendMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);'
function FWin($t) { return [G]::FindWindowW('PecoFence.Fence', $t) }
# (ItemPt has the rows of 100 %.)
function IconPt($t, $n) { $p = ItemPt $t $n; $y = (FenceGet $t).windowRect.y; return @($p[0], ($y + (S ($p[1] - $y)))) }
function At($t) { $w = Rect (FWin $t); return "$($w.L),$($w.T),$($w.R - $w.L),$($w.B - $w.T)" }
function Saved($t) { $j = (FenceGet $t).rect; return "$($j.x),$($j.y),$($j.w),$($j.h)" }
function Want($x, $y, $w, $h) { return "$x,$y,$w,$h" }
# (Read from PecoFence: the steps' own process keeps the work area it began with.)
function WorkNow() { $m = @(PfJson monitor list)[0].workArea; return [pscustomobject]@{ Right = $m.x + $m.w; Bottom = $m.y + $m.h; Width = $m.w } }
# (A name of two characters: the least height.) The open fence: 2 DIPs beside the strip. Saved: flush with the edge.
$StripW = S 20; $StripH = S 48
function StripAt($side, $y) { if ($side -eq 'left') { return (Want 0 $y $StripW $StripH) }; return (Want ($work.Right - $StripW) $y $StripW $StripH) }
function OpenAt($side, $y, $w, $h) { if ($side -eq 'left') { return (Want (S 22) $y $w $h) }; return (Want ($work.Right - (S 22) - $w) $y $w $h) }
function SavedAt($side, $y, $w, $h) { if ($side -eq 'left') { return (Want 0 $y $w $h) }; return (Want ($work.Right - $w) $y $w $h) }
# The window that keeps the strip of an open docked fence in its place ('' while there is none).
function StandIns() { return (@([W]::Tops('PecoFence.DockStrip')) | Where-Object { [G]::IsWindowVisible($_) } | ForEach-Object { $z = Rect $_; "$($z.L),$($z.T),$($z.R - $z.L),$($z.B - $z.T)" }) -join ' ' }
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
    $strip = StripAt $side $FY; $open = OpenAt $side $FY $FW $FH; $saved = SavedAt $side $FY $FW $FH
    Check "A $side the fence rests as a small strip at its edge, where its upper corner was" ((At 工作) -eq $strip) "window $(At 工作), wanted $strip"
    $j = FenceGet 工作
    Check "A $side it is rolled up, docked, and saved as the open fence flush with the edge" ($j.dock -eq $side -and $j.rolledUp -and (Saved 工作) -eq $saved) "dock=$($j.dock) rolled=$($j.rolledUp) saved $(Saved 工作), wanted $saved"
    # Across the strip and back without a rest.
    [G]::MoveTo((S 700), $FY + (S 40)); Start-Sleep -Milliseconds 200
    Glide (S 700) ($FY + (S 40)) (EdgeX $side) ($FY + (S 40)) 6 12
    Glide (EdgeX $side) ($FY + (S 40)) (S 700) ($FY + (S 44)) 6 12
    Start-Sleep -Milliseconds 900
    Check "A $side the pointer crossing the strip opens nothing" ((At 工作) -eq $strip) "window $(At 工作)"
    HoverStrip $side ($FY + (S 44))
    Check "A $side a rest low on the strip opens the fence to its own size, beside the strip" ((At 工作) -eq $open) "window $(At 工作), wanted $open"
    Check "A $side the strip stays where it was meanwhile" ((StandIns) -eq $strip) "strip $(StandIns), wanted $strip"
    $j = FenceGet 工作
    Check "A $side opened by the pointer it is still a rolled fence, saved where it was" ($j.rolledUp -and (Saved 工作) -eq $saved) "rolled=$($j.rolledUp) saved $(Saved 工作)"
    $pt = IconPt 工作 '会议记录'
    [G]::Click($pt[0], $pt[1]); Start-Sleep -Milliseconds 500
    $sel = DumpVal (DumpOf 工作 3) 'selected'
    Check "A $side a click on an icon of the open fence selects it" ($sel -eq '1') "selected=$sel"
    Shot "A-$side-open"
    Away
    Check "A $side the pointer gone, it is the strip again" ((At 工作) -eq $strip -and (Saved 工作) -eq $saved -and -not (StandIns)) "window $(At 工作) saved $(Saved 工作), another strip '$(StandIns)'"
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
  [G]::Click((EdgeX right), $FY + (S 44)); Start-Sleep -Milliseconds 900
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
  Check 'C dragged off the edge it is an ordinary fence and stays open where it was let go' (-not $j.dock -and -not $j.rolledUp -and ($w.R - $w.L) -eq $FW -and ($w.B - $w.T) -eq $FH -and [math]::Abs($w.L - (S 422)) -le (S 12)) "dock=$($j.dock) rolled=$($j.rolledUp) window $(At 工作)"
  [G]::Click($w.L + (S 150), $w.T + (S 18)); Start-Sleep -Milliseconds 500
  Chord 0x11 0x5A; Start-Sleep -Milliseconds 900; Away
  Check 'C Ctrl+Z puts it back at the edge, docked' ((At 工作) -eq (StripAt left $y2) -and (FenceGet 工作).dock -eq 'left') "window $(At 工作) dock=$((FenceGet 工作).dock)"
  HoverStrip left ($y2 + (S 40))
  DragTo (S 120) ($y2 + (S 18)) ($work.Right - $FW + (S 96)) ($y2 + (S 18)) 25; Away
  Check 'C let go at the other side edge it is docked there' ((FenceGet 工作).dock -eq 'right' -and (At 工作) -eq (StripAt right $y2)) "dock=$((FenceGet 工作).dock) window $(At 工作)"
  # Held by the left part of its title, the fence hangs over the edge when the pointer is there.
  Pf fence set 工作 dock left | Out-Null; Start-Sleep -Milliseconds 1100; Away
  HoverStrip left ($y2 + (S 40))
  DragTo (S 80) ($y2 + (S 18)) ($work.Right - 3) ($y2 + (S 18)) 25; Away
  Check 'C let go with the pointer at that edge as well, the fence hanging over it' ((FenceGet 工作).dock -eq 'right' -and (At 工作) -eq (StripAt right $y2)) "dock=$((FenceGet 工作).dock) window $(At 工作)"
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
  Check 'C made wider by its free edge it opens to the new width, still beside the strip' ($w2.R -eq ($work.Right - (S 22)) -and ($w2.R - $w2.L) -gt ($FW + (S 10))) "window $(At 工作), before $($w.R - $w.L) wide"
  Away
  Case 'C locked'
  Pf fence set 工作 locked true | Out-Null
  HoverStrip right ($y2 + (S 40))
  $was = At 工作
  DragTo ($w2.L + (S 120)) ($w2.T + (S 18)) ($w2.L - (S 300)) ($w2.T + (S 18)); Away
  Check 'C locked it opens and closes, and a drag of its title leaves it docked' ((FenceGet 工作).dock -eq 'right' -and $was -match "^$($w2.L)," -and (At 工作) -eq (StripAt right $y2)) "open $was then $(At 工作) dock=$((FenceGet 工作).dock)"
  Pf fence set 工作 locked false | Out-Null
  Pf fence resize 工作 --w (S 280) | Out-Null; Start-Sleep -Milliseconds 600
  $j = FenceGet 工作
  Check 'C made narrower by the command line it keeps to its edge of the screen, docked' ($j.dock -eq 'right' -and ($j.rect.x + $j.rect.w) -eq $work.Right -and $j.rect.w -eq (S 280) -and (At 工作) -eq (StripAt right $y2)) "dock=$($j.dock) rect $(Saved 工作) window $(At 工作)"
  Pf fence resize 工作 --w $FW | Out-Null
}

if ($Part -match 'D') {
  Case 'D files'
  FreshWork; Dock 工作 left
  $src = IconPt 照片 '合影'
  # Let go on the strip before it opens.
  DragTo $src[0] $src[1] (EdgeX left) ($FY + (S 40)) 8; Away
  Check 'D a file let go on the strip is in the fence' ((ItemFence '合影') -eq '工作') "in $(ItemFence '合影')"
  Check 'D and the fence is its strip again' ((At 工作) -eq (StripAt left $FY)) "window $(At 工作)"
  Pf item move '合影.jpg' --to 照片 | Out-Null; Start-Sleep -Milliseconds 600
  $src = IconPt 照片 '合影'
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
  # (The change comes while the fence still opens. It kept the width of the strip then: 20 px on the screen, 64 saved.)
  $w = @(foreach ($i in 1..3) { Pf fence set 照片 dock none | Out-Null; Pf fence set 照片 tint '"#2b88d8"' | Out-Null; Start-Sleep -Milliseconds 1100; $q = Rect (FWin 照片); "$($q.R - $q.L)/$((FenceGet 照片).rect.w)"; Pf fence set 照片 tint null | Out-Null; Dock 照片 left })
  Check 'E no longer docked and changed in one breath, a fence has its width again' (($w | Select-Object -Unique) -eq "$(S 260)/$(S 260)") "$($w -join ', '), wanted $(S 260)"
  Away; $a = Rect (FWin 工作)
  Case 'E at the lower end of the edge'
  HoverStrip left ($a.T + (S 40))
  DragTo (S 120) ($a.T + (S 18)) (S 120) ($work.Bottom - (S 60)); Away
  $a = Rect (FWin 工作)
  Check 'E let go at the bottom of the screen its strip rests there' ($a.L -eq 0 -and [math]::Abs($a.T - ($work.Bottom - (S 78))) -le (S 12) -and $a.B -le $work.Bottom) "$(At 工作)"
  HoverStrip left ($a.T + (S 24))
  Check 'E and the fence opens as much higher as it needs' ((At 工作) -eq (OpenAt left ($work.Bottom - $FH) $FW $FH) -and (StandIns) -eq "$($a.L),$($a.T),$($a.R - $a.L),$($a.B - $a.T)") "window $(At 工作), strip $(StandIns)"
  Away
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
  Check 'G after a restart the strip is where it was' ((At 工作) -eq (StripAt right $FY) -and (Saved 工作) -eq (SavedAt right $FY $FW $FH)) "window $(At 工作) saved $(Saved 工作)"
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
    $strip = StripAt $side $FY; $open = OpenAt $side $FY $FW $FH; $saved = SavedAt $side $FY $FW $FH
    Pf fence roll 工作 | Out-Null; Start-Sleep -Milliseconds 900
    $w = Rect (FWin 工作); $rowW = $w.R - $w.L
    Check "I $side not docked, it rolls up to a row as wide as its title" ($rowW -gt $StripW -and $rowW -lt $FW) "window $(At 工作)"
    Dock 工作 $side; Away
    Check "I $side docked from that row it is the strip, saved at its full size" ((At 工作) -eq $strip -and (Saved 工作) -eq $saved) "window $(At 工作), wanted $strip; saved $(Saved 工作), wanted $saved"
    HoverStrip $side ($FY + (S 40)); $at = At 工作; Away
    Check "I $side the pointer opens it to its full size, and it is the strip again" ($at -eq $open -and (At 工作) -eq $strip) "open $at then $(At 工作)"
    Pf settings set rollUp.compactRolled false | Out-Null; Start-Sleep -Milliseconds 900; $off = At 工作
    Pf settings set rollUp.compactRolled true | Out-Null; Start-Sleep -Milliseconds 900
    Check "I $side the setting switched off and on leaves the strip alone" ($off -eq $strip -and (At 工作) -eq $strip -and (Saved 工作) -eq $saved) "off $off on $(At 工作) saved $(Saved 工作)"
    PfQuit; Start-Pf; Away
    Check "I $side after a restart it is the strip" ((At 工作) -eq $strip -and (Saved 工作) -eq $saved) "window $(At 工作) saved $(Saved 工作)"
    HoverStrip $side ($FY + (S 40)); $at = At 工作; Away
    Check "I $side and opens to its full size" ($at -eq $open) "open $at"
    Pf fence set 工作 dock none | Out-Null; Start-Sleep -Milliseconds 1200; $at = At 工作
    Pf fence roll 工作 | Out-Null; Start-Sleep -Milliseconds 900
    $w = Rect (FWin 工作)
    $edge = if ($side -eq 'left') { $w.L -eq (S 22) } else { $w.R -eq ($work.Right - (S 22)) }
    Check "I $side no longer docked it opens there and rolls up to the row again, at the same side" ($at -eq $open -and ($w.R - $w.L) -eq $rowW -and $edge) "open $at row $(At 工作), a row was $rowW wide"
    Pf fence unroll 工作 | Out-Null; Start-Sleep -Milliseconds 900
    Check "I $side and opens from the row where it was" ((At 工作) -eq $open -and (Saved 工作) -eq $open) "window $(At 工作) saved $(Saved 工作)"
  }
  Pf settings set rollUp.compactRolled false | Out-Null; Start-Sleep -Milliseconds 700
}

if ($Part -match 'J') {
  Case 'J names on the strips'
  Pf fence set 照片 dock none 2>$null | Out-Null; Pf fence unroll 照片 2>$null | Out-Null
  FreshWork; Dock 工作 left
  Pf fence move 照片 --x (S 950) --y ($FY + (S 52)) | Out-Null; Dock 照片 left; Away
  $a = Rect (FWin 工作); $b = Rect (FWin 照片)
  $long = '二零二七年春季产品发布会现场资料与分工'
  Pf fence rename 工作 $long | Out-Null; Start-Sleep -Milliseconds 1200
  $a2 = Rect (FWin $long); $b2 = Rect (FWin 照片)
  Check 'J a long name makes its strip higher, to the longest a strip gets, and the next one moves down' (($a2.B - $a2.T) -eq (S 140) -and ($a2.R - $a2.L) -eq $StripW -and $b2.T -ge $a2.B -and ($b2.B - $b2.T) -eq $StripH) "$(At $long) and $(At 照片), before $($a.B - $a.T) high and at $($b.T)"
  Pf fence rename $long 'Reading list' | Out-Null; Start-Sleep -Milliseconds 1000
  $a3 = Rect (FWin 'Reading list')
  Check 'J a Latin name lies along the strip, which is as high as it is long' (($a3.B - $a3.T) -gt (S 60) -and ($a3.B - $a3.T) -lt (S 110)) "$(At 'Reading list')"
  Shot 'J-names'
  Pf fence rename 'Reading list' 工作 | Out-Null; Start-Sleep -Milliseconds 900
  Case 'J from one strip to the next'
  $a = Rect (FWin 工作); $b = Rect (FWin 照片)
  HoverStrip left ([int](($a.T + $a.B) / 2))
  $one = At 工作
  [G]::MoveTo((S 8), $b.B + (S 40)); Start-Sleep -Milliseconds 1200
  Check 'J the pointer at the edge beside the open fence, below the strips, keeps it open' ($one -match "^$(S 22)," -and (At 工作) -eq $one) "$one, then $(At 工作)"
  [G]::MoveTo((S 8), [int](($a.T + $a.B) / 2)); Start-Sleep -Milliseconds 200
  $h1 = FWin 工作; $h2 = FWin 照片; $none = 0; $seen = 0; $clock = [Diagnostics.Stopwatch]::StartNew()
  Glide (S 8) ([int](($a.T + $a.B) / 2)) (S 8) ([int](($b.T + $b.B) / 2)) 5 14
  while ($clock.ElapsedMilliseconds -lt 520) { $seen++; if ((Rect $h1).L -eq 0 -and (Rect $h2).L -eq 0) { $none++ } }
  # The stand-in of the first one stays 40 ms longer than its window needs to the edge.
  for ($i = 0; $i -lt 12 -and (StandIns) -match ' '; $i++) { Start-Sleep -Milliseconds 25 }
  $wa = At 工作; $wb = At 照片; $st = StandIns
  Check 'J with one open the next one opens as soon as the pointer is on its strip, and the first is its strip again' ($one -match "^$(S 22)," -and $wa -eq "0,$($a.T),$StripW,$($a.B - $a.T)" -and $wb -match "^$(S 22)," -and $st -eq "0,$($b.T),$StripW,$($b.B - $b.T)") "first $one, then $wa and $wb, strip $st"
  Check 'J one of the two is there all the while' ($seen -gt 20 -and $none -eq 0) "$none of $seen readings with neither"
  Glide (S 8) ([int](($b.T + $b.B) / 2)) (S 120) ($b.T + (S 100)) 6 20; Start-Sleep -Milliseconds 1200
  Check 'J from its strip into the open fence it stays open' ((At 照片) -eq $wb) "$(At 照片)"
  Away
  Check 'J and both are strips again' ((At 照片) -eq "0,$($b.T),$StripW,$($b.B - $b.T)" -and (At 工作) -eq "0,$($a.T),$StripW,$($a.B - $a.T)" -and -not (StandIns)) "$(At 工作) $(At 照片) '$(StandIns)'"
  Case 'J a letter typed in a docked fence that the pointer opened'
  HoverStrip left ([int](($a.T + $a.B) / 2))
  $pt = IconPt 工作 '会议记录'; [G]::Click($pt[0], $pt[1]); Start-Sleep -Milliseconds 500; [G]::Press(0x41); Start-Sleep -Milliseconds 700
  $box = FilterBoxOpen; $one = At 工作; Shot 'J-filter'
  Away; $kept = At 工作
  [G]::MoveTo((S 8), [int](($b.T + $b.B) / 2)); Start-Sleep -Milliseconds 40; [G]::MoveTo((S 8), [int](($b.T + $b.B) / 2) + 1); Start-Sleep -Milliseconds 1200
  Check 'J the fence with the filter box stays open when the pointer leaves it and when it comes to another strip' ($box -and $one -match "^$(S 22)," -and $kept -eq $one -and (At 工作) -eq $one) "box=$box $one, left $kept, on the next strip $(At 工作)"
  [G]::Press(0x1B); Start-Sleep -Milliseconds 400; [G]::Press(0x1B); Start-Sleep -Milliseconds 400; [G]::Click((S 700), (S 700)); Start-Sleep -Milliseconds 400; Away
  Check 'J with the filter gone both are strips again' (-not (FilterBoxOpen) -and (At 工作) -match '^0,' -and (At 照片) -match '^0,') "box=$(FilterBoxOpen) $(At 工作) $(At 照片)"
  Case 'J the strip of an open fence'
  $y = [int](($a.T + $a.B) / 2)
  HoverStrip left $y; [G]::Click((S 8), $y); Start-Sleep -Milliseconds 500; Away
  Check 'J a click on it keeps the fence open' ((At 工作) -match "^$(S 22)," -and -not (FenceGet 工作).rolledUp) "$(At 工作) rolled=$((FenceGet 工作).rolledUp)"
  [G]::RClick((S 8), $y); $m = MenuWin 6; $texts = MenuTexts $m
  Check 'J a right-click on it opens the fence''s menu' ($texts -match '栅栏选项') $texts
  [G]::Press(0x1B); Start-Sleep -Milliseconds 300; [G]::Press(0x1B); Start-Sleep -Milliseconds 500
  Pf item move '合影.jpg' --to inbox 2>$null | Out-Null; Start-Sleep -Milliseconds 900
  $src = IconPt 工作 '会议记录'
  DragTo $src[0] $src[1] (S 8) ([int](($b.T + $b.B) / 2)) 10; Away
  Check 'J a file from the open fence let go on the next strip is in that fence' ((ItemFence '会议记录') -eq '照片') "in $(ItemFence '会议记录')"
  Pf item move '会议记录.txt' --to 工作 | Out-Null; Start-Sleep -Milliseconds 500
  [G]::Click((S 8), $y); Start-Sleep -Milliseconds 700; Away
  Check 'J another click on it rolls the fence up' ((At 工作) -eq "0,$($a.T),$StripW,$($a.B - $a.T)") "$(At 工作)"
  Pf item move '合影.jpg' --to 照片 2>$null | Out-Null
}

if ($Part -match 'K') {
  Case 'K a window over the edge'
  Pf fence set 照片 dock none 2>$null | Out-Null; Pf fence unroll 照片 2>$null | Out-Null
  FreshWork; Dock 工作 left
  Pf fence move 照片 --x (S 950) --y ($FY + (S 80)) | Out-Null; Dock 照片 left; Away
  $a = Rect (FWin 工作); $b = Rect (FWin 照片); $y = [int](($a.T + $a.B) / 2); $y2 = [int](($b.T + $b.B) / 2)
  function Pad() { Start-Process notepad.exe -WindowStyle Maximized; Start-Sleep -Seconds 4 }
  function NoPad() { Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep -Seconds 1 }
  function ClassAt($x, $yy) { return [W]::RootClassAt($x, $yy) }
  function ToEdge($yy, $ms = 1300) { [G]::MoveTo((S 500), $yy); Start-Sleep -Milliseconds 200; Glide (S 500) $yy 0 $yy 8 14; Start-Sleep -Milliseconds $ms }
  Pad
  $over = ClassAt (S 8) $y
  ToEdge $y
  Check 'K the pointer at rest at the edge opens the fence in front of the window' ($over -notmatch 'PecoFence' -and (At 工作) -eq (OpenAt left $FY $FW $FH) -and (ClassAt (S 100) ($FY + (S 100))) -match 'PecoFence.Fence') "before $over, now $(At 工作), over it $(ClassAt (S 100) ($FY + (S 100)))"
  Check 'K with every strip of that edge' ((ClassAt (S 8) $y) -match 'DockStrip' -and (ClassAt (S 8) $y2) -match 'PecoFence.Fence') "$(ClassAt (S 8) $y), $(ClassAt (S 8) $y2)"
  Shot 'K-open'
  Glide 0 $y (S 8) $y2 5 14; Start-Sleep -Milliseconds 400
  Check 'K along the strips the next one opens, in front too' ((At 照片) -match "^$(S 22)," -and (ClassAt (S 100) ($b.T + (S 100))) -match 'PecoFence.Fence' -and (ClassAt (S 8) $y) -match 'PecoFence.Fence') "$(At 照片), over it $(ClassAt (S 100) ($b.T + (S 100))), first strip $(ClassAt (S 8) $y)"
  Away
  Check 'K the pointer gone, all are under the window again' ((ClassAt (S 8) $y) -notmatch 'PecoFence' -and (ClassAt (S 8) $y2) -notmatch 'PecoFence' -and (At 照片) -match '^0,') "$(ClassAt (S 8) $y), $(ClassAt (S 8) $y2)"
  # (The next checks with 0.4 s: at the default of 0.1 s the fence is there before a hand presses.)
  Pf settings set rollUp.dockWaitMs 400 | Out-Null; Start-Sleep -Milliseconds 500
  Case 'K presses at the edge'
  $fg = [L]::GetForegroundWindow()
  # A free place of the taskbar: in its middle Windows 11 has its buttons, and Task View (over the screen) took the click at the edge.
  [G]::Click($work.Right - (S 400), $work.Bottom + (S 10)); Start-Sleep -Milliseconds 500
  [G]::MoveTo((S 300), $y); Start-Sleep -Milliseconds 200; [G]::MoveTo(0, $y); Start-Sleep -Milliseconds 80; MDown; Nap 40; MUp; Start-Sleep -Milliseconds 1100
  Check 'K a click at the edge is the window''s, and opens nothing' ([L]::GetForegroundWindow() -eq $fg -and (At 工作) -match '^0,') "front $([L]::GetForegroundWindow()), the window $fg, $(At 工作)"
  [G]::MoveTo((S 500), (S 500)); Start-Sleep -Milliseconds 200; MDown; Glide (S 500) (S 500) 0 $y 10 14; Start-Sleep -Milliseconds 1200; $held = At 工作; MUp; Start-Sleep -Milliseconds 300
  Check 'K a pointer that comes with the button down opens nothing' ($held -match '^0,') $held
  Pf settings set rollUp.dockWaitMs 100 | Out-Null; Away
  Case 'K switched off'
  Pf fence set 工作 raiseOnHover false | Out-Null
  ToEdge $y
  Check 'K without 悬停展开时显示在窗口前面 nothing opens under a window' ((At 工作) -match '^0,' -and (ClassAt (S 8) $y) -notmatch 'PecoFence') "$(At 工作)"
  Pf fence set 工作 raiseOnHover true | Out-Null; Away
  Pf settings set rollUp.clickToExpand true | Out-Null; Start-Sleep -Milliseconds 300; ToEdge $y
  Check 'K nor with 单击标题时' ((At 工作) -match '^0,') "$(At 工作)"
  Pf settings set rollUp.clickToExpand false | Out-Null; Away
  NoPad
  Case 'K a full-screen program'
  $fs = Start-Process powershell.exe -ArgumentList '-NoProfile', '-Command', "Add-Type -AssemblyName System.Windows.Forms; `$f = New-Object Windows.Forms.Form; `$f.FormBorderStyle = 'None'; `$f.StartPosition = 'Manual'; `$f.Bounds = [Windows.Forms.Screen]::PrimaryScreen.Bounds; `$f.BackColor = 'Black'; [Windows.Forms.Application]::Run(`$f)" -PassThru
  Start-Sleep -Seconds 5; ToEdge $y
  Check 'K over a full-screen program nothing opens' ((At 工作) -match '^0,' -and (ClassAt (S 8) $y) -notmatch 'PecoFence') "$(At 工作), $(ClassAt (S 8) $y)"
  Stop-Process -Id $fs.Id -Force -ErrorAction SilentlyContinue; Start-Sleep -Seconds 3
  Case 'K a file to a covered edge'
  Pf fence set 照片 dock none | Out-Null; Start-Sleep -Milliseconds 900; Pf fence move 照片 --x (S 950) --y (S 420) | Out-Null; Start-Sleep -Milliseconds 500
  Start-Process notepad.exe; Start-Sleep -Seconds 4
  $np = @(Get-Process notepad | Where-Object { $_.MainWindowHandle -ne 0 })[0].MainWindowHandle
  [void][L]::MoveWindow($np, 0, 0, (S 700), (S 700), $true); Start-Sleep -Milliseconds 700
  $src = IconPt 照片 '合影'
  [G]::MoveTo($src[0], $src[1]); Start-Sleep -Milliseconds 200; MDown; Nap 200
  Glide $src[0] $src[1] 0 $y 14 25
  for ($i = 0; $i -lt 12; $i++) { [G]::MoveTo(0, $y + ($i % 2)); Nap 100 }
  $opened = At 工作; $cls = ClassAt (S 200) ($FY + (S 150))
  Glide 0 $y (S 200) ($FY + (S 150)) 8 25; Nap 300; MUp; Start-Sleep -Milliseconds 900; Away
  Check 'K a file held at the edge opens the fence in front of the window, and it takes the file' ($opened -eq (OpenAt left $FY $FW $FH) -and $cls -match 'PecoFence' -and (ItemFence '合影') -eq '工作') "$opened, over it $cls, file in $(ItemFence '合影')"
  Check 'K and it is under the window again' ((At 工作) -match '^0,' -and (ClassAt (S 8) $y) -notmatch 'PecoFence') "$(At 工作), $(ClassAt (S 8) $y)"
  NoPad
  Pf item move '合影.jpg' --to 照片 2>$null | Out-Null
}

if ($Part -match 'P') {
  Add-Type @'
using System; using System.Diagnostics; using System.Runtime.InteropServices; using System.Threading;
public static class Ps {
  [StructLayout(LayoutKind.Sequential)] struct RC { public int L, T, R, B; }
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RC r);
  [DllImport("user32.dll")] static extern void mouse_event(uint f, int dx, int dy, uint d, UIntPtr e);
  [DllImport("user32.dll")] static extern int GetSystemMetrics(int i);
  [DllImport("winmm.dll")] static extern uint timeBeginPeriod(uint ms);
  static void Put(double x, double y) { mouse_event(0x8001, (int)Math.Ceiling(x * 65536.0 / GetSystemMetrics(0)), (int)Math.Ceiling(y * 65536.0 / GetSystemMetrics(1)), 0, UIntPtr.Zero); }
  static int Wide(IntPtr h) { RC r; GetWindowRect(h, out r); return r.R - r.L; }
  // Along the points at so many px a second, a place every 8 ms; whether a window got wider than a strip on the way or in the ms after it.
  public static bool Pass(IntPtr[] hs, int strip, double v, int after, params int[] p) {
    timeBeginPeriod(1); bool seen = false; var w = Stopwatch.StartNew();
    for (int k = 0; k + 3 < p.Length; k += 2) {
      double dx = p[k + 2] - p[k], dy = p[k + 3] - p[k + 1], len = Math.Sqrt(dx * dx + dy * dy), t0 = w.Elapsed.TotalSeconds;
      for (double g = 0; g < 1;) { g = Math.Min(1, (w.Elapsed.TotalSeconds - t0) * v / len); Put(p[k] + dx * g, p[k + 1] + dy * g); foreach (var h in hs) seen |= Wide(h) > strip + 1; Thread.Sleep(8); }
    }
    for (long e = w.ElapsedMilliseconds + after; w.ElapsedMilliseconds < e;) { foreach (var h in hs) seen |= Wide(h) > strip + 1; Thread.Sleep(5); }
    return seen;
  }
  [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(long p);
  [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr h, uint f);
  static IntPtr Over(int x, int y) { return GetAncestor(WindowFromPoint(((long)y << 32) | (uint)x), 2); }
  // The pointer comes to x, y, stays so many ms and goes to ax, ay: whether the fence opened meanwhile or in the
  // 500 ms after, or another window came to the place sx, sy.
  public static bool Leave(IntPtr h, int strip, int x, int y, int stay, int ax, int ay, int sx, int sy) {
    timeBeginPeriod(1); Put(ax, ay); Thread.Sleep(400); IntPtr was = Over(sx, sy); bool seen = false, gone = false;
    Put(x, y); var w = Stopwatch.StartNew();
    while (w.ElapsedMilliseconds < stay + 500) {
      if (!gone && w.ElapsedMilliseconds >= stay) { Put(ax, ay); gone = true; }
      seen |= Wide(h) > strip + 1 || Over(sx, sy) != was; Thread.Sleep(1);
    }
    return seen;
  }
  // The pointer comes to x, y and rests: ms until the window is wider than a strip, -1 when it is not within the time.
  public static int Opens(IntPtr h, int strip, int x, int y, int within) {
    timeBeginPeriod(1); Put(x, y); var w = Stopwatch.StartNew();
    while (w.ElapsedMilliseconds < within) { if (Wide(h) > strip + 1) return (int)w.ElapsedMilliseconds; Thread.Sleep(2); }
    return -1;
  }
}
'@
  Case 'P the waits'
  Pf fence set 照片 dock none 2>$null | Out-Null; Pf fence unroll 照片 2>$null | Out-Null
  FreshWork; Dock 工作 left
  Pf fence move 照片 --x (S 950) --y $FY | Out-Null; Dock 照片 right; Away
  $y = $FY + (S 24); $h1 = FWin 工作; $h2 = FWin 照片; $r = $work.Right
  # (From the program's log: ms from the end of the rest to the first and to the last frame of the slide.)
  function Frames() { if (@(PfLogAll | Where-Object { $_ -match 'docked fence open' })[-1] -match 'first_frame_ms=(\d+) last_frame_ms=(\d+)') { return @([int]$Matches[1], [int]$Matches[2]) }; return @(-1, -1) }
  foreach ($w in @(100, 100), @(400, 300), @(1000, 200)) {
    if ($w[0] -ne 100) { Pf settings set rollUp.dockWaitMs $w[0] | Out-Null; Pf settings set rollUp.dockSlideMs $w[1] | Out-Null; Away }
    [G]::MoveTo((S 300), $y); Start-Sleep -Milliseconds 1300
    $ms = [Ps]::Opens($h1, $StripW, (S 8), $y, 2500); Start-Sleep -Milliseconds 500; $f = Frames; Away
    Check "P the fence comes $($w[0]) ms after the pointer stopped, and slides for $($w[1]) ms" ($ms -ge $w[0] - 25 -and $ms -le $w[0] + 90 -and [Math]::Abs($f[1] - $f[0] - $w[1] - 25) -le 45) "$ms ms; first frame $($f[0]) ms and last frame $($f[1]) ms after the rest"
  }
  Pf settings set rollUp.dockWaitMs 100 | Out-Null; Pf settings set rollUp.dockSlideMs 100 | Out-Null; Away
  # What was seen of a pointer that leaves in the last frames of the wait: 'at 60 ms, ...', '' when nothing.
  function Left($h, $x, $ax, $sx, $sy) { return (@(foreach ($s in 60, 75, 90, 97) { foreach ($i in 1..3) { if ([Ps]::Leave($h, $StripW, $x, $y, $s, $ax, ($y + (S 40)), $sx, $sy)) { "$s ms" } } }) -join ', ') }
  Case 'P leaving before the wait is over, the strips in sight'
  $a = Left $h1 (S 8) (S 480) (S 120) ($FY + (S 100)); $b = Left $h2 ($r - (S 8)) ($r - (S 480)) ($r - (S 120)) ($FY + (S 100)); Away
  Check 'P a pointer that leaves 60 to 97 ms after it came sees nothing of the fence, at both edges' (-not $a -and -not $b -and -not (StandIns)) "left '$a', right '$b', strips beside a fence '$(StandIns)'"
  Case 'P passing by, the strips in sight'
  foreach ($v in 300, 900, 2500) {
    Start-Sleep -Milliseconds 1200
    $a = [Ps]::Pass(@($h1), $StripW, (S $v), 500, (S 8), (S 20), (S 8), (S 420), (S 400), (S 420)); Away
    # (Six times: the quick ones opened it until the timer looked where the pointer is; Windows tells nothing of a pointer that is gone again.)
    $b = @(1..6 | Where-Object { [Ps]::Pass(@($h1), $StripW, (S $v), 500, (S 500), $y, 0, $y, (S 500), ($y + (S 60))) }).Count; Away
    $c = [Ps]::Pass(@($h2), $StripW, (S $v), 500, ($r - (S 8)), (S 20), ($r - (S 8)), (S 420), ($r - (S 400)), (S 420)); Away
    Check "P at $v px a second nothing opens, along either edge or six times to the edge and back" (-not $a -and $b -eq 0 -and -not $c) "along the left $a, there and back $b of 6, along the right $c"
  }
  Case 'P passing by, a window over them'
  $long = Join-Path $env:TEMP 'side-dock long.txt'; Set-Content -LiteralPath $long (1..3000 | ForEach-Object { "line $_" }) -Encoding ASCII
  Start-Process notepad.exe "`"$long`"" -WindowStyle Maximized; Start-Sleep -Seconds 4
  $np = @(Get-Process notepad | Where-Object { $_.MainWindowHandle -ne 0 })[0].MainWindowHandle
  $ed = [Sdp]::FindWindowExW($np, [IntPtr]::Zero, 'Edit', [NullString]::Value)
  function Line0() { return [int][Sdp]::SendMessageW($ed, 0xCE, [IntPtr]::Zero, [IntPtr]::Zero) }
  foreach ($v in 300, 900, 2500) {
    $a = [Ps]::Pass(@($h1), $StripW, (S $v), 500, 0, (S 80), 0, (S 420), (S 400), (S 420)); Away
    $b = [Ps]::Pass(@($h2), $StripW, (S $v), 500, ($r - 1), (S 80), ($r - 1), (S 420), ($r - (S 400)), (S 420)); Away
    $c = [Ps]::Pass(@($h2), $StripW, (S $v), 500, ($r - (S 500)), $y, ($r - 1), $y, ($r - (S 500)), ($y + (S 60))); Away
    Check "P at $v px a second nothing opens under a window either" (-not $a -and -not $b -and -not $c) "along the left $a, along the right $b, there and back $c"
  }
  Case 'P leaving before the wait is over, a window over them'
  $a = Left $h1 0 (S 480) (S 8) $y; $b = Left $h2 ($r - 1) ($r - (S 480)) ($r - (S 8)) $y; Away
  Check 'P under a window neither the fence nor a strip is seen then, at both edges' (-not $a -and -not $b) "left '$a', right '$b'"
  $a = [Ps]::Opens($h1, $StripW, 0, $y, 2500); Away; $b = [Ps]::Opens($h2, $StripW, ($r - 1), $y, 2500); Away
  Check 'P under a window the fence comes after the same 100 ms at the left edge, after 250 ms at the right one' ($a -ge 75 -and $a -le 200 -and $b -ge 245 -and $b -le 370) "left $a ms, right $b ms"
  Case 'P the scroll bar under the edge'
  # The pointer is thrown to the edge at the height of the strip, waits, and presses there.
  foreach ($p in 60, 120, 180) {
    [void][Sdp]::SendMessageW($ed, 0xB6, [IntPtr]::Zero, [IntPtr](-5000)); Away
    $came = [Ps]::Pass(@($h2), $StripW, (S 3000), $p, ($r - (S 400)), ($y + (S 200)), ($r - 1), $y)
    MDown; Nap 60; MUp; Start-Sleep -Milliseconds 700; $l = Line0; $o = At 照片
    Check "P pressed $p ms after it came: the scroll bar scrolls and nothing opens" ($l -gt 0 -and -not $came -and $o -match "^$($r - $StripW),") "first line $l, 照片 $o"
    Away; if (-not ((At 照片) -match "^$($r - $StripW),")) { Pf fence roll 照片 | Out-Null; Start-Sleep -Milliseconds 700 }
  }
  Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep -Seconds 1; Remove-Item -LiteralPath $long -ErrorAction SilentlyContinue
}

if ($Part -match 'R') {
  Case 'R sixty pictures and a folder on another drive'
  $many = 'C:\pf\run\side-dock-60'; $few = 'C:\pf\run\side-dock-few'; New-Item -ItemType Directory -Force $many, $few | Out-Null
  Add-Type -AssemblyName System.Drawing
  function Pic($p, $k) { $b = New-Object Drawing.Bitmap 160, 120; $g = [Drawing.Graphics]::FromImage($b); $g.Clear([Drawing.Color]::FromArgb(40 + ($k * 53) % 200, 40 + ($k * 31) % 200, 40 + ($k * 71) % 200)); $g.Dispose(); $b.Save($p, [Drawing.Imaging.ImageFormat]::Png); $b.Dispose() }
  1..60 | ForEach-Object { Pic "$many\picture $_.png" $_ }; 1..5 | ForEach-Object { Pic "$few\far $_.png" ($_ + 100) }
  # (Q: stands for a drive that goes. PecoFence knows the folder behind it, on C:. --var Far=R:\ takes a real other
  # drive, one that an administrator attached to the box, and checks that nothing is read from it before.)
  if ($Far) { Copy-Item "$few\*.png" $Far; $FarDir = $Far } else { cmd /c "subst Q: $few"; $FarDir = 'Q:\' }
  FreshWork; Pf fence set 照片 dock none 2>$null | Out-Null; Pf fence unroll 照片 2>$null | Out-Null
  Pf fence create --portal $many --title 很多 --rect "$(S 400),$(S 60),$(S 800),$(S 680)" | Out-Null; Pf fence create --portal $FarDir --title 远处 --rect "$(S 900),$(S 500),$(S 340),$(S 200)" | Out-Null; Start-Sleep -Seconds 1
  Dock 很多 left; Dock 远处 right; Away
  # How many icons were read since the start, from the log. How the fence of that name opens the first time: that number before and after.
  function IconsRead() { $n = 0; PfLogAll | ForEach-Object { if ($_ -match 'icons extracted.* ok=(\d+)') { $n += [int]$Matches[1] } }; return $n }
  function First($t, $side) {
    $w = Rect (FWin $t); $a = IconsRead; [G]::MoveTo((EdgeX $side), [int](($w.T + $w.B) / 2)); Start-Sleep -Milliseconds 260; Shot "R-$side-open"; Start-Sleep -Milliseconds 1200
    $r = @($a, (IconsRead), (At $t)); Away; return $r
  }
  function Again() { PfQuit; Start-Pf; Start-Sleep -Seconds 2; $p = @(Get-Process pecofence)[0]; Log "5 s after the start: $([int]($p.PrivateMemorySize64 / 1kb)) KB private, $(IconsRead) icons read" }
  $before = IconsRead; Again; $a = First 很多 left; $p = @(Get-Process pecofence)[0]; Log "after the first opening: $([int]($p.PrivateMemorySize64 / 1kb)) KB private, $(IconsRead) icons read"
  Check 'R opened for the first time 5 s after a start, a fence of 60 pictures has all icons: none is read then' ($a[0] - $before -ge 50 -and $a[1] -eq $a[0] -and $a[2] -match "^$(S 22),") "read $($a[0] - $before) before it opened, $($a[1] - $a[0]) after; $($a[2])"
  $b = First 远处 right
  if ($Far) { Check 'R the icons of a folder on another drive are read when it opens, not before' ($b[1] - $b[0] -eq 5) "read $($b[1] - $b[0]) when it opened" }
  Case 'R the other drive is gone'
  if ($Far) { Remove-Item "$($Far)far *.png" } else { cmd /c 'subst Q: /d' }; $before = IconsRead; Again; $a = First 很多 left; $b = First 远处 right
  Check 'R with that drive gone the other fence has its icons all the same' ($a[0] - $before -ge 50 -and $a[1] -eq $a[0] -and $a[2] -match "^$(S 22),") "read $($a[0] - $before) before it opened, $($a[1] - $a[0]) after"
  Check 'R and the fence of the drive that is gone opens and closes' ($b[2] -notmatch "^$($work.Right - $StripW)," -and (At 远处) -match "^$($work.Right - $StripW),") "$($b[2]), then $(At 远处)"
  Pf fence delete 很多 2>$null | Out-Null; Pf fence delete 远处 2>$null | Out-Null; Start-Sleep -Milliseconds 800
  Remove-Item $many, $few -Recurse -Force -ErrorAction SilentlyContinue
}

if ($Part -match 'L') {
  Case 'L show desktop'
  Pf fence set 照片 dock none 2>$null | Out-Null; Pf fence unroll 照片 2>$null | Out-Null
  FreshWork; Dock 工作 left
  Pf fence move 照片 --x (S 950) --y (S 420) | Out-Null; Away
  $y = $FY + (S 24)
  Start-Process notepad.exe -WindowStyle Maximized; Start-Sleep -Seconds 4
  Chord 0x5B 0x44; Start-Sleep -Seconds 2
  Check 'L with Windows'' desktop shown the strip is there' ([W]::RootClassAt((S 8), $y) -match 'PecoFence.Fence') "$([W]::RootClassAt((S 8), $y))"
  HoverStrip left $y
  Check 'L and opens and keeps its strip' ((At 工作) -eq (OpenAt left $FY $FW $FH) -and [W]::RootClassAt((S 100), $FY + (S 100)) -match 'PecoFence.Fence' -and [W]::RootClassAt((S 8), $y) -match 'DockStrip') "$(At 工作), over it $([W]::RootClassAt((S 100), $FY + (S 100))), strip $([W]::RootClassAt((S 8), $y))"
  Away
  Check 'L and closes' ((At 工作) -eq (StripAt left $FY)) "$(At 工作)"
  [void](DesktopBack 'after part L'); CloseWindows; Start-Sleep -Seconds 1
  Case 'L another virtual desktop'
  [G]::KeyDown(0x5B); [G]::KeyDown(0x11); [G]::Press(0x44); [G]::KeyUp(0x11); [G]::KeyUp(0x5B); Start-Sleep -Seconds 3
  HoverStrip left $y; $there = At 工作; Away
  Check 'L on another virtual desktop it opens as well' ($there -eq (OpenAt left $FY $FW $FH) -and (At 工作) -eq (StripAt left $FY)) "$there then $(At 工作)"
  Pf fence set 工作 virtualDesktops current | Out-Null; Start-Sleep -Seconds 1
  [G]::KeyDown(0x5B); [G]::KeyDown(0x11); [G]::Press(0x25); [G]::KeyUp(0x11); [G]::KeyUp(0x5B); Start-Sleep -Seconds 3
  $vis = [G]::IsWindowVisible((FWin 工作)); [G]::MoveTo((S 400), $y); Start-Sleep -Milliseconds 200; [G]::MoveTo(0, $y); Start-Sleep -Milliseconds 1200
  Check 'L where it does not belong nothing is at the edge' (-not $vis -and -not [G]::IsWindowVisible((FWin 工作)) -and -not (StandIns)) "visible $vis, then $([G]::IsWindowVisible((FWin 工作))), strip '$(StandIns)'"
  Away; Pf fence set 工作 virtualDesktops all | Out-Null; Start-Sleep -Seconds 1; VdOnlyOne; Start-Sleep -Seconds 2
  Check 'L and shown everywhere again it is back' ([G]::IsWindowVisible((FWin 工作)) -and (At 工作) -eq (StripAt left $FY)) "$(At 工作)"
  Case 'L a group with a strip in it'
  $p = Rect (FWin 照片)
  $from = FreeSpot (S 700) (S 740)
  Pf fence move 照片 --x (S 200) --y (S 300) | Out-Null; Start-Sleep -Milliseconds 500
  # A rectangle on the bare desktop over both of them.
  [G]::MoveTo((S 520), (S 640)); Start-Sleep -Milliseconds 200; MDown; Nap 120; Glide (S 520) (S 640) (S 2) ($FY - (S 20)) 14 25; Nap 200; MUp; Start-Sleep -Milliseconds 700
  DragTo (S 330) (S 318) (S 730) (S 358) 20; Away
  $q = Rect (FWin 照片)
  Check 'L fences dragged together: the docked one keeps its strip at the edge' ((At 工作) -eq (StripAt left $FY) -and (FenceGet 工作).dock -eq 'left' -and $q.L -gt (S 500)) "工作 $(At 工作) dock=$((FenceGet 工作).dock), 照片 $(At 照片)"
  HoverStrip left $y
  Check 'L and it opens where it did' ((At 工作) -eq (OpenAt left $FY $FW $FH)) "$(At 工作)"
  [G]::Press(0x1B); Away
  Case 'L a taskbar that hides itself'
  Add-Type -Namespace Sd -Name Bar -MemberDefinition @'
[StructLayout(LayoutKind.Sequential)] public struct ABD { public int cb; public IntPtr hWnd; public uint msg, edge; public int L, T, R, B; public IntPtr lParam; }
[DllImport("shell32.dll")] static extern UIntPtr SHAppBarMessage(uint m, ref ABD d);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindowW(string c, string t);
public static void Hide(bool on) { var d = new ABD(); d.cb = Marshal.SizeOf(typeof(ABD)); d.hWnd = FindWindowW("Shell_TrayWnd", null); d.lParam = (IntPtr)(on ? 1 : 2); SHAppBarMessage(10, ref d); }
'@
  [Sd.Bar]::Hide($true); Start-Sleep -Seconds 4
  $work = WorkNow
  HoverStrip left $y
  $open = At 工作
  DragTo (S 120) ($FY + (S 18)) (S 120) ($work.Bottom - (S 40)); Away
  $a = Rect (FWin 工作)
  HoverStrip left ([int](($a.T + $a.B) / 2))
  $o = Rect (FWin 工作)
  Check 'L with the taskbar hidden the strip can rest at the very bottom, and the fence opens above it' ($open -eq (OpenAt left $FY $FW $FH) -and $a.B -le $work.Bottom -and $a.T -gt ($work.Bottom - (S 80)) -and $o.B -le $work.Bottom -and ($o.B - $o.T) -eq $FH) "opened $open; strip $($a.T) to $($a.B), open $($o.T) to $($o.B), screen to $($work.Bottom)"
  Away; [Sd.Bar]::Hide($false); Start-Sleep -Seconds 4
  $work = WorkNow; $a = Rect (FWin 工作)
  Check 'L and with the taskbar back it stands above it' ($a.L -eq 0 -and $a.B -le $work.Bottom -and ($a.B - $a.T) -eq $StripH) "strip $($a.T) to $($a.B), work area to $($work.Bottom)"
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
    $a = Rect (FWin 工作); $b = Rect (FWin 照片); $sw = [int](20 * $to[1] / 100)
    Check "H at $($to[0]) both strips lie at their edges" ($a.R -eq $wa.Right -and ($a.R - $a.L) -eq $sw -and $b.L -eq 0 -and ($b.R - $b.L) -eq $sw) "right $(At 工作), left $(At 照片), work area $($wa.Width) wide"
    [G]::MoveTo($wa.Right - 6, $a.T + 30); Start-Sleep -Milliseconds 120; [G]::MoveTo($wa.Right - 6, $a.T + 32); Start-Sleep -Milliseconds 1300
    $o = Rect (FWin 工作)
    Check "H at $($to[0]) it opens from there, on the screen" ($o.R -eq ($wa.Right - [int](22 * $to[1] / 100)) -and ($o.R - $o.L) -eq [int]($FW / $Zoom * $to[1] / 100) -and $o.B -le $wa.Bottom) "open $(At 工作)"
    [G]::MoveTo([int]($wa.Width / 2), $wa.Bottom - 40); Start-Sleep -Milliseconds 1300
  }
  Check 'H back at the first one both are where they were' ("$(At 工作) $(At 照片)" -eq $before) "$before then $(At 工作) $(At 照片)"
  # PecoFence keeps for each resolution where a fence is and whether it is rolled up. Up to 2026-12-24 a fence docked at
  # one resolution stood open beside its strip at another where it was open last, and one no longer docked came rolled up.
  Case 'H docked at one resolution, not at another'
  function Size($to) { Set-Content C:\pf\resize-want.txt $to -Encoding ASCII; for ($k = 0; $k -lt 150 -and (Test-Path C:\pf\resize-want.txt); $k++) { Start-Sleep -Seconds 1 }; Start-Sleep -Seconds 4; Away; $j = FenceGet 工作; $script:q = Rect (FWin 工作); $script:wa = WorkNow; return "$to $(At 工作) dock=$($j.dock) rolled=$($j.rolledUp)" }
  $base = "$(S 1600)x$(S 900)@$Scale"
  Pf fence set 照片 dock none | Out-Null; FreshWork; $open = At 工作
  $n = Size '1280x720'
  Check 'H no longer docked at one resolution, a fence is open at the other one too' ($n -match 'dock= rolled=False' -and ($q.R - $q.L) -eq [int]($FW / $Zoom) -and ($q.B - $q.T) -eq [int]($FH / $Zoom)) "before $open, then $n"
  Pf fence unroll 工作 2>$null | Out-Null; Start-Sleep -Milliseconds 700
  [void](Size $base); Dock 工作 right; $strip = At 工作
  $n = Size '1280x720'
  Check 'H docked at one resolution, it shows its strip at the other one too, where it was open' ($n -match 'dock=right rolled=True' -and $q.R -eq $wa.Right -and ($q.R - $q.L) -eq 20) "before $strip, then $n"
  $n = Size $base
  Check 'H and it is back where it was' ((At 工作) -eq $strip) "$n, before $strip"
}

Case 'end'
[Anim]::Set($AnimWas)
if (PfAlive) { PfQuit }
if ($Scale -ne 100) {
  Set-Content C:\pf\resize-want.txt '1600x900' -Encoding ASCII
  for ($k = 0; $k -lt 150 -and (Test-Path C:\pf\resize-want.txt); $k++) { Start-Sleep -Seconds 1 }
}
