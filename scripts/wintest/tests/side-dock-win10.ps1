# Docked fences (停靠到屏幕两侧) where Windows 10 differs from Windows 11: a taskbar at the side of the
# screen, and a change of resolution or scale, at which Windows itself moves and resizes the windows.
# Manual: a box of the Windows 10 kind (Windows Server 2022: box.sh create with WINTEST_AMI of a
# Windows_Server-2022-English-Full-Base image).
#   T  (any session) the taskbar at the left, at the right and at the top, with a window that covers the
#      strip, and one at the left that hides itself. It is dragged there. (After a restart of Explorer
#      with another side in the registry PecoFence gets no word of the new work area.)
#   M  (a console session with two virtual monitors, as side-dock-monitors.ps1 has it: 1920x1080 at 100 % as
#      the primary one, 2560x1440 at 150 % to its right) the first monitor's resolution and scale change
#      while its fences are docked, closed and open.
#   run.sh --box <box> tests/side-dock-win10.ps1                                          (4 min)
#   WINTEST_NO_RDP=1 run.sh --box <console box> --var Part=M tests/side-dock-win10.ps1     (3 min)
if (-not $Part) { $Part = 'T' }
. C:\pf\kit\mon2.ps1
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Sdw {
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
  struct DEVMODE {
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string dmDeviceName;
    public short dmSpecVersion, dmDriverVersion, dmSize, dmDriverExtra;
    public int dmFields, dmPositionX, dmPositionY, dmDisplayOrientation, dmDisplayFixedOutput;
    public short dmColor, dmDuplex, dmYResolution, dmTTOption, dmCollate;
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string dmFormName;
    public short dmLogPixels;
    public int dmBitsPerPel, dmPelsWidth, dmPelsHeight, dmDisplayFlags, dmDisplayFrequency, dmICMMethod, dmICMIntent, dmMediaType, dmDitherType, dmReserved1, dmReserved2, dmPanningWidth, dmPanningHeight;
  }
  [StructLayout(LayoutKind.Sequential)] public struct ABD { public int cb; public IntPtr hWnd; public uint msg, edge; public int L, T, R, B; public IntPtr lParam; }
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool EnumDisplaySettingsW(string dev, int mode, ref DEVMODE dm);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int ChangeDisplaySettingsExW(string dev, ref DEVMODE dm, IntPtr hwnd, uint flags, IntPtr param);
  [DllImport("shell32.dll")] static extern UIntPtr SHAppBarMessage(uint m, ref ABD d);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindowW(string c, string t);
  // The display's listed mode w x h, where it stands, as a dynamic change.
  public static string Mode(string gdi, int w, int h) {
    var dm = new DEVMODE(); dm.dmSize = (short)Marshal.SizeOf(typeof(DEVMODE));
    for (int i = 0; EnumDisplaySettingsW(gdi, i, ref dm); i++)
      if (dm.dmPelsWidth == w && dm.dmPelsHeight == h && dm.dmBitsPerPel == 32) { dm.dmFields = 0x40000 | 0x80000 | 0x100000 | 0x400000; return "" + ChangeDisplaySettingsExW(gdi, ref dm, IntPtr.Zero, 0, IntPtr.Zero); }
    return "no such mode";
  }
  public static void HideBar(bool on) { var d = new ABD(); d.cb = Marshal.SizeOf(typeof(ABD)); d.hWnd = FindWindowW("Shell_TrayWnd", null); d.lParam = (IntPtr)(on ? 1 : 2); SHAppBarMessage(10, ref d); }
}
'@
trap { PfTrap $_; continue }
function FWin($t) { return [G]::FindWindowW('PecoFence.Fence', $t) }
function At($t) { $w = (FenceGet $t).windowRect; return "$($w.x),$($w.y),$($w.w),$($w.h)" }
function Work0() { return @(PfJson monitor list | Sort-Object { $_.workArea.x })[0].workArea }
function StandIn() { $s = @(PfWindowsOf 'PecoFence.DockStrip'); return ($s -join ' ') }
function PfWindowsOf($class) { $h = [IntPtr]::Zero; while (($h = [Sdf]::FindWindowExW([IntPtr]::Zero, $h, $class, [NullString]::Value)) -ne [IntPtr]::Zero) { if ([G]::IsWindowVisible($h)) { $r = Rect $h; "$($r.L),$($r.T),$($r.R - $r.L),$($r.B - $r.T)" } } }
Add-Type -Namespace '' -Name Sdf -MemberDefinition '[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowExW(IntPtr p, IntPtr a, string c, string t);'
function Rest($x, $y) { [G]::MoveTo($x, $y); Start-Sleep -Milliseconds 120; [G]::MoveTo($x, $y + 1); Start-Sleep -Milliseconds 1300 }
function Away() { [G]::MoveTo(800, 520); Start-Sleep -Milliseconds 1400 }
# The taskbar dragged to a side of the screen, as a user does it (it must not be locked, see the setup).
$Mid = @{ left = @(3, 450); top = @(800, 3); right = @(1597, 450); bottom = @(800, 897) }
$script:Bar = 'bottom'
function TaskbarSide($side) {
  if ($side -eq $script:Bar) { return }
  $t = Rect ([G]::FindWindowW('Shell_TrayWnd', [NullString]::Value))
  # (An empty place of it, between the programs and the clock.)
  $x = if ($t.R - $t.L -gt 400) { 1000 } else { [int](($t.L + $t.R) / 2) }; $y = if ($t.B - $t.T -gt 400) { 560 } else { [int](($t.T + $t.B) / 2) }
  $to = $Mid[$side]
  [G]::MoveTo($x, $y); Start-Sleep -Milliseconds 300; MDown; Start-Sleep -Milliseconds 200; Glide $x $y $to[0] $to[1] 30 20; Start-Sleep -Milliseconds 400; MUp; Start-Sleep -Seconds 4
  $script:Bar = $side
  $w = Work0; $t = Rect ([G]::FindWindowW('Shell_TrayWnd', [NullString]::Value))
  Log "taskbar dragged to the $side; it is at $($t.L),$($t.T),$($t.R),$($t.B); work area $($w.x),$($w.y) $($w.w)x$($w.h)"
}

Case 'setup'
CloseWindows
$AnimWas = [Anim]::Get(); [Anim]::Set($true)
if ($Part -match 'T') {
  $adv = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced'
  $lock = (Get-ItemProperty $adv).TaskbarSizeMove
  if ($lock -ne 1) {
    Set-ItemProperty $adv TaskbarSizeMove 1 -Type DWord
    $me = (Get-Process -Id $PID).SessionId
    Get-Process explorer -ErrorAction SilentlyContinue | Where-Object { $_.SessionId -eq $me } | Stop-Process -Force; Start-Sleep -Seconds 10
  }
}
PfStart -Script (DumpScript) -Lang 'zh-CN'; Start-Sleep -Seconds 3
ClearFences | Out-Null
Pf settings set snapping.sizeToCells false | Out-Null
$PfAllowLogErrors = $true

if ($Part -match 'T') {
  Pf fence create --title 工作 --rect '500,160,340,260' | Out-Null
  Pf fence create --title 照片 --rect '900,160,340,260' | Out-Null
  Start-Sleep -Seconds 1
  Pf fence set 工作 dock left | Out-Null; Pf fence set 照片 dock right | Out-Null; Start-Sleep -Milliseconds 1600; Away
  $w = Work0; $a0 = At 工作; $b0 = At 照片
  Check 'T the taskbar at the bottom: both strips at their edges' ($a0 -eq '0,160,20,48' -and $b0 -eq "$($w.w - 20),160,20,48") "工作 $a0, 照片 $b0"
  foreach ($s in 'left', 'right', 'top') {
    Case "T the taskbar at the $s"
    TaskbarSide $s; Away
    $w = Work0; $r = $w.x + $w.w
    $a = At 工作; $b = At 照片
    Check "T $($s): the work area is what the taskbar leaves" ($(if ($s -eq 'left') { $w.x -gt 20 } elseif ($s -eq 'right') { $r -lt 1590 } else { $w.y -gt 20 })) "$($w.x),$($w.y) $($w.w)x$($w.h)"
    Check "T $($s): the strips lie at the edges of the work area, beside the taskbar" ($a -eq "$($w.x),$($w.y + 160),20,48" -and $b -eq "$($r - 20),$($w.y + 160),20,48") "工作 $a, 照片 $b"
    Rest ($w.x + 8) ($w.y + 180)
    Check "T $($s): the left one opens beside its strip" ((At 工作) -eq "$($w.x + 22),$($w.y + 160),340,260" -and (StandIn) -eq $a) "工作 $(At 工作), strip $(StandIn)"
    Shot "T-$($s)-left-open"
    Rest ($r - 8) ($w.y + 180)
    Check "T $($s): the right one opens beside its strip, and the first closes" ((At 照片) -eq "$($r - 22 - 340),$($w.y + 160),340,260" -and (At 工作) -eq $a) "照片 $(At 照片), 工作 $(At 工作)"
    Away
    Start-Process notepad.exe -WindowStyle Maximized; Start-Sleep -Seconds 4
    Rest ($w.x) ($w.y + 180)
    $o = At 工作; $c = [W]::RootClassAt(($w.x + 150), ($w.y + 300)); Away
    Check "T $($s): under a maximised window the left one opens at its edge, and goes back" ($o -eq "$($w.x + 22),$($w.y + 160),340,260" -and $c -match 'PecoFence.Fence' -and [W]::RootClassAt(($w.x + 8), ($w.y + 180)) -notmatch 'PecoFence') "工作 $o, over it $c, after it $([W]::RootClassAt(($w.x + 8), ($w.y + 180)))"
    CloseWindows; Start-Sleep -Seconds 1
    if ($s -eq 'left') {
      Case 'T the taskbar at the left hides itself'
      # (With the keyboard on it, as after the drag, it does not hide.)
      [Sdw]::HideBar($true); [G]::Click(800, 520); Start-Sleep -Seconds 5; Away
      $h = Work0
      Check 'T hidden: the strip lies at the edge of the screen' ($h.x -eq 0 -and (At 工作) -eq '0,160,20,48') "work area from $($h.x), 工作 $(At 工作)"
      Rest 9 180
      Check 'T hidden: the fence opens from its strip' ((At 工作) -eq '22,160,340,260') "工作 $(At 工作)"
      Shot 'T-hidden-open'; Away
      [G]::MoveTo(0, 600); Start-Sleep -Milliseconds 1800; Shot 'T-hidden-bar-out'
      $bar = [W]::RootClassAt(5, 600); Away; Start-Sleep -Seconds 2
      Check 'T hidden: the taskbar comes over the strip and goes again' ($bar -match 'Shell_TrayWnd' -and (At 工作) -eq '0,160,20,48' -and [W]::RootClassAt(9, 180) -match 'PecoFence.Fence') "at the edge $bar, then $([W]::RootClassAt(9, 180)), 工作 $(At 工作)"
      [Sdw]::HideBar($false); Start-Sleep -Seconds 5
    }
  }
  TaskbarSide bottom; Away
  Check 'T the taskbar back at the bottom: both strips are where they were, docked' ((At 工作) -eq $a0 -and (At 照片) -eq $b0 -and (FenceGet 工作).dock -eq 'left' -and (FenceGet 照片).dock -eq 'right') "工作 $(At 工作), 照片 $(At 照片)"
}

if ($Part -match 'M') {
  $mons = @(PfJson monitor list | Sort-Object { $_.workArea.x })
  Log "monitors: $(($mons | ForEach-Object { "$($_.workArea.x),$($_.workArea.y) $($_.workArea.w)x$($_.workArea.h) dpi $($_.dpi)" }) -join ' | ')"
  $gdi = @(([Mon2]::Dpi('', 0)).Trim() -split "\r?\n" | Where-Object { $_ -match '\|100' })[0] -replace '\|.*', ''
  Pf fence create --title 工作 --rect '500,200,340,260' | Out-Null
  Pf fence create --title 照片 --rect '900,300,340,260' | Out-Null
  Pf fence create --title 下载 --rect "$($mons[1].workArea.x + 300),400,390,300" | Out-Null
  Start-Sleep -Seconds 1
  Pf fence set 工作 dock left | Out-Null; Pf fence set 照片 dock right | Out-Null; Pf fence set 下载 dock left | Out-Null; Start-Sleep -Milliseconds 1700; Away
  function All3() { return "$(At 工作) $(At 照片) $(At 下载)" }
  # Where the three strips belong: z the first monitor's scale, right its right edge.
  function Px($v, $z) { return [int][math]::Round($v * $z, [MidpointRounding]::AwayFromZero) }
  function Want3($z, $right) { $p = { param($v) Px $v $z }; return "0,$(& $p 200),$(& $p 20),$(& $p 48) $($right - (& $p 20)),$(& $p 300),$(& $p 20),$(& $p 48) $right,400,30,72" }
  function WantOpen($z, $right) { $g = (Px 20 $z) + (Px 2 $z); $fw = Px 340 $z; $fh = Px 260 $z; return "$g,$(Px 200 $z),$fw,$fh $($right - $g - $fw),$(Px 300 $z),$fw,$fh $right,400,30,72" }
  $start = All3
  Check 'M before: three strips at their edges' ($start -eq (Want3 1 1920)) "$start, wanted $(Want3 1 1920)"
  # (Other modes for the open fences: PecoFence keeps a layout per set of monitors, and the one of
  # the first round has them rolled up.)
  foreach ($open in $false, $true) {
    $how = if ($open) { 'open' } else { 'closed' }
    if ($open) { Pf fence unroll 工作 | Out-Null; Pf fence unroll 照片 | Out-Null; Start-Sleep -Milliseconds 1200; $start = All3; Log "open: $start, strips $(StandIn)" }
    $other = if ($open) { @('2560x1440', 2560, 1440) } else { @('1600x900', 1600, 900) }
    foreach ($c in $other, @('1920x1080', 1920, 1080)) {
      Case "M $how, the first monitor to $($c[0])"
      $r = [Sdw]::Mode($gdi, $c[1], $c[2]); Start-Sleep -Seconds 9; Away
      $now = All3
      # (Windows gives 2560x1440 the 125 % it recommends there.)
      $z = @(PfJson monitor list | Sort-Object { $_.workArea.x })[0].dpi / 96
      if (-not $open) {
        Check "M $($how), $($c[0]): the strips lie at their edges" ($now -eq (Want3 1 $c[1])) "mode $($r): $now, wanted $(Want3 1 $c[1])"
        Rest 8 220; $o = At 工作; $si = StandIn; Away
        Check "M $($how), $($c[0]): it opens from there" ($o -eq '22,200,340,260' -and $si -eq '0,200,20,48') "$o, strip $si"
      } else {
        $w1 = WantOpen $z $c[1]
        Check "M $($how), $($c[0]) at $($z * 100) %: the fences stay open beside their strips" ($now -eq $w1 -and (StandIn) -match "\b0,$(Px 200 $z),$(Px 20 $z),$(Px 48 $z)\b" -and (StandIn) -match "\b$($c[1] - (Px 20 $z)),$(Px 300 $z),$(Px 20 $z),$(Px 48 $z)\b") "mode $($r): $now, wanted $w1, strips $(StandIn)"
      }
    }
    foreach ($p in $(if ($open) { 125 } else { 150 }), 100) {
      Case "M $how, the first monitor to $p %"
      $z = $p / 100
      [Mon2]::Dpi($gdi, $p) | Out-Null; Start-Sleep -Seconds 9; Away
      $now = All3
      if (-not $open) {
        Check "M $($how), $p %: the strips lie at their edges in that scale" ($now -eq (Want3 $z 1920)) "$now, wanted $(Want3 $z 1920)"
        Rest 8 ([int](220 * $z)); $o = At 工作; $si = StandIn; Away
        Check "M $($how), $p %: it opens from there" ($o -eq "$([int](22 * $z)),$([int](200 * $z)),$([int](340 * $z)),$([int](260 * $z))" -and $si -eq "0,$([int](200 * $z)),$([int](20 * $z)),$([int](48 * $z))") "$o, strip $si"
      } else {
        $w1 = WantOpen $z 1920
        Check "M $($how), $p %: the fences stay open beside their strips" ($now -eq $w1) "$now, wanted $w1, strips $(StandIn)"
        ShotAll "M-open-$p"
      }
    }
    Check "M $($how): after all of it everything is where it was" ((All3) -eq $start -and (FenceGet 工作).dock -eq 'left' -and (FenceGet 照片).dock -eq 'right' -and (FenceGet 下载).dock -eq 'left') "$(All3), was $start"
  }
}

Case 'end'
[Anim]::Set($AnimWas)
if (PfAlive) { PfQuit }
