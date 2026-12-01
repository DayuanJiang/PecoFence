# Feedback #252 (with #168 and GitHub #187): the wallpaper turns black when WPS Office opens a
# file, on Windows 10 and Windows 11 up to 23H2, while PecoFence keeps Windows' desktop icons
# hidden. The fences and the taskbar stay; showing Windows' icons brings the wallpaper back.
# What WPS Office does (ksolite.dll of 12.1.0.29690, KGdiBackgroundSource::image, the copy of the
# wallpaper for the blur behind its windows): message 0x052C with 0, 0 to Progman, a copy of
# Progman's picture, then 0x052C with 1, 0. The first moves the icon view into a WorkerW and
# makes a second WorkerW that Explorer draws the wallpaper in; the second hides that layer again.
# With the icons shown the icon view draws the wallpaper; with them hidden nothing does.
# The steps send the two messages themselves (no WPS Office needed) and, part W, open a sheet
# with WPS Office when it is installed for pf (%LOCALAPPDATA%\Kingsoft\WPS Office).
#
# A manual line of suite.txt, because it needs a box the suite does not have:
#   - the Windows 10 generation: Windows Server 2019 or 2022 (box.sh create with that AMI);
#   - pf on the console session and client-area animations on (the steps switch them on and
#     back): there Explorer took 0x052C with 0, 0 on both builds. It ignored the message on the
#     console with animations off, and in the kit's RDP session, where they are off too (an RDP
#     session with animations on was not tried). For the console session stop the box's RDP
#     loop, restart the box (pf signs in on the console) and run with a box.sh whose "up"
#     opens no RDP session.
# On any other box the first check fails and says what is missing.
#   run.sh [--var Part=ABCDW] tests/fb252-wps-wallpaper-layer.ps1      (about 4 minutes)
if (-not $Part) { $Part = 'ABCDW' }
. C:\pf\kit\pixels.ps1
Add-Type -AssemblyName System.Windows.Forms
Add-Type -Namespace Fb252 -Name U -MemberDefinition @'
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowW(string c, string t);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowExW(IntPtr p, IntPtr a, string c, string t);
[DllImport("user32.dll")] public static extern IntPtr SendMessageTimeoutW(IntPtr h, uint m, IntPtr w, IntPtr l, uint f, uint ms, out IntPtr r);
[DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
[DllImport("user32.dll")] public static extern int GetSystemMetrics(int i);
'@
# Explorer's desktop windows from the top down: "WorkerW(icons) WorkerW Progman" once the desktop
# is split, "WorkerW(icons) Progman" when the wallpaper layer is hidden.
function DeskLayers() {
  $progman = [Fb252.U]::FindWindowW('Progman', [NullString]::Value)
  $shell = 0; [void][Fb252.U]::GetWindowThreadProcessId($progman, [ref]$shell)
  $out = @(); $h = [IntPtr]::Zero
  while (($h = [Fb252.U]::FindWindowExW([IntPtr]::Zero, $h, [NullString]::Value, [NullString]::Value)) -ne [IntPtr]::Zero) {
    $c = [L]::Cls($h)
    if ($c -ne 'Progman' -and $c -ne 'WorkerW') { continue }
    $p = 0; [void][Fb252.U]::GetWindowThreadProcessId($h, [ref]$p)
    if ($p -ne $shell -or -not [Fb252.U]::IsWindowVisible($h)) { continue }
    $icons = [Fb252.U]::FindWindowExW($h, [IntPtr]::Zero, 'SHELLDLL_DefView', [NullString]::Value) -ne [IntPtr]::Zero
    $out += $(if ($icons) { "$c(icons)" } else { $c })
  }
  return ($out -join ' ')
}
function Send052C([int]$w, [int]$lp) {
  $r = [IntPtr]::Zero
  [void][Fb252.U]::SendMessageTimeoutW([Fb252.U]::FindWindowW('Progman', [NullString]::Value), 0x052C, [IntPtr]$w, [IntPtr]$lp, 0, 1000, [ref]$r)
}
# The share of the screen above the taskbar that is near black (every channel under 20), in
# percent, on a grid of 40 px.
function BlackShare() {
  $sw = [Windows.Forms.Screen]::PrimaryScreen.Bounds.Width; $sh = [Windows.Forms.Screen]::PrimaryScreen.Bounds.Height - 50
  $b = [Px]::Grab(0, 0, $sw, $sh); $n = 0; $black = 0
  for ($y = 20; $y -lt $sh; $y += 40) { for ($x = 20; $x -lt $sw; $x += 40) { $c = $b.GetPixel($x, $y); $n++; if ($c.R -lt 20 -and $c.G -lt 20 -and $c.B -lt 20) { $black++ } } }
  $b.Dispose()
  return [int]($black * 100 / $n)
}
# A new Explorer, as right after sign-in: the icon view is in Progman.
function FreshExplorer() {
  Get-Process explorer -ErrorAction SilentlyContinue | Stop-Process -Force
  Start-Sleep -Seconds 3
  if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer.exe }
  for ($i = 0; $i -lt 40 -and [G]::FindWindowW('Shell_TrayWnd', [NullString]::Value) -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 250 }
  Start-Sleep -Seconds 6
}
function AskLines() { return @(Get-Content (PfLogPath) | Where-Object { $_ -match 'Explorer is asked to show it again' }) }
function BackLines() { return @(Get-Content (PfLogPath) | Where-Object { $_ -match "wallpaper layer after it was asked for.* shows=true" }) }
# PecoFence started on a new Explorer, Windows' icons hidden by it.
function StartOnFreshDesktop() {
  if (PfAlive) { PfQuit }
  FreshExplorer
  PfStart
  Start-Sleep -Seconds 4
  ParkMouse | Out-Null
}
# WPS Office's two messages, 100 ms apart, and what the desktop looks like after them.
function WpsMessages($name) {
  Send052C 0 0
  Start-Sleep -Milliseconds 100
  Send052C 1 0
  Start-Sleep -Milliseconds 60
  $right = DeskLayers
  Start-Sleep -Milliseconds 2500
  $black = BlackShare
  Shot $name
  return @{ right = $right; black = $black; later = (DeskLayers) }
}

$build = [Environment]::OSVersion.Version.Build
$remote = [Fb252.U]::GetSystemMetrics(0x1000)
$animWas = [Anim]::Get()
$wallpaperWas = (Get-ItemProperty 'HKCU:\Control Panel\Desktop').WallPaper
[Anim]::Set($true)
GreyWallpaper
$script:Fb252Ok = $build -lt 22000 -and $remote -eq 0
Case 'setup'
Check 'setup: a Windows 10 generation box, pf on the console session, animations on' $script:Fb252Ok "build=$build (wanted: Windows Server 2019 or 2022) remote session=$remote (wanted 0) animations=$([Anim]::Get())"

function PartA {
  trap { PfTrap $_; continue }
  Case 'A WPS Office''s two messages with the desktop in front'
  StartOnFreshDesktop
  $start = DeskLayers
  DeskClick | Out-Null
  $r = WpsMessages 'A-after'
  Check 'A setup: the icon view was in Progman, Windows'' icons are hidden, the messages hid the wallpaper layer' ($start -eq 'Progman(icons)' -and -not [W]::IconsVisible() -and $r.right -eq 'WorkerW(icons) Progman') "at the start '$start', right after the messages '$($r.right)', icons visible=$([W]::IconsVisible())"
  Check 'A the wallpaper shows 2.5 s after the messages' ($r.black -lt 20) "near-black share of the screen=$($r.black) % desktop windows '$($r.later)'"
  Check 'A Windows'' icons stay hidden' (-not [W]::IconsVisible()) "icons visible=$([W]::IconsVisible())"
  Check 'A the log: Explorer was asked once for its wallpaper layer, and it came back' (@(AskLines).Count -eq 1 -and @(BackLines).Count -eq 1) "asked=$(@(AskLines).Count) came back=$(@(BackLines).Count) | $(AskLines | Select-Object -First 1)"
}
function PartB {
  trap { PfTrap $_; continue }
  Case 'B the two messages with a program''s window in front'
  StartOnFreshDesktop
  Start-Process notepad.exe
  $np = WaitWin 'Notepad' 10
  [L]::MoveWindow($np, 100, 80, 500, 300, $true) | Out-Null
  [G]::Click(300, 90); Start-Sleep -Milliseconds 800
  $front = Fg
  $r = WpsMessages 'B-after'
  Check 'B setup: Notepad is in front and the messages hid the wallpaper layer' ($front -match '^Notepad' -and $r.right -eq 'WorkerW(icons) Progman') "in front=$front, right after the messages '$($r.right)'"
  Check 'B the wallpaper shows 2.5 s after the messages' ($r.black -lt 20) "near-black share of the screen=$($r.black) % desktop windows '$($r.later)'"
  Check 'B the log: Explorer was asked once for its wallpaper layer, and it came back' (@(AskLines).Count -eq 1 -and @(BackLines).Count -eq 1) "asked=$(@(AskLines).Count) came back=$(@(BackLines).Count)"
  Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force
}
function PartC {
  trap { PfTrap $_; continue }
  Case 'C show desktop (Win+D) moves the icon view too: Explorer is asked nothing'
  StartOnFreshDesktop
  Start-Process notepad.exe; Start-Sleep -Seconds 2
  Chord 0x5B 0x44; Start-Sleep -Seconds 3
  $during = DeskLayers; $black = BlackShare
  Chord 0x5B 0x44; Start-Sleep -Seconds 2
  $watched = @(Get-Content (PfLogPath) | Where-Object { $_ -match 'the icon view left Progman' }).Count
  Check 'C during show desktop the icon view is in a WorkerW and the wallpaper shows' ($during -match '^WorkerW\(icons\)' -and $black -lt 20) "desktop windows '$during' near-black share=$black %"
  Check 'C the log: the layer was watched, Explorer was not asked' ($watched -ge 1 -and @(AskLines).Count -eq 0) "watched=$watched asked=$(@(AskLines).Count)"
  Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force
}
function PartD {
  trap { PfTrap $_; continue }
  Case 'D a live wallpaper player''s split (0x052C with 0xD, 1) stays: Explorer is asked nothing'
  StartOnFreshDesktop
  Send052C 13 1
  Start-Sleep -Milliseconds 3000
  $layers = DeskLayers; $black = BlackShare
  Check 'D the desktop is split and the wallpaper shows' ($layers -eq 'WorkerW(icons) WorkerW Progman' -and $black -lt 20) "desktop windows '$layers' near-black share=$black %"
  Check 'D the log: Explorer was not asked' (@(AskLines).Count -eq 0) "asked=$(@(AskLines).Count)"
}
function PartW {
  trap { PfTrap $_; continue }
  Case 'W a sheet opened with WPS Office from a fence'
  $et = Get-ChildItem "$env:LOCALAPPDATA\Kingsoft" -Recurse -Filter et.exe -ErrorAction SilentlyContinue | Select-Object -First 1
  if (-not $et) { Log 'W skipped: WPS Office is not installed for pf'; return }
  Get-Process | Where-Object { $_.Path -like '*Kingsoft*' } | Stop-Process -Force -ErrorAction SilentlyContinue
  Set-Content -LiteralPath (Join-Path $PfDesk 'fb252.csv') -Value "a,b,c", "1,2,3" -Encoding ASCII
  StartOnFreshDesktop
  $fence = ItemFence 'fb252.csv'
  $p = if ($fence) { ItemPt $fence 'fb252' } else { $null }
  if (-not $p -and $fence) { $p = ItemPt $fence 'fb252.csv' }
  Check 'W setup: the sheet is in a fence' ($null -ne $p) "fence=$fence point=$($p -join ',')"
  if ($p) { DoubleClick $p[0] $p[1] }
  $w = WaitWin 'XLMAIN' 40
  Start-Sleep -Seconds 8
  $layers = DeskLayers
  Get-Process | Where-Object { $_.Path -like '*Kingsoft*' } | Stop-Process -Force -ErrorAction SilentlyContinue
  Start-Sleep -Seconds 2
  $black = BlackShare
  Shot 'W-after'
  Check 'W setup: WPS Office opened the sheet and split the desktop' ($w -ne [IntPtr]::Zero -and $layers -match '^WorkerW\(icons\)') "window=$w desktop windows '$layers' ($($et.FullName))"
  Check 'W the wallpaper shows after WPS Office opened the sheet' ($black -lt 20) "near-black share of the screen=$black % asked=$(@(AskLines).Count) came back=$(@(BackLines).Count)"
}
if ($script:Fb252Ok) {
  if ($Part -match 'A') { PartA }
  if ($Part -match 'B') { PartB }
  if ($Part -match 'C') { PartC }
  if ($Part -match 'D') { PartD }
  if ($Part -match 'W') { PartW }
}
# The box as it was: the animations, the wallpaper, and an Explorer whose icon view is in
# Progman again.
if (PfAlive) { PfQuit }
[Anim]::Set($animWas)
[G]::SystemParametersInfoW(0x14, 0, $wallpaperWas, 3) | Out-Null
if ($script:Fb252Ok) { FreshExplorer }
