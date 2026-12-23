# The plugin cards of 设置 › 小工具 and their pictures (the index's screenshot.png): each card's
# picture comes from <config>\plugins-pictures or is downloaded first, checked against the index
# and as a PNG; a plugin without one, or whose picture did not come, shows the plugin glyph.
# Debug build (CDP on the settings page).
#   Part feed (suite line): a local feed (PECOFENCE_PLUGINS_URL) with nine plugins: two good
#     pictures, a JPEG named screenshot.png, one shorter than the index says, one longer, one
#     changed after the index was made, one 4097 pixels wide, a plugin without a picture and a
#     good one last. First opening, the details by mouse and by keyboard, a second opening with
#     the feed stopped, a picture that changes while the page is open and the old file's removal,
#     a changed cache file, the settings window closed during a job, usage statistics untouched.
#   Part lang (suite line): a local feed with four plugins: one with both pictures (screenshot.png
#     and the Chinese screenshot.zh.png of the entry's pictures.zh), one with the English one only,
#     one with the Chinese one only, one without. zh-CN, a switch to English, 繁體中文 and 日本語 with
#     the page open, a restart with the feed stopped.
#   Part live (manual, needs the internet): the real store. First opening, a second opening with
#     the store out of reach (its address a dead port, as tests/store-unreachable.ps1 does; a
#     network that hangs is not played), an install from a card, details, the smallest and a wide
#     window, zh-CN and en, light and dark. --var Tag=150 names the pictures of a 150 % session.
#   Part shots (manual, any debug build, needs the internet): the list of the real store as the
#     build shows it, cropped to the settings window, for before / after pictures.
#   Part readme (manual, needs the internet): the README's picture docs/assets/plugins.png: the
#     English settings window at the plugin cards and, right of it, the To-do plugin's fence
#     with two tasks, one ticked. The crop readme-plugins.png (1330 x 777) is scaled to 1170 x 684.
#   run.sh --box ec2-N --bin target/wintest-bin-debug [--var Part=live] tests/plugin-pictures.ps1
if (-not $Part) { $Part = 'feed' }
if (-not $Tag) { $Tag = '100' }
$Feed = 'C:\pf\run\pfeed'
Add-Type -AssemblyName System.Drawing
# A picture w x h whose colour is its own (red: no two pictures of the feed have the same bytes).
function MakePicture($path, $w, $h, [int]$red = 58, [switch]$Jpeg) {
  $b = New-Object Drawing.Bitmap $w, $h; $g = [Drawing.Graphics]::FromImage($b)
  $g.Clear([Drawing.Color]::FromArgb($red, 120, 170)); $g.FillRectangle([Drawing.Brushes]::White, 8, 8, [int]($w / 3), [int]($h / 4)); $g.Dispose()
  $format = if ($Jpeg) { [Drawing.Imaging.ImageFormat]::Jpeg } else { [Drawing.Imaging.ImageFormat]::Png }
  $b.Save($path, $format); $b.Dispose()
}
function Sha($path) { return (Get-FileHash $path -Algorithm SHA256).Hash.ToLower() }
# The feed's plugins, in the list's order: id letter, and what its picture is.
$script:Kinds = [ordered]@{ a = 'good'; b = 'small'; c = 'jpeg'; d = 'short'; e = 'long'; f = 'changed'; g = 'wide'; h = 'none'; i = 'good' }
$script:Serial = 0
# Writes the plugins at a made-up commit n and the index naming it; the SHA-256 the index lists for each picture, by letter.
function Publish([int]$n, [int]$aWidth = 640) {
  $script:Serial++
  $commit = ('{0:x}' -f $n).PadLeft(40, 'a'); $listed = @{}
  $entries = foreach ($k in $script:Kinds.Keys) {
    $id = "pfp-$k"; $kind = $script:Kinds[$k]
    $dir = "$Feed\$commit\plugins\$id"; New-Item -ItemType Directory -Force $dir | Out-Null
    $m = [ordered]@{ id = $id; version = '1.0.0'; api = 1; layer = 'light'; name = @{ en = "PF $($k.ToUpper()) $kind" }; description = @{ en = "A test plugin whose picture is $kind. " * 3 }
      author = 'tester'; minPecoFence = '0.4.0'; permissions = @{}; settings = @() }
    [IO.File]::WriteAllText("$dir\plugin.json", ($m | ConvertTo-Json -Depth 6))
    [IO.File]::WriteAllText("$dir\main.js", "pf.on('start', () => pf.show({ rows: [{ text: '$id' }] }));" + [char]13 + [char]10)
    [IO.File]::WriteAllText("$dir\README.md", "# $id" + [char]13 + [char]10)
    $shot = "$dir\screenshot.png"; $red = 20 * (1 + [array]::IndexOf(@($script:Kinds.Keys), $k))
    switch ($kind) {
      'good' { MakePicture $shot $(if ($k -eq 'a') { $aWidth } else { 640 }) $(if ($k -eq 'a') { [int]($aWidth * 5 / 8) } else { 400 }) $red }
      'small' { MakePicture $shot 260 150 $red }
      'jpeg' { MakePicture $shot 640 400 $red -Jpeg }
      'wide' { MakePicture $shot 4097 8 $red }
      'none' { }
      'both' { MakePicture $shot 640 400 $red; MakePicture "$dir\screenshot.zh.png" 600 375 ($red + 9) }
      'zh' { MakePicture "$dir\screenshot.zh.png" 600 375 ($red + 9) }
      default { MakePicture $shot 640 400 $red }
    }
    # The Chinese picture is not among the files: the entry's pictures.zh names it.
    $files = @(foreach ($f in @(Get-ChildItem $dir -File | Where-Object { $_.Name -ne 'screenshot.zh.png' })) { [ordered]@{ name = $f.Name; size = $f.Length; sha256 = (Sha $f.FullName) } })
    $pic = $files | Where-Object { $_.name -eq 'screenshot.png' }
    if ($pic) { $listed[$k] = $pic.sha256 }
    # After the index has its size and hash: the index lists 7 bytes more (short), the file gets 7 bytes more (long), its last bytes change (changed).
    if ($kind -eq 'short') { $pic.size = $pic.size + 7 }
    if ($kind -eq 'long') { Add-Content -LiteralPath $shot -Value 'longer!' -NoNewline -Encoding Ascii }
    if ($kind -eq 'changed') { $bytes = [IO.File]::ReadAllBytes($shot); $bytes[$bytes.Length - 20] = $bytes[$bytes.Length - 20] -bxor 0xFF; [IO.File]::WriteAllBytes($shot, $bytes) }
    $m.files = $files
    $zh = Get-Item "$dir\screenshot.zh.png" -ErrorAction SilentlyContinue
    if ($zh) { $m.pictures = @{ zh = [ordered]@{ name = $zh.Name; size = $zh.Length; sha256 = (Sha $zh.FullName) } }; $listed["$k.zh"] = $m.pictures.zh.sha256 }
    $m
  }
  [IO.File]::WriteAllText("$Feed\index.json", ([ordered]@{ format = 1; serial = $script:Serial; commit = $commit; plugins = @($entries) } | ConvertTo-Json -Depth 8))
  Log "published commit $commit serial $script:Serial"
  return $listed
}
function StartFeed() { $script:FeedProc = PfFeed 8733 -log 'C:\pf\run\pfeed.log' -Slow }
function StopFeed() { if ($script:FeedProc) { Stop-Process -Id $script:FeedProc.Id -Force -ErrorAction SilentlyContinue; $script:FeedProc = $null } }
function ToolsPage() { $ok = PfSettings; PageClick 'nav a[data-page=tools]'; return $ok }
function PageClose() {
  $w = [G]::FindWindowW('PecoFence.Settings', [NullString]::Value)
  if ($w -ne [IntPtr]::Zero) { [W]::PostMessageW($w, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null; WaitGoneWin 'PecoFence.Settings' 8 | Out-Null; Start-Sleep -Milliseconds 500 }
}
# Each card's plugin and what its picture area shows: the picture's own size, 'glyph' or 'empty' (on its way).
function Pics() { return [string](Js "[...document.querySelectorAll('#pluginList .pl-row')].map(r => { const i = r.querySelector('.pl-pic img'); return r.dataset.plugin.replace('pfp-', '') + ':' + (i && i.complete && i.naturalWidth ? i.naturalWidth + 'x' + i.naturalHeight : r.querySelector('.pl-pic .ic') ? 'glyph' : 'empty'); }).join(' ')") }
# Waits until no card's picture is on its way; what the cards show then.
function PicsDone($sec = 40) { JsWait "document.querySelectorAll('#pluginList .pl-row').length > 0 && ![...document.querySelectorAll('#pluginList .pl-row .pl-pic')].some(b => !b.childElementCount)" $sec | Out-Null; Start-Sleep -Milliseconds 300; return (Pics) }
function Columns() { return [int](Js "new Set([...document.querySelectorAll('#pluginList .pl-row')].map(r => r.offsetLeft)).size") }
function Cache() { return @(Get-ChildItem "$script:Config\plugins-pictures" -File -ErrorAction SilentlyContinue | ForEach-Object Name | Sort-Object) }
# The lines of the app's log that match (the shareable copy of the log is left out: it has every line once more).
function N($regex) { return @(PfLogFiles | Where-Object { $_.Name -notlike '*.share.log' } | ForEach-Object { Get-Content $_.FullName -Encoding UTF8 } | Where-Object { $_ -match $regex }).Count }
# What stands over the cards: 'offline' (连不上插件商店 with 重试), 'unverified', or 'listed'.
# $sec: waits that long for the card (the index's addresses are tried one after another first).
function StoreStatus($sec = 0) {
  for ($i = 0; $i -le $sec * 4; $i++) {
    $s = [string](Js "(() => { const c = document.getElementById('pluginList').firstElementChild; return c && !c.matches('.pl-row') && c.querySelector('button') ? (c.querySelector('.t') ? 'offline' : 'unverified') : 'listed'; })()")
    if ($s -ne 'listed') { return $s }
    Start-Sleep -Milliseconds 250
  }
  return $s
}
# The settings window alone, with the list's heading at the top of the page.
function ListShot($name, $sel = '#plugins') {
  Js "(() => { const m = document.querySelector('main'), e = document.querySelector('$sel'); m.scrollTop += e.getBoundingClientRect().top - m.getBoundingClientRect().top - 12; return true; })()" | Out-Null
  Start-Sleep -Milliseconds 700
  $r = Rect (WaitWin 'PecoFence.Settings' 2)
  Crop $name $r.L $r.T ($r.R - $r.L) ($r.B - $r.T) | Out-Null
}
# Nothing listens there: a test run records usage statistics, and an upload fails without harm.
$env:PECOFENCE_USAGE_URL = 'http://127.0.0.1:9'
$env:PECOFENCE_WEBVIEW_ARGS = '--remote-debugging-port=9352'
CloseWindows

if ($Part -eq 'feed') {
  trap { PfTrap $_; continue }
  Case 'F1 the first opening: cards, pictures, what is refused and why'
  New-Item -ItemType Directory -Force $Feed | Out-Null
  StartFeed
  $listed = Publish 1
  $env:PECOFENCE_PLUGINS_URL = 'http://127.0.0.1:8733/index.json'
  PfStart -Lang en
  $script:Config = Split-Path (PfJson status).configPath
  $ok = ToolsPage
  $shown = PicsDone
  Check 'F1 nine cards, three in a row' ($ok -and @($shown -split ' ').Count -eq 9 -and (Columns) -eq 3) "columns=$(Columns) $shown"
  Check 'F1 the good pictures show, the last one too; every other card has the glyph' ($shown -eq 'a:640x400 b:260x150 c:glyph d:glyph e:glyph f:glyph g:glyph h:glyph i:640x400') $shown
  $asked = PfWaitLog 'plugins: pictures asked' 5
  Check 'F1 the page asked once for the eight pictures of the index' ((N 'plugins: pictures asked') -eq 1 -and "$asked" -match 'asked=8 listed=8') "$asked"
  Check 'F1 three pictures downloaded and kept' ((N 'plugins: picture downloaded.*saved=true') -eq 3) "downloaded=$(N 'plugins: picture downloaded')"
  $why = @('not a PNG', 'size differs from the index', 'SHA-256 differs from the index', 'width or height out of bounds') | ForEach-Object { $_ + '=' + (N ('plugins: picture refused.*reason="?' + $_)) }
  Check 'F1 each refused picture is logged once with its reason' (($why -join ' ') -eq 'not a PNG=1 size differs from the index=1 SHA-256 differs from the index=1 width or height out of bounds=1') ($why -join ' ')
  Check 'F1 the longer file is cut at the size the index lists and not taken; no job ended early' ((N 'plugins: picture not taken from this address') -eq 1 -and (N 'no address answered') -eq 0) "not taken=$(N 'plugins: picture not taken from this address')"
  $want = @(@('a', 'b', 'i') | ForEach-Object { "$($listed[$_]).png" } | Sort-Object)
  Check 'F1 the folder holds the three good pictures by their SHA-256' (((Cache) -join ' ') -eq ($want -join ' ')) ((Cache) -join ' ')
  $area = Js "[...document.querySelectorAll('#pluginList .pl-row .pl-pic')].map(b => { const r = b.getBoundingClientRect(), i = b.querySelector('img'); return Math.abs(r.width / r.height - 1.6) < 0.02 && (!i || getComputedStyle(i).objectFit === 'contain'); }).every(Boolean)"
  Check 'F1 every picture area is 16:10 and fits its whole picture' ([bool]$area) ''
  ListShot 'feed-first'

  Case 'F2 the details: a click on a card, Enter and Tab on a name'
  PageClick '.pl-row[data-plugin=pfp-a] .pl-pic'; Start-Sleep -Milliseconds 700
  $d = Js "(() => { const d = document.querySelector('.pl-detail[data-plugin=pfp-a]'), c = document.querySelector('.pl-row[data-plugin=pfp-a]'), g = document.querySelector('.pl-row[data-plugin=pfp-d]'); if (!d) return null; const i = d.querySelector('.pl-head .pl-pic img'), b = d.getBoundingClientRect(); return { big: i ? i.naturalWidth : 0, alt: i ? i.alt : '', wide: Math.round(d.querySelector('.pl-head .pl-pic').getBoundingClientRect().width), under: b.top >= c.getBoundingClientRect().bottom && b.top < g.getBoundingClientRect().top, text: d.innerText, open: c.classList.contains('open') }; })()"
  Check 'F2 a click on a card opens its details under its row, with the picture at up to 320 px' ($d -and $d.big -eq 640 -and $d.alt -eq 'PF A good' -and $d.wide -le 322 -and $d.under -and $d.open) "big=$($d.big) alt=$($d.alt) wide=$($d.wide) under=$($d.under)"
  Check 'F2 the details name the plugin, its author and version, and what it does' ("$($d.text)" -match 'PF A good' -and "$($d.text)" -match 'tester · 1\.0\.0' -and "$($d.text)" -match 'What it does' -and "$($d.text)" -match 'Install') ("$($d.text)" -replace "\s+", ' ')
  Js "document.querySelector('.pl-row[data-plugin=pfp-b] .t').focus()" | Out-Null
  [G]::Press(0x0D); Start-Sleep -Milliseconds 700
  $k = Js "({ open: !!document.querySelector('.pl-detail[data-plugin=pfp-b]'), on: document.activeElement.textContent, expanded: document.activeElement.getAttribute('aria-expanded') })"
  Check 'F2 Enter on a name opens the details and the keyboard stays on the name' ($k.open -and $k.on -eq 'PF B small' -and $k.expanded -eq 'true') "open=$($k.open) on=$($k.on)"
  [G]::Press(0x09); Start-Sleep -Milliseconds 300
  $t1 = [string](Js "document.activeElement.tagName + ' ' + document.activeElement.textContent + ' ' + !!document.activeElement.closest('.pl-row[data-plugin=pfp-b]')")
  [G]::Press(0x09); Start-Sleep -Milliseconds 300
  $t2 = [string](Js "document.activeElement.tagName + ' ' + !!document.activeElement.closest('.pl-detail[data-plugin=pfp-b]')")
  Check 'F2 Tab goes to the button of the card, then into its details' ($t1 -eq 'BUTTON Install true' -and $t2 -eq 'BUTTON true') "$t1 | $t2"
  Js "document.querySelector('.pl-row[data-plugin=pfp-b] .t').focus()" | Out-Null
  [G]::Press(0x20); Start-Sleep -Milliseconds 800
  $k = Js "({ open: !!document.querySelector('.pl-detail[data-plugin=pfp-b]'), on: document.activeElement.textContent })"
  Check 'F2 Space on the name closes them, the keyboard still on the name' (-not $k.open -and $k.on -eq 'PF B small') "open=$($k.open) on=$($k.on)"
  ListShot 'feed-details' '.pl-row[data-plugin=pfp-a]'

  Case 'F3 the second opening with the feed stopped: the kept pictures show'
  PageClose
  StopFeed
  $cacheHits = N 'plugins: picture from the cache'; $notTaken = N 'plugins: picture not taken from this address'
  $ok = ToolsPage
  $shown = PicsDone
  $status = StoreStatus 15
  Check 'F3 the list of the kept index, the store out of reach, the three kept pictures' ($ok -and $status -eq 'offline' -and $shown -eq 'a:640x400 b:260x150 c:glyph d:glyph e:glyph f:glyph g:glyph h:glyph i:640x400') "status=$status $shown"
  Check 'F3 they came from the folder' ((N 'plugins: picture from the cache') - $cacheHits -eq 3) "cache hits=$((N 'plugins: picture from the cache') - $cacheHits)"
  Check 'F3 one picture was tried, then none: one line says so' ((N 'plugins: picture not taken from this address') - $notTaken -eq 1 -and (N 'no address answered for a picture') -eq 1) "tried=$((N 'plugins: picture not taken from this address') - $notTaken) $(PfWaitLog 'no address answered for a picture' 2)"

  Case 'F4 another picture for a plugin while the page is open; the old file goes'
  StartFeed
  $old = $listed['a']
  $listed = Publish 2 320
  PageClick 'nav a[data-page=general]'; PageClick 'nav a[data-page=tools]'
  $a = JsWait "(() => { const i = document.querySelector('.pl-row[data-plugin=pfp-a] .pl-pic img'); return i && i.complete && i.naturalWidth === 320; })()" 30
  Check 'F4 the card shows the new picture' ([bool]$a -and $listed['a'] -ne $old) (Pics)
  $files = Cache
  Check 'F4 the folder has the new file and no longer the old one' ($files -contains "$($listed['a']).png" -and $files -notcontains "$old.png" -and (N 'pictures the index no longer names removed') -ge 1) "$($files -join ' ') $(PfWaitLog 'pictures the index no longer names removed' 2)"

  Case 'F5 a kept file that was changed is fetched again'
  PageClose
  $b = "$script:Config\plugins-pictures\$($listed['b']).png"
  [IO.File]::WriteAllText($b, 'not the picture')
  $ok = ToolsPage
  $shown = PicsDone
  Check 'F5 the card shows the picture, the file is the one of the index again, the log says why it was fetched' ($shown -match 'b:260x150' -and (Sha $b) -eq $listed['b'] -and (N 'cached picture refused.*size differs') -eq 1) "$shown $(PfWaitLog 'cached picture refused' 2)"

  Case 'F6 the settings window closed while pictures come'
  PageClose
  Remove-Item "$script:Config\plugins-pictures\*" -Force
  # The second picture comes 8 s late: the window closes while the job waits for it.
  $slow = "$Feed\$(('{0:x}' -f 2).PadLeft(40, 'a'))\plugins\pfp-b\screenshot.png.slow"
  Set-Content $slow 'late'
  $down = N 'plugins: picture downloaded'
  $ok = ToolsPage
  JsWait "!!document.querySelector('.pl-row[data-plugin=pfp-a] .pl-pic img')" 15 | Out-Null
  PageClose
  $closed = PfWaitLog 'settings window closed, pictures left unfetched' 20
  Start-Sleep -Seconds 3
  Check 'F6 the job ends at the picture after the one it waited for' ([bool]$closed -and (N 'plugins: picture downloaded') - $down -le 2 -and (Cache) -notcontains "$($listed['i']).png") "$closed downloaded=$((N 'plugins: picture downloaded') - $down) files=$((Cache).Count)"
  Remove-Item $slow -Force

  Case 'F7 usage statistics: nothing new'
  PfQuit
  StopFeed
  $events = @(PfUsageEvents)
  Check 'F7 the pictures record nothing: the page shown, no plugin event' (@($events | Where-Object { $_ -match 'picture' -or $_ -match '^plugin_(install|update|uninstall|fence)' }).Count -eq 0 -and @($events | Where-Object { $_ -eq 'settings.page tools' }).Count -ge 1) (($events | Select-Object -Unique) -join ', ')
}

if ($Part -eq 'lang') {
  trap { PfTrap $_; continue }
  # The English pictures are 640 x 400, the Chinese ones 600 x 375.
  $script:Kinds = [ordered]@{ a = 'both'; b = 'en'; c = 'zh'; d = 'none' }
  Case 'G1 a Chinese interface shows the Chinese picture, or the one picture the plugin has'
  # A feed of its own: no file of an earlier part of this steps file.
  Remove-Item $Feed, 'C:\pf\run\pfeed.log' -Recurse -Force -ErrorAction SilentlyContinue
  New-Item -ItemType Directory -Force $Feed | Out-Null
  StartFeed
  $listed = Publish 1
  $env:PECOFENCE_PLUGINS_URL = 'http://127.0.0.1:8733/index.json'
  PfStart -Lang zh-CN
  $script:Config = Split-Path (PfJson status).configPath
  $ok = ToolsPage
  $shown = PicsDone
  Check 'G1 zh-CN: the Chinese picture where the plugin has one, else its English one, the glyph without any' ($ok -and $shown -eq 'a:600x375 b:640x400 c:600x375 d:glyph') $shown
  $hash = [string](Js "document.querySelector('.pl-row[data-plugin=pfp-a] .pl-pic').dataset.picture")
  Check 'G1 the card of the plugin with both names the SHA-256 of the Chinese one' ($hash -eq $listed['a.zh'] -and $hash -ne $listed['a']) $hash
  $want = @(@('a.zh', 'b', 'c.zh') | ForEach-Object { "$($listed[$_]).png" } | Sort-Object)
  Check 'G1 three pictures downloaded and kept; the English one of the plugin with both is not fetched' ((N 'plugins: picture downloaded.*saved=true') -eq 3 -and ((Cache) -join ' ') -eq ($want -join ' ')) "downloaded=$(N 'plugins: picture downloaded') $((Cache) -join ' ')"
  $fed = @(Get-Content 'C:\pf\run\pfeed.log' | Where-Object { $_ -match 'screenshot' } | ForEach-Object { ($_ -split ' ')[1] -replace '^/a+1/plugins/pfp-', '' })
  Check 'G1 the feed was asked for these three files' (($fed -join ' ') -eq 'a/screenshot.zh.png b/screenshot.png c/screenshot.zh.png') ($fed -join ' ')
  ListShot 'lang-zh-CN'

  Case 'G2 the language changes while the page is open'
  Pf settings set language en | Out-Null
  $a = JsWait "(() => { const i = document.querySelector('.pl-row[data-plugin=pfp-a] .pl-pic img'); return i && i.complete && i.naturalWidth === 640; })()" 30
  $shown = PicsDone
  Check 'G2 English: the English picture where the plugin has one, else its Chinese one' ([bool]$a -and $shown -eq 'a:640x400 b:640x400 c:600x375 d:glyph') $shown
  $asked = PfWaitLog 'plugins: pictures asked asked=1' 5
  $files = Cache
  Check 'G2 one picture was asked for and downloaded; the Chinese one of that plugin stays in the folder' ([bool]$asked -and (N 'plugins: picture downloaded') -eq 4 -and $files.Count -eq 4 -and $files -contains "$($listed['a']).png" -and $files -contains "$($listed['a.zh']).png") "$asked downloaded=$(N 'plugins: picture downloaded') files=$($files.Count)"
  ListShot 'lang-en'
  $asks = N 'plugins: pictures asked'
  Pf settings set language zh-TW | Out-Null
  $a = JsWait "(() => { const i = document.querySelector('.pl-row[data-plugin=pfp-a] .pl-pic img'); return i && i.complete && i.naturalWidth === 600; })()" 30
  $tw = PicsDone
  Pf settings set language ja | Out-Null
  $b = JsWait "(() => { const i = document.querySelector('.pl-row[data-plugin=pfp-a] .pl-pic img'); return i && i.complete && i.naturalWidth === 640; })()" 30
  $ja = PicsDone
  Check 'G2 繁體中文 shows the Chinese pictures, 日本語 the English ones' ([bool]$a -and [bool]$b -and $tw -eq 'a:600x375 b:640x400 c:600x375 d:glyph' -and $ja -eq 'a:640x400 b:640x400 c:600x375 d:glyph') "zh-TW $tw | ja $ja"
  Check 'G2 the page had both by then: nothing more was asked or downloaded' ((N 'plugins: pictures asked') -eq $asks -and (N 'plugins: picture downloaded') -eq 4) "asked=$((N 'plugins: pictures asked') - $asks) downloaded=$(N 'plugins: picture downloaded')"

  Case 'G3 a restart with the feed stopped: both languages from the folder'
  PageClose
  PfQuit
  StopFeed
  PfStart -Lang en
  # Counted from here: after a restart the earlier log is there once more.
  $hits = N 'plugins: picture from the cache'; $down = N 'plugins: picture downloaded'
  $ok = ToolsPage
  $en = PicsDone
  Pf settings set language zh-CN | Out-Null
  $a = JsWait "(() => { const i = document.querySelector('.pl-row[data-plugin=pfp-a] .pl-pic img'); return i && i.complete && i.naturalWidth === 600; })()" 30
  $zh = PicsDone
  Check 'G3 English, then 简体中文: each shows its pictures' ($ok -and [bool]$a -and $en -eq 'a:640x400 b:640x400 c:600x375 d:glyph' -and $zh -eq 'a:600x375 b:640x400 c:600x375 d:glyph') "en $en | zh-CN $zh"
  Check 'G3 the four pictures came from the folder, none was downloaded' ((N 'plugins: picture from the cache') - $hits -eq 4 -and (N 'plugins: picture downloaded') -eq $down -and (Cache).Count -eq 4) "cache hits=$((N 'plugins: picture from the cache') - $hits) downloaded=$((N 'plugins: picture downloaded') - $down) files=$((Cache).Count)"
  PageClose
  PfQuit
}

if ($Part -eq 'live') {
  trap { PfTrap $_; continue }
  Case "L1 the real store, first opening ($Tag %)"
  PfStart -Lang zh-CN
  $script:Config = Split-Path (PfJson status).configPath
  $ok = ToolsPage
  $read = PfWaitLog 'plugins: index read' 60
  $shown = PicsDone 120
  $with = [int](Js "document.querySelectorAll('#pluginList .pl-row .pl-pic[data-picture]').length"); $all = [int](Js "document.querySelectorAll('#pluginList .pl-row').length")
  $imgs = @($shown -split ' ' | Where-Object { $_ -match ':\d+x\d+$' }).Count
  Check 'L1 the store is listed as cards, three in a row' ($ok -and [bool]$read -and $all -ge 21 -and (Columns) -eq 3) "plugins=$all with a picture=$with columns=$(Columns) scale=$(Js 'devicePixelRatio')"
  Check 'L1 every plugin with a picture in the index shows it, the others the glyph' ($with -ge 6 -and $imgs -eq $with -and $shown -notmatch 'empty') "$imgs of $with; $shown"
  Check 'L1 each picture was downloaded once and kept' ((N 'plugins: picture downloaded.*saved=true') -eq $with -and (Cache).Count -eq $with -and (N 'plugins: picture refused') -eq 0) "downloaded=$(N 'plugins: picture downloaded') files=$((Cache).Count) $(PfWaitLog 'plugins: pictures asked' 2)"
  ListShot "live-$Tag-zh-light"

  Case 'L2 the second opening with the store out of reach'
  PageClose; PfQuit
  $env:PECOFENCE_PLUGINS_URL = 'http://127.0.0.1:9/index.json'
  PfStart -Lang zh-CN
  $hits = N 'plugins: picture from the cache'; $down = N 'plugins: picture downloaded'
  $ok = ToolsPage
  $shown2 = PicsDone 60
  $status = StoreStatus 15
  Check 'L2 the cards and every picture are there without the store' ($ok -and $status -eq 'offline' -and $shown2 -eq $shown) "status=$status same=$($shown2 -eq $shown)"
  Check 'L2 all from the folder, nothing downloaded' ((N 'plugins: picture from the cache') - $hits -eq $with -and (N 'plugins: picture downloaded') -eq $down) "cache hits=$((N 'plugins: picture from the cache') - $hits) downloaded=$((N 'plugins: picture downloaded') - $down)"
  ListShot "live-$Tag-zh-light-offline"

  Case 'L3 an install from a card, and the details'
  PageClose; PfQuit
  Remove-Item Env:PECOFENCE_PLUGINS_URL
  PfStart -Lang zh-CN
  $ok = ToolsPage
  PicsDone 60 | Out-Null
  PfWaitLog 'plugins: index read' 60 | Out-Null; Start-Sleep -Seconds 1
  PageClick '.pl-row[data-plugin=clock] button'; Start-Sleep -Milliseconds 800
  $warn = [string](Js "document.getElementById('plBack').hidden ? '' : document.getElementById('plTitle').textContent")
  PageClick '#plOk'
  $got = $null; for ($i = 0; $i -lt 240 -and -not $got; $i++) { $got = Get-Content "$script:Config\plugins\clock\current.txt" -ErrorAction SilentlyContinue; Start-Sleep -Milliseconds 250 }
  $card = JsWait "(() => { const r = document.querySelector('.pl-row[data-plugin=clock]'), b = r.querySelector('button'); return b.disabled && !!r.querySelector('.pl-pic img') ? b.textContent : ''; })()" 30
  Check 'L3 安装 on the 时钟 card asks, installs it and adds its fence; the card keeps its picture' ($warn -ne '' -and [bool]$got -and "$card" -eq '已在桌面上' -and @(PluginFences 'clock').Count -eq 1) "warning=$warn version=$got card=$card fences=$(@(PluginFences 'clock').Count)"
  PageClick '.pl-row[data-plugin=pc-status] .pl-pic'; Start-Sleep -Milliseconds 800
  $d = Js "(() => { const d = document.querySelector('.pl-detail[data-plugin=pc-status]'); if (!d) return null; const i = d.querySelector('.pl-head .pl-pic img'); return { big: i ? i.naturalWidth : 0, wide: Math.round(d.querySelector('.pl-head .pl-pic').getBoundingClientRect().width), text: d.innerText }; })()"
  Check 'L3 a click on the 电脑状态 card opens its details with the large picture' ($d -and $d.big -gt 0 -and $d.wide -le 322 -and "$($d.text)" -match '它会做的事' -and "$($d.text)" -match '在 GitHub 上看介绍') "big=$($d.big) wide=$($d.wide)"
  ListShot "live-$Tag-zh-light-details" '.pl-row[data-plugin=pc-status]'
  PageClick '.pl-row[data-plugin=pc-status] .pl-pic'; Start-Sleep -Milliseconds 700

  Case 'L4 the smallest window and a wide one'
  $h = WaitWin 'PecoFence.Settings' 2; $r = Rect $h; $dpr = [double](Js 'devicePixelRatio')
  [L]::MoveWindow($h, 40, 40, 300, 300, $true) | Out-Null; Start-Sleep -Milliseconds 800
  $small = Rect $h; $c2 = Columns
  $fit = [bool](Js "[...document.querySelectorAll('#pluginList .pl-row')].every(r => r.scrollWidth <= r.clientWidth + 1) && document.documentElement.scrollWidth <= document.documentElement.clientWidth")
  Check 'L4 the smallest window (720 x 480) shows two cards in a row, nothing cut' ($c2 -eq 2 -and $fit) "window $($small.R - $small.L) x $($small.B - $small.T) px at scale $dpr, columns=$c2 fit=$fit"
  ListShot "live-$Tag-zh-light-small"
  [L]::MoveWindow($h, 20, 20, 1560, 840, $true) | Out-Null; Start-Sleep -Milliseconds 800
  $wide = [int](Js "Math.round(document.querySelector('#pluginList .pl-row .pl-pic').getBoundingClientRect().width)")
  Check 'L4 a wide window still shows three in a row' ((Columns) -eq 3) "columns=$(Columns) picture area $wide px wide"
  ListShot "live-$Tag-zh-light-wide"
  [L]::MoveWindow($h, $r.L, $r.T, $r.R - $r.L, $r.B - $r.T, $true) | Out-Null; Start-Sleep -Milliseconds 800

  Case 'L5 dark, English'
  $fits = { [bool](Js "[...document.querySelectorAll('#pluginList .pl-row')].every(r => r.scrollWidth <= r.clientWidth + 1 && [...r.querySelectorAll('.t, .s, button')].every(e => e.getBoundingClientRect().right <= r.getBoundingClientRect().right + 0.5))") }
  Pf settings set theme dark | Out-Null; Start-Sleep -Seconds 2
  $dark = [bool](Js "!document.documentElement.classList.contains('light')")
  ListShot "live-$Tag-zh-dark"
  Pf settings set language en | Out-Null; Start-Sleep -Seconds 2
  $en1 = & $fits; $lede = [string](Js "document.querySelector('#pluginsPart .page-lede').textContent")
  ListShot "live-$Tag-en-dark"
  Pf settings set theme light | Out-Null; Start-Sleep -Seconds 2
  ListShot "live-$Tag-en-light"
  Check 'L5 dark and English: the cards keep their pictures, no text leaves its card, the sentence over the list is the new one' ($dark -and $en1 -and $lede -match 'Click a plugin for details' -and (Pics) -notmatch 'empty') "dark=$dark fits=$en1 lede=$lede"
  PfQuit
}

if ($Part -eq 'shots') {
  trap { PfTrap $_; continue }
  Case "the list of the real store as this build shows it ($Tag)"
  PfStart -Lang zh-CN
  $ok = ToolsPage
  $read = PfWaitLog 'plugins: index read' 60
  JsWait "document.querySelectorAll('#pluginList .pl-row').length >= 21" 30 | Out-Null
  Start-Sleep -Seconds 12
  Check 'the store is listed' ($ok -and [bool]$read) "rows=$(Js "document.querySelectorAll('#pluginList .pl-row').length")"
  ListShot "$Tag-zh-light"
  $status = "[...document.querySelectorAll('#pluginList .pl-row')].find(r => r.textContent.startsWith('电脑状态'))"
  Js "(() => { $status.click(); return true; })()" | Out-Null; Start-Sleep -Seconds 1
  Js "(() => { const m = document.querySelector('main'), e = [...document.querySelectorAll('#pluginList .pl-row')].find(r => r.textContent.startsWith('便签')); m.scrollTop += e.getBoundingClientRect().top - m.getBoundingClientRect().top - 12; return true; })()" | Out-Null
  Start-Sleep -Milliseconds 700
  $r = Rect (WaitWin 'PecoFence.Settings' 2); Crop "$Tag-zh-light-details" $r.L $r.T ($r.R - $r.L) ($r.B - $r.T) | Out-Null
  Js "(() => { $status.click(); return true; })()" | Out-Null; Start-Sleep -Seconds 1
  Pf settings set theme dark | Out-Null; Start-Sleep -Seconds 2
  ListShot "$Tag-zh-dark"
  Pf settings set theme light | Out-Null; Pf settings set language en | Out-Null; Start-Sleep -Seconds 2
  ListShot "$Tag-en-light"
  PfQuit
}

if ($Part -eq 'readme') {
  trap { PfTrap $_; continue }
  Case 'the picture of the README: the plugin cards and a To-do fence'
  # The box's own shortcuts leave the desktop for the picture; a few everyday things come in.
  New-Item -ItemType Directory -Force "$PfRun\kept" | Out-Null
  Move-Item "$PfDesk\EC2*" "$PfRun\kept"
  foreach ($n in 'Photos', 'Projects', 'Recipes') { New-Item -ItemType Directory -Force "$PfDesk\$n" | Out-Null }
  foreach ($n in 'Ideas.txt', 'Shopping list.txt', 'Travel notes.txt') { DeskFile $n | Out-Null }
  PfStart -Lang en
  $script:Config = Split-Path (PfJson status).configPath
  $ok = ToolsPage
  PfWaitLog 'plugins: index read' 60 | Out-Null
  PicsDone 60 | Out-Null
  PageClick '.pl-row[data-plugin=todo] button'; Start-Sleep -Milliseconds 800
  PageClick '#plOk'
  $got = $null; for ($i = 0; $i -lt 240 -and -not $got; $i++) { $got = Get-Content "$script:Config\plugins\todo\current.txt" -ErrorAction SilentlyContinue; Start-Sleep -Milliseconds 250 }
  Start-Sleep -Seconds 3
  $todo = @(PluginFences 'todo')[0]
  # The To-do fence under the fences of the first run, at the right edge; the settings window left of them.
  $others = @(@(PfJson fence list) | Where-Object { $_ -and $_.id -and $_.id -ne $todo.id -and $_.windowRect -and $_.windowRect.x -ge 1200 })
  $below = 12 + [int](($others | ForEach-Object { $_.windowRect.y + $_.windowRect.h } | Measure-Object -Maximum).Maximum)
  $right = [int](($others | ForEach-Object { $_.windowRect.x + $_.windowRect.w } | Measure-Object -Maximum).Maximum)
  Pf fence move $todo.id --rect "$($right - 280),$below,280,240" | Out-Null; Start-Sleep -Seconds 1
  $h = WaitWin 'PecoFence.Settings' 2
  [L]::MoveWindow($h, 299, 100, 960, 660, $true) | Out-Null; Start-Sleep -Milliseconds 800
  # Two tasks typed into the fence's top line, the first one ticked.
  $wr = (FenceGet $todo.id).windowRect
  [G]::Click([int]($wr.x + 90), [int]($wr.y + 36 + 16)); Start-Sleep -Milliseconds 500
  [G]::Type('Buy milk'); Start-Sleep -Milliseconds 300; [G]::Press(0x0D); Start-Sleep -Milliseconds 600
  [G]::Click([int]($wr.x + 90), [int]($wr.y + 36 + 16)); Start-Sleep -Milliseconds 500
  [G]::Type('Call the bank'); Start-Sleep -Milliseconds 300; [G]::Press(0x0D); Start-Sleep -Milliseconds 800
  Shot 'readme-before-tick'
  [G]::Click([int]($wr.x + 22), [int]($wr.y + 36 + 34 + 12)); Start-Sleep -Milliseconds 800
  $out = FenceOut $todo.id
  Check 'To-do is installed from its card and holds two tasks' ($ok -and [bool]$got -and "$out" -match 'Call the bank' -and "$out" -match 'Buy milk') "version=$got below=$below fence=$($wr.x),$($wr.y),$($wr.w),$($wr.h) output=$($out -replace "\s+", ' ')"
  # The page at the cards; the pointer away from the picture.
  [G]::Click(299 + 480, 100 + 12); Start-Sleep -Milliseconds 300
  Js "(() => { const m = document.querySelector('main'), e = document.getElementById('plugins'); m.scrollTop += e.getBoundingClientRect().top - m.getBoundingClientRect().top - 12; return true; })()" | Out-Null
  [G]::MoveTo(1240, 840); Start-Sleep -Milliseconds 900
  Crop 'readme-plugins' 270 0 1330 777 | Out-Null
  Shot 'readme-screen'
  PfQuit
  Move-Item "$PfRun\kept\*" $PfDesk
  foreach ($n in 'Photos', 'Projects', 'Recipes') { Remove-Item "$PfDesk\$n" }
}
