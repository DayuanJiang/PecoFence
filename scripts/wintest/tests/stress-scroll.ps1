# Stress round 2026-11-27, perf-09: a frame of a wheel scroll in a large fence costs what the rows that
# came into view cost, where it drew every icon and name in view again.
#   --var Part=T  the time of a scroll frame, from the app's log (content draw ... ms= part=)
#                 --var N=500 (files) --var Style=fluent|liquidGlass --var Labels=2|0 --var Size=1280x760
#                 --var UiScale=1.5 on a box at 150 % (the fence is 1.5 times as large in px)
#                 --var View=list|details measures those views (they draw every row each frame: no check)
#   --var Part=P  the picture after a scroll is the one a full draw gives, pixel for pixel
#                 (--var Theme=dark for the dark colours; shots\P-rest-*.png are the pictures at rest)
#   --var Part=F  launch-15: a whole draw of the icons in view (the fence's height changes by 2 px)
#                 copies the names from their pictures
#   --var Part=M  launch-15: the memory the pictures of the names take (private bytes), with
#                 --var N=500 or 2000, after every name was in view once, and that none is held
#                 at rest (the log's page counts); writes shots\memory.tsv
#   --var Part=R  launch-14: a scroll frame of the details view over Liquid Glass, where every text
#                 reads the wallpaper under it to pick its ink (--var View=details|list)
#                 --var Wall=photo keeps the box's picture (the time is checked there); without it
#                 the wallpaper is grey bands from dark to bright and back, so rows of every
#                 brightness are in view; shots\R-rest-*.png are the pictures at rest
#   --var Part=G  launch-15: while icons glide to other places (a file of the folder leaves and comes
#                 back) their names are drawn as text: no page of name pictures is made
#                 --var N=150 (the box keeps the glide for up to 200 icons); writes shots\glide.tsv
#                 --var View=list|details --var Wall=dark: the rows of those views, in white
#   --var Part=B  the scrollbar that widens under the pointer and narrows again draws its strip, not
#                 every icon, and the picture is the one a whole draw gives
#   --var Part=E  a wheel notch at the end of the content, where nothing can move, draws nothing
#   --var Part=D  review R3: the wheel under an icon held over the fence (the fence shows the drop
#                 highlight with its border): every frame is drawn in full
#   --var Part=U  review R4: the full name of a selected icon (six lines under a 32 px icon with one
#                 name line) stays whole when a scroll brings in the rows under it
# Part T writes shots\scroll.tsv (one line per run) for the before / after numbers.
if (-not $Part) { $Part = 'T' }
if (-not $N) { $N = 500 }
if (-not $Style) { $Style = 'fluent' }
if (-not $Labels) { $Labels = 2 }
if (-not $Size) { $Size = '1280x760' }
$S = if ($UiScale) { [double]$UiScale } else { 1.0 }
$animWas = [Anim]::Get(); [Anim]::Set($true)
CloseWindows
$wallWas = (Get-ItemProperty 'HKCU:\Control Panel\Desktop').WallPaper
if ($Part -eq 'R') { $Style = 'liquidGlass'; if (-not $View) { $View = 'details' } }
if ($Part -eq 'R' -and $Wall -ne 'photo') {
  $sw = [G]::GetSystemMetrics(0); $sh = [G]::GetSystemMetrics(1)
  $bmp = New-Object Drawing.Bitmap $sw, $sh; $gr = [Drawing.Graphics]::FromImage($bmp)
  for ($y = 0; $y -lt $sh; $y++) {
    $t = $y % 640; $v = if ($t -lt 320) { [int](255 * $t / 320) } else { [int](255 * (640 - $t) / 320) }
    $br = New-Object Drawing.SolidBrush ([Drawing.Color]::FromArgb($v, $v, $v)); $gr.FillRectangle($br, 0, $y, $sw, 1); $br.Dispose()
  }
  $gr.Dispose(); $bmp.Save("$PfRun\wall-bands.bmp", [Drawing.Imaging.ImageFormat]::Bmp); $bmp.Dispose()
  [G]::SystemParametersInfoW(0x14, 0, "$PfRun\wall-bands.bmp", 3) | Out-Null; Start-Sleep -Seconds 2
}
# --var Wall=dark: white names with shadows in the list and details views too.
if ($Wall -eq 'dark') { [G]::SystemParametersInfoW(0x14, 0, 'C:\Windows\Web\Wallpaper\Windows\img19.jpg', 3) | Out-Null; Start-Sleep -Seconds 2 }
# Files with Chinese names of mixed length.
$words = '季度预算', '客户往来', '合同', '最终版', '会议纪要', '图', '项目计划书', '发票', '报价单修订稿', '照片', '说明', '备份', '设计稿', '第三季度销售数据汇总', '清单'
$dir = 'C:\pf\run\many'; New-Item -ItemType Directory -Force $dir | Out-Null
# Part U: a name of six lines when it unfolds, in the third row of 32 px icons (20 in a row).
$long = '0050 季度预算客户往来合同最终版会议纪要项目计划书发票报价单修订稿照片说明备份设计稿第三季度销售数据汇总清单存档'
if ($Part -eq 'U') { [IO.File]::WriteAllText("$dir\$long.txt", 'x') }
if ($Part -eq 'D') { [IO.File]::WriteAllText("$PfDesk\st-held.txt", 'x') }
for ($i = 1; $i -le [int]$N; $i++) {
  $name = $words[$i % 15] + $(if ($i % 3 -eq 0) { $words[($i * 7) % 15] } else { '' }) + $(if ($i % 5 -eq 0) { ' ' + $words[($i * 11) % 15] } else { '' })
  $file = "$dir\{0:D4} $name.txt" -f $i
  # one date for every run: the pictures of two builds can be compared
  [IO.File]::WriteAllText($file, 'x'); [IO.File]::SetLastWriteTime($file, [datetime]'2026-11-02 09:30')
}
$sz = $Size -split 'x'; $w = [int]([int]$sz[0] * $S); $h = [int]([int]$sz[1] * $S)
$w = [math]::Min($w, 1560); $h = [math]::Min($h, 800)
PfStart -Lang 'zh-CN' -LogLevel 'pecofence=debug,pecofence::render_timing=trace'
Start-Sleep -Seconds 3; CloseNotice | Out-Null; ClearFences
Pf settings set themeStyle $Style | Out-Null; Start-Sleep -Seconds 2
if ($Theme) { Pf settings set theme $Theme | Out-Null; Start-Sleep -Seconds 2 }
Pf fence create --portal $dir --title Many --rect "20,30,$w,$h" | Out-Null; Start-Sleep -Seconds 4
if ("$Labels" -eq '0') { Pf fence set Many labelLines 0 | Out-Null; Start-Sleep -Seconds 2 }
if ($View) { Pf fence set Many layout $View | Out-Null; Start-Sleep -Seconds 2 }
$wr = (FenceGet Many).windowRect
# The pointer leaves the fence for the top edge of the screen above it: where the kit parks it,
# the taskbar showed a button's tip over the fence's lower edge at 150 %.
function Away() { [G]::MoveTo($wr.x + [int]($wr.w / 2), 3); Start-Sleep -Milliseconds 80 }
function LogLines() { $p = PfLogPath; $fs = [IO.File]::Open($p, 'Open', 'Read', 'ReadWrite'); $sr = New-Object IO.StreamReader($fs, [Text.Encoding]::UTF8); $t = $sr.ReadToEnd(); $sr.Close(); return @($t -split "[\r\n]+") }
function Num($line, $key) { if ($line -match "\b$key=([0-9.]+)") { return [double]$Matches[1] }; return $null }
function Mean($a) { $a = @($a); if (-not $a.Count) { return 0 }; return [math]::Round((($a | Measure-Object -Sum).Sum / $a.Count), 2) }

if ($Part -eq 'T') {
  Case "T scroll frames, $N files, $Style, $($w)x$($h), labels $Labels"
  # once down and up, so that every icon and name is there
  [G]::MoveTo($wr.x + [int]($wr.w / 2), $wr.y + [int]($wr.h / 2)); Start-Sleep -Milliseconds 300
  for ($k = 0; $k -lt 12; $k++) { [CW]::Wheel(-3); Start-Sleep -Milliseconds 60 }; Start-Sleep -Milliseconds 1500
  for ($k = 0; $k -lt 12; $k++) { [CW]::Wheel(3); Start-Sleep -Milliseconds 60 }; Start-Sleep -Milliseconds 1500
  # Over the scrollbar's strip, where the wheel scrolls and no icon is under the pointer: an icon
  # that a notch brings under the pointer takes the hover with the glide's first frame
  # (motion-01), and the ten frames of that fade are drawn in full.
  [G]::MoveTo($wr.x + $wr.w - [int](5 * $S), $wr.y + [int]($wr.h / 2)); Start-Sleep -Milliseconds 1500
  $from = (LogLines).Count
  for ($k = 0; $k -lt 40; $k++) { [CW]::Wheel(-1); Start-Sleep -Milliseconds 60 }
  Start-Sleep -Milliseconds 700
  $lines = @(LogLines | Select-Object -Skip $from)
  $draws = @($lines | Where-Object { $_ -match 'content draw' -and $_ -match "items=$N\b" })
  $moved = @($draws | Where-Object { $_ -match 'part="?scrolled' })
  $all = @($draws | Where-Object { $_ -notmatch 'part="?scrolled' })
  $ms = @($draws | ForEach-Object { Num $_ 'ms' })
  $surf = @($lines | Where-Object { $_ -match 'surface draw' })
  $worst = ($ms | Measure-Object -Maximum).Maximum
  $over = @($ms | Where-Object { $_ -gt 6.9 }).Count
  $row = "$Style" + [char]9 + $N + [char]9 + "$($w)x$($h)" + [char]9 + $Labels + [char]9 + $draws.Count + [char]9 + (Mean $ms) + [char]9 + $worst + [char]9 + $over + [char]9 + $moved.Count + [char]9 + (Mean @($moved | ForEach-Object { Num $_ 'ms' })) + [char]9 + (Mean @($all | ForEach-Object { Num $_ 'ms' })) + [char]9 + (Mean @($draws | ForEach-Object { Num $_ 'drawn' })) + [char]9 + (Mean @($draws | ForEach-Object { Num $_ 'labels_ms' })) + [char]9 + (Mean @($surf | ForEach-Object { Num $_ 'begin_us' })) + [char]9 + (Mean @($surf | ForEach-Object { Num $_ 'calls_us' })) + [char]9 + (Mean @($surf | ForEach-Object { Num $_ 'end_us' })) + [char]9 + (Mean @($moved | ForEach-Object { Num $_ 'move_ms' }))
  if (-not (Test-Path "$PfShots\scroll.tsv")) { Add-Content "$PfShots\scroll.tsv" ("style" + [char]9 + "files" + [char]9 + "fence px" + [char]9 + "name lines" + [char]9 + "content draws" + [char]9 + "mean ms" + [char]9 + "worst ms" + [char]9 + "over 6.9 ms" + [char]9 + "draws that moved the picture" + [char]9 + "their mean ms" + [char]9 + "mean ms of the full draws" + [char]9 + "icons drawn per draw" + [char]9 + "of it names and icon requests ms" + [char]9 + "BeginDraw us" + [char]9 + "drawing calls us" + [char]9 + "EndDraw us" + [char]9 + "moving the picture ms") -Encoding UTF8 }
  Add-Content "$PfShots\scroll.tsv" $row -Encoding UTF8
  Check 'T the wheel scrolled the fence' ($draws.Count -ge 40) "$($draws.Count) content draws"
  # On the box (software rendering, 31 ms a frame): 2.4 ms before with Fluent, 5.3 ms with Liquid Glass.
  # Fluent: 1.8 ms (1.3 until 2026-12-09). Test boxes differ by a fifth and more with the same build (0.93 to
  # 0.96 ms on one standing box, 1.08 to 1.12 on another, 1.43 on a slow fleet box of the third whole-suite
  # round, with three builds alike); 1.8 still catches a doubling and stays far under one frame at 144 Hz (6.9 ms).
  $limit = if ($Style -eq 'fluent') { 1.8 } else { 3.2 }
  if (-not $View) { Check 'T at least 80 % of the scroll frames moved the picture they had' ($draws.Count -gt 0 -and $moved.Count -ge 0.8 * $draws.Count) "$($moved.Count) of $($draws.Count)" }
  if (-not $View -and -not $UiScale) { Check "T a scroll frame takes under $limit ms on average" ((Mean $ms) -lt $limit) "mean $(Mean $ms) ms, worst $worst ms, $over over 6.9 ms; moved the picture: $(Mean @($moved | ForEach-Object { Num $_ 'ms' })) ms, full draws: $(Mean @($all | ForEach-Object { Num $_ 'ms' })) ms" }
}

if ($Part -eq 'G') {
  Case "G names while icons glide to other places, $N files, $Style"
  function Draws($from) { return @(LogLines | Select-Object -Skip $from | Where-Object { $_ -match 'content draw' -and $_ -match "items=($N|$([int]$N - 1))\b" }) }
  function Pages($from) { return @(LogLines | Select-Object -Skip $from | Where-Object { $_ -match 'name pictures: (new page|the page drawn from longest ago made way)' }).Count }
  # whole draws, so that the names in view have their pictures, as after any use of the fence
  for ($k = 0; $k -lt 12; $k++) { Pf fence resize Many --h ($wr.h - 2 * (($k + 1) % 2)) | Out-Null; Start-Sleep -Milliseconds 150 }
  Away; Start-Sleep -Milliseconds 800
  $first = @(Get-ChildItem $dir -Filter '0001*.txt')[0].FullName
  $rows = @()
  foreach ($way in 'leaves', 'comes') {
    $from = (LogLines).Count
    if ($way -eq 'leaves') { Move-Item -LiteralPath $first 'C:\pf\run\st-glide.txt' } else { Move-Item -LiteralPath 'C:\pf\run\st-glide.txt' $first }
    Start-Sleep -Milliseconds 1800
    $draws = Draws $from; $ms = @($draws | ForEach-Object { Num $_ 'ms' })
    $made = 0; foreach ($l in (LogLines | Select-Object -Skip $from | Where-Object { $_ -match 'shadow masks made' })) { $made += Num $l 'new' }
    $rows += [pscustomobject]@{ way = $way; draws = $draws.Count; ms = (Mean $ms); worst = ($ms | Measure-Object -Maximum).Maximum; pages = (Pages $from); made = $made }
  }
  if (-not (Test-Path "$PfShots\glide.tsv")) { Add-Content "$PfShots\glide.tsv" ("style" + [char]9 + "files" + [char]9 + "a file" + [char]9 + "content draws" + [char]9 + "mean ms" + [char]9 + "worst ms" + [char]9 + "pages of name pictures made or given up") -Encoding UTF8 }
  foreach ($r in $rows) { Add-Content "$PfShots\glide.tsv" ("$Style" + [char]9 + $N + [char]9 + $r.way + [char]9 + $r.draws + [char]9 + $r.ms + [char]9 + $r.worst + [char]9 + $r.pages) -Encoding UTF8 }
  $said = ($rows | ForEach-Object { "a file $($_.way): $($_.draws) draws, $($_.ms) ms each, worst $($_.worst) ms, $($_.pages) pages, $($_.made) shadows made" }) -join '; '
  # (0.5.7 before its release: all 128 in view at the first frame, 45 to 131 ms on a box.)
  Check 'G the names keep their shadows while the icons glide' ($rows[0].made -le 32 -and $rows[1].made -le 32) $said
  # A jump is 1 or 2 draws. 9 to 13 in 30 runs on fleet boxes, with 0.5.6 as with 0.5.7.
  Check 'G the icons glided when the first file left and when it came back' ($rows[0].draws -ge 6 -and $rows[1].draws -ge 6) $said
  Check 'G no page of name pictures is made or given up while the icons glide' (($rows[0].pages + $rows[1].pages) -eq 0) $said
}

if ($Part -eq 'B') {
  Case 'B the scrollbar alone'
  $cx = 4; $cy = 40; $cw = $wr.w - 8; $ch = $wr.h - 48
  function Whole() { Pf fence resize Many --h ($wr.h - 2) | Out-Null; Start-Sleep -Milliseconds 300; Pf fence resize Many --h $wr.h | Out-Null; Start-Sleep -Milliseconds 700 }
  [G]::Click($wr.x + 60, $wr.y + 90); Start-Sleep -Milliseconds 400; [G]::Press(0x22); Start-Sleep -Milliseconds 1200
  Away; Start-Sleep -Milliseconds 2500; Whole
  $worst = 0; $all = 0; $cells = 0
  foreach ($where in 'on', 'off') {
    $from = (LogLines).Count
    if ($where -eq 'on') { [G]::MoveTo($wr.x + $wr.w - [int](5 * $S), $wr.y + [int]($wr.h / 2)) } else { Away }
    Start-Sleep -Milliseconds 1800
    $a = [Px]::Grab($wr.x + $cx, $wr.y + $cy, $cw, $ch)
    $draws = @(LogLines | Select-Object -Skip $from | Where-Object { $_ -match 'content draw' -and $_ -match "items=$N\b" })
    $all += @($draws | Where-Object { $_ -match 'part="?all' }).Count
    $cells += @($draws | Where-Object { $_ -match 'part="?cells' }).Count
    Whole
    $b = [Px]::Grab($wr.x + $cx, $wr.y + $cy, $cw, $ch)
    $d = [Px]::Diff($a, $b, 0, $cw - 1, 0, $ch - 1)
    if ($d -gt $worst) { $worst = $d; $a.Save("$PfShots\B-parts-$where.png"); $b.Save("$PfShots\B-whole-$where.png") }
  }
  Check 'B the bar widened and narrowed in draws of its strip (a whole draw per frame before)' ($cells -ge 8 -and $all -eq 0) "$cells draws of parts, $all whole draws"
  Check 'B the picture with the wide bar and after it narrowed equals a whole draw' ($worst -lt 0.001) "largest mean difference of the pixels: $worst"
}

if ($Part -eq 'E') {
  Case 'E the wheel at the end of the content'
  [G]::Click($wr.x + 60, $wr.y + 90); Start-Sleep -Milliseconds 400
  [G]::Press(0x23); Start-Sleep -Milliseconds 1500
  # over the scrollbar's strip: no icon under the pointer takes the hover
  [G]::MoveTo($wr.x + $wr.w - [int](5 * $S), $wr.y + [int]($wr.h / 2)); Start-Sleep -Milliseconds 2500
  $from = (LogLines).Count
  for ($k = 0; $k -lt 10; $k++) { [CW]::Wheel(-1); Start-Sleep -Milliseconds 120 }
  Start-Sleep -Milliseconds 800
  $draws = @(LogLines | Select-Object -Skip $from | Where-Object { $_ -match 'content draw' -and $_ -match "items=$N\b" })
  $whole = @($draws | Where-Object { $_ -match 'part="?all' })
  Check 'E ten notches down at the last row draw the icons not once (a whole draw per notch before)' ($whole.Count -eq 0) "$($whole.Count) whole draws, $($draws.Count) content draws in all"
  # and the wheel still scrolls back
  $from = (LogLines).Count
  for ($k = 0; $k -lt 3; $k++) { [CW]::Wheel(1); Start-Sleep -Milliseconds 120 }
  Start-Sleep -Milliseconds 800
  $up = @(LogLines | Select-Object -Skip $from | Where-Object { $_ -match 'content draw' -and $_ -match 'part="?scrolled' })
  Check 'E three notches up scroll the fence' ($up.Count -ge 5) "$($up.Count) frames moved the picture"
}

if ($Part -eq 'D') {
  Case 'D the wheel under an icon held over the fence'
  Pf fence create --title Src --rect "$($wr.x + $wr.w + 30),300,200,170" | Out-Null; Start-Sleep -Milliseconds 800
  Pf item move --glob 'st-held*' --to Src | Out-Null; Start-Sleep -Milliseconds 1200
  # once down and up, so that every icon and name is there
  [G]::MoveTo($wr.x + [int]($wr.w / 2), $wr.y + [int]($wr.h / 2)); Start-Sleep -Milliseconds 300
  for ($k = 0; $k -lt 6; $k++) { [CW]::Wheel(-3); Start-Sleep -Milliseconds 60 }; Start-Sleep -Milliseconds 1500
  for ($k = 0; $k -lt 6; $k++) { [CW]::Wheel(3); Start-Sleep -Milliseconds 60 }; Start-Sleep -Milliseconds 2000
  $s = CellPt 'Src' 0
  $hx = $wr.x + [int]($wr.w / 2) + 40; $hy = $wr.y + [int]($wr.h / 2) + 48
  [G]::MoveTo($s[0], $s[1]); Start-Sleep -Milliseconds 300; MDown; Start-Sleep -Milliseconds 250
  Glide $s[0] $s[1] $hx $hy 16 30; Start-Sleep -Milliseconds 1500
  $from = (LogLines).Count
  for ($k = 0; $k -lt 12; $k++) { [CW]::Wheel(-1); Start-Sleep -Milliseconds 60 }
  Start-Sleep -Milliseconds 900
  $held = [Px]::Grab($wr.x, $wr.y, $wr.w, $wr.h); $held.Save("$PfShots\D-held.png")
  $lines = @(LogLines | Select-Object -Skip $from)
  [G]::Press(0x1B); Start-Sleep -Milliseconds 300; MUp; Start-Sleep -Milliseconds 800
  $draws = @($lines | Where-Object { $_ -match 'content draw' -and $_ -match "items=$N\b" })
  $moved = @($draws | Where-Object { $_ -match 'part="?scrolled' })
  Check 'D the wheel scrolled the fence under the held icon' ($draws.Count -ge 10) "$($draws.Count) content draws"
  Check 'D no frame moved the picture it had: the highlight''s border and the insertion line stand still while the icons move' ($draws.Count -ge 10 -and $moved.Count -eq 0) "$($moved.Count) of $($draws.Count) frames moved the picture"
  Pf item move --glob 'st-held*' --to desktop 2>$null | Out-Null
  Remove-Item "$PfDesk\st-held.txt" -Force -ErrorAction SilentlyContinue
}

if ($Part -eq 'U') {
  Case 'U the full name of the selected icon under a scroll'
  Pf fence set Many iconSize 32 | Out-Null; Pf fence set Many labelLines 1 | Out-Null; Start-Sleep -Seconds 2
  $names = @(@(PfJson item list --fence Many) | Where-Object { $_ -and $_.id } | ForEach-Object { $_.fileName })
  $at = 0; for ($k = 0; $k -lt $names.Count; $k++) { if ($names[$k] -like '0050 季度预算客户*') { $at = $k } }
  $worstD = 0; $worstH = 0; $tried = 0; $parts = 0
  # The name stands in the third row and ends 142 px under its cell's top, 14 px past twice the
  # cell's height. In a fence whose view is 264 to 278 px tall those last lines lie on the strip
  # a wheel notch brings in while twice the cell's height ends above it: heights 2 px apart.
  for ($fh = 290; $fh -le 330; $fh += 2) {
    Pf fence resize Many --h $fh | Out-Null; Start-Sleep -Milliseconds 700
    $wr = (FenceGet Many).windowRect
    $f = FenceGet Many; $cols = [int]$f.fit.columns; $pitch = $wr.w / $cols
    $ix = [int]($wr.x + ($at % $cols) * $pitch + $pitch / 2); $iy = $wr.y + 36 + 8 + [int]([math]::Floor($at / $cols)) * 64 + 16
    [G]::Click($ix, $iy); Start-Sleep -Milliseconds 300
    # over the scrollbar's strip: no icon takes the hover, and the wheel scrolls
    [G]::MoveTo($wr.x + $wr.w - 5, $wr.y + [int]($wr.h / 2)); Start-Sleep -Milliseconds 1500
    $from = (LogLines).Count
    [CW]::Wheel(-1); Start-Sleep -Milliseconds 900
    $a = [Px]::Grab($wr.x + 4, $wr.y + 40, $wr.w - 40, $wr.h - 48)
    $parts += @(LogLines | Select-Object -Skip $from | Where-Object { $_ -match 'content draw' -and $_ -match 'part="?scrolled' }).Count
    # a full draw of the same: the pointer comes onto an icon far from the name and goes back
    [G]::MoveTo($wr.x + 40, $wr.y + $wr.h - 30); Start-Sleep -Milliseconds 500
    [G]::MoveTo($wr.x + $wr.w - 5, $wr.y + [int]($wr.h / 2)); Start-Sleep -Milliseconds 900
    $b = [Px]::Grab($wr.x + 4, $wr.y + 40, $wr.w - 40, $wr.h - 48)
    $d = [Px]::Diff($a, $b, 0, $wr.w - 41, 0, $wr.h - 49)
    $tried++
    if ($d -gt $worstD) { $worstD = $d; $worstH = $fh; $a.Save("$PfShots\U-scrolled.png"); $b.Save("$PfShots\U-full.png") }
    [CW]::Wheel(1); Start-Sleep -Milliseconds 700
  }
  Check 'U frames of the scrolls moved the picture' ($parts -ge 21) "$parts frames at $tried fence heights"
  Check 'U at every fence height the picture after the scroll equals a full draw: the name keeps its last lines' ($worstD -lt 0.001) "largest mean difference of the pixels $worstD at a fence height of $worstH (of $tried)"
}

if ($Part -eq 'P') {
  Case 'P the picture after a scroll'
  # the keyboard scrolls with the pointer outside the fence: no hover, so the last frame of the
  # glide is one that moved the picture
  $x0 = $wr.x + 60; $y0 = $wr.y + 90
  $cx = 4; $cy = 40; $cw = $wr.w - 8 - [int](24 * $S); $ch = $wr.h - 48
  $diffs = @()
  foreach ($keys in @(@(0x22), @(0x22, 0x22), @(0x21), @(0x28, 0x28, 0x28), @(0x23), @(0x26))) {
    [G]::Click($x0, $y0); Start-Sleep -Milliseconds 600; Away; Start-Sleep -Milliseconds 2600
    $from = (LogLines).Count
    foreach ($k in $keys) { [G]::Press($k); Start-Sleep -Milliseconds 120 }
    Start-Sleep -Milliseconds 1300
    $a = [Px]::Grab($wr.x + $cx, $wr.y + $cy, $cw, $ch)
    $last = @(LogLines | Select-Object -Skip $from | Where-Object { $_ -match 'content draw' }) | Select-Object -Last 1
    # a full draw of the same: the pointer comes onto an icon and goes again
    [G]::MoveTo($wr.x + [int]($wr.w / 2), $wr.y + [int]($wr.h / 2)); Start-Sleep -Milliseconds 500; Away; Start-Sleep -Milliseconds 700
    $b = [Px]::Grab($wr.x + $cx, $wr.y + $cy, $cw, $ch)
    $b.Save("$PfShots\P-rest-$($diffs.Count + 1).png")
    $d = [Px]::Diff($a, $b, 0, $cw - 1, 0, $ch - 1)
    $diffs += $d
    $how = if ($last -match 'part="?(\w+)') { $Matches[1] } else { 'no part in the log' }
    $movedFrames = @(LogLines | Select-Object -Skip $from | Where-Object { $_ -match 'content draw' -and $_ -match 'part="?scrolled' }).Count
    # 0 at 100 %. At 150 % a few dozen pixels of the icon with the keyboard's ring differ by up to
    # 9 of 255 levels (mean 0.00006): its edges are smoothed a rounding step apart. A row drawn in
    # the wrong place gave 0.04.
    if ($d -ne 0) { $a.Save("$PfShots\P-scrolled-$($keys.Count)-$($keys[0]).png"); $b.Save("$PfShots\P-full-$($keys.Count)-$($keys[0]).png") }
    # Page keys and End scroll by a glide; an arrow key only when the next row is out of view.
    # The last frame is a full one when the icon with the keyboard's ring came in with it.
    $glides = $keys[0] -in 0x21, 0x22, 0x23
    Check "P keys $($keys -join ',') : the picture after the scroll equals a full draw$(if ($glides) { ', and frames of the glide moved the picture' })" ($d -lt 0.001 -and ($movedFrames -ge 3 -or -not $glides)) "frames that moved the picture: $movedFrames; last draw: $how; mean difference of the pixels: $d"
  }
}
if ($Part -eq 'F') {
  Case "F whole draws of the icons in view, $N files, $Style, $($w)x$($h)"
  # once down and up, so that every icon and name in view was drawn before
  [G]::MoveTo($wr.x + [int]($wr.w / 2), $wr.y + [int]($wr.h / 2)); Start-Sleep -Milliseconds 300
  for ($k = 0; $k -lt 6; $k++) { [CW]::Wheel(-3); Start-Sleep -Milliseconds 60 }; Start-Sleep -Milliseconds 1500
  for ($k = 0; $k -lt 6; $k++) { [CW]::Wheel(3); Start-Sleep -Milliseconds 60 }; Start-Sleep -Milliseconds 2000
  Away; Start-Sleep -Milliseconds 1200
  # A fence 2 px lower and back: the icons keep their places and the whole surface is drawn (a
  # pointer over the icons draws only the cells that changed since marquee-08).
  $from = (LogLines).Count
  for ($k = 0; $k -lt 40; $k++) { Pf fence resize Many --h ($wr.h - 2 * (($k + 1) % 2)) | Out-Null; Start-Sleep -Milliseconds 150 }
  Start-Sleep -Milliseconds 900
  $draws = @(LogLines | Select-Object -Skip $from | Where-Object { $_ -match 'content draw' -and $_ -match "items=$N\b" -and $_ -match 'part="?all' })
  $ms = @($draws | ForEach-Object { Num $_ 'ms' })
  $worst = ($ms | Measure-Object -Maximum).Maximum
  $over = @($ms | Where-Object { $_ -gt 6.9 }).Count
  if (-not (Test-Path "$PfShots\full.tsv")) { Add-Content "$PfShots\full.tsv" ("style" + [char]9 + "files" + [char]9 + "fence px" + [char]9 + "whole draws" + [char]9 + "mean ms" + [char]9 + "worst ms" + [char]9 + "over 6.9 ms" + [char]9 + "icons drawn per draw") -Encoding UTF8 }
  Add-Content "$PfShots\full.tsv" ("$Style" + [char]9 + $N + [char]9 + "$($w)x$($h)" + [char]9 + $draws.Count + [char]9 + (Mean $ms) + [char]9 + $worst + [char]9 + $over + [char]9 + (Mean @($draws | ForEach-Object { Num $_ 'drawn' }))) -Encoding UTF8
  Check 'F forty changes of the fence''s height drew the whole content at least 30 times' ($draws.Count -ge 30) "$($draws.Count) whole draws"
  # On the box (software rendering), 128 icons: 3.7 ms before with Liquid Glass, 1.2 ms with
  # Fluent; 0.7 ms with the pictures.
  $limit = if ($Style -eq 'fluent') { 1.0 } else { 1.6 }
  if (-not $UiScale) { Check "F a whole draw of the icons in view takes under $limit ms on average" ((Mean $ms) -lt $limit) "mean $(Mean $ms) ms, worst $worst ms, $over over 6.9 ms" }
}

if ($Part -eq 'M') {
  Case "M memory, $N files, $Style, $($w)x$($h)"
  function Priv() { $p = Get-Process pecofence | Where-Object { $_.Path -like "$PfApp\*" } | Select-Object -First 1; $p.Refresh(); return [math]::Round($p.PrivateMemorySize64 / 1MB, 1) }
  Start-Sleep -Seconds 6; $m0 = Priv
  # every name comes into view once: End by page, then Home
  [G]::Click($wr.x + 60, $wr.y + 90); Start-Sleep -Milliseconds 400
  $pages = [int][math]::Ceiling([int]$N / 60) + 2
  $peak = 0
  for ($k = 0; $k -lt $pages; $k++) { [G]::Press(0x22); Start-Sleep -Milliseconds 330; $now = Priv; if ($now -gt $peak) { $peak = $now } }
  Start-Sleep -Milliseconds 800; $m1 = Priv
  [G]::Press(0x24); Start-Sleep -Milliseconds 1200
  for ($k = 0; $k -lt 40; $k++) { [G]::MoveTo($wr.x + [int]((50 + 28 * $k) * $S), $wr.y + [int](186 * $S)); Start-Sleep -Milliseconds 50 }
  Away; Start-Sleep -Seconds 2; $m2 = Priv
  Start-Sleep -Seconds 50; $m3 = Priv
  $log = LogLines
  $made = @($log | Where-Object { $_ -match 'name pictures: new page' })
  $most = (@($made | ForEach-Object { Num $_ 'pages' }) | Measure-Object -Maximum).Maximum
  $gone = @($log | Where-Object { $_ -match 'name pictures: the page drawn from longest ago made way' }).Count
  # after the rest: the last "let go" line, how many pages it let go, and the pages made after it
  $restAt = -1; for ($k = 0; $k -lt $log.Count; $k++) { if ($log[$k] -match 'name pictures: at rest every page is let go') { $restAt = $k } }
  $let = if ($restAt -ge 0) { Num $log[$restAt] 'pages' } else { $null }
  $alive = if ($restAt -ge 0) { @($log | Select-Object -Skip ($restAt + 1) | Where-Object { $_ -match 'name pictures: new page' }).Count } else { $null }
  $rebuilt = @($log | Where-Object { $_ -match 'render stack rebuilt to hand back' }).Count
  if (-not (Test-Path "$PfShots\memory.tsv")) { Add-Content "$PfShots\memory.tsv" ("style" + [char]9 + "files" + [char]9 + "fence px" + [char]9 + "MB before scrolling" + [char]9 + "MB after every name was in view" + [char]9 + "MB back at the top" + [char]9 + "MB after 50 s at rest" + [char]9 + "most MB while scrolling" + [char]9 + "pages made" + [char]9 + "most pages at a time" + [char]9 + "pages that made way" + [char]9 + "pages let go at the last rest" + [char]9 + "pages held after it" + [char]9 + "render stack rebuilt") -Encoding UTF8 }
  Add-Content "$PfShots\memory.tsv" ("$Style" + [char]9 + $N + [char]9 + "$($w)x$($h)" + [char]9 + $m0 + [char]9 + $m1 + [char]9 + $m2 + [char]9 + $m3 + [char]9 + $peak + [char]9 + $made.Count + [char]9 + $most + [char]9 + $gone + [char]9 + $let + [char]9 + $alive + [char]9 + $rebuilt) -Encoding UTF8
  $detail = "pages made $($made.Count), most at a time $most, made way $gone, let go at the last rest $let, held after it $alive; private MB: $m0 before, $peak at most while scrolling, $m1 after every name was in view, $m2 back at the top, $m3 after 50 s at rest; render stack rebuilt $rebuilt times"
  # A page is 512 x 256 px, 0.5 MB: 16 pages while the fences are drawn, none at rest.
  Check 'M the pictures of the names never take more than 16 pages (8 MB)' ($made.Count -gt 0 -and $most -le 16) $detail
  Check 'M at rest every page is let go and none is held' ($null -ne $let -and $let -ge 1 -and $alive -eq 0) $detail
}

if ($Part -eq 'R') {
  Case "R rows over Liquid Glass, $View view, $N files"
  $cx = 4; $cy = 40; $cw = $wr.w - 8 - [int](24 * $S); $ch = $wr.h - 48
  function Draws($from) { return @(LogLines | Select-Object -Skip $from | Where-Object { $_ -match 'content draw' -and $_ -match "items=$N\b" }) }
  [G]::MoveTo($wr.x + [int]($wr.w / 2), $wr.y + [int]($wr.h / 2)); Start-Sleep -Milliseconds 300
  for ($k = 0; $k -lt 12; $k++) { [CW]::Wheel(-3); Start-Sleep -Milliseconds 60 }; Start-Sleep -Milliseconds 1500
  for ($k = 0; $k -lt 12; $k++) { [CW]::Wheel(3); Start-Sleep -Milliseconds 60 }; Start-Sleep -Milliseconds 2500
  Away; Start-Sleep -Milliseconds 1500
  [G]::MoveTo($wr.x + [int]($wr.w / 2), $wr.y + $wr.h - [int](12 * $S)); Start-Sleep -Milliseconds 800
  $from = (LogLines).Count
  for ($k = 0; $k -lt 40; $k++) { [CW]::Wheel(-1); Start-Sleep -Milliseconds 60 }
  Start-Sleep -Milliseconds 900
  $draws = Draws $from
  $ms = @($draws | ForEach-Object { Num $_ 'ms' })
  $worst = ($ms | Measure-Object -Maximum).Maximum
  $over = @($ms | Where-Object { $_ -gt 6.9 }).Count
  if (-not (Test-Path "$PfShots\rows.tsv")) { Add-Content "$PfShots\rows.tsv" ("view" + [char]9 + "files" + [char]9 + "fence px" + [char]9 + "content draws" + [char]9 + "mean ms" + [char]9 + "worst ms" + [char]9 + "over 6.9 ms") -Encoding UTF8 }
  Add-Content "$PfShots\rows.tsv" ("$View" + [char]9 + $N + [char]9 + "$($w)x$($h)" + [char]9 + $draws.Count + [char]9 + (Mean $ms) + [char]9 + $worst + [char]9 + $over) -Encoding UTF8
  Check 'R the wheel scrolled the rows' ($draws.Count -ge 40) "$($draws.Count) content draws"
  # On the box (software rendering), details view over the box's photo: 5.3 ms before, 3.3 ms now.
  if (-not $UiScale -and $View -eq 'details' -and $Wall -eq 'photo') { Check 'R a frame of the glide takes under 4.2 ms on average' ((Mean $ms) -lt 4.2) "mean $(Mean $ms) ms, worst $worst ms, $over over 6.9 ms" }
  # the pictures at rest, to compare two builds: shots\R-rest-*.png
  $shot = 0
  foreach ($keys in @(@(0x22), @(0x22, 0x22), @(0x21), @(0x23), @(0x24))) {
    $shot++
    # another row each time, right of its name: a second click on a selected name edits it
    [G]::Click($wr.x + [int]($wr.w * 0.55), $wr.y + [int]((120 + 28 * $shot) * $S)); Start-Sleep -Milliseconds 600; Away; Start-Sleep -Milliseconds 2600
    foreach ($k in $keys) { [G]::Press($k); Start-Sleep -Milliseconds 120 }
    Start-Sleep -Milliseconds 1300
    $a = [Px]::Grab($wr.x + $cx, $wr.y + $cy, $cw, $ch)
    $a.Save("$PfShots\R-rest-$shot.png")
    # drawn once more: the pointer comes onto a row and goes again
    [G]::MoveTo($wr.x + [int]($wr.w / 2), $wr.y + [int]($wr.h / 2)); Start-Sleep -Milliseconds 500; Away; Start-Sleep -Milliseconds 900
    $b = [Px]::Grab($wr.x + $cx, $wr.y + $cy, $cw, $ch)
    $d = [Px]::Diff($a, $b, 0, $cw - 1, 0, $ch - 1)
    if ($d -ne 0) { $b.Save("$PfShots\R-again-$shot.png") }
    Check "R keys $($keys -join ',') : the rows at rest are the same when they are drawn once more" ($d -eq 0) "mean difference of the pixels: $d"
  }
  if ($Wall -ne 'photo') { [G]::SystemParametersInfoW(0x14, 0, $wallWas, 3) | Out-Null }
}
if ($Wall -eq 'dark') { [G]::SystemParametersInfoW(0x14, 0, $wallWas, 3) | Out-Null }
[Anim]::Set($animWas)