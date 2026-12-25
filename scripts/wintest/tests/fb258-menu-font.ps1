# Feedback #258 (0.5.2): the text of the fence menu and the tray menu, drawn in the look of Windows 11's
# menus, is in Windows' own menu font, as the menus Windows draws are and as PecoFence's were up to 0.5.1.
# 0.5.2 set it in the Han face on every PC (an English menu in Microsoft YaHei UI, 9 % wider) and asked
# for ClearType whatever font smoothing the user has.
#   F  an English menu: the text is as wide as Windows' menu font draws it, the log names the family
#   S  with Windows' font smoothing off the text has no coloured ClearType edges
#   H  a Chinese menu keeps the Han face
# The user's profile asks for ClearType in Windows' menu font (lfQuality 5 in Control Panel\Desktop\
# WindowMetrics, MenuFont). A new test box has 0 in the session and takes the 5 over later, for example in
# gh310-allow-overlap.ps1 at 150 %. With 5 the menus Windows draws (Notepad's system menu) keep the coloured
# edges with font smoothing off, and so do PecoFence's. The steps set 0 while they run.
# run.sh [--bin <build>] scripts/wintest/tests/fb258-menu-font.ps1      (about 1 minute; F and S fail on 0.5.2)
trap { PfTrap $_; continue }
Add-Type -ReferencedAssemblies System.Drawing @'
using System; using System.Runtime.InteropServices; using System.Text; using System.Drawing;
public static class Fb258 {
  [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] static extern bool SystemParametersInfoW(uint a, uint b, byte[] v, uint f);
  [DllImport("user32.dll")] static extern bool SystemParametersInfoW(uint a, uint b, ref int v, uint f);
  [DllImport("user32.dll")] static extern bool SystemParametersInfoW(uint a, uint b, IntPtr v, uint f);
  [DllImport("gdi32.dll", CharSet = CharSet.Unicode)] static extern IntPtr CreateFontW(int h, int w, int e, int o, int weight, uint i, uint u, uint s, uint cs, uint op, uint cp, uint q, uint p, string face);
  [DllImport("gdi32.dll")] static extern IntPtr SelectObject(IntPtr dc, IntPtr o);
  [DllImport("gdi32.dll")] static extern bool DeleteObject(IntPtr o);
  [DllImport("gdi32.dll")] static extern uint SetTextColor(IntPtr dc, uint c);
  [DllImport("gdi32.dll")] static extern int SetBkMode(IntPtr dc, int m);
  [DllImport("gdi32.dll", CharSet = CharSet.Unicode)] static extern bool TextOutW(IntPtr dc, int x, int y, string s, int n);
  // The family of Windows' menu font (NONCLIENTMETRICS.lfMenuFont).
  public static string MenuFace() {
    var b = new byte[504]; BitConverter.GetBytes(504).CopyTo(b, 0);
    SystemParametersInfoW(0x29, 504, b, 0);
    string face = Encoding.Unicode.GetString(b, 252, 64); int z = face.IndexOf('\0');
    return z >= 0 ? face.Substring(0, z) : face;
  }
  // The font smoothing the menu font itself asks for (lfMenuFont.lfQuality; 0: Windows' setting), for this
  // session only. Returns what it was.
  public static int MenuQuality(int q) {
    var b = new byte[504]; BitConverter.GetBytes(504).CopyTo(b, 0);
    SystemParametersInfoW(0x29, 504, b, 0);
    int was = b[250]; b[250] = (byte)q;
    if (was != q) SystemParametersInfoW(0x2A, 504, b, 0);
    return was;
  }
  // Windows' font smoothing (SPI_GETFONTSMOOTHING / SPI_SETFONTSMOOTHING), for this session only.
  public static bool Smoothing() { int v = 0; SystemParametersInfoW(0x4A, 0, ref v, 0); return v != 0; }
  public static void SetSmoothing(bool on) { SystemParametersInfoW(0x4B, on ? 1u : 0u, IntPtr.Zero, 0); }
  // The ink of a picture from column x0 on, against its pixel at (1, 1): "width,coloured" (coloured: ink
  // pixels whose channels are more than 40 apart, the edges ClearType draws).
  public static int[] Ink(Bitmap b, int x0) {
    var g = b.GetPixel(1, 1); int l = 99999, r = -1, col = 0;
    for (int y = 0; y < b.Height; y++) for (int x = x0; x < b.Width; x++) {
      var c = b.GetPixel(x, y);
      if (Math.Max(Math.Abs(c.R - g.R), Math.Max(Math.Abs(c.G - g.G), Math.Abs(c.B - g.B))) <= 48) continue;
      if (x < l) l = x; if (x > r) r = x;
      if (Math.Max(c.R, Math.Max(c.G, c.B)) - Math.Min(c.R, Math.Min(c.G, c.B)) > 40) col++;
    }
    return new int[] { r < 0 ? 0 : r - l + 1, col };
  }
  // How wide GDI draws the text in a family, px tall, white on the dark menu's ground.
  public static int Width(string face, int px, string text) {
    using (var b = new Bitmap(900, 80, System.Drawing.Imaging.PixelFormat.Format24bppRgb)) {
      using (var g = Graphics.FromImage(b)) {
        g.Clear(Color.FromArgb(0x2C, 0x2C, 0x2C));
        IntPtr dc = g.GetHdc();
        IntPtr f = CreateFontW(-px, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 0, 0, face);
        IntPtr old = SelectObject(dc, f);
        SetBkMode(dc, 1); SetTextColor(dc, 0xFFFFFF);
        TextOutW(dc, 20, 20, text, text.Length);
        SelectObject(dc, old); DeleteObject(f); g.ReleaseHdc(dc);
      }
      return Ink(b, 2)[0];
    }
  }
}
'@
function F2Esc() { for ($i = 0; $i -lt 5 -and @([W]::Tops('#32768')).Count -gt 0; $i++) { [G]::Press(0x1B); Start-Sleep -Milliseconds 300 } }
function F2Look() { return "$(@(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'popup menu look' }) | Select-Object -Last 1)" -replace '^.*popup menu look', '' }
# The tray menu's last row (退出 / Exit): its text, the width of the text's ink, its coloured pixels, the
# menu's dpi, the log line of the menu. The menu is asked for as a right-click on the tray icon asks for
# it (the icon's message to PecoFence's own window, with a point at the taskbar's right end): the icon
# itself is under 「显示隐藏的图标」 on some boxes. The pointer stays off the row.
function F2TrayRow($crop) {
  $wa = [Windows.Forms.Screen]::PrimaryScreen.WorkingArea
  $x = $wa.Right - 120; $y = $wa.Bottom - 4
  [G]::MoveTo($x - 700, $y - 500); Start-Sleep -Milliseconds 300
  $ctl = [G]::FindWindowW('PecoFence.Control', [NullString]::Value)
  $null = [Fb258]::PostMessageW($ctl, 0x8003, [IntPtr]($x -bor ($y -shl 16)), [IntPtr](0x7B -bor (1 -shl 16)))
  $m = MenuWin 6
  Start-Sleep -Milliseconds 900
  if ($m -eq [IntPtr]::Zero) { return $null }
  $dpi = [Fb258]::GetDpiForWindow($m)
  $row = @(MenuRows $m | Where-Object { $_.text })[-1]
  $b = [Px]::Grab($row.L, $row.T, $row.R - $row.L, $row.B - $row.T)
  # The text starts 39 DIPs into a row with an icon column.
  $ink = [Fb258]::Ink($b, [int][math]::Round(39 * $dpi / 96.0) - 2); $b.Dispose()
  if ($crop) { $mr = Rect $m; $null = Crop $crop ([math]::Max(0, $mr.L - 8)) ([math]::Max(0, $mr.T - 8)) ($mr.R - $mr.L + 16) ($mr.B - $mr.T + 16) }
  $look = F2Look
  F2Esc
  return [pscustomobject]@{ text = $row.text; width = $ink[0]; coloured = $ink[1]; px = [int][math]::Round(14 * $dpi / 96.0); look = $look; w11 = ($look -match 'look="windows 11"') }
}

Case 'F an English menu is in Windows'' menu font'
$quality = [Fb258]::MenuQuality(0)
Log "lfQuality of Windows' menu font: $quality, for these steps $([Fb258]::MenuQuality(0))"
PfStart -Lang 'en'
Start-Sleep -Seconds 5
# The checks are about the Windows 11 look, which is the other choice of 菜单样式 since 2026-12-02.
Pf settings set menuStyle windows11 | Out-Null
Pf settings set theme dark | Out-Null
Start-Sleep -Seconds 3
$face = [Fb258]::MenuFace()
$r = F2TrayRow 'fb258-tray-en'
$own = [Fb258]::Width($face, $r.px, $r.text)
$han = [Fb258]::Width('Microsoft YaHei UI', $r.px, $r.text)
Check 'F the tray menu is in the look of Windows 11''s menus (the checks below are about that look)' ($r -and $r.w11) "log:$($r.look)"
Check 'F the text of an English row is as wide as Windows'' menu font draws it' ($r -and [math]::Abs($r.width - $own) -le 2) "'$($r.text)' $($r.width) px in the menu at $($r.px) px; Windows' menu font '$face' draws it $own px wide, Microsoft YaHei UI $han px"
Check 'F the log names the family and says the font smoothing is Windows'' own' ($r.look -match ('family="?' + [regex]::Escape($face) + '"?') -and $r.look -match 'han_face=false' -and $r.look -match 'smoothing=0') "log:$($r.look)"

Case 'S with Windows'' font smoothing off the text has no ClearType edges'
$was = [Fb258]::Smoothing()
$on = F2TrayRow ''
[Fb258]::SetSmoothing($false)
Start-Sleep -Milliseconds 800
$off = F2TrayRow 'fb258-tray-en-no-smoothing'
[Fb258]::SetSmoothing($was)
Log "font smoothing put back: $([Fb258]::Smoothing()) (was $was)"
Check 'S font smoothing was on, and the text had ClearType''s coloured edges' ($was -and $on.coloured -gt 20) "smoothing $was, $($on.coloured) coloured pixels in '$($on.text)'"
Check 'S with font smoothing off the row''s text has no coloured pixel' ($off -and $off.width -gt 20 -and $off.coloured -eq 0) "$($off.coloured) coloured pixels, text $($off.width) px wide"

Case 'H a Chinese menu keeps the Han face'
Pf settings set language zh-CN | Out-Null
Start-Sleep -Seconds 3
$z = F2TrayRow 'fb258-tray-zh'
$zh = [Fb258]::Width('Microsoft YaHei UI', $z.px, $z.text)
$zo = [Fb258]::Width($face, $z.px, $z.text)
Check 'H the text of a Chinese row is as wide as Microsoft YaHei UI draws it' ($z -and [math]::Abs($z.width - $zh) -le 2) "'$($z.text)' $($z.width) px in the menu; Microsoft YaHei UI draws it $zh px wide, '$face' with its fallback $zo px; log:$($z.look)"

Case 'end'
F2Esc
PfQuit
$null = [Fb258]::MenuQuality($quality)
