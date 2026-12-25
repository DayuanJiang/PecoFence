# The names of files as on the Windows desktop (feedback #396, #382, #348, GitHub #64). The wallpaper: a
# light sky, on the left with dark trees below it, on the right all dark. A fence of two rows of icons
# stands with its first names on the sky and the second ones on the trees, then on the sky alone, then on
# the dark part.
#   G  Liquid Glass: white names with Windows' shadow under icons everywhere, with a white title; the list
#      and the details view are dark over the sky and white over the dark and over both, title included,
#      also scrolled and after another view; a row under the pointer and a selected one show; 文字颜色 黑色 is black
#      without anything around it; a theme file's textHalo is drawn as it says; 更厚实 and 磨砂玻璃 have a
#      plate of their own and dark names over the sky. (0.5.6: dark names with a white line.)
#   F  Fluent in light and in dark mode over the same places: dark names plain, white ones with the shadow.
#      A fully transparent fence: white names everywhere. A note keeps dark text over the sky.
#   --var Part=...    default GF
#   --var Scale=150   at 150 %, run by tests/free-placement.sh --part GF --steps name-shadow.ps1
if (-not $Part) { $Part = 'GF' }
trap { PfTrap $_; continue }
Add-Type -ReferencedAssemblies System.Drawing @'
using System; using System.Drawing; using System.Drawing.Imaging; using System.Runtime.InteropServices;
public static class Nh {
  // White pixels (the text), then how many pixels are brighter and darker than the ground (the median) by more
  // than 8, the ground, and the darkest pixel; as brightness 0 to 255. Then pixels that are strongly red.
  public static int[] Read(Bitmap b) {
    var d = b.LockBits(new Rectangle(0, 0, b.Width, b.Height), ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
    var px = new int[b.Width * b.Height]; Marshal.Copy(d.Scan0, px, 0, px.Length); b.UnlockBits(d);
    var lum = new int[px.Length]; int red = 0;
    for (int i = 0; i < px.Length; i++) {
      int r = (px[i] >> 16) & 255, g = (px[i] >> 8) & 255, l = px[i] & 255;
      lum[i] = (r * 299 + g * 587 + l * 114) / 1000; if (r > g + 80 && r > l + 80) red++;
    }
    var s = (int[])lum.Clone(); Array.Sort(s); int ground = s[s.Length / 2];
    int white = 0, up = 0, down = 0;
    foreach (int v in lum) { if (v >= 246) white++; if (v > ground + 8) up++; if (v < ground - 8) down++; }
    return new[] { white, up, down, ground, s[0], red };
  }
}
'@
if (-not $Scale) { $Scale = 100 }
$Q = [int]$Scale / 100
function S($v) { return [int]($v * $Q) }
if ($Scale -ne 100) {
  Case "the desktop at $Scale %"
  Set-Content C:\pf\resize-want.txt "$(S 1600)x$(S 900)@$Scale" -Encoding ASCII
  for ($k = 0; $k -lt 150 -and (Test-Path C:\pf\resize-want.txt); $k++) { Start-Sleep -Seconds 1 }
  Start-Sleep -Seconds 6
}

Case 'setup'
CloseWindows
$scr = [Windows.Forms.Screen]::PrimaryScreen.Bounds
$wall = New-Object Drawing.Bitmap $scr.Width, $scr.Height; $g = [Drawing.Graphics]::FromImage($wall)
$g.Clear([Drawing.Color]::FromArgb(196, 216, 226))
$trees = New-Object Drawing.SolidBrush ([Drawing.Color]::FromArgb(38, 46, 34))
$half = S 300; $third = [int]($scr.Width / 3)
$g.FillRectangle($trees, 0, $half, $third, $scr.Height)
$g.FillRectangle($trees, 2 * $third, 0, $third, $scr.Height)
$g.Dispose(); $wall.Save("$PfRun\sky-trees.bmp", [Drawing.Imaging.ImageFormat]::Bmp); $wall.Dispose()
[G]::SystemParametersInfoW(0x14, 0, "$PfRun\sky-trees.bmp", 3) | Out-Null
$names = '产品介绍', '会议纪要', '嘉宾名单', '场地平面图', '湖边小路', '物料清单', '签到二维码', '海报横版'
Get-ChildItem -LiteralPath $PfDesk -File | Where-Object { $_.Name -ne 'desktop.ini' } | Remove-Item -Force
foreach ($n in $names) { Set-Content -LiteralPath (Join-Path $PfDesk "$n.txt") 'name shadow' -Encoding UTF8 }
$themes = "$PfApp\config\themes"; New-Item -ItemType Directory -Force $themes | Out-Null
[IO.File]::WriteAllText("$themes\halo.json", '{ "base": "liquidGlass", "textHalo": "#FF0000", "textHaloWidth": 1 }')
PfStart -Lang 'zh-CN'
Pf settings set featureTips false | Out-Null
Start-Sleep -Seconds 3
ClearFences | Out-Null
Pf fence set inbox hidden true | Out-Null
# Four icons in a row: the first row's names end over the line between sky and trees, the second row's are under it.
$W = S 340; $H = S 250; $top = $half - (S 142)
$places = @{ 'mixed' = (S 60); 'sky' = $third + (S 60); 'dark' = 2 * $third + (S 60) }
Pf fence create --title 资料 --rect "$($places.mixed),$top,$W,$H" | Out-Null
Pf item move @($names | ForEach-Object { Join-Path $PfDesk "$_.txt" }) --to 资料 | Out-Null
Pf fence set 资料 sort name | Out-Null
function Away() { ParkMouse 1450 800; Start-Sleep -Milliseconds 900 }
function To($place) { Pf fence move 资料 --x $places[$place] --y $top | Out-Null; Start-Sleep -Milliseconds 900; Away }
function Style($style, $mode) { Pf settings set themeStyle $style | Out-Null; Pf settings set theme $mode | Out-Null; Start-Sleep -Milliseconds 1200 }
# The names of a row: Read of the strip of the row's names, all four.
function Names($row) {
  $f = (FenceGet 资料).windowRect
  $b = [Px]::Grab($f.x + (S 12), $f.y + (S (44 + 96 * $row + 58)), $f.w - (S 24), (S 32)); $r = [Nh]::Read($b); $b.Dispose(); return $r
}
function Told($r) { return "white $($r[0]), brighter than the ground $($r[1]), darker $($r[2]), ground $($r[3]), darkest $($r[4])" }
$few = 60 * $Q * $Q

# White names with a dark shadow; on the dark part the shadow does not show.
function White($r) { return $r[0] -gt $few }
function Shadowed($r) { return $r[0] -gt $few -and $r[2] -gt 4 * $few }
function Plain($r) { return $r[4] -lt 70 -and $r[1] -lt 8 }
# On a row's own fill (the strip that is read holds a little of the ground above and below it too).
function DarkOnFill($r) { return $r[4] -lt 70 -and $r[0] -eq 0 }

if ($Part -match 'G') {
  Case 'G Liquid Glass: white names on every ground'
  Style 'liquidGlass' 'light'; To 'mixed'
  $sky = Names 0; $low = Names 1
  Check 'over the sky white with a shadow' (Shadowed $sky) (Told $sky)
  Check 'over the trees white' (White $low) (Told $low)
  Shot 'nh-glass-mixed'
  foreach ($mode in 'light', 'dark') {
    Style 'liquidGlass' $mode; To 'sky'; $a = Names 0; $b = Names 1
    Check "in $mode mode over the sky alone too" ((Shadowed $a) -and (Shadowed $b)) "$(Told $a); $(Told $b)"
    Shot "nh-glass-sky-$mode"
  }
  $f = (FenceGet 资料).windowRect
  $b = [Px]::Grab($f.x + (S 12), $f.y + (S 8), (S 60), (S 22)); $title = [Nh]::Read($b); $b.Dispose()
  Check 'the title as well' ($title[0] -gt $few / 4 -and $title[2] -gt $few) (Told $title)
  To 'dark'; $c = Names 0
  Check 'over the dark white' (White $c) (Told $c)

  Case 'G list and details: dark over the sky, a row under the pointer and a selected one too'
  Style 'liquidGlass' 'light'
  foreach ($view in 'list', 'details') {
    Pf fence set 资料 layout $view | Out-Null; To 'sky'
    $f = (FenceGet 资料).windowRect
    $first = if ($view -eq 'details') { 76 } else { 44 }
    # The end of a row, right of its texts, and the row's name.
    $end = { param($i) $m = MeanRgb ([Px]::Grab($f.x + (S 318), $f.y + (S ($first + 14 + 28 * $i)) - 3, 6, 6)); return ($m[0] + $m[1] + $m[2]) / 3 }
    $text = { param($i) $b = [Px]::Grab($f.x + (S 44), $f.y + (S ($first + 28 * $i)), (S 90), (S 26)); $r = [Nh]::Read($b); $b.Dispose(); return $r }
    $rest = & $text 1
    Check "$($view): dark names without anything around them" (Plain $rest) (Told $rest)
    $b = [Px]::Grab($f.x + (S 12), $f.y + (S 8), (S 60), (S 22)); $title = [Nh]::Read($b); $b.Dispose()
    Check "$($view): the title too" (Plain $title) (Told $title)
    $plain = & $end 1
    [G]::MoveTo([int]($f.x + (S 100)), [int]($f.y + (S ($first + 14 + 28)))); Start-Sleep -Milliseconds 700
    $hot = & $end 1; $name = & $text 1
    Check "$($view): the row under the pointer shows and its name reads" ([math]::Abs($hot - $plain) -ge 3 -and (DarkOnFill $name)) "row $([math]::Round($plain, 1)) -> $([math]::Round($hot, 1)); $(Told $name)"
    [G]::Click([int]($f.x + (S 100)), [int]($f.y + (S ($first + 14 + 28)))); Away
    $picked = & $end 1; $name = & $text 1
    Check "$($view): the selected row shows and its name reads" ([math]::Abs($picked - $plain) -ge 8 -and (DarkOnFill $name)) "row $([math]::Round($plain, 1)) -> $([math]::Round($picked, 1)); $(Told $name)"
    Shot "nh-glass-$view"
    DeskClick 1500 800 | Out-Null
    # Scrolled to its end, and after the icons in between: the same colour.
    foreach ($i in 1..6) { Wheel ([int]($f.x + (S 100))) ([int]($f.y + (S 150))) -1 }; Away
    $end2 = & $text 2
    Pf fence set 资料 layout icons | Out-Null; Away; $icons = Names 0
    Pf fence set 资料 layout $view | Out-Null; Away; $again = & $text 1
    Check "$($view): dark at the end of a scroll and after the icon view, whose names are white" ((Plain $end2) -and (Shadowed $icons) -and (Plain $again)) "$(Told $end2); icons $(Told $icons); $(Told $again)"
    To 'dark'; $f = (FenceGet 资料).windowRect; $low = & $text 1
    Check "$($view): white over the dark" (White $low) (Told $low)
    To 'mixed'; $f = (FenceGet 资料).windowRect; $up = & $text 0; $low = & $text 4
    Check "$($view): one colour over sky and trees, white with a shadow" ((Shadowed $up) -and (White $low)) "$(Told $up); $(Told $low)"
    Shot "nh-glass-$view-mixed"
  }
  Pf fence set 资料 layout icons | Out-Null
  Pf fence set 资料 layout list | Out-Null; Pf fence set 资料 opacity transparent | Out-Null; To 'sky'; $f = (FenceGet 资料).windowRect; $first = 44; $a = & $text 1
  Check 'a fully transparent fence in the list view: dark over the sky' (Plain $a) (Told $a)
  Pf fence set 资料 opacity default | Out-Null; Pf fence set 资料 layout icons | Out-Null

  Case 'G looks with a plate of their own'
  Pf fence set 资料 opacity solid | Out-Null; To 'sky'; $a = Names 0
  Check '更厚实 over the sky: dark names without anything around them' (Plain $a) (Told $a)
  Pf fence set 资料 opacity default | Out-Null
  Pf settings set customTheme builtin:frosted --string | Out-Null; Start-Sleep -Milliseconds 1500; To 'sky'; $a = Names 0
  Check '磨砂玻璃 over the sky: dark names without anything around them' (Plain $a) (Told $a)
  Pf settings set customTheme halo --string | Out-Null; Start-Sleep -Milliseconds 1500; To 'mixed'; $halo = Names 1
  Check 'a theme file with textHalo: its red halo is around the names' ($halo[5] -gt 4 * $few) "$($halo[5]) red pixels"
  Pf settings set customTheme null | Out-Null; Start-Sleep -Milliseconds 1200; Away; $halo = Names 1
  Check 'and gone with the theme' ($halo[5] -eq 0) "$($halo[5]) red pixels"

  Case 'G 文字颜色 黑色'
  Pf settings set labelColor black | Out-Null; To 'sky'; $k = Names 0
  Check 'black names without anything around them' (Plain $k) (Told $k)
  Pf settings set labelColor auto | Out-Null
}

if ($Part -match 'F') {
  foreach ($mode in 'light', 'dark') {
    Case "F Fluent in $mode mode"
    Style 'fluent' $mode
    To 'sky'; $a = Names 0
    Check 'on the light plate over the sky dark names without anything around them' (Plain $a) (Told $a)
    Shot "nh-fluent-$mode-sky"
    To 'dark'; $a = Names 0
    Check 'on the plate over the dark white names' (White $a) (Told $a)
    To 'mixed'; $r = @((Names 0), (Names 1))
    # White text on a ground of middle brightness has its shadow; dark text stands off by itself.
    $ok = $true
    foreach ($n in $r) { if (White $n) { $clear = $n[3] -lt 130 -or $n[2] -gt 4 * $few } else { $clear = $n[3] - $n[4] -ge 90 }; if (-not $clear) { $ok = $false } }
    Check 'over sky and trees both rows of names stand clear of the plate' $ok "$(Told $r[0]); $(Told $r[1])"
    Shot "nh-fluent-$mode-mixed"
  }
  Case 'F a fully transparent fence'
  Pf fence set 资料 opacity transparent | Out-Null
  foreach ($style in 'fluent', 'liquidGlass') {
    Style $style 'light'; To 'sky'; $a = Names 0
    Check "$($style): white names with a shadow over the sky" (Shadowed $a) (Told $a)
  }
  Shot 'nh-clear-sky'
  Pf fence set 资料 opacity default | Out-Null

  Case 'F a note'
  Pf fence create --tool note --title 便签 --text '今天要做的事' --rect "$($places.sky),$($top + $H + (S 20)),$(S 240),$(S 140)" | Out-Null
  Start-Sleep -Milliseconds 1200; Away
  $f = (FenceGet 便签).windowRect; $b = [Px]::Grab($f.x + (S 14), $f.y + (S 40), (S 120), (S 26)); $n = [Nh]::Read($b); $b.Dispose()
  Check 'keeps dark text over the sky in Liquid Glass' (Plain $n) (Told $n)
}
PfQuit
Check 'no errors in the log' (@(PfLogErrors).Count -eq 0) "$(@(PfLogErrors) | Select-Object -First 2)"
