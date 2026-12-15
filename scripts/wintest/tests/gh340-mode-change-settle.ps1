# GitHub #340: a remote tool takes the screen from 2560 x 1440 at 125 % to 1920 x 1080 at 100 %
# and back while PecoFence runs. On Windows 10 and Windows Server 2022 Windows itself moves and
# resizes every fence window at the change (the rect of its WM_DPICHANGED: sizes by the ratio of
# the scales, 0.8, places by that of the resolutions, 0.75, kept on the screen), and PecoFence
# places the fences for the new screen a second later (longer while changes keep coming). Until
# then its layout and work areas are the old screen's. On 0.5.6 a fence rect saved in that second
# (here: auto height, after files came into the fence's folder) went into the old screen's layout
# as the window stood on the new one: back at 2560 x 1440 the fence stayed four fifths as wide
# and moved (x 19 for 24, 672 px wide for 840; x 1254 and 666 px for 1718 and 832), and the
# layout saved for that screen held it. The same the other way round, for the layout of the
# smaller screen.
# Found with it, on every Windows: back from a smaller screen (1280 x 800), an auto-height fence
# was fitted to the room the fences under it had left it there and saved shorter than its rows
# (255 px for 307), until something else fitted it again. The last case holds it; it fails on
# 0.5.6 on Windows Server 2025 too.
# Manual: a console session on a box of the Windows 10 kind (Windows Server 2022: box.sh create
# with WINTEST_AMI of a Windows_Server-2022-English-Full-Base image) with one virtual monitor
# whose vdd_settings.xml lists 2560 x 1440, 1920 x 1080 and 1280 x 800 (count 1). On Windows
# Server 2025 Windows leaves the windows alone at the change and the first two cases pass on
# 0.5.6 too.
#   hyperv/vdd-prep.ps1 as Administrator, once
#   WINTEST_NO_RDP=1 run.sh --box <console box> tests/gh340-mode-change-settle.ps1      (3 min)
# The steps set the virtual monitor to 2560 x 1440 at 125 % first, take the box's basic display
# out of the desktop, and end with the monitor in that mode.
. C:\pf\kit\mon2.ps1
Add-Type @'
using System; using System.Collections.Generic; using System.Runtime.InteropServices;
public static class Scr340 {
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
function St([string]$what) { Log "$what -> $([Scr340]::Now()) ;; $(([Mon2]::Dpi('', 0)).Trim() -replace "\r?\n", ' / ')" }
function Mode() { $m = @(PfJson monitor list)[0]; return "$($m.rect.w)x$($m.rect.h)@$($m.dpi)" }
function Place($title) { $f = PfFence $title; return "$($f.rect.x),$($f.rect.y),$($f.rect.w)" }
function Tall($title) { return [int](PfFence $title).rect.h }
function MoreFiles($dir, $tag) { for ($k = 0; $k -lt 9; $k++) { Set-Content "$PfRun\$dir\$tag $k.txt" 'x' -Encoding ASCII } }
# The mode, then the folders at once: the files come within the wait before the fences are placed.
function Change([int]$w, [int]$h, $tag) {
  $r = [Scr340]::Set($script:Mon, $w, $h, 0, 0)
  if ($tag) { MoreFiles 'gh340-a' $tag; MoreFiles 'gh340-b' $tag }
  Start-Sleep -Seconds 10
  Log "mode $w x $h (result $r): PecoFence has $(Mode); A $(Place 'A') h $(Tall 'A'), B $(Place 'B') h $(Tall 'B'), Plain $(Place 'Plain')"
}

Case 'one virtual monitor at 2560 x 1440 and 125 %'
$all = @(([Scr340]::Displays()) -split "\n" | ForEach-Object { $p = $_.Trim() -split '\|'; [pscustomobject]@{ name = $p[0]; text = $p[1]; on = ($p[2] -eq '1') } })
$virt = @($all | Where-Object { $_.text -match 'Virtual|MTT|Idd' -and $_.on })
$other = @($all | Where-Object { $_.text -notmatch 'Virtual|MTT|Idd' -and $_.on })
St 'start'
Check 'the session has a virtual monitor' ($virt.Count -ge 1) "virtual: $(($virt | ForEach-Object { $_.name }) -join ', '); others attached: $(($other | ForEach-Object { "$($_.name) $($_.text)" }) -join ', ')"
if ($virt.Count -ge 1) {
  $script:Mon = $virt[0].name
  foreach ($o in $other) {
    $off = [Scr340]::Off($o.name); Log "$($o.name) off: $off"; Start-Sleep -Seconds 4
    if ($off -ne '0') {
      Log "$($o.name) off through the registry form: $([Scr340]::OffSaved($o.name))"; Start-Sleep -Seconds 5
      if ([Scr340]::Now() -match [regex]::Escape($o.name)) { Log "$($o.name) off: $([Scr340]::Off($o.name))"; Start-Sleep -Seconds 4 }
    }
  }
  Log "to 2560 x 1440: $([Scr340]::Set($script:Mon, 2560, 1440, 0, 0))"; Start-Sleep -Seconds 5
  [Mon2]::Dpi($script:Mon, 125) | Out-Null; Start-Sleep -Seconds 5
  St 'the mode of the steps'

  PfStart
  ClearFences | Out-Null
  Check 'PecoFence starts on 2560 x 1440 at 125 %' ((Mode) -eq '2560x1440@120') (Mode)
  foreach ($d in 'gh340-a', 'gh340-b') {
    New-Item -ItemType Directory -Force "$PfRun\$d" | Out-Null
    for ($k = 0; $k -lt 9; $k++) { Set-Content "$PfRun\$d\first $k.txt" 'x' -Encoding ASCII }
  }
  # Two folder fences with auto height, nothing under them, and an ordinary fence.
  Pf fence create --portal "$PfRun\gh340-a" --title A --rect '24,200,840,350' | Out-Null
  Pf fence create --portal "$PfRun\gh340-b" --title B --rect '1718,200,832,350' | Out-Null
  Pf fence create --title Plain --rect '1000,900,560,300' | Out-Null
  Pf fence set A autoHeight true | Out-Null
  Pf fence set B autoHeight true | Out-Null
  Start-Sleep -Seconds 3
  $a0 = Place 'A'; $b0 = Place 'B'; $p0 = Place 'Plain'; $ah0 = Tall 'A'
  Log "at the start: A $a0 h $ah0, B $b0 h $(Tall 'B'), Plain $p0"
  Shot 'gh340-01-start'

  Case 'to 1920 x 1080 with files coming into both folders, and back'
  $pos = StepPos
  Change 1920 1080 'out'
  Check 'PecoFence follows to 1920 x 1080 at 100 %' ((Mode) -eq '1920x1080@96') (Mode)
  $a1 = Place 'A'; $b1 = Place 'B'; $p1 = Place 'Plain'
  Shot 'gh340-02-smaller'
  Change 2560 1440 ''
  $log = @(Get-Content (PfLogPath) -Encoding UTF8)
  $byWindows = @($log | Where-Object { $_ -match 'fence WM_DPICHANGED .* placed=false' }).Count
  Log "Windows moved and resized fence windows itself: $byWindows times; rects not saved meanwhile: $(@($log | Where-Object { $_ -match 'fence rect not saved' }).Count)"
  Check 'back on 2560 x 1440 at 125 %' ((Mode) -eq '2560x1440@120') (Mode)
  Check 'back, the left folder fence is where it was, as wide' ((Place 'A') -eq $a0) "at the start $a0 | now $(Place 'A')"
  Check 'back, the right folder fence is where it was, as wide' ((Place 'B') -eq $b0) "at the start $b0 | now $(Place 'B')"
  Check 'back, the ordinary fence is where it was' ((Place 'Plain') -eq $p0) "at the start $p0 | now $(Place 'Plain')"
  Check 'the folder fences show their new files: a row taller' ((Tall 'A') -gt $ah0 -and @((PfJson item list --fence A)).Count -ge 18) "A $ah0 px at the start, $(Tall 'A') px now"
  Shot 'gh340-03-back'

  Case 'the other way: files come right after the way back, then to 1920 x 1080 again'
  Change 1920 1080 ''
  Change 2560 1440 'back'
  Check 'the fences are where they were on 2560 x 1440' ((Place 'A') -eq $a0 -and (Place 'B') -eq $b0 -and (Place 'Plain') -eq $p0) "A $(Place 'A'), B $(Place 'B'), Plain $(Place 'Plain')"
  Change 1920 1080 ''
  Check 'on 1920 x 1080 the fences are where the first visit had them' ((Place 'A') -eq $a1 -and (Place 'B') -eq $b1 -and (Place 'Plain') -eq $p1) "first visit A $a1, B $b1, Plain $p1 | now A $(Place 'A'), B $(Place 'B'), Plain $(Place 'Plain')"
  Shot 'gh340-04-smaller-again'
  Change 2560 1440 ''
  Check 'at the end the fences are where they were' ((Place 'A') -eq $a0 -and (Place 'B') -eq $b0 -and (Place 'Plain') -eq $p0) "A $(Place 'A'), B $(Place 'B'), Plain $(Place 'Plain')"

  # Fresh data: two columns of an ordinary folder fence over an auto-height one, a rolled fence
  # that opens upward between them, and two fences above.
  Case 'to 1280 x 800 and back: an auto-height fence is as tall as its rows'
  PfFresh
  ClearFences | Out-Null
  $n = 9
  foreach ($d in 'gh340-lm', 'gh340-lb', 'gh340-rm', 'gh340-rb') {
    New-Item -ItemType Directory -Force "$PfRun\$d" | Out-Null
    for ($k = 0; $k -lt $n; $k++) { Set-Content "$PfRun\$d\file $k.txt" 'x' -Encoding ASCII }
    $n += 6
  }
  Pf fence create --portal "$PfRun\gh340-lm" --title LM --rect '24,483,840,350' | Out-Null
  Pf fence create --portal "$PfRun\gh340-lb" --title LB --rect '24,874,840,492' | Out-Null
  Pf fence create --portal "$PfRun\gh340-rm" --title RM --rect '1718,483,832,350' | Out-Null
  Pf fence create --portal "$PfRun\gh340-rb" --title RB --rect '1718,874,832,492' | Out-Null
  Pf fence create --title Mid --rect '880,483,808,883' | Out-Null
  Pf fence create --title Upper --rect '880,60,560,300' | Out-Null
  Pf fence create --title UpperAuto --rect '1500,60,500,300' | Out-Null
  Pf fence set Mid expandUpward true | Out-Null
  Pf fence roll Mid | Out-Null
  foreach ($t in 'LB', 'RB', 'UpperAuto') { Pf fence set $t autoHeight true | Out-Null }
  Start-Sleep -Seconds 3
  function Rows($title) { $f = PfFence $title; return "$($f.rect.x),$($f.rect.y),$($f.rect.w),$($f.rect.h) fitting $($f.fit.fittingHeight)" }
  $lb0 = Rows 'LB'; $rb0 = Rows 'RB'; $ua0 = Rows 'UpperAuto'
  [Scr340]::Set($script:Mon, 1280, 800, 0, 0) | Out-Null; Start-Sleep -Seconds 10
  Check 'PecoFence follows to 1280 x 800 at 100 %' ((Mode) -eq '1280x800@96') (Mode)
  Log "on 1280 x 800: LB $(Rows 'LB'), RB $(Rows 'RB'), UpperAuto $(Rows 'UpperAuto')"
  Shot 'gh340-05-small'
  [Scr340]::Set($script:Mon, 2560, 1440, 0, 0) | Out-Null; Start-Sleep -Seconds 10
  Check 'back, the left auto-height fence is as it was' ((Rows 'LB') -eq $lb0) "at the start $lb0 | now $(Rows 'LB')"
  Check 'back, the right auto-height fence is as it was' ((Rows 'RB') -eq $rb0) "at the start $rb0 | now $(Rows 'RB')"
  Check 'back, the upper auto-height fence is as it was' ((Rows 'UpperAuto') -eq $ua0) "at the start $ua0 | now $(Rows 'UpperAuto')"
  Shot 'gh340-06-back'
  Case 'end'
  PfQuit
}
