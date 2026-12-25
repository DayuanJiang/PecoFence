# GitHub #310 (a comment by cuokamen: "栅栏四周能不能设置成直角"): Settings › 常规 › 外观 › 栅栏圆角,
# a size from 0 to 28 (8 by default) or 跟随主题 (what the style or the theme file gives), and
# pecofence-cli settings set fenceCorners 12 (square is 0). A size wins over the theme.
# The checks read the screen over a black wallpaper: a rounded corner leaves the window's
# outermost corner pixel to the wallpaper (black, and no shadow shows on black), a square
# corner fills it with the fence's edge.
#   C  (the default) the setting's default, 8 in both styles, and its bad value; in Fluent and Liquid Glass, light
#      and dark: an open fence, a fence with two tabs and a rolled fence have four round corners,
#      four square ones with 直角 and round ones again; a theme file's radius of 24 loses to 直角
#      and is back with 跟随主题; the numbers 4, 12 and 28 give corners of that size, a rolled
#      fence at most half its height; a fence zoomed by a double-click; a restart keeps 直角 and
#      a number; the log and the configuration schema name it
#   P  pictures for a person over the box's own wallpaper: the same three fences round and
#      square in both styles and colour modes, the corners four times enlarged, the Settings page
# run.sh --var Part=P ...; another scale: tests/free-placement.sh --steps gh310-square-corners.ps1
# --var Scale=150 (the session is 2400x1350 at 150 % then).
if (-not $Part) { $Part = 'C' }
if (-not $Scale) { $Scale = 100 }
$Q = [int]$Scale / 100
function FWin($t) { return [G]::FindWindowW('PecoFence.Fence', $t) }
function Lum($x, $y) { $b = [Px]::Grab($x, $y, 1, 1); $c = $b.GetPixel(0, 0); $b.Dispose(); return ([int]$c.R + [int]$c.G + [int]$c.B) }
# The four outermost corner pixels of a window (top left, top right, bottom left, bottom right)
# and one in the middle of its top edge, as R+G+B.
function Corners($h) { $r = Rect $h; return @((Lum $r.L $r.T), (Lum ($r.R - 1) $r.T), (Lum $r.L ($r.B - 1)), (Lum ($r.R - 1) ($r.B - 1)), (Lum ([int](($r.L + $r.R) / 2)) $r.T)) }
function AllSquare($c) { return (@($c[0..3] | Where-Object { $_ -ge 24 }).Count -eq 4) }
function AllRound($c) { return (@($c[0..3] | Where-Object { $_ -le 9 }).Count -eq 4 -and $c[4] -ge 24) }
# Waits until the three fences' corners are all square or all round; "name: tl,tr,bl,br,edge" each.
function WaitCorners([bool]$square, $sec = 10) {
  $ok = $false; $text = ''
  for ($i = 0; $i -lt $sec * 5 -and -not $ok; $i++) {
    Start-Sleep -Milliseconds 200
    $ok = $true; $parts = @()
    foreach ($t in 'Docs', 'Work', 'Rolled') {
      $c = Corners (FWin $t)
      if ($square) { $ok = $ok -and (AllSquare $c) } else { $ok = $ok -and (AllRound $c) }
      $parts += "$($t): $($c -join ',')"
    }
    $text = $parts -join ' | '
  }
  return @{ ok = $ok; text = $text }
}
# How far a window's top left corner is cut along its top row, in px; a radius of r px cuts r - sqrt(r).
function CutPx($h) { $r = Rect $h; $b = [Px]::Grab($r.L, $r.T, 80, 1); $n = 0; while ($n -lt 80) { $c = $b.GetPixel($n, 0); if ([int]$c.R + [int]$c.G + [int]$c.B -ge 24) { break }; $n++ }; $b.Dispose(); return $n }
function SetCorners($v) { return (Pf settings set fenceCorners $v) }
function CornersNow() { return "$((PfJson settings get).fenceCorners)" }
function Look($style, $mode) { Pf settings set themeStyle $style | Out-Null; Pf settings set theme $mode | Out-Null; Start-Sleep -Milliseconds 2500 }
function BlackWallpaper() {
  $b = New-Object Drawing.Bitmap 32, 32; $g = [Drawing.Graphics]::FromImage($b); $g.Clear([Drawing.Color]::Black); $g.Dispose()
  $b.Save("$PfRun\black.bmp", [Drawing.Imaging.ImageFormat]::Bmp); $b.Dispose()
  [G]::SystemParametersInfoW(0x14, 0, "$PfRun\black.bmp", 3) | Out-Null
}
# A crop of the three fences, and the open fence's top-left and the rolled fence's bottom-right
# corner four times enlarged.
function Pictures($name) {
  $d = Rect (FWin 'Docs'); $w = Rect (FWin 'Work'); $o = Rect (FWin 'Rolled')
  $l = [math]::Min($d.L, [math]::Min($w.L, $o.L)) - [int](30 * $Q); $t = [math]::Min($d.T, [math]::Min($w.T, $o.T)) - [int](30 * $Q)
  $r = [math]::Max($d.R, [math]::Max($w.R, $o.R)) + [int](30 * $Q); $b = [math]::Max($d.B, [math]::Max($w.B, $o.B)) + [int](40 * $Q)
  (Crop "$name-fences" $l $t ($r - $l) ($b - $t)).Dispose()
  foreach ($z in @(@('corner-open', ($d.L - 8), ($d.T - 8)), @('corner-tabs', ($w.L - 8), ($w.T - 8)), @('corner-rolled', ($o.R - 40), ($o.B - 40)))) {
    $src = [Px]::Grab($z[1], $z[2], 48, 48)
    $big = New-Object Drawing.Bitmap 192, 192; $g = [Drawing.Graphics]::FromImage($big)
    $g.InterpolationMode = [Drawing.Drawing2D.InterpolationMode]::NearestNeighbor; $g.PixelOffsetMode = [Drawing.Drawing2D.PixelOffsetMode]::Half
    $g.DrawImage($src, 0, 0, 192, 192); $g.Dispose(); $src.Dispose()
    $big.Save("$PfShots\$name-$($z[0]).png"); $big.Dispose()
  }
}

if ($Scale -ne 100) {
  Case "the desktop at $Scale %"
  Set-Content C:\pf\resize-want.txt "$([int](1600 * $Q))x$([int](900 * $Q))@$Scale" -Encoding ASCII
  for ($k = 0; $k -lt 150 -and (Test-Path C:\pf\resize-want.txt); $k++) { Start-Sleep -Seconds 1 }
  Start-Sleep -Seconds 6
}

Case 'setup'
CloseWindows
PfStart -Lang 'zh-CN'
Start-Sleep -Seconds 4
$def = CornersNow
ClearFences | Out-Null
Pf fence set inbox desktopLayout false | Out-Null
Pf fence move inbox --x ([int](1240 * $Q)) --y ([int](560 * $Q)) | Out-Null
Pf fence create --title Docs --rect "$([int](140 * $Q)),$([int](120 * $Q)),$([int](360 * $Q)),$([int](250 * $Q))" | Out-Null
Pf fence create --title Work --rect "$([int](560 * $Q)),$([int](120 * $Q)),$([int](360 * $Q)),$([int](250 * $Q))" | Out-Null
Pf fence create --title Games --rect "$([int](980 * $Q)),$([int](120 * $Q)),$([int](300 * $Q)),$([int](200 * $Q))" | Out-Null
Pf fence create --title Rolled --rect "$([int](140 * $Q)),$([int](440 * $Q)),$([int](360 * $Q)),$([int](200 * $Q))" | Out-Null
foreach ($n in '季度报告.docx', '预算表.xlsx', '照片 2026.jpg', '合同.pdf', '会议记录.txt', '设计稿.png') { DeskFile $n | Out-Null }
Start-Sleep -Seconds 2
foreach ($n in '季度报告.docx', '预算表.xlsx', '照片 2026.jpg', '合同.pdf') { Pf item move $n --to Docs 2>$null | Out-Null }
Pf item move '会议记录.txt' --to Work 2>$null | Out-Null
Pf item move '设计稿.png' --to Games 2>$null | Out-Null
Pf fence merge Games --into Work | Out-Null
Pf fence roll Rolled | Out-Null
ParkMouse ([int](1200 * $Q)) ([int](820 * $Q))
Start-Sleep -Seconds 2
Check 'setup: three fences, one with two tabs, one rolled up' ((FWin 'Docs') -ne [IntPtr]::Zero -and (FWin 'Work') -ne [IntPtr]::Zero -and (FWin 'Rolled') -ne [IntPtr]::Zero) "Docs=$(FWin 'Docs') Work=$(FWin 'Work') Rolled=$(FWin 'Rolled')"
Check 'a new configuration has 栅栏圆角 at 8' ($def -eq '8') "fenceCorners=$def"

if ($Part -match 'P') {
  Case 'P pictures over the wallpaper of the box'
  foreach ($style in 'fluent', 'liquidGlass') {
    foreach ($mode in 'light', 'dark') {
      Look $style $mode
      SetCorners followTheme | Out-Null; Start-Sleep -Milliseconds 3000
      Pictures "$style-$mode-round"
      SetCorners square | Out-Null; Start-Sleep -Milliseconds 3000
      Pictures "$style-$mode-square"
    }
  }
  # The Settings page with the choice, and the pictures of the styles on it.
  Look 'fluent' 'light'
  Pf settings open-ui | Out-Null
  $sw = WaitWin 'PecoFence.Settings' 20
  Start-Sleep -Seconds 4
  # Down to the row under the pictures of the styles.
  $pr = Rect $sw
  Wheel ([int](($pr.L + $pr.R) / 2 + 150 * $Q)) ([int](($pr.T + $pr.B) / 2)) -4; Start-Sleep -Milliseconds 1200
  ParkMouse ([int](1200 * $Q)) ([int](820 * $Q))
  (Crop 'settings-square' $pr.L $pr.T ($pr.R - $pr.L) ($pr.B - $pr.T)).Dispose()
  SetCorners followTheme | Out-Null; Start-Sleep -Milliseconds 2500
  (Crop 'settings-round' $pr.L $pr.T ($pr.R - $pr.L) ($pr.B - $pr.T)).Dispose()
  [void][L]::PostMessageW($sw, 0x10, [IntPtr]::Zero, [IntPtr]::Zero); Start-Sleep -Milliseconds 800
  # A corner card is drawn in the theme's shape too: the card after a fence was deleted.
  SetCorners square | Out-Null; Start-Sleep -Milliseconds 2500
  Pf fence create --title Spare --rect "$([int](980 * $Q)),$([int](120 * $Q)),$([int](300 * $Q)),$([int](200 * $Q))" | Out-Null; Start-Sleep -Milliseconds 1200
  $sp = Rect (FWin 'Spare')
  [G]::RClick(($sp.L + [int](50 * $Q)), ($sp.T + [int](14 * $Q)))
  $picked = MenuPick '^删除栅栏'
  $card = [IntPtr]::Zero
  for ($i = 0; $i -lt 30 -and $card -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 200; foreach ($n in @([W]::Tops('PecoFence.Notice'))) { if ([G]::IsWindowVisible($n)) { $card = $n } } }
  Start-Sleep -Milliseconds 900
  if ($card -ne [IntPtr]::Zero) { $cr = Rect $card; (Crop 'card-square' ($cr.L - 16) ($cr.T - 16) ($cr.R - $cr.L + 32) ($cr.B - $cr.T + 32)).Dispose() }
  Log "card after the delete: picked=$picked window=$card"
  SetCorners followTheme | Out-Null
  Check 'P the pictures are there' (@(Get-ChildItem "$PfShots\*-fences.png").Count -eq 8) "pictures $(@(Get-ChildItem "$PfShots\*-fences.png").Count)"
}

if ($Part -match 'C') {
  Case 'C the default and the command line'
  BlackWallpaper; Start-Sleep -Seconds 3
  foreach ($style in 'fluent', 'liquidGlass') {
    Look $style 'light'
    $cut = CutPx (FWin 'Docs'); $want = 8 * $Q - [math]::Sqrt(8 * $Q)
    Check "$($style): without a choice the corners are 8 px round" ([math]::Abs($cut - $want) -le 2 * $Q) "cut $cut px, a radius of $(8 * $Q) px cuts $([math]::Round($want, 1))"
  }
  Look 'fluent' 'light'
  SetCorners followTheme | Out-Null
  $bad = SetCorners round
  Check 'C a value that is not on the list is refused and nothing changes' ($bad -match 'followTheme' -and $bad -match 'square' -and (CornersNow) -eq 'followTheme') "answer: $("$bad".Trim()); fenceCorners=$(CornersNow)"
  BlackWallpaper
  Start-Sleep -Seconds 3
  foreach ($style in 'fluent', 'liquidGlass') {
    foreach ($mode in 'light', 'dark') {
      Case "C $style, $mode"
      Look $style $mode
      $a = WaitCorners $false
      Check "$style $($mode): with 跟随主题 the three fences have four round corners" $a.ok $a.text
      SetCorners square | Out-Null
      $b = WaitCorners $true
      Check "$style $($mode): with 直角 the open fence, the fence with tabs and the rolled fence have four square corners" ($b.ok -and (CornersNow) -eq 'square') $b.text
      (Crop "black-$style-$mode-square" ([int](110 * $Q)) ([int](90 * $Q)) ([int](840 * $Q)) ([int](420 * $Q))).Dispose()
      SetCorners followTheme | Out-Null
      $c = WaitCorners $false
      Check "$style $($mode): back at 跟随主题 the corners are round again" $c.ok $c.text
    }
  }

  Case 'C a theme file with its own radius'
  Look 'fluent' 'light'
  New-Item -ItemType Directory -Force "$PfApp\config\themes" | Out-Null
  Set-Content -LiteralPath "$PfApp\config\themes\big.json" -Encoding ASCII -Value '{ "base": "fluent", "cornerRadius": 24 }'
  Start-Sleep -Seconds 2
  Pf settings set customTheme big | Out-Null; Start-Sleep -Milliseconds 3000
  # 4 DIPs in from the corner: inside a radius of 8, outside a radius of 24.
  $r = Rect (FWin 'Docs'); $in = [int](4 * $Q)
  $with24 = Lum ($r.L + $in) ($r.T + $in)
  SetCorners square | Out-Null
  $s = WaitCorners $true
  $square24 = Lum ($r.L + $in) ($r.T + $in)
  Check 'C 直角 wins over the theme file''s radius of 24' ($with24 -le 9 -and $s.ok -and $square24 -ge 24) "4 DIPs in from the corner: $with24 with the file, $square24 with 直角; $($s.text)"
  SetCorners followTheme | Out-Null
  $f = WaitCorners $false
  $again24 = Lum ($r.L + $in) ($r.T + $in)
  Check 'C 跟随主题 brings the file''s radius back' ($f.ok -and $again24 -le 9) "4 DIPs in: $again24; $($f.text)"
  Pf settings set customTheme null | Out-Null; Start-Sleep -Milliseconds 2500
  $r8 = Lum ($r.L + $in) ($r.T + $in)
  Check 'C without the file the radius is the style''s own' ($r8 -ge 24 -and (WaitCorners $false).ok) "4 DIPs in: $r8"

  Case 'C a size of one''s own'
  foreach ($style in 'fluent', 'liquidGlass') {
    Look $style 'light'
    foreach ($n in 4, 12, 28) {
      SetCorners $n | Out-Null; Start-Sleep -Milliseconds 1200
      $ok = (CornersNow) -eq "$n"; $parts = @()
      foreach ($t in 'Docs', 'Work', 'Rolled') {
        $w = FWin $t; $r = Rect $w; $px = [math]::Min($n * $Q, ($r.B - $r.T) / 2); $cut = CutPx $w; $want = $px - [math]::Sqrt($px)
        $ok = $ok -and [math]::Abs($cut - $want) -le 3 * $Q; $parts += "$($t): cut $cut px, a radius of $px px cuts $([math]::Round($want, 1))"
      }
      Check "$($style): the number $n gives the three fences corners of $n DIPs, the rolled one at most half its height" $ok ($parts -join ' | ')
    }
  }
  $bad = "$(SetCorners 29) $(SetCorners 1.5)"
  Check 'C 29 and 1.5 are refused and nothing changes' ([regex]::Matches($bad, 'a whole number from 0 to 28').Count -eq 2 -and (CornersNow) -eq '28') "answers: $bad; fenceCorners=$(CornersNow)"
  # The middle of a corner of 28 lies 8 DIPs inside the window, further than the resize edges are deep.
  $parts = @(); $ok = $true
  foreach ($c in 'bottom left', 'top right') {
    $r0 = Rect (FWin 'Docs'); $m = [int](9 * $Q); $far = [int](50 * $Q)
    $from = if ($c -eq 'bottom left') { @(($r0.L + $m), ($r0.B - 1 - $m)) } else { @(($r0.R - 1 - $m), ($r0.T + $m)) }
    $by = if ($c -eq 'bottom left') { @(-$far, $far) } else { @($far, -$far) }
    DragTo $from[0] $from[1] ($from[0] + $by[0]) ($from[1] + $by[1]) 12; Start-Sleep -Milliseconds 900
    $r1 = Rect (FWin 'Docs'); $dw = ($r1.R - $r1.L) - ($r0.R - $r0.L); $dh = ($r1.B - $r1.T) - ($r0.B - $r0.T)
    $ok = $ok -and $dw -gt 8 -and $dh -gt 8; $parts += "$($c): $dw px wider, $dh px taller"
  }
  Check 'C a corner of 28 DIPs sizes the fence where it is seen' $ok ($parts -join ' | ')
  Look 'fluent' 'light'

  # No plate, nothing to round: a corner of 28 cut the highlight of the first icon with
  # 像桌面一样排列, and of the first row of a list at 全透明 without a title row.
  Case 'C fences without a plate'
  DeskFile '便条.txt' | Out-Null
  Pf fence set inbox desktopLayout true | Out-Null
  $folder = "$PfRun\clear"; New-Item -ItemType Directory -Force $folder | Out-Null; foreach ($n in 'one', 'two') { Set-Content "$folder\$n.txt" $n }
  Pf fence create --portal $folder --title Clear --rect "$([int](1240 * $Q)),$([int](400 * $Q)),$([int](240 * $Q)),$([int](140 * $Q))" | Out-Null; Start-Sleep -Milliseconds 900
  Pf fence set Clear layout list | Out-Null; Pf fence set Clear titleOnHover never | Out-Null; Pf fence set Clear opacity transparent | Out-Null; Start-Sleep -Milliseconds 2500
  $box = FWin (@(PfJson fence list) | Where-Object { $_.kind -eq 'inbox' }).title; $clear = FWin 'Clear'
  foreach ($style in 'fluent', 'liquidGlass') {
    Look $style 'light'
    foreach ($w in @(@('the first icon arranged like the desktop', $box, 34), @('the first row of a clear list', $clear, 20))) {
      $tiles = @(); $lit = 0
      foreach ($n in 0, 28) {
        SetCorners $n | Out-Null; Start-Sleep -Milliseconds 1200
        $r = Rect $w[1]; [G]::Click(($r.L + [int](44 * $Q)), ($r.T + [int]($w[2] * $Q))); Start-Sleep -Milliseconds 300
        ParkMouse ([int](1200 * $Q)) ([int](820 * $Q)); Start-Sleep -Milliseconds 1200
        $b = Crop "black-clear-$style-$n-$($w[2])" $r.L $r.T ([int](100 * $Q)) ([int](100 * $Q)); $side = [int](24 * $Q); $row = @()
        for ($y = 0; $y -lt $side; $y++) { for ($x = 0; $x -lt $side; $x++) { $row += $b.GetPixel($x, $y).ToArgb() } }
        $c = $b.GetPixel([int](14 * $Q), [int](14 * $Q)); $lit = [int]$c.R + [int]$c.G + [int]$c.B; $b.Dispose(); $tiles += , $row
      }
      $off = 0; for ($i = 0; $i -lt $tiles[0].Count; $i++) { if ($tiles[0][$i] -ne $tiles[1][$i]) { $off++ } }
      Check "$($style): the highlight of $($w[0]) is whole at 28 too" ($lit -ge 24 -and $off -eq 0) "$off of $($tiles[0].Count) pixels differ from the highlight at 0; its own light $lit"
    }
    # Under the pointer the plate of the clear fence is back, with its corners.
    $r = Rect $clear; [G]::MoveTo(($r.L + [int](120 * $Q)), ($r.B - [int](20 * $Q))); Start-Sleep -Milliseconds 1200
    $cut = CutPx $clear; $want = 28 * $Q - [math]::Sqrt(28 * $Q)
    Check "$($style): the clear fence has the corners of 28 under the pointer" ([math]::Abs($cut - $want) -le 3 * $Q) "cut $cut px of $([math]::Round($want, 1))"
    ParkMouse ([int](1200 * $Q)) ([int](820 * $Q)); Start-Sleep -Milliseconds 600
  }
  Pf fence delete Clear | Out-Null
  Pf fence set inbox desktopLayout false | Out-Null; Start-Sleep -Milliseconds 2500
  $cut = CutPx $box; $want = 28 * $Q - [math]::Sqrt(28 * $Q)
  Check 'C back as a fence with a plate it has the corners of 28' ([math]::Abs($cut - $want) -le 3 * $Q) "cut $cut px of $([math]::Round($want, 1))"

  Case 'C a zoomed fence'
  Pf settings set zoom.enabled true | Out-Null
  SetCorners square | Out-Null
  [void](WaitCorners $true)
  $r0 = Rect (FWin 'Docs')
  DoubleClick ($r0.R - [int](30 * $Q)) ($r0.B - [int](24 * $Q)); Start-Sleep -Milliseconds 1500
  $r1 = Rect (FWin 'Docs'); $z = Corners (FWin 'Docs')
  Check 'C the fence zoomed by a double-click has square corners' (($r1.R - $r1.L) -gt ($r0.R - $r0.L) + 100 -and (AllSquare $z)) "width $($r0.R - $r0.L) -> $($r1.R - $r1.L); corners $($z -join ',')"
  (Crop 'black-zoomed-square' ($r1.L - 20) ($r1.T - 20) ($r1.R - $r1.L + 40) ($r1.B - $r1.T + 40)).Dispose()
  DoubleClick ($r1.R - [int](30 * $Q)) ($r1.B - [int](24 * $Q)); Start-Sleep -Milliseconds 1500
  Pf settings set zoom.enabled false | Out-Null
  ParkMouse ([int](1200 * $Q)) ([int](820 * $Q))

  Case 'C a restart'
  PfQuit
  PfStart -Lang 'zh-CN'
  Start-Sleep -Seconds 5
  ParkMouse ([int](1200 * $Q)) ([int](820 * $Q))
  $s = WaitCorners $true
  Check 'C after a restart the setting is 直角 and the fences come up square' ((CornersNow) -eq 'square' -and $s.ok) "fenceCorners=$(CornersNow); $($s.text)"
  SetCorners 12 | Out-Null; Start-Sleep -Milliseconds 800
  PfQuit
  PfStart -Lang 'zh-CN'
  Start-Sleep -Seconds 5
  ParkMouse ([int](1200 * $Q)) ([int](820 * $Q)); Start-Sleep -Milliseconds 800
  $cut = CutPx (FWin 'Docs'); $want = 12 * $Q - [math]::Sqrt(12 * $Q)
  Check 'C after a restart a number is kept too' ((CornersNow) -eq '12' -and [math]::Abs($cut - $want) -le 3 * $Q) "fenceCorners=$(CornersNow); cut $cut px of $([math]::Round($want, 1))"
  SetCorners followTheme | Out-Null
  $f = WaitCorners $false
  $line2 = "$(@(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'theme refreshed' })[-1])"
  $squareLines = @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'theme refreshed.*square_corners=true' }).Count
  Check 'C the log says which corners the theme was refreshed with' ($line2 -match 'square_corners=false' -and $f.ok) "last line: $line2"
  # The config schema with the new key, for site/schema/config.json.
  $schema = & "$PfApp\pecofence-cli.exe" describe --schema Config --compact | Out-String
  [IO.File]::WriteAllText("$PfShots\config-schema.json", $schema.Trim(), (New-Object Text.UTF8Encoding($false)))
  Check 'C the configuration schema has fenceCorners with its two words and the number' ($schema -match '"fenceCorners"' -and $schema -match '"FenceCorners":\{[^\]]*"const":"followTheme"[^\]]*"const":"square"[^\]]*"type":"integer"') "length=$($schema.Length)"
}

Case 'end'
if ($Scale -ne 100) {
  Set-Content C:\pf\resize-want.txt '1600x900' -Encoding ASCII
  for ($k = 0; $k -lt 150 -and (Test-Path C:\pf\resize-want.txt); $k++) { Start-Sleep -Seconds 1 }
}
PfQuit
