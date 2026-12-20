# Virtual monitors on a test box as a report lists them: any number the driver has, each with its
# size, scale, place and rotation (vdd-two-monitors.ps1 beside this file is the same for two
# monitors side by side and stays for the steps that name it).
#   --var "Spec=2560x1440@150@0,0;3072x1920@200@-3072,0"
#   --var "Spec=1920x1080@100@0,0;1080x1920@100@1920,0@90;1080x1920@100@-1080,-135@90"
# An entry is WxH@scale@x,y[@rot]; the first one is the primary monitor at 0,0. With rot 90 or 270
# the mode HxW is set first and then turned (dmDisplayOrientation), so that W x H is what the
# desktop has: a monitor turned by Windows, as one set to portrait in Windows' display settings is,
# not a mode that is taller than wide. The driver takes the rotation (Server 2025, 2026-12-20).
# Before: the box's user is signed in on the console (end the box's RDP loop and client, restart
# the box), hyperv/vdd-prep.ps1 as Administrator with the driver files and a vdd_settings.xml that
# has the monitor count and lists every size (unturned) in C:\pf\extra\vdd. Then
#   WINTEST_NO_RDP=1 run.sh --box <console box> --var "Spec=..." scripts/wintest/hyperv/vdd-monitors.ps1      (a minute)
# The modes are dynamic changes, as in vdd-two-monitors.ps1: they hold for the session.
. C:\pf\kit\mon2.ps1
Add-Type @'
using System; using System.Collections.Generic; using System.Runtime.InteropServices;
public static class VddN {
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
  public static string Displays() {
    var l = new List<string>();
    var dd = new DISPLAY_DEVICE(); dd.cb = Marshal.SizeOf(typeof(DISPLAY_DEVICE));
    for (uint i = 0; EnumDisplayDevicesW(null, i, ref dd, 0); i++) l.Add(dd.DeviceName + "|" + dd.DeviceString + "|" + (dd.StateFlags & 1));
    return string.Join("\n", l.ToArray());
  }
  // The display's listed mode w x h at x, y, as a dynamic change.
  public static string Set(string gdi, int w, int h, int x, int y) {
    var dm = new DEVMODE(); dm.dmSize = (short)Marshal.SizeOf(typeof(DEVMODE));
    for (int i = 0; EnumDisplaySettingsW(gdi, i, ref dm); i++) {
      if (dm.dmPelsWidth == w && dm.dmPelsHeight == h && dm.dmBitsPerPel == 32) {
        dm.dmPositionX = x; dm.dmPositionY = y; dm.dmDisplayOrientation = 0; dm.dmFields = 0x20 | 0x80 | 0x40000 | 0x80000 | 0x100000 | 0x400000;
        return "" + ChangeDisplaySettingsExW(gdi, ref dm, IntPtr.Zero, 0, IntPtr.Zero);
      }
    }
    return "no such mode";
  }
  // Turns the display's current mode (rot 1 = 90, 3 = 270 degrees) and places it: width and height swap.
  public static string Turn(string gdi, int rot, int x, int y) {
    var dm = new DEVMODE(); dm.dmSize = (short)Marshal.SizeOf(typeof(DEVMODE));
    if (!EnumDisplaySettingsW(gdi, -1, ref dm)) return "no current mode";
    int w = dm.dmPelsWidth, h = dm.dmPelsHeight;
    if ((dm.dmDisplayOrientation & 1) != (rot & 1)) { dm.dmPelsWidth = h; dm.dmPelsHeight = w; }
    dm.dmDisplayOrientation = rot; dm.dmPositionX = x; dm.dmPositionY = y;
    dm.dmFields = 0x20 | 0x80 | 0x80000 | 0x100000;
    return "" + ChangeDisplaySettingsExW(gdi, ref dm, IntPtr.Zero, 0, IntPtr.Zero) + " (was " + w + "x" + h + ")";
  }
  // The place alone.
  public static string Place(string gdi, int x, int y) {
    var dm = new DEVMODE(); dm.dmSize = (short)Marshal.SizeOf(typeof(DEVMODE));
    if (!EnumDisplaySettingsW(gdi, -1, ref dm)) return "no current mode";
    dm.dmPositionX = x; dm.dmPositionY = y; dm.dmFields = 0x20;
    return "" + ChangeDisplaySettingsExW(gdi, ref dm, IntPtr.Zero, 0, IntPtr.Zero);
  }
  public static string Off(string gdi) {
    var dm = new DEVMODE(); dm.dmSize = (short)Marshal.SizeOf(typeof(DEVMODE));
    dm.dmFields = 0x20 | 0x80000 | 0x100000;
    return "" + ChangeDisplaySettingsExW(gdi, ref dm, IntPtr.Zero, 0, IntPtr.Zero);
  }
  public static string OffSaved(string gdi) {
    var dm = new DEVMODE(); dm.dmSize = (short)Marshal.SizeOf(typeof(DEVMODE));
    dm.dmFields = 0x20 | 0x80000 | 0x100000;
    int r1 = ChangeDisplaySettingsExW(gdi, ref dm, IntPtr.Zero, 0x10000000 | 1, IntPtr.Zero);
    int r2 = ChangeDisplaySettingsExW(null, IntPtr.Zero, IntPtr.Zero, 0, IntPtr.Zero);
    return r1 + "," + r2;
  }
  // "name x,y wxh rot=N [primary]" per monitor of the desktop as it is now, physical px.
  public static string Now() {
    var l = new List<string>();
    EnumDisplayMonitors(IntPtr.Zero, IntPtr.Zero, delegate(IntPtr h, IntPtr dc, IntPtr rc, IntPtr p) {
      var mi = new MONITORINFOEX(); mi.cbSize = Marshal.SizeOf(typeof(MONITORINFOEX));
      if (GetMonitorInfoW(h, ref mi)) {
        var dm = new DEVMODE(); dm.dmSize = (short)Marshal.SizeOf(typeof(DEVMODE));
        EnumDisplaySettingsW(mi.dev, -1, ref dm);
        l.Add(mi.dev + " " + mi.rc.l + "," + mi.rc.t + " " + (mi.rc.r - mi.rc.l) + "x" + (mi.rc.b - mi.rc.t) + " rot=" + dm.dmDisplayOrientation + ((mi.flags & 1) != 0 ? " primary" : ""));
      }
      return true; }, IntPtr.Zero);
    return string.Join(" | ", l.ToArray());
  }
}
'@
function St([string]$what) { Log "$what -> $([VddN]::Now()) ;; $(([Mon2]::Dpi('', 0)).Trim() -replace "\r?\n", ' / ')" }
Case 'virtual monitors'
$want = @("$Spec" -split ';' | Where-Object { $_ } | ForEach-Object {
  if ($_ -notmatch '^(\d+)x(\d+)@(\d+)@(-?\d+),(-?\d+)(?:@(\d+))?$') { throw "not an entry: $_" }
  [pscustomobject]@{ w = [int]$Matches[1]; h = [int]$Matches[2]; scale = [int]$Matches[3]; x = [int]$Matches[4]; y = [int]$Matches[5]; rot = [int]("0" + $Matches[6]) }
})
$all = @(([VddN]::Displays()) -split "\n" | ForEach-Object { $p = $_.Trim() -split '\|'; [pscustomobject]@{ name = $p[0]; text = $p[1]; on = ($p[2] -eq '1') } })
$virt = @($all | Where-Object { $_.text -match 'Virtual|MTT|Idd' -and $_.on })
$other = @($all | Where-Object { $_.text -notmatch 'Virtual|MTT|Idd' -and $_.on })
if ($virt.Count -lt $want.Count) {
  # A virtual monitor an earlier run took out of the desktop comes back only with the whole set extended again (every display at 800 x 600, the basic one too).
  Log "fewer virtual monitors in the desktop than wanted ($($virt.Count) of $($want.Count)): all displays extended again: $([Mon2]::Topology(4))"; Start-Sleep -Seconds 8
  $all = @(([VddN]::Displays()) -split "`n" | ForEach-Object { $p = $_.Trim() -split '\|'; [pscustomobject]@{ name = $p[0]; text = $p[1]; on = ($p[2] -eq '1') } })
  $virt = @($all | Where-Object { $_.text -match 'Virtual|MTT|Idd' -and $_.on })
  $other = @($all | Where-Object { $_.text -notmatch 'Virtual|MTT|Idd' -and $_.on })
}
Log "session: $((query user 2>&1 | Out-String).Trim() -replace "\r?\n", ' / ')"
Log "displays: $(($all | ForEach-Object { "$($_.name) $($_.text) on=$($_.on)" }) -join '; ')"
St 'start'
Check "the session has $($want.Count) virtual monitors" ($virt.Count -ge $want.Count) "virtual: $(($virt | ForEach-Object { $_.name }) -join ', '); others attached: $(($other | ForEach-Object { "$($_.name) $($_.text)" }) -join ', ')"
if ($virt.Count -ge $want.Count) {
  foreach ($v in $virt) { [Mon2]::Dpi($v.name, 100) | Out-Null; Start-Sleep -Seconds 2 }
  foreach ($o in $other) {
    $off = [VddN]::Off($o.name); Log "$($o.name) off: $off"; Start-Sleep -Seconds 4
    if ($off -ne '0') {
      Log "$($o.name) off through the registry form: $([VddN]::OffSaved($o.name))"; Start-Sleep -Seconds 5
      St 'after the registry form'
      if ([VddN]::Now() -match [regex]::Escape($o.name)) { Log "$($o.name) off: $([VddN]::Off($o.name))"; Start-Sleep -Seconds 4 }
    }
  }
  # Virtual monitors beyond the wanted count leave too.
  for ($i = $want.Count; $i -lt $virt.Count; $i++) { Log "$($virt[$i].name) off (not wanted): $([VddN]::Off($virt[$i].name))"; Start-Sleep -Seconds 4 }
  St 'after the other displays left'
  for ($i = 0; $i -lt $want.Count; $i++) {
    $m = $want[$i]; $g = $virt[$i].name
    # A monitor an earlier run turned lists its modes turned: back to unturned first.
    if ([VddN]::Now() -match "$([regex]::Escape($g)) \S+ \S+ rot=[123]") { Log "$g unturned first: $([VddN]::Turn($g, 0, $m.x, $m.y))"; Start-Sleep -Seconds 4 }
    if ($m.rot -eq 90 -or $m.rot -eq 270) {
      Log "$g to $($m.h) x $($m.w) at $($m.x),$($m.y): $([VddN]::Set($g, $m.h, $m.w, $m.x, $m.y))"; Start-Sleep -Seconds 5
      Log "$g turned by $($m.rot): $([VddN]::Turn($g, [int]($m.rot / 90), $m.x, $m.y))"; Start-Sleep -Seconds 5
    } else {
      Log "$g to $($m.w) x $($m.h) at $($m.x),$($m.y): $([VddN]::Set($g, $m.w, $m.h, $m.x, $m.y))"; Start-Sleep -Seconds 5
    }
  }
  St 'after the modes'
  # Places once more: Windows packs the monitors after each size change.
  for ($i = 1; $i -lt $want.Count; $i++) { $m = $want[$i]; Log "$($virt[$i].name) placed at $($m.x),$($m.y): $([VddN]::Place($virt[$i].name, $m.x, $m.y))"; Start-Sleep -Seconds 3 }
  St 'after the places'
  for ($i = 0; $i -lt $want.Count; $i++) { [Mon2]::Dpi($virt[$i].name, $want[$i].scale) | Out-Null; Start-Sleep -Seconds 3 }
  Start-Sleep -Seconds 2
  St 'after the scales'
  $now = [VddN]::Now(); $dpi = ([Mon2]::Dpi('', 0)).Trim()
  $ok = (@($now -split ' \| ').Count -eq $want.Count)
  for ($i = 0; $i -lt $want.Count; $i++) {
    $m = $want[$i]
    if ($now -notmatch "$([regex]::Escape($virt[$i].name)) $($m.x),$($m.y) $($m.w)x$($m.h) ") { $ok = $false }
    if ($dpi -notmatch "$([regex]::Escape($virt[$i].name))\|[^|]*\|$($m.scale)") { $ok = $false }
  }
  Check "the monitors are as asked: $Spec" $ok "$now; $($dpi -replace "\r?\n", ' / ')"
  ShotAll 'monitors'
}
