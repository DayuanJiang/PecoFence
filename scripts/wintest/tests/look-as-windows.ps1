# How icons look beside Windows' own desktop.
#   run.sh --var Part=P tests/look-as-windows.ps1   icons on whole pixels in a fence of any width
# Default: all. --var Scale=125|150 on a box with that scale. The edges are read from the screen: a
# picture that stands on a part of a pixel is blended over two, and its steepest edges get weaker.
if (-not (Get-Variable Part -ErrorAction SilentlyContinue) -or -not $Part) { $Part = 'P' }
if (-not (Get-Variable Scale -ErrorAction SilentlyContinue)) { $Scale = 100 }
trap { PfTrap $_; continue }
$S = [double]$Scale / 100
function Dp($v) { return [int][Math]::Round($v * $S) }

Add-Type -ReferencedAssemblies System.Drawing @'
using System; using System.Drawing; using System.Linq;
public static class Lw {
  static double Lum(int c) { return ((c >> 16) & 255) * 0.299 + ((c >> 8) & 255) * 0.587 + (c & 255) * 0.114; }
  // The mean of the 60 steepest steps of brightness from one pixel to the next, across and down.
  public static double[] Edges(int[] px, int w, int h) {
    var a = new System.Collections.Generic.List<double>(); var d = new System.Collections.Generic.List<double>();
    for (int y = 0; y < h; y++) for (int x = 0; x < w; x++) {
      if (x + 1 < w) a.Add(Math.Abs(Lum(px[y * w + x]) - Lum(px[y * w + x + 1])));
      if (y + 1 < h) d.Add(Math.Abs(Lum(px[y * w + x]) - Lum(px[(y + 1) * w + x])));
    }
    return new[] { a.OrderByDescending(v => v).Take(60).Average(), d.OrderByDescending(v => v).Take(60).Average() };
  }
  public static double At(int c) { return Lum(c); }
}
'@

$LwMade = New-Object Collections.ArrayList
function LwAdd($n) { $p = Join-Path $PfDesk $n; [void]$LwMade.Add($p); return $p }
function LwClean() { foreach ($p in @($LwMade)) { Remove-Item -LiteralPath $p -Recurse -Force -ErrorAction SilentlyContinue } }
function LwPicture($n, $w, $h) {
  $b = New-Object Drawing.Bitmap $w, $h; $g = [Drawing.Graphics]::FromImage($b); $g.Clear([Drawing.Color]::Navy); $g.Dispose()
  $b.Save((LwAdd $n), [Drawing.Imaging.ImageFormat]::Png); $b.Dispose()
}
# Where the icon of item $k (0-based, sorted by name) is on screen: the corner of its box, 48 DIPs wide.
function LwIcon($fence, $k) {
  $f = FenceGet $fence; $wr = $f.windowRect; $cols = [Math]::Max(1, [int]$f.fit.columns); $pitch = $wr.w / $cols
  return @([int][Math]::Round($wr.x + ($k % $cols) * $pitch + ($pitch - 48 * $S) / 2), [int][Math]::Round($wr.y + (52 + [Math]::Floor($k / $cols) * 96) * $S), $f)
}
function LwEdges($fence, $k) {
  $p = LwIcon $fence $k; $n = Dp 48
  $b = [Px]::Grab($p[0] - 1, $p[1] - 1, $n + 2, $n + 2); $e = [Lw]::Edges([Px]::Pixels($b), $n + 2, $n + 2); $b.Dispose()
  return $e
}
function LwPark() { ParkMouse; Start-Sleep -Milliseconds 400 }

[Anim]::Set($false)
GreyWallpaper
CloseWindows
$files = 'a letter.docx', 'b plain.txt', 'c table.xlsx', 'd program.lnk'
foreach ($n in $files) { if ($n -like '*.lnk') { [void](LwAdd $n); DeskLink $n | Out-Null } else { Set-Content -LiteralPath (LwAdd $n) -Value 'look' -Encoding ASCII } }
# 16:9 at 48 DIPs: 27 rows of pixels in a box of 48, half a pixel over at 100 %.
LwPicture 'e wide.png' 640 360
PfStart -Lang 'en'
Pf settings set featureTips false | Out-Null; Pf settings set theme light | Out-Null; Pf settings set themeStyle fluent | Out-Null
Start-Sleep -Seconds 1; ClearFences | Out-Null
Pf fence create --title Look --rect "$(Dp 240),$(Dp 60),$(Dp 400),$(Dp 260)" | Out-Null
foreach ($n in $files + 'e wide.png') { Pf item move (Join-Path $PfDesk $n) --to Look | Out-Null }
Pf fence set Look sort name | Out-Null; Start-Sleep -Seconds 3

if ($Part -match 'P') {
  Case 'icons on whole pixels'
  LwPark
  $sharp = @(0..4 | ForEach-Object { , @(LwEdges 'Look' $_) })
  Log "whole columns: $(($sharp | ForEach-Object { '{0:N0}/{1:N0}' -f $_[0], $_[1] }) -join ' ')"
  Check 'setup: the fence shows five icons in a row' ((LwIcon 'Look' 0)[2].fit.columns -eq 5) "columns $((LwIcon 'Look' 0)[2].fit.columns)"
  foreach ($more in 1, 2, 3, 4) {
    Pf fence resize Look --w ((Dp 400) + $more) | Out-Null; Start-Sleep -Milliseconds 900; LwPark
    $now = @(0..4 | ForEach-Object { , @(LwEdges 'Look' $_) })
    $kept = @(0..4 | ForEach-Object { $now[$_][0] / $sharp[$_][0] })
    $least = ($kept | Measure-Object -Minimum).Minimum
    Check "$more px wider: every icon is as sharp as at whole columns" ($least -ge 0.97) "steepest edges kept $(($kept | ForEach-Object { '{0:P0}' -f $_ }) -join ', ')"
  }
  # A navy picture on a light plate: one step of brightness at its upper edge, not two half ones.
  $p = LwIcon 'Look' 4; $n = Dp 48; $b = [Px]::Grab($p[0] + [int]($n / 2), $p[1], 1, $n); $col = [Px]::Pixels($b); $b.Dispose()
  $step = 0; for ($i = 1; $i -lt [int]($n / 2); $i++) { $step = [Math]::Max($step, [Math]::Abs([Lw]::At($col[$i]) - [Lw]::At($col[$i - 1]))) }
  Check 'a 16:9 picture stands on whole rows' ($step -ge 120) "steepest step at its upper edge $([int]$step) of 255"
  Pf fence resize Look --w (Dp 400) | Out-Null; Start-Sleep -Milliseconds 700
}

LwClean
PfQuit
