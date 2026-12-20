# Feedback #164 (Windows 10, a 1024x768 primary monitor beside a 3840x2160 one): with PecoFence
# running "no Explorer window opens on the desktop any more, each is on the taskbar only". A
# folder opened from a fence on the monitor that is not the primary one came up on the primary
# monitor, every time anew, also after its window had been moved back; someone who does not look
# at that monitor sees a taskbar button and no window. Windows' own desktop opens the folder of
# an icon on the icon's monitor: it names that monitor in the call (SHELLEXECUTEINFO's hMonitor),
# and File Explorer puts the window on the primary monitor when none is named, whatever the
# owner window, the pointer and the window's last place. PecoFence now names the monitor the
# open is asked from.
# Here: folders in a fence on the second monitor are opened by a double-click, by Enter and by
# the menu's Open; once more after the window was moved to the primary monitor and closed there;
# a folder fence's 在资源管理器中打开文件夹; a folder in a fence on the primary monitor; and
# Windows' own desktop icon on the second monitor as the reference.
# Manual: a console session with two virtual monitors, the first one the primary one at 0,0 and
# the second to its right (an RDP session of the kit has one monitor; see their heads):
#   hyperv/vdd-prep.ps1 as Administrator, once (vdd_settings.xml: count 2 and the two sizes)
#   WINTEST_NO_RDP=1 run.sh --box <console box> --var First=1024x768@100 --var Second=3840x2160@125 hyperv/vdd-two-monitors.ps1
#   WINTEST_NO_RDP=1 run.sh --box <console box> tests/fb164-open-monitor.ps1      (1 min)
# Found on Windows Server 2022 (the Windows 10 desktop); any two sizes and scales do.
trap { PfTrap $_; continue }
. C:\pf\kit\deskicons.ps1
. C:\pf\kit\mon2.ps1
Add-Type @'
using System; using System.Collections.Generic; using System.Runtime.InteropServices; using System.Text; using System.Threading;
public static class Om {
  delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc f, IntPtr l);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr ctx);
  [StructLayout(LayoutKind.Sequential)] struct RECT { public int l, t, r, b; }
  static string Cls(IntPtr h) { var s = new StringBuilder(128); GetClassNameW(h, s, 128); return s.ToString(); }
  // File Explorer's folder windows, shown or not.
  public static IntPtr[] Cabinets() {
    var l = new List<IntPtr>();
    EnumProc cb = (h, p) => { if (Cls(h) == "CabinetWClass") l.Add(h); return true; };
    EnumWindows(cb, IntPtr.Zero); GC.KeepAlive(cb);
    return l.ToArray();
  }
  // The folder window that is not in `had`, 0.7 s after it is shown: "hwnd l,t,r,b" (physical px), or "none".
  public static string NewWindow(IntPtr[] had, int waitMs) {
    SetThreadDpiAwarenessContext(new IntPtr(-4));
    var known = new HashSet<IntPtr>(had); var sw = System.Diagnostics.Stopwatch.StartNew();
    while (sw.ElapsedMilliseconds < waitMs) {
      foreach (var h in Cabinets()) if (!known.Contains(h) && IsWindowVisible(h)) { Thread.Sleep(700); RECT r; GetWindowRect(h, out r); return h + " " + r.l + "," + r.t + "," + r.r + "," + r.b; }
      Thread.Sleep(20);
    }
    return "none";
  }
}
'@
function CloseFolders() {
  try { (New-Object -ComObject Shell.Application).Windows() | ForEach-Object { $_.Quit() } } catch {}
  for ($k = 0; $k -lt 20 -and @([Om]::Cabinets()).Count; $k++) { Start-Sleep -Milliseconds 100 }
  Start-Sleep -Milliseconds 300
}
function VDbl($x, $y) { [Mon2]::Click($x, $y, $false); Start-Sleep -Milliseconds 60; [Mon2]::Click($x, $y, $false) }
# Which monitor a window "hwnd l,t,r,b" stands on, by its middle: 'second', 'primary' or 'none'.
function OnMon($w) {
  if ($w -eq 'none') { return 'none' }
  $r = ($w -split ' ')[1] -split ','
  $mx = ([int]$r[0] + [int]$r[2]) / 2
  if ($mx -ge $script:Sx) { return 'second' } else { return 'primary' }
}
# One open: what $do does, the new folder window's monitor; the window is closed unless -Keep.
function Opened([string]$what, [scriptblock]$do, [switch]$Keep) {
  $had = [Om]::Cabinets()
  & $do | Out-Null
  $w = [Om]::NewWindow($had, 8000)
  $on = OnMon $w
  Log "OPEN $what | window $w | on the $on monitor"
  $script:LastWin = if ($w -eq 'none') { [IntPtr]::Zero } else { [IntPtr][int64](($w -split ' ')[0]) }
  if (-not $Keep) { CloseFolders }
  return $on
}

Case 'two monitors'
CloseFolders
$screens = @([System.Windows.Forms.Screen]::AllScreens)
$sa = @($screens | Where-Object { $_.Primary })[0]; $sb = @($screens | Where-Object { -not $_.Primary })[0]
Check 'the session has two monitors, the primary one at 0,0 and the other to its right' ($screens.Count -eq 2 -and $sa -and $sb -and $sa.Bounds.X -eq 0 -and $sb.Bounds.X -eq $sa.Bounds.Width) "$(($screens | ForEach-Object { "$($_.DeviceName) $($_.Bounds.X),$($_.Bounds.Y) $($_.Bounds.Width)x$($_.Bounds.Height)$(if ($_.Primary) { ' primary' })" }) -join ' | '); scales $(([Mon2]::Dpi('', 0)).Trim() -replace "\r?\n", ' / ')"
if ($screens.Count -ne 2 -or -not $sb) { return }
$script:Sx = $sb.Bounds.X
$tag = 'fb164-' + (($PfInst -replace '\D', '') + '0000').Substring(0, 4)
$names = @('a', 'b', 'c', 'd', 'e', 'n', 'w', 'p') | ForEach-Object { "$tag-$_" }
foreach ($n in $names) { New-Item -ItemType Directory -Force (Join-Path $PfDesk $n) | Out-Null; Set-Content (Join-Path (Join-Path $PfDesk $n) 'a.txt') 'x' }
Start-Sleep -Seconds 2
PfStart
Start-Sleep -Seconds 3
Pf settings set featureTips false | Out-Null
ClearFences | Out-Null
# A fence on the second monitor (one row of five folders), one on the primary monitor, and a
# folder fence on the second monitor.
Pf fence create --title Far --rect "$($script:Sx + 300),150,700,190" | Out-Null
Pf fence create --title Near --rect '40,300,300,190' | Out-Null
Pf fence create --portal (Join-Path $PfDesk "$tag-p") --rect "$($script:Sx + 300),420,400,190" | Out-Null
Start-Sleep -Milliseconds 800
foreach ($k in 'a', 'b', 'c', 'd', 'e') { Pf item move (Join-Path $PfDesk "$tag-$k") --to Far | Out-Null }
Pf item move (Join-Path $PfDesk "$tag-n") --to Near | Out-Null
Start-Sleep -Milliseconds 1200
$far = (FenceGet 'Far').windowRect
Check 'the fence Far is on the second monitor with its five folders' ($far.x -ge $script:Sx -and @(PfJson item list --fence Far).Count -eq 5) "Far at $($far.x),$($far.y) $($far.w)x$($far.h); items $(@(PfJson item list --fence Far).Count)"

Case 'a folder icon in a fence on the second monitor'
$n = "$tag-a"
$on = Opened 'double-click' { $p = ItemPt 'Far' $n; VDbl $p[0] $p[1] }
Check 'a double-click: the folder''s window opens on the monitor of the fence' ($on -eq 'second') "on the $on monitor"
$n = "$tag-b"
$on = Opened 'Enter' { $p = ItemPt 'Far' $n; [Mon2]::Click($p[0], $p[1], $false); Start-Sleep -Milliseconds 700; [G]::Press(0x0D) }
Check 'Enter: the folder''s window opens on the monitor of the fence' ($on -eq 'second') "on the $on monitor"
$n = "$tag-c"
$script:first = ''
$on = Opened 'the menu''s Open' {
  $p = ItemPt 'Far' $n; [Mon2]::Click($p[0], $p[1], $true)
  $m = MenuWin 8
  if ($m -eq [IntPtr]::Zero) { Log 'no menu'; return }
  Start-Sleep -Milliseconds 500
  $script:first = (@(MenuRows $m | Where-Object { $_.text }) | Select-Object -First 1).text
  [G]::Press(0x28); Start-Sleep -Milliseconds 200; [G]::Press(0x0D)
}
Check 'the menu''s Open: the folder''s window opens on the monitor of the fence' ($on -eq 'second' -and $script:first -match '^(Open|打开)') "on the $on monitor; the menu's first row: '$($script:first)'"
CloseMenus
$line = PfWaitLog 'open: the monitor named to Windows' 3
Check 'the log says which monitor was named' ($line -match 'by_owner=true' -and $line -match 'primary=false') "$line"

Case 'the window moved to the primary monitor and closed there'
# File Explorer keeps a folder window's place; the next open is on the fence's monitor all the same.
$n = "$tag-d"
$on1 = Opened 'double-click, the first time' { $p = ItemPt 'Far' $n; VDbl $p[0] $p[1] } -Keep
if ($script:LastWin -ne [IntPtr]::Zero) { [L]::MoveWindow($script:LastWin, 60, 60, 700, 500, $true) | Out-Null; Start-Sleep -Milliseconds 600; $r = Rect $script:LastWin; Log "moved to $($r.L),$($r.T),$($r.R),$($r.B)" }
CloseFolders
$on2 = Opened 'double-click, after its window was closed on the primary monitor' { $p = ItemPt 'Far' $n; VDbl $p[0] $p[1] }
Check 'opened again, the window is on the monitor of the fence' ($on1 -eq 'second' -and $on2 -eq 'second') "the first time on the $on1 monitor, then moved to the primary one and closed, again on the $on2 monitor"

Case 'a folder fence on the second monitor: 在资源管理器中打开文件夹'
$pf = @(PfJson fence list) | Where-Object { $_ -and $_.title -eq "$tag-p" } | Select-Object -First 1
$wr = $pf.windowRect
$script:row = ''
$on = Opened 'the fence menu''s row' {
  [Mon2]::Click([int]($wr.x + $wr.w / 2), [int]($wr.y + 14), $true)
  $m = MenuWin 8
  if ($m -eq [IntPtr]::Zero) { Log 'no menu'; return }
  Start-Sleep -Milliseconds 500
  $q = MenuPoint $m 'Open folder in File Explorer|在资源管理器中打开文件夹'
  if (-not $q) { Log "no such row among: $(MenuTexts $m)"; return }
  $script:row = 'found'
  [Mon2]::Click($q[0], $q[1], $false)
}
Check 'the folder''s window opens on the monitor of the folder fence' ($on -eq 'second' -and $script:row) "on the $on monitor; fence at $($wr.x),$($wr.y); row $($script:row)"
CloseMenus

Case 'a fence on the primary monitor'
$n = "$tag-n"
$on = Opened 'double-click in the fence Near' { $p = ItemPt 'Near' $n; VDbl $p[0] $p[1] }
Check 'a double-click in a fence on the primary monitor opens the window there' ($on -eq 'primary') "on the $on monitor"

Case 'Windows'' own desktop icon on the second monitor (what Windows does)'
Pf settings set hideRealIcons false | Out-Null; Start-Sleep -Milliseconds 1500
$n = "$tag-w"
$org = [DeskIcons]::Origin() -split ','
$y = [int]($sb.Bounds.Height * 0.8)
Log "icon placed: $([DeskIcons]::Place($n, ($script:Sx + 500 - [int]$org[0]), ($y - [int]$org[1]))); Windows' icons shown: $([W]::IconsVisible())"
Start-Sleep -Seconds 3
$pt = $null
foreach ($l in [DeskIcons]::List()) { $q = $l -split '\|'; if ($q[0] -like "*\$n") { $pt = @(([int]$org[0] + [int]$q[1] + 30), ([int]$org[1] + [int]$q[2] + 30)) } }
$on = 'no icon'
if ($pt) { Log "icon at $($pt -join ','), window there: $([W]::RootClassAt($pt[0], $pt[1]))"; $on = Opened 'Windows'' desktop icon' { VDbl $pt[0] $pt[1] } }
Check 'Windows itself opens the folder of a desktop icon on the icon''s monitor' ($on -eq 'second') "on the $on monitor; icon at $($pt -join ',')"
Pf settings set hideRealIcons true | Out-Null
CloseFolders
PfQuit
foreach ($n in $names) { Remove-Item -LiteralPath (Join-Path $PfDesk $n) -Recurse -Force -ErrorAction SilentlyContinue }
