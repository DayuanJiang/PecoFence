# The ready-made themes of Settings › 常规 › 外观 › 主题风格 (round 2026-11-27; usage statistics:
# 330 installs clicked 自定义 and 49 stayed; feedback #234 asked for an opaque look). Parts ($Part):
#   page    (a debug build: the page is read over CDP, the clicks are real) the four themes are
#           cards beside Fluent and Liquid Glass and one click applies each; 「用主题文件自己做
#           一个」 opens the list of theme files, 打开主题文件夹 makes the folder with one file to
#           change; the example files 0.5.1 wrote are listed only once changed, or while chosen
#   solid   纯色 is a plate: over a busy wallpaper its pixels are one colour, light and dark
#   strip   the same fences in every look of $Looks on every wallpaper of $Walls, in light and in
#           dark mode: one picture each (shots <look>-<mode>-<wall>.png), for the eye
#   shots   the settings window as it opens, and after a click on the third card of the first row
#           (自定义 up to 0.5.1, 纯色 now): for a before / after pair
# run.sh --bin target/wintest-bin-debug --extra ui/themes tests/theme-cards.ps1
# run.sh --extra DIR --var Part=strip [--var Looks=a,b] [--var Walls=light,dark,busy] tests/theme-cards.ps1
#   a look is fluent | glass | a ready-made theme's name (solid, frosted, warm, midnight) |
#   file_<name> (DIR\<name>.json, copied into the themes folder: this also runs on older builds)
#   a wallpaper is light | dark (two of Windows' pictures) | busy (DIR\busy.jpg, or a drawn one)
if (-not (Get-Variable Part -ErrorAction SilentlyContinue)) { $Part = 'page,solid' }
if (-not (Get-Variable Looks -ErrorAction SilentlyContinue)) { $Looks = 'fluent,glass,solid,frosted,warm,midnight' }
if (-not (Get-Variable Walls -ErrorAction SilentlyContinue)) { $Walls = 'light,dark,busy' }
trap { PfTrap $_; continue }

function FWin($t) { return [G]::FindWindowW('PecoFence.Fence', $t) }
function TcWall($wall) {
  $p = switch ($wall) {
    'light' { 'C:\Windows\Web\Wallpaper\ThemeC\img30.jpg' }
    'dark' { 'C:\Windows\Web\Wallpaper\ThemeB\img24.jpg' }
    default { "$PfExtra\busy.jpg" }
  }
  if (-not (Test-Path $p)) {
    # A drawn picture: 400 rectangles, of strong colours for the busy one.
    $bm = New-Object Drawing.Bitmap 1600, 900; $gr = [Drawing.Graphics]::FromImage($bm); $rnd = New-Object Random 7
    $base = if ($wall -eq 'dark') { 20 } else { 200 }
    foreach ($k in 1..400) {
      $c = if ($wall -eq 'busy') { [Drawing.Color]::FromArgb($rnd.Next(256), $rnd.Next(256), $rnd.Next(256)) } else { $v = $base + $rnd.Next(50); [Drawing.Color]::FromArgb($v, $v, $v) }
      $br = New-Object Drawing.SolidBrush $c; $gr.FillRectangle($br, $rnd.Next(1600), $rnd.Next(900), 30 + $rnd.Next(170), 30 + $rnd.Next(200)); $br.Dispose()
    }
    $gr.Dispose(); $p = "$PfRun\wall-$wall.bmp"; $bm.Save($p, [Drawing.Imaging.ImageFormat]::Bmp); $bm.Dispose()
  }
  [G]::SystemParametersInfoW(0x14, 0, $p, 3) | Out-Null
}
function TcLook($look) {
  switch -Regex ($look) {
    '^fluent$' { Pf settings set customTheme null | Out-Null; Pf settings set themeStyle fluent | Out-Null }
    '^glass$' { Pf settings set customTheme null | Out-Null; Pf settings set themeStyle liquidGlass | Out-Null }
    '^file_' { Pf settings set customTheme ($look -replace '^file_', '') --string | Out-Null }
    default { Pf settings set customTheme "builtin:$look" --string | Out-Null }
  }
}
function TcTheme() { return "$((PfJson settings get).customTheme)" }
function TcNotLoaded() { return @(PfLogAll | Where-Object { $_ -match 'custom theme not loaded' }).Count }
# The list of theme files on the page: its rows (the first stands for no file), the chosen one,
# whether the line is open, the error under it, the card that is chosen.
function TcList() {
  return Js "(() => { const s = document.getElementById('customTheme'), e = document.getElementById('customThemeError'), c = document.querySelector('input[name=themeStyle]:checked'); return { rows: [...s.options].map(o => o.text).join('|'), value: s.value, off: s.disabled, open: document.getElementById('ownTheme').open, error: e.hidden ? '' : e.textContent, card: c ? c.value : '' }; })()"
}
function TcFolders() { return @((New-Object -ComObject Shell.Application).Windows()).Count }
$TcFiles = '季度报告.docx', '预算表 2026.xlsx', '照片 海边.png', '会议记录.txt', '清单 甲.txt', '清单 乙.txt'
function TcClean() {
  foreach ($n in $TcFiles) { Remove-Item -LiteralPath (Join-Path $PfDesk $n) -Force -ErrorAction SilentlyContinue }
  Remove-Item -LiteralPath (Join-Path $PfDesk '项目资料') -Recurse -Force -ErrorAction SilentlyContinue
}

function TcPage() {
  trap { PfTrap $_; continue }
  Case 'page: the ready-made themes are cards'
  Check 'a debug build (the page is reached over CDP)' $PfDebugBuild
  Check 'settings open over CDP' (PfSettings)
  $cards = Js "[...document.querySelectorAll('#desktopPreview .tile input')].map(i => i.value).join()"
  Check 'the cards are Fluent, Liquid Glass and the four themes' ($cards -eq 'fluent,liquidGlass,builtin:solid,builtin:frosted,builtin:warm,builtin:midnight') "cards=$cards"
  $names = Js "[...document.querySelectorAll('#desktopPreview .tile-ready .cap')].map(c => c.textContent).join()"
  Check 'the theme cards carry their names' ($names -eq '纯色,磨砂玻璃,暖色,夜蓝') "names=$names"
  $box = Js "(() => { const b = [...document.querySelectorAll('#desktopPreview .tile')].map(t => t.getBoundingClientRect()); return { rows: new Set(b.map(r => Math.round(r.top))).size, sizes: new Set(b.map(r => Math.round(r.width) + 'x' + Math.round(r.height))).size, first: Math.round(b[0].width) + 'x' + Math.round(b[0].height) }; })()"
  Check 'two rows of three, every card the size of the Fluent card' ($box.rows -eq 2 -and $box.sizes -eq 1) "rows=$($box.rows) sizes=$($box.sizes) first=$($box.first)"
  foreach ($name in 'solid', 'frosted', 'warm', 'midnight') {
    $bad = TcNotLoaded
    PageClick ('.tile:has(input[value="builtin:' + $name + '"])'); Start-Sleep -Milliseconds 1200
    $l = TcList
    $logged = PfWaitLog ('theme refreshed.* theme="?builtin:' + $name + '"? loaded=true') 5
    Check "one click on the card of $name applies it, and the log names the theme" ((TcTheme) -eq "builtin:$name" -and $l.card -eq "builtin:$name" -and -not $l.error -and (TcNotLoaded) -eq $bad -and [bool]$logged) "customTheme=$(TcTheme) card=$($l.card) error=$($l.error) not loaded=$((TcNotLoaded) - $bad) log=$(if ("$logged" -match '(theme refreshed.*)$') { $Matches[1] })"
  }
  $glass = Js "document.documentElement.classList.contains('liquid-glass')"
  PageClick ('.tile:has(input[value="builtin:frosted"])'); Start-Sleep -Milliseconds 1200
  Check '磨砂玻璃 stands on Liquid Glass, 夜蓝 on Fluent' ((Js "document.documentElement.classList.contains('liquid-glass')") -and -not $glass) ''
  Shot 'page-10-frosted-chosen'
  PageClick 'label.tile-fluent'; Start-Sleep -Milliseconds 1200
  $l = TcList
  Check 'the Fluent card goes back to the built-in style' ((TcTheme) -eq '' -and $l.card -eq 'fluent' -and -not $l.open) "customTheme=$(TcTheme) card=$($l.card) open=$($l.open)"

  Case 'page: a theme file of one''s own'
  $dir = "$PfApp\config\themes"
  $had = Test-Path $dir; $folders = TcFolders
  PageClick '#ownTheme summary'; Start-Sleep -Milliseconds 900
  $l = TcList
  Check 'the line opens the list; with no theme file it says so, and nothing else happens' ($l.open -and $l.off -and $l.rows -eq '还没有主题文件' -and (TcTheme) -eq '' -and -not $had -and -not (Test-Path $dir) -and (TcFolders) -eq $folders) "list=$($l | ConvertTo-Json -Compress) folder before=$had after=$(Test-Path $dir) windows=$(TcFolders)"
  PageClick '#openThemes'
  for ($i = 0; $i -lt 40 -and (TcFolders) -le $folders; $i++) { Start-Sleep -Milliseconds 250 }
  $opened = (TcFolders) - $folders
  CloseWindows
  [G]::SetForegroundWindow([G]::FindWindowW('PecoFence.Settings', [NullString]::Value)) | Out-Null; Start-Sleep -Milliseconds 800
  $files = @(Get-ChildItem $dir -Name -ErrorAction SilentlyContinue) -join '|'
  $l = TcList
  Check '打开主题文件夹 makes the folder with one theme file and opens it' ($opened -eq 1 -and $files -eq '我的主题.json') "windows opened=$opened files=$files"
  Check 'the file is listed and nothing is chosen for the user' ($l.rows -eq '选一个主题文件|我的主题' -and $l.value -eq '' -and -not $l.off -and (TcTheme) -eq '' -and $l.card -eq 'fluent') "list=$($l | ConvertTo-Json -Compress) customTheme=$(TcTheme)"
  $bad = TcNotLoaded
  Js "(() => { const s = document.getElementById('customTheme'); s.value = '我的主题'; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()" | Out-Null
  Start-Sleep -Milliseconds 1200
  $l = TcList
  $logged = PfWaitLog 'theme refreshed.* theme="?file"? loaded=true' 5
  Check 'choosing the file applies it, and no card is chosen (the log says a theme file, not its name)' ((TcTheme) -eq '我的主题' -and $l.value -eq '我的主题' -and $l.card -eq '' -and $l.open -and -not $l.error -and (TcNotLoaded) -eq $bad -and [bool]$logged) "customTheme=$(TcTheme) list=$($l | ConvertTo-Json -Compress) log=$(if ("$logged" -match '(theme refreshed.*)$') { $Matches[1] })"
  Shot 'page-20-own-file'

  Case 'page: the example files 0.5.1 wrote'
  # As 0.5.1 wrote them (one with Windows line ends), under their Chinese names.
  Copy-Item "$PfExtra\before-0.5.2\frosted-glass.json" "$dir\磨砂玻璃.json" -Force
  Copy-Item "$PfExtra\before-0.5.2\warm.json" "$dir\暖色.json" -Force
  Get-Content "$PfExtra\before-0.5.2\rounded.json" | Set-Content -LiteralPath "$dir\大圆角.json" -Encoding ASCII
  Start-Sleep -Seconds 2
  $l = TcList
  Check 'example files nobody changed are not listed beside the cards' ($l.rows -eq '选一个主题文件|我的主题') "rows=$($l.rows)"
  $bad = TcNotLoaded
  Pf settings set customTheme 暖色 --string | Out-Null; Start-Sleep -Milliseconds 1500
  $l = TcList
  Check 'an old example that is the chosen theme still loads, and is listed while it is' ($l.value -eq '暖色' -and $l.rows -eq '选一个主题文件|我的主题|暖色' -and $l.open -and $l.card -eq '' -and -not $l.error -and (TcNotLoaded) -eq $bad) "list=$($l | ConvertTo-Json -Compress) not loaded=$((TcNotLoaded) - $bad)"
  Set-Content -LiteralPath "$dir\大圆角.json" -Encoding ASCII -Value '{ "base": "fluent", "cornerRadius": 24 }'
  Start-Sleep -Seconds 2
  $l = TcList
  Check 'a changed copy is a theme of the user''s own' ($l.rows -eq '选一个主题文件|大圆角|我的主题|暖色') "rows=$($l.rows)"
  PageClick ('.tile:has(input[value="builtin:warm"])'); Start-Sleep -Milliseconds 1500
  $l = TcList
  Check 'a card takes the old example''s place, which leaves the list' ((TcTheme) -eq 'builtin:warm' -and $l.card -eq 'builtin:warm' -and $l.value -eq '' -and $l.rows -eq '选一个主题文件|大圆角|我的主题') "customTheme=$(TcTheme) list=$($l | ConvertTo-Json -Compress)"
  PageClick 'label.tile-fluent'; Start-Sleep -Milliseconds 800
  [G]::KeyDown(0x12); [G]::Press(0x73); [G]::KeyUp(0x12); Start-Sleep -Milliseconds 1200
}

function TcSolid() {
  trap { PfTrap $_; continue }
  Case 'solid: 纯色 covers a busy wallpaper'
  TcWall 'busy'
  foreach ($mode in 'light', 'dark') {
    Pf settings set theme $mode | Out-Null
    TcLook 'solid'
    # PecoFence looks at the wallpaper every 5 seconds.
    Start-Sleep -Seconds 8
    ParkMouse 1100 700; Start-Sleep -Milliseconds 700
    # The plate of 清单 under its two rows (the grain of the Fluent plate is a few levels).
    $r = Rect (FWin '清单')
    $b = Crop "solid-$mode-plate" ($r.L + 20) ($r.B - 24) (($r.R - $r.L) - 60) 16; $px = [Px]::Pixels($b); $b.Dispose()
    $lo = @(255, 255, 255); $hi = @(0, 0, 0)
    foreach ($c in $px) { foreach ($k in 0..2) { $v = ($c -shr (16 - 8 * $k)) -band 255; if ($v -lt $lo[$k]) { $lo[$k] = $v }; if ($v -gt $hi[$k]) { $hi[$k] = $v } } }
    $spread = (0..2 | ForEach-Object { $hi[$_] - $lo[$_] } | Measure-Object -Maximum).Maximum
    Check "纯色 in $mode mode: the plate under the rows is one colour" ($spread -le 16) "spread $spread of 255, from $($lo -join ',') to $($hi -join ','); fence at $($r.L),$($r.T) to $($r.R),$($r.B)"
    $b = Crop "solid-$mode" 20 40 610 410; $b.Dispose()
  }
}

Case 'setup'
CloseWindows
TcClean
GreyWallpaper
foreach ($n in $TcFiles) { DeskFile $n | Out-Null }
New-Item -ItemType Directory -Force (Join-Path $PfDesk '项目资料') | Out-Null
$env:PECOFENCE_WEBVIEW_ARGS = '--remote-debugging-port=9352'
PfStart -Lang 'zh-CN' -Script (DumpScript 500 25 3000)
Start-Sleep -Seconds 3
ClearPfNotices
ClearFences | Out-Null
Pf settings set featureTips false | Out-Null
Pf settings set theme light | Out-Null
Pf fence set inbox desktopLayout false | Out-Null
Pf fence move inbox --rect '1340,560,240,200' | Out-Null
Pf fence create --title 工作 --rect '40,60,320,200' | Out-Null
Pf fence create --title 资料 --rect '40,620,300,200' | Out-Null
Pf fence merge 资料 --into 工作 | Out-Null
Pf item move (Join-Path $PfDesk $TcFiles[0]) (Join-Path $PfDesk $TcFiles[1]) (Join-Path $PfDesk $TcFiles[2]) (Join-Path $PfDesk '项目资料') --to 工作 | Out-Null
Pf fence create --title 清单 --rect '40,280,320,150' | Out-Null
Pf item move (Join-Path $PfDesk $TcFiles[4]) (Join-Path $PfDesk $TcFiles[5]) --to 清单 | Out-Null
Pf fence set 清单 layout details | Out-Null
$nl = [string][char]10
Pf fence create --tool note --title 便签 --text "https://example.com 文档$($nl)[x] 续费域名$($nl)[ ] 给安娜打电话$($nl)今天要做的事" --rect '380,60,230,200' | Out-Null
Pf fence create --title 收起 --rect '380,280,230,150' | Out-Null
Pf item move (Join-Path $PfDesk $TcFiles[3]) --to 收起 | Out-Null
Pf fence roll 收起 | Out-Null
Start-Sleep -Seconds 2
# The first tab shown.
$d = DumpOf '工作'
$i = [array]::IndexOf(@($d.tabs), '工作')
if ($i -ge 0) { [G]::Click([int]($d.l + $d.ox + ($d.rects[$i][0] + $d.rects[$i][1] / 2)), [int]($d.t + $d.oy + 18)); Start-Sleep -Milliseconds 700 }
Check 'the scene is there' (@(PfJson fence list | Where-Object { $_ -and $_.id }).Count -ge 4) "fences=$(@(PfJson fence list | Where-Object { $_ -and $_.id }).Count)"

if ($Part -match 'page') { TcPage }
if ($Part -match 'solid') { TcSolid }

if ($Part -match 'strip') {
  Case 'strip'
  if ($PfExtra) { New-Item -ItemType Directory -Force "$PfApp\config\themes" | Out-Null; Get-ChildItem "$PfExtra\*.json" -ErrorAction SilentlyContinue | ForEach-Object { Copy-Item $_.FullName "$PfApp\config\themes\$($_.Name)" -Force } }
  foreach ($wall in ($Walls -split ',')) {
    TcWall $wall
    foreach ($mode in 'light', 'dark') {
      Pf settings set theme $mode | Out-Null
      Start-Sleep -Seconds 8
      foreach ($look in ($Looks -split ',')) {
        TcLook $look
        Start-Sleep -Milliseconds 2500
        # One icon selected, the pointer off the fences.
        $p = CellPt '工作' 1
        if ($p) { [G]::Click($p[0], $p[1]) }
        ParkMouse 1100 700; Start-Sleep -Milliseconds 700
        $b = Crop "$look-$mode-$wall" 20 40 610 410; $b.Dispose()
      }
    }
  }
}

if ($Part -match 'shots') {
  Case 'shots'
  TcWall 'light'
  Pf settings set theme light | Out-Null
  TcLook 'fluent'
  Start-Sleep -Seconds 8
  Pf settings open-ui | Out-Null
  $h = WaitWin 'PecoFence.Settings' 30
  Start-Sleep -Seconds 6
  $w = Rect $h
  ParkMouse 1500 860; Start-Sleep -Milliseconds 500
  $b = Crop 'settings-1-open' $w.L $w.T ($w.R - $w.L) ($w.B - $w.T); $b.Dispose()
  # The third card of the first row: 自定义 up to 0.5.1, 纯色 now.
  [G]::Click($w.L + 787, $w.T + 383); Start-Sleep -Seconds 3
  ParkMouse 1500 860; Start-Sleep -Milliseconds 500
  $b = Crop 'settings-2-third-card' $w.L $w.T ($w.R - $w.L) ($w.B - $w.T); $b.Dispose()
  Shot 'settings-2-desktop'
  Check 'the settings window opened' ($h -ne [IntPtr]::Zero) "customTheme=$(TcTheme)"
  [G]::KeyDown(0x12); [G]::Press(0x73); [G]::KeyUp(0x12); Start-Sleep -Milliseconds 1200
}

Case 'cleanup'
CloseWindows
Pf settings set customTheme null | Out-Null
if (PfAlive) { PfQuit }
TcClean
GreyWallpaper
