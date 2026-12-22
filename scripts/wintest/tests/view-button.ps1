# The view button of a fence's title row (GitHub #310 by Huahddd: 「折叠箭头旁边能否增加切换列表和图标显示的小选项」): a small
# button beside the roll arrow, shown while the pointer is over the fence, that switches the fence between icons
# and a list. Its place (28 DIP) is kept in every fence of icons, whether the pointer is there or not: the name, the
# tabs, a smart fence's count and a filter tag end before it.
#   A  the pointer brings it (on the title row and among the icons), it goes when the pointer leaves; the name stays
#   B  a click makes the list, the next one icons again; a double-click changes the view once; its tip names the view
#   C  from 详细信息 a click goes to icons (the button never selects 详细信息)
#   D  a long name in a narrow fence ends before it, tabs that fill the row too; it acts on the tab that shows; a fence
#      one icon wide keeps the first characters of its name instead of the place
#   E  none in a rolled-up fence (also while a hover holds it open), in a note, with 隐藏数量和箭头
#   F  a locked fence has it before its lock; a press on it that becomes a drag moves the fence, as a press on the arrow
#   G  a name aligned at the right and a centred one end before it
#   K  a note as a tab: no button while the note shows, and no tab moves when it comes to show
#   L  tabs in a column at the left: the button stands beside the column's arrow
#   P  a folder fence has it, and a fence that expands upward with its title row at the bottom
#   H  a fence opened by a click or double-click on its title, the pointer at rest where the button stands: the
#      button waits until the pointer has moved, so the next click there is the title's (the fence rolls up)
# Pictures of every state are kept as crops (shots\vb-*.png) and one clip (rec-vb-click).
# --var Scale=150 (free-placement.sh --part ABCDEFGHKLP --steps view-button.ps1 --var Scale=150), --var Dark=1,
# --var Style=liquidGlass, --var Wall=dark (Windows' dark wallpaper under the fences). Release build.
# The released 0.5.6 has no such button: the checks that click it fail there.
if (-not $Scale) { $Scale = 100 }
if (-not $Part) { $Part = 'ABCDEFGHKLP' }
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
PfStart -Lang 'zh-CN' -Script (DumpScript 300 12)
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
  $rest = [Px]::Grab($w.L, $w.T, ($w.R - $w.L), (S 36))
  Over ($w.R - (S 70)) ($w.B - (S 30))
  $over = [Px]::Grab($w.L, $w.T, ($w.R - $w.L), (S 36))
  $name = [Px]::Diff($rest, $over, (S 10), (S 310), (S 4), (S 32)); $place = [Px]::Diff($rest, $over, (S 318), (S 342), (S 6), (S 30))
  $rest.Dispose(); $over.Dispose()
  Check 'A the button comes in its place and the name stays as it is' ($name -lt 0.3 -and $place -gt 1) "difference: the name $([Math]::Round($name, 2)), the place $([Math]::Round($place, 2))"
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
  Case 'D every width has the button, and the name keeps its first characters'
  $long = '二〇二六年度项目资料归档'
  $n = Rect (FWin $long)
  Away; FenceCrop 'd0-narrow-long-name-rest' $long
  $b = ButtonPt $long
  Over ($n.L + (S 110)) ($n.B - (S 30))
  FenceCrop 'd1-narrow-long-name' $long
  Over $b[0] $b[1]
  [G]::Click($b[0], $b[1]); Start-Sleep -Milliseconds 1200
  Check 'D a long name in a narrow fence ends before the button: the click makes the list' ((Layout $long) -eq 'list') "layout=$(Layout $long)"
  $b = ButtonPt $long
  [G]::MoveTo($b[0] + 1, $b[1]); Start-Sleep -Milliseconds 700
  [G]::Click($b[0], $b[1]); Start-Sleep -Milliseconds 1000
  Away
  # One icon wide: the first two characters of the name need the room, so there is no button.
  Pf fence resize $long --w (S 106) --h (S 230) | Out-Null; Start-Sleep -Milliseconds 900
  $one = Rect (FWin $long)
  $b = ButtonPt $long
  Over ($one.L + (S 40)) ($one.B - (S 30))
  FenceCrop 'd1b-one-icon-wide' $long
  Over $b[0] $b[1]
  [G]::Click($b[0], $b[1]); Start-Sleep -Milliseconds 1000
  Check 'D a fence one icon wide has no button: the click changes no view' ((Layout $long) -eq 'icons' -and ($one.R - $one.L) -le (S 116)) "width=$($one.R - $one.L) layout=$(Layout $long)"
  Away
  Pf fence resize $long --w (S 220) --h (S 230) | Out-Null; Start-Sleep -Milliseconds 700
  # Two tabs: the button acts on the tab that shows.
  $t = Rect (FWin '文档')
  # The tab 文档 shows (a click on its pill; the tab that was merged in showed).
  [G]::Click($t.L + (S 36), $t.T + (S 18)); Start-Sleep -Milliseconds 900
  $b = ButtonPt '文档'
  Over ($t.R - (S 70)) ($t.B - (S 30))
  FenceCrop 'd2-two-tabs' '文档'
  Over $b[0] $b[1]
  [G]::Click($b[0], $b[1]); Start-Sleep -Milliseconds 1200
  Check 'D two tabs: the click changes the tab that shows, and no other' ((Layout '文档') -eq 'list' -and (Layout '图片') -eq 'icons') "文档=$(Layout '文档') 图片=$(Layout '图片')"
  FenceCrop 'd3-two-tabs-list' '文档'
  [G]::MoveTo($b[0] + 1, $b[1]); Start-Sleep -Milliseconds 700
  [G]::Click($b[0], $b[1]); Start-Sleep -Milliseconds 1000
  Away
  # Tabs that fill the row: the strip ends before the button.
  foreach ($x in '照片与视频', '下载的文件', '项目资料') {
    Pf fence create --title $x --rect "$(S 1200),$(S 240),$(S 200),$(S 120)" | Out-Null; Start-Sleep -Milliseconds 400
    Pf fence merge $x --into 文档 | Out-Null; Start-Sleep -Milliseconds 700
  }
  [G]::Click($t.L + (S 36), $t.T + (S 18)); Start-Sleep -Milliseconds 900
  Away; FenceCrop 'd4-many-tabs-rest' '文档'
  $b = ButtonPt '文档'
  Over ($t.R - (S 70)) ($t.B - (S 30))
  FenceCrop 'd5-many-tabs' '文档'
  Over ($t.L + (S 60)) ($t.T + (S 18))
  FenceCrop 'd6-many-tabs-pointer-on-title' '文档'
  $tabs = '文档', '图片', '照片与视频', '下载的文件', '项目资料'
  $shown = @(PfDump | Where-Object { $_.ntabs -eq 5 })[0].active
  $before = ($tabs | ForEach-Object { Layout $_ }) -join ','
  Over $b[0] $b[1]
  [G]::Click($b[0], $b[1]); Start-Sleep -Milliseconds 1200
  $after = ($tabs | ForEach-Object { Layout $_ }) -join ','
  $still = @(PfDump | Where-Object { $_.ntabs -eq 5 })[0].active
  Check 'D tabs that fill the row end before the button: the click changes one view and switches no tab' (@($after -split ',' | Where-Object { $_ -eq 'list' }).Count -eq 1 -and $shown -eq $still) "before=$before after=$after, tab $shown then $still"
  [G]::MoveTo($b[0] + 1, $b[1]); Start-Sleep -Milliseconds 700
  [G]::Click($b[0], $b[1]); Start-Sleep -Milliseconds 1000
  Away
  # A narrow fence with tabs: no button either, the tab keeps the room.
  Pf fence create --title 甲 --rect "$(S 80),$(S 620),$(S 110),$(S 160)" | Out-Null; Start-Sleep -Milliseconds 400
  Pf fence create --title 乙 --rect "$(S 1200),$(S 240),$(S 200),$(S 120)" | Out-Null; Start-Sleep -Milliseconds 400
  Pf fence merge 乙 --into 甲 | Out-Null; Start-Sleep -Milliseconds 700
  [G]::Click(((Rect (FWin '甲')).L + (S 20)), ((Rect (FWin '甲')).T + (S 18))); Start-Sleep -Milliseconds 900
  $nar = Rect (FWin '甲')
  $two = @(PfDump | Where-Object { $_.ntabs -eq 2 -and $_.tabs -contains '甲' })[0]
  Over ($nar.L + (S 48)) ($nar.T + (S 18)); FenceCrop 'd7-narrow-tabs' '甲'
  [G]::Click(($nar.L + (S 48)), ($nar.T + (S 18))); Start-Sleep -Milliseconds 1000
  Check 'D a narrow fence with tabs has no button: a click at the end of the first tab changes no view' (($nar.R - $nar.L) -le (S 116) -and (Layout '甲') -eq 'icons' -and (Layout '乙') -eq 'icons') "width=$($nar.R - $nar.L) tabs=$($two.rects | ForEach-Object { $_ -join ',' }) 甲=$(Layout '甲') 乙=$(Layout '乙')"
  Away
  Pf fence delete 乙 | Out-Null; Pf fence delete 甲 | Out-Null; Start-Sleep -Milliseconds 600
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
  Case 'G a name at the right and a centred one end before the button'
  foreach ($al in 'right', 'center') {
    Pf settings set titleAlign $al | Out-Null; Start-Sleep -Milliseconds 900
    $w = Rect (FWin '工作'); $b = ButtonPt '工作'
    Away; FenceCrop "g-$al-rest" '工作'
    Over ($w.R - (S 70)) ($w.B - (S 30))
    FenceCrop "g-$al" '工作'
    Over $b[0] $b[1]
    [G]::Click($b[0], $b[1]); Start-Sleep -Milliseconds 1200
    Check "G titleAlign ${al}: the click makes the list" ((Layout '工作') -eq 'list') "layout=$(Layout '工作')"
    $b = ButtonPt '工作'
    [G]::MoveTo($b[0] + 1, $b[1]); Start-Sleep -Milliseconds 700
    [G]::Click($b[0], $b[1]); Start-Sleep -Milliseconds 1000
  }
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

if ($Part -match 'K') {
  Case 'K a note as a tab'
  Pf fence create --title 清单 --rect "$(S 80),$(S 620),$(S 380),$(S 200)" | Out-Null
  Pf fence create --tool note --title 备忘 --text '买牛奶' --rect "$(S 1180),$(S 380),$(S 240),$(S 160)" | Out-Null; Start-Sleep -Milliseconds 600
  Pf fence merge 备忘 --into 清单 | Out-Null; Start-Sleep -Milliseconds 900
  foreach ($al in 'left', 'center') {
    Pf settings set titleAlign $al | Out-Null; Start-Sleep -Milliseconds 900
    $k = Rect (FWin '清单')
    $two = @(PfDump | Where-Object { $_.ntabs -eq 2 -and $_.tabs -contains '清单' })[0]
    # The note's tab shows: no button. Then the icons' tab: the button, and no tab has moved.
    $at = @($two.rects | ForEach-Object { ($_[0], $_[1]) })
    [G]::Click($k.L + (S ($two.rects[1][0] + $two.rects[1][1] / 2)), $k.T + (S 18)); Start-Sleep -Milliseconds 900
    $note = @(PfDump | Where-Object { $_.hwnd -eq $two.hwnd })[0]
    $b = ButtonPt '清单'
    Over ($k.R - (S 40)) ($k.B - (S 30))
    FenceCrop "k-$al-note-tab" '清单'
    Over $b[0] $b[1]; [G]::Click($b[0], $b[1]); Start-Sleep -Milliseconds 900
    $none = (Layout '清单') -eq 'icons'
    [G]::Click($k.L + (S ($two.rects[0][0] + $two.rects[0][1] / 2)), $k.T + (S 18)); Start-Sleep -Milliseconds 900
    $icons = @(PfDump | Where-Object { $_.hwnd -eq $two.hwnd })[0]
    Over ($k.R - (S 40)) ($k.B - (S 30))
    FenceCrop "k-$al-icons-tab" '清单'
    Over $b[0] $b[1]; [G]::Click($b[0], $b[1]); Start-Sleep -Milliseconds 1000
    $list = (Layout '清单') -eq 'list'
    Pf fence set 清单 layout icons | Out-Null; Start-Sleep -Milliseconds 500
    $same = ($note.rects | ForEach-Object { $_ -join ',' }) -join ' '; $same2 = ($icons.rects | ForEach-Object { $_ -join ',' }) -join ' '
    Check "K titleAlign ${al}: no button while the note shows, one while the icons show, and no tab moves" ($none -and $list -and $same -eq $same2 -and $note.active -ne $icons.active) "none=$none list=$list; tabs with the note '$same', with the icons '$same2'"
    Away
  }
  Pf settings set titleAlign left | Out-Null; Start-Sleep -Milliseconds 600
}

if ($Part -match 'L') {
  Case 'L tabs in a column at the left'
  Pf fence create --title 课程 --rect "$(S 540),$(S 620),$(S 380),$(S 230)" | Out-Null; Start-Sleep -Milliseconds 400
  Pf fence create --title 作业 --rect "$(S 1200),$(S 240),$(S 200),$(S 120)" | Out-Null; Start-Sleep -Milliseconds 400
  Pf fence merge 作业 --into 课程 | Out-Null; Start-Sleep -Milliseconds 700
  Pf settings set tabBar left | Out-Null; Start-Sleep -Milliseconds 1200
  $c = Rect (FWin '课程')
  $d = @(PfDump | Where-Object { $_.ntabs -eq 2 -and $_.tabs -contains '课程' })[0]
  $shown = if ($d.active -eq "$((FenceGet '作业').id)") { '作业' } else { '课程' }
  # The arrow (32 DIP) stands in the middle of the column, 6 DIP above its end; the button (28 DIP) right after it.
  $b = @(($c.L + [int]($d.contentX / 2) + (S 30)), ($c.B - (S 22)))
  Over ($c.R - (S 40)) ($c.B - (S 60)); FenceCrop 'l1-column' '课程'
  Over $b[0] $b[1]; FenceCrop 'l2-column-pointer-on-button' '课程'
  [G]::Click($b[0], $b[1]); Start-Sleep -Milliseconds 1200
  Check 'L the click changes the tab that shows' ((Layout $shown) -eq 'list') "$shown layout=$(Layout $shown), column $($d.contentX) px"
  Away
  Pf settings set tabBar top | Out-Null; Start-Sleep -Milliseconds 900
}

if ($Part -match 'P') {
  Case 'P a folder fence, and one that expands upward'
  $dir = "$PfRun\资料"; New-Item -ItemType Directory -Force $dir | Out-Null
  '报价单.txt', '说明书.txt' | ForEach-Object { Set-Content "$dir\$_" 'x' }
  Pf fence create --portal $dir --title 资料 --rect "$(S 960),$(S 620),$(S 280),$(S 200)" | Out-Null; Start-Sleep -Seconds 2
  $p = Rect (FWin '资料'); $b = ButtonPt '资料'
  Over ($p.R - (S 70)) ($p.B - (S 30)); FenceCrop 'p1-folder' '资料'
  Over $b[0] $b[1]; [G]::Click($b[0], $b[1]); Start-Sleep -Milliseconds 1200
  Check 'P a folder fence: the click makes the list' ((Layout '资料') -eq 'list') "layout=$(Layout '资料')"
  Away
  # 向上展开: the title row stands at the bottom, and the button in it.
  Pf fence set 锁定的 locked false | Out-Null
  Pf fence set 锁定的 layout icons | Out-Null
  Pf fence set 锁定的 expandUpward true | Out-Null; Start-Sleep -Milliseconds 1200
  $u = Rect (FWin '锁定的')
  $b = @(($u.R - (S 50)), ($u.B - (S 18)))
  Over ($u.R - (S 70)) ($u.T + (S 40)); FenceCrop 'p2-title-at-the-bottom' '锁定的'
  Over $b[0] $b[1]; [G]::Click($b[0], $b[1]); Start-Sleep -Milliseconds 1200
  Check 'P the title row at the bottom: the click makes the list' ((Layout '锁定的') -eq 'list') "layout=$(Layout '锁定的')"
  FenceCrop 'p3-title-at-the-bottom-list' '锁定的'
  Away
}

Case 'end'
[Anim]::Set($AnimWas)
if (PfAlive) { PfQuit }
if ($Scale -ne 100) {
  Set-Content C:\pf\resize-want.txt '1600x900' -Encoding ASCII
  for ($k = 0; $k -lt 150 -and (Test-Path C:\pf\resize-want.txt); $k++) { Start-Sleep -Seconds 1 }
}
