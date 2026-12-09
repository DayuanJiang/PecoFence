# Two virtual monitors with different scales on a test box, for steps that need them (fence menus,
# the new-fence offer, moves between monitors): the first one 3840 x 2160 at 175 % as the primary
# at 0,0, the second 2560 x 1440 at 200 % to its right, the box's own basic display out of the
# desktop. --var First=3840x2160@175 and --var Second=2560x1440@200 give other sizes and scales (a
# size must be listed in vdd_settings.xml).
# Before: the box's user is signed in on the console (an RDP session gives every monitor one
# scale): end the box's RDP loop and client, restart the box, and run the steps from a kit whose
# box.sh "up" waits for the console session; then hyperv/vdd-prep.ps1 as Administrator with the
# driver files and a vdd_settings.xml of count 2 in C:\pf\extra\vdd.
#   run.sh --box <console box> scripts/wintest/hyperv/vdd-two-monitors.ps1      (under a minute)
# The modes are set as dynamic changes, one display at a time. On a Server 2025 fleet box the basic
# display, while it is the primary one, does not leave that way (-1): it is taken out through the
# registry form (CDS_UPDATEREGISTRY) first, which makes the first virtual monitor the primary one
# and leaves the basic display beside it; from then on the registry form is refused (-1) and the
# dynamic one takes the basic display out and sets the modes. They are for the session as it is:
# set them again after a restart. The system DPI stays the one of the sign-in (96).
. C:\pf\kit\mon2.ps1
Add-Type @'
using System; using System.Collections.Generic; using System.Runtime.InteropServices;
public static class Vdd2 {
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
  struct DISPLAY_DEVICE { public int cb; [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string DeviceName; [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string DeviceString; public int StateFlags; [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string DeviceID; [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string DeviceKey; }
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
  [StructLayout(LayoutKind.Sequential)] struct RECT { public int l, t, r, b; }
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] struct MONITORINFOEX { public int cbSize; public RECT rc, work; public int flags; [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string dev; }
  delegate bool MonProc(IntPtr h, IntPtr dc, IntPtr rc, IntPtr p);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool EnumDisplayDevicesW(string dev, uint i, ref DISPLAY_DEVICE dd, uint flags);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool EnumDisplaySettingsW(string dev, int mode, ref DEVMODE dm);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int ChangeDisplaySettingsExW(string dev, ref DEVMODE dm, IntPtr hwnd, uint flags, IntPtr param);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int ChangeDisplaySettingsExW(string dev, IntPtr dm, IntPtr hwnd, uint flags, IntPtr param);
  [DllImport("user32.dll")] static extern bool EnumDisplayMonitors(IntPtr dc, IntPtr clip, MonProc cb, IntPtr p);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool GetMonitorInfoW(IntPtr h, ref MONITORINFOEX mi);
  // "name|adapter text|attached" per display of the adapters, one per line.
  public static string Displays() {
    var l = new List<string>();
    var dd = new DISPLAY_DEVICE(); dd.cb = Marshal.SizeOf(typeof(DISPLAY_DEVICE));
    for (uint i = 0; EnumDisplayDevicesW(null, i, ref dd, 0); i++) l.Add(dd.DeviceName + "|" + dd.DeviceString + "|" + (dd.StateFlags & 1));
    return string.Join("\n", l.ToArray());
  }
  // The display's listed mode w x h at x, y, as a dynamic change; the result of ChangeDisplaySettingsEx ("no such mode" when it is not listed).
  public static string Set(string gdi, int w, int h, int x, int y) {
    var dm = new DEVMODE(); dm.dmSize = (short)Marshal.SizeOf(typeof(DEVMODE));
    for (int i = 0; EnumDisplaySettingsW(gdi, i, ref dm); i++) {
      if (dm.dmPelsWidth == w && dm.dmPelsHeight == h && dm.dmBitsPerPel == 32) {
        dm.dmPositionX = x; dm.dmPositionY = y; dm.dmFields = 0x20 | 0x40000 | 0x80000 | 0x100000 | 0x400000;
        return "" + ChangeDisplaySettingsExW(gdi, ref dm, IntPtr.Zero, 0, IntPtr.Zero);
      }
    }
    return "no such mode";
  }
  // Takes a display out of the desktop (size 0 x 0), as a dynamic change.
  public static string Off(string gdi) {
    var dm = new DEVMODE(); dm.dmSize = (short)Marshal.SizeOf(typeof(DEVMODE));
    dm.dmFields = 0x20 | 0x80000 | 0x100000;
    return "" + ChangeDisplaySettingsExW(gdi, ref dm, IntPtr.Zero, 0, IntPtr.Zero);
  }
  // The same through the registry form (written without a reset, then one apply): "result,apply".
  public static string OffSaved(string gdi) {
    var dm = new DEVMODE(); dm.dmSize = (short)Marshal.SizeOf(typeof(DEVMODE));
    dm.dmFields = 0x20 | 0x80000 | 0x100000;
    int r1 = ChangeDisplaySettingsExW(gdi, ref dm, IntPtr.Zero, 0x10000000 | 1, IntPtr.Zero);
    int r2 = ChangeDisplaySettingsExW(null, IntPtr.Zero, IntPtr.Zero, 0, IntPtr.Zero);
    return r1 + "," + r2;
  }
  // "name x,y wxh work x,y wxh [primary]" per monitor of the desktop as it is now, physical px.
  // (Windows.Forms.Screen keeps its first answer in a script without a message loop.)
  public static string Now() {
    var l = new List<string>();
    EnumDisplayMonitors(IntPtr.Zero, IntPtr.Zero, delegate(IntPtr h, IntPtr dc, IntPtr rc, IntPtr p) {
      var mi = new MONITORINFOEX(); mi.cbSize = Marshal.SizeOf(typeof(MONITORINFOEX));
      if (GetMonitorInfoW(h, ref mi)) l.Add(mi.dev + " " + mi.rc.l + "," + mi.rc.t + " " + (mi.rc.r - mi.rc.l) + "x" + (mi.rc.b - mi.rc.t) + " work " + mi.work.l + "," + mi.work.t + " " + (mi.work.r - mi.work.l) + "x" + (mi.work.b - mi.work.t) + ((mi.flags & 1) != 0 ? " primary" : ""));
      return true; }, IntPtr.Zero);
    return string.Join(" | ", l.ToArray());
  }
}
'@
if (-not $First) { $First = '3840x2160@175' }
if (-not $Second) { $Second = '2560x1440@200' }
function Want([string]$s) { if ($s -match '^(\d+)x(\d+)@(\d+)$') { return @([int]$Matches[1], [int]$Matches[2], [int]$Matches[3]) }; throw "not a size and scale: $s" }
function St([string]$what) { Log "$what -> $([Vdd2]::Now()) ;; $(([Mon2]::Dpi('', 0)).Trim() -replace "\r?\n", ' / ')" }
Case 'two virtual monitors'
$wa = Want $First; $wb = Want $Second
$all = @(([Vdd2]::Displays()) -split "\n" | ForEach-Object { $p = $_.Trim() -split '\|'; [pscustomobject]@{ name = $p[0]; text = $p[1]; on = ($p[2] -eq '1') } })
$virt = @($all | Where-Object { $_.text -match 'Virtual|MTT|Idd' -and $_.on })
$other = @($all | Where-Object { $_.text -notmatch 'Virtual|MTT|Idd' -and $_.on })
Log "session: $((query user 2>&1 | Out-String).Trim() -replace "\r?\n", ' / ')"
St 'start'
Check 'the session has two virtual monitors' ($virt.Count -ge 2) "virtual: $(($virt | ForEach-Object { $_.name }) -join ', '); others attached: $(($other | ForEach-Object { "$($_.name) $($_.text)" }) -join ', ')"
if ($virt.Count -ge 2) {
  $da = $virt[0].name; $db = $virt[1].name
  # Scales of an earlier run go back to 100 % first.
  [Mon2]::Dpi($da, 100) | Out-Null; Start-Sleep -Seconds 2; [Mon2]::Dpi($db, 100) | Out-Null; Start-Sleep -Seconds 3
  # The first virtual monitor takes the primary's place when the basic display leaves.
  foreach ($o in $other) {
    $off = [Vdd2]::Off($o.name); Log "$($o.name) off: $off"; Start-Sleep -Seconds 4
    if ($off -ne '0') {
      Log "$($o.name) off through the registry form: $([Vdd2]::OffSaved($o.name))"; Start-Sleep -Seconds 5
      St 'after the registry form'
      if ([Vdd2]::Now() -match [regex]::Escape($o.name)) { Log "$($o.name) off: $([Vdd2]::Off($o.name))"; Start-Sleep -Seconds 4 }
    }
  }
  St 'after the other displays left'
  Log "A $da to $($wa[0]) x $($wa[1]) at 0,0: $([Vdd2]::Set($da, $wa[0], $wa[1], 0, 0))"; Start-Sleep -Seconds 5
  Log "B $db to $($wb[0]) x $($wb[1]) at $($wa[0]),0: $([Vdd2]::Set($db, $wb[0], $wb[1], $wa[0], 0))"; Start-Sleep -Seconds 5
  St 'after the modes'
  [Mon2]::Dpi($da, $wa[2]) | Out-Null; Start-Sleep -Seconds 3; [Mon2]::Dpi($db, $wb[2]) | Out-Null; Start-Sleep -Seconds 4
  St 'after the scales'
  $now = [Vdd2]::Now(); $dpi = ([Mon2]::Dpi('', 0)).Trim()
  Check "two monitors: $First as the primary one and $Second to its right" (@($now -split ' \| ').Count -eq 2 -and $now -match " 0,0 $($wa[0])x$($wa[1]) .* primary" -and $now -match " $($wa[0]),0 $($wb[0])x$($wb[1]) " -and $dpi -match "\|$($wa[2])" -and $dpi -match "\|$($wb[2])") "$now; $($dpi -replace "\r?\n", ' / ')"
  ShotAll 'monitors'
}
