# 插件 interface 2, plan v6 rows 1, 3 and 4 and the owner's decision 3 A (colours), with the test
# plugin assets\plugin-ui\uidemo. A right-click on a row with a menu of its own shows its entries
# (and the fence's otherwise), and a choice sends command {id, via: "menu", row}; a box of
# several lines (Enter is a new line; Ctrl+Enter sends change and submit; Esc and a click
# elsewhere send change; at most `max` characters; a restart waits while it is open); a row's
# look under the pointer; enter and leave of hover: "event" rows (at most 10 a second, the last
# row told); the wheel over wheel: true cells and rows goes to the plugin and the fence stays,
# elsewhere it scrolls. Then 设置 › 小工具: plain 安装 buttons, grey tags (启动程序 yellow), a grey
# warning for a plugin that asks for nothing; and the gray text in dark mode (the theme's
# secondary text, for the text the fence has).
# Last, the usage statistics of the run: the hovers, the wheel and the fence's text colour
# are commands the program queues for itself, and none of them is an event (0.5.1 recorded
# them: 70 of this run's 96 events); 取消 at a plugin's install warning is an install started
# and failed.refused, and a fence of a plugin the store's list does not have is `unlisted`.
# Debug build (CDP on the settings page), English interface (--var Lang=zh-CN for Chinese). Run it on the build before too
# for the pictures to compare: its new checks fail there.
#   run.sh --bin target/wintest-bin-debug [--var Scale=150] scripts/wintest/tests/plugin-ui.ps1
$Feed = 'C:\pf\run\uifeed'
# Scale: the desktop scale of the session, for the fence's size (as many DIPs at every scale).
if (-not "$Scale") { $Scale = '100' }
$K = [double]$Scale / 100.0
# Nothing listens there: a test run records, and an upload fails without harm.
$env:PECOFENCE_USAGE_URL = 'http://127.0.0.1:9'
# --var Lang=zh-CN: the Chinese interface, for the pictures.
if (-not (Get-Variable Lang -ErrorAction SilentlyContinue)) { $Lang = 'en' }

function CellRects($w) {
  $v = DumpVal $w 'script_cells'
  if (-not $v -or $v -eq '-') { return @() }
  return @($v -split ';' | ForEach-Object {
    $pair = $_ -split ':'; $n = $pair[1] -split ','
    [pscustomobject]@{ i = [int]$pair[0]; l = [double]$n[0]; t = [double]$n[1]; r = [double]$n[2]; b = [double]$n[3] }
  })
}
function Hit($row, $cell = 0) { return @(CellRects (DumpOf 'UI' 5) | Where-Object { $_.i -eq $row * 100 + $cell }) | Select-Object -First 1 }
function ContentPt($x, $y) {
  $w = DumpOf 'UI' 5; $sc = [double](DumpVal $w 'content_y') / 36.0
  return @([int]($w.l + [double](DumpVal $w 'content_x') + $x * $sc), [int]($w.t + [double](DumpVal $w 'content_y') + $y * $sc))
}
function HitPt($row, $cell = 0) { $r = Hit $row $cell; if (-not $r) { Log "no hit $row/$cell"; return $null }; return ContentPt (($r.l + $r.r) / 2) (($r.t + $r.b) / 2) }
# Clicks (or right-clicks) the middle of row `row`, cell `cell`; nothing when it is not drawn there.
function ClickHit($row, $cell = 0, [switch]$Right) {
  $p = HitPt $row $cell
  if (-not $p) { return }
  if ($Right) { [G]::RClick($p[0], $p[1]) } else { [G]::Click($p[0], $p[1]) }
}
# The text of the edit in the open text box.
function BoxText($box) {
  $script:BoxT = ''
  [L]::EnumChildWindows($box, { param($h, $l) if ([L]::Cls($h) -eq 'Edit') { $script:BoxT = [W]::Text($h) }; $true }, [IntPtr]::Zero) | Out-Null
  return $script:BoxT
}
function Out() { return (FenceOut $script:Ui) }
function Ev() { return @((Out) -split "`n" | Where-Object { $_ -like 'event:*' })[0] }
function Counts() { return @((Out) -split "`n" | Where-Object { $_ -like 'counts:*' })[0] }
function Count($name) { if ((Counts) -match "$name (\d+)") { return [int]$Matches[1] }; return -1 }
function WaitEv($pattern, $sec = 6) {
  for ($k = 0; $k -lt $sec * 4; $k++) { if ((Ev) -match $pattern) { return $true }; Start-Sleep -Milliseconds 250 }
  return $false
}
# The pixel at a screen point as R G B.
function PixelAt($x, $y) { $b = [Px]::Grab($x, $y, 1, 1); $c = $b.GetPixel(0, 0); $b.Dispose(); return @($c.R, $c.G, $c.B) }
# The settings window and the plugin fence, cropped, for the pictures to compare.
function SettingsShot($name) { $r = Rect (WaitWin 'PecoFence.Settings' 2); ParkMouse; Start-Sleep -Milliseconds 500; (Crop $name $r.L $r.T ($r.R - $r.L) ($r.B - $r.T)).Dispose() }
function UiShot($name) { $w = DumpOf 'UI' 5; (Crop $name ($w.l - 8) ($w.t - 8) ($w.r - $w.l + 16) ($w.b - $w.t + 16)).Dispose() }
# A test index of three plugins: one that asks for nothing, one that goes online, one that starts a program.
function Publish() {
  $commit = 'c' * 40
  $entries = foreach ($p in @(@('pf-plain', 'PF Plain', @{}), @('pf-net', 'PF Net', @{ network = @('example.com') }), @('pf-sys', 'PF Sys', @{ system = @('ipconfig.exe') }))) {
    $dir = "$Feed\$commit\plugins\$($p[0])"; New-Item -ItemType Directory -Force $dir | Out-Null
    $m = [ordered]@{ id = $p[0]; version = '1.0.0'; api = 1; layer = 'light'; name = @{ en = $p[1] }; description = @{ en = 'A test plugin' }; author = 'tester'; minPecoFence = '0.4.0'; permissions = $p[2] }
    [IO.File]::WriteAllText("$dir\plugin.json", ($m | ConvertTo-Json -Depth 6))
    [IO.File]::WriteAllText("$dir\main.js", "pf.on('start', () => pf.show({ rows: [{ text: '$($p[0])' }] }));`r`n")
    [IO.File]::WriteAllText("$dir\README.md", "# $($p[0])`r`n")
    $m.files = @(foreach ($f in Get-ChildItem $dir -File) { [ordered]@{ name = $f.Name; size = $f.Length; sha256 = (Get-FileHash $f.FullName -Algorithm SHA256).Hash.ToLower() } })
    $m
  }
  [IO.File]::WriteAllText("$Feed\index.json", ([ordered]@{ format = 1; serial = 1; commit = $commit; plugins = @($entries) } | ConvertTo-Json -Depth 8))
}

Case 'setup'
CloseWindows
New-Item -ItemType Directory -Force $Feed | Out-Null
Publish
$script:FeedProc = PfFeed 8732 $Feed
$env:PECOFENCE_PLUGINS_URL = 'http://127.0.0.1:8732/index.json'
$env:PECOFENCE_WEBVIEW_ARGS = '--remote-debugging-port=9352'
PfPlacePlugin 'C:\pf\kit\assets\plugin-ui\uidemo' 'uidemo'
PfStart -Lang $Lang -Script (DumpScript 400 30 3000)
$script:Config = Split-Path (PfJson status).configPath
Pf settings set tools.enabled true | Out-Null
# The boxes of this file are the popup's, the small window with Windows' edit control that the
# setting tools.ownEditor off brings back (it is on by default since 0.5.7): the box typed in on
# the fence itself is plugin-editor.ps1's and plugin-editor-keys.ps1's.
Pf settings set tools.ownEditor false | Out-Null
Pf settings set theme light | Out-Null
ClearFences | Out-Null
$script:Ui = PfPluginFence 'UI' "80,40,$([int](380 * $K)),$([int](620 * $K))" 'uidemo'
Start-Sleep -Seconds 3
Check 'the test plugin shows its rows' ((Out) -match 'event: -' -and (Out) -match 'filler 30') ((Out) -split "`n" | Select-Object -First 3)

Case 'a row''s own menu'
ClickHit 2 -Right; $m = MenuWin 5; $texts = MenuTexts $m
Check 'a right-click on a row with a menu shows its entries in place of the fence''s' ($texts -match 'Pin it' -and $texts -match 'Remove it' -and $texts -notmatch 'Fence command') $texts
Shot 'row-menu'
if (-not (MenuPick 'Pin it' $m)) { CloseMenus }
Start-Sleep -Milliseconds 800
Check 'its entry sends command with via menu and the row''s id' (WaitEv 'command pin menu item1') (Ev)
ClickHit 3 -Right; $m = MenuWin 5; $texts = MenuTexts $m
Check 'a row without one shows the fence''s entries' ($texts -match 'Fence command' -and $texts -notmatch 'Pin it') $texts
MenuPick 'Fence command' $m | Out-Null; Start-Sleep -Milliseconds 800
Check 'and its entry sends command without a row' (WaitEv 'command fence-cmd menu -$') (Ev)
CloseMenus

Case 'a box of several lines'
$f = Hit 9; $one = Hit 3
Check 'the box is four lines tall' ($f -and ($f.b - $f.t) -gt 3.2 * ($one.b - $one.t)) "box $($f.t)..$($f.b), a row $($one.t)..$($one.b)"
ClickHit 9; $box = WaitWin 'PecoFence.Rename' 5
$t = if ($box -ne [IntPtr]::Zero) { BoxText $box } else { '' }
Check 'a click opens it with the text and its line break' ($t -eq "first line`r`nsecond line") "box=$box text='$t'"
UiShot 'text-box-open'
[G]::Press(0x0D); [G]::Type('third line'); Start-Sleep -Milliseconds 400
Check 'Enter starts a new line and keeps the box open' ((WaitWin 'PecoFence.Rename' 1) -ne [IntPtr]::Zero -and (Count 'change') -eq 0) (Counts)
Pf fence refresh $script:Ui | Out-Null; Start-Sleep -Milliseconds 800
$held = $null -ne (PfWaitLog 'restart or stop held while its input is open' 3)
Chord 0x11 0x0D; Start-Sleep -Milliseconds 1200
$runs = $null -ne (PfWaitLog 'the held restart runs now' 5)
Check 'a restart waits while the box is open and runs after' ($held -and $runs) "held=$held ran=$runs"
# The restarted plugin gets the text first (its counts start again).
Check 'Ctrl+Enter sends change with the line breaks, then submit' ((WaitEv 'submit t') -and (Out) -match 'got: first line\|second line\|third line' -and (Count 'change') -eq 1 -and (Count 'submit') -eq 1) "$(Ev) $(Counts)"
ClickHit 9; WaitWin 'PecoFence.Rename' 5 | Out-Null
[G]::Type('!'); [G]::Press(0x1B); Start-Sleep -Milliseconds 1000
Check 'Esc sends change, no submit' ((WaitEv 'change t 34') -and (Count 'submit') -eq 1 -and (Out) -match 'got: first line\|second line\|third line!') "$(Ev) $(Counts)"
ClickHit 9; WaitWin 'PecoFence.Rename' 5 | Out-Null
Set-Clipboard ('x' * 300); Chord 0x11 0x41; Chord 0x11 0x56; Start-Sleep -Milliseconds 300
DeskClick; Start-Sleep -Milliseconds 1000
Check 'a click elsewhere sends change; the box took at most max (200) characters' ((WaitEv 'change t 200') -and (WaitGoneWin 'PecoFence.Rename' 2)) (Ev)
UiShot 'text-box'

Case 'hover: a look of its own, enter and leave'
$look = Hit 6
Check 'a row with a look under the pointer reports the pointer' ($null -ne $look) "hit=$look"
$w = DumpOf 'UI' 5; $a = ContentPt 0 (Hit 5).b; $b = ContentPt 380 (Hit 7 1).t
$rest = OcrText $a[0] $a[1] ($w.r - $a[0]) ($b[1] - $a[1]) 'look-rest'
[G]::MoveTo($a[0] + 60, [int](($a[1] + $b[1]) / 2)); Start-Sleep -Milliseconds 700
$under = OcrText $a[0] $a[1] ($w.r - $a[0]) ($b[1] - $a[1]) 'look-hover'
UiShot 'hover-look'
Check 'under the pointer the row shows its hover text' ($rest -match 'plain look' -and $under -match 'LOOK UNDER POINTER') "rest='$rest' hover='$under'"
$p1 = HitPt 4; $p2 = HitPt 5
[G]::MoveTo($p1[0], $p1[1]); Start-Sleep -Milliseconds 700
Check 'onto a hover row: enter with its id' (WaitEv 'enter h1') (Ev)
[G]::MoveTo($p2[0], $p2[1]); Start-Sleep -Milliseconds 700
Check 'onto the next: leave the first, enter the second' ((WaitEv 'enter h2') -and (Count 'leave') -eq 1) "$(Ev) $(Counts)"
$e0 = Count 'enter'; $t0 = Get-Date
for ($i = 0; $i -lt 30; $i++) { [G]::MoveTo($p1[0], $p1[1]); Start-Sleep -Milliseconds 15; [G]::MoveTo($p2[0], $p2[1]); Start-Sleep -Milliseconds 15 }
[G]::MoveTo($p1[0], $p1[1]); $secs = ((Get-Date) - $t0).TotalSeconds; Start-Sleep -Milliseconds 800
$n = (Count 'enter') - $e0
Check 'sixty row changes reach the plugin at most 10 times a second, the last row told' ($n -ge 1 -and $n -le [math]::Ceiling($secs * 10) + 1 -and (WaitEv 'enter h1')) "enters=$n in $([math]::Round($secs, 2)) s, $(Ev)"
ParkMouse; Start-Sleep -Milliseconds 700
Check 'off the rows: leave' (WaitEv 'leave h1') (Ev)

Case 'a row of text cells with a menu and hover: "event"'
# Its cells take no pointer: the row has it, as cell 2 (after its two cells).
$p = HitPt 12 2
Check 'the row has the pointer where its cells are' ($null -ne $p) "hits $(DumpVal (DumpOf 'UI' 5) 'script_cells')"
if ($p) {
  [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 700
  Check 'onto it: enter with its id' (WaitEv 'enter crow') (Ev)
  [G]::RClick($p[0], $p[1]); $m = MenuWin 5; $texts = MenuTexts $m
  Check 'a right-click shows its own menu' ($texts -match 'Cell row entry' -and $texts -notmatch 'Fence command') $texts
  if (-not (MenuPick 'Cell row entry' $m)) { CloseMenus }
  Check 'its entry sends command with the row''s id' (WaitEv 'command cmenu menu crow') (Ev)
}
ParkMouse; Start-Sleep -Milliseconds 500
Check 'hover: "event" on a row without an id: the log says it is left out' ([bool](PfWaitLog 'the row has no id' 3)) ''

Case 'the wheel'
$scroll0 = DumpVal (DumpOf 'UI' 5) 'scroll'
$p = HitPt 7 1
Wheel $p[0] $p[1] 3; Start-Sleep -Milliseconds 900
$scroll1 = DumpVal (DumpOf 'UI' 5) 'scroll'
Check 'the wheel over a wheel cell goes to the plugin, the fence stays' ((Out) -match 'level 8' -and $scroll1 -eq $scroll0) "$(Ev), scroll $scroll0 -> $scroll1"
$p = HitPt 8
Wheel $p[0] $p[1] -2; Start-Sleep -Milliseconds 900
Check 'over a wheel row too, towards the user negative' ((Out) -match 'wheel row 6' -and (DumpVal (DumpOf 'UI' 5) 'scroll') -eq $scroll0) (Ev)
$g = Hit 11
$p = ContentPt 60 ($g.b + 40)
Wheel $p[0] $p[1] -3; Start-Sleep -Seconds 1
$scroll2 = DumpVal (DumpOf 'UI' 5) 'scroll'
Check 'elsewhere the wheel scrolls the fence' ([double]$scroll2 -gt [double]$scroll0) "scroll $scroll0 -> $scroll2"
Wheel $p[0] $p[1] 10; Start-Sleep -Seconds 1

Case 'gray text in dark mode'
Pf settings set theme dark | Out-Null; ParkMouse; Start-Sleep -Seconds 3
# Gray is the theme's secondary text (fence_chrome.rs: plugin_color), made stronger as far as
# 4.5 : 1 against the plate needs, at most 0.6 of the way to the primary text (theme.rs:
# SECONDARY_BAR, SECONDARY_REACH). Beside light text that is white at 0xC5 of 255 on its way to
# opaque white: 77 % to 91 % over the plate. Dark mode's plate is bright where the wallpaper
# is, and the fence has dark text there: black at 0x9E of 255 on its way to 0xE4, 62 % to 78 %.
# The block's row is read in its middle, at the block's right end: the block is the mean of
# the 8 pixels up to 3 px before its last pixel, the plate the mean of the 8 pixels from 3 px
# after it. (Where the fence stands over a bright curve of the wallpaper, as at 2400 x 1350,
# the plate is not even along a row: a point at the block's left against the plate at the
# row's right end read black at 58 % in red and 67 % in blue.)
$g = Hit 11; $mid = ($g.t + $g.b) / 2
$a = ContentPt ($g.l + 40) $mid; $b = ContentPt ($g.r - 12) $mid
$strip = [Px]::Grab($a[0], $a[1], $b[0] - $a[0] + 1, 1); $c0 = $strip.GetPixel(0, 0); $end = 0
for ($x = $strip.Width - 1; $x -gt 0 -and -not $end; $x--) { $q = $strip.GetPixel($x, 0); if ([math]::Abs($q.R - $c0.R) + [math]::Abs($q.G - $c0.G) + [math]::Abs($q.B - $c0.B) -le 60) { $end = $x } }
function StripMean($from, $to) {
  $px = @($from..$to | Where-Object { $_ -ge 0 -and $_ -lt $strip.Width } | ForEach-Object { $strip.GetPixel($_, 0) })
  if (-not $px.Count) { return @(0, 0, 0) }
  return @('R', 'G', 'B' | ForEach-Object { [int][math]::Round(($px | Measure-Object $_ -Average).Average) })
}
$c = StripMean ($end - 10) ($end - 3); $p = StripMean ($end + 3) ($end + 10)
Log "gray block: its last pixel is $end px after the point 40 DIPs in, of a strip of $($strip.Width) px"
$strip.Dispose()
$lightText = ($c | Measure-Object -Sum).Sum -gt ($p | Measure-Object -Sum).Sum
if ($lightText) { $least = 0xC5 / 255.0; $full = 1.0; $strength = @(0..2 | ForEach-Object { ($c[$_] - $p[$_]) / [math]::Max(1, 255 - $p[$_]) }) } else { $least = 0x9E / 255.0; $full = 0xE4 / 255.0; $strength = @(0..2 | ForEach-Object { ($p[$_] - $c[$_]) / [math]::Max(1, $p[$_]) }) }
$most = $least + 0.6 * ($full - $least)
UiShot 'gray-dark'
Check 'gray is the secondary text of the fence''s text: white at 77 % to 91 % over the plate beside light text, black at 62 % to 78 % beside dark text' (@($strength | Where-Object { $_ -lt $least - 0.03 -or $_ -gt $most + 0.03 }).Count -eq 0) "light text: $lightText; the block $($c -join ' '), the plate beside it $($p -join ' '): at $(($strength | ForEach-Object { [math]::Round($_, 3) }) -join ' ')"
Pf settings set theme light | Out-Null; Start-Sleep -Seconds 2

Case '设置 › 小工具: plain buttons, grey tags, a grey warning for a plugin that asks for nothing'
$ok = PfSettings; PageClick 'nav a[data-page=tools]'; Start-Sleep -Seconds 4
$buttons = Js "[...document.querySelectorAll('#pluginList .pl-row')].filter(r => r.textContent.startsWith('PF ')).map(r => r.querySelector('button').textContent + ':' + r.querySelector('button').className).join(' / ')"
Check 'the 安装 buttons of the list are plain' ($ok -and ($buttons -split ' / ').Count -eq 3 -and $buttons -notmatch 'accent') $buttons
$tags = Js "[...document.querySelectorAll('#pluginList .pl-tags span')].map(s => s.textContent + ':' + (s.className || 'grey')).join(' / ')"
$yellow = Js "[...document.querySelectorAll('#pluginList .pl-tags span.more')].map(s => s.closest('.pl-row').textContent.slice(0, 6)).join(',')"
Check 'tags are grey, only 启动程序 yellow' ($tags -match ':grey' -and $yellow -eq 'PF Sys') "$tags | yellow in: $yellow"
SettingsShot 'settings-list'
$i = [int](Js "[...document.querySelectorAll('#pluginList .pl-row')].findIndex(r => r.textContent.startsWith('PF Plain'))")
PageClick '#pluginList .pl-row button' $i; Start-Sleep -Milliseconds 800
$plain = Js "document.getElementById('plDoesBox').className + ' ok:' + document.getElementById('plOk').className"
SettingsShot 'settings-warning-plain'
PageClick '#plCancel'; Start-Sleep -Milliseconds 500
$i = [int](Js "[...document.querySelectorAll('#pluginList .pl-row')].findIndex(r => r.textContent.startsWith('PF Net'))")
PageClick '#pluginList .pl-row button' $i; Start-Sleep -Milliseconds 800
$net = Js "document.getElementById('plDoesBox').className"
SettingsShot 'settings-warning-net'
PageClick '#plCancel'; Start-Sleep -Milliseconds 500
Check 'the warning of a plugin that asks for nothing is grey, of one that goes online yellow; 安装并添加 stays blue' ($plain -match 'plain' -and $plain -match 'ok:accent' -and $net -notmatch 'plain') "plain: $plain, net: $net"
# 添加到桌面 for the test plugin, which was put into the folder by hand: the feed does not list it.
Js "window.chrome.webview.postMessage({ type: 'action', name: 'pluginAdd', id: 'uidemo' })" | Out-Null; Start-Sleep -Seconds 2

Case 'the end'
PfQuit
$usage = Get-Content "$PfApp\config\usage.json" -Raw -ErrorAction SilentlyContinue
$events = @(); if ($usage) { $events = @(@(($usage | ConvertFrom-Json) | ForEach-Object { $_ })[-1].events | ForEach-Object { "$($_[1])" }) }
$counts = @($events | Group-Object | Sort-Object Count -Descending | ForEach-Object { "$($_.Name)=$($_.Count)" }) -join ' '
$own = @($events | Where-Object { $_ -match '^(plugin_hover|plugin_wheel|fence_ink_changed|rolled_width_stale|start_web_fence|web_call|web_notification|web_page_reload|web_page_failed)$' }).Count
Check 'usage statistics: the text boxes are events, what the program queues for itself is not' ($events -contains 'plugin_line_closed' -and $own -eq 0) "$own of $($events.Count): $counts"
$pl = @(PfUsageEvents | Where-Object { $_ -match '^plugin_(install|update|uninstall|fence|store)\b' })
Check 'usage statistics: 取消 at the two warnings is started and failed.refused; the fence of a plugin the store does not list is unlisted, its id is nowhere' (($pl -join ',') -eq 'plugin_install pf_plain.started,plugin_install pf_plain.failed.refused,plugin_install pf_net.started,plugin_install pf_net.failed.refused,plugin_fence unlisted.page' -and $usage -notmatch 'uidemo') ($pl -join ', ')
Remove-Item Env:\PECOFENCE_USAGE_URL -ErrorAction SilentlyContinue
Stop-Process -Id $script:FeedProc.Id -Force -ErrorAction SilentlyContinue
Remove-Item Env:\PECOFENCE_PLUGINS_URL, Env:\PECOFENCE_WEBVIEW_ARGS -ErrorAction SilentlyContinue
