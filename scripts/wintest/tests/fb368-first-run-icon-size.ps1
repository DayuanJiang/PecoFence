# A first start takes the icon size the Windows desktop had (feedback #368, #325): the three
# fences of a first start and 「桌面」 came up with 48 whatever the desktop showed.
#   A  the Windows desktop at 大图标 (96), saved by File Explorer when it ends: a first start has
#      默认图标大小 96, its fences and 「桌面」 show 96, and the log says what was read
#   B  the next start of that configuration, with the desktop back at 中等图标 (48): still 96
#      (an existing configuration keeps its own size)
#   C  a size from Ctrl+wheel (57 written to the value): that size (56, the nearest multiple of 4, until 0.5.7)
#   D  no saved value: 48
# A and C fail on a build without the change (48). Works at 100 % and 150 %.
# The steps set Windows' desktop to 大图标 with Ctrl+Shift+2, end Explorer with the taskbar's own
# exit message so that it saves the size, start it again, and put 中等图标 back at the end.
#   run.sh tests/fb368-first-run-icon-size.ps1             the checks, about 3 minutes
#   run.sh --var Part=R [--var Look=dark] ...              the picture of a first start
trap { PfTrap $_; continue }
if (-not (Get-Variable Part -ErrorAction SilentlyContinue)) { $Part = 'C' }
. C:\pf\kit\deskicons.ps1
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

Add-Type @'
using System; using System.Runtime.InteropServices;
public static class UxTray {
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowW(string c, string t);
  [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
}
'@
Add-Type -AssemblyName System.Windows.Forms
$Bag = 'HKCU:\Software\Microsoft\Windows\Shell\Bags\1\Desktop'
function BagSize() { $p = Get-ItemProperty $Bag -ErrorAction SilentlyContinue; if ($p -and $null -ne $p.IconSize) { return [int]$p.IconSize }; return -1 }
# Windows' own view keys on the bare desktop: Ctrl+Shift+2 大图标, 3 中等图标.
function DeskView($vk) {
  $w = [Windows.Forms.Screen]::PrimaryScreen.WorkingArea
  [G]::Click($w.Right - (D 300), $w.Bottom - (D 200)); Start-Sleep -Milliseconds 500
  [G]::KeyDown(0x11); [G]::KeyDown(0x10); Start-Sleep -Milliseconds 40; [G]::Press($vk); Start-Sleep -Milliseconds 40; [G]::KeyUp(0x10); [G]::KeyUp(0x11)
  Start-Sleep -Seconds 2
}
# A graceful end of Explorer (it saves the desktop's view then) and a new start.
function RestartExplorer() {
  $t = [UxTray]::FindWindowW('Shell_TrayWnd', [NullString]::Value)
  [UxTray]::PostMessageW($t, 0x5B4, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
  # The shell has ended when its taskbar is gone. explorer.exe processes of folder windows
  # (explorer.exe /factory,... -Embedding) stay for hours on a used box: waiting for every
  # explorer.exe to end waited its whole 10 s there. The shell is started here only when Windows
  # has not started one by itself (it did in none of 13 ends on two boxes).
  $sw = [Diagnostics.Stopwatch]::StartNew()
  for ($i = 0; $i -lt 75 -and [UxTray]::FindWindowW('Shell_TrayWnd', [NullString]::Value) -eq $t; $i++) { Start-Sleep -Milliseconds 200 }
  $ended = $sw.ElapsedMilliseconds
  Start-Sleep -Seconds 2
  $own = [UxTray]::FindWindowW('Shell_TrayWnd', [NullString]::Value) -eq [IntPtr]::Zero
  if ($own) { Start-Process explorer.exe }
  Log "Explorer's shell ended after $ended ms; started again by $(if ($own) { 'the steps' } else { 'Windows itself' })"
  for ($i = 0; $i -lt 60; $i++) { Start-Sleep -Milliseconds 500; try { if (@([DeskIcons]::List()).Count -gt 0) { break } } catch {} }
  Start-Sleep -Seconds 5
  # On one box of 2026-12-20 a "Home" folder window came with every new shell (three waits
  # tried, no folder window before, none restored by a setting; why is not known). It lay over
  # the desktop that the next keys were meant for, the desktop stayed at 大图标 and the next jobs
  # on the box started with icons of 96: a guard, it is closed.
  $open = @((New-Object -ComObject Shell.Application).Windows()).Count
  if ($open -gt 0) { Log "folder windows open after Explorer's start: $open; closed"; CloseWindows }
}
# A first start: no configuration, PecoFence under the kit's test script.
function FirstStart() {
  if (PfAlive) { PfQuit }
  Remove-Item -Recurse -Force "$PfApp\config" -ErrorAction SilentlyContinue
  PfStart -Script (DumpScript 500) -Lang $(if ($Part -eq 'R') { 'zh-CN' } else { 'en' })
  Start-Sleep -Seconds 3
}
function Sizes() { return ((@(PfJson fence list) | Where-Object { $_ -and $_.id } | ForEach-Object { $g = FenceGet $_.id; $s = if ($null -ne $g.iconSize) { $g.iconSize } else { $g.view.iconSize }; "$($_.title)=$s" }) -join '; ') }
function LogLine() { return "$(@(PfLogAll | Select-String 'first start: the default icon size follows the Windows desktop') | Select-Object -Last 1)" -replace '^.*first start:', 'first start:' }

Case 'setup'
CloseWindows
Set-Culture en-US
foreach ($n in 'fs report.txt', 'fs notes.txt', 'fs photo.png', 'fs budget.xlsx') { DeskFile $n | Out-Null }
New-Item -ItemType Directory -Force "$PfDesk\fs folder" | Out-Null
DeskLink 'fs program.lnk' | Out-Null
$was = BagSize
Log "Windows desktop icon size in the registry at the start: $was"

Case 'A the Windows desktop at 96'
DeskView 0x32
RestartExplorer
$saved = BagSize
Check 'A File Explorer saved 96 for the desktop when it ended' ($saved -eq 96) "IconSize in the registry: $saved (was $was)"
if ($Part -eq 'R') {
  # The picture of the Windows desktop before the first start, over the wallpaper of the look.
  if ($Look -eq 'dark') { [G]::SystemParametersInfoW(0x14, 0, 'C:\Windows\Web\Wallpaper\Windows\img19.jpg', 3) | Out-Null }
  Start-Sleep -Seconds 3; Shot 'windows-desktop-large'
}
FirstStart
UxLook
$def = (Pf settings get iconSize).Trim()
Check 'A a first start has 默认图标大小 96' ($def -eq '96') "settings iconSize: $def; $(LogLine)"
$sizes = Sizes
$not96 = @($sizes -split '; ' | Where-Object { $_ -notmatch '=96\s*$' })
Check 'A the first fences and 「桌面」 show 96' ($sizes -and $not96.Count -eq 0) "icon sizes: $sizes"
ParkMouse (D 400) (D 500); Start-Sleep -Seconds 2
Shot 'a-first-start-desktop-large'

if ($Part -eq 'C') {
Case 'B the next start keeps its own size'
PfQuit
DeskView 0x33
RestartExplorer
$saved = BagSize
PfStart -Script (DumpScript 500)
Start-Sleep -Seconds 3
$def = (Pf settings get iconSize).Trim()
Check 'B with the desktop back at 48 the configuration still has 96' ($def -eq '96' -and $saved -eq 48) "settings iconSize: $def; registry: $saved; icon sizes: $(Sizes)"

Case 'C a size no fence takes'
PfQuit
Set-ItemProperty $Bag IconSize 57 -Type DWord
FirstStart
$def = (Pf settings get iconSize).Trim()
Check 'C 57 is taken as it is' ($def -eq '57') "settings iconSize: $def; $(LogLine)"

Case 'D no saved value'
PfQuit
Remove-ItemProperty $Bag IconSize -ErrorAction SilentlyContinue
FirstStart
$def = (Pf settings get iconSize).Trim()
Check 'D without a value the size is 48' ($def -eq '48') "settings iconSize: $def; $(LogLine)"
}
PfQuit
# Windows' desktop back at 中等图标, saved.
Set-ItemProperty $Bag IconSize 48 -Type DWord
DeskView 0x33
RestartExplorer
Check 'the Windows desktop is back at 48' ((BagSize) -eq 48) "registry: $(BagSize)"
UxScaleBack
