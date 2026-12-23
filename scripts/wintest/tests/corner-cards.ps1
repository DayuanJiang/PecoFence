# The cards in the corner that tell of a release and ask for a Store rating (round 2026-11-27).
# Chinese interface; a 1600x900 box at 100 %.
#   run.sh --var Part=W ...  what's new: a new install gets the first-run tips and no what's-new
#                            card; an install that updated (its notices.json names card 2, as
#                            0.5.2 to 0.5.6 leave it) gets 「右键菜单可以换成 Windows 11 样式」
#                            once; its button switches 菜单样式 at once, with no window opened,
#                            and the next right-click shows the look; the next start shows
#                            nothing. No card where the menus have the look already or cannot
#                            have it (PECOFENCE_CLASSIC_MENUS stands for Windows 10 here).
#   run.sh --var Part=U --extra <dir> ...  the same with real older releases: every folder
#                            <dir>\old-<version> holds that release's portable files (0.4.0,
#                            0.5.0, 0.5.1). Each runs once on fresh data, then this build starts
#                            on what it left.
#   run.sh --var Part=R ...  the rating card. PECOFENCE_RATING_PROMPT=now makes the build count
#                            as the Store edition; rating.json beside config.json says since
#                            when PecoFence is in use and which cards came. No card by itself;
#                            the card right after an item was opened from a fence; left alone
#                            it comes again three days later, three cards in all; × or the
#                            button end it; a record of 0.5.1 counts as one card; not in the
#                            first week; not while another card is up; a full-screen
#                            program takes the card away and it comes again later.
#   run.sh --var Part=A ...  Settings › 关于: the row 「给 PecoFence 评分」 in the Store edition
#                            only, and its button (a debug build: the page over CDP).
# Without --var: W and R, and A on a debug build.
if (-not $Part) { $Part = if ($PfDebugBuild) { 'WRA' } else { 'WR' } }
$TNew = '右键菜单可以换成 Windows 11 样式'
$TRate = '喜欢 PecoFence 吗？'
function NoticeWin() {
  $n = [G]::FindWindowW('PecoFence.Notice', [NullString]::Value)
  if ($n -ne [IntPtr]::Zero -and [G]::IsWindowVisible($n)) { return $n }
  return [IntPtr]::Zero
}
function WaitNotice($sec = 6) {
  for ($i = 0; $i -lt $sec * 5; $i++) { $n = NoticeWin; if ($n -ne [IntPtr]::Zero) { Start-Sleep -Milliseconds 400; return $n }; Start-Sleep -Milliseconds 200 }
  return [IntPtr]::Zero
}
function WaitNoNotice($sec = 6) {
  for ($i = 0; $i -lt $sec * 5; $i++) { if ((NoticeWin) -eq [IntPtr]::Zero) { return $true }; Start-Sleep -Milliseconds 200 }
  return $false
}
function NoticeTitle() { $n = NoticeWin; if ($n -eq [IntPtr]::Zero) { return '' }; return [L]::Text($n) }
# The card's button (16 px padding, 32 px tall, at the right) and its × at 100 %.
function CardButton() { $r = Rect (NoticeWin); [G]::Click($r.R - 46, $r.B - 32); Start-Sleep -Milliseconds 900 }
function CardCross() { $r = Rect (NoticeWin); [G]::Click($r.R - 24, $r.T + 24); Start-Sleep -Milliseconds 300; ParkMouse 700 450 }
# The corner of the screen with the card, the same rectangle on every build.
function ShotCorner($name) { Start-Sleep -Milliseconds 400; Crop $name 1000 560 600 340 | Out-Null }
function CloseHost($cls) {
  $h = [G]::FindWindowW($cls, [NullString]::Value); $r = [IntPtr]::Zero
  if ($h -ne [IntPtr]::Zero) { [G]::SendMessageTimeoutW($h, 0x10, [IntPtr]0, [IntPtr]0, 2, 5000, [ref]$r) | Out-Null }
  for ($i = 0; $i -lt 50 -and [G]::FindWindowW($cls, [NullString]::Value) -ne [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 100 }
}
# Starts the build like PfStart, without --test-script: the cards may show.
function PfStartPlain() {
  if (PfAlive) { PfQuit }
  $cur = PfLogPath
  if (Test-Path $cur) {
    New-Item -ItemType Directory -Force "$PfRun\logs" | Out-Null
    $n = @(Get-ChildItem "$PfRun\logs\app-*.log" -ErrorAction SilentlyContinue).Count + 1
    Copy-Item $cur "$PfRun\logs\app-$n.log"
  }
  if (-not (Test-Path "$PfApp\pecofence.exe")) { Copy-Item "$PfBin\*" $PfApp -Force }
  $env:PECOFENCE_INSTANCE = $PfInst
  $env:RUST_LOG = 'pecofence=debug'
  $script:Started = Get-Date
  Start-Process "$PfApp\pecofence.exe" -ArgumentList '--portable' -WorkingDirectory $PfApp
  $h = WaitWin 'PecoFence.Control' 20 -Hidden
  Log "started plain $PfInst control=$h"
  Start-Sleep -Seconds 3
}
function Since() { return [int]((Get-Date) - $script:Started).TotalSeconds }
function CfgFile($name) { return (Join-Path $script:CfgDir $name) }
function ReadJson($name) { $j = Get-Content (CfgFile $name) -Raw -ErrorAction SilentlyContinue; if ($j) { return ($j | ConvertFrom-Json) }; return $null }
function JsonText($name) { $j = Get-Content (CfgFile $name) -Raw -ErrorAction SilentlyContinue; if ($j) { return ($j -replace '\s+', ' ') }; return '(none)' }
function WriteJson($name, $value) { [IO.File]::WriteAllText((CfgFile $name), ($value | ConvertTo-Json), (New-Object Text.UTF8Encoding($false))) }
# Unix seconds $n days ago.
function DaysAgo($n) { return [int64]([DateTimeOffset]::UtcNow.ToUnixTimeSeconds() - $n * 86400) }
# A text file in the fence 「Cards」: opening it starts Notepad.
function OpenItem() {
  $p = ItemAt 'Cards' 'cards-open'
  if (-not $p) { return $false }
  DoubleClick $p[0] $p[1]
  for ($i = 0; $i -lt 25 -and -not (Get-Process notepad -ErrorAction SilentlyContinue); $i++) { Start-Sleep -Milliseconds 200 }
  $script:OpenedAt = Since
  ParkMouse 700 450
  return [bool](Get-Process notepad -ErrorAction SilentlyContinue)
}
function CloseOpened() { Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep -Milliseconds 300 }
# PecoFence again as the Store edition with this rating.json ($null: none).
function StartRated($rating) {
  if (PfAlive) { PfQuit }
  if ($rating) { WriteJson 'rating.json' $rating } else { Remove-Item (CfgFile 'rating.json') -ErrorAction SilentlyContinue }
  $env:PECOFENCE_RATING_PROMPT = 'now'
  PfStartPlain
  CloseOpened
  ParkMouse 700 450
}
# A first start under a test script (no tips), Chinese, one fence with one text file.
function Setup() {
  CloseWindows
  PfStart -Lang 'zh-CN'
  Pf settings set featureTips false | Out-Null
  $script:CfgDir = Split-Path ((PfJson paths).config)
  ClearFences | Out-Null
  Pf fence create --title Cards --rect '300,150,360,220' | Out-Null
  DeskFile 'cards-open.txt' | Out-Null
  Start-Sleep -Seconds 2
  Pf item move "$PfDesk\cards-open.txt" --to Cards | Out-Null
  Start-Sleep -Seconds 1
  Log "setup: $((PfJson item list) | ForEach-Object { "$($_.name)@$($_.fenceTitle)" }); notices $(JsonText 'notices.json')"
}

# ---- Part W: the what's-new card
function PartW() {
  trap { PfTrap $_; continue }
  Case 'whats-new: a new install'
  CloseWindows
  PfStartPlain
  $n = WaitNotice 12
  $script:CfgDir = Split-Path ((PfJson paths).config)
  Check 'a first start shows a tip, not the what''s-new card' ((NoticeTitle) -match '^(Tip|小技巧) 1/') "title='$(NoticeTitle)'"
  Check 'notices.json: the card of this build counts as seen (whatsNew 3)' ((ReadJson 'notices.json').whatsNew -eq 3) (JsonText 'notices.json')
  CardCross
  Pf settings set language zh-CN | Out-Null
  Pf settings set featureTips false | Out-Null
  ClearFences | Out-Null
  Pf fence create --title Cards --rect '300,120,360,220' | Out-Null
  DeskFile 'cards-menu.txt' | Out-Null
  Start-Sleep -Seconds 2
  Pf item move "$PfDesk\cards-menu.txt" --to Cards | Out-Null
  Start-Sleep -Seconds 1
  # What a menu of the icon looks like: the log's word for it.
  function MenuLook() {
    $p = ItemPt 'Cards' 'cards-menu'; [G]::RClick($p[0], $p[1]); $m = MenuWin 8; Start-Sleep -Milliseconds 700
    if ($args[0]) { Crop $args[0] 280 100 700 750 | Out-Null }
    CloseMenus; ParkMouse 700 450
    return "$(PfLogAll | Where-Object { $_ -match 'popup menu look look="([^"]*)"' } | Sort-Object | Select-Object -Last 1)" -replace '^.*popup menu look look="([^"]*)".*$', '$1'
  }

  Case 'whats-new: no card where there is nothing to offer'
  foreach ($why in 'the menus are Windows'' to draw', 'the menus have the look already') {
    PfQuit
    $rec = ReadJson 'notices.json'; $rec.whatsNew = 2; WriteJson 'notices.json' $rec
    if ($why -match 'draw') { $env:PECOFENCE_CLASSIC_MENUS = '1' }
    PfStartPlain
    Remove-Item Env:\PECOFENCE_CLASSIC_MENUS -ErrorAction SilentlyContinue
    $n = WaitNotice 8
    # Where the menus cannot have the look today the card is kept for the day they can.
    $seen = (ReadJson 'notices.json').whatsNew
    Check "no card: $why" ($n -eq [IntPtr]::Zero -and $seen -eq $(if ($why -match 'draw') { 2 } else { 3 })) "title='$(NoticeTitle)' menuStyle $(Pf settings get menuStyle) whatsNew $seen"
    Pf settings set menuStyle $(if ($why -match 'draw') { 'windows11' } else { 'compact' }) | Out-Null
  }

  Case 'whats-new: an install that updated'
  PfQuit
  $rec = ReadJson 'notices.json'; $rec.whatsNew = 2; WriteJson 'notices.json' $rec
  PfStartPlain
  ParkMouse 700 450
  $n = WaitNotice 12
  $r = if ($n -ne [IntPtr]::Zero) { Rect $n } else { @{ L = 0; T = 0; R = 0; B = 0 } }
  Check 'the start after the update shows 「右键菜单可以换成 Windows 11 样式」' ((NoticeTitle) -eq $TNew) "title='$(NoticeTitle)' card $($r.R - $r.L)x$($r.B - $r.T)"
  ShotCorner 'w-updated'
  Check 'notices.json: seen (whatsNew 3)' ((ReadJson 'notices.json').whatsNew -eq 3) (JsonText 'notices.json')
  $was = MenuLook
  if ($n -ne [IntPtr]::Zero) { CardButton }
  Check 'the card is gone after its button' (WaitNoNotice 5) "title='$(NoticeTitle)'"
  $style = "$(Pf settings get menuStyle)"; $now = MenuLook 'w-menu-after'
  Check 'the button switches 菜单样式 at once: the next right-click shows the look' ($was -eq 'classic' -and $style -match 'windows11' -and $now -eq 'windows 11') "menu before '$was'; menuStyle $style; menu after '$now'"
  Check 'and no window opens' ([G]::FindWindowW('PecoFence.Settings', [NullString]::Value) -eq [IntPtr]::Zero) ''

  Case 'whats-new: the next start'
  PfStartPlain
  $n = WaitNotice 8
  Check 'the next start shows no card' ($n -eq [IntPtr]::Zero) "title='$(NoticeTitle)' $(JsonText 'notices.json')"
  PfQuit
}

# ---- Part U: real older releases, then this build on what they left
function PartU() {
  trap { PfTrap $_; continue }
  $olds = @(Get-ChildItem $PfExtra -Directory -Filter 'old-*' -ErrorAction SilentlyContinue | Sort-Object Name)
  Case 'whats-new: older releases'
  Check 'the older releases are in --extra' ($olds.Count -gt 0) "$PfExtra\old-<version>: $($olds.Count)"
  foreach ($old in $olds) {
    $ver = $old.Name -replace '^old-', ''
    Case "whats-new: updated from $ver"
    if (PfAlive) { PfQuit }
    Remove-Item -Recurse -Force "$PfApp\*" -ErrorAction SilentlyContinue
    Copy-Item "$($old.FullName)\*" $PfApp -Recurse -Force
    PfStartPlain
    $n = WaitNotice 12
    $script:CfgDir = Split-Path ((PfJson paths).config)
    $first = NoticeTitle
    CardCross
    Pf settings set language zh-CN | Out-Null
    Pf settings set featureTips false | Out-Null
    Start-Sleep -Seconds 1
    PfQuit
    $left = JsonText 'notices.json'
    Check "$ver ran first on fresh data and left its record" ($first -match '^(Tip|小技巧) 1/' -and (ReadJson 'notices.json').whatsNew -lt 3) "first card='$first' $left"
    Copy-Item "$PfBin\*" $PfApp -Force
    PfStartPlain
    ParkMouse 700 450
    $n = WaitNotice 12
    Check "the first start after the update from $ver shows the card" ((NoticeTitle) -eq $TNew) "title='$(NoticeTitle)'"
    ShotCorner "u-from-$ver"
    CardCross
    PfStartPlain
    $n = WaitNotice 8
    Check "the second start after the update from $ver shows none" ($n -eq [IntPtr]::Zero) "title='$(NoticeTitle)' $(JsonText 'notices.json')"
    PfQuit
  }
}

# ---- Part R: the rating card
function PartR() {
  trap { PfTrap $_; continue }
  Case 'rating: setup'
  Setup
  $times = @()

  Case 'rating: nobody opens anything'
  StartRated @{ firstSeen = (DaysAgo 8) }
  $n = WaitNotice 80
  $at = Since
  Check 'in use for 8 days, 80 s after a start, no item opened: no card' ($n -eq [IntPtr]::Zero) "title='$(NoticeTitle)' $at s after the start"
  if ($n -ne [IntPtr]::Zero) { $times += "a card '$(NoticeTitle)' $at s after the start, nothing opened"; ShotCorner 'r-by-itself' }

  Case 'rating: an item opened from a fence'
  $before = NoticeTitle
  $opened = OpenItem
  $n = WaitNotice 6
  $at = Since
  Check 'the card comes right after the item opened' ($opened -and $before -eq '' -and (NoticeTitle) -eq $TRate) "opened=$opened at $script:OpenedAt s; card before='$before' after='$(NoticeTitle)' at $at s"
  $times += "item opened at $script:OpenedAt s: card before='$before', after='$(NoticeTitle)' at $at s"
  ShotCorner 'r-after-open'
  $j = ReadJson 'rating.json'
  Check 'rating.json: one card, not answered; asked, which older versions read' ($j.shown -eq 1 -and $j.asked -eq $true -and -not $j.answered -and $j.lastShown -gt (DaysAgo 1)) (JsonText 'rating.json')
  CloseOpened

  Case 'rating: a card left alone'
  ParkMouse 700 450
  $gone = WaitNoNotice 45
  $j = ReadJson 'rating.json'
  Check 'left alone, the card goes by itself and is not answered' ($gone -and $j.shown -eq 1 -and -not $j.answered) "gone=$gone $(JsonText 'rating.json')"
  Check 'the log says it was left alone' ([bool](PfWaitLog 'rating card ended.*untouched=true' 5)) "$(PfWaitLog 'rating card ended' 1)"
  $opened = OpenItem; $n = WaitNotice 4; CloseOpened
  Check 'another item opened the same day: no second card' ($opened -and $n -eq [IntPtr]::Zero) "title='$(NoticeTitle)'"
  $times += "second open, the same day: card='$(NoticeTitle)'"

  Case 'rating: three days later'
  StartRated @{ firstSeen = (DaysAgo 11); asked = $true; shown = 1; lastShown = (DaysAgo 3.01) }
  $opened = OpenItem; $n = WaitNotice 6; CloseOpened
  Check 'three days after a card that was left alone: the second card' ($opened -and (NoticeTitle) -eq $TRate -and (ReadJson 'rating.json').shown -eq 2) "title='$(NoticeTitle)' $(JsonText 'rating.json')"
  $times += "three days later, item opened: card='$(NoticeTitle)'"
  if ($n -ne [IntPtr]::Zero) { CardCross }
  Check '× closes the card and ends the asking' ((WaitNoNotice 4) -and (ReadJson 'rating.json').answered -eq $true) (JsonText 'rating.json')
  StartRated @{ firstSeen = (DaysAgo 14); asked = $true; shown = 2; lastShown = (DaysAgo 3.01); answered = $true }
  $opened = OpenItem; $n = WaitNotice 4; CloseOpened
  Check 'three more days after ×: no card' ($opened -and $n -eq [IntPtr]::Zero) "title='$(NoticeTitle)'"
  $times += "three more days later, after ×: card='$(NoticeTitle)'"

  Case 'rating: three cards in all'
  StartRated @{ firstSeen = (DaysAgo 30); asked = $true; shown = 3; lastShown = (DaysAgo 10) }
  $opened = OpenItem; $n = WaitNotice 4; CloseOpened
  Check 'three cards were left alone: no fourth' ($opened -and $n -eq [IntPtr]::Zero) "title='$(NoticeTitle)'"

  Case 'rating: a record of 0.5.1'
  StartRated @{ firstSeen = (DaysAgo 30); asked = $true }
  $opened = OpenItem; $n = WaitNotice 6; CloseOpened
  Check 'asked once by 0.5.1 or older: that was one card, the second comes' ($opened -and (NoticeTitle) -eq $TRate -and (ReadJson 'rating.json').shown -eq 2) "title='$(NoticeTitle)' $(JsonText 'rating.json')"
  if ($n -ne [IntPtr]::Zero) { CardButton }
  # Without a package the Store's page is opened; the box has no Store, Windows asks for an app.
  $line = PfWaitLog 'store rating dialog (unavailable|closed)' 10
  Start-Sleep -Seconds 2
  Shot 'r-button'
  Get-Process OpenWith -ErrorAction SilentlyContinue | Stop-Process -Force
  Check 'the button asks for the Store''s rating and ends the asking' ($line -and (ReadJson 'rating.json').answered -eq $true) "$line | $(JsonText 'rating.json')"

  Case 'rating: the first week'
  StartRated @{ firstSeen = (DaysAgo 6) }
  $opened = OpenItem; $n = WaitNotice 4; CloseOpened
  Check 'in use for 6 days: no card' ($opened -and $n -eq [IntPtr]::Zero) "title='$(NoticeTitle)'"

  Case 'rating: another card is up'
  PfQuit
  $rec = ReadJson 'notices.json'; $rec.whatsNew = 1; WriteJson 'notices.json' $rec
  StartRated @{ firstSeen = (DaysAgo 8) }
  $n = WaitNotice 10
  $up = NoticeTitle
  $opened = OpenItem; Start-Sleep -Seconds 2; CloseOpened
  Check 'while the what''s-new card is up an opened item brings no rating card' ($up -eq $TNew -and $opened -and (NoticeTitle) -eq $TNew -and @([W]::Tops('PecoFence.Notice')).Count -eq 1) "up='$up' now='$(NoticeTitle)' cards=$(@([W]::Tops('PecoFence.Notice')).Count)"
  CardCross
  WaitNoNotice 4 | Out-Null
  $opened = OpenItem; $n = WaitNotice 6; CloseOpened
  Check 'the next item opened after that card went brings it' ($opened -and (NoticeTitle) -eq $TRate) "title='$(NoticeTitle)'"

  # The rating card is up. A window that fills the screen comes to the front (as update-check
  # makes one): Windows stops accepting notifications, and the card goes within a second or two.
  Case 'rating: a full-screen program'
  $fs = Start-Process powershell.exe -ArgumentList '-NoProfile', '-Command', "Add-Type -AssemblyName System.Windows.Forms; `$f = New-Object Windows.Forms.Form; `$f.FormBorderStyle = 'None'; `$f.WindowState = 'Maximized'; `$f.TopMost = `$true; `$f.BackColor = 'Black'; [Windows.Forms.Application]::Run(`$f)" -PassThru
  $t0 = Get-Date
  $gone = WaitNoNotice 12
  $after = [int]((Get-Date) - $t0).TotalMilliseconds
  $line = PfWaitLog 'rating card taken away' 3
  Stop-Process -Id $fs.Id -Force -ErrorAction SilentlyContinue
  $j = ReadJson 'rating.json'
  Check 'a full-screen program takes the card away at once, and it is not answered' ($gone -and $line -and $j.shown -eq 1 -and -not $j.answered) "gone=$gone $after ms after the program started; $line | $(JsonText 'rating.json')"

  Remove-Item Env:\PECOFENCE_RATING_PROMPT -ErrorAction SilentlyContinue
  Log "TIMES: $($times -join ' || ')"
  PfQuit
}

# ---- Part A: the row on the 关于 page
function AboutRow() {
  PageClick 'nav a[data-page=about]'; Start-Sleep -Seconds 1
  return (Js "(() => { const c = document.getElementById('rateCard'), b = document.getElementById('rateStore'), s = document.getElementById('starRepo'); const shown = e => !!e && e.getClientRects().length > 0; return { row: shown(c), title: c ? c.querySelector('.t').textContent : '', line: c ? c.querySelector('.s').textContent : '', button: shown(b) ? b.textContent : '', star: shown(s) ? s.textContent : '' }; })()")
}
function PartA() {
  trap { PfTrap $_; continue }
  Case 'about: setup'
  if (-not $script:CfgDir) { Setup }
  $env:PECOFENCE_WEBVIEW_ARGS = '--remote-debugging-port=9352'

  Case 'about: the Store edition'
  StartRated @{ firstSeen = (DaysAgo 1) }
  $ok = PfSettings
  $a = AboutRow
  Check 'the row 「给 PecoFence 评分」 with one line and the button 「去评分」' ($ok -and $a.row -and $a.title -eq '给 PecoFence 评分' -and $a.line -eq '在 Microsoft Store 给它打个分，几秒钟就好。' -and $a.button -eq '去评分') "row=$($a.row) title='$($a.title)' line='$($a.line)' button='$($a.button)'"
  Check 'the row 「喜欢 PecoFence 吗？」 keeps 「在 GitHub 点 Star」' ($a.star -eq '在 GitHub 点 Star') "star='$($a.star)'"
  Js "document.getElementById('starRepo').scrollIntoView({ block: 'center' })" | Out-Null
  Shot 'a-about-store'
  PageClick '#rateStore'
  $line = PfWaitLog 'store rating dialog (unavailable|closed)' 10
  Start-Sleep -Seconds 2
  Get-Process OpenWith -ErrorAction SilentlyContinue | Stop-Process -Force
  $j = ReadJson 'rating.json'
  Check 'its button asks for the Store''s rating; the record says answered, and asked for 0.5.1' ($line -and $j.answered -eq $true -and $j.asked -eq $true) "$line | $(JsonText 'rating.json')"
  CloseHost 'PecoFence.Settings'

  Case 'about: the other editions'
  PfQuit
  Remove-Item Env:\PECOFENCE_RATING_PROMPT -ErrorAction SilentlyContinue
  PfStartPlain
  $ok = PfSettings
  $a = AboutRow
  Check 'no rating row; 「在 GitHub 点 Star」 as before' ($ok -and -not $a.row -and $a.button -eq '' -and $a.star -eq '在 GitHub 点 Star') "row=$($a.row) button='$($a.button)' star='$($a.star)'"
  Js "document.getElementById('starRepo').scrollIntoView({ block: 'center' })" | Out-Null
  Shot 'a-about-other'
  CloseHost 'PecoFence.Settings'
  PfQuit
}

if ($Part -match 'W') { PartW }
if ($Part -match 'U') { PartU }
if ($Part -match 'R') { PartR }
if ($Part -match 'A') { PartA }
