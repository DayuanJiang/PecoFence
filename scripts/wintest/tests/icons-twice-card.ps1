# The card 「栅栏里的文件在桌面上也有图标」 and the picture under Settings › 常规 › 「Windows 桌面图标」
# (round 2026-11-27; feedback #193, #236, #238). With Windows' own desktop icons shown, every
# file of a fence has a second icon on the desktop: one card says so, once ever, with
# 「隐藏 Windows 桌面图标」 and 「保持显示」. Chinese interface; a 1600x900 box at 100 %.
# Every case starts on fresh PecoFence data (Fresh).
#   run.sh --var Part=S ...  the setting switched to 显示: the card; back to 隐藏 while it is
#                            up: it leaves; 显示 again and the next start: no second card.
#   run.sh --var Part=T ...  the same from the tray menu (恢复显示桌面图标 / 重新隐藏桌面图标).
#   run.sh --var Part=U ...  a start with the icons already shown (someone who updates):
#                            the card, 「保持显示」; with the what's-new card of the update
#                            that one comes first and this card after it.
#   run.sh --var Part=D ...  no file in a fence: no card; a Windows icon dragged into a fence:
#                            the card, 「隐藏 Windows 桌面图标」.
#   run.sh --var Part=Q ...  one card at a time: it waits for a first-start tip and for the
#                            rating card, and no rating card comes while it is up.
#   run.sh --var Part=F ...  a full-screen program: no card over it, and it takes the card away.
#   run.sh --var Part=L ...  the card in each of the eleven languages.
#   run.sh --var Part=P ...  the settings page (a debug build: the page over CDP): the picture
#                            and its line for 隐藏 and 显示, the page's list brings the card and
#                            takes it away, the texts in every language.
# Without --var: S T U D Q F L, and P on a debug build.
if (-not $Part) { $Part = if ($PfDebugBuild) { 'STUDQFLP' } else { 'STUDQFL' } }
. C:\pf\kit\deskicons.ps1
$TTwice = '栅栏里的文件在桌面上也有图标'
$TNew = '右键菜单可以换成 Windows 11 样式'
$TRate = '喜欢 PecoFence 吗？'
$Langs = @('zh-CN', 'en', 'ja', 'zh-TW', 'ko', 'de', 'fr', 'es', 'pt-BR', 'ru', 'it')
function Cards() { return @([W]::Tops('PecoFence.Notice')) }
function CardTitles() { return ((Cards | ForEach-Object { [L]::Text($_) }) -join ' | ') }
function CardNamed($title) { foreach ($h in Cards) { if ([L]::Text($h) -eq $title) { return $h } }; return [IntPtr]::Zero }
function WaitCard($title, $sec = 6) {
  for ($i = 0; $i -lt $sec * 5; $i++) { $h = CardNamed $title; if ($h -ne [IntPtr]::Zero) { Start-Sleep -Milliseconds 400; return $h }; Start-Sleep -Milliseconds 200 }
  return [IntPtr]::Zero
}
function WaitAnyCard($sec = 6) {
  for ($i = 0; $i -lt $sec * 5; $i++) { if ((Cards).Count -gt 0) { Start-Sleep -Milliseconds 400; return $true }; Start-Sleep -Milliseconds 200 }
  return $false
}
function WaitNoCard($sec = 6) {
  for ($i = 0; $i -lt $sec * 5; $i++) { if ((Cards).Count -eq 0) { return $true }; Start-Sleep -Milliseconds 200 }
  return $false
}
# The card's buttons at 100 % (16 px padding, 32 px tall): the action at the right, the plain
# one at the left, and its × in the corner.
function CardAction($h) { $r = Rect $h; [G]::Click($r.R - 60, $r.B - 32); Start-Sleep -Milliseconds 900; ParkMouse 700 450 }
function CardPlain($h) { $r = Rect $h; [G]::Click($r.L + 60, $r.B - 32); Start-Sleep -Milliseconds 900; ParkMouse 700 450 }
function CardCross($h) { $r = Rect $h; [G]::Click($r.R - 24, $r.T + 24); Start-Sleep -Milliseconds 300; ParkMouse 700 450 }
function ShotCorner($name) { Start-Sleep -Milliseconds 400; Crop $name 1000 560 600 340 | Out-Null }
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
  Start-Process "$PfApp\pecofence.exe" -ArgumentList '--portable' -WorkingDirectory $PfApp
  $h = WaitWin 'PecoFence.Control' 20 -Hidden
  Log "started plain $PfInst control=$h"
  Start-Sleep -Seconds 3
  ParkMouse 700 450
}
function CfgFile($name) { return (Join-Path $script:CfgDir $name) }
function ReadJson($name) { $j = Get-Content (CfgFile $name) -Raw -ErrorAction SilentlyContinue; if ($j) { return ($j | ConvertFrom-Json) }; return $null }
function JsonText($name) { $j = Get-Content (CfgFile $name) -Raw -ErrorAction SilentlyContinue; if ($j) { return ($j -replace '\s+', ' ') }; return '(none)' }
function WriteJson($name, $value) { [IO.File]::WriteAllText((CfgFile $name), ($value | ConvertTo-Json), (New-Object Text.UTF8Encoding($false))) }
# The line the card's decision wrote for the moment $what (the last one of this run of PecoFence).
function DueLine($what) { return "$(@(Get-Content (PfLogPath) -Encoding UTF8 | Select-String "icons twice card due.*what=.?$what") | Select-Object -Last 1)" -replace '^.*icons twice card due', 'due' }
function HideSetting() { return (Pf settings get hideRealIcons).Trim() }
# Fresh PecoFence data: a first start under a test script (no card shows; the tips and the
# what's-new card count as seen), Chinese, one fence 「Twice」 with one file in it (-Empty:
# with none), the Windows icons hidden (-Shown: shown). PecoFence then quits: the next
# PfStartPlain is a user's start on that data.
function Fresh([switch]$Shown, [switch]$Empty) {
  if (PfAlive) { PfQuit }
  Remove-Item Env:\PECOFENCE_RATING_PROMPT -ErrorAction SilentlyContinue
  Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force
  Remove-Item -Recurse -Force "$PfApp\config" -ErrorAction SilentlyContinue
  PfStart -Lang 'zh-CN'
  Pf settings set featureTips false | Out-Null
  $script:CfgDir = Split-Path ((PfJson paths).config)
  ClearFences | Out-Null
  Pf fence create --title Twice --rect '300,150,360,220' | Out-Null
  DeskFile 'twice-a.txt' | Out-Null
  DeskFile 'twice-b.txt' | Out-Null
  Start-Sleep -Seconds 2
  if (-not $Empty) { Pf item move "$PfDesk\twice-a.txt" --to Twice | Out-Null }
  if ($Shown) { Pf settings set hideRealIcons false | Out-Null }
  Start-Sleep -Seconds 1
  Log "fresh: shown=$Shown empty=$Empty items $((PfJson item list) | ForEach-Object { "$($_.name)@$($_.fenceTitle)" }); notices $(JsonText 'notices.json')"
  PfQuit
}

# ---- Part S: the setting
function PartS() {
  trap { PfTrap $_; continue }
  Case 'setting: switched to 显示'
  Fresh
  PfStartPlain
  $any = WaitAnyCard 6
  Check 'S1 a start with the Windows icons hidden shows no card' (-not $any -and -not [W]::IconsVisible()) "cards='$(CardTitles)' icons=$([W]::IconsVisible())"
  Pf settings set hideRealIcons false | Out-Null
  $c = WaitCard $TTwice 6
  Check 'S2 the Windows icons shown beside a fence with a file: the card comes' ($c -ne [IntPtr]::Zero -and [W]::IconsVisible()) "cards='$(CardTitles)' icons=$([W]::IconsVisible()) $(DueLine 'icons switched')"
  Check 'S3 one card; notices.json keeps it as shown' ((Cards).Count -eq 1 -and (ReadJson 'notices.json').iconsTwiceShown -eq $true) "cards=$((Cards).Count) $(JsonText 'notices.json')"
  ShotCorner 's-card'

  Case 'setting: back to 隐藏 while the card is up'
  $t0 = Get-Date
  Pf settings set hideRealIcons true | Out-Null
  $gone = WaitNoCard 4
  $ms = [int]((Get-Date) - $t0).TotalMilliseconds
  $line = PfWaitLog 'icons twice card leaves' 3
  Check 'S4 the card leaves when the icons are hidden again' ($gone -and $line -and -not [W]::IconsVisible()) "gone=$gone $ms ms after the switch; icons=$([W]::IconsVisible()) $line"

  Case 'setting: once only'
  Pf settings set hideRealIcons false | Out-Null
  $any = WaitAnyCard 5
  Check 'S5 shown a second time: no card' (-not $any -and [W]::IconsVisible() -and (DueLine 'icons switched') -match 'seen=true.*show=false') "cards='$(CardTitles)' $(DueLine 'icons switched')"
  PfStartPlain
  $any = WaitAnyCard 6
  Check 'S6 the next start with the icons shown: no card' (-not $any -and [W]::IconsVisible() -and (DueLine 'start') -match 'seen=true.*show=false') "cards='$(CardTitles)' $(DueLine 'start')"
  PfQuit
}

# ---- Part T: the tray menu
function PartT() {
  trap { PfTrap $_; continue }
  Case 'tray menu'
  Fresh
  PfStartPlain
  $p = TrayPick '^恢复显示桌面图标$'
  $c = WaitCard $TTwice 6
  Check 'T1 「恢复显示桌面图标」 of the tray menu: the card comes' ($p -and $c -ne [IntPtr]::Zero -and [W]::IconsVisible() -and (HideSetting) -eq 'false') "picked='$p' cards='$(CardTitles)' icons=$([W]::IconsVisible()) menu: $script:LastTrayMenu"
  $p = TrayPick '^重新隐藏桌面图标$'
  $gone = WaitNoCard 4
  Check 'T2 「重新隐藏桌面图标」 while the card is up: it leaves' ($p -and $gone -and -not [W]::IconsVisible() -and (PfWaitLog 'icons twice card leaves' 3)) "picked='$p' gone=$gone icons=$([W]::IconsVisible()) menu: $script:LastTrayMenu"
  $p = TrayPick '^恢复显示桌面图标$'
  $any = WaitAnyCard 5
  Check 'T3 shown from the tray menu once more: no card' ($p -and -not $any -and [W]::IconsVisible()) "picked='$p' cards='$(CardTitles)'"
  PfQuit
}

# ---- Part U: a start with the icons already shown
function PartU() {
  trap { PfTrap $_; continue }
  Case 'start: the Windows icons already shown'
  Fresh -Shown
  PfStartPlain
  $c = WaitCard $TTwice 10
  Check 'U1 a start with the icons shown and a file in a fence: the card comes' ($c -ne [IntPtr]::Zero -and (Cards).Count -eq 1) "cards='$(CardTitles)' $(DueLine 'start')"
  if ($c -ne [IntPtr]::Zero) { CardPlain $c }
  $gone = WaitNoCard 4
  Check 'U2 「保持显示」: the card goes, the icons and the setting stay' ($c -ne [IntPtr]::Zero -and $gone -and [W]::IconsVisible() -and (HideSetting) -eq 'false') "gone=$gone icons=$([W]::IconsVisible()) hideRealIcons=$(HideSetting)"
  PfStartPlain
  $any = WaitAnyCard 6
  Check 'U3 the next start: no card' (-not $any) "cards='$(CardTitles)' $(JsonText 'notices.json')"

  Case 'start: after an update, with the what''s-new card'
  Fresh -Shown
  $rec = ReadJson 'notices.json'; $rec.whatsNew = 1; WriteJson 'notices.json' $rec
  PfStartPlain
  $w = WaitCard $TNew 10
  Start-Sleep -Seconds 2
  Check 'U4 the what''s-new card comes first and alone' ($w -ne [IntPtr]::Zero -and (Cards).Count -eq 1) "cards='$(CardTitles)' $(DueLine 'start')"
  if ($w -ne [IntPtr]::Zero) { CardCross $w }
  $c = WaitCard $TTwice 6
  Start-Sleep -Seconds 1
  Check 'U5 that card closed: the card about the icons comes, alone' ($c -ne [IntPtr]::Zero -and (Cards).Count -eq 1) "cards='$(CardTitles)' $(DueLine 'another card gone')"
  PfQuit
}

# ---- Part D: a file dragged into a fence
function WinIcon($file) {
  $o = [DeskIcons]::Origin() -split ','
  foreach ($l in @([DeskIcons]::List())) { $p = $l -split '\|'; if ($p[0] -like "*\$file") { return @(([int]$p[1] + [int]$o[0] + 24), ([int]$p[2] + [int]$o[1] + 24)) } }
  return $null
}
function PartD() {
  trap { PfTrap $_; continue }
  Case 'drag: no file in a fence yet'
  Fresh -Shown -Empty
  PfStartPlain
  $any = WaitAnyCard 6
  Check 'D1 the icons shown and no file in a fence on screen: no card' (-not $any -and [W]::IconsVisible() -and (DueLine 'start') -match 'in_fences=0') "cards='$(CardTitles)' $(DueLine 'start')"

  Case 'drag: a Windows icon dragged into a fence'
  $p = WinIcon 'twice-b.txt'
  $f = (FenceGet 'Twice').windowRect
  Log "drag twice-b.txt from $($p -join ',') into Twice at $($f.x),$($f.y) $($f.w)x$($f.h)"
  if ($p) { DragTo $p[0] $p[1] ($f.x + 180) ($f.y + 130) 20 }
  $in = WaitItemFence 'twice-b.txt' 'Twice' 8
  $c = WaitCard $TTwice 6
  Check 'D2 dropped into the fence: the card comes' ($in -eq 'Twice' -and $c -ne [IntPtr]::Zero) "fence='$in' cards='$(CardTitles)' $(DueLine 'drop into a fence')"
  ShotCorner 'd-card'
  if ($c -ne [IntPtr]::Zero) { CardAction $c }
  $gone = WaitNoCard 4
  Check 'D3 「隐藏 Windows 桌面图标」: the icons go, the setting says 隐藏, the card goes' ($c -ne [IntPtr]::Zero -and $gone -and -not [W]::IconsVisible() -and (HideSetting) -eq 'true') "gone=$gone icons=$([W]::IconsVisible()) hideRealIcons=$(HideSetting)"
  Shot 'd-after-button'
  Pf settings set hideRealIcons false | Out-Null
  $any = WaitAnyCard 5
  Check 'D4 the icons shown again later: no card' (-not $any -and [W]::IconsVisible()) "cards='$(CardTitles)'"
  PfQuit
}

# ---- Part Q: one card at a time
function OpenTwice() {
  $p = ItemAt 'Twice' 'twice-a'
  if (-not $p) { return $false }
  DoubleClick $p[0] $p[1]
  for ($i = 0; $i -lt 25 -and -not (Get-Process notepad -ErrorAction SilentlyContinue); $i++) { Start-Sleep -Milliseconds 200 }
  $ok = [bool](Get-Process notepad -ErrorAction SilentlyContinue)
  Start-Sleep -Milliseconds 800
  Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force
  ParkMouse 700 450
  return $ok
}
function RatingDue() { WriteJson 'rating.json' @{ firstSeen = [int64]([DateTimeOffset]::UtcNow.ToUnixTimeSeconds() - 8 * 86400) } }
function PartQ() {
  trap { PfTrap $_; continue }
  Case 'queue: a first-start tip'
  if (PfAlive) { PfQuit }
  Remove-Item -Recurse -Force "$PfApp\config" -ErrorAction SilentlyContinue
  DeskFile 'twice-a.txt' | Out-Null
  PfStartPlain
  $any = WaitAnyCard 12
  Pf settings set language zh-CN | Out-Null
  Pf fence create --title Twice --rect '300,150,360,220' | Out-Null
  Pf item move "$PfDesk\twice-a.txt" --to Twice | Out-Null
  Start-Sleep -Seconds 1
  $tip = CardTitles
  Pf settings set hideRealIcons false | Out-Null
  Start-Sleep -Seconds 3
  Check 'Q1 while a first-start tip is up the card waits' ($tip -match '^(Tip|小技巧) 1/' -and (Cards).Count -eq 1 -and (CardNamed $TTwice) -eq [IntPtr]::Zero -and (DueLine 'icons switched') -match 'other_card=true') "tip='$tip' cards='$(CardTitles)' $(DueLine 'icons switched')"
  if ((Cards).Count -gt 0) { CardCross (Cards)[0] }
  $c = WaitCard $TTwice 6
  Start-Sleep -Seconds 1
  Check 'Q2 the tip closed: the card comes, alone' ($c -ne [IntPtr]::Zero -and (Cards).Count -eq 1) "cards='$(CardTitles)' $(DueLine 'another card gone')"

  Case 'queue: the rating card'
  Fresh
  RatingDue
  $env:PECOFENCE_RATING_PROMPT = 'now'
  PfStartPlain
  $opened = OpenTwice
  $r = WaitCard $TRate 8
  Pf settings set hideRealIcons false | Out-Null
  Start-Sleep -Seconds 3
  Check 'Q3 while the rating card is up the card waits' ($opened -and $r -ne [IntPtr]::Zero -and (Cards).Count -eq 1 -and (CardNamed $TTwice) -eq [IntPtr]::Zero) "opened=$opened cards='$(CardTitles)' $(DueLine 'icons switched')"
  if ($r -ne [IntPtr]::Zero) { CardCross $r }
  $c = WaitCard $TTwice 6
  Start-Sleep -Seconds 1
  Check 'Q4 the rating card closed: the card comes, alone' ($c -ne [IntPtr]::Zero -and (Cards).Count -eq 1) "cards='$(CardTitles)' $(DueLine 'another card gone')"
  # The other way round, on a rating that is due again: with this card up, an opened item
  # brings no rating card.
  PfQuit
  RatingDue
  $rec = ReadJson 'notices.json'; $rec.iconsTwiceShown = $false; WriteJson 'notices.json' $rec
  PfStartPlain
  $c = WaitCard $TTwice 10
  $opened = OpenTwice
  Start-Sleep -Seconds 2
  Check 'Q5 while the card is up an opened item brings no rating card' ($c -ne [IntPtr]::Zero -and $opened -and (Cards).Count -eq 1 -and (CardNamed $TRate) -eq [IntPtr]::Zero) "opened=$opened cards='$(CardTitles)'"
  Remove-Item Env:\PECOFENCE_RATING_PROMPT -ErrorAction SilentlyContinue
  PfQuit
}

# ---- Part F: a full-screen program
# A window that fills the screen in front (as corner-cards.ps1 makes one): Windows stops
# accepting notifications.
function FullScreen() {
  return (Start-Process powershell.exe -ArgumentList '-NoProfile', '-Command', "Add-Type -AssemblyName System.Windows.Forms; `$f = New-Object Windows.Forms.Form; `$f.FormBorderStyle = 'None'; `$f.WindowState = 'Maximized'; `$f.TopMost = `$true; `$f.BackColor = 'Black'; [Windows.Forms.Application]::Run(`$f)" -PassThru)
}
function PartF() {
  trap { PfTrap $_; continue }
  Case 'full screen: a program fills the screen first'
  Fresh
  PfStartPlain
  $fs = FullScreen
  Start-Sleep -Seconds 4
  Pf settings set hideRealIcons false | Out-Null
  Start-Sleep -Seconds 3
  $cards = CardTitles
  Stop-Process -Id $fs.Id -Force -ErrorAction SilentlyContinue
  Check 'F1 over a full-screen program the card does not come' ($cards -eq '' -and (DueLine 'icons switched') -match 'accepts=false.*show=false') "cards='$cards' $(DueLine 'icons switched')"
  Start-Sleep -Seconds 2
  Pf settings set hideRealIcons true | Out-Null
  Start-Sleep -Seconds 1
  Pf settings set hideRealIcons false | Out-Null
  $c = WaitCard $TTwice 6
  Check 'F2 the next time the icons are shown the card comes' ($c -ne [IntPtr]::Zero) "cards='$(CardTitles)' $(DueLine 'icons switched')"

  Case 'full screen: a program fills the screen while the card is up'
  $fs = FullScreen
  $t0 = Get-Date
  $gone = WaitNoCard 12
  $ms = [int]((Get-Date) - $t0).TotalMilliseconds
  $line = PfWaitLog 'icons twice card taken away' 3
  Stop-Process -Id $fs.Id -Force -ErrorAction SilentlyContinue
  Check 'F3 a full-screen program takes the card away' ($c -ne [IntPtr]::Zero -and $gone -and $line) "gone=$gone $ms ms after the program started; $line"
  PfQuit
}

# ---- Part L: the card in every language
function PartL() {
  trap { PfTrap $_; continue }
  Case 'languages: the card'
  Fresh
  PfStartPlain
  $titles = @{}; $bad = @()
  foreach ($l in $Langs) {
    Pf settings set language $l | Out-Null
    $rec = ReadJson 'notices.json'; $rec.iconsTwiceShown = $false; WriteJson 'notices.json' $rec
    Pf settings set hideRealIcons false | Out-Null
    WaitAnyCard 6 | Out-Null
    $c = @(Cards)
    $t = if ($c.Count -gt 0) { [L]::Text($c[0]) } else { '' }
    $r = if ($c.Count -gt 0) { Rect $c[0] } else { @{ L = 0; T = 0; R = 0; B = 0 } }
    Log "language ${l}: '$t' card $($r.R - $r.L)x$($r.B - $r.T) at $($r.L),$($r.T)"
    ShotCorner "l-$l"
    $titles[$t] = $l
    # Its own words, on the screen, in the corner.
    if (-not $t -or ($l -ne 'zh-CN' -and $t -eq $TTwice) -or $r.T -lt 450 -or $r.R -gt 1600 -or $r.B -gt 900) { $bad += "$l='$t' $($r.L),$($r.T),$($r.R),$($r.B)" }
    Pf settings set hideRealIcons true | Out-Null
    if (-not (WaitNoCard 4)) { $bad += "$l stays" }
  }
  Check 'L1 the card has its own title in each of the eleven languages, and leaves in each' ($bad.Count -eq 0 -and $titles.Count -eq 11) "bad: $($bad -join '; ') titles=$($titles.Count)"
  PfQuit
}

# ---- Part P: the settings page (debug build)
function PicState() {
  return (Js "(() => { const s = document.getElementById('desktopIcons'); return { value: s.value, choice: s.selectedOptions[0].textContent, help: document.getElementById('desktopIconsHelp').textContent, title: document.getElementById('desktopIconsPicTitle').textContent, line: document.getElementById('desktopIconsPicHelp').textContent, pairs: document.querySelectorAll('#desktopIconsPic svg line').length, pic: Math.round(document.getElementById('desktopIconsPic').getBoundingClientRect().width) }; })()")
}
# The list by keyboard, as a user changes it: the list focused, then ↓ or ↑ (the choice with
# the 「桌面」 fence is greyed while that fence is arranged like the desktop, and skipped).
function PickIcons($value) {
  PageRect '#desktopIcons' | Out-Null
  Js "document.getElementById('desktopIcons').focus()" | Out-Null
  $vk = if ($value -eq 'hide') { 0x26 } else { 0x28 }
  for ($k = 0; $k -lt 3 -and (Js "document.getElementById('desktopIcons').value") -ne $value; $k++) { [G]::Press($vk); Start-Sleep -Milliseconds 400 }
}
function PartP() {
  trap { PfTrap $_; continue }
  Case 'page: 隐藏'
  Fresh
  $env:PECOFENCE_WEBVIEW_ARGS = '--remote-debugging-port=9352'
  PfStartPlain
  $ok = PfSettings
  PageRect '#desktopIconsPicCard' | Out-Null
  Start-Sleep -Milliseconds 600
  $s = PicState
  Check 'P1 隐藏（推荐）: 「每个文件只显示一次」, a picture without pairs' ($ok -and $s.value -eq 'hide' -and $s.choice -eq '隐藏（推荐）' -and $s.title -eq '每个文件只显示一次' -and $s.pairs -eq 0 -and $s.pic -eq 176) "value=$($s.value) choice='$($s.choice)' title='$($s.title)' pairs=$($s.pairs) picture $($s.pic) px; $($s.line)"
  Shot 'p-hide'

  Case 'page: 显示'
  PickIcons 'showNoInbox'
  Start-Sleep -Seconds 2
  $s = PicState
  Check 'P2 显示: 「栅栏里的文件会显示两次」, three pairs joined by dashed lines' ($s.value -eq 'showNoInbox' -and $s.title -eq '栅栏里的文件会显示两次' -and $s.pairs -eq 3 -and $s.line -match '两个图标是同一个文件' -and [W]::IconsVisible()) "value=$($s.value) title='$($s.title)' pairs=$($s.pairs) icons=$([W]::IconsVisible()); $($s.line)"
  $c = WaitCard $TTwice 6
  Check 'P3 the list on the page brings the card too' ($c -ne [IntPtr]::Zero) "cards='$(CardTitles)' $(DueLine 'icons switched')"
  Shot 'p-show'
  PickIcons 'hide'
  $gone = WaitNoCard 4
  $s = PicState
  Check 'P4 the list back at 隐藏: the card leaves, the picture says once' ($gone -and $s.value -eq 'hide' -and $s.title -eq '每个文件只显示一次' -and -not [W]::IconsVisible()) "gone=$gone value=$($s.value) title='$($s.title)'"

  Case 'page: every language'
  $bad = @(); $seen = @{}
  foreach ($show in $false, $true) {
    Pf settings set hideRealIcons $(if ($show) { 'false' } else { 'true' }) | Out-Null
    foreach ($l in $Langs) {
      Pf settings set language $l | Out-Null
      Start-Sleep -Milliseconds 900
      $s = PicState
      $all = "$($s.choice)|$($s.help)|$($s.title)|$($s.line)"
      $seen[$all] = 1
      Log "page $l show=${show}: $all"
      $chinese = $l -notmatch '^(zh|ja)' -and $all -match '[\u4e00-\u9fff]'
      if (-not $s.title -or -not $s.line -or -not $s.help -or $chinese) { $bad += "$l show=$show" }
    }
  }
  Check 'P5 the choice, both lines and the picture''s title in each language, 隐藏 and 显示' ($bad.Count -eq 0 -and $seen.Count -eq 22) "bad: $($bad -join '; ') different texts=$($seen.Count)"
  Pf settings set language zh-CN | Out-Null
  Remove-Item Env:\PECOFENCE_WEBVIEW_ARGS -ErrorAction SilentlyContinue
  PfQuit
}

if ($Part -match 'S') { PartS }
if ($Part -match 'T') { PartT }
if ($Part -match 'U') { PartU }
if ($Part -match 'D') { PartD }
if ($Part -match 'Q') { PartQ }
if ($Part -match 'F') { PartF }
if ($Part -match 'L') { PartL }
if ($Part -match 'P') { PartP }
Remove-Item (Join-Path $PfDesk 'twice-a.txt'), (Join-Path $PfDesk 'twice-b.txt') -ErrorAction SilentlyContinue
