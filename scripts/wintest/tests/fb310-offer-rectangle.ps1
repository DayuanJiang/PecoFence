# Feedback #310: "a rectangle dragged on the desktop mostly brings no 新建栅栏 button". From 0.5.2 to
# 0.5.5 the buttons came only for a rectangle the smallest fence fits in (160 x 128 DIPs), and a
# rectangle a row of icons high, a little under 128, brought nothing. Now a rectangle as long as the
# smallest fence one way and at least half of it the other way (a row or a column of icons) brings
# them, and the rectangle and the fence grow to the smallest fence, away from the corner where the
# drag began; a drag by habit (100 x 100) still brings nothing.
#   A  a row (400 x 110): the buttons, the fence 400 x 128 with its top-left corner where the drag began
#   B  a drag by habit (100 x 100) and two rectangles under half the smallest fence one way: nothing
#   C  a rectangle a fence fits in (300 x 200): the fence as drawn
#   D  a row right over a fence, where the smallest fence would reach into it: nothing, the log says why
#   E  a column (100 x 300): the fence 160 x 300
#   F  a row drawn from its bottom-right corner to its top-left: the bottom-right corner stays
#   G  rows and columns drawn from the other corners: the corner where the drag began stays
#   H  Ctrl+Z after the fence was made takes it away again
#   J  a row that ends 10 over the taskbar: the added part comes back into the work area, and the
#      pale rectangle stands where the fence is made, the snapping gap over the taskbar
#   I  a row whose added part would lie over an icon that is in no fence: over an icon of the
#      desktop fence arranged like the desktop no buttons come (--var Rec=<name> records this one);
#      with Windows' own icons shown, whose places are Explorer's, the fence is made over the icon
#   R  (--var Part=R, a 3840x2160 session at 175 %) the 28 rectangles of the report: buttons for 20
#      (9 on 0.5.5)
# Sizes are DIPs; the steps read the screen's scale. --var Rec=<name> records parts A to C.
. C:\pf\kit\rec.ps1
Add-Type @'
using System;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
public static class Mo {
  delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc f, IntPtr l);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
  static string Cls(IntPtr h) { var s = new StringBuilder(256); GetClassNameW(h, s, 256); return s.ToString(); }
  public static IntPtr Vis(string cls) {
    IntPtr found = IntPtr.Zero;
    EnumProc cb = (h, l) => { if (IsWindowVisible(h) && Cls(h) == cls) { found = h; return false; } return true; };
    EnumWindows(cb, IntPtr.Zero); GC.KeepAlive(cb);
    return found;
  }
  public static int WaitVis(string cls, int ms) { var sw = Stopwatch.StartNew(); while (sw.ElapsedMilliseconds < ms) { if (Vis(cls) != IntPtr.Zero) return (int)sw.ElapsedMilliseconds; Thread.Sleep(5); } return -1; }
  public static int WaitGone(string cls, int ms) { var sw = Stopwatch.StartNew(); while (sw.ElapsedMilliseconds < ms) { if (Vis(cls) == IntPtr.Zero) return (int)sw.ElapsedMilliseconds; Thread.Sleep(5); } return -1; }
}
'@
$OFFER = 'PecoFence.MarqueeOffer'
function Marq($x0, $y0, $x1, $y1) {
  [G]::MoveTo($x0, $y0); Start-Sleep -Milliseconds 150
  MDown; Start-Sleep -Milliseconds 70
  Glide $x0 $y0 $x1 $y1 16 22
  Start-Sleep -Milliseconds 80
  MUp
}
function EscOffer() { [G]::Press(0x1B); [void][Mo]::WaitGone($OFFER, 1500); Start-Sleep -Milliseconds 250 }
function Made() { return @(@(PfJson fence list) | Where-Object { $_ -and $_.kind -ne 'inbox' -and $_.title -ne 'Below' }) }
function Unmake() { foreach ($f in Made) { Pf fence delete $f.id | Out-Null }; Start-Sleep -Milliseconds 700 }
# Draws x0,y0 to x1,y1 (DIPs), clicks 新建栅栏 when the buttons come, and gives the new fence's rectangle in DIPs ("none" without buttons).
function DrawFence($x0, $y0, $x1, $y1) {
  Marq (D $x0) (D $y0) (D $x1) (D $y1)
  if ([Mo]::WaitVis($OFFER, 900) -lt 0) { return 'none' }
  Start-Sleep -Milliseconds 900
  $or = Rect ([Mo]::Vis($OFFER))
  [G]::Click($or.R - (D 40), [int](($or.T + $or.B) / 2)); Start-Sleep -Milliseconds 1400
  [G]::Press(0x0D); Start-Sleep -Milliseconds 800
  $f = Made | Select-Object -First 1
  if (-not $f) { return 'buttons, no fence' }
  $wr = (FenceGet $f.id).windowRect
  return "$([int][math]::Round($wr.x / $S)),$([int][math]::Round($wr.y / $S)) $([int][math]::Round($wr.w / $S))x$([int][math]::Round($wr.h / $S))"
}
function RecOn($name, $x, $y, $w, $h) { if ($Rec) { RecStart "$name-$Rec" -X $x -Y $y -W $w -H $h -Fps 20 -InMemory; Start-Sleep -Milliseconds 400 } }
function RecStep($text) { if ($Rec) { RecMark $text } }
function RecOff() { if ($Rec) { Start-Sleep -Milliseconds 600; RecStop } }

PfStart
Start-Sleep -Seconds 5
$dpi = [int](@(PfJson monitor list) | Where-Object { $_.primary } | Select-Object -First 1).dpi
if ($dpi -lt 96) { $dpi = 96 }
$S = $dpi / 96.0
function D($v) { return [int][math]::Round($v * $S) }
$b = [Windows.Forms.Screen]::PrimaryScreen.Bounds
[void](ClearFences)
Pf fence set inbox desktopLayout false | Out-Null
Pf fence move inbox --x ($b.Width - (D 300)) --y (D 40) | Out-Null
Pf fence resize inbox --w (D 280) --h (D 300) | Out-Null
Start-Sleep -Seconds 1
# The work area in DIPs: on a screen of 1600 x 900 at 150 % it is 1067 x 552, and a point at
# 600 DIPs down is on the taskbar (release test of 0.5.6: the drag of part F and the row of
# part I began there, and no rectangle came).
$WorkB = [int]([Windows.Forms.Screen]::PrimaryScreen.WorkingArea.Bottom / $S)
[G]::Click((D 250), (D ([math]::Min(620, $WorkB - 40)))); Start-Sleep -Milliseconds 500
if (-not $Part) { $Part = 'ABCDEFGHIJ' }
Log "scale $S (dpi $dpi), screen $($b.Width) x $($b.Height)"

if ($Part -match 'A') {
  Case 'A a row of icons'
  RecOn 'offer' (D 240) (D 140) (D 620) (D 380)
  RecStep '拖出一个一行图标高的矩形（400 × 110）'
  Marq (D 300) (D 200) (D 700) (D 310)
  $shown = [Mo]::WaitVis($OFFER, 900)
  Start-Sleep -Milliseconds 1600
  Shot 'A-row-released'
  $got = 'none'
  if ($shown -ge 0) {
    RecStep '点「新建栅栏」'
    $or = Rect ([Mo]::Vis($OFFER))
    [G]::Click($or.R - (D 40), [int](($or.T + $or.B) / 2)); Start-Sleep -Milliseconds 1400
    [G]::Press(0x0D); Start-Sleep -Milliseconds 900
    $f = Made | Select-Object -First 1
    if ($f) { $wr = (FenceGet $f.id).windowRect; $got = "$([int][math]::Round($wr.x / $S)),$([int][math]::Round($wr.y / $S)) $([int][math]::Round($wr.w / $S))x$([int][math]::Round($wr.h / $S))" }
  } else { RecStep '没有出现按钮'; Start-Sleep -Milliseconds 1200 }
  Check 'A a rectangle 400 x 110 brings the buttons, and the fence is 400 x 128 from the corner where the drag began' ($got -eq '300,200 400x128') "buttons after $shown ms; fence $got"
  Unmake
}
if ($Part -match 'B') {
  Case 'B drags that mean no fence'
  $seen = @()
  RecStep '随手拖一个小矩形（100 × 100）'
  foreach ($wh in @(@(100, 100), @(79, 200), @(300, 63))) {
    Marq (D 300) (D 200) (D (300 + $wh[0])) (D (200 + $wh[1]))
    $seen += "$($wh[0])x$($wh[1]):$([Mo]::WaitVis($OFFER, 800) -ge 0)"
    if ($wh[0] -eq 100) { Start-Sleep -Milliseconds 900 }
    EscOffer
  }
  Check 'B a drag by habit and rectangles under half the smallest fence one way bring no buttons' (($seen -join ' ') -eq '100x100:False 79x200:False 300x63:False') ($seen -join ' ')
}
if ($Part -match 'C') {
  Case 'C a rectangle a fence fits in'
  RecStep '拖一个放得下栅栏的矩形（300 × 200）'
  $got = DrawFence 300 200 600 400
  RecOff
  Check 'C a rectangle 300 x 200 gives the fence as drawn' ($got -eq '300,200 300x200') "fence $got"
  Unmake
}
if ($Part -match 'D') {
  Case 'D a row right over a fence'
  Pf fence create --title 'Below' --rect "$(D 300),$(D 320),$(D 400),$(D 160)" | Out-Null
  Start-Sleep -Seconds 2
  $n0 = LogCount 'the fence it offers .*fence_in_the_way=true'
  Marq (D 300) (D 200) (D 700) (D 300)
  $shown = [Mo]::WaitVis($OFFER, 900)
  EscOffer
  Check 'D the smallest fence would reach into the fence below: no buttons, and the log says why' ($shown -lt 0 -and (LogCount 'the fence it offers .*fence_in_the_way=true') -gt $n0) "buttons after $shown ms; log lines $((LogCount 'the fence it offers .*fence_in_the_way=true') - $n0)"
  Pf fence delete Below | Out-Null; Start-Sleep -Milliseconds 700
}
if ($Part -match 'E') {
  Case 'E a column of icons'
  $got = DrawFence 300 200 400 500
  Check 'E a rectangle 100 x 300 gives a fence 160 x 300' ($got -eq '300,200 160x300') "fence $got"
  Unmake
}
if ($Part -match 'F') {
  Case 'F drawn towards the top left'
  # From 1000,600, or 30 DIPs over the work area's lower edge where the screen ends before that
  # (farther from it than a fence is pulled to the gap).
  $fy = [math]::Min(600, $WorkB - 30)
  $got = DrawFence 1000 $fy 700 ($fy - 90)
  Check 'F a row drawn from its bottom-right corner keeps that corner: the fence is 300 x 128 above it' ($got -eq "700,$($fy - 128) 300x128") "fence $got, drawn from 1000,$fy"
  Unmake
}
if ($Part -match 'R') {
  Case 'R the rectangles of the report'
  $rects = @(
  @(2029, 1140, 2238, 1298, 0),
  @(2534, 1074, 3016, 1221, 0),
  @(2417, 1162, 2735, 1240, 0),
  @(2523, 1092, 2922, 1232, 0),
  @(2477, 1056, 3087, 1289, 1),
  @(2533, 1036, 2740, 1125, 0),
  @(2461, 966, 3013, 1287, 1),
  @(2580, 1071, 2821, 1212, 0),
  @(2400, 877, 2963, 1163, 1),
  @(1778, 1127, 2074, 1339, 0),
  @(2151, 1122, 2483, 1357, 1),
  @(2113, 1121, 2648, 1253, 0),
  @(2260, 1102, 2707, 1229, 0),
  @(2290, 1106, 2762, 1293, 0),
  @(2403, 1135, 2920, 1392, 1),
  @(2247, 1102, 2463, 1198, 0),
  @(2211, 1081, 2460, 1233, 0),
  @(2334, 1106, 2874, 1209, 0),
  @(2633, 1051, 3022, 1191, 0),
  @(2068, 1191, 2484, 1431, 1),
  @(2265, 1170, 2598, 1323, 0),
  @(1811, 1046, 2341, 1298, 1),
  @(716, 1170, 1220, 1346, 0),
  @(711, 1135, 1381, 1416, 1),
  @(634, 1282, 965, 1364, 0),
  @(515, 1152, 1138, 1354, 0),
  @(627, 1101, 1048, 1316, 0),
  @(618, 1116, 1129, 1374, 1)
  )
  $got = 0; $list = @()
  foreach ($r in $rects) {
    Marq $r[0] $r[1] $r[2] $r[3]
    $shown = ([Mo]::WaitVis($OFFER, 900) -ge 0)
    if ($shown) { $got++ }
    $list += "$($r[2] - $r[0])x$($r[3] - $r[1]):$([int]$shown)"
    EscOffer
  }
  Check 'R the buttons come for 20 of the report''s 28 rectangles (9 on 0.5.5)' ($got -eq 20) "buttons for $got; $($list -join ' ')"
}
# ---- added parts G H I
if ($Part -match 'G') {
  Case 'G a drag begun at each of the other corners'
  $got = DrawFence 700 200 300 310
  Check 'G a row drawn from its top-right corner keeps that corner: the fence is 400 x 128 below it' ($got -eq '300,200 400x128') "fence $got"
  Unmake
  $got = DrawFence 300 310 700 200
  Check 'G a row drawn from its bottom-left corner keeps that corner: the fence is 400 x 128 above it' ($got -eq '300,182 400x128') "fence $got"
  Unmake
  $got = DrawFence 400 200 300 500
  Check 'G a column drawn from its top-right corner keeps that corner: the fence is 160 x 300 to its left' ($got -eq '240,200 160x300') "fence $got"
  Unmake
  $got = DrawFence 300 500 400 200
  Check 'G a column drawn from its bottom-left corner keeps that corner: the fence is 160 x 300 to its right' ($got -eq '300,200 160x300') "fence $got"
  Unmake
}
if ($Part -match 'H') {
  Case 'H Ctrl+Z after the fence was made'
  $got = DrawFence 300 200 700 310
  $n1 = @(Made).Count
  Chord 0x11 0x5A; Start-Sleep -Milliseconds 1500
  $n2 = @(Made).Count
  $left = "buttons=$([Mo]::Vis($OFFER) -ne [IntPtr]::Zero)"
  Shot 'H-after-ctrl-z'
  Check 'H Ctrl+Z takes the fence that grew to 400 x 128 away again, and no button comes back' ($got -eq '300,200 400x128' -and $n1 -eq 1 -and $n2 -eq 0 -and [Mo]::Vis($OFFER) -eq [IntPtr]::Zero) "fence $got; fences before Ctrl+Z $n1, after $n2; $left"
  Unmake
}
if ($Part -match 'J') {
  Case 'J a row next to the taskbar'
  # A row 400 x 80 that ends 10 over the taskbar, drawn downwards: the smallest fence would reach
  # under the taskbar, so the added part comes back into the work area, and the pale rectangle
  # stands where the fence is made, the snapping gap (8) over the taskbar.
  $wa = [Windows.Forms.Screen]::PrimaryScreen.WorkingArea
  Marq (D 300) ($wa.Bottom - (D 90)) (D 700) ($wa.Bottom - (D 10))
  $shown = [Mo]::WaitVis($OFFER, 900)
  Start-Sleep -Milliseconds 900
  Shot 'J-taskbar-released'
  $l = @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'marquee offer shown' }) | Select-Object -Last 1
  $pale = 'none'
  if ($shown -ge 0 -and $l -match 'rect=RECT \{ left: (-?\d+), top: (-?\d+), right: (-?\d+), bottom: (-?\d+) \}') { $pale = "$($Matches[1]),$($Matches[2]) $([int]$Matches[3] - [int]$Matches[1])x$([int]$Matches[4] - [int]$Matches[2])" }
  $got = 'no buttons'
  if ($shown -ge 0) {
    $or = Rect ([Mo]::Vis($OFFER))
    [G]::Click($or.R - (D 40), [int](($or.T + $or.B) / 2)); Start-Sleep -Milliseconds 1400
    [G]::Press(0x0D); Start-Sleep -Milliseconds 900
    $f = Made | Select-Object -First 1
    $got = 'buttons, no fence'
    if ($f) { $wr = (FenceGet $f.id).windowRect; $got = "$($wr.x),$($wr.y) $($wr.w)x$($wr.h)" }
  }
  $want = "$(D 300),$($wa.Bottom - (D 8) - (D 128)) $(D 400)x$(D 128)"
  Check 'J a row that ends 10 over the taskbar: the fence is 400 x 128 inside the work area, where the pale rectangle stood' ($got -eq $want -and $pale -eq $got) "work area ends at y=$($wa.Bottom); pale rectangle $pale; fence $got (px); wanted $want"
  Unmake
}
if ($Part -match 'I') {
  Case 'I the added part would lie over an icon that is in no fence'
  . C:\pf\kit\deskicons.ps1
  # Windows' own icons show (PecoFence does not hide them), the lowest one of the first column.
  Pf settings set hideRealIcons false | Out-Null; Start-Sleep -Seconds 5
  $icons = @([DeskIcons]::List())
  Log "I Windows' icons: $($icons -join ' ; '); spacing $([DeskIcons]::Spacing())"
  $low = @($icons | ForEach-Object { $p = $_ -split '\|'; [pscustomobject]@{ name = $p[0]; x = [int]$p[1]; y = [int]$p[2] } } | Where-Object { $_.x -lt (D 60) } | Sort-Object y) | Select-Object -Last 1
  $bottom = $low.y + (D 90)
  # The row goes under that icon: 110 DIPs of bare desktop are needed there. Where the first
  # column is full (ten icons on a screen of 1600 x 900 at 150 % fill two columns of five), a
  # new file starts a column of its own, and the row goes under it.
  $probe = Join-Path $PfDesk 'pf offer probe.txt'
  if ($bottom + (D 110) -gt (D $WorkB)) {
    Set-Content -LiteralPath $probe 'x'; Start-Sleep -Seconds 4
    $icons = @([DeskIcons]::List())
    $all = @($icons | ForEach-Object { $p = $_ -split '\|'; [pscustomobject]@{ name = $p[0]; x = [int]$p[1]; y = [int]$p[2] } })
    $last = ($all | Measure-Object x -Maximum).Maximum
    $low = @($all | Where-Object { $_.x -eq $last } | Sort-Object y) | Select-Object -Last 1
    $bottom = $low.y + (D 90)
    Log "I the first column has no room under it: with a new file the icons are $($icons -join ' ; ')"
  }
  # The row begins left of an icon of the first column, as before; under an icon of a later
  # column just inside its cell, clear of the column before it.
  $ix = if ($low.x -lt (D 60)) { D 10 } else { $low.x + (D 2) }
  Log "I the icon the row goes under: $($low.name) at $($low.x),$($low.y); its cell ends near y=$bottom; the row begins at x=$ix; the work area ends at $(D $WorkB)"
  # A row 80 high that begins 20 under the icon, drawn from its bottom-left corner: the smallest
  # fence reaches 28 over the icon's cell.
  $n0 = LogCount 'the fence it offers'
  Marq $ix ($bottom + (D 100)) ($ix + (D 400)) ($bottom + (D 20))
  $shown = [Mo]::WaitVis($OFFER, 900)
  Start-Sleep -Milliseconds 900
  Shot 'I1-windows-icons-released'
  $line = @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'the fence it offers|selected icons; no new fence' }) | Select-Object -Last 1
  $got = 'no click'
  if ($shown -ge 0) {
    $or = Rect ([Mo]::Vis($OFFER))
    [G]::Click($or.R - (D 40), [int](($or.T + $or.B) / 2)); Start-Sleep -Milliseconds 1400
    [G]::Press(0x0D); Start-Sleep -Milliseconds 900
    $f = Made | Select-Object -First 1
    if ($f) { $wr = (FenceGet $f.id).windowRect; $got = "$($wr.x),$($wr.y) $($wr.w)x$($wr.h)" }
    Shot 'I1-windows-icons-fence'
  }
  $after = @([DeskIcons]::List()) -join ' ; '
  Log "OBS I1 Windows' icons shown: buttons after $shown ms; fence $got (px); icon cell ends near y=$bottom; log: $($line -replace '^\S+\s+\S+\s+\S+\s+', ''); icons after: $after"
  Check 'I with Windows'' icons shown the buttons come, the fence is made over the icon, and Windows'' icons stay where they were' ($shown -ge 0 -and $got -match '^-?\d+,' -and $after -eq ($icons -join ' ; ')) "buttons after $shown ms; fence $got (px); the icon's cell ends near y=$bottom"
  Unmake
  EscOffer
  # 「桌面」 arranged like the desktop: PecoFence draws the icons at Windows' places.
  Pf settings set hideRealIcons true | Out-Null; Start-Sleep -Seconds 3
  Pf fence set inbox desktopLayout true | Out-Null; Start-Sleep -Seconds 4
  $cells0 = ((FenceGet inbox).desktopCells | ConvertTo-Json -Compress)
  Shot 'I2-arranged-before'
  RecOn 'icon' 0 ($bottom - (D 220)) (D 600) (D 400)
  RecStep '在图标正下方拖出一行高的矩形（400 × 80），从左下角拖到右上角'
  Marq $ix ($bottom + (D 100)) ($ix + (D 400)) ($bottom + (D 20))
  $shown = [Mo]::WaitVis($OFFER, 900)
  Start-Sleep -Milliseconds 900
  Shot 'I2-arranged-released'
  if ($shown -ge 0) { RecStep '点「新建栅栏」' } else { RecStep '没有出现按钮' }
  $line = @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'the fence it offers|icons selected on the desktop' }) | Select-Object -Last 1
  $got = 'no click'
  if ($shown -ge 0) {
    $or = Rect ([Mo]::Vis($OFFER))
    [G]::Click($or.R - (D 40), [int](($or.T + $or.B) / 2)); Start-Sleep -Milliseconds 1400
    [G]::Press(0x0D); Start-Sleep -Milliseconds 1500
    $f = Made | Select-Object -First 1
    if ($f) { $wr = (FenceGet $f.id).windowRect; $got = "$($wr.x),$($wr.y) $($wr.w)x$($wr.h)" }
    Shot 'I2-arranged-fence'
  }
  RecOff
  $cells1 = ((FenceGet inbox).desktopCells | ConvertTo-Json -Compress)
  Log "OBS I2 arranged like the desktop: buttons after $shown ms; fence $got (px); log: $($line -replace '^\S+\s+\S+\s+\S+\s+', ''); cells before: $cells0; after: $cells1"
  Check 'I with the desktop fence arranged like the desktop no buttons come where the added part would lie on an icon, the icons keep their cells, and the log says why' ($shown -lt 0 -and $got -eq 'no click' -and $cells0 -eq $cells1 -and $line -match 'icon_in_the_way=true') "buttons after $shown ms; fence $got (px); cells before $cells0; after $cells1; log: $($line -replace '^\S+\s+\S+\s+\S+\s+', '')"
  Unmake
  EscOffer
  Pf fence set inbox desktopLayout false | Out-Null; Start-Sleep -Seconds 2
  Remove-Item -LiteralPath $probe -ErrorAction SilentlyContinue
}
Case 'cleanup'
[void](ClearFences)
