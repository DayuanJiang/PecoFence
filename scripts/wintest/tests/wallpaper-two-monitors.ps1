# Two monitors and the picture spanned over both, the file the picture was set from gone
# (feedback #315: Windows 10 build 19045, two monitors, the fences changed between two backdrops at
# every check). Explorer keeps a flag from its start; while it is set, every new
# IDesktopWallpaper object makes Explorer read its pictures again, and with the file gone that
# read turns its record of the picture over: every second object answers "no picture". Windows 10
# clears the flag at the first paint on a single monitor and keeps it with two or more monitors
# (measured on builds 17763 and 19045); Windows 11 24H2 (build 26100) never clears it, which
# tests/wallpaper-read.ps1 has on one monitor.
# The fence on each monitor keeps the blurred part of the picture it had with the file there, and
# the backdrop is not built again at every check. On 0.5.1 and 0.5.5 the check marked (new) fails
# with 21 lines "wallpaper refreshed" in 13 s (builds 17763 and 19045 with Restart=1, build 26100
# without).
# --var Left=1 puts the second monitor to the left of the primary one (negative x, as in the report).
# --var Restart=1 starts Explorer again with both monitors there and the picture spanned, as after
# a sign-in on a PC with two monitors: without it a box whose Explorer started on one monitor has
# the flag cleared, and Windows 10 answers the same every time.
# Manual: the box needs a second monitor. An EC2 box: no RDP link, pf signed in on the console
# session, then hyperv/vdd-prep.ps1 over ssh as Administrator with the virtual display driver's
# files in C:\pf\extra\vdd (box.sh's "up" must wait for "console"). A Hyper-V guest:
# run-hyperv.sh --prep. Then:
#   run.sh --var Left=1 --var Restart=1 scripts/wintest/tests/wallpaper-two-monitors.ps1
trap { PfTrap $_; continue }
Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms
Add-Type @'
using System; using System.Collections.Generic; using System.Runtime.InteropServices; using System.Threading;
[ComImport, Guid("B92B56A9-8B55-4E14-9A89-0199BBB6F93B"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface ITmDesktopWallpaper {
  [PreserveSig] int SetWallpaper([MarshalAs(UnmanagedType.LPWStr)] string monitorID, [MarshalAs(UnmanagedType.LPWStr)] string wallpaper);
  [PreserveSig] int GetWallpaper([MarshalAs(UnmanagedType.LPWStr)] string monitorID, out IntPtr wallpaper);
  [PreserveSig] int GetMonitorDevicePathAt(uint index, out IntPtr monitorID);
  [PreserveSig] int GetMonitorDevicePathCount(out uint count);
  [PreserveSig] int GetMonitorRECT([MarshalAs(UnmanagedType.LPWStr)] string monitorID, out TmRect rc);
  [PreserveSig] int SetBackgroundColor(uint color);
  [PreserveSig] int GetBackgroundColor(out uint color);
  [PreserveSig] int SetPosition(int pos);
  [PreserveSig] int GetPosition(out int pos);
  [PreserveSig] int SetSlideshow(ITmShellItemArray items);
}
[ComImport, Guid("b63ea76d-1f85-456f-a19c-48159efa858b"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface ITmShellItemArray { }
[StructLayout(LayoutKind.Sequential)] public struct TmRect { public int l, t, r, b; }
public static class Tm {
  static ITmDesktopWallpaper New() {
    return (ITmDesktopWallpaper)Activator.CreateInstance(Type.GetTypeFromCLSID(new Guid("C2CF3110-460E-4fc1-B9D0-8A1C0C9CC4BD")));
  }
  // On a thread of the multithreaded apartment, as PecoFence's reader thread is.
  static string OnMta(Func<string> work) {
    string result = null;
    var t = new Thread(() => { try { result = work(); } catch (Exception e) { result = "failed: " + e.Message; } });
    t.SetApartmentState(ApartmentState.MTA); t.Start(); t.Join();
    return result;
  }
  public static string Span(string path) {
    var dw = New();
    int a = dw.SetPosition(5); int b = dw.SetWallpaper(null, path); int c = dw.SetBackgroundColor(0);
    Marshal.ReleaseComObject(dw);
    return "SetPosition(span) 0x" + a.ToString("X8") + " SetWallpaper 0x" + b.ToString("X8") + " black 0x" + c.ToString("X8");
  }
  [DllImport("shell32.dll", CharSet = CharSet.Unicode)] static extern int SHParseDisplayName(string name, IntPtr bc, out IntPtr pidl, uint want, out uint got);
  [DllImport("shell32.dll")] static extern int SHCreateShellItemArrayFromIDLists(uint count, IntPtr[] pidls, out ITmShellItemArray items);
  // A slideshow of the pictures in this folder, spanned.
  public static string Slideshow(string folder) {
    IntPtr pidl; uint got; int a = SHParseDisplayName(folder, IntPtr.Zero, out pidl, 0, out got);
    if (a != 0) return "SHParseDisplayName 0x" + a.ToString("X8");
    ITmShellItemArray items; int b = SHCreateShellItemArrayFromIDLists(1, new IntPtr[] { pidl }, out items);
    Marshal.FreeCoTaskMem(pidl);
    if (b != 0) return "SHCreateShellItemArrayFromIDLists 0x" + b.ToString("X8");
    var dw = New();
    int c = dw.SetSlideshow(items); int d = dw.SetPosition(5);
    Marshal.ReleaseComObject(dw);
    return "SetSlideshow 0x" + c.ToString("X8") + " SetPosition(span) 0x" + d.ToString("X8");
  }
  // The picture of the monitor at this index only.
  public static string SetOn(uint index, string path) {
    var dw = New();
    IntPtr p; int a = dw.GetMonitorDevicePathAt(index, out p);
    string id = p == IntPtr.Zero ? null : Marshal.PtrToStringUni(p);
    int b = id == null ? -1 : dw.SetWallpaper(id, path);
    Marshal.ReleaseComObject(dw);
    return "monitor " + index + ": 0x" + a.ToString("X8") + " SetWallpaper 0x" + b.ToString("X8");
  }
  // One read as PecoFence makes it (crates/platform/src/wallpaper.rs query()), which is all a
  // check's key is made of: the position, the background colour, then per monitor in Explorer's
  // order its id, its rectangle and, with a positive rectangle, its picture. Every call's
  // result code is in the text when it is not S_OK.
  static string One(ITmDesktopWallpaper dw) {
    var sb = new System.Text.StringBuilder();
    int pos; uint bg; uint n;
    int h1 = dw.GetPosition(out pos); int h2 = dw.GetBackgroundColor(out bg); int h3 = dw.GetMonitorDevicePathCount(out n);
    sb.Append("pos=" + pos + (h1 != 0 ? "(0x" + h1.ToString("X8") + ")" : "") + " bg=" + bg.ToString("X6") + (h2 != 0 ? "(0x" + h2.ToString("X8") + ")" : "") + " monitors=" + n + (h3 != 0 ? "(0x" + h3.ToString("X8") + ")" : ""));
    for (uint i = 0; i < n; i++) {
      IntPtr p; int h4 = dw.GetMonitorDevicePathAt(i, out p);
      if (h4 != 0 || p == IntPtr.Zero) { sb.Append(" [id 0x" + h4.ToString("X8") + "]"); continue; }
      string id = Marshal.PtrToStringUni(p); Marshal.FreeCoTaskMem(p);
      TmRect rc; int h5 = dw.GetMonitorRECT(id, out rc);
      sb.Append(" [" + id + " @" + (h5 == 0 ? rc.l + "," + rc.t + "," + rc.r + "," + rc.b : "0x" + h5.ToString("X8")));
      if (h5 == 0 && rc.r > rc.l && rc.b > rc.t) {
        IntPtr w; int h6 = dw.GetWallpaper(id, out w);
        string path = w != IntPtr.Zero ? Marshal.PtrToStringUni(w) : "";
        if (w != IntPtr.Zero) Marshal.FreeCoTaskMem(w);
        sb.Append(" =" + (path == "" ? "none" : path) + (h6 != 0 ? "(0x" + h6.ToString("X8") + ")" : ""));
        if (path != "") {
          var f = new System.IO.FileInfo(path);
          sb.Append(f.Exists ? " #" + f.Length + "#" + f.LastWriteTimeUtc.ToFileTimeUtc() : " #no file");
        }
      }
      sb.Append("]");
    }
    return sb.ToString();
  }
  // "kinds=2 | sequence A B A B A B | A = ... | B = ...": the answers in a row by letter, each different answer once.
  static string Row(List<string> answers) {
    var kinds = new List<string>(); var seq = new System.Text.StringBuilder();
    foreach (var a in answers) { int k = kinds.IndexOf(a); if (k < 0) { kinds.Add(a); k = kinds.Count - 1; } seq.Append(" " + (char)('A' + k)); }
    var sb = new System.Text.StringBuilder("kinds=" + kinds.Count + " | sequence" + seq);
    for (int k = 0; k < kinds.Count; k++) sb.Append(" | " + (char)('A' + k) + " = " + kinds[k]);
    return sb.ToString();
  }
  // Six new objects in a row, one read each.
  public static string Answers() {
    return OnMta(() => {
      var all = new List<string>();
      for (int k = 0; k < 6; k++) { var dw = New(); all.Add(One(dw)); Marshal.ReleaseComObject(dw); }
      return Row(all);
    });
  }
  // One object read six times.
  public static string Retained() {
    return OnMta(() => {
      var all = new List<string>(); var dw = New();
      for (int k = 0; k < 6; k++) all.Add(One(dw));
      Marshal.ReleaseComObject(dw);
      return Row(all);
    });
  }
  // Six new objects in a row that are asked nothing, then one read: does making an object alone change the answer.
  public static string Unasked() {
    return OnMta(() => {
      var all = new List<string>();
      for (int k = 0; k < 3; k++) { var e = New(); Marshal.ReleaseComObject(e); var dw = New(); all.Add(One(dw)); Marshal.ReleaseComObject(dw); }
      return Row(all);
    });
  }
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
  struct DISPLAY_DEVICE {
    public int cb;
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string DeviceName;
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string DeviceString;
    public int StateFlags;
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string DeviceID;
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string DeviceKey;
  }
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
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool EnumDisplayDevicesW(string dev, uint i, ref DISPLAY_DEVICE dd, uint flags);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool EnumDisplaySettingsW(string dev, int mode, ref DEVMODE dm);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int ChangeDisplaySettingsExW(string dev, ref DEVMODE dm, IntPtr hwnd, uint flags, IntPtr param);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int ChangeDisplaySettingsExW(string dev, IntPtr dm, IntPtr hwnd, uint flags, IntPtr param);
  // The first monitor that is not the primary one goes to the left of it: its x becomes minus its width.
  public static string Left() {
    var dd = new DISPLAY_DEVICE(); dd.cb = Marshal.SizeOf(typeof(DISPLAY_DEVICE));
    string second = null;
    for (uint i = 0; EnumDisplayDevicesW(null, i, ref dd, 0); i++) {
      if ((dd.StateFlags & 1) != 0 && (dd.StateFlags & 4) == 0) { second = dd.DeviceName; break; }
    }
    if (second == null) return "no second monitor";
    var b = new DEVMODE(); b.dmSize = (short)Marshal.SizeOf(typeof(DEVMODE));
    if (!EnumDisplaySettingsW(second, -1, ref b)) return "enum failed for " + second;
    b.dmPositionX = -b.dmPelsWidth; b.dmPositionY = 0; b.dmFields = 0x20;
    // CDS_UPDATEREGISTRY | CDS_NORESET, then one apply.
    int r1 = ChangeDisplaySettingsExW(second, ref b, IntPtr.Zero, 0x10000000 | 1, IntPtr.Zero);
    int r2 = ChangeDisplaySettingsExW(null, IntPtr.Zero, IntPtr.Zero, 0, IntPtr.Zero);
    return second + " to x=" + b.dmPositionX + ": " + r1 + "," + r2;
  }
}
'@
function TmRgb([int]$x, [int]$y) { return @(MeanRgb ([Px]::Grab($x, $y, 60, 40))) }
function TmNear($a, $b, [int]$by = 14) { foreach ($i in 0..2) { if ([Math]::Abs([int]$a[$i] - [int]$b[$i]) -gt $by) { return $false } }; return $true }
Case 'two monitors'
CloseWindows
Set-Culture en-US
if ($Left) { Log "TM second monitor to the left: $([Tm]::Left())"; Start-Sleep -Seconds 6 }
$screens = @([Windows.Forms.Screen]::AllScreens)
Log "TM screens: $(($screens | ForEach-Object { "$($_.Bounds.X),$($_.Bounds.Y) $($_.Bounds.Width)x$($_.Bounds.Height) primary=$($_.Primary)" }) -join ' | ')"
Check 'the session has two monitors' ($screens.Count -ge 2) "$($screens.Count)"
$p = $screens | Where-Object { $_.Primary } | Select-Object -First 1
$s = $screens | Where-Object { -not $_.Primary } | Select-Object -First 1
# Left half red, right half blue: spanned, each monitor shows another part.
$bmp = New-Object Drawing.Bitmap 2000, 600
$gr = [Drawing.Graphics]::FromImage($bmp)
$gr.Clear([Drawing.Color]::FromArgb(255, 200, 40, 40))
$br = New-Object Drawing.SolidBrush ([Drawing.Color]::FromArgb(255, 30, 70, 170)); $gr.FillRectangle($br, 1000, 0, 1000, 600); $br.Dispose()
$gr.Dispose(); $bmp.Save("$PfRun\tm-span.png", [Drawing.Imaging.ImageFormat]::Png); $bmp.Dispose()
Log "TM $([Tm]::Span("$PfRun\tm-span.png"))"
Start-Sleep -Seconds 12
if ($Restart) {
  $before = @(Get-Process explorer -ErrorAction SilentlyContinue | ForEach-Object { $_.Id }) -join ','
  Get-Process explorer -ErrorAction SilentlyContinue | Stop-Process -Force
  Start-Sleep -Seconds 5
  # Windows starts the shell again by itself; when it did not, start it.
  if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer.exe }
  for ($i = 0; $i -lt 40 -and ([G]::FindWindowW('Progman', [NullString]::Value) -eq [IntPtr]::Zero); $i++) { Start-Sleep -Milliseconds 500 }
  Start-Sleep -Seconds 15
  Log "TM Explorer started again: pids before $before, now $(@(Get-Process explorer -ErrorAction SilentlyContinue | ForEach-Object { $_.Id }) -join ',')"
}
Log "TM Windows build $([Environment]::OSVersion.Version.Build)"
Log "TM answers with the file there: $([Tm]::Answers())"
# Each fence stands at the side of its monitor that is far from the other monitor, and the desktop
# is looked at below it: the picture's two halves meet in the middle of both monitors together,
# which lies inside the wider one.
$left = $s.Bounds.X -lt $p.Bounds.X
$f1 = @($(if ($left) { $p.Bounds.Right - 560 } else { $p.Bounds.X + 120 }), ($p.Bounds.Y + 110))
$f2 = @($(if ($left) { $s.Bounds.X + 120 } else { $s.Bounds.Right - 560 }), ($s.Bounds.Y + 110))
function TmStart() {
  PfStart
  Pf settings set featureTips false | Out-Null
  Pf settings set theme light | Out-Null
  Start-Sleep -Seconds 2
  if (-not (PfFence 'One')) {
    ClearFences | Out-Null
    Pf fence create --title 'One' --rect "$($f1[0]),$($f1[1]),420,230" | Out-Null
    Pf fence create --title 'Two' --rect "$($f2[0]),$($f2[1]),420,230" | Out-Null
    Start-Sleep -Seconds 2
  }
  ParkMouse
}
function TmLook([string]$tag) {
  $a = TmRgb ($f1[0] + 20) ($f1[1] + 170); $b = TmRgb ($f2[0] + 20) ($f2[1] + 170)
  $d1 = TmRgb ($f1[0] + 100) ($p.Bounds.Y + 420); $d2 = TmRgb ($f2[0] + 100) ($s.Bounds.Y + 420)
  $n = @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'wallpaper refreshed' }).Count
  $read = @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'wallpaper read: what' } | ForEach-Object { $_ -replace '^.*logged when it changes\) ', '' }) -join ' ;; '
  Log "TM $tag | fence on the primary $($a -join ' ') | fence on the second $($b -join ' ') | desktop primary $($d1 -join ' ') | desktop second $($d2 -join ' ') | 'wallpaper refreshed' lines $n | $read"
  [G]::Shot("$PfShots\tm-$tag.png")
  return @{ a = $a; b = $b; n = $n; d1 = $d1; d2 = $d2 }
}
TmStart
Start-Sleep -Seconds 8
$ref = TmLook 'with-the-file'
# Three more checks every 5 s: a backdrop built again at every check shows here (feedback #315).
Start-Sleep -Seconds 16
$later = TmLook 'with-the-file-24s'
PfQuit
Check 'with the file there: the backdrop is not built again at every check' ($later.n -le 1) "lines 'wallpaper refreshed' after 8 s: $($ref.n), after 24 s: $($later.n)"
Check 'with the file there: the two fences show two parts of the picture' (-not (TmNear $ref.a $ref.b 30)) "primary $($ref.a -join ' '), second $($ref.b -join ' ')"
Remove-Item "$PfRun\tm-span.png"
Start-Sleep -Seconds 4
Log "TM answers with the file gone: $([Tm]::Answers())"
$bad = 0; $rebuilt = @()
foreach ($round in 1..2) {
  TmStart
  Start-Sleep -Seconds 13
  $now = TmLook "file-gone-$round"
  if (-not ((TmNear $now.a $ref.a) -and (TmNear $now.b $ref.b) -and (TmNear $now.d1 $ref.d1) -and (TmNear $now.d2 $ref.d2))) { $bad++ }
  $rebuilt += $now.n
  PfQuit
  Start-Sleep -Seconds 2
}
Check 'the file gone: both fences and both desktops look as with the file there, in two runs' ($bad -eq 0) "runs that differ: $bad"
Check '(new) the backdrop is not built again at every check' (@($rebuilt | Where-Object { $_ -gt 1 }).Count -eq 0) "lines 'wallpaper refreshed' in each run: $($rebuilt -join ', ')"
