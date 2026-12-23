# The names' soft shadow and the text colour over a wallpaper that is bright and dark (feedback #396,
# #382, #348, GitHub #64). The wallpaper: a light sky, on the left with dark trees below it, on the right
# all dark. A fence of two rows of icons stands with its first names on the sky and the second ones on the
# trees, then on the sky alone, then on the dark part.
#   G  Liquid Glass: white names with a shadow over sky and trees (0.5.6: dark ones with a white line), dark
#      ones without any line over the sky, white ones without a shadow over the dark; moved across, the
#      text colour turns once each way; 文字颜色 白色 over the sky and 黑色 over the dark get their edge;
#      a theme file's textHalo is drawn as it says.
#   F  Fluent in light and in dark mode over the same places; a fully transparent fence.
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
function Turns() { return LogCount 'text colour picked from the (glass|plate).*dark_text=(true|false)' }
$few = 60 * $Q * $Q

if ($Part -match 'G') {
  Case 'G Liquid Glass: over sky and trees'
  Style 'liquidGlass' 'light'; To 'mixed'
  $sky = Names 0; $low = Names 1
  Check 'the names over the trees are white' ($low[0] -gt $few) (Told $low)
  Check 'the names over the sky are white too, with a dark shadow' ($sky[0] -gt $few -and $sky[2] -gt $few) (Told $sky)
  Shot 'nh-glass-mixed'
  $r = Names 0; Away
  $f = (FenceGet 资料).windowRect
  [G]::MoveTo([int]($f.x + (S 42)), [int]($f.y + (S 76))); Start-Sleep -Milliseconds 700
  $under = Names 0
  Check 'with the pointer over an icon its name keeps colour and shadow' ($under[0] -gt $few -and $under[2] -gt $few) (Told $under)
  Away

  Case 'G over the sky alone, and over the dark'
  $t0 = Turns; To 'sky'; $a = Names 0; $b = Names 1; $t1 = Turns
  Check 'the names are dark, and nothing around them is lighter than the glass' ($a[4] -lt 70 -and $b[4] -lt 70 -and $a[1] -lt 8 -and $b[1] -lt 8) "$(Told $a); $(Told $b)"
  Shot 'nh-glass-sky'
  To 'dark'; $c = Names 0; $t2 = Turns
  Check 'the names are white without a shadow' ($c[0] -gt $few -and $c[2] -lt 8) (Told $c)
  Check 'the text colour turned once on each way' (($t1 - $t0) -eq 1 -and ($t2 - $t1) -ge 1) "to the sky $($t1 - $t0), to the dark $($t2 - $t1)"

  Case 'G a colour that is set by hand'
  Pf settings set labelColor black | Out-Null; Start-Sleep -Milliseconds 1200; $k = Names 0
  Check '黑色 over the dark has a light edge' ($k[1] -gt 4 * $few -and $k[0] -lt $few) (Told $k)
  Shot 'nh-glass-black'
  Pf settings set labelColor white | Out-Null; To 'sky'; $w = Names 0
  Check '白色 over the sky has a dark shadow' ($w[0] -gt $few -and $w[2] -gt 4 * $few) (Told $w)
  Shot 'nh-glass-white'
  Pf settings set labelColor auto | Out-Null

  Case 'G a theme file with textHalo'
  Pf settings set customTheme halo --string | Out-Null; Start-Sleep -Milliseconds 1500; To 'mixed'; $h = Names 1
  Check 'its red halo is around the names' ($h[5] -gt 4 * $few) "$($h[5]) red pixels"
  Pf settings set customTheme null | Out-Null; Start-Sleep -Milliseconds 1200; Away; $h = Names 1
  Check 'and gone with the theme' ($h[5] -eq 0) "$($h[5]) red pixels"
}

if ($Part -match 'F') {
  foreach ($mode in 'light', 'dark') {
    Case "F Fluent in $mode mode"
    Style 'fluent' $mode
    foreach ($place in 'mixed', 'sky', 'dark') {
      To $place; $r = @((Names 0), (Names 1))
      # White text on a ground of middle brightness has its shadow; dark text stands off by itself.
      $ok = $true
      foreach ($n in $r) { if ($n[0] -gt $few) { $clear = $n[3] -lt 130 -or $n[2] -gt 4 * $few } else { $clear = $n[3] - $n[4] -ge 90 }; if (-not $clear) { $ok = $false } }
      Check "over $place both rows of names stand clear of the plate" $ok "$(Told $r[0]); $(Told $r[1])"
      Shot "nh-fluent-$mode-$place"
    }
  }
  Case 'F a fully transparent fence'
  Style 'liquidGlass' 'light'
  Pf fence set 资料 opacity transparent | Out-Null; To 'mixed'
  $sky = Names 0; $low = Names 1
  Check 'white names over sky and trees, with a shadow over the sky' ($low[0] -gt $few -and $sky[0] -gt $few -and $sky[2] -gt $few) "$(Told $sky); $(Told $low)"
  Shot 'nh-clear-mixed'
  To 'sky'; $a = Names 0
  Check 'dark names over the sky' ($a[4] -lt 70) (Told $a)
  Shot 'nh-clear-sky'
  Pf fence set 资料 opacity default | Out-Null
}
PfQuit
Check 'no errors in the log' (@(PfLogErrors).Count -eq 0) "$(@(PfLogErrors) | Select-Object -First 2)"
