# Fences docked at the shared edge of two monitors of different scales (停靠到屏幕两侧): each strip on
# its own monitor, the pointer crossing both, the open fence dragged to the other monitor's edge, a
# window over the edge, one monitor taken away and brought back.
# Manual: a console session with two virtual monitors, the first one the primary at 0,0 and the
# second to its right, as hyperv/vdd-prep.ps1 and hyperv/vdd-two-monitors.ps1 leave it:
#   WINTEST_NO_RDP=1 run.sh --box <console box> --var First=1920x1080@100 --var Second=2560x1440@150 hyperv/vdd-two-monitors.ps1
#   WINTEST_NO_RDP=1 run.sh --box <console box> tests/side-dock-monitors.ps1      (2 min)
. C:\pf\kit\mon2.ps1
Add-Type @'
using System; using System.Collections.Generic; using System.Runtime.InteropServices;
public static class MonSets {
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
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int ChangeDisplaySettingsExW(string dev, ref DEVMODE dm, IntPtr hwnd, uint flags, IntPtr param);
  [DllImport("user32.dll")] static extern int GetDisplayConfigBufferSizes(uint flags, out uint paths, out uint modes);
  [DllImport("user32.dll")] static extern int QueryDisplayConfig(uint flags, ref uint nPaths, byte[] paths, ref uint nModes, byte[] modes, IntPtr topology);
  [DllImport("user32.dll")] static extern int SetDisplayConfig(uint nPaths, byte[] paths, uint nModes, byte[] modes, uint flags);
  static Dictionary<string, object[]> kept = new Dictionary<string, object[]>();
  // The displays that are in the desktop now (QDC_ONLY_ACTIVE_PATHS), with their places and modes, kept under a name.
  public static string Keep(string name) {
    uint np, nm; int r = GetDisplayConfigBufferSizes(2, out np, out nm); if (r != 0) return "sizes " + r;
    var p = new byte[np * 72]; var m = new byte[nm * 64];
    r = QueryDisplayConfig(2, ref np, p, ref nm, m, IntPtr.Zero); if (r != 0) return "query " + r;
    kept[name] = new object[] { np, p, nm, m };
    return np + " displays";
  }
  // Windows goes to a kept set in one change (SDC_APPLY | SDC_USE_SUPPLIED_DISPLAY_CONFIG | SDC_ALLOW_CHANGES).
  public static int Go(string name) {
    var k = kept[name];
    return SetDisplayConfig((uint)k[0], (byte[])k[1], (uint)k[2], (byte[])k[3], 0x80 | 0x20 | 0x400);
  }
  // Takes a display out of the desktop (size 0 x 0), as a dynamic change.
  public static int Out(string gdi) {
    var dm = new DEVMODE(); dm.dmSize = (short)Marshal.SizeOf(typeof(DEVMODE));
    dm.dmFields = 0x20 | 0x80000 | 0x100000;
    return ChangeDisplaySettingsExW(gdi, ref dm, IntPtr.Zero, 0, IntPtr.Zero);
  }
}
'@
Add-Type -Namespace Sd -Name M -MemberDefinition @'
[DllImport("user32.dll")] static extern void mouse_event(uint f, int dx, int dy, uint data, UIntPtr extra);
[DllImport("user32.dll")] static extern int GetSystemMetrics(int i);
// The pointer to a point of the virtual screen (px of any monitor), as real mouse input.
public static void Move(int x, int y) {
  int vx = GetSystemMetrics(76), vy = GetSystemMetrics(77), vw = GetSystemMetrics(78), vh = GetSystemMetrics(79);
  mouse_event(0xC001, (int)Math.Ceiling((x - vx) * 65536.0 / vw), (int)Math.Ceiling((y - vy) * 65536.0 / vh), 0, UIntPtr.Zero);
}
'@
trap { PfTrap $_; continue }
function FWin($t) { return [G]::FindWindowW('PecoFence.Fence', $t) }
function At($t) { $w = (FenceGet $t).windowRect; return "$($w.x),$($w.y),$($w.w),$($w.h)" }
function Go($x0, $y0, $x1, $y1, $n = 10, $ms = 14) { for ($i = 1; $i -le $n; $i++) { [Sd.M]::Move([int]($x0 + ($x1 - $x0) * $i / $n), [int]($y0 + ($y1 - $y0) * $i / $n)); Start-Sleep -Milliseconds $ms } }
function Rest($x, $y) { [Sd.M]::Move($x, $y); Start-Sleep -Milliseconds 120; [Sd.M]::Move($x, $y + 1); Start-Sleep -Milliseconds 1300 }
function Away() { [Sd.M]::Move(960, 900); Start-Sleep -Milliseconds 1400 }
Case 'setup'
CloseWindows
$AnimWas = [Anim]::Get(); [Anim]::Set($true)
$m = @(PfStart -Script (DumpScript) -Lang 'zh-CN'); Start-Sleep -Seconds 3
$mons = @(PfJson monitor list | Sort-Object { $_.workArea.x })
Log "monitors: $(($mons | ForEach-Object { "$($_.workArea.x),$($_.workArea.y) $($_.workArea.w)x$($_.workArea.h) scale $($_.scale) dpi $($_.dpi)" }) -join ' | ')"
$edge = $mons[1].workArea.x; $z = 1.5; $bot = $mons[0].workArea.h
ClearFences | Out-Null
Pf settings set snapping.sizeToCells false | Out-Null
Pf fence create --title 工作 --rect '1400,200,340,260' | Out-Null
Pf fence create --title 照片 --rect "$($edge + 300),300,390,300" | Out-Null
Start-Sleep -Seconds 1
Case 'both sides of the shared edge'
Pf fence set 工作 dock right | Out-Null; Pf fence set 照片 dock left | Out-Null; Start-Sleep -Milliseconds 1600; Away
$a = At 工作; $b = At 照片
Check 'each strip lies on its own monitor, in the size of its scale' ($a -eq "$($edge - 20),200,20,48" -and $b -eq "$edge,300,30,72") "工作 $a, 照片 $b"
[Sd.M]::Move(($edge - 200), 320); Start-Sleep -Milliseconds 300
Go ($edge - 200) 320 ($edge + 200) 320 16 12; Start-Sleep -Milliseconds 900
Check 'the pointer that crosses the edge opens nothing' ((At 工作) -eq $a -and (At 照片) -eq $b) "工作 $(At 工作), 照片 $(At 照片)"
Rest ($edge - 8) 220
Check 'at rest on the left one its fence opens to the left' ((At 工作) -eq "$($edge - 22 - 340),200,340,260" -and (At 照片) -eq $b) "工作 $(At 工作)"
ShotAll 'left-open'
Rest ($edge + 10) 330
Check 'at rest on the right one the other opens to the right, at its scale, and the first closes' ((At 照片) -eq "$($edge + 33),300,390,300" -and (At 工作) -eq $a) "照片 $(At 照片), 工作 $(At 工作)"
ShotAll 'right-open'
Away
Case 'to the edge of the other monitor'
Rest ($edge - 8) 220
$w = (FenceGet 工作).windowRect
[Sd.M]::Move($w.x + 120, $w.y + 18); Start-Sleep -Milliseconds 200; MDown; Start-Sleep -Milliseconds 120
$tx = $edge + $mons[1].workArea.w - 10
Go ($w.x + 120) ($w.y + 18) $tx 500 30 18; Start-Sleep -Milliseconds 200; MUp; Start-Sleep -Milliseconds 900; Away
$g = FenceGet 工作; $right = $edge + $mons[1].workArea.w
Check 'dragged to the outer edge of the other monitor it is docked there, in that scale' ($g.dock -eq 'right' -and $g.windowRect.x -eq ($right - 30) -and $g.windowRect.w -eq 30) "dock $($g.dock) at $(At 工作), the edge is $right"
Rest ($right - 10) ($g.windowRect.y + 30)
$o = (FenceGet 工作).windowRect
Check 'and opens from there' ($o.x + $o.w -eq $right - 33 -and $o.w -eq 510) "$(At 工作)"
Away
Pf fence move-to-monitor 工作 1 2>$null | Out-Null
Pf fence set 工作 dock none | Out-Null; Start-Sleep -Milliseconds 900
Pf fence move 工作 --x 1400 --y 200 | Out-Null; Pf fence resize 工作 --w 340 --h 260 | Out-Null; Pf fence set 工作 dock right | Out-Null; Start-Sleep -Milliseconds 1200; Away
Case 'a window over the shared edge'
Start-Process notepad.exe; Start-Sleep -Seconds 4
$np = @(Get-Process notepad | Where-Object { $_.MainWindowHandle -ne 0 })[0].MainWindowHandle
[void][L]::MoveWindow($np, ($edge - 700), 100, 1400, 800, $true); Start-Sleep -Milliseconds 800
$t0 = [W]::RootClassAt(($edge - 8), 220)
[Sd.M]::Move(($edge - 300), 222); Start-Sleep -Milliseconds 200; Go ($edge - 300) 222 ($edge - 1) 222 10 14; Start-Sleep -Milliseconds 1300
Check 'at rest at the edge under a window the fence of that monitor opens in front of it' ($t0 -notmatch 'PecoFence' -and (At 工作) -match "^$($edge - 22 - 340)," -and [W]::RootClassAt(($edge - 200), 300) -match 'PecoFence.Fence' -and (At 照片) -eq $b) "covered by $t0, 工作 $(At 工作), over it $([W]::RootClassAt(($edge - 200), 300)), 照片 $(At 照片)"
Away
Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep -Seconds 1
Case 'one monitor less'
$PfAllowLogErrors = $true
$a = At 工作; $b = At 照片
Log "both: $([MonSets]::Keep('both'))"
$second = @(([Mon2]::Dpi('', 0)).Trim() -split "\r?\n" | Where-Object { $_ -match '\|150' })[0] -replace '\|.*', ''
Log "out $second : $([MonSets]::Out($second))"; Start-Sleep -Seconds 7
Log "alone: $([MonSets]::Keep('alone'))"
$one = @(PfJson monitor list)
$c = At 照片; $d = At 工作
Check 'the monitor gone, its strip lies at the same side of the one that is left' ($one.Count -eq 1 -and $c -match '^0,\d+,20,48$' -and $d -eq $a) "$($one.Count) monitors, 照片 $c, 工作 $d"
$y = [int](($c -split ',')[1]) + 20
Rest 8 $y
Check 'and opens there' ((At 照片) -match '^22,\d+,260,200$') "$(At 照片)"
Away
Log "back: $([MonSets]::Go('both'))"; Start-Sleep -Seconds 8
Check 'the monitor back, both strips are where they were' ((At 照片) -eq $b -and (At 工作) -eq $a) "照片 $(At 照片), was $b; 工作 $(At 工作), was $a"
Rest ($edge + 10) 330
Check 'and it opens there again' ((At 照片) -eq "$($edge + 33),300,390,300") "$(At 照片)"
Away
Case 'end'
[Anim]::Set($AnimWas)
if (PfAlive) { PfQuit }
