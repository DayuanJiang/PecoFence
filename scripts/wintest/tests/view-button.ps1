# The view button of a fence's title row (GitHub #310 by Huahddd: 「折叠箭头旁边能否增加切换列表和图标显示的小选项」): a small
# button beside the roll arrow, shown while the pointer is over the fence, that switches the fence between icons
# and a list. It takes only room that is free in the row: nothing in the row is laid out for it.
#   A  the pointer brings it (on the title row and among the icons), it goes when the pointer leaves
#   B  a click makes the list, the next one icons again; a double-click changes the view once; its tip names the view
#   C  from 详细信息 a click goes to icons (the button never selects 详细信息)
#   D  none where the row has no room: a long name in a narrow fence, tabs that fill the row; a row of two tabs has one,
#      and it acts on the tab that shows
#   E  none in a rolled-up fence (also while a hover holds it open), in a note, with 隐藏数量和箭头
#   F  a locked fence has it before its lock; a press on it that becomes a drag moves the fence, as a press on the arrow
#   G  a name aligned at the right stands where the button would (none); a centred name leaves room
#   H  a fence opened by a click or double-click on its title, the pointer at rest where the button stands: the
#      button waits until the pointer has moved, so the next click there is the title's (the fence rolls up)
# Pictures of every state are kept as crops (shots\vb-*.png) and one clip (rec-vb-click).
# --var Scale=150 (free-placement.sh --part ABCDEFGH --steps view-button.ps1 --var Scale=150), --var Dark=1,
# --var Style=liquidGlass, --var Wall=dark (Windows' dark wallpaper under the fences). Release build.
# The released 0.5.6 has no such button: the checks that click it fail there.
if (-not $Scale) { $Scale = 100 }
if (-not $Part) { $Part = 'ABCDEFGH' }
if (-not $Style) { $Style = 'fluent' }
$Q = [int]$Scale / 100
function S($v) { return [int]($v * $Q) }
function FWin($t) { return [G]::FindWindowW('PecoFence.Fence', $t) }
function SaveCrop($name, $x, $y, $w, $h) { $b = Crop $name $x $y $w $h; $b.Dispose() }
# A fence's window with a margin around it.
function FenceCrop($name, $title, $extra = 0) { $r = Rect (FWin $title); SaveCrop "vb-$name" ($r.L - (S 16)) ($r.T - (S 16)) ($r.R - $r.L + (S 32) + (S $extra)) ($r.B - $r.T + (S 32)) }
function Layout($title) { return "$((FenceGet $title).layout)" }
# The button's middle: 50 DIP left of the fence's right edge (66 with a lock), in the middle of the title row.
function ButtonPt($title, $lock = $false) { $r = Rect (FWin $title); return @(($r.R - (S $(if ($lock) { 66 } else { 50 }))), ($r.T + (S 18))) }
function Over($x, $y) { [G]::MoveTo($x - 3, $y); Start-Sleep -Milliseconds 150; [G]::MoveTo($x, $y); Start-Sleep -Milliseconds 500 }
function Away() { ParkMouse (S 1450) (S 800); Start-Sleep -Milliseconds 700 }
function Files($fence, $names) {
  foreach ($n in $names) { DeskFile $n | Out-Null }
  Start-Sleep -Seconds 2
  foreach ($n in $names) { Pf item move $n --to $fence 2>$null | Out-Null }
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
[G]::SystemParametersInfoW(0x25, 1, [NullString]::Value, 3) | Out-Null
if ($Wall -eq 'dark') { [G]::SystemParametersInfoW(0x14, 0, 'C:\Windows\Web\Wallpaper\Windows\img19.jpg', 3) | Out-Null; Start-Sleep -Seconds 2 }
. C:\pf\kit\rec.ps1
PfStart -Lang 'zh-CN'
Start-Sleep -Seconds 3
Pf settings set themeStyle $Style | Out-Null
Pf settings set theme $(if ($Dark -eq '1') { 'dark' } else { 'light' }) | Out-Null
Start-Sleep -Seconds 4
ClearFences | Out-Null
Pf fence set inbox desktopLayout false | Out-Null
Pf fence move inbox --x (S 1300) --y (S 620) | Out-Null
Pf fence resize inbox --w (S 240) --h (S 160) | Out-Null
Pf fence create --title 工作 --rect "$(S 80),$(S 90),$(S 380),$(S 230)" | Out-Null
Pf fence create --title 二〇二六年度项目资料归档 --rect "$(S 500),$(S 90),$(S 220),$(S 230)" | Out-Null
Pf fence create --title 文档 --rect "$(S 760),$(S 90),$(S 380),$(S 230)" | Out-Null
Pf fence create --title 图片 --rect "$(S 1200),$(S 90),$(S 200),$(S 120)" | Out-Null
Pf fence create --title 收起的 --rect "$(S 80),$(S 380),$(S 300),$(S 200)" | Out-Null
Pf fence create --title 锁定的 --rect "$(S 500),$(S 380),$(S 300),$(S 200)" | Out-Null
Pf fence create --tool note --title 便签 --text '买牛奶' --rect "$(S 1180),$(S 380),$(S 240),$(S 160)" | Out-Null
Start-Sleep -Seconds 1
Files 工作 @('季度报告.docx', '预算表.xlsx', '照片 2026.jpg', '会议记录.txt', '设计稿.png', '合同.pdf')
Files 二〇二六年度项目资料归档 @('归档一.txt', '归档二.txt')
Files 文档 @('说明.txt', '清单.xlsx', '草稿.docx')
Files 收起的 @('旧文件.txt')
Files 锁定的 @('不要动.txt', '保留.pdf')
Pf fence merge 图片 --into 文档 | Out-Null; Start-Sleep -Milliseconds 900
Pf fence set 锁定的 locked true | Out-Null
Away
Pf fence roll 收起的 | Out-Null; Start-Sleep -Milliseconds 1200
$w = Rect (FWin '工作')
Check 'setup: 工作 shows icons' ((Layout '工作') -eq 'icons') "layout=$(Layout '工作')"
FenceCrop 'a0-rest' '工作'

if ($Part -match 'A') {
  Case 'A the pointer brings the button'
  $b = ButtonPt '工作'
  # Among the icons: the button alone, the roll arrow comes only with the pointer on the title row.
  Over ($w.R - (S 70)) ($w.B - (S 30))
  FenceCrop 'a1-pointer-among-icons' '工作'
  Over ($w.L + (S 60)) ($w.T + (S 18))
  FenceCrop 'a2-pointer-on-title' '工作'
  Over $b[0] $b[1]
  FenceCrop 'a3-pointer-on-button' '工作'
  Start-Sleep -Milliseconds 1100
  FenceCrop 'a4-tip' '工作' 120
  Away
  FenceCrop 'a5-pointer-away' '工作'
}

if ($Part -match 'B') {
  Case 'B a click makes the list, the next one icons'
  $b = ButtonPt '工作'
  RecStart 'vb-click' -X ($w.L - (S 16)) -Y ($w.T - (S 16)) -W ($w.R - $w.L + (S 32)) -H ($w.B - $w.T + (S 32)) -Fps 20
  RecMark '指针移到栅栏上'
  Over ($w.R - (S 70)) ($w.B - (S 30)); Start-Sleep -Milliseconds 500
  RecMark '指针移到按钮上'
  Over $b[0] $b[1]; Start-Sleep -Milliseconds 500
  RecMark '点一下：变成列表'
  [G]::Click($b[0], $b[1]); Start-Sleep -Milliseconds 1200
  Check 'B a click on the button makes the list' ((Layout '工作') -eq 'list') "layout=$(Layout '工作')"
  FenceCrop 'b1-list-pointer-on-button' '工作'
  RecMark '再点一下：变回图标'
  $b = ButtonPt '工作'
  [G]::MoveTo($b[0] + 1, $b[1]); Start-Sleep -Milliseconds 700
  [G]::Click($b[0], $b[1]); Start-Sleep -Milliseconds 1200
  Check 'B the next click makes icons again' ((Layout '工作') -eq 'icons') "layout=$(Layout '工作')"
  RecMark '指针移开'
  Away; Start-Sleep -Milliseconds 600
  RecStop
  # A double-click changes the view once, and does not roll the fence up.
  $b = ButtonPt '工作'
  Over $b[0] $b[1]
  DblClick $b[0] $b[1]; Start-Sleep -Milliseconds 1300
  $h = (Rect (FWin '工作')); $rolled = ($h.B - $h.T) -lt (S 80)
  Check 'B a double-click changes the view once and leaves the fence open' ((Layout '工作') -eq 'list' -and -not $rolled) "layout=$(Layout '工作') rolled=$rolled"
  $b = ButtonPt '工作'
  [G]::MoveTo($b[0] + 1, $b[1]); Start-Sleep -Milliseconds 900
  [G]::Click($b[0], $b[1]); Start-Sleep -Milliseconds 1200
  Check 'B and one more click is back at icons' ((Layout '工作') -eq 'icons') "layout=$(Layout '工作')"
  Away
  Log "view button lines in the log: $(LogCount 'view button clicked')"
  if ($Style -eq 'liquidGlass') {
    # Liquid Glass: the button's lens goes once drawing has rested. A fence at rest kept it until its next frames
    # (about 90 KB a fence in software drawing).
    Start-Sleep -Seconds 3
    $gone = LogCount 'glass lenses of controls no longer drawn dropped'
    Check 'B Liquid Glass: the lens of the button goes once drawing rests' ($gone -ge 1) "lines=$gone"
  }
}

if ($Part -match 'C') {
  Case 'C from 详细信息 a click goes to icons'
  Pf fence set 工作 layout details | Out-Null; Start-Sleep -Milliseconds 900
  $b = ButtonPt '工作'
  Over $b[0] $b[1]
  FenceCrop 'c1-details-pointer-on-button' '工作'
  [G]::Click($b[0], $b[1]); Start-Sleep -Milliseconds 1200
  Check 'C the click goes from 详细信息 to icons' ((Layout '工作') -eq 'icons') "layout=$(Layout '工作')"
  Away
}

if ($Part -match 'D') {
  Case 'D no room, no button'
  $n = Rect (FWin '二〇二六年度项目资料归档')
  $b = ButtonPt '二〇二六年度项目资料归档'
  Over ($n.L + (S 110)) ($n.B - (S 30))
  FenceCrop 'd1-narrow-long-name' '二〇二六年度项目资料归档'
  Over $b[0] $b[1]
  [G]::Click($b[0], $b[1]); Start-Sleep -Milliseconds 1000
  Check 'D a long name in a narrow fence: no button, the click changes no view' ((Layout '二〇二六年度项目资料归档') -eq 'icons') "layout=$(Layout '二〇二六年度项目资料归档')"
  Away
  # Two tabs leave room: the button acts on the tab that shows.
  $t = Rect (FWin '文档')
  # The tab 文档 shows (a click on its pill; the tab that was merged in showed).
  [G]::Click($t.L + (S 36), $t.T + (S 18)); Start-Sleep -Milliseconds 900
  $b = ButtonPt '文档'
  Over ($t.R - (S 70)) ($t.B - (S 30))
  FenceCrop 'd2-two-tabs' '文档'
  Over $b[0] $b[1]
  [G]::Click($b[0], $b[1]); Start-Sleep -Milliseconds 1200
  Check 'D two tabs leave room: the click changes the tab that shows, and no other' ((Layout '文档') -eq 'list' -and (Layout '图片') -eq 'icons') "文档=$(Layout '文档') 图片=$(Layout '图片')"
  FenceCrop 'd3-two-tabs-list' '文档'
  [G]::MoveTo($b[0] + 1, $b[1]); Start-Sleep -Milliseconds 700
  [G]::Click($b[0], $b[1]); Start-Sleep -Milliseconds 1000
  Away
  # Tabs that fill the row: the strip keeps every DIP it has, the fence has no button.
  foreach ($x in '照片与视频', '下载的文件', '项目资料') {
    Pf fence create --title $x --rect "$(S 1200),$(S 240),$(S 200),$(S 120)" | Out-Null; Start-Sleep -Milliseconds 400
    Pf fence merge $x --into 文档 | Out-Null; Start-Sleep -Milliseconds 700
  }
  Away
  $b = ButtonPt '文档'
  Over ($t.R - (S 70)) ($t.B - (S 30))
  FenceCrop 'd4-tabs-fill-the-row' '文档'
  $tabs = '文档', '图片', '照片与视频', '下载的文件', '项目资料'
  $before = ($tabs | ForEach-Object { Layout $_ }) -join ','
  [G]::Click($b[0], $b[1]); Start-Sleep -Milliseconds 1000
  $after = ($tabs | ForEach-Object { Layout $_ }) -join ','
  Check 'D tabs that fill the row: no button, the click changes no view' ($after -eq $before) "before=$before after=$after"
  Away
}

if ($Part -match 'E') {
  Case 'E none in a rolled-up fence, in a note, with 隐藏数量和箭头'
  $r = Rect (FWin '收起的')
  FenceCrop 'e1-rolled-at-rest' '收起的'
  Over ($r.L + (S 60)) ($r.T + (S 18)); Start-Sleep -Milliseconds 1500
  FenceCrop 'e2-rolled-open-by-hover' '收起的'
  $b = ButtonPt '收起的'
  $was = Layout '收起的'
  Over $b[0] $b[1]
  [G]::Click($b[0], $b[1]); Start-Sleep -Milliseconds 900
  Check 'E a fence that a hover holds open has no button (its count stands there): the click changes no view' ((Layout '收起的') -eq $was) "layout before=$was after=$(Layout '收起的')"
  Away; Start-Sleep -Milliseconds 800
  $nb = ButtonPt '便签'
  $nr = Rect (FWin '便签')
  Over ($nr.R - (S 40)) ($nr.B - (S 24))
  FenceCrop 'e3-note' '便签'
  Away
  Pf settings set rollUp.hideCountAndChevron true | Out-Null; Start-Sleep -Milliseconds 600
  $b = ButtonPt '工作'
  Over ($w.R - (S 70)) ($w.B - (S 30))
  FenceCrop 'e4-count-and-arrow-hidden' '工作'
  [G]::Click($b[0], $b[1]); Start-Sleep -Milliseconds 1000
  Check 'E with 隐藏数量和箭头 there is no button: the click changes no view' ((Layout '工作') -eq 'icons') "layout=$(Layout '工作')"
  Pf settings set rollUp.hideCountAndChevron false | Out-Null; Start-Sleep -Milliseconds 600
  Away
}

if ($Part -match 'F') {
  Case 'F a locked fence, and a press that becomes a drag'
  $l = Rect (FWin '锁定的')
  $b = ButtonPt '锁定的' $true
  Over ($l.R - (S 60)) ($l.B - (S 30))
  FenceCrop 'f1-locked' '锁定的'
  Over $b[0] $b[1]
  [G]::Click($b[0], $b[1]); Start-Sleep -Milliseconds 1200
  Check 'F a locked fence has the button before its lock, and a click changes the view' ((Layout '锁定的') -eq 'list') "layout=$(Layout '锁定的')"
  FenceCrop 'f2-locked-list' '锁定的'
  Away
  # A press on the button that becomes a drag moves the fence and changes no view.
  $b = ButtonPt '工作'
  $at = Rect (FWin '工作')
  Over $b[0] $b[1]
  DragTo $b[0] $b[1] ($b[0] + (S 60)) ($b[1] + (S 40))
  Start-Sleep -Milliseconds 1000
  $now = Rect (FWin '工作')
  Check 'F a press on the button that becomes a drag moves the fence and changes no view' (($now.L - $at.L) -ge (S 30) -and (Layout '工作') -eq 'icons') "moved by $($now.L - $at.L),$($now.T - $at.T) layout=$(Layout '工作')"
  Away
}

if ($Part -match 'G') {
  Case 'G a name at the right leaves no room, a centred one does'
  Pf settings set titleAlign right | Out-Null; Start-Sleep -Milliseconds 900
  $w = Rect (FWin '工作'); $b = ButtonPt '工作'
  Over ($w.R - (S 70)) ($w.B - (S 30))
  FenceCrop 'g1-name-at-the-right' '工作'
  [G]::Click($b[0], $b[1]); Start-Sleep -Milliseconds 1000
  Check 'G a name aligned at the right stands where the button would: no button, the click changes no view' ((Layout '工作') -eq 'icons') "layout=$(Layout '工作')"
  Away
  Pf settings set titleAlign center | Out-Null; Start-Sleep -Milliseconds 900
  $b = ButtonPt '工作'
  Over ($w.R - (S 70)) ($w.B - (S 30))
  FenceCrop 'g2-name-centred' '工作'
  Over $b[0] $b[1]
  [G]::Click($b[0], $b[1]); Start-Sleep -Milliseconds 1200
  Check 'G a centred name leaves room: the click makes the list' ((Layout '工作') -eq 'list') "layout=$(Layout '工作')"
  $b = ButtonPt '工作'
  [G]::MoveTo($b[0] + 1, $b[1]); Start-Sleep -Milliseconds 700
  [G]::Click($b[0], $b[1]); Start-Sleep -Milliseconds 1000
  Pf settings set titleAlign left | Out-Null; Start-Sleep -Milliseconds 600
  Away
}

if ($Part -match 'H') {
  Case 'H the fence opens under a resting pointer: the button waits for a move'
  # 收起的 rests rolled up. The point is where its view button stands once it is open: on the rolled row the
  # count stands there, and a click or double-click that opens the fence is often followed by one more.
  Away; Start-Sleep -Milliseconds 600
  $was = Layout '收起的'
  $b = ButtonPt '收起的'
  # A hover opens it and a double-click on the title keeps it open. The pointer has not moved: no button under it,
  # and the next double-click at that place is the title's (the fence rolls up).
  Over $b[0] $b[1]; Start-Sleep -Milliseconds 1500
  DblClick $b[0] $b[1]; Start-Sleep -Milliseconds 1300
  $h = Rect (FWin '收起的'); $open = ($h.B - $h.T) -ge (S 80)
  FenceCrop 'h1-kept-open-pointer-rests' '收起的'
  DblClick $b[0] $b[1]; Start-Sleep -Milliseconds 1300
  $h = Rect (FWin '收起的'); $rolled = ($h.B - $h.T) -lt (S 80)
  Check 'H kept open by a double-click on its title: the next double-click at that place rolls it up and changes no view' ($open -and $rolled -and (Layout '收起的') -eq $was) "open=$open rolled=$rolled layout=$(Layout '收起的')"
  # 单击标题时 (rollUp.clickToExpand): a click opens it, the next click at that place rolls it up.
  Away; Start-Sleep -Milliseconds 600
  Pf settings set rollUp.clickToExpand true | Out-Null; Start-Sleep -Milliseconds 600
  Over $b[0] $b[1]
  [G]::Click($b[0], $b[1]); Start-Sleep -Milliseconds 1300
  $h = Rect (FWin '收起的'); $open = ($h.B - $h.T) -ge (S 80)
  [G]::Click($b[0], $b[1]); Start-Sleep -Milliseconds 1300
  $h = Rect (FWin '收起的'); $rolled = ($h.B - $h.T) -lt (S 80)
  Check 'H opened by a click on its title (单击标题时): the next click at that place rolls it up and changes no view' ($open -and $rolled -and (Layout '收起的') -eq $was) "open=$open rolled=$rolled layout=$(Layout '收起的')"
  # Opened once more by a click: once the pointer has moved, the button is there and a click is the button's.
  [G]::Click($b[0], $b[1]); Start-Sleep -Milliseconds 1300
  FenceCrop 'h2-opened-by-a-click-pointer-rests' '收起的'
  [G]::MoveTo($b[0] - (S 24), $b[1]); Start-Sleep -Milliseconds 300
  Over $b[0] $b[1]
  FenceCrop 'h3-after-a-move' '收起的'
  [G]::Click($b[0], $b[1]); Start-Sleep -Milliseconds 1300
  $h = Rect (FWin '收起的'); $open = ($h.B - $h.T) -ge (S 80)
  Check 'H once the pointer has moved the button is there: a click changes the view and the fence stays open' ($open -and (Layout '收起的') -ne $was) "open=$open layout before=$was after=$(Layout '收起的')"
  Log "view button held after an open, lines in the log: $(LogCount 'view button after an open')"
  Pf settings set rollUp.clickToExpand false | Out-Null
  Pf fence set 收起的 layout $was | Out-Null; Start-Sleep -Milliseconds 600
  Away
}

Case 'end'
[Anim]::Set($AnimWas)
if (PfAlive) { PfQuit }
if ($Scale -ne 100) {
  Set-Content C:\pf\resize-want.txt '1600x900' -Encoding ASCII
  for ($k = 0; $k -lt 150 -and (Test-Path C:\pf\resize-want.txt); $k++) { Start-Sleep -Seconds 1 }
}
