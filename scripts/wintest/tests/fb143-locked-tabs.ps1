# 「锁定位置和大小」 also holds the tabs (feedback #143 point 1): with 悬停切换标签页 and 悬停展开 on,
# a click on a tab that moves a little reordered the tabs or tore one off as a fence of its own,
# in a locked fence too. A locked fence now keeps its tabs: a drag on a tab neither reorders nor
# tears it off, its release is a click, and the tab's menu still splits a tab out.
#   A  not locked: a drag along the row moves the tab (as before)
#   B  locked: the same drag leaves the order, the pressed tab is the one shown
#   C  locked: a drag 80 DIPs down off the row tears nothing off
#   D  locked: the tab menu's "Detach into its own fence" still splits the tab out
#   E  not locked again: the drag down tears the tab off (as before)
# B and C fail on a build without the change. Works at 100 % and 150 %.
#   run.sh tests/fb143-locked-tabs.ps1                     the checks, about 2 minutes
#   run.sh --var Part=R [--var Look=dark] ...              the recording for a before / after clip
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

# Three fences as tabs of one window. $H is the fence the others were merged into: the lock is
# its own, and it is never split out here, so the window is always found by it.
$zh = $Part -eq 'R'
$H = if ($zh) { '工作' } else { 'Two' }
$Others = if ($zh) { @('学习', '娱乐') } else { @('One', 'Three') }
function Order() { return (@((DumpOf $H).tabs) -join ',') }
function Shown() { $d = DumpOf $H; return "$($script:IdTitle[$d.active])" }
# The last tab of the row that is not $H.
function LastOther() { return @(@((DumpOf $H).tabs) | Where-Object { $_ -ne $H })[-1] }
# The middle of a tab's pill on screen.
function Pill($name) { $d = DumpOf $H; $i = [array]::IndexOf(@($d.tabs), $name); return @([int]($d.l + $d.ox + ($d.rects[$i][0] + $d.rects[$i][1] / 2) * $K), [int]($d.t + $d.oy + 18 * $K)) }
# A press on the pill of $name, a glide by dx, dy (DIPs), a release.
function DragPill($name, $dx, $dy) {
  $p = Pill $name
  [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 300
  MDown; Nap 250
  Glide $p[0] $p[1] ($p[0] + (D $dx)) ($p[1] + (D $dy)) 16 30; Nap 500
  MUp; Start-Sleep -Milliseconds 900
}
function Park() { ParkMouse (D 300) (D 600); Start-Sleep -Milliseconds 400 }

Case 'setup'
CloseWindows
Set-Culture en-US
$Files = if ($zh) { @('周报.txt', '笔记.txt', '照片.txt') } else { @('lt a.txt', 'lt b.txt', 'lt c.txt') }
foreach ($n in $Files) { DeskFile $n | Out-Null }
[G]::SystemParametersInfoW(0x25, 1, [NullString]::Value, 3) | Out-Null
PfStart -Script (DumpScript 250) -Lang $(if ($zh) { 'zh-CN' } else { 'en' })
Pf settings set featureTips false | Out-Null
ClearFences | Out-Null
foreach ($t in @($H) + $Others) { Pf fence create --title $t --rect "$(D 520),$(D 160),$(D 360),$(D 240)" | Out-Null; Start-Sleep -Milliseconds 300 }
Start-Sleep -Seconds 1
Pf item move "$PfDesk\$($Files[0])" --to $H | Out-Null
Pf item move "$PfDesk\$($Files[1])" --to $Others[0] | Out-Null
Pf item move "$PfDesk\$($Files[2])" --to $Others[1] | Out-Null
foreach ($t in $Others) { Pf fence merge $t --into $H | Out-Null; Start-Sleep -Milliseconds 400 }
Start-Sleep -Seconds 2
FenceIds
UxLook
Park
$start = Order
$wins = VisFences
Check 'three tabs in one fence' (@($start -split ',').Count -eq 3) "order: $start; fence windows: $wins"

if ($Part -eq 'C') {
Case 'A not locked: a drag along the row moves the tab'
$first = @((DumpOf $H).tabs)[0]
DragPill $first 150 0
Park
Check 'A the first tab moved along the row' ((Order) -ne $start) "order: $(Order), before: $start"
$start = Order

Case 'B locked: a drag along the row leaves the order'
Pf fence set $H locked true | Out-Null; Start-Sleep -Milliseconds 700
$first = @((DumpOf $H).tabs)[0]
DragPill $first 150 0
Shot 'b-locked-after-drag-along'
Park
Check 'B the order is as before the drag' ((Order) -eq $start) "order: $(Order), before: $start"
Check 'B the pressed tab is the one shown' ((Shown) -eq $first) "shown: $(Shown), pressed: $first"
Check 'B the log says the lock refused a tab drag' (@(PfLogAll | Where-Object { $_ -match 'tab drag on a locked fence' }).Count -ge 1) ''

Case 'C locked: a drag down off the row tears nothing off'
$last = LastOther
DragPill $last 10 80
Shot 'c-locked-after-drag-down'
Park
Check 'C no new fence window' ((VisFences) -eq $wins) "fence windows: $(VisFences), before: $wins"
Check 'C the three tabs are in their order' ((Order) -eq $start) "order: $(Order)"
Check 'C the pressed tab is the one shown' ((Shown) -eq $last) "shown: $(Shown), pressed: $last"

Case 'D locked: the tab menu still splits a tab out'
# (On a build without the change the drags above took tabs out: they go back first.)
foreach ($t in $Others) { if (@((DumpOf $H).tabs) -notcontains $t) { Pf fence merge $t --into $H | Out-Null; Start-Sleep -Seconds 1 } }
FenceIds; Park
$wins = VisFences
$last = LastOther
$p = Pill $last
[G]::RClick($p[0], $p[1])
$m = MenuWin 6
# The tab's entries are in the menu's Tabs submenu.
$q = MenuPoint $m '^Tabs$'; [G]::MoveTo($q[0], $q[1]); Start-Sleep -Milliseconds 900
$sub = @([W]::Tops('#32768')) | Where-Object { $_ -ne $m } | Select-Object -First 1
$picked = MenuPick 'Detach into its own fence' $sub
Start-Sleep -Seconds 2
CloseMenus
Park
Check 'D the menu entry made a fence of the tab' ((VisFences) -eq $wins + 1 -and @((DumpOf $H).tabs).Count -eq 2) "picked: $picked; fence windows: $(VisFences), before: $wins; tabs: $(Order)"
Pf fence merge $last --into $H | Out-Null; Start-Sleep -Seconds 2
FenceIds
$wins = VisFences

Case 'E not locked again: the drag down tears the tab off'
Pf fence set $H locked false | Out-Null; Start-Sleep -Milliseconds 700
$last = LastOther
DragPill $last 10 80
Park
Check 'E the tab is a fence of its own' ((VisFences) -eq $wins + 1 -and @((DumpOf $H).tabs).Count -eq 2) "fence windows: $(VisFences), before: $wins; tabs: $(Order)"
}

if ($Part -eq 'R') {
Case 'recording'
. C:\pf\kit\rec.ps1
$AnimWas = [Anim]::Get(); [Anim]::Set($true)
Pf fence set $H locked true | Out-Null; Start-Sleep -Milliseconds 900
$d = DumpOf $H
$first = @($d.tabs)[0]; $last = LastOther
RecStart 'locked-tabs' -X ($d.l - (D 190)) -Y ($d.t - (D 40)) -W (D 640) -H (D 440) -Fps 20
RecMark "栅栏已锁定。按住标签「$first」"
$p = Pill $first
[G]::MoveTo($p[0] - (D 30), $p[1] + (D 120)); Start-Sleep -Milliseconds 300
Glide ($p[0] - (D 30)) ($p[1] + (D 120)) $p[0] $p[1] 12 30; Start-Sleep -Milliseconds 700
MDown; Nap 250
RecMark '沿标题行向右拖'
Glide $p[0] $p[1] ($p[0] + (D 150)) $p[1] 20 35; Nap 700
RecMark '松开'
MUp; Start-Sleep -Milliseconds 1300
RecMark "按住标签「$last」，向下拖出标题行"
$q = Pill $last
Glide ($p[0] + (D 150)) $p[1] $q[0] $q[1] 12 30; Start-Sleep -Milliseconds 600
MDown; Nap 250
Glide $q[0] $q[1] ($q[0] + (D 10)) ($q[1] + (D 100)) 20 35; Nap 800
RecMark '松开'
MUp; Start-Sleep -Milliseconds 1600
RecStop
[Anim]::Set($AnimWas)
Check 'recorded' $true "order: $(Order); fence windows: $(VisFences), before: $wins"
}
PfQuit
UxScaleBack
