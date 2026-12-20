# The wallpaper read (feedback #313, #317, round 2026-12-07): a fence's background is a blurred
# copy of the wallpaper that PecoFence reads itself. Two states left it without one, or with the
# wrong one:
#   G  the file the picture was set from is gone (deleted, moved, a wallpaper program's temporary
#      file); the desktop keeps showing Windows' copy. On Windows build 26100 every
#      IDesktopWallpaper object made in that state turns Explorer's record of the picture over:
#      every second read said "no picture" (the fences changed between the picture and the solid
#      colour at every check), and when Explorer drew the desktop again after
#      such a read (PecoFence hides Windows' icons at its start) the desktop lost its picture.
#      PecoFence reads the setting itself now and does not ask Explorer while the file is gone.
#   P  a desktop that an earlier version's reads had left without its picture: Explorer's record
#      is put back on at the start, and Windows' icons are hidden a few seconds later than usual,
#      once, so that Explorer draws the desktop again when it has the picture (a redraw 0.3 s
#      after the record came back left the solid colour; 4 s after brought the picture).
#   M  Explorer names no monitor with a rectangle (#317: every read for 21 hours). No test box
#      could be brought into that state: PECOFENCE_TEST_NO_MONITOR_RECT makes the read go that way.
#      The fences stood in the theme's solid colour (white in light mode); the monitors Windows
#      lists are used now, with the picture of the setting.
#   R  another picture was saved over the file the wallpaper was set from, and Windows was not
#      told (a program that writes the picture anew, a synchronised folder, an edit). Windows
#      keeps showing the copy it made when the picture was set, also after Explorer started
#      again, and reads the file when the wallpaper is set again. PecoFence read the file: the
#      fences got the new picture over a desktop that showed the old one (found 2026-12-20 on
#      builds 17763 and 26100 while looking for #313's white fences, whose log fits). It takes
#      Windows' copy now while Windows' record of that copy (Control Panel\Desktop\
#      TranscodedImageCache: the file's size and time) is not the file's, and does not ask
#      Explorer meanwhile: a new wallpaper object makes build 26100 read the file, and the
#      desktop then changes whenever Explorer draws it next. R2, R3 and R4 fail on the code
#      before on both builds.
#   W  the setting names a file Windows cannot show (SystemParametersInfo takes any file: a
#      WebP picture on a Windows without that codec, here a file that is no picture). The
#      desktop is its solid colour. 0.5.6 no longer asked Explorer about such a file and
#      tried to decode it: a warning at every check and the theme's solid fill behind the
#      fences. They follow the desktop's colour again, as up to 0.5.5. W2 and W3 fail on 0.5.6.
#   C  the log and the report say what the desktop itself shows: after each build of a backdrop
#      one line has its brightness beside that of Explorer's own wallpaper window, and the
#      feedback form's theme line ends with the two numbers. #313's log said "backdrops ready"
#      and nothing told a white desktop from a read of the wrong picture.
# The checks marked (new) fail on 0.5.5 on a box of Windows build 26100 (on one monitor, 17763, 19045 and
# 20348 answer the same for a file that is gone, whatever is asked: G5 and P have nothing to show there;
# Windows 10 with two monitors does it too, tests/wallpaper-two-monitors.ps1); the others hold what
# was right before. G1 and G5 are a pair: on 0.5.5 the desktop loses its picture in one of them,
# by how many reads a box's timing puts before Windows' icons are hidden (G1 starts with
# Explorer's record on, G5 with the record off, as an earlier read may have left it).
trap { PfTrap $_; continue }
if (-not $Part) { $Part = 'GPMRWC' }
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices;
[ComImport, Guid("B92B56A9-8B55-4E14-9A89-0199BBB6F93B"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface IWrDesktopWallpaper {
  [PreserveSig] int SetWallpaper([MarshalAs(UnmanagedType.LPWStr)] string monitorID, [MarshalAs(UnmanagedType.LPWStr)] string wallpaper);
  [PreserveSig] int GetWallpaper([MarshalAs(UnmanagedType.LPWStr)] string monitorID, out IntPtr wallpaper);
}
public static class Wr {
  // One object as any program makes it, and what it answers for the picture ("" or its path).
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindowW(string cls, string title);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindowExW(IntPtr parent, IntPtr after, string cls, string title);
  [DllImport("user32.dll")] static extern IntPtr SendMessageTimeoutW(IntPtr h, uint msg, IntPtr w, IntPtr l, uint flags, uint ms, out IntPtr r);
  // Windows' desktop icons shown or hidden (the desktop's own command 0x7402): Explorer draws the desktop again.
  public static bool Icons() {
    IntPtr view = FindWindowExW(FindWindowW("Progman", null), IntPtr.Zero, "SHELLDLL_DefView", null), r;
    if (view == IntPtr.Zero) return false;
    SendMessageTimeoutW(view, 0x111, (IntPtr)0x7402, IntPtr.Zero, 0, 2000, out r);
    return true;
  }
  public static string Ask() {
    var dw = (IWrDesktopWallpaper)Activator.CreateInstance(Type.GetTypeFromCLSID(new Guid("C2CF3110-460E-4fc1-B9D0-8A1C0C9CC4BD")));
    IntPtr p; int hr = dw.GetWallpaper(null, out p);
    string s = (hr == 0 && p != IntPtr.Zero) ? Marshal.PtrToStringUni(p) : "";
    if (p != IntPtr.Zero) Marshal.FreeCoTaskMem(p);
    Marshal.ReleaseComObject(dw);
    return s;
  }
}
'@
function WrPicture([string]$path, [int]$r, [int]$g, [int]$b) {
  $bmp = New-Object Drawing.Bitmap 640, 360
  $gr = [Drawing.Graphics]::FromImage($bmp)
  $gr.Clear([Drawing.Color]::FromArgb(255, $r, $g, $b))
  $gr.Dispose(); $bmp.Save($path, [Drawing.Imaging.ImageFormat]::Png); $bmp.Dispose()
}
function WrSet([string]$path) { [G]::SystemParametersInfoW(0x14, 0, $path, 3) | Out-Null }
# Mean colours: inside the fence (below its title, left of its hint) and of the bare desktop beside it.
function WrFence() { return @(MeanRgb ([Px]::Grab(140, 280, 60, 40))) }
function WrDesk() { return @(MeanRgb ([Px]::Grab(700, 280, 60, 40))) }
function WrNear($a, $b, [int]$by = 14) {
  foreach ($i in 0..2) { if ([Math]::Abs([int]$a[$i] - [int]$b[$i]) -gt $by) { return $false } }
  return $true
}
function WrStart() {
  PfStart
  Pf settings set featureTips false | Out-Null
  Pf settings set theme light | Out-Null
  Start-Sleep -Seconds 2
  if (-not (PfFence 'Look')) {
    ClearFences | Out-Null
    Pf fence create --title 'Look' --rect '120,110,420,230' | Out-Null
    Start-Sleep -Seconds 2
  }
  ParkMouse
}
function WrLog([string]$pattern) { return @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match $pattern }) }

Case 'setup'
CloseWindows
Set-Culture en-US
$WrWas = (Get-ItemProperty 'HKCU:\Control Panel\Desktop').WallPaper
WrPicture "$PfRun\wr-green.png" 22 134 53
WrPicture "$PfRun\wr-blue.png" 30 70 170
$build = [Environment]::OSVersion.Version.Build
Log "Windows build $build; the box's wallpaper: $WrWas"

function WrGone() {
  trap { PfTrap $_; continue }
  Case 'G the file the picture was set from is gone'
  Copy-Item "$PfRun\wr-green.png" "$PfRun\wr-gone.png"
  WrSet "$PfRun\wr-gone.png"
  Start-Sleep -Seconds 12
  WrStart
  Start-Sleep -Seconds 7
  $refFence = WrFence; $refDesk = WrDesk
  Crop 'G-with-the-file' 100 90 700 290 | Out-Null
  PfQuit
  Check 'G0 with the file there: the desktop shows the picture and the fence its blurred copy' ((WrNear $refDesk @(22, 134, 53)) -and -not (WrNear $refFence @(244, 244, 244) 20)) "desktop $($refDesk -join ' '), fence $($refFence -join ' ')"
  Remove-Item "$PfRun\wr-gone.png"
  Start-Sleep -Seconds 4
  $desks = @(); $fences = @(); $rebuilt = @(); $told = 0
  foreach ($round in 1..3) {
    WrStart
    Start-Sleep -Seconds 13
    $d = WrDesk; $f = WrFence
    $desks += , $d; $fences += , $f
    $rebuilt += @(WrLog 'wallpaper refreshed').Count
    $told += @(WrLog 'wallpaper read: what it was built from.*asked_explorer=false.*windows_copies=1').Count
    Crop "G-file-gone-start-$round" 100 90 700 290 | Out-Null
    PfQuit
    Start-Sleep -Seconds 2
    $desks += , (WrDesk)
  }
  $deskText = ($desks | ForEach-Object { $_ -join ' ' }) -join ' / '
  $fenceText = ($fences | ForEach-Object { $_ -join ' ' }) -join ' / '
  $lost = @($desks | Where-Object { -not (WrNear $_ $refDesk) }).Count
  $off = @($fences | Where-Object { -not (WrNear $_ $refFence) }).Count
  Check 'G1 the desktop keeps its picture through three starts and ends of PecoFence' ($lost -eq 0) "the desktop after each start and each end: $deskText (with the file: $($refDesk -join ' '))"
  Check 'G2 the fence keeps the blurred picture, as with the file there' ($off -eq 0) "the fence in each run: $fenceText (with the file: $($refFence -join ' '))"
  Check 'G3 (new) the backdrop is not built again at every check' (@($rebuilt | Where-Object { $_ -gt 1 }).Count -eq 0) "lines 'wallpaper refreshed' in each run of 15 s: $($rebuilt -join ', ')"
  Check 'G4 (new) the log says that Explorer was not asked and that the picture is the copy Windows keeps' ($told -ge 3) "runs with that line: $told of 3"
  # Explorer's record of the picture left off, as a read of 0.5.5 or of another program leaves it
  # every second time: one object is made until its answer is empty.
  $answers = @()
  foreach ($k in 1..2) { $a = [Wr]::Ask(); $answers += "'$a'"; if (-not $a) { break } }
  WrStart
  Start-Sleep -Seconds 13
  $d1 = WrDesk; $f1 = WrFence
  Crop 'G-record-off-start' 100 90 700 290 | Out-Null
  $put = @(WrLog 'record of the picture was put back on.*picture_named=true').Count
  PfQuit
  Start-Sleep -Seconds 2
  $d2 = WrDesk
  Check 'G5 the desktop keeps its picture when Explorer''s record of it was off at the start' ((WrNear $d1 $refDesk) -and (WrNear $d2 $refDesk) -and (WrNear $f1 $refFence)) "the steps' object answered $($answers -join ', '); the desktop while PecoFence runs $($d1 -join ' '), after its end $($d2 -join ' '), the fence $($f1 -join ' ')"
  Check 'G6 (new) the log says that the record was put back on' ($put -ge 1) "lines: $put (Windows build $($build))"
}
if ($Part -match 'G') { WrGone }

function WrPlain() {
  trap { PfTrap $_; continue }
  Case 'P a desktop that lost its picture'
  Copy-Item "$PfRun\wr-green.png" "$PfRun\wr-gone2.png"
  WrSet "$PfRun\wr-gone2.png"
  Start-Sleep -Seconds 12
  $pic = WrDesk
  Remove-Item "$PfRun\wr-gone2.png"
  Start-Sleep -Seconds 4
  # As a read of 0.5.5 leaves it: one object that answers with no picture, then the desktop drawn
  # again (Windows' icons hidden and shown).
  $answers = @()
  foreach ($k in 1..2) { $a = [Wr]::Ask(); $answers += "'$a'"; if (-not $a) { break } }
  Start-Sleep -Milliseconds 800
  $view = [Wr]::Icons(); Start-Sleep -Milliseconds 2500; [Wr]::Icons() | Out-Null; Start-Sleep -Milliseconds 2500
  $plain = WrDesk
  Crop 'P-0-the-desktop-lost-its-picture' 100 90 700 290 | Out-Null
  if (WrNear $plain $pic) {
    Check 'P0 this Windows keeps the picture whatever is asked: nothing to bring back' $true "Windows build $($build); the steps' object answered $($answers -join ', '); icon view found: $view; the desktop $($plain -join ' ')"
    return
  }
  WrStart
  Start-Sleep -Seconds 6
  $back = WrDesk
  Crop 'P-1-after-the-start' 100 90 700 290 | Out-Null
  $waited = @(WrLog 'record of the wallpaper was off').Count
  PfQuit
  Start-Sleep -Seconds 2
  $end = WrDesk
  Check 'P1 (new) the desktop has its picture again after the start, and keeps it after the end' ((WrNear $back $pic) -and (WrNear $end $pic)) "without its picture before the start: $($plain -join ' '); after the start: $($back -join ' '); after the end: $($end -join ' '); the picture: $($pic -join ' ')"
  Check 'P2 (new) the log says that the icons waited for Explorer to have the picture' ($waited -ge 1) "lines: $waited"
}
if ($Part -match 'P') { WrPlain }

function WrNoMonitor() {
  trap { PfTrap $_; continue }
  Case 'M Explorer names no monitor with a rectangle'
  WrSet "$PfRun\wr-blue.png"
  Start-Sleep -Seconds 8
  WrStart
  Start-Sleep -Seconds 7
  $refFence = WrFence
  PfQuit
  $env:PECOFENCE_TEST_NO_MONITOR_RECT = '1'
  WrStart
  Start-Sleep -Seconds 13
  $f = WrFence
  Crop 'M-no-monitor-light' 100 90 700 290 | Out-Null
  $line = @(WrLog 'wallpaper read: what it was built from.*with_rectangle=0') | Select-Object -Last 1
  $bad = @(WrLog 'wallpaper unavailable at startup|retaining last backdrop|backdrop refresh deferred')
  Remove-Item Env:PECOFENCE_TEST_NO_MONITOR_RECT
  PfQuit
  Check 'M1 the fence has the blurred picture, as when Explorer names the monitor' (WrNear $f $refFence) "the fence $($f -join ' '), with Explorer's monitor $($refFence -join ' '); the solid colour of light mode is 244 244 244"
  Check 'M2 (new) the log has what Explorer listed and that the monitors Windows lists were used' ("$line" -match 'asked_explorer=true' -and "$line" -match 'rect_error=0x80004005' -and "$line" -match 'monitors=[1-9]' -and "$line" -match 'pictures=[1-9]') "$("$line" -replace '^\S+\s+', '')"
  Check 'M3 no read is given up for want of a monitor' ($bad.Count -eq 0) "lines about a wallpaper that is not ready: $($bad.Count)"
}
if ($Part -match 'M') { WrNoMonitor }

function WrReplaced() {
  trap { PfTrap $_; continue }
  Case 'R another picture saved over the file'
  $file = "$PfRun\wr-mine.png"
  [IO.File]::WriteAllBytes($file, [IO.File]::ReadAllBytes("$PfRun\wr-green.png"))
  WrSet $file
  Start-Sleep -Seconds 12
  WrStart
  Start-Sleep -Seconds 7
  $refFence = WrFence; $refDesk = WrDesk
  Check 'R0 the picture as set: the desktop shows it and the fence its blurred copy' ((WrNear $refDesk @(22, 134, 53)) -and -not (WrNear $refFence @(244, 244, 244) 20)) "desktop $($refDesk -join ' '), fence $($refFence -join ' ')"
  # While PecoFence runs (its check every 5 s): the blue picture written into the file.
  [IO.File]::WriteAllBytes($file, [IO.File]::ReadAllBytes("$PfRun\wr-blue.png"))
  Start-Sleep -Seconds 14
  $d = WrDesk; $f = WrFence
  Crop 'R-replaced-while-running' 100 90 700 290 | Out-Null
  $said = @(WrLog 'wallpaper read: what it was built from.*asked_explorer=false.*windows_copies=1 replaced=1').Count
  PfQuit
  Check 'R1 the desktop keeps the picture Windows copied' (WrNear $d $refDesk) "desktop $($d -join ' '), with the picture as set $($refDesk -join ' ')"
  Check 'R2 (new) the fence keeps it too: the check does not take the file''s new picture' (WrNear $f $refFence) "fence $($f -join ' '), with the picture as set $($refFence -join ' ')"
  Check 'R3 (new) the log says that the picture is Windows'' copy of a file that was replaced' ($said -ge 1) "lines: $said"
  # A start in that state. A new wallpaper object makes build 26100 read the file again, and
  # the desktop then changes to the new picture the next time Explorer draws it, at once or
  # much later (0.5.6: the fence had the new picture and the desktop the old one for the 20 s
  # looked at, or both the new one). No object is made in this state now: the desktop and
  # the fence keep the picture Windows copied.
  Start-Sleep -Seconds 2
  WrStart
  $seen = @(); $agree = 0
  foreach ($k in 1..10) {
    Start-Sleep -Seconds 2
    $d = WrDesk; $f = WrFence
    $old = WrNear $d $refDesk
    $seen += "$(if ($old) { 'old' } else { 'new' }) desktop $($d -join ' '), fence $($f -join ' ')"
    if ((WrNear $f $refFence) -eq $old) { $agree++ } else { $agree = 0 }
    if ($k -ge 4 -and $agree -ge 2) { break }
  }
  Crop 'R-start-with-the-file-replaced' 100 90 700 290 | Out-Null
  PfQuit
  Check 'R4 (new) after a start the desktop keeps the picture Windows copied, and the fence shows it' ($agree -ge 2 -and (WrNear $d $refDesk)) "every 2 s: $($seen -join ' | ') (Windows build $($build))"
  # The wallpaper set again from the same file: Windows reads it, and so do the fences.
  WrStart
  Start-Sleep -Seconds 7
  WrSet $file
  Start-Sleep -Seconds 13
  $d = WrDesk; $f = WrFence
  PfQuit
  Check 'R5 the same file set again: the desktop shows its new picture and the fence follows' ((WrNear $d @(30, 70, 170)) -and -not (WrNear $f $refFence)) "desktop $($d -join ' '), fence $($f -join ' '), with the first picture $($refFence -join ' ')"
}
if ($Part -match 'R') { WrReplaced }

function WrCannotShow() {
  trap { PfTrap $_; continue }
  Case 'W a file Windows cannot show'
  # The fence over the desktop's solid colour, for comparison.
  WrSet ''
  Start-Sleep -Seconds 8
  WrStart
  Start-Sleep -Seconds 7
  $refFence = WrFence; $refDesk = WrDesk
  PfQuit
  [IO.File]::WriteAllBytes("$PfRun\wr-cannot.png", [byte[]](1..200))
  WrSet "$PfRun\wr-cannot.png"
  Start-Sleep -Seconds 8
  WrStart
  Start-Sleep -Seconds 13
  $d = WrDesk; $f = WrFence
  Crop 'W-a-file-windows-cannot-show' 100 90 700 290 | Out-Null
  $warned = @(WrLog ' WARN .*(wallpaper|backdrop)')
  $failed = @(WrLog 'backdrops ready.*ok=false')
  PfQuit
  Check 'W1 the desktop shows its solid colour' (WrNear $d $refDesk) "desktop $($d -join ' '), with no picture chosen $($refDesk -join ' ')"
  Check 'W2 (new since 0.5.6) the fence is as over that colour' (WrNear $f $refFence) "fence $($f -join ' '), with no picture chosen $($refFence -join ' '); the solid fill of light mode is 244 244 244"
  Check 'W3 (new since 0.5.6) no decode is tried and failed, no warning' ($warned.Count -eq 0 -and $failed.Count -eq 0) "warnings: $($warned.Count), failed decodes: $($failed.Count)"
}
if ($Part -match 'W') { WrCannotShow }

function WrChecked() {
  trap { PfTrap $_; continue }
  Case 'C the backdrop beside the desktop itself'
  WrSet "$PfRun\wr-blue.png"
  Start-Sleep -Seconds 8
  PfStart -Script @('sleep 14000', 'feedback-info', 'sleep 3600000')
  Pf settings set featureTips false | Out-Null
  Pf settings set theme dark | Out-Null
  $fi = FeedbackInfo 30
  $line = @(WrLog '^\S+\s+INFO pecofence::app::visuals: backdrop check: ') | Select-Object -Last 1
  $b = if ("$line" -match 'backdrop=(-?\d+)') { [int]$Matches[1] } else { -2 }
  $d = if ("$line" -match 'desktop=(-?\d+)') { [int]$Matches[1] } else { -2 }
  $told = "$line" -replace '^\S+\s+INFO \S+ backdrop check: [^)]*\) ', ''
  # A black picture while PecoFence runs: the next line must read it as black (PrintWindow writes
  # the alpha of a picture it drew; a picture it did not draw stays all zero and is "unread").
  WrPicture "$PfRun\wr-black.png" 0 0 0
  $n0 = @(WrLog '^\S+\s+INFO pecofence::app::visuals: backdrop check: ').Count
  WrSet "$PfRun\wr-black.png"
  for ($i = 0; $i -lt 50 -and @(WrLog '^\S+\s+INFO pecofence::app::visuals: backdrop check: ').Count -le $n0; $i++) { Start-Sleep -Milliseconds 500 }
  Start-Sleep -Seconds 1
  $blackLines = @(WrLog '^\S+\s+INFO pecofence::app::visuals: backdrop check: ')
  $black = "$($blackLines | Select-Object -Last 1)"
  $bd = if ($black -match 'desktop=(-?\d+)') { [int]$Matches[1] } else { -2 }
  $blackTold = $black -replace '^\S+\s+INFO \S+ backdrop check: [^)]*\) ', ''
  PfQuit
  Check 'C1 (new) the log has the backdrop''s brightness beside the desktop''s own with the window that was read, and in the dark look they are close' ("$line" -match 'readable=true' -and "$line" -match 'what="?(Progman|WorkerW in Progman|wallpaper layer)' -and $b -ge 0 -and $d -ge 0 -and [Math]::Abs($b - $d) -le 20) "$told (Windows build $build)"
  Check 'C2 (new) the feedback form''s theme line ends with the two numbers' ("$($fi.system.theme)" -match "backdrop $b, desktop $d`$") "theme: $($fi.system.theme)"
  Check 'C3 (new) a black desktop is read as black, not as a picture that was not drawn' ($blackLines.Count -gt $n0 -and $black -match 'readable=true' -and $bd -ge 0 -and $bd -le 10) "lines $n0 to $($blackLines.Count); $blackTold"
}
if ($Part -match 'C') { WrChecked }

Case 'end'
if ($WrWas) { WrSet $WrWas }