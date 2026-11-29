# Stress round 2026-11-27, gpu-16: an option that changes the size of a cell (图标名称, 图标大小,
# 图标间距, 视图) fitted the fence's height to all of its icons, also for a fence the user keeps
# smaller than its content: a fence of 1140 px that scrolls grew to 3708 px, and did not come
# back when the option was set back. A fence that scrolls keeps its height now; one that shows
# all its icons still fits them, and one with 自动高度 follows both ways.
#   A  a fence that scrolls, by the command line: 图标名称, 图标大小, 图标间距, 视图
#   B  a fence that shows all its icons: it still fits them, there and back
#   C  a fence with 自动高度: it fits, there and back
#   D  调整大小时按整行整列对齐 on: the scrolling fence moves by less than a row
#   E  the settings page's 栅栏 page: 图标名称 of the scrolling fence and of the auto-height one
# A debug build (the page is read over CDP):
#   run.sh --bin target/wintest-bin-debug scripts/wintest/tests/scroll-fence-options.ps1
$env:PECOFENCE_WEBVIEW_ARGS = '--remote-debugging-port=9352'
if (-not (Get-Variable Part -ErrorAction SilentlyContinue)) { $Part = 'ABCDE' }
function FH($t) { return [int](FenceGet $t).rect.h }
function SetOpt($t, $prop, $val) { Pf fence set $t $prop $val | Out-Null; Start-Sleep -Milliseconds 1300 }
function Fit($t) { $f = (FenceGet $t).fit; return "rows $($f.rows), fitting height $($f.fittingHeight), overflow $($f.overflow)" }

Case 'setup'
CloseWindows
[Anim]::Set($true)
$made = @()
foreach ($i in 1..60) { $made += (DeskFile ('sc{0:d2}.txt' -f $i)) }
foreach ($i in 1..6) { $made += (DeskFile ('fw{0:d2}.txt' -f $i)) }
foreach ($i in 1..12) { $made += (DeskFile ('au{0:d2}.txt' -f $i)) }
PfStart -Lang 'zh-CN'
Start-Sleep -Seconds 6
Pf settings set featureTips false | Out-Null
Pf settings set snapping.sizeToCells false | Out-Null
ClearFences | Out-Null
Start-Sleep -Seconds 2
Pf fence create --title '滚动' --rect '140,80,420,300' | Out-Null
Pf fence create --title '不滚动' --rect '600,80,420,300' | Out-Null
Pf fence create --title '自动' --rect '1060,80,420,300' | Out-Null
Start-Sleep -Seconds 2
foreach ($g in 0..5) { $names = @(1..10 | ForEach-Object { 'sc{0:d2}.txt' -f ($g * 10 + $_) }); Pf item move @names --to '滚动' | Out-Null }
Pf item move @(1..6 | ForEach-Object { 'fw{0:d2}.txt' -f $_ }) --to '不滚动' | Out-Null
Pf item move @(1..12 | ForEach-Object { 'au{0:d2}.txt' -f $_ }) --to '自动' | Out-Null
Start-Sleep -Seconds 2
Pf fence fit '不滚动' | Out-Null
Pf fence set '自动' autoHeight true | Out-Null
Start-Sleep -Seconds 2
$spacing0 = (FenceGet '滚动').spacingPx
Check 'setup: 滚动 scrolls, 不滚动 and 自动 show all their icons' ((FenceGet '滚动').fit.overflow -and -not (FenceGet '不滚动').fit.overflow -and -not (FenceGet '自动').fit.overflow) "滚动: $(Fit '滚动'), $(FH '滚动') px; 不滚动: $(Fit '不滚动'), $(FH '不滚动') px; 自动: $(Fit '自动'), $(FH '自动') px"

if ($Part -match 'A') {
  Case 'A a fence that scrolls keeps its height when an option changes its cells (command line)'
  $h0 = FH '滚动'
  foreach ($o in @(@('labelLines', 1, 2), @('labelLines', 0, 2), @('iconSize', 64, 48), @('iconSize', 32, 48), @('spacingPx', -12, $spacing0), @('layout', 'list', 'icons'), @('layout', 'details', 'icons'))) {
    SetOpt '滚动' $o[0] $o[1]; $h1 = FH '滚动'; $f1 = Fit '滚动'
    SetOpt '滚动' $o[0] $o[2]; $h2 = FH '滚动'
    Check "A $($o[0]) $($o[1]), then back to $($o[2]): the height stays" ($h1 -eq $h0 -and $h2 -eq $h0) "$h0 px before, $h1 px with $($o[0]) $($o[1]) ($f1), $h2 px back at $($o[2])"
    if ($h2 -ne $h0) { Pf fence move '滚动' --rect "140,80,420,$h0" | Out-Null; Start-Sleep -Milliseconds 800 }
  }
}

if ($Part -match 'B') {
  Case 'B a fence that shows all its icons still fits them, there and back'
  $h0 = FH '不滚动'
  SetOpt '不滚动' 'labelLines' 0; $h1 = FH '不滚动'; $f1 = (FenceGet '不滚动').fit
  SetOpt '不滚动' 'labelLines' 2; $h2 = FH '不滚动'
  Check 'B 图标名称 off: the fence gets lower and still shows every icon; two lines again: the height it had' ($h1 -lt $h0 -and -not $f1.overflow -and $h1 -eq [int]$f1.fittingHeight -and $h2 -eq $h0) "$h0 px, $h1 px without names (fitting height $($f1.fittingHeight)), $h2 px back at two lines"
  SetOpt '不滚动' 'iconSize' 64; $h3 = FH '不滚动'; $f3 = (FenceGet '不滚动').fit
  SetOpt '不滚动' 'iconSize' 48; $h4 = FH '不滚动'
  Check 'B 图标大小 64: the fence gets higher and shows every icon; 48 again: the height it had' ($h3 -gt $h0 -and -not $f3.overflow -and $h4 -eq $h0) "$h0 px, $h3 px at 64 (fitting height $($f3.fittingHeight)), $h4 px back at 48"
}

if ($Part -match 'C') {
  Case 'C a fence with 自动高度 follows its icons, there and back'
  $h0 = FH '自动'
  SetOpt '自动' 'labelLines' 1; $h1 = FH '自动'; $f1 = (FenceGet '自动').fit
  SetOpt '自动' 'labelLines' 2; $h2 = FH '自动'
  Check 'C 图标名称 one line: lower, every icon shown; two lines again: the height it had' ($h1 -lt $h0 -and -not $f1.overflow -and $h2 -eq $h0) "$h0 px, $h1 px with one line, $h2 px back at two"
  SetOpt '自动' 'iconSize' 64; $h3 = FH '自动'; $f3 = (FenceGet '自动').fit
  SetOpt '自动' 'iconSize' 48; $h4 = FH '自动'
  Check 'C 图标大小 64: higher, every icon shown; 48 again: the height it had' ($h3 -gt $h0 -and -not $f3.overflow -and $h4 -eq $h0) "$h0 px, $h3 px at 64, $h4 px back at 48"
}

if ($Part -match 'D') {
  Case 'D with 调整大小时按整行整列对齐 the scrolling fence moves by less than a row'
  Pf settings set snapping.sizeToCells true | Out-Null; Start-Sleep -Milliseconds 800
  $h0 = FH '滚动'
  SetOpt '滚动' 'labelLines' 1; $h1 = FH '滚动'
  SetOpt '滚动' 'labelLines' 2; $h2 = FH '滚动'
  Check 'D 图标名称 one line and two again: the height stays within a row of what it was' ([math]::Abs($h1 - $h0) -lt 96 -and [math]::Abs($h2 - $h0) -lt 96) "$h0 px, $h1 px with one line, $h2 px back at two"
  Pf settings set snapping.sizeToCells false | Out-Null; Start-Sleep -Milliseconds 800
  Pf fence move '滚动' --rect "140,80,420,300" | Out-Null; Start-Sleep -Milliseconds 800
}

if ($Part -match 'E') {
  Case 'E the settings page: 图标名称 of the scrolling fence and of the auto-height one'
  $ok = PfSettings
  Check 'E settings page open' $ok ''
  function PageLines($title, $lines) {
    $id = (FenceGet $title).id
    Js "(() => { document.querySelector('[data-page=fences]').click(); const s = document.getElementById('fenceSel'); s.value = '$id'; s.dispatchEvent(new Event('change')); return true; })()" | Out-Null
    Start-Sleep -Milliseconds 900
    Js "(() => { const s = document.getElementById('fenceLabelLines'); s.value = '$lines'; s.dispatchEvent(new Event('change')); return true; })()" | Out-Null
    Start-Sleep -Milliseconds 1400
  }
  $h0 = FH '滚动'
  PageLines '滚动' 1; $h1 = FH '滚动'; $l1 = (FenceGet '滚动').labelLines
  PageLines '滚动' 2; $h2 = FH '滚动'
  Check 'E the scrolling fence: 图标名称 一行 on the page, then 两行: the height stays' ($l1 -eq 1 -and $h1 -eq $h0 -and $h2 -eq $h0) "$h0 px, $h1 px with one line (labelLines $l1), $h2 px back at two"
  $a0 = FH '自动'
  PageLines '自动' 1; $a1 = FH '自动'
  PageLines '自动' 2; $a2 = FH '自动'
  Check 'E the auto-height fence: lower with one line, the height it had with two' ($a1 -lt $a0 -and $a2 -eq $a0) "$a0 px, $a1 px with one line, $a2 px back at two"
  $sw = [G]::FindWindowW('PecoFence.Settings', [NullString]::Value); $res = [IntPtr]::Zero
  if ($sw -ne [IntPtr]::Zero) { [G]::SendMessageTimeoutW($sw, 0x10, [IntPtr]0, [IntPtr]0, 2, 5000, [ref]$res) | Out-Null; Start-Sleep -Seconds 1 }
}

Case 'cleanup'
PfQuit
foreach ($p in $made) { Remove-Item -LiteralPath $p -Force -ErrorAction SilentlyContinue }
Check 'cleanup' $true ''
