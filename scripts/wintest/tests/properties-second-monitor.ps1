# Where 属性 comes up when it is asked for from a monitor of another scale than the primary one
# (round 2026-12-08, found on a PC with 2560x1440 at 150 % and 1600x900 at 125 % to its right: the
# sheet of an icon on the second monitor stood at the primary monitor's edge). Windows makes the
# sheet on a thread that knows the system's DPI only, and for that thread a monitor of another
# scale lies elsewhere: PecoFence hands the point over as that thread has it
# (crates/platform/src/monitors.rs, point_for_system_aware_thread). Checked for each place of the
# second monitor, R to the right of the primary, L to its left, A above it:
#   the sheet's top left is at the point of the way in, on the monitor of that point, moved into
#   that monitor's work area where it would not fit (as properties-place.ps1 has it for one
#   monitor; within a small window's width of an edge shared with the other monitor the sheet
#   stands at the other monitor's edge, as Windows has it between two monitors of one scale), for Alt+Enter with the pointer on the icon and near each edge of the monitor, for two
#   icons selected, for 属性 in the icon menu, for a loose icon of 「桌面」 arranged like the desktop,
#   for 属性 in the menu of a Peek search row, and for an icon on the primary monitor.
# Also written down and checked: the question of Shift+Delete on a file (a window of
# pecofence.exe) stands on the monitor it was asked from. With --var Ow=1 the same for Windows'
# "open with" window for a file of no known type: it FAILS today, the window stands in the middle
# of the primary monitor (Windows puts it on the monitor of the open's owner; the hidden window
# PecoFence gives an open as its owner stands at the primary monitor's corner and is closed as soon
# as the call has come back; File Explorer's stands on the monitor of its folder window). With S the primary monitor's scale is changed after the sign-in: a program
# started afterwards has the new scale as its system DPI, and the sheet stood right before as well.
# Needs a box whose user is on the console session with two virtual monitors of different scale:
#   WINTEST_NO_RDP=1 run.sh --box <console box> --var First=2560x1440@150 --var Second=1600x900@125 hyperv/vdd-two-monitors.ps1
#   WINTEST_NO_RDP=1 run.sh --box <console box> tests/properties-second-monitor.ps1      (--var Part=RLAS)
# One row per window in shots\properties-mon2.txt.
trap { PfTrap $_; continue }
if (-not $Part) { $Part = 'RLAS' }
. C:\pf\kit\mon2.ps1
Add-Type @'
using System; using System.Collections.Generic; using System.Runtime.InteropServices;
public static class Ps2 {
  [StructLayout(LayoutKind.Sequential)] public struct R { public int L, T, Rt, B; }
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] struct MIX { public int cb; public R mon; public R work; public uint flags; [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string dev; }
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
  delegate bool MonProc(IntPtr h, IntPtr dc, IntPtr rc, IntPtr p);
  [DllImport("user32.dll")] static extern bool EnumDisplayMonitors(IntPtr dc, IntPtr clip, MonProc cb, IntPtr p);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool GetMonitorInfoW(IntPtr m, ref MIX mi);
  [DllImport("user32.dll")] static extern IntPtr MonitorFromWindow(IntPtr h, uint f);
  [DllImport("user32.dll")] static extern uint GetDpiForWindow(IntPtr h);
  [DllImport("user32.dll")] static extern uint GetDpiForSystem();
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out R r);
  [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr c);
  [DllImport("user32.dll")] static extern IntPtr GetWindowDpiAwarenessContext(IntPtr h);
  [DllImport("user32.dll")] static extern bool AreDpiAwarenessContextsEqual(IntPtr a, IntPtr b);
  [DllImport("shcore.dll")] static extern int GetDpiForMonitor(IntPtr h, int type, out uint x, out uint y);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool EnumDisplaySettingsW(string dev, int mode, ref DEVMODE dm);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int ChangeDisplaySettingsExW(string dev, ref DEVMODE dm, IntPtr hwnd, uint flags, IntPtr param);
  // From here on this thread has every monitor in that monitor's own pixels, as PecoFence has.
  public static void OwnPixels() { SetThreadDpiAwarenessContext(new IntPtr(-4)); }
  public static uint SystemDpi() { return GetDpiForSystem(); }
  // "device|left,top,right,bottom|work left,top,right,bottom|dpi|primary" per monitor.
  public static string[] Mons() {
    OwnPixels();
    var l = new List<string>();
    EnumDisplayMonitors(IntPtr.Zero, IntPtr.Zero, delegate(IntPtr h, IntPtr dc, IntPtr rc, IntPtr p) {
      var mi = new MIX(); mi.cb = Marshal.SizeOf(typeof(MIX));
      uint dx = 0, dy = 0; GetDpiForMonitor(h, 0, out dx, out dy);
      if (GetMonitorInfoW(h, ref mi)) l.Add(mi.dev + "|" + mi.mon.L + "," + mi.mon.T + "," + mi.mon.Rt + "," + mi.mon.B + "|" + mi.work.L + "," + mi.work.T + "," + mi.work.Rt + "," + mi.work.B + "|" + dx + "|" + (mi.flags & 1));
      return true; }, IntPtr.Zero);
    return l.ToArray();
  }
  // "left,top,right,bottom|its monitor's device|dpi|awareness" of a window.
  public static string Where(IntPtr h) {
    OwnPixels();
    R r; GetWindowRect(h, out r);
    var mi = new MIX(); mi.cb = Marshal.SizeOf(typeof(MIX));
    GetMonitorInfoW(MonitorFromWindow(h, 2), ref mi);
    var ctx = GetWindowDpiAwarenessContext(h);
    string aw = AreDpiAwarenessContextsEqual(ctx, new IntPtr(-4)) ? "per-monitor v2" : AreDpiAwarenessContextsEqual(ctx, new IntPtr(-3)) ? "per-monitor" : AreDpiAwarenessContextsEqual(ctx, new IntPtr(-2)) ? "system" : "unaware";
    return r.L + "," + r.T + "," + r.Rt + "," + r.B + "|" + mi.dev + "|" + GetDpiForWindow(h) + "|" + aw;
  }
  // The display's place in the desktop, as a change for the session; the result of ChangeDisplaySettingsEx.
  public static int Place(string gdi, int x, int y) {
    var dm = new DEVMODE(); dm.dmSize = (short)Marshal.SizeOf(typeof(DEVMODE));
    if (!EnumDisplaySettingsW(gdi, -1, ref dm)) return -99;
    dm.dmPositionX = x; dm.dmPositionY = y; dm.dmFields = 0x20;
    return ChangeDisplaySettingsExW(gdi, ref dm, IntPtr.Zero, 0, IntPtr.Zero);
  }
}
'@
[Ps2]::OwnPixels()
$script:PsRows = @()
function Row($s) { $script:PsRows += $s; $s | Add-Content "$PfShots\properties-mon2.txt" -Encoding UTF8; Log "PS2 $s" }
function Mons() {
  return @([Ps2]::Mons() | ForEach-Object {
    $f = $_ -split '\|'; $m = @($f[1] -split ',' | ForEach-Object { [int]$_ }); $w = @($f[2] -split ',' | ForEach-Object { [int]$_ })
    [pscustomobject]@{ dev = $f[0]; l = $m[0]; t = $m[1]; r = $m[2]; b = $m[3]; wl = $w[0]; wt = $w[1]; wr = $w[2]; wb = $w[3]; dpi = [int]$f[3]; primary = ($f[4] -eq '1') }
  })
}
function MonOf($x, $y) { return @(Mons | Where-Object { $x -ge $_.l -and $x -lt $_.r -and $y -ge $_.t -and $y -lt $_.b }) | Select-Object -First 1 }
# The monitor Windows keeps the sheet on: the one that holds most of the hidden window it makes at the
# point, a window of the smallest size (132 x 37 at 100 %). Near an edge shared with another monitor
# that is the neighbour, as between two monitors of one scale.
function StubMon($x, $y) {
  $m = MonOf $x $y
  if (-not $m) { return $null }
  $w = [int](132 * $m.dpi / 96); $h = [int](37 * $m.dpi / 96); $best = $m; $most = -1
  foreach ($o in @(Mons)) {
    $ox = [math]::Min($x + $w, $o.r) - [math]::Max($x, $o.l); $oy = [math]::Min($y + $h, $o.b) - [math]::Max($y, $o.t)
    $area = if ($ox -gt 0 -and $oy -gt 0) { $ox * $oy } else { 0 }
    if ($area -gt $most) { $most = $area; $best = $o }
  }
  return $best
}
function Sheets() { return @(@([W]::Tops('#32770')) | Where-Object { @('pecofence', 'pecofence-shell') -contains [W]::ProcOf($_) -and [G]::IsWindowVisible($_) -and [W]::Title($_) -match 'Properties$' }) }
function CloseSheets() { for ($i = 0; $i -lt 20 -and @(Sheets).Count; $i++) { foreach ($w in @(Sheets)) { [W]::PostMessageW($w, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null }; Start-Sleep -Milliseconds 300 } }
function Click2($x, $y) { [Mon2]::Click([int]$x, [int]$y, $false); Start-Sleep -Milliseconds 300 }
function RClick2($x, $y) { [Mon2]::Click([int]$x, [int]$y, $true); Start-Sleep -Milliseconds 300 }
function Move2($x, $y) { [Mon2]::MoveTo([int]$x, [int]$y); Start-Sleep -Milliseconds 250 }
# A window against the monitor it was asked from: "left,top,width,height,device,dpi,awareness".
function Seen($h) { $f = [Ps2]::Where($h) -split '\|'; $r = @($f[0] -split ',' | ForEach-Object { [int]$_ }); return [pscustomobject]@{ l = $r[0]; t = $r[1]; w = $r[2] - $r[0]; h = $r[3] - $r[1]; dev = $f[1]; dpi = [int]$f[2]; aware = $f[3] } }
# The sheet that came up against the point $x,$y of the way in. Its place: the point, moved into the work
# area of the point's monitor where it would not fit (to the right edge, and to 4 px above the lower
# edge as the sheet's own thread counts them). The sheet is closed again.
function SheetAt($what, $x, $y, $near = 3) {
  $s = @(); for ($i = 0; $i -lt 40 -and -not $s.Count; $i++) { Start-Sleep -Milliseconds 250; $s = @(Sheets) }
  Start-Sleep -Milliseconds 800
  $m = StubMon $x $y
  if (-not $s.Count -or -not $m) { Row "$what | the point $x,$y | no sheet (or the point is on no monitor)"; Check "$($what): the sheet stands at the point, on the point's monitor" $false "sheets: $($s.Count)"; return }
  $k = Seen $s[0]
  $wx = [math]::Max($m.wl, [math]::Min($x, $m.wr - $k.w)); $wy = [math]::Min($y, $m.wb - [math]::Round(4 * $m.dpi / [Ps2]::SystemDpi()) - $k.h)
  $inside = ($k.l -ge $m.l -and $k.t -ge $m.t -and ($k.l + $k.w) -le $m.r -and ($k.t + $k.h) -le $m.b)
  $ok = ($s.Count -eq 1 -and $k.dev -eq $m.dev -and $inside -and [math]::Abs($k.l - $wx) -le $near -and [math]::Abs($k.t - $wy) -le $near)
  Row "$what | the point $x,$y, the sheet's monitor $($m.dev) ($($m.l),$($m.t) to $($m.r),$($m.b), dpi $($m.dpi)) | '$([W]::Title($s[0]))' of $([W]::ProcOf($s[0])) at $($k.l),$($k.t) size $($k.w)x$($k.h) on $($k.dev), dpi $($k.dpi), $($k.aware) | wanted $wx,$wy | off by $($k.l - $wx),$($k.t - $wy) | whole inside the point's monitor: $inside"
  if (-not $ok) { ShotAll ("ps2-" + ($what -replace '[^A-Za-z0-9]+', '-')) }
  Check "$($what): the sheet stands at the point, on the point's monitor" $ok "at $($k.l),$($k.t) on $($k.dev), wanted $wx,$wy on $($m.dev); sheets: $($s.Count)"
  CloseSheets
}
# Another window (a question, "open with") against the monitor it was asked from.
function OnMon($what, $h, $m) {
  if ($h -eq [IntPtr]::Zero) { Row "$what | no window"; Check "$($what): it stands on the monitor it was asked from" $false 'no window'; return }
  $k = Seen $h
  $inside = ($k.l -ge $m.l -and $k.t -ge $m.t -and ($k.l + $k.w) -le $m.r -and ($k.t + $k.h) -le $m.b)
  Row "$what | asked from $($m.dev) | $([L]::Cls($h)) '$([W]::Title($h))' of $([W]::ProcOf($h)) at $($k.l),$($k.t) size $($k.w)x$($k.h) on $($k.dev), dpi $($k.dpi), $($k.aware) | whole inside that monitor: $inside"
  if ($k.dev -ne $m.dev) { ShotAll ("ps2-" + ($what -replace '[^A-Za-z0-9]+', '-')) }
  Check "$($what): it stands on the monitor it was asked from" ($k.dev -eq $m.dev) "on $($k.dev), asked from $($m.dev)"
}
function WaitTop([scriptblock]$find, $sec = 10) { for ($i = 0; $i -lt $sec * 10; $i++) { $h = @(& $find) | Select-Object -First 1; if ($h) { return $h }; Start-Sleep -Milliseconds 100 }; return [IntPtr]::Zero }
function LoosePt($file, $s) {
  $it = @(PfJson item list) | Where-Object { $_ -and $_.fileName -eq $file } | Select-Object -First 1
  if (-not $it) { return $null }
  $f = FenceGet $it.fence
  $c = if ($f.desktopCells) { $f.desktopCells."$($it.id)" } else { $null }
  if (-not $c) { Log "LoosePt: '$file' is in '$($f.title)' with no cell (arranged like the desktop: $($f.desktopLayout))"; return $null }
  $r = $f.windowRect
  return @([int]($r.x + [math]::Round(4 * $s) + ($c[0] + 0.5) * [math]::Round(80 * $s)), [int]($r.y + [math]::Round(4 * $s) + ($c[1] + 0.5) * [math]::Round(96 * $s)))
}

# The cases of one arrangement of the monitors: PecoFence starts anew, a fence on each monitor.
function Cases($tag) {
  trap { PfTrap $_; continue }
  [Ps2]::OwnPixels()
  $all = @(Mons); $MonA = @($all | Where-Object { $_.primary })[0]; $MonB = @($all | Where-Object { -not $_.primary })[0]
  Row "---- ${tag}: $(($all | ForEach-Object { "$($_.dev) $($_.l),$($_.t) to $($_.r),$($_.b) dpi $($_.dpi)$(if ($_.primary) { ' primary' })" }) -join ' / '); system DPI $([Ps2]::SystemDpi())"
  Get-ChildItem -LiteralPath $PfDesk -Force | Where-Object { $_.Name -like 'pm *' } | Remove-Item -Force -ErrorAction SilentlyContinue
  foreach ($n in 'pm a.txt', 'pm b.txt', 'pm c.txt', 'pm del.txt', 'pm loose.txt', 'pm odd.pmodd') { DeskFile $n | Out-Null }
  PfStart -Lang en
  Pf settings set featureTips false | Out-Null
  ClearFences | Out-Null
  $mb = @(PfJson monitor list) | Where-Object { -not $_.primary } | Select-Object -First 1
  # (Wide enough for its three icons in one row: the kit's ItemPt has the rows of a fence at 100 %.)
  Pf fence create --title PB --rect '300,200,760,260' | Out-Null
  Pf fence create --title PA --rect '900,500,420,260' | Out-Null
  Pf fence create --title PO --rect '300,520,420,200' | Out-Null
  Start-Sleep -Seconds 2
  if ($mb) { Pf fence move PB --monitor $mb.id | Out-Null; Pf fence move PO --monitor $mb.id | Out-Null }
  Start-Sleep -Seconds 2
  Pf item move "$PfDesk\pm a.txt" "$PfDesk\pm b.txt" "$PfDesk\pm del.txt" --to PB | Out-Null
  Pf item move "$PfDesk\pm odd.pmodd" --to PO | Out-Null
  Pf item move "$PfDesk\pm c.txt" --to PA | Out-Null
  Pf fence set PB sort name | Out-Null
  $null = PfWaitLog 'shell menu prewarmed|shell menu prewarm failed|shell menu not prewarmed' 60
  Start-Sleep -Seconds 2
  $rb = (FenceGet 'PB').windowRect
  $onB = ($MonB -and (MonOf ($rb.x + 20) ($rb.y + 20)).dev -eq $MonB.dev)
  Check "$($tag): a fence with icons stands on the second monitor" $onB "PB at $($rb.x),$($rb.y) $($rb.w)x$($rb.h)"
  if (-not $onB) { PfQuit; return }
  $pa = ItemPt 'PB' 'pm a'; $pb = ItemPt 'PB' 'pm b'; $pc = ItemPt 'PA' 'pm c'
  $midX = [int](($MonB.l + $MonB.r) / 2); $midY = [int](($MonB.t + $MonB.b) / 2)

  Click2 $pa[0] $pa[1]; Chord 0x12 0x0D; SheetAt "$tag F Alt+Enter, the pointer on the icon" $pa[0] $pa[1]
  foreach ($e in @(@('left', ($MonB.l + 6), $midY), @('right', ($MonB.r - 30), ($MonB.t + 200)), @('upper', $midX, ($MonB.t + 6)), @('lower', ($MonB.l + 300), ($MonB.b - 60)))) {
    Click2 $pa[0] $pa[1]; Move2 $e[1] $e[2]; Chord 0x12 0x0D; SheetAt "$tag F Alt+Enter, the pointer near the monitor's $($e[0]) edge" $e[1] $e[2]
  }
  Click2 $pa[0] $pa[1]; [G]::KeyDown(0x11); Click2 $pb[0] $pb[1]; [G]::KeyUp(0x11); Move2 $midX $midY; Chord 0x12 0x0D; SheetAt "$tag F Alt+Enter, two icons selected, the pointer in the monitor's middle" $midX $midY
  RClick2 $pb[0] $pb[1]; $m = MenuWin 8; Start-Sleep -Milliseconds 500
  $row = if ($m -ne [IntPtr]::Zero) { MenuPoint $m '^P&?roperties' } else { $null }
  if ($row) { Click2 $row[0] $row[1]; SheetAt "$tag M the icon menu's row, the menu opened by a right-click on the icon" $pb[0] $pb[1] } else { Check "$($tag) M the icon menu has the row" $false "menu: $(if ($m -ne [IntPtr]::Zero) { MenuTexts $m })"; CloseMenus }

  # The question of Shift+Delete on a file is a window of pecofence.exe; Esc.
  Click2 $pa[0] $pa[1]; $del = ItemPt 'PB' 'pm del'; Click2 $del[0] $del[1]; Chord 0x10 0x2E
  $q = WaitTop { @([W]::Tops('#32770')) | Where-Object { @('pecofence', 'pecofence-shell') -contains [W]::ProcOf($_) -and [G]::IsWindowVisible($_) -and [W]::Title($_) -match '^Delete' } } 8
  OnMon "$tag Q the question of Shift+Delete on a file" $q $MonB
  [G]::Press(0x1B); Start-Sleep -Milliseconds 1200

  # A file of no known type: Windows asks which program opens it, in a window of its own program.
  if ($Ow) {
  $odd = ItemPt 'PO' 'pm odd.pmodd'; Move2 $odd[0] $odd[1]; [Mon2]::Click($odd[0], $odd[1], $false); [Mon2]::Click($odd[0], $odd[1], $false)
  # (The window is found as the window in front: a list of the top-level windows does not have it.)
  $ow = WaitTop { $h = [L]::GetForegroundWindow(); if ([W]::ProcOf($h) -eq 'OpenWith') { $h } } 12
  Start-Sleep -Milliseconds 900
  OnMon "$tag O Windows' open-with window for a file of no known type" $ow $MonB
  [G]::Press(0x1B); Start-Sleep -Milliseconds 800
  Get-Process OpenWith -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep -Milliseconds 800
  }

  # 属性 in the menu of a Peek search row, Peek asked for with the pointer on the second monitor.
  Move2 $midX $midY; PeekKey; Start-Sleep -Milliseconds 900
  [G]::Type('pm a'); Start-Sleep -Milliseconds 1800
  $box = [G]::FindWindowW('PecoFence.PeekSearch', [NullString]::Value)
  if ($box -ne [IntPtr]::Zero) {
    $bk = Seen $box; $bm = @(Mons | Where-Object { $_.dev -eq $bk.dev })[0]; $bs = $bm.dpi / 96.0
    # The first row of the first group: under the 56 px box, the 38 px type tabs, the 4 px gap and the group heading (at 100 %).
    $prow = @([int]($bk.l + 200 * $bs), [int]($bk.t + 144 * $bs))
    RClick2 $prow[0] $prow[1]; Start-Sleep -Milliseconds 700; $m = MenuWin 3
    $row = if ($m -ne [IntPtr]::Zero) { MenuPoint $m '^P&?roperties' } else { $null }
    Row "$tag P the Peek search box at $($bk.l),$($bk.t) size $($bk.w)x$($bk.h) on $($bk.dev); its first row at $($prow -join ','); menu: $(if ($m -ne [IntPtr]::Zero) { 'open' } else { 'none' })"
    if ($row) { Click2 $row[0] $row[1]; SheetAt "$tag P the menu row of a Peek search result" $prow[0] $prow[1] } else { Check "$($tag) P the menu of a Peek search row has the row" $false ''; CloseMenus }
  } else { Check "$($tag) P the Peek search box is there" $false '' }
  for ($i = 0; $i -lt 4 -and @([W]::Tops('PecoFence.PeekDimmer') | Where-Object { [G]::IsWindowVisible($_) }).Count; $i++) { [G]::Press(0x1B); Start-Sleep -Milliseconds 500 }

  # An icon on the primary monitor: as before.
  Click2 $pc[0] $pc[1]; Chord 0x12 0x0D; SheetAt "$tag A Alt+Enter on the primary monitor, the pointer on the icon" $pc[0] $pc[1]

  # A loose icon of 「桌面」 arranged like the desktop, 「桌面」 on the second monitor.
  $inbox = @(PfJson fence list) | Where-Object { $_.kind -eq 'inbox' } | Select-Object -First 1
  Pf fence set $inbox.id desktopLayout false | Out-Null; Start-Sleep -Seconds 2
  Pf fence move $inbox.id --monitor $mb.id | Out-Null; Start-Sleep -Seconds 2
  Pf fence set $inbox.id desktopLayout true | Out-Null; Start-Sleep -Seconds 3
  $lp = LoosePt 'pm loose.txt' ($MonB.dpi / 96.0)
  if ($lp) { Click2 $lp[0] $lp[1]; Chord 0x12 0x0D; SheetAt "$tag L Alt+Enter on a loose icon of the desktop fence, the pointer on it" $lp[0] $lp[1] } else { Check "$($tag) L the loose icon has a cell on the second monitor" $false '' }
  PfQuit
  Start-Sleep -Seconds 2
}

Case 'setup'
CloseWindows
Set-Culture en-US
$all = @(Mons); $first = @($all | Where-Object { $_.primary })[0]; $second = @($all | Where-Object { -not $_.primary })[0]
Check 'two monitors of different scale, the primary one at 0,0' ($all.Count -eq 2 -and $first -and $second -and $first.dpi -ne $second.dpi) "$(($all | ForEach-Object { "$($_.dev) $($_.l),$($_.t) to $($_.r),$($_.b) dpi $($_.dpi)" }) -join ' / ')"
$aw = $first.r - $first.l; $bw = $second.r - $second.l; $bh = $second.b - $second.t
$places = @{ R = @('the second monitor to the right', $aw, 0); L = @('the second monitor to the left', (-$bw), 0); A = @('the second monitor above', 480, (-$bh)) }
foreach ($key in 'R', 'L', 'A') {
  if ($Part -notmatch $key) { continue }
  $pl = $places[$key]
  Case "$key $($pl[0])"
  $set = [Ps2]::Place($second.dev, $pl[1], $pl[2]); Start-Sleep -Seconds 5
  $now = @(Mons | Where-Object { -not $_.primary })[0]
  Check "$($key): the second monitor is at $($pl[1]),$($pl[2])" ($now -and $now.l -eq $pl[1] -and $now.t -eq $pl[2]) "ChangeDisplaySettingsEx $set; now at $($now.l),$($now.t)"
  Cases $key
}
if ($Part -match 'S') {
  Case 'S the primary monitor''s scale changed after the sign-in'
  $set = [Ps2]::Place($second.dev, $aw, 0); Start-Sleep -Seconds 5
  $was = [int]($first.dpi * 100 / 96)
  $to = if ($was -ge 150) { 125 } else { 150 }
  [Mon2]::Dpi($first.dev, $to) | Out-Null; Start-Sleep -Seconds 5
  $now = @(Mons | Where-Object { $_.primary })[0]
  Check "S: the primary monitor is at $to % now" ($now.dpi -eq [int]($to * 96 / 100)) "primary dpi $($now.dpi), this job's system DPI $([Ps2]::SystemDpi())"
  Cases 'S'
  [Mon2]::Dpi($first.dev, $was) | Out-Null; Start-Sleep -Seconds 5
}

Case 'cleanup'
[Ps2]::Place($second.dev, $aw, 0) | Out-Null; Start-Sleep -Seconds 4
PfQuit
Get-ChildItem -LiteralPath $PfDesk -Force | Where-Object { $_.Name -like 'pm *' } | Remove-Item -Force -ErrorAction SilentlyContinue
Check 'no sheet and no helper process is left' (-not @(Sheets).Count -and -not (Get-Process pecofence-shell -ErrorAction SilentlyContinue)) ''
