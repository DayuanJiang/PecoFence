# Settings › 栅栏: the fences as a list beside the settings, and several fences edited together
# (built on the batch editing of pull request #334). A debug build: the page is read over CDP.
#   A  the list: a row per fence, a tab under its fence; a click on a row edits that fence
#      alone and the ring on the desktop goes with it
#   B  two fences by a row's check box: the bar names them, the rows of one fence are gone, a
#      change of 不透明度 reaches both and no other fence, 撤销 gives each its own value back;
#      the log says batch and batch_undo with the option
#   C  图标大小 for two fences whose windows fit their icons: both change, and 撤销 gives back
#      the size and each window's place
#   D  向上展开 for a rolled fence and another one, and its 撤销: the strip is back where it stood
#   E  a tab's check box takes its whole window; 锁定位置和大小 is set once, for the window
#   F  所有栅栏: every fence, a fence made meanwhile joins, 标题字号 reaches every fence and
#      tab, 撤销; 图标大小 and 排序方式 reach 「桌面」 arranged like the desktop too; a second
#      click is back at the one fence
#   G  fences deleted while they are edited together leave; with one left the page is back at
#      that fence
#   H  the keyboard in the list (real keys): arrows pick, Ctrl+arrows only move, Space checks,
#      Ctrl+A is every fence, Enter is the row alone
#   K  a note merged into a fence of icons (a tool as a tab): its check box takes the window,
#      the window's switch reaches it, 文字大小 is its alone, 图标大小 is not sent for it
#   I  a window too narrow for the list: the drop-down with 所有栅栏 beside it; wide again, the list
#   J  30 fences: the box above the list filters them, the pick outlasts the filter, and a
#      change of all of them is one message
# On a build before the list the checks from A3 on fail (the page has no #fenceList).
# Works at 100 % and 150 %:
#   run.sh --bin <debug build> tests/fence-page-batch.ps1
#   tests/free-placement.sh --part C --steps fence-page-batch.ps1 --bin <debug build> --var Scale=150
trap { PfTrap $_; continue }
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class FpScr {
  [StructLayout(LayoutKind.Sequential)] public struct PT { public int X, Y; }
  [DllImport("user32.dll")] static extern IntPtr MonitorFromPoint(PT p, uint f);
  [DllImport("shcore.dll")] static extern int GetDpiForMonitor(IntPtr m, int t, out uint x, out uint y);
  // The primary monitor's scale now, as a factor (1.5 at 150 %).
  public static double K() { uint x, y; GetDpiForMonitor(MonitorFromPoint(new PT(), 1), 0, out x, out y); return x / 96.0; }
}
'@
# Under tests/free-placement.sh, --var Scale=150 asks for a session of 2400x1350 at 150 % first
# (FpScaleBack at the end asks for 1600x900 at 100 % again). Every length below is in DIPs times
# the scale the monitor has.
if (-not (Get-Variable Scale -ErrorAction SilentlyContinue)) { $Scale = 100 }
if ([int]$Scale -ne 100) {
  Set-Content C:\pf\resize-want.txt "$([int](1600 * [int]$Scale / 100))x$([int](900 * [int]$Scale / 100))@$Scale" -Encoding ASCII
  for ($k = 0; $k -lt 150 -and (Test-Path C:\pf\resize-want.txt); $k++) { Start-Sleep -Seconds 1 }
  Start-Sleep -Seconds 6
}
function FpScaleBack() {
  if ([int]$Scale -eq 100) { return }
  Set-Content C:\pf\resize-want.txt '1600x900' -Encoding ASCII
  for ($k = 0; $k -lt 150 -and (Test-Path C:\pf\resize-want.txt); $k++) { Start-Sleep -Seconds 1 }
}
$K = [FpScr]::K()
function D($v) { return [int][math]::Round($v * $K) }
function NewFence([string]$title, $x, $y, $w, $h, [string[]]$more = @()) {
  $a = @('fence', 'create', '--title', $title, '--rect', "$(D $x),$(D $y),$(D $w),$(D $h)") + $more
  Pf @a | Out-Null
}
# A row of the list, or a part of it (the check box: '.box').
function Row([string]$title, [string]$part = '.name') { return "#fenceList .fence-row[data-id=""$($script:Id[$title])""] $part" }
# The bar above the settings ('' while one fence is edited).
function Bar() { return "$(Js "document.getElementById('fenceScopeBar').hidden ? '' : document.getElementById('fenceScopeText').textContent")" }
# The titles of the fences the page edits, in the list's order.
function Edited() { return @(Js "[...document.querySelectorAll('#fenceList .fence-row[aria-selected=true]')].filter(r => r.dataset.id !== 'all').map(r => r.querySelector('.name').firstChild.textContent)") -join ',' }
# Whether the row of an option shows on the page.
function RowShows([string]$prop) { return [bool](Js "(() => { const e = document.querySelector('[data-fence=$prop]'); return !!e && e.closest('.card').getClientRects().length > 0; })()") }
# The windows that have the settings page's ring, by the fences' titles (the program's dump).
function Ringed() {
  Start-Sleep -Milliseconds 1100
  $l = @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match '\] selection=' }) | Select-Object -Last 1
  if ("$l" -notmatch 'ringed=\[(.*?)\] band') { return @('?') }
  return @([regex]::Matches($Matches[1], '"([^"]*)"') | ForEach-Object { $_.Groups[1].Value })
}
function RingIs([string[]]$want) {
  $script:Ring = @(Ringed)
  return ($script:Ring.Count -eq $want.Count -and @($want | Where-Object { $script:Ring -notcontains $_ }).Count -eq 0)
}
# The last log line with that message, when it has every one of the texts.
function LastLine([string]$message, [string[]]$has) {
  $script:Line = "$(@(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -like "*$message*" }) | Select-Object -Last 1)"
  return ($script:Line -and @($has | Where-Object { $script:Line -notmatch $_ }).Count -eq 0)
}
function Toast() { $t = PageToast; if ($t.on) { return "$($t.text)" }; return '' }
function Undo() { PageClick '#toastUndo'; Start-Sleep -Milliseconds 1200 }
# The value of an option of each of these fences, joined.
function Values([string[]]$titles, [string]$prop) { return @($titles | ForEach-Object { "$((FenceGet $_).$prop)" }) -join ',' }
function WinRect([string]$title) { $w = DumpOf $title; if (-not $w) { return 'none' }; return "$($w.l),$($w.t),$($w.r),$($w.b)" }
# A closed list with the keyboard in it, moved by one arrow key (the page's own change follows).
function ArrowIn([string]$id, $vk = 0x28, $wait = 1200) {
  Js "(() => { const s = document.getElementById('$id'); s.scrollIntoView({ block: 'center' }); s.focus(); return true; })()" | Out-Null
  [G]::Press($vk); Start-Sleep -Milliseconds $wait
}
# What stands under a row's name while several fences are edited (不同设置, 只用于其中 N 个).
function RowNote([string]$prop) { return "$(Js "(() => { const e = document.querySelector('[data-fence=$prop]'); return ((e && e.closest('.card').querySelector('.fence-mixed-indicator')) || {}).textContent || ''; })()")" }
function FocusRow() { return "$(Js "document.activeElement.classList.contains('fence-row') ? document.activeElement.dataset.id : ''")" }

Case 'setup'
CloseWindows
Check 'A1 a debug build (the page is reached over CDP)' $PfDebugBuild
$env:PECOFENCE_WEBVIEW_ARGS = '--remote-debugging-port=9352'
$files = @('报告.txt', '预算.txt', '会议.txt', '存档一.txt', '存档二.txt', '存档三.txt', '照片一.txt', '照片二.txt' | ForEach-Object { DeskFile $_ })
PfStart -Lang zh-CN -Script (DumpScript 400 20)
Start-Sleep -Seconds 2
Pf settings set theme light | Out-Null
ClearFences | Out-Null
NewFence '工作' 1290 60 290 170
NewFence '资料' 980 60 290 170
NewFence '游戏' 1290 250 290 170
NewFence '照片' 1290 440 290 170
NewFence '便签' 1290 630 290 150 @('--tool', 'note')
Start-Sleep -Seconds 2
Pf fence merge '资料' --into '工作' | Out-Null
foreach ($f in '报告.txt', '预算.txt', '会议.txt') { Pf item move $f --to '工作' | Out-Null }
foreach ($f in '存档一.txt', '存档二.txt', '存档三.txt') { Pf item move $f --to '游戏' | Out-Null }
foreach ($f in '照片一.txt', '照片二.txt') { Pf item move $f --to '照片' | Out-Null }
Pf fence set '照片' tint E74856 | Out-Null
Start-Sleep -Seconds 2
FenceIds
$inbox = "$(@(PfJson fence list | Where-Object { $_ -and $_.kind -eq 'inbox' })[0].title)"

Case 'A the list of fences, and one fence'
Check 'A2 settings open over CDP' (PfSettings)
PageClick 'nav a[data-page=fences]'; Start-Sleep -Milliseconds 800
$labels = @(PageFences | ForEach-Object { $_.label })
$order = @(Js "[...document.querySelectorAll('#fenceList .fence-row')].map(r => (r.classList.contains('tab') ? '>' : '') + r.querySelector('.name').firstChild.textContent)") -join ','
Check 'A3 the list shows, a row per fence after 所有栅栏, the tab under its fence' ((FenceListShown) -and $labels.Count -eq 6 -and $order -match '^所有栅栏,' -and $order -match '工作,>资料' -and @($order -split ',' | Where-Object { $_ -like '>*' }).Count -eq 1) "$order"
Check 'A4 the labels say what a row is' (@($labels | Where-Object { $_ -eq '资料（工作 的标签页）' }).Count -eq 1) ($labels -join ' | ')
PageClick (Row '游戏'); Start-Sleep -Milliseconds 700
$name = "$(Js "document.getElementById('fenceTitle').value")"
Check 'A5 a click on a row edits that fence alone' ((PickedFence) -eq $script:Id['游戏'] -and (Edited) -eq '游戏' -and $name -eq '游戏' -and (Bar) -eq '') "picked $((PickedFence)), rows $(Edited), 栅栏名称 '$name', bar '$(Bar)'"
Check 'A6 the fence it edits has the ring' (RingIs @('游戏')) "ringed: $($script:Ring -join ',')"
Check 'A7 the log says how many the page edits' (LastLine 'settings: the page says which fences it edits' @('what="?one', 'windows=1')) $script:Line
PageClick (Row '资料'); Start-Sleep -Milliseconds 700
Check 'A8 a tab alone: its own settings, the ring on its window' ((Edited) -eq '资料' -and (RingIs @('工作')) -and (RowShows 'title')) "rows $(Edited); ringed: $($script:Ring -join ',')"
Shot 'a-one'

Case 'B two fences by the check box'
PageClick (Row '游戏'); Start-Sleep -Milliseconds 500
PageClick (Row '照片' '.box'); Start-Sleep -Milliseconds 700
Check 'B1 the check box adds the fence, the bar names both' ((Edited) -eq '游戏,照片' -and (Bar) -eq '同时修改 2 个栅栏：游戏、照片' -and (PickedFence) -eq '') "rows $(Edited); bar '$(Bar)'; picked '$((PickedFence))'"
Check 'B2 both windows have the ring' (RingIs @('游戏', '照片')) "ringed: $($script:Ring -join ',')"
Check 'B3 the rows of one fence are gone, the shared ones show' (-not (RowShows 'title') -and -not (RowShows 'autoHeight') -and (RowShows 'opacity') -and (RowShows 'iconSize') -and (RowShows 'locked') -and (RowShows 'expandUpward')) "title $(RowShows 'title'), autoHeight $(RowShows 'autoHeight'), opacity $(RowShows 'opacity'), iconSize $(RowShows 'iconSize'), locked $(RowShows 'locked')"
$mixed = Js "(() => { const c = document.getElementById('fenceTintSwatches').closest('.card'); return (c.querySelector('.fence-mixed-indicator') || {}).textContent || ''; })()"
Check 'B4 色调 differs between them and says so' ($mixed -eq '不同设置') "beside 色调: '$mixed'"
Shot 'b-two'
ArrowIn 'fenceOpacity'
$after = Values @('游戏', '照片', '工作', '便签') 'opacity'
Check 'B5 不透明度 one step down: both fences, no other' ($after -eq 'solid,solid,default,default' -and (Toast) -eq '已应用到 2 个栅栏') "游戏,照片,工作,便签: $after; notice '$(Toast)'"
Check 'B6 the log says batch with the option' (LastLine 'settings: options set on several fences' @('what="?batch"?\s', 'prop="?opacity', 'fences=2', 'changed=2')) $script:Line
Undo
$back = Values @('游戏', '照片') 'opacity'
Check 'B7 撤销 gives both their value back' ($back -eq 'default,default' -and (LastLine 'settings: options set on several fences' @('what="?batch_undo', 'prop="?opacity'))) "游戏,照片: $back; $script:Line"
Pf fence set '照片' opacity clear | Out-Null; Start-Sleep -Milliseconds 900
$sel = "$(Js "document.getElementById('fenceOpacity').selectedOptions[0].textContent")"
ArrowIn 'fenceOpacity'
$after = Values @('游戏', '照片') 'opacity'
Undo
$back = Values @('游戏', '照片') 'opacity'
Check 'B8 a row whose fences differ reads 不同设置; a choice sets both, 撤销 gives each its own back' ($sel -eq '不同设置' -and $after -eq 'transparent,transparent' -and $back -eq 'default,clear') "the list read '$sel'; after the choice $after; after 撤销 $back"
Pf fence set '照片' opacity default | Out-Null

Case 'C 图标大小 for two fences that fit their icons'
Pf fence set '游戏' autoHeight true | Out-Null; Pf fence set '照片' autoHeight true | Out-Null; Start-Sleep -Milliseconds 1500
$r0 = "$(WinRect '游戏') $(WinRect '照片')"
Js "(() => { const s = document.getElementById('fenceIconSize'); s.scrollIntoView({ block: 'center' }); s.focus(); return true; })()" | Out-Null
[G]::Press(0x27); Start-Sleep -Milliseconds 2500
$sizes = Values @('游戏', '照片', '工作') 'iconSize'
$r1 = "$(WinRect '游戏') $(WinRect '照片')"
Check 'C1 one arrow key on 图标大小: both fences, no other, and their windows fit the icons' ($sizes -match '^(\d+),\1,48$' -and $sizes -notmatch '^48,' -and $r1 -ne $r0 -and (Toast) -eq '已应用到 2 个栅栏') "游戏,照片,工作: $sizes; windows $r0 then $r1; notice '$(Toast)'"
Undo; Start-Sleep -Milliseconds 1200
$r2 = "$(WinRect '游戏') $(WinRect '照片')"
Check 'C2 撤销: the size and each window''s place are back' ((Values @('游戏', '照片') 'iconSize') -eq '48,48' -and $r2 -eq $r0) "sizes $(Values @('游戏', '照片') 'iconSize'); windows $r2, before $r0"
Pf fence set '游戏' autoHeight false | Out-Null; Pf fence set '照片' autoHeight false | Out-Null; Start-Sleep -Milliseconds 800

Case 'D 向上展开 for a rolled fence and another one'
Pf fence roll '游戏' | Out-Null; Start-Sleep -Milliseconds 1500
$r0 = "$(WinRect '游戏') $(WinRect '照片')"
PageClick '[data-fence=expandUpward]'; Start-Sleep -Milliseconds 1500
$up = Values @('游戏', '照片', '工作') 'expandUpward'
$r1 = "$(WinRect '游戏') $(WinRect '照片')"
Check 'D1 向上展开 for both, the rolled one too' ($up -eq 'True,True,False' -and (Toast) -eq '已应用到 2 个栅栏') "游戏,照片,工作: $up; windows $r0 then $r1; notice '$(Toast)'"
Undo; Start-Sleep -Milliseconds 1000
$r2 = "$(WinRect '游戏') $(WinRect '照片')"
Check 'D2 撤销: off again, and the rolled strip is where it stood' ((Values @('游戏', '照片') 'expandUpward') -eq 'False,False' -and $r2 -eq $r0) "values $(Values @('游戏', '照片') 'expandUpward'); windows $r2, before $r0"
Pf fence unroll '游戏' | Out-Null; Start-Sleep -Milliseconds 1200

Case 'E a tab comes with its window'
PageClick (Row '资料' '.box'); Start-Sleep -Milliseconds 700
Check 'E1 the tab''s check box takes the fence it is a tab of' ((Edited) -eq '工作,资料,游戏,照片' -and (Bar) -like '同时修改 4 个栅栏：*' -and (RingIs @('工作', '游戏', '照片'))) "rows $(Edited); bar '$(Bar)'; ringed: $($script:Ring -join ',')"
PageClick '[data-fence=locked]'; Start-Sleep -Milliseconds 1200
$locked = Values @('工作', '资料', '游戏', '照片', '便签') 'locked'
Check 'E2 锁定位置和大小: three windows, four fences' ($locked -eq 'True,True,True,True,False' -and (Toast) -eq '已应用到 4 个栅栏' -and (LastLine 'settings: options set on several fences' @('prop="?locked', 'fences=3'))) "工作,资料,游戏,照片,便签: $locked; notice '$(Toast)'; $script:Line"
Undo
Check 'E3 撤销 unlocks them' ((Values @('工作', '资料', '游戏', '照片') 'locked') -eq 'False,False,False,False') (Values @('工作', '资料', '游戏', '照片') 'locked')
PageClick (Row '工作' '.box'); Start-Sleep -Milliseconds 700
Check 'E4 the fence leaves with its tab' ((Edited) -eq '游戏,照片') "rows $(Edited)"

Case 'F 所有栅栏'
PageClick '#fenceList .fence-row.all .name'; Start-Sleep -Milliseconds 800
Check 'F1 所有栅栏: every fence, every window ringed' ((Bar) -eq '同时修改全部 6 个栅栏' -and (RingIs @('工作', '游戏', '照片', '便签', $inbox)) -and (LastLine 'settings: the page says which fences it edits' @('what="?all', 'windows=5'))) "bar '$(Bar)'; ringed: $($script:Ring -join ','); $script:Line"
Shot 'f-all'
NewFence '新来的' 980 250 290 170
Start-Sleep -Milliseconds 1500
FenceIds
Check 'F2 a fence made meanwhile is among all' ((Bar) -eq '同时修改全部 7 个栅栏' -and (RingIs @('工作', '游戏', '照片', '便签', $inbox, '新来的'))) "bar '$(Bar)'; ringed: $($script:Ring -join ',')"
ArrowIn 'fenceTitleSize'
$all = @('工作', '资料', '游戏', '照片', '便签', '新来的')
$sizes = Values $all 'titleSize'
Check 'F3 标题字号 one step down: every fence and the tab' ($sizes -eq (@($all | ForEach-Object { 'large' }) -join ',') -and (Toast) -match '^已应用到 [67] 个栅栏$') "$sizes; notice '$(Toast)'"
Undo
Check 'F4 撤销: every fence has its own again' ((Values $all 'titleSize') -eq (@($all | ForEach-Object { 'normal' }) -join ',')) (Values $all 'titleSize')
# 「桌面」 arranged like the desktop has no look and no view of its own; the size, the spacing, the
# names and the order of its icons go with the other fences. The note holds no icons.
$icons = @('工作', '资料', '游戏', '照片', '新来的', $inbox)
Js "(() => { const s = document.getElementById('fenceIconSize'); s.scrollIntoView({ block: 'center' }); s.focus(); return true; })()" | Out-Null
[G]::Press(0x27); Start-Sleep -Milliseconds 2500
$sizes = Values $icons 'iconSize'; $note = "$((FenceGet '便签').iconSize)"
Check 'F5 图标大小 for all fences: every fence of icons and 「桌面」' ($sizes -match '^(\d+)(,\1){5}$' -and $sizes -notmatch '^48,' -and (Toast) -eq '已应用到 6 个栅栏') "工作,资料,游戏,照片,新来的,$($inbox): $sizes; 便签 $note; notice '$(Toast)'"
Undo; Start-Sleep -Milliseconds 800
Check 'F6 撤销: 48 again, 「桌面」 too' ((Values $icons 'iconSize') -eq '48,48,48,48,48,48') (Values $icons 'iconSize')
$sorts = Values $icons 'sort'
ArrowIn 'fenceSort'
$chosen = "$(Js "document.getElementById('fenceSort').value")"
$sorted = Values $icons 'sort'
Undo
Check 'F7 排序方式 for all fences reaches 「桌面」, and 撤销 gives each its order back' ($chosen -ne '__mixed' -and $sorted -eq (@($icons | ForEach-Object { $chosen }) -join ',') -and $sorted -ne $sorts -and (Values $icons 'sort') -eq $sorts) "before $sorts; chosen '$chosen': $sorted; after 撤销 $(Values $icons 'sort')"
PageClick '#fenceList .fence-row.all .name'; Start-Sleep -Milliseconds 800
Check 'F8 a second click is back at the one fence' ((Bar) -eq '' -and (Edited) -eq '游戏' -and (RingIs @('游戏'))) "bar '$(Bar)'; rows $(Edited); ringed: $($script:Ring -join ',')"

Case 'G fences deleted while they are edited together'
PageClick (Row '照片' '.box'); PageClick (Row '新来的' '.box'); Start-Sleep -Milliseconds 600
$three = Edited
Pf fence delete '照片' | Out-Null; Start-Sleep -Milliseconds 1500
Check 'G1 a deleted fence leaves the edited ones' ($three -eq '游戏,照片,新来的' -and (Edited) -eq '游戏,新来的' -and (Bar) -eq '同时修改 2 个栅栏：游戏、新来的' -and (RingIs @('游戏', '新来的'))) "before $three; rows $(Edited); bar '$(Bar)'; ringed: $($script:Ring -join ',')"
Pf fence delete '游戏' | Out-Null; Start-Sleep -Milliseconds 1500
$name = "$(Js "document.getElementById('fenceTitle').value")"
Check 'G2 with one left the page edits that fence' ((Bar) -eq '' -and (Edited) -eq '新来的' -and $name -eq '新来的' -and (RowShows 'title') -and (RingIs @('新来的'))) "bar '$(Bar)'; rows $(Edited); 栅栏名称 '$name'; ringed: $($script:Ring -join ',')"
Pf fence delete '新来的' | Out-Null; Start-Sleep -Milliseconds 1500
Check 'G3 the edited fence deleted: the page goes to a fence that is there' ((Edited) -ne '' -and (Edited) -notmatch ',' -and (Bar) -eq '') "rows $(Edited); bar '$(Bar)'"
FenceIds

Case 'H the keyboard in the list'
NewFence '游戏' 1290 250 290 170
NewFence '照片' 1290 440 290 170
Start-Sleep -Milliseconds 1500
FenceIds
$rows = @(Js "[...document.querySelectorAll('#fenceList .fence-row')].map(r => r.dataset.id)")
PageClick (Row '工作'); Start-Sleep -Milliseconds 500
[G]::Press(0x28); Start-Sleep -Milliseconds 600
Check 'H1 Down picks the next row' ((FocusRow) -eq $script:Id['资料'] -and (Edited) -eq '资料') "focus on $($script:IdTitle[(FocusRow)]); rows $(Edited)"
Chord 0x11 0x28; Start-Sleep -Milliseconds 500
$at = FocusRow
Check 'H2 Ctrl+Down moves and picks nothing' ($at -eq $rows[[array]::IndexOf($rows, $script:Id['资料']) + 1] -and (Edited) -eq '资料') "focus on $($script:IdTitle[$at]); rows $(Edited)"
[G]::Press(0x20); Start-Sleep -Milliseconds 600
$two = Edited
Check 'H3 Space checks the row: its fence joins (the tab with its window)' ($two -match '工作,资料' -and $two -match [regex]::Escape($script:IdTitle[$at]) -and @($two -split ',').Count -eq 3 -and (FocusRow) -eq $at) "rows $two; focus on $($script:IdTitle[(FocusRow)])"
[G]::Press(0x28); Start-Sleep -Milliseconds 500
Check 'H4 while several are edited an arrow only moves' ((Edited) -eq $two -and (FocusRow) -ne $at) "rows $(Edited); focus on $($script:IdTitle[(FocusRow)])"
Chord 0x11 0x41; Start-Sleep -Milliseconds 600
Check 'H5 Ctrl+A is every fence' ((Bar) -eq '同时修改全部 6 个栅栏') "bar '$(Bar)'"
$at = FocusRow
[G]::Press(0x0D); Start-Sleep -Milliseconds 600
Check 'H6 Enter edits the row alone' ((Bar) -eq '' -and (PickedFence) -eq $at) "bar '$(Bar)'; picked $($script:IdTitle[(PickedFence)]); focus was on $($script:IdTitle[$at])"

Case 'K a tool that is a tab comes with its fence'
Pf fence merge '便签' --into '游戏' | Out-Null; Start-Sleep -Milliseconds 1800
FenceIds
$row = Js "(() => { const r = [...document.querySelectorAll('#fenceList .fence-row')].find(r => r.dataset.id === '$($script:Id['便签'])'); return r ? { tab: r.classList.contains('tab'), label: r.getAttribute('aria-label'), under: r.previousElementSibling.dataset.id } : null; })()"
Check 'K1 the note is a row under the fence it is a tab of' ($row -and $row.tab -and $row.under -eq $script:Id['游戏'] -and $row.label -eq '便签（游戏 的标签页）') ($row | ConvertTo-Json -Compress)
PageClick (Row '照片'); PageClick (Row '便签' '.box'); Start-Sleep -Milliseconds 800
Check 'K2 the note''s check box takes its window' ((Edited) -eq '游戏,便签,照片' -and (Bar) -eq '同时修改 3 个栅栏：游戏、便签、照片' -and (RingIs @('游戏', '照片'))) "rows $(Edited); bar '$(Bar)'; ringed: $($script:Ring -join ',')"
Check 'K3 文字大小 is the note''s alone and 为空时自动隐藏 the two fences'' of icons, and the rows say so' ((RowNote 'textSize') -eq '只用于其中 1 个' -and (RowNote 'hideWhenEmpty') -eq '只用于其中 2 个' -and (RowNote 'iconSize') -eq '只用于其中 2 个' -and (RowNote 'locked') -eq '') "文字大小 '$(RowNote 'textSize')', 为空时自动隐藏 '$(RowNote 'hideWhenEmpty')', 图标大小 '$(RowNote 'iconSize')', 锁定 '$(RowNote 'locked')'"
PageClick '[data-fence=locked]'; Start-Sleep -Milliseconds 1200
$locked = Values @('游戏', '便签', '照片', '工作') 'locked'
Check 'K4 锁定位置和大小: the window with the note and the other one' ($locked -eq 'True,True,True,False' -and (Toast) -eq '已应用到 3 个栅栏' -and (LastLine 'settings: options set on several fences' @('prop="?locked', 'fences=2', 'changed=2'))) "游戏,便签,照片,工作: $locked; notice '$(Toast)'; $script:Line"
Undo
ArrowIn 'fenceTextSizeSel'
$text = Values @('便签') 'textSize'
Check 'K5 文字大小 one step down: the note' ($text -eq 'large' -and (Toast) -eq '已应用到 1 个栅栏' -and (Values @('游戏', '便签', '照片') 'locked') -eq 'False,False,False') "便签 $text; notice '$(Toast)'; locked $(Values @('游戏', '便签', '照片') 'locked')"
Undo
Js "(() => { const s = document.getElementById('fenceIconSize'); s.scrollIntoView({ block: 'center' }); s.focus(); return true; })()" | Out-Null
[G]::Press(0x27); Start-Sleep -Milliseconds 2500
$sizes = Values @('游戏', '照片') 'iconSize'
Check 'K6 图标大小: the two fences of icons, nothing sent for the note' ($sizes -match '^(\d+),\1$' -and $sizes -ne '48,48' -and (Toast) -eq '已应用到 2 个栅栏' -and (LastLine 'settings: options set on several fences' @('prop="?iconSize', 'fences=2', 'skipped=0')) -and (Values @('便签') 'textSize') -eq 'normal') "游戏,照片: $sizes; notice '$(Toast)'; 便签 文字大小 $(Values @('便签') 'textSize'); $script:Line"
Undo
Pf fence detach '便签' | Out-Null; Start-Sleep -Milliseconds 1500
FenceIds
Check 'K7 the note taken out again leaves the edited fences whole' ((Edited) -ne '' -and (Values @('游戏', '照片') 'iconSize') -eq '48,48') "rows $(Edited); bar '$(Bar)'; sizes $(Values @('游戏', '照片') 'iconSize')"

Case 'I a window too narrow for the list'
PageClick (Row '游戏'); PageClick (Row '照片' '.box'); Start-Sleep -Milliseconds 500
$sw = [G]::FindWindowW('PecoFence.Settings', [NullString]::Value); $r = Rect $sw
[L]::MoveWindow($sw, $r.L, $r.T, (D 820), $r.B - $r.T, $true) | Out-Null; Start-Sleep -Milliseconds 1200
$narrow = Js "(() => { const s = document.getElementById('fenceSel'), a = document.getElementById('fenceAllBtn'); return { list: document.getElementById('fenceList').getClientRects().length > 0, sel: s.getClientRects().length > 0, entry: s.selectedOptions[0].textContent, all: a.getClientRects().length > 0, inner: innerWidth }; })()"
Check 'I1 the drop-down stands in for the list and says how many are edited' (-not $narrow.list -and $narrow.sel -and $narrow.all -and $narrow.entry -eq '2 个栅栏' -and (Bar) -eq '同时修改 2 个栅栏：游戏、照片') "$($narrow | ConvertTo-Json -Compress); bar '$(Bar)'"
Shot 'i-narrow'
PageClick '#fenceAllBtn'; Start-Sleep -Milliseconds 700
$allBar = Bar
PageClick '#fenceAllBtn'; Start-Sleep -Milliseconds 700
Check 'I2 所有栅栏 beside the drop-down: every fence, and back' ($allBar -eq '同时修改全部 6 个栅栏' -and (Bar) -eq '' -and (PickedFence) -eq $script:Id['游戏']) "bar '$allBar' then '$(Bar)'; picked $($script:IdTitle[(PickedFence)])"
$picked = PickFence $script:Id['工作']
Check 'I3 the drop-down picks a fence' ($picked -eq $script:Id['工作'] -and "$(Js "document.getElementById('fenceTitle').value")" -eq '工作') "picked $($script:IdTitle[$picked])"
[L]::MoveWindow($sw, $r.L, $r.T, $r.R - $r.L, $r.B - $r.T, $true) | Out-Null; Start-Sleep -Milliseconds 1200
Check 'I4 wide again: the list, on the same fence' ((FenceListShown) -and (Edited) -eq '工作') "list $(FenceListShown); rows $(Edited)"

Case 'J 30 fences'
for ($i = 1; $i -le 24; $i++) { NewFence ('批 {0:d2}' -f $i) (20 + (($i - 1) % 6) * 205) (60 + [math]::Floor(($i - 1) / 6) * 135) 195 125 }
Start-Sleep -Seconds 3
FenceIds
$j = Js "(() => { const l = document.getElementById('fenceList'), f = document.getElementById('fenceListFilter'), c = document.querySelector('#fenceBody .card').getBoundingClientRect(); return { rows: l.querySelectorAll('.fence-row:not(.all)').length, filter: !f.hidden && f.getClientRects().length > 0, scrolls: l.scrollHeight > l.clientHeight, bottom: Math.round(l.getBoundingClientRect().bottom), inner: innerHeight, card: Math.round(c.top) }; })()"
Check 'J1 30 rows, a box that filters them, and the list scrolls by itself beside the settings' ($j.rows -eq 30 -and $j.filter -and $j.scrolls -and $j.bottom -le $j.inner -and $j.card -lt 220) ($j | ConvertTo-Json -Compress)
Shot 'j-thirty'
PageType '#fenceListFilter' '批 2'; Start-Sleep -Milliseconds 700
$shown = @(Js "[...document.querySelectorAll('#fenceList .fence-row:not(.all)')].map(r => r.querySelector('.name').firstChild.textContent)") -join ','
Check 'J2 the filter keeps the rows with the text' ($shown -eq '批 20,批 21,批 22,批 23,批 24') $shown
PageClick (Row '批 21'); PageClick (Row '批 23' '.box'); Start-Sleep -Milliseconds 500
PageType '#fenceListFilter' ''; Start-Sleep -Milliseconds 700
Check 'J3 the pick outlasts the filter' ((Edited) -eq '批 21,批 23' -and (Bar) -eq '同时修改 2 个栅栏：批 21、批 23') "rows $(Edited); bar '$(Bar)'"
PageClick '#fenceList .fence-row.all .name'; Start-Sleep -Milliseconds 800
$lines = @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -like '*settings: options set on several fences*' }).Count
Js "(() => { const s = document.getElementById('fenceTitleSize'); s.scrollIntoView({ block: 'center' }); s.focus(); return true; })()" | Out-Null
$t = [Diagnostics.Stopwatch]::StartNew()
[G]::Press(0x28)
for ($k = 0; $k -lt 200 -and (Toast) -notmatch '^已应用到 \d+ 个栅栏$'; $k++) { Start-Sleep -Milliseconds 25 }
$ms = $t.ElapsedMilliseconds; $notice = Toast
# The pointer on the notice keeps it (it goes after 6 s) while the fences are read.
$tr = PageRect '#toast'; [G]::MoveTo($tr.cx, $tr.cy); Start-Sleep -Milliseconds 300
# Every fence but 「桌面」, which is arranged like the desktop and has no title row.
$titles = @(PfJson fence list | Where-Object { $_ -and $_.title -and $_.kind -ne 'inbox' } | ForEach-Object { $_.title })
$large = @($titles | Where-Object { (FenceGet $_).titleSize -eq 'large' }).Count
$more = @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -like '*settings: options set on several fences*' }).Count - $lines
Check 'J4 标题字号 for all fences is one message' ($titles.Count -eq 29 -and $large -eq 29 -and $more -eq 1 -and $notice -eq '已应用到 29 个栅栏' -and $ms -lt 2000 -and (LastLine 'settings: options set on several fences' @('fences=29', 'changed=29'))) "$large of $($titles.Count) fences with a title row are 大; $more log line(s); notice '$notice' $ms ms after the key; $script:Line"
Undo
$normal = @($titles | Where-Object { (FenceGet $_).titleSize -eq 'normal' }).Count
Check 'J5 撤销 for all of them' ($normal -eq 29) "$normal of $($titles.Count) are 标准 again"
[L]::PostMessageW($sw, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null; Start-Sleep -Seconds 2
Check 'J6 the window closed: no ring is left' (RingIs @()) "ringed: $($script:Ring -join ',')"
ClearFences | Out-Null
FpScaleBack
