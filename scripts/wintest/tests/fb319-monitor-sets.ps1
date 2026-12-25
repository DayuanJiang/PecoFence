# Feedback #319: a notebook (125 %) and an external monitor of another scale (100 %). What a
# person arranges on the notebook's screen while the monitor is connected stays when it goes and
# when it comes back, and the other way round; the monitor's own fences go to the notebook and
# return to their places. On 0.5.5 the notebook's fences took the older arrangement of the other
# set of monitors at every change: a moved fence jumped back, a rolled one opened again, a new one
# flew to a far free spot (every set kept its own record; now a fence on a monitor that is
# connected as before, at the same resolution and scale, keeps the spot and roll state it has,
# and the record of the set that is entered is written with it: PecoFence is started anew in each set).
# Manual: a console session with two virtual monitors of different scales, the first one the
# primary one at 0,0 and the second to its right, as these two leave it (an RDP session gives
# every monitor one scale; see their heads):
#   hyperv/vdd-prep.ps1 as Administrator, once
#   WINTEST_NO_RDP=1 run.sh --box <console box> --var First=1920x1080@125 --var Second=1920x1080@100 hyperv/vdd-two-monitors.ps1
#   WINTEST_NO_RDP=1 run.sh --box <console box> tests/fb319-monitor-sets.ps1      (2 min)
# The second monitor goes and comes in one change each, as a cable does: the two sets of displays
# are read once (QueryDisplayConfig) and Windows is sent to one or the other (SetDisplayConfig).
# A display taken out with ChangeDisplaySettingsEx alone does not come back that way (-1). The
# steps end with both monitors connected.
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
trap { PfTrap $_; continue }
$PfAllowLogErrors = $true
# Animations on, as on a person's PC (a test box has them off): the fences waited to glide then, and the ones that
# Windows had put on the primary monitor pushed those there away for good (0.5.6: L3 in the second round).
[Anim]::Set($true)
Add-Type -AssemblyName System.Windows.Forms
$screens = @([System.Windows.Forms.Screen]::AllScreens)
$sa = @($screens | Where-Object { $_.Primary })[0]; $sb = @($screens | Where-Object { -not $_.Primary })[0]

function LogLines() { return @(Get-Content (PfLogPath) -Encoding UTF8 -ErrorAction SilentlyContinue).Count }
# PecoFence's line on a display change to $n monitors, written after line $since; then the fences' glide.
function WaitSet([int]$n, [int]$since) {
  for ($i = 0; $i -lt 100; $i++) {
    $hit = @(Get-Content (PfLogPath) -Encoding UTF8 -ErrorAction SilentlyContinue | Select-Object -Skip $since | Where-Object { $_ -match "display changed monitors=$n " })
    if ($hit.Count) { Start-Sleep -Seconds 5; return $true }
    Start-Sleep -Milliseconds 250
  }
  return $false
}
# A display change is Windows' own doing in the fences' windows: for 0.2 to 0.3 s it moves them (SetWindowPos
# of the shadow windows beside WM_DPICHANGED), and timer messages of 100 ms and more come together (r11-pc,
# a Windows 11 guest, bin-97 and bin-104 alike: 4 to 11 such messages at a change, the longest 186 to 288 ms;
# once in seven runs two fell together and the guard read 335 ms without an answer). The change and the
# fences' glide after it are marked for the UI thread guard, which sets no limit inside a marked stretch,
# so the steps hold the stretch themselves: every record of the UI thread without an answer in it is over
# within 1 s (the guard's limit for a start and for the software renderer's first drawing), and none is
# left open. A real hang at a display change still fails the job.
function SetGo([string]$set, [int]$n, [string]$said, [string]$saw) {
  $c = LogLines
  PfStallBegin "a display change: Windows moves the fences' windows for 0.2 to 0.3 s; the steps hold the stretch to 1 s themselves"
  $r = [MonSets]::Go($set); $seen = WaitSet $n $c
  PfStallEnd
  Log "$($said): $r; $($saw): $seen"
  $lines = @(Get-Content (PfLogPath) -Encoding UTF8 -ErrorAction SilentlyContinue | Select-Object -Skip $c)
  $long = @($lines | ForEach-Object { if ($_ -match 'UI thread responding again ms=(\d+)') { [int]$Matches[1] } })
  $open = @($lines | Where-Object { $_ -match 'UI thread not responding' }).Count - $long.Count
  $worst = 0; foreach ($ms in $long) { if ($ms -gt $worst) { $worst = $ms } }
  Check "$($said): the fences answer again within 1 s" ($worst -lt 1000 -and $open -le 0) "records of the UI thread without an answer: $($long.Count), the longest $worst ms, left open: $open"
}
function Gone() { SetGo 'alone' 1 'the second monitor goes' 'PecoFence saw one monitor' }
function Back() { SetGo 'both' 2 'the second monitor is back' 'PecoFence saw two monitors' }
# Title -> place, size and roll state of every fence (the desktop fence, arranged like the desktop, covers the icon columns: left out).
function Fences() {
  $s = @{}
  foreach ($f in @(PfJson fence list)) {
    if (-not $f -or -not $f.title -or $f.desktopLayout) { continue }
    $r = $f.windowRect
    $s[$f.title] = "$($r.x),$($r.y) $($r.w)x$($r.h)$(if ($f.rolledUp) { ' rolled' })"
  }
  return $s
}
function State([string]$tag) {
  $s = Fences
  Log "STATE $tag | $(@($s.Keys | Sort-Object | ForEach-Object { "$_=$($s[$_])" }) -join ' | ')"
  ShotAll "fb319-$($tag -replace '\W+', '-')"
  return $s
}
# The fences of $was that are elsewhere, or rolled otherwise, in $now.
function Differ($was, $now) { return @($was.Keys | Sort-Object | Where-Object { $was[$_] -ne $now[$_] } | ForEach-Object { "$($_): $($was[$_]) -> $($now[$_])" }) }
function Same([string]$name, $was, $now) { $d = Differ $was $now; Check $name ($d.Count -eq 0) "$($d.Count) of $($was.Count) differ: $($d -join ' ;; ')" }
function Only($s, $titles) { $o = @{}; foreach ($t in $titles) { $o[$t] = $s[$t] }; return $o }

Case 'two monitors of different scales, and the two sets'
Check 'the session has two monitors, the primary one at 0,0 and the other to its right' ($screens.Count -eq 2 -and $sa -and $sb -and $sb.Bounds.X -eq $sa.Bounds.Width) "$(($screens | ForEach-Object { "$($_.DeviceName) $($_.Bounds.X),$($_.Bounds.Y) $($_.Bounds.Width)x$($_.Bounds.Height)$(if ($_.Primary) { ' primary' })" }) -join ' | ')"
if ($screens.Count -ne 2 -or -not $sb) { return }
$scales = ([Mon2]::Dpi('', 0)).Trim() -replace "\r?\n", ' / '
$pa = 100; if ($scales -match "$([regex]::Escape($sa.DeviceName))\|[^|/]*\|(\d+)") { $pa = [int]$Matches[1] }
$pb = 100; if ($scales -match "$([regex]::Escape($sb.DeviceName))\|[^|/]*\|(\d+)") { $pb = [int]$Matches[1] }
Log "monitors: $scales; kept 'both': $([MonSets]::Keep('both'))"
Log "the second monitor out: $([MonSets]::Out($sb.DeviceName))"; Start-Sleep -Seconds 4
# The first monitor alone has a scale of its own in Windows' record: the one it has beside the second.
if ((([Mon2]::Dpi('', 0)).Trim()) -notmatch "\|$pa\s*$") { [Mon2]::Dpi($sa.DeviceName, $pa) | Out-Null; Start-Sleep -Seconds 3 }
Log "alone: $(([Mon2]::Dpi('', 0)).Trim()); kept 'alone': $([MonSets]::Keep('alone'))"

Case 'the notebook alone: the fences are made'
PfStart
Pf settings set featureTips false | Out-Null
ClearFences | Out-Null
$gapDip = 8; try { $gapDip = [int](Pf settings get snapping.gapPx) } catch { }
$g = [int][math]::Round($gapDip * $pa / 100)
$bx = $sb.Bounds.X; $ah = $sa.Bounds.Height
foreach ($n in 1..8) { Set-Content -LiteralPath (Join-Path $PfDesk "fb319 file $n.txt") -Value 'x' -Encoding ASCII }
$w = 400; $h = 250
# A column of three and a fence beside its first, a snapping gap apart; a free one, a rolled one, one rolled at the top edge, one near the bottom.
Pf fence create --title L1 --rect "20,20,$w,$h" | Out-Null
Pf fence create --title L2 --rect "20,$(20 + $h + $g),$w,$h" | Out-Null
Pf fence create --title L3 --rect "20,$(20 + 2 * ($h + $g)),$w,$h" | Out-Null
Pf fence create --title T2 --rect "$(20 + $w + $g),20,$w,$h" | Out-Null
Pf fence create --title Free --rect '950,420,420,300' | Out-Null
Pf fence create --title Roll --rect '1450,330,380,260' | Out-Null
Pf fence create --title Dock --rect '1450,0,380,220' | Out-Null
Pf fence create --title Bot --rect "950,$($ah - 60 - 260),420,250" | Out-Null
Start-Sleep -Seconds 2
Pf item move (Join-Path $PfDesk 'fb319 file 1.txt') (Join-Path $PfDesk 'fb319 file 2.txt') --to L1 | Out-Null
Pf item move (Join-Path $PfDesk 'fb319 file 3.txt') --to Free | Out-Null
Pf item move (Join-Path $PfDesk 'fb319 file 4.txt') --to Roll | Out-Null
Pf fence roll Roll | Out-Null; Pf fence roll Dock | Out-Null
Start-Sleep -Seconds 3
$alone0 = State 'the notebook alone, as made'

Case 'the monitor is connected: the notebook keeps its fences, some go to the monitor'
Back
Same 'the monitor connected for the first time: every fence is where it was on the notebook' $alone0 (State 'the monitor connected the first time')
$gb = [int][math]::Round($gapDip * $pb / 100)
Pf fence move Free --x ($bx + 300) --y 520 | Out-Null
Pf fence move Roll --x ($bx + 900) --y 330 | Out-Null
Pf fence create --title B1 --rect "$($bx + 40),40,360,240" | Out-Null
Pf fence create --title B2 --rect "$($bx + 40 + 360 + $gb),40,360,240" | Out-Null
Pf fence create --title B4 --rect "$($bx + 40),$(40 + 240 + $gb),360,180" | Out-Null
Pf fence create --title B3 --rect "$($bx + $sb.Bounds.Width - 400),0,380,220" | Out-Null
Pf fence roll B3 | Out-Null
Pf item move (Join-Path $PfDesk 'fb319 file 5.txt') (Join-Path $PfDesk 'fb319 file 6.txt') --to B1 | Out-Null
Start-Sleep -Seconds 4
$both = State 'both monitors, arranged'
$onA = @('L1', 'L2', 'L3', 'T2', 'Dock', 'Bot')

Case 'the monitor goes and comes back twice, nothing arranged in between'
Gone
$alone = State 'the monitor gone 1'
Same 'the monitor gone: the fences of the notebook are where they were' (Only $both $onA) $alone
Back
Same 'the monitor back: every fence is where it was put with both monitors' $both (State 'the monitor back 1')
Gone
Same 'the monitor gone again: every fence is where it was the first time' $alone (State 'the monitor gone 2')
Back
Same 'the monitor back again: every fence is where it was put with both monitors' $both (State 'the monitor back 2')

Case 'with the monitor connected the notebook is arranged anew, then the monitor goes'
Pf fence move T2 --x (20 + $w + $g) --y (20 + $h + $g) | Out-Null
Pf fence create --title N1 --rect "$(20 + $w + $g),20,300,$h" | Out-Null
Pf fence roll L3 | Out-Null
Pf item move (Join-Path $PfDesk 'fb319 file 8.txt') --to N1 | Out-Null
Start-Sleep -Seconds 4
$both2 = State 'both monitors, the notebook arranged anew'
$onA += 'N1'
Gone
Same 'the monitor gone: the moved, the new and the rolled fence of the notebook are as they were just put (on 0.5.5: back at the older place, at a far free spot, open again)' (Only $both2 $onA) (State 'the monitor gone after the new arrangement')
# The record of the set that was entered holds the kept places: a new start with these monitors shows them
# (on 0.5.5 the record of the notebook alone still had the older places).
PfQuit; Start-Sleep -Seconds 2; PfStart; Start-Sleep -Seconds 4
Same 'PecoFence started again with the notebook alone: its fences are still as they were put with both monitors' (Only $both2 $onA) (State 'the notebook alone after a new start')
Back
Same 'the monitor back: every fence is where it was put' $both2 (State 'the monitor back after the new arrangement')
PfQuit; Start-Sleep -Seconds 2; PfStart; Start-Sleep -Seconds 4
Same 'PecoFence started again with both monitors: every fence is where it was put' $both2 (State 'both monitors after a new start')

Case 'with the notebook alone it is arranged anew, then the monitor comes back'
Gone
Pf fence move Bot --x 950 --y ($ah - 60 - 280) | Out-Null
Pf fence roll L1 | Out-Null
Start-Sleep -Seconds 4
$alone3 = State 'the notebook alone, arranged anew'
Back
$exp = @{}; foreach ($k in $both2.Keys) { $exp[$k] = $both2[$k] }; foreach ($k in $onA) { $exp[$k] = $alone3[$k] }
Same 'the monitor back: the notebook''s fences are as they were just put, the monitor''s are back on it (on 0.5.5: the notebook''s as they were with both monitors before)' $exp (State 'the monitor back after the notebook was arranged anew')
Gone
Same 'the monitor gone once more: every fence is where it was on the notebook alone' $alone3 (State 'the monitor gone once more')

Case 'cleanup'
PfQuit
Get-ChildItem -LiteralPath $PfDesk -Filter 'fb319 file *.txt' | Remove-Item -Force -ErrorAction SilentlyContinue
Log "both monitors connected again: $([MonSets]::Go('both'))"; Start-Sleep -Seconds 3
