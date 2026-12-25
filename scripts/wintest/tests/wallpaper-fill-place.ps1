# The picture in a fence lies where the desktop's own picture lies, in the positions 填充 and 跨区
# with a picture of another shape than the screen. Explorer centres a picture that is wider than
# the screen's shape and, in 填充, cuts a third of the rows that do not fit at the top of one that
# is taller (measured on builds 17763 and 26100); PecoFence took the middle of both, so its copy
# of a taller picture lay a sixth of those rows above the desktop's: in a Liquid Glass fence at
# 更透明 (the lens's picture at 55 % over the desktop itself) every line of the wallpaper showed
# twice, and at 默认 the picture broke at the fence's edge. 跨区 on one monitor: the same third on
# build 26100, the middle on build 17763. Found while looking at pull request #279.
# Liquid Glass; the fence at 全透明 shows the desktop, at 默认 the copy alone, at 更透明 both.
# 0.5.6 and every version before: the checks A1, A2 and B1 fail on both builds (16.7 px with a
# 1280 x 800 picture on 1600 x 900), E1 on build 26100.
Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @'
using System; using System.Collections.Generic; using System.Drawing; using System.Drawing.Imaging; using System.Runtime.InteropServices;
public static class Wl {
  // Centres of the dark lines along column x (vertical) or row y of a grab, away from its ends.
  public static double[] Lines(Bitmap b, int at, bool vertical, int margin) {
    var d = b.LockBits(new Rectangle(0, 0, b.Width, b.Height), ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
    var a = new int[b.Width * b.Height]; Marshal.Copy(d.Scan0, a, 0, a.Length); b.UnlockBits(d);
    int n = vertical ? b.Height : b.Width; var v = new int[n];
    for (int i = 0; i < n; i++) { int p = vertical ? a[i * b.Width + at] : a[at * b.Width + i]; v[i] = (((p >> 16) & 255) * 299 + ((p >> 8) & 255) * 587 + (p & 255) * 114) / 1000; }
    var s = (int[])v.Clone(); Array.Sort(s); int lo = s[n / 100], hi = s[n - n / 20 - 1]; var res = new List<double>();
    if (hi - lo < 25) return res.ToArray();
    double thr = (lo + hi) / 2.0;
    for (int i = 0; i < n; i++) {
      if (v[i] >= thr) continue;
      double w = 0, c = 0; int j = i;
      while (j < n && v[j] < thr + (hi - thr) * 0.6) { double k = hi - v[j]; w += k; c += k * j; j++; }
      if (c / w >= margin && c / w <= n - margin) res.Add(Math.Round(c / w, 2));
      i = j;
    }
    return res.ToArray();
  }
}
'@
# The fence: 500,160, 420 x 520. Read: the column 300 px from its left edge (the picture's
# horizontal lines) and the row 400 px under its top (the vertical lines), 50 px from every edge.
function Far() { [G]::MoveTo(1400, 780); Start-Sleep -Milliseconds 150; [G]::MoveTo(1406, 784) }
function Read1($opacity) {
  Pf fence set C opacity $opacity | Out-Null
  Far; Start-Sleep -Milliseconds 2200
  $b = [Px]::Grab(500, 160, 420, 520)
  $r = @{ col = @([Wl]::Lines($b, 300, $true, 50)); row = @([Wl]::Lines($b, 400, $false, 50)); bmp = $b }
  return $r
}
# The largest distance of a copy's line from the nearest line of the desktop.
function Worst($real, $copy) {
  $w = 0.0
  foreach ($c in $copy) { $near = 1e9; foreach ($r in $real) { $near = [math]::Min($near, [math]::Abs($c - $r)) }; $w = [math]::Max($w, $near) }
  return [math]::Round($w, 2)
}
$deskKey = 'HKCU:\Control Panel\Desktop'
$was = Get-ItemProperty $deskKey
function Wall($w, $h, $style) {
  $path = "$PfRun\lines-$w-$h.bmp"
  if (-not (Test-Path $path)) {
    # light grey, a black line down every 64 px, a blue line across every 64 px, both 3 px
    $bmp = New-Object Drawing.Bitmap $w, $h; $g = [Drawing.Graphics]::FromImage($bmp)
    $g.Clear([Drawing.Color]::FromArgb(225, 225, 225))
    for ($x = 20; $x -lt $w; $x += 64) { $g.FillRectangle([Drawing.Brushes]::Black, $x, 0, 3, $h) }
    for ($y = 28; $y -lt $h; $y += 64) { $g.FillRectangle([Drawing.Brushes]::RoyalBlue, 0, $y, $w, 3) }
    $g.Dispose(); $bmp.Save($path, [Drawing.Imaging.ImageFormat]::Bmp); $bmp.Dispose()
  }
  Set-ItemProperty $deskKey WallpaperStyle "$style"; Set-ItemProperty $deskKey TileWallpaper '0'
  [G]::SystemParametersInfoW(0x14, 0, $path, 3) | Out-Null
  Start-Sleep -Seconds 5
}

Case 'setup'
CloseWindows
Wall 1280 800 10
$file = DeskFile 'c1.txt'
PfStart -Lang zh-CN
ClearFences | Out-Null
Pf settings set themeStyle liquidGlass | Out-Null
Pf settings set theme light | Out-Null
Pf fence create --title C --rect '500,160,420,520' | Out-Null
Start-Sleep -Seconds 2
Pf item move $file --to C | Out-Null
Start-Sleep -Seconds 2
$screen = [Windows.Forms.Screen]::PrimaryScreen.Bounds
Check 'setup: Liquid Glass on a 1600 x 900 screen' ((Pf settings get themeStyle) -match 'liquidGlass' -and $screen.Width -eq 1600 -and $screen.Height -eq 900) "themeStyle=$(Pf settings get themeStyle) screen=$($screen.Width)x$($screen.Height)"

Case 'A 填充, a picture taller than the screen (1280 x 800: 100 rows do not fit)'
$real = Read1 'transparent'; $copy = Read1 'default'; $mix = Read1 'clear'
$mix.bmp.Save("$PfShots\pic-fill-1280x800-clear.png")
$w = Worst $real.col $copy.col
Check 'A1 the picture in the fence lies on the desktop''s: the lines across' ($real.col.Count -ge 4 -and $w -lt 1.5) "lines of the desktop at $($real.col -join ' '); of the fence's picture at $($copy.col -join ' '); furthest from a line of the desktop $w px"
Check 'A2 a 更透明 fence shows each line once' ($mix.col.Count -eq $real.col.Count) "$($mix.col.Count) lines across in the 更透明 fence, $($real.col.Count) on the desktop: $($mix.col -join ' ')"
$w = Worst $real.row $copy.row
Check 'A3 the lines down lie on the desktop''s' ($real.row.Count -ge 3 -and $w -lt 1.5) "desktop $($real.row -join ' '); fence $($copy.row -join ' '); furthest from a line of the desktop $w px"

Case 'B 填充, a square picture (1000 x 1000: 700 rows do not fit)'
Wall 1000 1000 10
$real = Read1 'transparent'; $copy = Read1 'default'
$w = Worst $real.col $copy.col
Check 'B1 the lines across lie on the desktop''s' ($real.col.Count -ge 3 -and $w -lt 1.5) "desktop $($real.col -join ' '); fence $($copy.col -join ' '); furthest from a line of the desktop $w px"

Case 'D 填充, a picture wider than the screen (1600 x 600: 800 columns do not fit)'
Wall 1600 600 10
$real = Read1 'transparent'; $copy = Read1 'default'
$w = Worst $real.row $copy.row; $w2 = Worst $real.col $copy.col
Check 'D1 the lines down and across lie on the desktop''s' ($real.row.Count -ge 3 -and $w -lt 1.5 -and $w2 -lt 1.5) "down: desktop $($real.row -join ' '); fence $($copy.row -join ' '); furthest from a line of the desktop $w px; across $w2 px"

Case 'E 跨区 on the one monitor (1280 x 800)'
Wall 1280 800 22
$real = Read1 'transparent'; $copy = Read1 'default'
$w = Worst $real.col $copy.col
Check 'E1 the lines across lie on the desktop''s' ($real.col.Count -ge 4 -and $w -lt 1.5) "desktop $($real.col -join ' '); fence $($copy.col -join ' '); furthest from a line of the desktop $w px"

Case 'end'
Set-ItemProperty $deskKey WallpaperStyle "$($was.WallpaperStyle)"; Set-ItemProperty $deskKey TileWallpaper "$($was.TileWallpaper)"
