# The icons view: a drag that begins on the empty part of an icon's cell draws a selection
# rectangle (feedback #279 point 1, #291). The whole cell dragged its icon, so a fence full of
# icons had no place to begin a rectangle. What counts as the icon is what File Explorer's own
# desktop takes a press on (measured on Server 2025 at 100 % and 150 %, medium icons): a band as
# wide as the cell from 2 DIPs above the icon to the name, and the name's own text. The press
# itself still selects the icon wherever in the cell it lands, as in 列表 and 详细信息 (#218).
# A folder fence with eight files in two rows of four; on the second cell:
#   a click selects the icon at every place (both builds);
#   a drag to the fence's bottom right corner drags the file from the icon, from beside the icon
#   and from the name, and draws a rectangle that selects six icons from beside the name, from
#   under the name and from above the icon (on a build without the change: the file, each time).
# Works at 100 % and 150 %.
#   run.sh tests/fb291-cell-blank-drag.ps1                 the checks, about 2 minutes
#   run.sh --var Spacing=32 ...                            the same with the fence's 图标间距 at its
#                                                          largest (a cell of 112 x 120 DIPs)
#   run.sh --var Form=desk ...                             for a build of the other form (branch
#                                                          ux-choices-4b: the icon with 4 DIPs around it
#                                                          and the name's own text count as the icon),
#                                                          where a drag from beside the icon draws a
#                                                          rectangle too
#   run.sh --var Part=R [--var Look=dark] ...              the recording for a before / after clip:
#                                                          a drag from beside the name, then one from
#                                                          between two icons
trap { PfTrap $_; continue }
if (-not (Get-Variable Part -ErrorAction SilentlyContinue)) { $Part = 'C' }
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class UxScr {
  [StructLayout(LayoutKind.Sequential)] public struct PT { public int X, Y; }
  [DllImport("user32.dll")] static extern IntPtr MonitorFromPoint(PT p, uint f);
  [DllImport("shcore.dll")] static extern int GetDpiForMonitor(IntPtr m, int t, out uint x, out uint y);
  // The primary monitor's scale now, as a factor (1.5 at 150 %).
  public static double K() { uint x, y; GetDpiForMonitor(MonitorFromPoint(new PT(), 1), 0, out x, out y); return x / 96.0; }
}
'@
# Under tests/free-placement.sh, --var Scale=150 asks for a session of 2400x1350 at 150 % first
# (UxScaleBack at the end asks for 1600x900 at 100 % again). Every length below is in DIPs times
# the scale the monitor has, so the steps also run as they are on a box that is at 150 %.
if (-not (Get-Variable Scale -ErrorAction SilentlyContinue)) { $Scale = 100 }
if ([int]$Scale -ne 100) {
  Set-Content C:\pf\resize-want.txt "$([int](1600 * [int]$Scale / 100))x$([int](900 * [int]$Scale / 100))@$Scale" -Encoding ASCII
  for ($k = 0; $k -lt 150 -and (Test-Path C:\pf\resize-want.txt); $k++) { Start-Sleep -Seconds 1 }
  Start-Sleep -Seconds 6
}
function UxScaleBack() {
  if ([int]$Scale -eq 100) { return }
  Set-Content C:\pf\resize-want.txt '1600x900' -Encoding ASCII
  for ($k = 0; $k -lt 150 -and (Test-Path C:\pf\resize-want.txt); $k++) { Start-Sleep -Seconds 1 }
}
$K = [UxScr]::K()
function D($v) { return [int][math]::Round($v * $K) }
# The look for pictures: --var Look=dark gives PecoFence's dark theme over Windows' dark wallpaper.
if (-not (Get-Variable Look -ErrorAction SilentlyContinue)) { $Look = '' }
if (-not (Get-Variable Form -ErrorAction SilentlyContinue)) { $Form = 'explorer' }
if (-not (Get-Variable Spacing -ErrorAction SilentlyContinue)) { $Spacing = 0 }
$Spacing = [int]$Spacing
# A cell's width in DIPs: 80 at the default 图标间距, which adds its number.
$CellW = 80 + $Spacing
function UxLook() {
  if ($Look -eq 'dark') {
    [G]::SystemParametersInfoW(0x14, 0, 'C:\Windows\Web\Wallpaper\Windows\img19.jpg', 3) | Out-Null
    Start-Sleep -Seconds 2
    Pf settings set theme dark | Out-Null
    Start-Sleep -Seconds 4
  } elseif ($Look -eq 'light') {
    Pf settings set theme light | Out-Null
    Start-Sleep -Seconds 3
  }
}

function Sel() { $w = DumpOf $T; return "$(DumpVal $w 'selected')" }

Case 'setup'
CloseWindows
if ($Part -ne 'R') { GreyWallpaper }
$Dir = 'C:\pf\cells291'
Remove-Item $Dir -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $Dir | Out-Null
$zh = $Part -eq 'R'
$T = if ($zh) { '文件' } else { 'Cells291' }
$Names = if ($zh) { @('报告.txt', '预算.txt', '照片.txt', '笔记.txt', '合同.txt', '清单.txt', '日程.txt', '方案.txt') } else { @('ca.txt', 'cb.txt', 'cc.txt', 'cd.txt', 'ce.txt', 'cf.txt', 'cg.txt', 'ch.txt') }
foreach ($n in $Names) { Set-Content -LiteralPath "$Dir\$n" -Value 'x' -Encoding ASCII }
[G]::SystemParametersInfoW(0x25, 1, [NullString]::Value, 3) | Out-Null
PfStart -Script (DumpScript 250 10) -Lang $(if ($zh) { 'zh-CN' } else { 'en' })
Start-Sleep -Seconds 4
Pf settings set featureTips false | Out-Null
ClearFences | Out-Null
Pf fence create --portal $Dir --title $T --rect "$(D 400),$(D 160),$(D (4 * $CellW + 24)),$(D 330)" | Out-Null
Pf fence set $T sort name | Out-Null
if ($Spacing -ne 0) {
  Pf fence set $T spacingPx $Spacing | Out-Null; Start-Sleep -Milliseconds 800
  Pf fence resize $T --w (D (4 * $CellW + 24)) --h (D 330) | Out-Null
}
Start-Sleep -Seconds 2
UxLook
$f = FenceGet $T; $wr = $f.windowRect
$cols = if ($f.fit -and $f.fit.columns) { [int]$f.fit.columns } else { [math]::Max(1, [math]::Floor($wr.w / (D $CellW))) }
$pitch = $wr.w / $cols
Check 'eight icons in rows of four' ($cols -eq 4 -and @(PfJson item list --fence $T).Count -eq 8) "columns $cols, pitch $pitch px, window $($wr.x),$($wr.y) $($wr.w)x$($wr.h)"
# The second cell: its left edge, its top (36 DIPs of title row and 8 above the first row), its
# middle. A cell is 80 x 96 DIPs: 8 above the icon, the icon 48, 4, two name lines of 16, 4
# (图标间距 adds its number to the width and three quarters of it under the name).
$cx = $wr.x + $pitch; $cy = $wr.y + (D 44); $mid = [int]($cx + $pitch / 2)
$left = [int]($cx + ($pitch - (D $CellW)) / 2)
$endX = $wr.x + $wr.w - (D 14); $endY = $wr.y + $wr.h - (D 14)
$blankX = $wr.x + (D 40); $blankY = $wr.y + $wr.h - (D 20)
# place, x, y, what a drag from there does on a build with the change
$pts = @(
  @('the icon', $mid, ($cy + (D 32)), 'file'),
  @('beside the icon', ($left + (D 5)), ($cy + (D 32)), $(if ($Form -eq 'desk') { 'rectangle' } else { 'file' })),
  @('the name', $mid, ($cy + (D 68)), 'file'),
  @('beside the name', ($left + (D 5)), ($cy + (D 68)), 'rectangle'),
  @('under the name', $mid, ($cy + (D 84)), 'rectangle'),
  @('above the icon', $mid, ($cy + (D 3)), 'rectangle')
)

if ($Part -eq 'C') {
Case 'clicks and drags on the second cell'
foreach ($p in $pts) {
  [G]::Click($blankX, $blankY); Start-Sleep -Milliseconds 500
  [G]::Click($p[1], $p[2]); Start-Sleep -Milliseconds 700
  $click = Sel
  Check "a click on $($p[0]) selects the icon" ($click -eq '1') "selected=$click at $($p[1]),$($p[2])"
  [G]::Click($blankX, $blankY); Start-Sleep -Milliseconds 500
  [G]::MoveTo($p[1], $p[2]); Start-Sleep -Milliseconds 200
  MDown; Start-Sleep -Milliseconds 300
  Glide $p[1] $p[2] $endX $endY 14 30; Start-Sleep -Milliseconds 400
  Shot "drag-from-$($p[0] -replace '\W+', '-')"
  MUp; Start-Sleep -Milliseconds 700
  $drag = Sel
  [G]::Press(0x1B); Start-Sleep -Milliseconds 300
  if ($p[3] -eq 'rectangle') {
    Check "a drag from $($p[0]) draws a rectangle: six icons are selected" ($drag -eq '6') "selected=$drag"
  } else {
    Check "a drag from $($p[0]) drags the file: one icon stays selected" ($drag -eq '1') "selected=$drag"
  }
}
[G]::Click($blankX, $blankY); Start-Sleep -Milliseconds 500
Check 'the eight files are where they were' (@(Get-ChildItem $Dir).Count -eq 8) "files: $(@(Get-ChildItem $Dir | ForEach-Object Name) -join ', ')"
Check 'the log says that a rectangle began in a cell' (@(PfLogAll | Where-Object { $_ -match 'drag from the empty part of a row.*icons_view=true|icons_view=true.*drag from the empty part of a row' }).Count -ge 3) ''
}

if ($Part -eq 'R') {
Case 'recording'
. C:\pf\kit\rec.ps1
$AnimWas = [Anim]::Get(); [Anim]::Set($true)
[G]::Click($blankX, $blankY); Start-Sleep -Milliseconds 500
ParkMouse ($wr.x - (D 60)) ($wr.y + (D 200))
$p = $pts[3]; $q = $pts[1]
RecStart 'cell-blank-drag' -X ($wr.x - (D 40)) -Y ($wr.y - (D 30)) -W (D (4 * $CellW + 110)) -H (D 400) -Fps 20
RecMark '鼠标移到一个名称左边的空白处'
Glide ($wr.x - (D 30)) ($wr.y + (D 200)) $p[1] $p[2] 16 30; Start-Sleep -Milliseconds 350
RecMark '按住，向右下拖'
MDown; Start-Sleep -Milliseconds 500
Glide $p[1] $p[2] $endX $endY 24 35; Start-Sleep -Milliseconds 900
RecMark '松开'
MUp; Start-Sleep -Milliseconds 1500
RecMark '点一下栅栏下面的空白处，再移到两个图标之间'
Glide $endX $endY $blankX $blankY 14 30; Start-Sleep -Milliseconds 200
[G]::Click($blankX, $blankY); Start-Sleep -Milliseconds 500
Glide $blankX $blankY $q[1] $q[2] 16 30; Start-Sleep -Milliseconds 350
RecMark '从两个图标之间按住，向右下拖'
MDown; Start-Sleep -Milliseconds 500
Glide $q[1] $q[2] $endX $endY 24 35; Start-Sleep -Milliseconds 900
RecMark '松开'
MUp; Start-Sleep -Milliseconds 1500
RecStop
[G]::Press(0x1B); Start-Sleep -Milliseconds 300
[Anim]::Set($AnimWas)
Check 'recorded' $true "selected=$(Sel)"
}
Pf fence delete $T | Out-Null
PfQuit
Remove-Item $Dir -Recurse -Force -ErrorAction SilentlyContinue
UxScaleBack
