# 撤销提示 (feedback #185, #188): the card 「已删除栅栏」 with 撤销 after a fence is deleted from
# its menu leaves by itself after 10 s (it stayed 30 s); Settings › 常规 › 撤销提示 off
# (`undoNotices`) shows no card, and Ctrl+Z on a fence still brings the fence back.
# Each undo card shows once (round 2026-11-27, 「每次删除一个 fence 的时候都会提醒我可以撤销」):
# the card after a delete for delete 1 and not for 2 or 3, the same for the card after
# 「立即应用」 of the rules and the card after a fence was sent to another virtual desktop, each
# kind by itself; a restart keeps it; with the switch off nothing shows and nothing is used up;
# Ctrl+Z still undoes a delete that got no card.
#   run.sh --bin target/wintest-bin-debug --var Part=P tests/undo-notices.ps1   the switch on the
#                                       settings page in Chinese (CDP: a debug build), with a shot
if (-not $Part) { $Part = 'A' }
if ($Part -eq 'P') {
Case 'settings page switch'
CloseWindows
if ($PfDebugBuild) { $env:PECOFENCE_WEBVIEW_ARGS = '--remote-debugging-port=9352' }
PfStart -Lang zh-CN
$ok = PfSettings
Check 'settings open over CDP' $ok "debug=$PfDebugBuild"
PageRect '[data-bind=featureTips]' | Out-Null
Start-Sleep -Milliseconds 500
$r = PageRect '[data-bind=featureTips]'
$w = Rect ([G]::FindWindowW('PecoFence.Settings', [NullString]::Value))
if ($r) { Crop 'p-general-tips' ($w.L + 8) ($r.y - 150) ($w.R - $w.L - 16) 330 | Out-Null }
$card = Js "(() => { const t = document.querySelector('[data-bind=undoNotices]'); if (!t) return null; const c = t.closest('.card'); return { title: c.querySelector('.t').textContent, says: c.querySelector('.s').textContent, on: t.getAttribute('aria-checked'), page: t.closest('section').id }; })()"
Check '常规 has 撤销提示, on' ($card -and $card.title -eq '撤销提示' -and $card.on -eq 'true' -and $card.page -eq 'page-general') ($card | ConvertTo-Json -Compress)
Check 'its description says the first time only, and that off shows none' ($card -and $card.says -match '^第一次删除栅栏' -and $card.says -match '之后不再显示' -and $card.says -match '关闭后一次也不显示') "$($card.says)"
if ($card) {
  PageClick '[data-bind=undoNotices]'
  Start-Sleep -Seconds 1
  Check 'a click on the switch turns undoNotices off' ((Pf settings get undoNotices) -match 'false') ((Pf settings get undoNotices) -join ' ')
  PageClick '[data-bind=undoNotices]'
  Start-Sleep -Seconds 1
}
Check 'a second click turns it back on' ((Pf settings get undoNotices) -match 'true') ((Pf settings get undoNotices) -join ' ')
PageType '#settingsSearch' '删除提示'
Start-Sleep -Milliseconds 800
$hits = Js "document.getElementById('settingsSearchList').textContent"
Check "查找设置: '删除提示' finds 撤销提示" ($hits -match '撤销提示') $hits
PageType '#settingsSearch' ''
PfQuit
}

if ($Part -eq 'A') {
Case 'setup'
CloseWindows
VdTwo 'One' 'Two'
PfStart
ClearFences | Out-Null
Pf fence create --title 'Keep' --rect '120,120,320,220' | Out-Null
Pf fence create --title 'Other' --rect '120,420,320,220' | Out-Null
function NoticeWin() {
  foreach ($n in @([W]::Tops('PecoFence.Notice'))) { if ([G]::IsWindowVisible($n)) { return $n } }
  return [IntPtr]::Zero
}
function WaitNotice($sec = 6) {
  for ($i = 0; $i -lt $sec * 5; $i++) { $n = NoticeWin; if ($n -ne [IntPtr]::Zero) { return $n }; Start-Sleep -Milliseconds 200 }
  return [IntPtr]::Zero
}
function WaitNoNotice($sec = 14) {
  for ($i = 0; $i -lt $sec * 5; $i++) { if ((NoticeWin) -eq [IntPtr]::Zero) { return $true }; Start-Sleep -Milliseconds 200 }
  return $false
}
function HasFence($title) { return [bool](@(PfJson fence list) | Where-Object { $_ -and $_.title -eq $title }) }
# An empty fence deleted from its title menu (no question asked); returns what was picked.
function MenuDelete($title) {
  $f = FenceGet $title
  $r = $f.windowRect
  [G]::RClick([int]($r.x + 50), [int]($r.y + 14))
  return (MenuPick 'Delete fence')
}
# Ctrl+Z with the keyboard in the fence 「Keep」.
function CtrlZ() {
  $k = FenceGet 'Keep'
  [G]::Click([int]($k.windowRect.x + 160), [int]($k.windowRect.y + 120)); Start-Sleep -Milliseconds 500
  Chord 0x11 0x5A; Start-Sleep -Seconds 2
  ParkMouse
}
# Which undo cards notices.json keeps as shown, and how many log lines of this run match.
function Shown() { $j = Get-Content (Join-Path (Split-Path ((PfJson paths).config)) 'notices.json') -Raw -ErrorAction SilentlyContinue | ConvertFrom-Json; return "delete=$([bool]$j.undoDeleteShown) rules=$([bool]$j.undoRulesShown) desktops=$([bool]$j.undoDesktopsShown)" }
function Lines($regex) { return @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match $regex }).Count }
$Before = 'undo notice not shown: one of its kind was shown before'

Case 'switch off: no card, and none is used up'
Pf settings set undoNotices false | Out-Null
Start-Sleep -Milliseconds 500
$val = (Pf settings get undoNotices) -join ' '
Check 'settings set undoNotices false is taken' ($val -match 'false') "get: '$val'"
Pf fence create --title 'Gone B' --rect '520,420,320,220' | Out-Null
Start-Sleep -Seconds 1
$picked = MenuDelete 'Gone B'
$n = WaitNotice 4
ParkMouse
$gone = -not (HasFence 'Gone B')
Check 'with 撤销提示 off the fence is deleted and no card shows' ($gone -and $n -eq [IntPtr]::Zero) "picked '$picked'; deleted=$gone; card '$([L]::Text($n))'"
$logged = Lines 'undo notice not shown: 撤销提示 is off'
Check 'the log says why no card showed' ($logged -ge 1) "lines=$logged"
CtrlZ
$back = HasFence 'Gone B'
Check 'Ctrl+Z still brings it back with the switch off' $back "Gone B listed: $back"
Check 'the delete with the switch off did not use the card up' ((Shown) -match 'delete=False') (Shown)
Pf settings set undoNotices true | Out-Null

Case 'the first delete: the card, for 10 seconds'
Pf fence create --title 'Gone A' --rect '520,140,320,220' | Out-Null
Start-Sleep -Seconds 1
$picked = MenuDelete 'Gone A'
$n = WaitNotice 6
$t0 = Get-Date
ParkMouse
Check 'deleting a fence from its menu shows the undo card' ($n -ne [IntPtr]::Zero) "picked '$picked'; card '$([L]::Text($n))'"
$r = Rect $n
if ($r.R -gt $r.L) { Crop 'card-deleted' ($r.L - 12) ($r.T - 12) ($r.R - $r.L + 24) ($r.B - $r.T + 24) | Out-Null }
Start-Sleep -Milliseconds ([Math]::Max(0, 8000 - ((Get-Date) - $t0).TotalMilliseconds))
$at8 = (NoticeWin) -ne [IntPtr]::Zero
Start-Sleep -Milliseconds ([Math]::Max(0, 12500 - ((Get-Date) - $t0).TotalMilliseconds))
$at12 = (NoticeWin) -ne [IntPtr]::Zero
Check 'the card is still there after 8 s' $at8 "visible at 8 s: $at8"
Check 'the card is gone after 12 s (it stayed 30 s)' (-not $at12) "visible at 12.5 s: $at12"
Shot 'after-12s'

Case 'Ctrl+Z after the card went'
CtrlZ
$back = HasFence 'Gone A'
Check 'Ctrl+Z on a fence brings the deleted fence back' $back "Gone A listed: $back"

Case 'the second and the third delete: no card'
foreach ($i in 2, 3) {
  $was = Lines $Before
  $picked = MenuDelete 'Gone A'
  $n = WaitNotice 4
  ParkMouse
  $gone = -not (HasFence 'Gone A')
  Check "delete $($i): the fence is deleted and no card shows" ($gone -and $n -eq [IntPtr]::Zero) "picked '$picked'; deleted=$gone; card '$([L]::Text($n))'"
  Check "delete $($i): the log says a card of this kind was shown before" ((Lines $Before) -eq $was + 1) "lines before $was, now $(Lines $Before)"
  if ($i -eq 2) { Shot 'second-delete-no-card' }
  CtrlZ
  $back = HasFence 'Gone A'
  Check "delete $($i): Ctrl+Z still brings the fence back" $back "Gone A listed: $back"
}
Check 'notices.json keeps the delete card as shown, the other two not' ((Shown) -eq 'delete=True rules=False desktops=False') (Shown)

Case 'the card after 立即应用: once, by itself'
# A file the rule sends to 「Keep」, put back on the desktop each time: 立即应用 sorts it again.
Pf rule add --name UnRule --ext unx --to Keep | Out-Null
$file = DeskFile 'un-sorted.unx'
$in = WaitItemFence 'un-sorted.unx' 'Keep' 8
foreach ($i in 1, 2) {
  Pf item move $file --to Desktop | Out-Null
  Start-Sleep -Seconds 1
  $was = Lines $Before
  $picked = TrayPick 'Apply sorting rules now'
  $n = WaitNotice 4
  ParkMouse
  $now = WaitItemFence 'un-sorted.unx' 'Keep' 6
  if ($i -eq 1) {
    Check 'the first 立即应用 after three deletes shows its card' ($picked -and $now -eq 'Keep' -and $n -ne [IntPtr]::Zero -and (Lines 'undo notice shown for the rules applied') -eq 1) "picked '$picked'; file in '$now'; card '$([L]::Text($n))'"
    WaitNoNotice 14 | Out-Null
  } else {
    Check 'the second 立即应用 sorts the file and shows no card' ($picked -and $now -eq 'Keep' -and $n -eq [IntPtr]::Zero -and (Lines $Before) -eq $was + 1) "picked '$picked'; file in '$now'; card '$([L]::Text($n))'; log lines before $was, now $(Lines $Before)"
  }
}
CloseToast
Check 'notices.json: the delete and the rules card shown, the desktops card not' ((Shown) -eq 'delete=True rules=True desktops=False') (Shown)

Case 'the card after a fence was sent to another virtual desktop: once'
foreach ($i in 1, 2) {
  $was = Lines $Before
  $sub = VdSubmenu 'Other'
  Start-Sleep -Milliseconds 400
  # Task View of Windows Server 2022 has another layout: VdTwo names nothing there.
  $picked = MenuPick '^(Two|Desktop 2)' $sub
  $n = WaitNotice 4
  ParkMouse
  $left = (FVis 'Other') -eq $false
  if ($i -eq 1) {
    Check 'the first fence sent to another desktop shows its card' ($left -and $n -ne [IntPtr]::Zero -and (Lines 'undo notice shown for the fence sent to another desktop') -eq 1) "picked '$picked'; left=$left; card '$([L]::Text($n))'"
    # Its 撤销 brings the fence back to every desktop.
    if ($n -ne [IntPtr]::Zero) { $r = Rect $n; [G]::Click($r.R - 50, $r.B - 30); Start-Sleep -Milliseconds 1500; ParkMouse }
    Check 'its 撤销 brings the fence back' ((FVis 'Other') -eq $true) "visible=$(FVis 'Other')"
  } else {
    Check 'the second one leaves this desktop and shows no card' ($left -and $n -eq [IntPtr]::Zero -and (Lines $Before) -eq $was + 1) "picked '$picked'; left=$left; card '$([L]::Text($n))'; log lines before $was, now $(Lines $Before)"
    CtrlZ
    Check 'Ctrl+Z still brings that fence back' ((FVis 'Other') -eq $true) "visible=$(FVis 'Other')"
  }
}
Check 'notices.json: all three shown' ((Shown) -eq 'delete=True rules=True desktops=True') (Shown)

Case 'a restart keeps it'
PfStart
Start-Sleep -Seconds 1
$picked = MenuDelete 'Gone A'
$n = WaitNotice 4
ParkMouse
$gone = -not (HasFence 'Gone A')
Check 'after a restart a delete shows no card' ($gone -and $n -eq [IntPtr]::Zero -and (Lines $Before) -eq 1) "picked '$picked'; deleted=$gone; card '$([L]::Text($n))'; log lines $(Lines $Before); $(Shown)"
CtrlZ
Check 'and Ctrl+Z brings the fence back' (HasFence 'Gone A') "Gone A listed: $(HasFence 'Gone A')"
PfQuit
VdOnlyOne
ClearPfNotices
Remove-Item -LiteralPath (Join-Path $PfDesk 'un-sorted.unx') -Force -ErrorAction SilentlyContinue
}
