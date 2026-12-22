# A title row filled by its tabs keeps 24 DIPs free before the chevron (feedback #286 point 7):
# in a narrow fence with many tabs the tabs took every press in the title row, and the 8 DIPs
# before the chevron were all that moved the fence. A strip that would leave less than 24 DIPs
# free now ends that much sooner (and scrolls); a strip that leaves them by itself is as before.
#   A  six tabs in a fence 280 DIPs wide: the title row is caption (it moves the fence) for 24
#      DIPs and more before the chevron's room
#   B  a real drag from the middle of that handle moves the fence, and tears no tab off
#   C  a press on a tab still shows that tab; the tab shown is whole in the strip
#   D  two tabs in a fence 420 DIPs wide: the strip starts at 8 DIPs and is not scrolled
# A and B fail on a build without the change. Works at 100 % and 150 %.
#   run.sh tests/fb286-tab-row-handle.ps1                  the checks, about 2 minutes
#   run.sh --var Part=R [--var Look=dark] ...              pictures and the recording for a clip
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

function Win($t) { $d = DumpOf $t; return $d }
function Shown($t) { $d = DumpOf $t; return "$($script:IdTitle[$d.active])" }
# The end of the row that the chevron (44 DIPs) and the view button's place before it (28, GitHub
# #310) take. --var RowEnd=44 for a build without that button.
if (-not (Get-Variable RowEnd -ErrorAction SilentlyContinue)) { $RowEnd = 72 }
$RowEnd = [int]$RowEnd
# How many px of the title row before that end move the fence: the run of caption that ends there,
# at the row's middle.
function HandlePx($t) {
  $d = DumpOf $t; $y = $d.t + (D 18); $n = 0
  for ($x = $d.r - (D $RowEnd) - 1; $x -gt $d.l + (D 8); $x--) { if ((NcHit $d.hwnd $x $y) -eq 2) { $n++ } else { break } }
  return $n
}
function Park() { ParkMouse (D 300) (D 650); Start-Sleep -Milliseconds 400 }

Case 'setup'
CloseWindows
Set-Culture en-US
[G]::SystemParametersInfoW(0x25, 1, [NullString]::Value, 3) | Out-Null
$zh = $Part -eq 'R'
$Six = if ($zh) { @('工作', '学习', '娱乐', '设计', '文档', '下载') } else { @('Alpha', 'Bravo', 'Charlie', 'Delta', 'Echo', 'Foxtrot') }
$Files = if ($zh) { @('周报.txt', '课程表.txt', '歌单.txt', '草图.txt', '合同.txt', '安装包.txt') } else { 1..6 | ForEach-Object { "th $_.txt" } }
foreach ($n in $Files) { DeskFile $n | Out-Null }
PfStart -Script (DumpScript 250) -Lang $(if ($zh) { 'zh-CN' } else { 'en' })
Pf settings set featureTips false | Out-Null
ClearFences | Out-Null
foreach ($t in $Six) { Pf fence create --title $t --rect "$(D 560),$(D 180),$(D 280),$(D 230)" | Out-Null; Start-Sleep -Milliseconds 300 }
Start-Sleep -Seconds 1
$i = 0; foreach ($t in $Six) { Pf item move "$PfDesk\$($Files[$i])" --to $t | Out-Null; $i++ }
foreach ($t in $Six[1..5]) { Pf fence merge $t --into $Six[0] | Out-Null; Start-Sleep -Milliseconds 300 }
Start-Sleep -Seconds 2
FenceIds
UxLook
Park
$d = Win $Six[0]
Check 'six tabs in a fence 280 DIPs wide' (@($d.tabs).Count -eq 6 -and [math]::Abs(($d.r - $d.l) - (D 280)) -le 2) "tabs: $(@($d.tabs) -join ','); width $($d.r - $d.l) px; rects: $(($d.rects | ForEach-Object { '{0:0.#}+{1:0.#}' -f $_[0], $_[1] }) -join ' ')"
$wins = VisFences

if ($Part -eq 'C') {
Case 'A the row keeps a handle before the chevron'
$px = HandlePx $Six[0]
Check 'A at least 24 DIPs before the chevron move the fence' ($px -ge (D 24) - 1) "$px px of caption before the chevron's room ($([math]::Round($px / $K, 1)) DIPs)"

Case 'B a drag from the handle moves the fence'
$d = Win $Six[0]
$hx = $d.r - (D $RowEnd) - (D 12); $hy = $d.t + (D 18)
[G]::MoveTo($hx, $hy); Start-Sleep -Milliseconds 500
MDown; Start-Sleep -Milliseconds 250
Glide $hx $hy ($hx + (D 150)) ($hy + (D 70)) 16 30; Start-Sleep -Milliseconds 400
Shot 'b-during-the-drag'
MUp; Start-Sleep -Milliseconds 1200
Park
$a = Win $Six[0]
Check 'B the fence moved with the pointer' ([math]::Abs(($a.l - $d.l) - (D 150)) -le (D 14) -and [math]::Abs(($a.t - $d.t) - (D 70)) -le (D 14)) "moved by $($a.l - $d.l),$($a.t - $d.t) px for a drag of $(D 150),$(D 70)"
Check 'B no tab was torn off and the order is the same' ((VisFences) -eq $wins -and (@($a.tabs) -join ',') -eq (@($d.tabs) -join ',')) "fence windows: $(VisFences) (before $wins); tabs: $(@($a.tabs) -join ',')"

Case 'C the tabs still take their clicks'
$d = Win $Six[0]
# A tab that is whole in the strip and is not the one shown.
$end = ($d.r - $d.l) / $K - $RowEnd - 24; $was = "$($script:IdTitle[$d.active])"; $pick = -1
for ($n = 0; $n -lt 6; $n++) { if ($d.rects[$n][0] -ge 8 -and $d.rects[$n][0] + $d.rects[$n][1] -le $end -and @($d.tabs)[$n] -ne $was) { $pick = $n; break } }
$px2 = [int]($d.l + $d.ox + ($d.rects[$pick][0] + $d.rects[$pick][1] / 2) * $K)
[G]::Click($px2, $d.t + $d.oy + (D 18)); Start-Sleep -Milliseconds 900
Park
Check 'C a click on a tab that is whole in the strip shows it' ($pick -ge 0 -and (Shown $Six[0]) -eq @($d.tabs)[$pick]) "clicked tab $pick ($(@($d.tabs)[$pick])); shown: $(Shown $Six[0]), before: $was"
# Ctrl+Tab three times: a tab that lay behind an end of the strip comes into it.
[G]::Click($px2, $d.t + $d.oy + (D 18)); Start-Sleep -Milliseconds 500
foreach ($n in 1..3) { Chord 0x11 0x09; Start-Sleep -Milliseconds 500 }
Park; Start-Sleep -Milliseconds 600
$d = Win $Six[0]; $ai = [array]::IndexOf(@($d.tabs), "$($script:IdTitle[$d.active])")
$right = $d.rects[$ai][0] + $d.rects[$ai][1]; $end = ($d.r - $d.l) / $K - $RowEnd
Check 'C the tab shown is whole before the handle' ($ai -ge 0 -and $d.rects[$ai][0] -ge 7.5 -and $right -le $end - 24 + 0.6) "shown: $($script:IdTitle[$d.active]) (tab $ai) from $('{0:0.#}' -f $d.rects[$ai][0]) to $('{0:0.#}' -f $right) DIPs; the strip's room ends at $('{0:0.#}' -f $end)"

Case 'D two tabs that fit are as before'
Pf fence create --title WideA --rect "$(D 120),$(D 480),$(D 420),$(D 200)" | Out-Null
Pf fence create --title WideB --rect "$(D 120),$(D 480),$(D 420),$(D 200)" | Out-Null
Start-Sleep -Seconds 1
Pf fence merge WideB --into WideA | Out-Null; Start-Sleep -Seconds 2
FenceIds; Park
$w = Win 'WideA'
Check 'D the strip starts at 8 DIPs and its two tabs keep their widths' (@($w.rects).Count -eq 2 -and [math]::Abs($w.rects[0][0] - 8) -lt 0.6) "rects: $(($w.rects | ForEach-Object { '{0:0.#}+{1:0.#}' -f $_[0], $_[1] }) -join ' ')"
$free = HandlePx 'WideA'
Check 'D the free part of its title row moves the fence' ($free -ge (D 100)) "$free px of caption before the chevron's room"
}

if ($Part -eq 'R') {
Case 'pictures and recording'
. C:\pf\kit\rec.ps1
$AnimWas = [Anim]::Get(); [Anim]::Set($true)
$d = Win $Six[0]
$hx = $d.r - (D $RowEnd) - (D 12); $hy = $d.t + (D 18)
# The pointer on the row's last 24 DIPs before the chevron: the chevron shows, the strip is cut.
[G]::MoveTo($hx, $hy); Start-Sleep -Milliseconds 1500
Crop 'row-pointer-on-it' ($d.l - (D 20)) ($d.t - (D 20)) (D 320) (D 110) | Out-Null
Log "MEASURE handle px: $(HandlePx $Six[0])"
Park; Start-Sleep -Milliseconds 800
Crop 'row-at-rest' ($d.l - (D 20)) ($d.t - (D 20)) (D 320) (D 110) | Out-Null
RecStart 'tab-row-handle' -X ($d.l - (D 60)) -Y ($d.t - (D 50)) -W (D 620) -H (D 420) -Fps 20
RecMark '六个标签占满了标题行，鼠标移到箭头前面'
[G]::MoveTo($hx - (D 60), $hy + (D 90)); Start-Sleep -Milliseconds 400
Glide ($hx - (D 60)) ($hy + (D 90)) $hx $hy 14 30; Start-Sleep -Milliseconds 1200
RecMark '在那里按住，向右下拖'
# (A press held still on a title row for 0.3 s and more is Windows' own wait in its move loop,
# which the kit's guard would take for a stall: the glide starts at once.)
MDown; Nap 200
Glide $hx $hy ($hx + (D 200)) ($hy + (D 90)) 24 35; Nap 800
RecMark '松开'
MUp; Start-Sleep -Milliseconds 1800
RecStop
[Anim]::Set($AnimWas)
Check 'recorded' $true "fence windows: $(VisFences) (before $wins)"
}
PfQuit
UxScaleBack