# The reading thread keeps one IDesktopWallpaper object for all its reads (round 2026-12-07,
# found with feedback #315). For every new object Explorer reads its pictures again while a flag
# from its start is set (always on Windows 11 24H2, on Windows 10 when Explorer started with two
# or more monitors), and PecoFence made a new one at every check, every five seconds. With the
# kept object the checks must still see every change, and survive Explorer's end:
#   C  changes while PecoFence runs: the position and the background colour through another
#      program's object, the picture without the interface (SystemParametersInfo). The log line
#      "wallpaper refreshed" names the part (differs=...), the fence shows it.
#   E  Explorer started again (ended by force once), and Explorer away for 12 s (it leaves by
#      itself): the kept object's calls fail, one new object is made (one log line) and a change
#      after that is followed.
#   S  PecoFence started while Explorer is away (as at a sign-in before Explorer is up): once
#      Explorer is there the fence has the picture.
#   N  the picture's file overwritten in place with something that is no picture: the fence keeps
#      its backdrop, and the desktop has its picture after PecoFence's end. On build 26100 a new
#      object per read turned Explorer's record over in that state too (the fences changed colour
#      at every check, the desktop was plain afterwards): N's checks fail there on the code before.
#      Then two starts with the file already no picture: the reads at a start made three objects,
#      which left the record off and the desktop plain at every start. Explorer is not asked in
#      that state now, as with a file that is gone, and Windows' copy goes behind the fences.
#   L  the session locked and unlocked: a change after that is followed. Manual: the steps
#      disconnect the box's RDP session (the kit's link signs in again, which unlocks it), so
#      the line is not in a suite run. run.sh --var Part=L tests/wallpaper-kept-object.ps1
# A run on the code before (a new object per read) passes all but E's "one log line" checks and,
# on build 26100, N's.
trap { PfTrap $_; continue }
$PfAllowLogErrors = $true
if (-not $Part) { $Part = 'CESN' }
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices;
[ComImport, Guid("B92B56A9-8B55-4E14-9A89-0199BBB6F93B"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface IKwDesktopWallpaper {
  [PreserveSig] int SetWallpaper([MarshalAs(UnmanagedType.LPWStr)] string monitorID, [MarshalAs(UnmanagedType.LPWStr)] string wallpaper);
  [PreserveSig] int GetWallpaper([MarshalAs(UnmanagedType.LPWStr)] string monitorID, out IntPtr wallpaper);
  [PreserveSig] int GetMonitorDevicePathAt(uint index, out IntPtr monitorID);
  [PreserveSig] int GetMonitorDevicePathCount(out uint count);
  [PreserveSig] int GetMonitorRECT([MarshalAs(UnmanagedType.LPWStr)] string monitorID, out long a, out long b);
  [PreserveSig] int SetBackgroundColor(uint color);
  [PreserveSig] int GetBackgroundColor(out uint color);
  [PreserveSig] int SetPosition(int pos);
  [PreserveSig] int GetPosition(out int pos);
}
public static class Kw {
  static IKwDesktopWallpaper New() { return (IKwDesktopWallpaper)Activator.CreateInstance(Type.GetTypeFromCLSID(new Guid("C2CF3110-460E-4fc1-B9D0-8A1C0C9CC4BD"))); }
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool SystemParametersInfoW(uint action, uint param, string value, uint flags);
  [DllImport("user32.dll")] public static extern bool LockWorkStation();
  [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr hwnd, uint msg, IntPtr w, IntPtr l);
  // The picture as a program without the interface sets it: no object is made.
  public static bool Picture(string path) { return SystemParametersInfoW(0x14, 0, path, 3); }
  public static string Position(int pos) { var dw = New(); int a = dw.SetPosition(pos); Marshal.ReleaseComObject(dw); return "0x" + a.ToString("X8"); }
  public static string Colour(uint bgr) { var dw = New(); int a = dw.SetBackgroundColor(bgr); Marshal.ReleaseComObject(dw); return "0x" + a.ToString("X8"); }
  public static string State() { var dw = New(); int p; uint c; dw.GetPosition(out p); dw.GetBackgroundColor(out c); Marshal.ReleaseComObject(dw); return p + " " + c; }
}
'@
function KwPicture($path, [int]$r, [int]$g, [int]$b, [int]$w = 1600, [int]$h = 900) {
  $bmp = New-Object Drawing.Bitmap $w, $h
  $gr = [Drawing.Graphics]::FromImage($bmp); $gr.Clear([Drawing.Color]::FromArgb($r, $g, $b)); $gr.Dispose()
  $bmp.Save($path, [Drawing.Imaging.ImageFormat]::Jpeg); $bmp.Dispose()
}
function KwLog($regex) { return @(PfLogAll | Where-Object { $_ -match $regex }) }
# The line is in the log and in the shareable log: counted in the shareable one (error=0x...).
function KwNotAnswered() { return @(KwLog 'kept from the reads before did not answer.*error=0x').Count }
function KwFenceRgb($title) {
  $w = @([W]::Tops('PecoFence.Fence') | Where-Object { [W]::Title($_) -eq $title }); if (-not $w.Count) { return $null }
  $r = Rect $w[0]
  $b = [Px]::Grab($r.L + 20, $r.T + 60, [math]::Max(20, $r.R - $r.L - 40), [math]::Max(20, $r.B - $r.T - 80))
  $m = MeanRgb $b; $b.Dispose(); return $m
}
# Waits for a "wallpaper refreshed" line beyond the $before there were; that line, or ''.
function KwWait([int]$before, [int]$sec = 14) {
  $sw = [Diagnostics.Stopwatch]::StartNew()
  while ($sw.Elapsed.TotalSeconds -lt $sec) {
    $all = KwLog 'wallpaper refreshed'
    if ($all.Count -gt $before) { Start-Sleep -Milliseconds 900; return ($all[-1] -replace '^.*wallpaper refreshed', 'wallpaper refreshed' -replace 'last_setting_change_ms.*last_themes_folder_ms=\S+\s*', '') }
    Start-Sleep -Milliseconds 200
  }
  return ''
}
# Explorer leaves by itself when its taskbar gets this message (what "Exit Explorer" in the
# taskbar's menu sends), and Windows does not start it again: true when it is gone. An Explorer
# that is ended by force comes back at once, and one ended again and again while it starts (38
# times in 12 s in this file's first version) left 34 virtual desktops on the box.
function KwExplorerLeaves() {
  $tray = [G]::FindWindowW('Shell_TrayWnd', [NullString]::Value)
  if ($tray -eq [IntPtr]::Zero) { return $false }
  [Kw]::PostMessageW($tray, 0x5B4, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
  for ($i = 0; $i -lt 40 -and (Get-Process explorer -ErrorAction SilentlyContinue); $i++) { Start-Sleep -Milliseconds 250 }
  return (-not (Get-Process explorer -ErrorAction SilentlyContinue))
}
function KwExplorerBack() {
  if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer.exe }
  for ($i = 0; $i -lt 60 -and ([G]::FindWindowW('Progman', [NullString]::Value) -eq [IntPtr]::Zero); $i++) { Start-Sleep -Milliseconds 500 }
  Start-Sleep -Seconds 8
}
# $away 0: Explorer is ended by force once and Windows starts it again. Otherwise it leaves and
# is started again $away seconds later.
function KwEndExplorer([int]$away) {
  if ($away -gt 0) {
    $left = KwExplorerLeaves
    Start-Sleep -Seconds $away
    $how = "left by itself: $left, away for $away s"
  } else {
    Get-Process explorer -ErrorAction SilentlyContinue | Stop-Process -Force
    Start-Sleep -Seconds 5
    $how = 'ended by force once'
  }
  KwExplorerBack
  Log "Explorer $how; now pid $(@(Get-Process explorer -ErrorAction SilentlyContinue | ForEach-Object { $_.Id }) -join ',')"
}
function KwDesktops() { $ids = (Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\VirtualDesktops' -ErrorAction SilentlyContinue).VirtualDesktopIDs; if ($ids) { return [int]($ids.Length / 16) }; return 1 }
# A new picture set without the interface is followed: the line and the fence's colour.
function KwFollows([string]$what, [string]$file, [int]$channel) {
  $n = (KwLog 'wallpaper refreshed').Count
  [Kw]::Picture($file) | Out-Null
  $line = KwWait $n
  $c = KwFenceRgb 'W'
  $other = @(0, 1, 2) | Where-Object { $_ -ne $channel }
  $shows = $c -and ($c[$channel] -gt $c[$other[0]] + 25) -and ($c[$channel] -gt $c[$other[1]] + 25)
  Check "$($what): a new picture is followed" ([bool]$line -and $shows) "rgb=$($c -join ','); $line"
}

$wp = "$PfRun\kw"; New-Item -ItemType Directory -Force $wp | Out-Null
KwPicture "$wp\red.jpg" 200 30 30; KwPicture "$wp\blue.jpg" 30 40 210; KwPicture "$wp\green.jpg" 30 190 40
KwPicture "$wp\small-red.jpg" 200 30 30 400 300
$oldState = [Kw]::State()
$oldPicture = (Get-ItemProperty 'HKCU:\Control Panel\Desktop').WallPaper
$desktops0 = KwDesktops
Log "position and colour before: $oldState; picture: $([IO.Path]::GetFileName("$oldPicture"))"
[Kw]::Position(4) | Out-Null; [Kw]::Colour(0) | Out-Null
[Kw]::Picture("$wp\small-red.jpg") | Out-Null
Start-Sleep -Seconds 3

if ($Part -match 'C') {
  Case 'C changes while PecoFence runs'
  PfStart
  Pf settings set featureTips false | Out-Null
  Pf fence create --title W --rect '80,80,360,220' | Out-Null
  Start-Sleep -Seconds 5
  ParkMouse
  $c0 = KwFenceRgb 'W'
  Check 'C0 the fence shows the red picture (it fills the screen)' ($c0 -and $c0[0] -gt $c0[2] + 25) "rgb=$($c0 -join ',')"
  # The position, through another program's object: the small picture stands in the middle and
  # the fence, in a corner, is over the background colour.
  $n = (KwLog 'wallpaper refreshed').Count
  Log "position Center: $([Kw]::Position(0))"
  $line = KwWait $n; $c1 = KwFenceRgb 'W'
  Check 'C1 another position is followed, and the line names it' ($line -match 'differs="?position' -and $c1 -and [math]::Abs($c1[0] - $c1[2]) -lt 25) "rgb=$($c1 -join ','); $line"
  $n = (KwLog 'wallpaper refreshed').Count
  Log "background colour blue: $([Kw]::Colour(0x00D02820))"
  $line = KwWait $n; $c2 = KwFenceRgb 'W'
  Check 'C2 another background colour is followed, and the line names it' ($line -match 'differs="?background colour' -and $c2 -and $c2[2] -gt $c2[0] + 25) "rgb=$($c2 -join ','); $line"
  # The picture, without the interface: a picture of the screen's size covers the colour.
  $n = (KwLog 'wallpaper refreshed').Count
  [Kw]::Picture("$wp\green.jpg") | Out-Null
  $line = KwWait $n; $c3 = KwFenceRgb 'W'
  Check 'C3 another picture set without the interface is followed, and the line names it' ($line -match 'differs="?picture files' -and $c3 -and $c3[1] -gt $c3[0] + 25) "rgb=$($c3 -join ','); $line"
  Check 'C4 (new) the kept object answered every read' ((KwNotAnswered) -eq 0) "lines 'did not answer': $(KwNotAnswered)"
  Shot 'kw-changes'
  if ($Part -notmatch 'E|L') { PfQuit }
}

if ($Part -match 'E') {
  Case 'E Explorer ends'
  if ($Part -notmatch 'C') { PfStart; Pf settings set featureTips false | Out-Null; Pf fence create --title W --rect '80,80,360,220' | Out-Null; Start-Sleep -Seconds 5; ParkMouse }
  $a0 = KwNotAnswered
  KwEndExplorer 0
  Start-Sleep -Seconds 6
  $a1 = KwNotAnswered
  Check 'E1 (new) Explorer started again: one new object is made, with one log line' (($a1 - $a0) -eq 1) "lines 'did not answer' before $a0, after $a1; $((KwLog 'did not answer' | Select-Object -Last 1) -replace '^\S+\s+', '')"
  KwFollows 'E2 after Explorer started again' "$wp\red.jpg" 0
  KwEndExplorer 12
  Start-Sleep -Seconds 6
  $a2 = KwNotAnswered
  Check 'E3 (new) Explorer away for 12 s: the kept object is given up, with a log line' (($a2 - $a1) -ge 1) "lines 'did not answer' before $a1, after $a2"
  KwFollows 'E4 after Explorer was away' "$wp\blue.jpg" 2
  Check 'E5 PecoFence is running' ([bool](Get-Process pecofence -ErrorAction SilentlyContinue)) ''
  Shot 'kw-explorer'
  if ($Part -notmatch 'L') { PfQuit }
}

if ($Part -match 'L') {
  Case 'L the session locked and unlocked'
  if ($Part -notmatch 'C|E') { PfStart; Pf settings set featureTips false | Out-Null; Pf fence create --title W --rect '80,80,360,220' | Out-Null; Start-Sleep -Seconds 5; ParkMouse }
  $a0 = KwNotAnswered; $n0 = (KwLog 'wallpaper refreshed').Count
  Log "LockWorkStation: $([Kw]::LockWorkStation())"
  Start-Sleep -Seconds 12
  # The kit's RDP link signs in again when the session is disconnected: that unlocks it.
  tsdiscon | Out-Null
  $back = $false
  for ($i = 0; $i -lt 60; $i++) { Start-Sleep -Seconds 2; if (@(quser 2>$null | Where-Object { $_ -match 'Active' }).Count) { $back = $true; break } }
  Start-Sleep -Seconds 10
  Check 'L1 the session is unlocked and connected again' $back "after $($i * 2) s; lines 'wallpaper refreshed' meanwhile: $((KwLog 'wallpaper refreshed').Count - $n0); lines 'did not answer' meanwhile: $((KwNotAnswered) - $a0)"
  KwFollows 'L2 after the lock' "$wp\green.jpg" 1
  Shot 'kw-lock'
  PfQuit
}

if ($Part -match 'S') {
  Case 'S PecoFence started while Explorer is away'
  [Kw]::Position(4) | Out-Null
  [Kw]::Picture("$wp\red.jpg") | Out-Null
  Start-Sleep -Seconds 3
  # Explorer leaves, PecoFence starts, and 12 s later Explorer is started again.
  $left = KwExplorerLeaves
  Log "Explorer left by itself: $left"
  PfStart
  $early = (KwLog 'wallpaper refreshed|backdrops ready').Count
  Start-Sleep -Seconds 12
  KwExplorerBack
  Start-Sleep -Seconds 6
  Pf settings set featureTips false | Out-Null
  if (-not (PfFence 'W')) { Pf fence create --title W --rect '80,80,360,220' | Out-Null; Start-Sleep -Seconds 3 }
  ParkMouse; Start-Sleep -Seconds 2
  $c = KwFenceRgb 'W'
  $late = (KwLog 'wallpaper refreshed|backdrops ready').Count
  Check 'S1 once Explorer is there the fence has the picture' ($c -and $c[0] -gt $c[2] + 25) "rgb=$($c -join ','); lines 'backdrops ready' or 'wallpaper refreshed' while Explorer was away: $early, in all: $late; lines 'did not answer': $(KwNotAnswered)"
  KwFollows 'S2 after that start' "$wp\blue.jpg" 2
  Shot 'kw-start'
  PfQuit
}
if ($Part -match 'N') {
  Case 'N a file that is no picture any more'
  [Kw]::Position(4) | Out-Null
  KwPicture "$wp\turns.jpg" 200 30 30
  [Kw]::Picture("$wp\turns.jpg") | Out-Null
  Start-Sleep -Seconds 4
  PfStart
  Pf settings set featureTips false | Out-Null
  if (-not (PfFence 'W')) { Pf fence create --title W --rect '80,80,360,220' | Out-Null }
  Start-Sleep -Seconds 6
  ParkMouse
  $first = KwFenceRgb 'W'
  $n = @(KwLog 'wallpaper refreshed reason=[a-z]').Count
  Set-Content "$wp\turns.jpg" -Value ('no picture ' * 200) -Encoding ASCII
  $other = 0; $seen = @()
  foreach ($k in 1..15) {
    Start-Sleep -Seconds 2
    $c = KwFenceRgb 'W'; $seen += ($c -join ',')
    if (-not $c -or [math]::Abs($c[0] - $first[0]) + [math]::Abs($c[1] - $first[1]) + [math]::Abs($c[2] - $first[2]) -gt 30) { $other++ }
  }
  # Counted in the shareable log (reason=poll there, reason="poll" in the other).
  $built = @(KwLog 'wallpaper refreshed reason=[a-z]').Count - $n
  Check 'N1 (new) the fence keeps its backdrop for 30 s' ($first -and $first[0] -gt $first[2] + 25 -and $other -eq 0) "at first $($first -join ','); looks of 15 that differ: $other; seen: $(($seen | Sort-Object -Unique) -join ' / ')"
  Check 'N2 (new) the backdrop is built once more at most (from Windows'' copy)' ($built -le 1) "lines 'wallpaper refreshed': $built"
  Shot 'kw-no-picture'
  PfQuit
  Start-Sleep -Seconds 4
  $b = [Px]::Grab(900, 500, 60, 40); $desk = MeanRgb $b; $b.Dispose()
  Check 'N3 (new) the desktop has its picture after the end' ($desk[0] -gt $desk[2] + 25) "desktop rgb=$($desk -join ',')"
  # Two starts with the file already no picture.
  $plain = 0; $asked = 0; $notAsked = 0; $noGlass = 0; $rows = @()
  foreach ($round in 1..2) {
    PfStart
    Pf settings set featureTips false | Out-Null
    if (-not (PfFence 'W')) { Pf fence create --title W --rect '80,80,360,220' | Out-Null }
    Start-Sleep -Seconds 10
    ParkMouse
    $f = KwFenceRgb 'W'
    $b = [Px]::Grab(900, 500, 60, 40); $d = MeanRgb $b; $b.Dispose()
    $log = @(Get-Content (PfLogPath) -Encoding UTF8)
    $asked += @($log | Where-Object { $_ -match 'wallpaper read: what.*asked_explorer=true' }).Count
    $notAsked += @($log | Where-Object { $_ -match 'wallpaper read: what.*asked_explorer=false' }).Count
    PfQuit
    Start-Sleep -Seconds 4
    $b = [Px]::Grab(900, 500, 60, 40); $after = MeanRgb $b; $b.Dispose()
    if ($d[0] -lt $d[2] + 25 -or $after[0] -lt $after[2] + 25) { $plain++ }
    if (-not $f -or $f[0] -lt $f[2] + 25) { $noGlass++ }
    $rows += "start $($round): fence $($f -join ','), desktop $($d -join ','), after the end $($after -join ',')"
  }
  Check 'N4 (new) two starts with that file: the desktop keeps its picture' ($plain -eq 0) ($rows -join '; ')
  Check 'N5 (new) Explorer is not asked while the file is no picture' ($asked -eq 0 -and $notAsked -ge 2) "read lines that asked Explorer: $asked, that did not: $notAsked"
  Check 'N6 (new) the fence has Windows'' copy of the picture behind it' ($noGlass -eq 0) ($rows -join '; ')
}
Check 'the job leaves as many virtual desktops as it found' ((KwDesktops) -eq $desktops0) "before $desktops0, now $(KwDesktops)"
# The box as it was.
if ($oldPicture -and (Test-Path -LiteralPath $oldPicture)) { [Kw]::Picture($oldPicture) | Out-Null }
$parts = $oldState -split ' '
[Kw]::Position([int]$parts[0]) | Out-Null; [Kw]::Colour([uint32]$parts[1]) | Out-Null
