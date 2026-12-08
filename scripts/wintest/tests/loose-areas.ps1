# Loose icons on the other monitors (feedback #283, #285): 「桌面」 arranged like the desktop has its
# icons on one monitor; an icon let go on the empty desktop of another monitor, and what the
# desktop's menu makes there, should stay on that monitor as on a Windows desktop.
# Each other monitor gets a loose area of its own, a fence 「桌面 2」 that is arranged like the
# desktop there while 「桌面」 is (0.5.5: every icon below went to 「桌面」 on the first monitor).
#   T  the area's title in a Chinese interface: 「桌面 2」
#   D  a loose icon of 「桌面」 dragged to the second monitor's empty desktop
#   F  an icon of a fence on the second monitor dragged to the empty desktop beside the fence
#   N  a new file after a right-click on the second monitor's empty desktop, no fence there; the
#      desktop menu's New > Text Document there, with its name box; the menu's Paste there
#   H  an icon of the area moved by hand to another cell
#   M  a rectangle drawn on the second monitor selects the area's icons, Ctrl+C copies them
#   2  a rectangle drawn over icons of both monitors selects them all: Ctrl+C copies them,
#      Delete deletes them, Ctrl+Z brings each back to its monitor
#   B  an icon of the area dragged back to the first monitor's empty desktop
#   I  an icon of the area dragged into a fence on the second monitor
#   Z  Ctrl+Z after an icon was let go on the second monitor
#   E  the area emptied: no window, the fence stays; the next icon let go there uses it again
#   G  two icons of 「桌面」 dragged to the second monitor at once
#   A  a file of a folder fence dragged to the second monitor's empty desktop
#   X  像桌面一样排列 off: 「桌面」 and the area are fences; on again: loose as before
#   Q  a double-click on the second monitor's empty desktop hides the fences and the loose icons
#      of both monitors, the next one shows them
#   W  Win+D: the area's window is treated as 「桌面」's
#   K  Peek opened and closed
#   R  PecoFence started again: the area and its cells are as before
#   P  自由摆放 off: the area's icons stand down the columns as 「桌面」's; on: in their cells
#   O  the area sorted by name: its icons line up from the top left of its monitor
#   C  a second area on one monitor shows as a fence; dragged to the monitor without loose
#      icons it spreads out there
#   Y  Windows' own desktop icons shown: no window for 「桌面」 and for the area; hidden again:
#      both loose
#   3  a file dragged from a File Explorer window to the second monitor's empty desktop
#   1  more icons than the second monitor has cells: the +N mark there, a click puts them into a
#      new fence on that monitor, Ctrl+Z puts them back
#   S  the second monitor's scale changed and changed back
#   U  the second monitor goes: the area is a fence with its icons on the first; it comes back:
#      loose in the same cells
#   L  the area's fence deleted: its icons are in 「桌面」
#   4  the only icon of an area deleted with Delete (the area's window goes with it): Ctrl+Z
#      brings it back to its cell on the second monitor
#   --var Place=left|above   the second monitor to the left of the first, or above it
#   --var Rec=before|after   with Part=V: the desktop menu's New > Text Document beside a fence
#                            on the second monitor, recorded for the before / after clip; with
#                            Part=J: a loose icon dragged to the second monitor (to its right)
# Needs a box whose user is on the console session with two virtual monitors (the second to the
# right of the first):
#   WINTEST_NO_RDP=1 run.sh --box <console box> --var First=1920x1080@125 --var Second=1920x1080@100 hyperv/vdd-two-monitors.ps1
#   WINTEST_NO_RDP=1 run.sh --box <console box> [--var Part=TDFNHM2BIZEGA3XQWKRPOCY1SUL4] tests/loose-areas.ps1
# Where each icon ended goes to shots\loose-areas.tsv.
trap { PfTrap $_; continue }
if (-not $Part) { $Part = 'TDFNHM2BIZEGA3XQWKRPOCY1SUL4' }
. C:\pf\kit\mon2.ps1
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class LaMouse {
  [DllImport("user32.dll")] static extern void mouse_event(uint f, int dx, int dy, uint data, UIntPtr extra);
  [DllImport("user32.dll")] static extern int GetSystemMetrics(int i);
  [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr c);
  // The pointer to a point of the virtual screen (physical px, any monitor), as real mouse input.
  public static void Move(int x, int y) {
    SetThreadDpiAwarenessContext(new IntPtr(-4));
    int vx = GetSystemMetrics(76), vy = GetSystemMetrics(77), vw = GetSystemMetrics(78), vh = GetSystemMetrics(79);
    mouse_event(0xC001, (int)Math.Round((x - vx) * 65535.0 / (vw - 1)), (int)Math.Round((y - vy) * 65535.0 / (vh - 1)), 0, UIntPtr.Zero);
  }
  public static void Button(bool down) { mouse_event(down ? 2u : 4u, 0, 0, 0, UIntPtr.Zero); }
}
'@
function Note($case, $what) { "$case" + [char]9 + $what | Add-Content "$PfShots\loose-areas.tsv" -Encoding UTF8; Log "LA $($case): $what" }
function Fmt($r) { if (-not $r) { return 'none' }; return "($($r.x),$($r.y) $($r.w)x$($r.h))" }
function Inside($r, $x, $y) { return $r -and $x -ge $r.x -and $x -lt $r.x + $r.w -and $y -ge $r.y -and $y -lt $r.y + $r.h }
function MonAt($x, $y) { return @($script:Mons | Where-Object { Inside $_.rect $x $y }) | Select-Object -First 1 }
# A drag with real mouse input between any two points of the virtual screen.
function LaDrag($x0, $y0, $x1, $y1) {
  [LaMouse]::Move($x0, $y0); Nap 250
  [LaMouse]::Button($true); Nap 200
  for ($i = 1; $i -le 30; $i++) { [LaMouse]::Move([int]($x0 + ($x1 - $x0) * $i / 30), [int]($y0 + ($y1 - $y0) * $i / 30)); Nap 30 }
  Nap 500
  [LaMouse]::Button($false); Start-Sleep -Milliseconds 1200
}
# A spot of bare desktop near the middle of work area $wa: Windows' desktop at the point and 60 px around it.
function Bare($wa, $dx = 0, $dy = 0) {
  $desk = @('Progman', 'WorkerW')
  $cx = $wa.x + [int]($wa.w / 2) + $dx; $cy = $wa.y + [int]($wa.h / 2) + $dy
  foreach ($d in 0..12) {
    foreach ($p in @(@(($cx + 40 * $d), $cy), @(($cx - 40 * $d), $cy), @($cx, ($cy + 40 * $d)), @($cx, ($cy - 40 * $d)))) {
      if (-not (Inside $wa $p[0] $p[1])) { continue }
      $ok = $true
      foreach ($o in @(@(0, 0), @(-60, -60), @(60, -60), @(-60, 60), @(60, 60))) { if ($desk -notcontains [W]::RootClassAt($p[0] + $o[0], $p[1] + $o[1])) { $ok = $false; break } }
      if ($ok) { return $p }
    }
  }
  return $null
}
# Where the item named $file shows: its fence, and the middle of its icon on screen (its cell of
# a fence arranged like the desktop, else the middle of the fence), with the monitor of that point.
function LaWhere($file) {
  $it = @(PfJson item list) | Where-Object { $_.fileName -eq $file } | Select-Object -First 1
  if (-not $it) { return $null }
  $f = FenceGet $it.fence
  $r = $f.windowRect; $pt = $null; $cell = $null
  if ($f.desktopLayout -and $f.desktopCells -and $f.desktopCells."$($it.id)" -and $r) {
    $c = $f.desktopCells."$($it.id)"; $cell = $c -join ','
    $m = MonAt ($r.x + [int]($r.w / 2)) ($r.y + [int]($r.h / 2)); $s = if ($m) { $m.dpi / 96.0 } else { 1.0 }
    $pt = @([int]($r.x + [math]::Round(4 * $s) + ($c[0] + 0.5) * [math]::Round(80 * $s)), [int]($r.y + [math]::Round(4 * $s) + ($c[1] + 0.3) * [math]::Round(96 * $s)))
  } elseif ($r) { $pt = @([int]($r.x + $r.w / 2), [int]($r.y + $r.h / 2)) }
  $mon = if ($pt) { MonAt $pt[0] $pt[1] } else { $null }
  return [pscustomobject]@{ fence = $f.title; kind = $f.kind; desktop = [bool]$f.desktopLayout; window = [bool]$r; rect = $r; pt = $pt; cell = $cell; mon = $(if ($mon) { $mon.label } else { 'none' }) }
}
function WaitWhere($file, $sec = 8) { for ($i = 0; $i -lt $sec * 4; $i++) { $w = LaWhere $file; if ($w -and $w.pt) { return $w }; Start-Sleep -Milliseconds 250 }; return (LaWhere $file) }
function Fmtw($w) { if (-not $w) { return 'not found' }; return "fence '$($w.fence)' ($($w.kind), like the desktop $($w.desktop)) $(Fmt $w.rect) cell $($w.cell) at $($w.pt -join ',') on monitor $($w.mon)" }
function CloseDeskMenu() { for ($i = 0; $i -lt 3; $i++) { [G]::Press(0x1B); Start-Sleep -Milliseconds 400 }; CloseMenus }
# The loose areas of the other monitors: the plain fences with desktopLayout.
function Areas() { return @(@(PfJson fence list) | Where-Object { $_.kind -eq 'virtual' -and $_.desktopLayout } | ForEach-Object { FenceGet $_.id }) }
# Arranged like the desktop: the window starts at the top left of its monitor's work area.
function Loose($f) {
  if (-not $f -or -not $f.windowRect) { return $false }
  $r = $f.windowRect; $m = MonAt ($r.x + 10) ($r.y + 10)
  return [bool]($m -and $r.x -eq $m.workArea.x -and $r.y -eq $m.workArea.y)
}
# The fence's window (by its place), and whether it is on screen.
function FenceShown($f) {
  if (-not $f -or -not $f.windowRect) { return 'no window' }
  foreach ($h in @([W]::Tops('PecoFence.Fence'))) { $r = Rect $h; if ($r.L -eq $f.windowRect.x -and $r.T -eq $f.windowRect.y) { return $(if ([G]::IsWindowVisible($h)) { 'shown' } else { 'hidden' }) } }
  return 'hidden'
}
# A file of a kind no rule takes, as a loose icon of 「桌面」; then let go at $to.
function Loosen($name, $to) {
  Set-Content -LiteralPath (Join-Path $PfDesk $name) 'x'
  $w = WaitWhere $name
  if ($w -and $w.pt -and $to) { LaDrag $w.pt[0] $w.pt[1] $to[0] $to[1]; Held "the drag of $name from $($w.pt -join ',') to $($to -join ',')" }
  return (WaitWhere $name)
}
# PecoFence's UI thread does not answer (its own guard's last word): what is on screen then.
function Held($what) {
  $last = @(Get-Content (PfLogPath) -Encoding UTF8 -ErrorAction SilentlyContinue | Where-Object { $_ -match 'UI thread (not responding|responding again)' }) | Select-Object -Last 1
  if ("$last" -notmatch 'not responding') { return }
  Add-Type -AssemblyName System.Windows.Forms
  $pt = [Windows.Forms.Cursor]::Position
  $tops = ([W]::Above() -split "`n" | Where-Object { $_ } | Select-Object -First 12) -join ' || '
  # Which of Explorer's windows answer a message within a second (0: none came back).
  $answers = @(foreach ($c in 'Progman', 'Shell_TrayWnd', 'Shell_SecondaryTrayWnd') { foreach ($h in @([W]::Tops($c))) { $res = [IntPtr]::Zero; "$c $([int64][G]::SendMessageTimeoutW($h, 0, [IntPtr]::Zero, [IntPtr]::Zero, 2, 1000, [ref]$res))" } }) -join ', '
  Log "HELD after $($what): the pointer at $($pt.X),$($pt.Y) over $([W]::RootClassAt($pt.X, $pt.Y)); in front: $(Fg); Explorer's windows answer: $answers; top windows: $tops"
  ShotAll "la-held-$(@(Get-ChildItem "$PfShots\la-held-*.png" -ErrorAction SilentlyContinue).Count + 1)"
}
function OnB($w, $at) { return [bool]($w -and $w.pt -and $w.mon -eq $MB.label -and $w.desktop -and (-not $at -or ([math]::Abs($w.pt[0] - $at[0]) -le 100 -and [math]::Abs($w.pt[1] - $at[1]) -le 110))) }
function BoxUp([int]$ms = 3000) {
  $sw = [Diagnostics.Stopwatch]::StartNew()
  while ($sw.ElapsedMilliseconds -lt $ms) { if (@([W]::Tops('PecoFence.Rename')).Count) { return [int]$sw.ElapsedMilliseconds }; Start-Sleep -Milliseconds 50 }
  return -1
}
# Clicks the item of an open menu of Windows by its name (Windows 11's menu, or the classic one).
function WinMenuClick($name) {
  $cond = New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::NameProperty, $name)
  # Windows 10's classic desktop menu (#32768) hands its rows to UI Automation only after the
  # top-level windows were listed once (build 19045: 'New' was not found in 5 s without this).
  try { $null = [Windows.Automation.AutomationElement]::RootElement.FindAll([Windows.Automation.TreeScope]::Children, [Windows.Automation.Condition]::TrueCondition) } catch { }
  for ($i = 0; $i -lt 12; $i++) {
    foreach ($h in @([W]::Tops('Microsoft.UI.Content.PopupWindowSiteBridge')) + @([W]::Tops('XamlExplorerHostIslandWindow_WASDK')) + @([W]::Tops('#32768'))) {
      try { $e = [Windows.Automation.AutomationElement]::FromHandle($h).FindFirst([Windows.Automation.TreeScope]::Descendants, $cond) } catch { $e = $null }
      if ($e) { $r = $e.Current.BoundingRectangle; if ($r.Width -gt 0) { [Mon2]::Click([int]($r.X + $r.Width / 2), [int]($r.Y + $r.Height / 2), $false); return $true } }
    }
    Start-Sleep -Milliseconds 300
  }
  Log "menu item '$name' not found"
  return $false
}
function Copied() { return ((@([Windows.Forms.Clipboard]::GetFileDropList()) | ForEach-Object { [IO.Path]::GetFileName($_) } | Sort-Object) -join ',') }

if (Get-Variable Place -ErrorAction SilentlyContinue) {
  Add-Type @'
using System; using System.Runtime.InteropServices;
public static class LaPlace {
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
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool EnumDisplaySettingsW(string dev, int mode, ref DEVMODE dm);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int ChangeDisplaySettingsExW(string dev, ref DEVMODE dm, IntPtr hwnd, uint flags, IntPtr param);
  // The display's place in the desktop, as a change for the session; the result of ChangeDisplaySettingsEx.
  public static int Place(string gdi, int x, int y) {
    var dm = new DEVMODE(); dm.dmSize = (short)Marshal.SizeOf(typeof(DEVMODE));
    if (!EnumDisplaySettingsW(gdi, -1, ref dm)) return -99;
    dm.dmPositionX = x; dm.dmPositionY = y; dm.dmFields = 0x20;
    return ChangeDisplaySettingsExW(gdi, ref dm, IntPtr.Zero, 0, IntPtr.Zero);
  }
}
'@
  Add-Type -AssemblyName System.Windows.Forms
  $second = @([Windows.Forms.Screen]::AllScreens | Where-Object { -not $_.Primary })[0]
  $first = @([Windows.Forms.Screen]::AllScreens | Where-Object { $_.Primary })[0]
  $px, $py = switch ("$Place") { 'left' { @((-$second.Bounds.Width), 0) } 'above' { @(0, (-$second.Bounds.Height)) } default { @($first.Bounds.Width, 0) } }
  Log "the second monitor $($second.DeviceName) placed $Place of the first at $px,$($py): $([LaPlace]::Place($second.DeviceName, $px, $py))"
  Start-Sleep -Seconds 4
}

Case 'two monitors, 「桌面」 arranged like the desktop on the first'
PfStart
Start-Sleep -Seconds 4
[void](ClearFences)
$script:Mons = @(PfJson monitor list)
$MA = @($script:Mons | Where-Object { $_.primary })[0]; $MB = @($script:Mons | Where-Object { -not $_.primary })[0]
Check 'setup: two monitors' ($MA -and $MB -and $script:Mons.Count -eq 2) (($script:Mons | ForEach-Object { "$($_.label) $(Fmt $_.rect) work $(Fmt $_.workArea) dpi $($_.dpi) primary $($_.primary)" }) -join '; ')
$inbox = @(PfJson fence list) | Where-Object { $_.kind -eq 'inbox' } | Select-Object -First 1
$fi = FenceGet $inbox.id
Check 'setup: 「桌面」 is arranged like the desktop with 自由摆放, on the first monitor' ($fi.desktopLayout -and $fi.freePlacement -and (Inside $MA.rect ($fi.windowRect.x + 10) ($fi.windowRect.y + 10))) "desktopLayout $($fi.desktopLayout) freePlacement $($fi.freePlacement) window $(Fmt $fi.windowRect)"
ShotAll 'la-start'

if ($Part -match 'T' -and $MB) {
  Case 'T the area''s title in a Chinese interface'
  Pf settings set language zh-CN | Out-Null; Start-Sleep -Seconds 1
  $w1 = Loosen 'la title.la1' (Bare $MB.workArea 300 -250)
  $a = @(Areas)
  Note 'T' "areas: $(($a | ForEach-Object title) -join ', '); the icon: $(Fmtw $w1)"
  Check 'T: the area is named 「桌面 2」' ($a.Count -eq 1 -and $a[0].title -eq '桌面 2' -and (OnB $w1 $null)) "areas: $(($a | ForEach-Object title) -join ', '); $(Fmtw $w1)"
  # Gone again, so the next one is made in English.
  foreach ($f in $a) { Pf fence delete $f.id | Out-Null }
  Remove-Item -LiteralPath (Join-Path $PfDesk 'la title.la1') -Force -ErrorAction SilentlyContinue
  Pf settings set language en | Out-Null; Start-Sleep -Seconds 2
}

if ($Part -match 'D' -and $MB) {
  Case 'D a loose icon of 「桌面」 let go on the second monitor''s empty desktop'
  $n = 'la loose.la1'
  Set-Content -LiteralPath (Join-Path $PfDesk $n) 'x'
  $w0 = WaitWhere $n
  $to = Bare $MB.workArea
  Log "D from $(Fmtw $w0) to $($to -join ',')"
  if ($w0 -and $w0.pt -and $to) { LaDrag $w0.pt[0] $w0.pt[1] $to[0] $to[1] }
  $w1 = WaitWhere $n
  ShotAll 'la-d-after'
  Note 'D' "let go at $($to -join ','); now $(Fmtw $w1)"
  Check 'D: the icon stands on the second monitor, where it was let go' ($w1 -and $w1.pt -and $w1.mon -eq $MB.label -and [math]::Abs($w1.pt[0] - $to[0]) -le 100 -and [math]::Abs($w1.pt[1] - $to[1]) -le 110) "let go at $($to -join ','); $(Fmtw $w1)"
}

if ($Part -match 'F' -and $MB) {
  Case 'F an icon of a fence on the second monitor let go on the empty desktop beside the fence'
  $n = 'la fenced.la1'
  Set-Content -LiteralPath (Join-Path $PfDesk $n) 'x'
  [void](WaitWhere $n)
  Pf fence create --title SrcB --rect "$($MB.workArea.x + 80),$($MB.workArea.y + 80),340,240" | Out-Null
  Start-Sleep -Seconds 1
  Pf item move (Join-Path $PfDesk $n) --to SrcB | Out-Null
  Start-Sleep -Seconds 2
  $src = FenceGet SrcB
  $p = ItemPt SrcB 'la fenced.la1'
  if (-not $p) { $p = ItemPt SrcB 'la fenced' }
  $to = Bare $MB.workArea 200 150
  Log "F fence $(Fmt $src.windowRect) icon at $($p -join ',') to $($to -join ',')"
  if ($p -and $to) { LaDrag $p[0] $p[1] $to[0] $to[1] }
  $w1 = WaitWhere $n
  ShotAll 'la-f-after'
  Note 'F' "let go at $($to -join ','); now $(Fmtw $w1)"
  Check 'F: the icon left the fence and stands on the second monitor, where it was let go' ($w1 -and $w1.fence -ne 'SrcB' -and $w1.mon -eq $MB.label -and [math]::Abs($w1.pt[0] - $to[0]) -le 100 -and [math]::Abs($w1.pt[1] - $to[1]) -le 110) "let go at $($to -join ','); $(Fmtw $w1)"
  Pf fence delete SrcB | Out-Null
  Start-Sleep -Seconds 1
}

if ($Part -match 'N' -and $MB) {
  Case 'N a new file after a right-click on the second monitor''s empty desktop (no fence there)'
  $at = Bare $MB.workArea -250 -150
  if ($at) {
    [Mon2]::Click($at[0], $at[1], $true); Start-Sleep -Milliseconds 900
    ShotAll 'la-n-menu'
    CloseDeskMenu
    # The menu's 新建 writes the file at once; the steps write it themselves. A type no rule takes.
    $n = 'la new.la1'
    Set-Content -LiteralPath (Join-Path $PfDesk $n) 'x'
    $w1 = WaitWhere $n
    ShotAll 'la-n-after'
    Note 'N' "right-click at $($at -join ','); now $(Fmtw $w1)"
    Check 'N: the new file stands on the second monitor, at the click' ($w1 -and $w1.pt -and $w1.mon -eq $MB.label -and [math]::Abs($w1.pt[0] - $at[0]) -le 100 -and [math]::Abs($w1.pt[1] - $at[1]) -le 110) "right-click at $($at -join ','); $(Fmtw $w1)"
  } else { Check 'N: bare desktop found on the second monitor' $false "work $(Fmt $MB.workArea)" }
  if ($at) {
    Case 'N the desktop menu''s New > Text Document (or Folder) on the second monitor: there, with its name box'
    $at2 = Bare $MB.workArea 250 -200
    $before = @(Get-ChildItem -LiteralPath $PfDesk -Force | ForEach-Object Name)
    [Mon2]::Click($at2[0], $at2[1], $true); Start-Sleep -Milliseconds 1300
    # A text document, or a folder where 新建 offers no text document (Windows 11 without
    # Notepad, as the Hyper-V runner leaves a guest); --var NewKind=Folder asks for the folder.
    $kinds = if (Get-Variable NewKind -ErrorAction SilentlyContinue) { @("$NewKind") } else { @('Text Document', 'Folder') }
    $made = (WinMenuClick 'New'); Start-Sleep -Milliseconds 900
    $kind = ''
    foreach ($k in $kinds) { if ($made -and -not $kind -and (WinMenuClick $k)) { $kind = $k } }
    $made = $made -and $kind
    $box = BoxUp 4000
    if (-not $made) { CloseDeskMenu }
    Start-Sleep -Milliseconds 600
    ShotAll 'la-n-named'
    [G]::Type('la named'); Start-Sleep -Milliseconds 300; [G]::Press(0x0D); Start-Sleep -Milliseconds 1500
    $new = @(Get-ChildItem -LiteralPath $PfDesk -Force | ForEach-Object Name | Where-Object { $before -notcontains $_ })
    $w2 = WaitWhere $(if ($kind -eq 'Folder') { 'la named' } else { 'la named.txt' })
    Note 'N menu' "right-click at $($at2 -join ','); New > $kind taken $([bool]$made); name box $(if ($box -ge 0) { "up after $box ms" } else { 'none' }); new: $($new -join ', '); $(Fmtw $w2)"
    Check 'N: what New makes on the second monitor (a text document, or a folder) stands at the click, its name box opened and the typed name is kept' ($made -and $box -ge 0 -and (OnB $w2 $at2)) "name box $box ms; new: $($new -join ', '); right-click at $($at2 -join ','); $(Fmtw $w2)"

    Case 'N the desktop menu''s Paste on the second monitor: there'
    $srcDir = "$PfRun\la-src"; New-Item -ItemType Directory -Force $srcDir | Out-Null
    Set-Content -LiteralPath "$srcDir\la pasted.la1" 'x'
    $list = New-Object Collections.Specialized.StringCollection; [void]$list.Add("$srcDir\la pasted.la1")
    [Windows.Forms.Clipboard]::SetFileDropList($list)
    $at3 = Bare $MB.workArea -350 250
    [Mon2]::Click($at3[0], $at3[1], $true); Start-Sleep -Milliseconds 1300
    $pasted = WinMenuClick 'Paste'
    if (-not $pasted) { CloseDeskMenu }
    $w3 = WaitWhere 'la pasted.la1'
    [Windows.Forms.Clipboard]::Clear()
    Note 'N paste' "right-click at $($at3 -join ','); menu taken $pasted; $(Fmtw $w3)"
    Check 'N: Paste on the second monitor puts the file at the click' ($pasted -and (OnB $w3 $at3)) "right-click at $($at3 -join ','); $(Fmtw $w3)"
  }
}

if ($Part -match 'H' -and $MB) {
  Case 'H an icon of the area moved by hand to another cell'
  $w0 = Loosen 'la hand.la1' (Bare $MB.workArea -500 -300)
  $s = $MB.dpi / 96.0
  $to = if ($w0 -and $w0.pt) { @(($w0.pt[0] + [int](240 * $s)), ($w0.pt[1] + [int](192 * $s))) }
  if ($to) { LaDrag $w0.pt[0] $w0.pt[1] $to[0] $to[1] }
  $w1 = WaitWhere 'la hand.la1'
  $c0 = @("$($w0.cell)" -split ',' | ForEach-Object { [int]$_ })
  Note 'H' "from $(Fmtw $w0) to $($to -join ','); now $(Fmtw $w1)"
  Check 'H: the icon stands three cells to the right and two down, in the same area' ((OnB $w1 $to) -and $w1.fence -eq $w0.fence -and $w1.cell -eq "$($c0[0] + 3),$($c0[1] + 2)") "was $(Fmtw $w0); now $(Fmtw $w1)"
}

if ($Part -match 'M' -and $MB) {
  Case 'M a rectangle drawn on the second monitor selects the area''s icons'
  $a = Loosen 'la sel a.la1' (Bare $MB.workArea 500 300)
  $b = if ($a -and $a.pt) { Loosen 'la sel b.la1' @(($a.pt[0] + [int](80 * $MB.dpi / 96.0)), $a.pt[1]) }
  ParkMouse
  $x0 = $a.pt[0] - 70; $y0 = $a.pt[1] - 75; $x1 = $b.pt[0] + 70; $y1 = $b.pt[1] + 90
  Log "M icons $(Fmtw $a) | $(Fmtw $b); rectangle $x0,$y0 to $x1,$y1; at its start: $([W]::RootClassAt($x0, $y0))"
  [Windows.Forms.Clipboard]::Clear()
  LaDrag $x0 $y0 $x1 $y1
  ShotAll 'la-m-selected'
  Chord 0x11 0x43; Start-Sleep -Milliseconds 600
  $got = Copied
  [Windows.Forms.Clipboard]::Clear()
  Note 'M' "Ctrl+C after the rectangle copied: $got"
  Check 'M: both icons are selected and Ctrl+C copies them' ($got -eq 'la sel a.la1,la sel b.la1') "copied: $got"
  [Mon2]::Click($x0, $y0, $false); Start-Sleep -Milliseconds 400
}

if ($Part -match '2' -and $MB) {
  Case '2 a rectangle drawn over icons of both monitors'
  # One icon on each side of the edge the monitors share, low on the screens: the first
  # columns of 「桌面」 hold other icons higher up, and the rectangle is for these two only.
  $ra = $MA.rect; $rb = $MB.rect; $wkA = $MA.workArea; $wkB = $MB.workArea
  $low = [math]::Min($wkA.y + $wkA.h, $wkB.y + $wkB.h) - 230
  if ($rb.x -ge $ra.x + $ra.w) { $pa = @(($ra.x + $ra.w - 170), $low); $pb = @(($rb.x + 170), $low) }
  elseif ($rb.x + $rb.w -le $ra.x) { $pa = @(($ra.x + 170), $low); $pb = @(($rb.x + $rb.w - 170), $low) }
  else { $pa = @(($ra.x + 900), ($ra.y + 170)); $pb = @(($rb.x + 900), ($wkB.y + $wkB.h - 220)) }
  Set-Content -LiteralPath (Join-Path $PfDesk 'la two a.la1') 'x'
  $t0 = WaitWhere 'la two a.la1'
  LaDrag $t0.pt[0] $t0.pt[1] $pa[0] $pa[1]
  $ta = WaitWhere 'la two a.la1'
  $tb = Loosen 'la two b.la1' $pb
  ParkMouse
  $x0 = [math]::Min($ta.pt[0], $tb.pt[0]) - 80; $y0 = [math]::Min($ta.pt[1], $tb.pt[1]) - 90
  $x1 = [math]::Max($ta.pt[0], $tb.pt[0]) + 80; $y1 = [math]::Max($ta.pt[1], $tb.pt[1]) + 110
  Log "2 icons $(Fmtw $ta) | $(Fmtw $tb); rectangle $x0,$y0 to $x1,$y1; at its start: $([W]::RootClassAt($x0, $y0))"
  [Windows.Forms.Clipboard]::Clear()
  LaDrag $x0 $y0 $x1 $y1
  ShotAll 'la-2-selected'
  Chord 0x11 0x43; Start-Sleep -Milliseconds 700
  $got = Copied
  [Windows.Forms.Clipboard]::Clear()
  Check '2: the icons of both monitors are selected and Ctrl+C copies them all' ($ta.kind -eq 'inbox' -and $ta.mon -eq $MA.label -and (OnB $tb $null) -and $got -eq 'la two a.la1,la two b.la1') "copied: $got; $(Fmtw $ta) | $(Fmtw $tb)"
  [G]::Press(0x2E)
  $gone = $false
  for ($i = 0; $i -lt 24 -and -not $gone; $i++) { Start-Sleep -Milliseconds 250; $gone = -not (Test-Path (Join-Path $PfDesk 'la two a.la1')) -and -not (Test-Path (Join-Path $PfDesk 'la two b.la1')) }
  $left = @('la two a.la1', 'la two b.la1' | Where-Object { Test-Path (Join-Path $PfDesk $_) }) -join ', '
  Check '2: Delete deletes them all' $gone "still on the desktop: $left; in front: $(Fg)"
  Start-Sleep -Milliseconds 800
  Chord 0x11 0x5A
  $back = $false
  for ($i = 0; $i -lt 32 -and -not $back; $i++) { Start-Sleep -Milliseconds 250; $back = (Test-Path (Join-Path $PfDesk 'la two a.la1')) -and (Test-Path (Join-Path $PfDesk 'la two b.la1')) }
  Start-Sleep -Seconds 2
  $ua = WaitWhere 'la two a.la1' 3; $ub = WaitWhere 'la two b.la1' 3
  ShotAll 'la-2-undone'
  Note '2' "copied: $got; deleted: $gone; after Ctrl+Z back on the desktop: $back; $(Fmtw $ua) | $(Fmtw $ub)"
  Check '2: Ctrl+Z brings them back, each to its monitor and cell' ($back -and $ua -and $ua.kind -eq 'inbox' -and $ua.cell -eq $ta.cell -and (OnB $ub $null) -and $ub.cell -eq $tb.cell) "back: $back; was $(Fmtw $ta) | $(Fmtw $tb); now $(Fmtw $ua) | $(Fmtw $ub)"
  [Mon2]::Click($x0, $y0, $false); Start-Sleep -Milliseconds 400
}

if ($Part -match 'B' -and $MB) {
  Case 'B an icon of the area dragged back to the first monitor''s empty desktop'
  $w0 = Loosen 'la back.la1' (Bare $MB.workArea -100 380)
  $to = Bare $MA.workArea 300 100
  if ($w0 -and $w0.pt -and $to) { LaDrag $w0.pt[0] $w0.pt[1] $to[0] $to[1] }
  $w1 = WaitWhere 'la back.la1'
  Note 'B' "from $(Fmtw $w0), let go at $($to -join ','); now $(Fmtw $w1)"
  Check 'B: the icon is in 「桌面」 on the first monitor, where it was let go' ((OnB $w0 $null) -and $w1 -and $w1.kind -eq 'inbox' -and $w1.mon -eq $MA.label -and [math]::Abs($w1.pt[0] - $to[0]) -le 110 -and [math]::Abs($w1.pt[1] - $to[1]) -le 130) "was $(Fmtw $w0); let go at $($to -join ','); now $(Fmtw $w1)"
}

if ($Part -match 'I' -and $MB) {
  Case 'I an icon of the area dragged into a fence on the second monitor'
  $w0 = Loosen 'la into.la1' (Bare $MB.workArea 100 -350)
  Pf fence create --title IntoB --rect "$($MB.workArea.x + $MB.workArea.w - 420),$($MB.workArea.y + 60),340,240" | Out-Null
  Start-Sleep -Seconds 2
  $r = (FenceGet IntoB).windowRect
  $w0 = WaitWhere 'la into.la1'
  if ($w0 -and $w0.pt -and $r) { LaDrag $w0.pt[0] $w0.pt[1] ($r.x + [int]($r.w / 2)) ($r.y + [int]($r.h / 2) + 20) }
  $w1 = WaitWhere 'la into.la1'
  Note 'I' "from $(Fmtw $w0) into IntoB $(Fmt $r); now $(Fmtw $w1)"
  Check 'I: the icon is in the fence' ($w1 -and $w1.fence -eq 'IntoB') "was $(Fmtw $w0); now $(Fmtw $w1)"
  Pf fence delete IntoB | Out-Null; Start-Sleep -Seconds 1
}

if ($Part -match 'Z' -and $MB) {
  Case 'Z Ctrl+Z after an icon was let go on the second monitor'
  $w0 = Loosen 'la undo.la1' (Bare $MB.workArea -450 100)
  Chord 0x11 0x5A; Start-Sleep -Milliseconds 1500
  $w1 = WaitWhere 'la undo.la1'
  Note 'Z' "let go: $(Fmtw $w0); after Ctrl+Z: $(Fmtw $w1)"
  Check 'Z: Ctrl+Z takes the icon back to 「桌面」 on the first monitor' ((OnB $w0 $null) -and $w1 -and $w1.kind -eq 'inbox' -and $w1.mon -eq $MA.label) "let go: $(Fmtw $w0); after Ctrl+Z: $(Fmtw $w1)"
}

if ($Part -match 'E' -and $MB) {
  Case 'E the area emptied, and used again'
  $w0 = Loosen 'la last.la1' (Bare $MB.workArea 350 380)
  $a0 = @(Areas)
  foreach ($it in @(PfJson item list --fence $a0[0].id)) { if ($it.path) { Pf item move $it.path --to $fi.id | Out-Null } }
  Start-Sleep -Seconds 2
  $a1 = @(Areas)
  ShotAll 'la-e-empty'
  Note 'E' "before: $($a0.Count) area(s), window $(Fmt $a0[0].windowRect); emptied: $($a1.Count) area(s) '$($a1[0].title)', window $(Fmt $a1[0].windowRect), $(FenceShown $a1[0])"
  Check 'E: the emptied area has no window and is still a fence' ($a0.Count -eq 1 -and $a1.Count -eq 1 -and $a1[0].id -eq $a0[0].id -and -not $a1[0].windowRect) "areas $($a1.Count); window $(Fmt $a1[0].windowRect)"
  $w1 = Loosen 'la again.la1' (Bare $MB.workArea 0 0)
  $a2 = @(Areas)
  Note 'E again' "$(Fmtw $w1); areas: $(($a2 | ForEach-Object title) -join ', ')"
  Check 'E: the next icon let go there stands there, in the same area' ((OnB $w1 $null) -and $a2.Count -eq 1 -and $a2[0].id -eq $a0[0].id) "$(Fmtw $w1); areas: $(($a2 | ForEach-Object { "$($_.title) $($_.id)" }) -join ', ')"
  foreach ($n in 'la sel a.la1', 'la hand.la1') { $w = WaitWhere $n 2; if ($w -and $w.kind -eq 'inbox') { [void](Loosen $n (Bare $MB.workArea $(if ($n -like '*sel*') { 300 } else { -300 }) 200)) } }
}

if ($Part -match 'G' -and $MB) {
  Case 'G two icons of 「桌面」 dragged to the second monitor at once'
  foreach ($n in 'la grp a.la1', 'la grp b.la1') { Set-Content -LiteralPath (Join-Path $PfDesk $n) 'x' }
  $ga = WaitWhere 'la grp a.la1'; $gb = WaitWhere 'la grp b.la1'
  [Mon2]::Click($ga.pt[0], $ga.pt[1], $false); Start-Sleep -Milliseconds 300
  [G]::KeyDown(0x11); [Mon2]::Click($gb.pt[0], $gb.pt[1], $false); [G]::KeyUp(0x11); Start-Sleep -Milliseconds 300
  $to = Bare $MB.workArea -200 -380
  LaDrag $ga.pt[0] $ga.pt[1] $to[0] $to[1]
  $ga1 = WaitWhere 'la grp a.la1'; $gb1 = WaitWhere 'la grp b.la1'
  Note 'G' "let go at $($to -join ','); now $(Fmtw $ga1) | $(Fmtw $gb1)"
  Check 'G: both icons stand on the second monitor, in two cells' ((OnB $ga1 $to) -and (OnB $gb1 $null) -and $ga1.cell -ne $gb1.cell) "let go at $($to -join ','); $(Fmtw $ga1) | $(Fmtw $gb1)"
}

if ($Part -match 'A' -and $MB) {
  Case 'A a file of a folder fence dragged to the second monitor''s empty desktop'
  $dir = "$PfRun\la-dir"; New-Item -ItemType Directory -Force $dir | Out-Null
  Set-Content -LiteralPath "$dir\la folder.la1" 'x'
  Pf fence create --portal $dir --rect "$($MB.workArea.x + $MB.workArea.w - 420),$($MB.workArea.y + $MB.workArea.h - 320),340,240" | Out-Null
  Start-Sleep -Seconds 2
  $p = ItemPt 'la-dir' 'la folder.la1'
  if (-not $p) { $p = ItemPt 'la-dir' 'la folder' }
  $to = Bare $MB.workArea 450 -350
  if ($p -and $to) { LaDrag $p[0] $p[1] $to[0] $to[1] }
  $w1 = WaitWhere 'la folder.la1'
  Note 'A' "from the folder fence at $($p -join ','), let go at $($to -join ','); on the desktop: $(Test-Path (Join-Path $PfDesk 'la folder.la1')); now $(Fmtw $w1)"
  Check 'A: the file is on the desktop and its icon stands on the second monitor, where it was let go' ((Test-Path (Join-Path $PfDesk 'la folder.la1')) -and (OnB $w1 $to)) "let go at $($to -join ','); $(Fmtw $w1)"
  Pf fence delete 'la-dir' | Out-Null; Start-Sleep -Seconds 1
}

if ($Part -match '3' -and $MB) {
  Case '3 a file dragged from a File Explorer window to the second monitor''s empty desktop'
  Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
  $ext = "$PfRun\la-ext"; New-Item -ItemType Directory -Force $ext | Out-Null
  Set-Content -LiteralPath "$ext\la ext.la1" 'x'
  CloseWindows
  Start-Process explorer.exe $ext
  $win = [IntPtr]::Zero
  for ($i = 0; $i -lt 40 -and $win -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 250; foreach ($w in @((New-Object -ComObject Shell.Application).Windows())) { $p = try { $w.Document.Folder.Self.Path } catch { '' }; if ($p -eq $ext) { $win = [IntPtr]$w.HWND } } }
  Start-Sleep -Milliseconds 1500
  $el = $null
  if ($win -ne [IntPtr]::Zero) { foreach ($nm in 'la ext.la1', 'la ext') { if (-not $el) { $el = UiaFind $win $nm } } }
  $r = if ($el) { $el.Current.BoundingRectangle } else { $null }
  $from = if ($r -and $r.Width -gt 0) { @([int]($r.X + [math]::Min(20, $r.Width / 2)), [int]($r.Y + $r.Height / 2)) } else { $null }
  $to = Bare $MB.workArea -100 -250
  Log "3 the Explorer window $win, the file at $($from -join ','), to $($to -join ',')"
  if ($from -and $to) { LaDrag $from[0] $from[1] $to[0] $to[1]; Held "the drag from File Explorer to $($to -join ',')" }
  $w1 = WaitWhere 'la ext.la1'
  ShotAll 'la-3-from-explorer'
  Note '3' "from File Explorer at $($from -join ','), let go at $($to -join ','); on the desktop: $(Test-Path (Join-Path $PfDesk 'la ext.la1')); now $(Fmtw $w1)"
  Check '3: the file is on the desktop and its icon stands on the second monitor, where it was let go' ((Test-Path (Join-Path $PfDesk 'la ext.la1')) -and (OnB $w1 $to)) "let go at $($to -join ','); $(Fmtw $w1)"
  CloseWindows
}

# From here on the area holds a few icons; each part says where they are before and after.
function AreaState() {
  $a = @(Areas) | Select-Object -First 1
  if (-not $a) { return 'no area' }
  $cells = @($a.desktopCells.PSObject.Properties | Sort-Object Name | ForEach-Object { "$($_.Name.Substring(0, 4))=$($_.Value -join ',')" }) -join ' '
  return "$(if (Loose $a) { 'loose' } else { 'a fence' }) on $((MonAt ($a.windowRect.x + 10) ($a.windowRect.y + 10)).label) $(Fmt $a.windowRect), $(FenceShown $a); cells $cells"
}
function AreaCells() { $a = @(Areas) | Select-Object -First 1; if (-not $a -or -not $a.desktopCells) { return '' }; return (@($a.desktopCells.PSObject.Properties | Sort-Object Name | ForEach-Object { "$($_.Name)=$($_.Value -join ',')" }) -join ' ') }

if ($Part -match 'X' -and $MB) {
  Case 'X 像桌面一样排列 off and on'
  $s0 = AreaState; $c0 = AreaCells
  Pf fence set $fi.id desktopLayout false | Out-Null; Start-Sleep -Seconds 2
  $a = @(Areas) | Select-Object -First 1; $i = FenceGet $fi.id
  ShotAll 'la-x-off'
  $s1 = AreaState
  Check 'X: with 像桌面一样排列 off the area is a fence on the second monitor' ($a -and -not (Loose $a) -and (Inside $MB.rect ($a.windowRect.x + 20) ($a.windowRect.y + 20)) -and -not $i.desktopLayout) "before: $s0; off: $s1; 「桌面」 $(Fmt $i.windowRect)"
  Pf fence set $fi.id desktopLayout true | Out-Null; Start-Sleep -Seconds 3
  $s2 = AreaState; $c2 = AreaCells
  Note 'X' "before: $s0 | off: $s1 | on again: $s2"
  Check 'X: on again, the area is loose on the second monitor with its icons in their cells' ((Loose (@(Areas)[0])) -and $c2 -eq $c0 -and $c0) "before: $s0; on again: $s2"
}

if ($Part -match 'Q' -and $MB) {
  Case 'Q a double-click on the second monitor''s empty desktop'
  Pf settings set quickHide.enabled true | Out-Null
  $p = Bare $MB.workArea 150 -100
  $i0 = FenceShown (FenceGet $fi.id); $a0 = FenceShown (@(Areas)[0])
  [Mon2]::Click($p[0], $p[1], $false); Start-Sleep -Milliseconds 90; [Mon2]::Click($p[0], $p[1], $false); Start-Sleep -Milliseconds 1500
  $i1 = FenceShown (FenceGet $fi.id); $a1 = FenceShown (@(Areas)[0])
  ShotAll 'la-q-hidden'
  [Mon2]::Click($p[0], $p[1], $false); Start-Sleep -Milliseconds 90; [Mon2]::Click($p[0], $p[1], $false); Start-Sleep -Milliseconds 1500
  $i2 = FenceShown (FenceGet $fi.id); $a2 = FenceShown (@(Areas)[0])
  Note 'Q' "「桌面」 / the area: before $i0 / $a0; after a double-click $i1 / $a1; after the next $i2 / $a2"
  Check 'Q: the double-click hides the loose icons of both monitors, the next one shows them' ($i0 -eq 'shown' -and $a0 -eq 'shown' -and $i1 -eq 'hidden' -and $a1 -eq 'hidden' -and $i2 -eq 'shown' -and $a2 -eq 'shown') "「桌面」 / the area: before $i0 / $a0; after a double-click $i1 / $a1; after the next $i2 / $a2"
}

if ($Part -match 'W' -and $MB) {
  Case 'W Win+D'
  $i0 = FenceShown (FenceGet $fi.id); $a0 = FenceShown (@(Areas)[0])
  Chord 0x5B 0x44; Start-Sleep -Seconds 2
  $i1 = FenceShown (FenceGet $fi.id); $a1 = FenceShown (@(Areas)[0])
  ShotAll 'la-w-shown-desktop'
  Chord 0x5B 0x44; Start-Sleep -Seconds 2
  $i2 = FenceShown (FenceGet $fi.id); $a2 = FenceShown (@(Areas)[0])
  Note 'W' "「桌面」 / the area: before $i0 / $a0; after Win+D $i1 / $a1; after the next $i2 / $a2"
  Check 'W: at Win+D and back the area is treated as 「桌面」 is' ($i1 -eq $a1 -and $i2 -eq 'shown' -and $a2 -eq 'shown') "「桌面」 / the area: before $i0 / $a0; after Win+D $i1 / $a1; after the next $i2 / $a2"
}

if ($Part -match 'R' -and $MB) {
  Case 'R PecoFence started again'
  $s0 = AreaState; $c0 = AreaCells
  PfQuit; PfStart; Start-Sleep -Seconds 4
  $s1 = AreaState; $c1 = AreaCells
  Note 'R' "before: $s0 | after the start: $s1"
  Check 'R: after a start the area is loose on the second monitor with its icons in their cells' ((Loose (@(Areas)[0])) -and $c1 -eq $c0 -and $c0) "before: $s0; after: $s1"
}

Add-Type -AssemblyName System.Windows.Forms
$scrB = @([Windows.Forms.Screen]::AllScreens | Where-Object { -not $_.Primary })[0]
$scrA = @([Windows.Forms.Screen]::AllScreens | Where-Object { $_.Primary })[0]
function LogLines() { return @(Get-Content (PfLogPath) -Encoding UTF8 -ErrorAction SilentlyContinue).Count }
# PecoFence's line on a display change, written after line $since; then the fences settle.
function WaitDisplay([int]$since, [string]$what = 'display changed') {
  for ($i = 0; $i -lt 60; $i++) {
    if (@(Get-Content (PfLogPath) -Encoding UTF8 -ErrorAction SilentlyContinue | Select-Object -Skip $since | Where-Object { $_ -match $what }).Count) { Start-Sleep -Seconds 4; return $true }
    Start-Sleep -Milliseconds 250
  }
  Start-Sleep -Seconds 2
  return $false
}
function IconsOn($mon) {
  $a = @(Areas) | Select-Object -First 1; if (-not $a) { return 'no area' }
  $out = @(); foreach ($it in @(PfJson item list --fence $a.id)) { $w = LaWhere $it.fileName; if (-not $w -or $w.mon -ne $mon.label) { $out += "$($it.fileName): $(Fmtw $w)" } }
  return $(if ($out.Count) { $out -join ' ;; ' } else { '' })
}

if ($Part -match 'K' -and $MB) {
  Case 'K Peek opened and closed'
  $s0 = AreaState
  PeekKey; Start-Sleep -Milliseconds 1500
  ShotAll 'la-k-peek'
  [G]::Press(0x1B); Start-Sleep -Milliseconds 1500
  $s1 = AreaState
  Note 'K' "before: $s0 | after: $s1"
  Check 'K: after a Peek the area is loose and on screen as before' ($s1 -eq $s0 -and (Loose (@(Areas)[0])) -and (FenceShown (@(Areas)[0])) -eq 'shown') "before: $s0; after: $s1"
}

if ($Part -match 'P' -and $MB) {
  Case 'P 自由摆放 off and on'
  $s0 = AreaState; $c0 = AreaCells
  Pf fence set $fi.id freePlacement false | Out-Null; Start-Sleep -Seconds 2
  $a = @(Areas)[0]
  ShotAll 'la-p-off'
  Check 'P: with 自由摆放 off the area follows 「桌面」 and stays loose' ($a -and -not $a.freePlacement -and (Loose $a)) "area freePlacement $($a.freePlacement); $(AreaState)"
  Pf fence set $fi.id freePlacement true | Out-Null; Start-Sleep -Seconds 2
  $s2 = AreaState; $c2 = AreaCells
  Note 'P' "before: $s0 | on again: $s2"
  Check 'P: on again, the icons are in the cells they had' ((@(Areas)[0]).freePlacement -and $c2 -eq $c0 -and $c0) "before: $s0; on again: $s2"
}

if ($Part -match 'O' -and $MB) {
  Case 'O the area sorted by name'
  $a = @(Areas)[0]
  Pf fence set $a.id sort name | Out-Null; Start-Sleep -Seconds 2
  $at = @(@(PfJson item list --fence $a.id) | ForEach-Object { $w = LaWhere $_.fileName; "$($_.fileName)@$($w.cell)" })
  $first = @(@(PfJson item list --fence $a.id) | ForEach-Object { LaWhere $_.fileName } | Where-Object { $_.cell -match '^0,' -and $_.mon -eq $MB.label })
  ShotAll 'la-o-sorted'
  Note 'O' "sorted by name: $($at -join ' ')"
  Check 'O: sorted by name, the icons stand down the first column of the second monitor' ($at.Count -gt 0 -and $first.Count -eq [math]::Min($at.Count, 9)) "$($at -join ' ')"
  Pf fence set $a.id sort manual | Out-Null; Start-Sleep -Seconds 1
}

if ($Part -match 'C' -and $MB) {
  Case 'C a second area on one monitor is a fence; dragged to the other monitor it spreads out'
  Pf fence set $fi.id desktopLayout false | Out-Null; Start-Sleep -Seconds 2
  $a = @(Areas)[0]
  Pf fence move $a.id --x ($MA.workArea.x + 520) --y ($MA.workArea.y + 260) | Out-Null; Start-Sleep -Seconds 1
  Pf fence set $fi.id desktopLayout true | Out-Null; Start-Sleep -Seconds 3
  $a1 = @(Areas)[0]; $i1 = FenceGet $fi.id
  ShotAll 'la-c-second'
  Check 'C: on the monitor of 「桌面」 the area is a fence, 「桌面」 is loose' ($a1 -and $a1.windowRect -and -not (Loose $a1) -and (Inside $MA.rect ($a1.windowRect.x + 20) ($a1.windowRect.y + 20)) -and (Loose $i1)) "the area $(Fmt $a1.windowRect), $(AreaState); 「桌面」 $(Fmt $i1.windowRect)"
  $r = $a1.windowRect
  $sA = $MA.dpi / 96.0
  LaDrag ($r.x + [int]($r.w / 2)) ($r.y + [int](14 * $sA)) ($MB.workArea.x + [int]($MB.workArea.w / 2)) ($MB.workArea.y + 300)
  Start-Sleep -Seconds 2
  $a2 = @(Areas)[0]
  ShotAll 'la-c-spread'
  Note 'C' "as a fence on the first monitor: $(Fmt $r); after the drag to the second: $(AreaState)"
  Check 'C: let go on the second monitor, the area is loose there' ((Loose $a2) -and (Inside $MB.rect ($a2.windowRect.x + 10) ($a2.windowRect.y + 10)) -and (IconsOn $MB) -eq '') "$(AreaState); not on it: $(IconsOn $MB)"
}

if ($Part -match 'Y' -and $MB) {
  Case 'Y Windows'' own desktop icons shown and hidden'
  $s0 = AreaState
  Pf settings set hideRealIcons false | Out-Null; Start-Sleep -Seconds 3
  $i1 = FenceShown (FenceGet $fi.id); $a1 = FenceShown (@(Areas)[0])
  ShotAll 'la-y-windows-icons'
  Pf settings set hideRealIcons true | Out-Null; Start-Sleep -Seconds 3
  $s2 = AreaState
  Note 'Y' "before: $s0 | with Windows' icons: 「桌面」 $i1, the area $a1 | hidden again: $s2"
  Check 'Y: with Windows'' icons shown neither 「桌面」 nor the area has a window; hidden again, the area is loose as before' ($i1 -eq 'no window' -and $a1 -eq 'no window' -and (Loose (@(Areas)[0])) -and (Loose (FenceGet $fi.id))) "with Windows' icons: 「桌面」 $i1, the area $a1; before: $s0; after: $s2"
}

if ($Part -match '1' -and $MB) {
  Case '1 more icons than the second monitor has cells'
  if (-not @(Areas).Count) { [void](Loosen 'la first.la1' (Bare $MB.workArea 0 0)) }
  $a = @(Areas)[0]
  $wb = $MB.workArea; $sB = $MB.dpi / 96.0
  # A fence over most of the second monitor leaves the icons its first column and its bottom row.
  Pf fence create --title Cover --rect "$($wb.x + [int](100 * $sB)),$($wb.y + 10),$($wb.w - [int](110 * $sB)),$($wb.h - [int](130 * $sB))" | Out-Null
  $many = @(1..40 | ForEach-Object { "la o$_.la1" })
  foreach ($n in $many) { Set-Content -LiteralPath (Join-Path $PfDesk $n) 'x' }
  Start-Sleep -Seconds 3
  Pf item move ($many | ForEach-Object { Join-Path $PfDesk $_ }) --to $a.id | Out-Null
  Start-Sleep -Seconds 3
  $in0 = @(PfJson item list --fence $a.id).Count
  # The mark: a capsule 20 px high, 8 px inside the work area's bottom right corner.
  $mx = $wb.x + $wb.w - [int](24 * $sB); $my = $wb.y + $wb.h - [int](18 * $sB)
  ShotAll 'la-1-mark'
  [Mon2]::Click($mx, $my, $false)
  $line = PfWaitLog 'icons without a cell on the desktop put into a new fence' 10
  $box = WaitWin 'PecoFence.Rename' 4
  Start-Sleep -Milliseconds 600
  [G]::Press(0x1B); Start-Sleep -Milliseconds 800
  $moved = -1; $newId = ''
  if ("$line" -match 'moved=(\d+)') { $moved = [int]$Matches[1] }
  if ("$line" -match 'fence=([0-9a-f-]{36})') { $newId = $Matches[1] }
  $new = if ($newId) { FenceGet $newId } else { $null }
  $in1 = @(PfJson item list --fence $a.id).Count
  $inNew = if ($new) { @(PfJson item list --fence $new.id).Count } else { -1 }
  ShotAll 'la-1-fence'
  Note '1' "$in0 icons in the area; a click at $mx,$($my): moved $moved into a new fence $(Fmt $new.windowRect) with $inNew icons, $in1 left in the area; name box $($box -ne [IntPtr]::Zero)"
  Check '1: a click on the +N mark of the second monitor puts the icons without a cell into a new fence on that monitor, and its name box opens' ($moved -gt 0 -and $new -and $new.windowRect -and (Inside $MB.rect ($new.windowRect.x + 20) ($new.windowRect.y + 20)) -and $inNew -eq $moved -and $in1 -eq $in0 - $moved -and $box -ne [IntPtr]::Zero) "$in0 icons in the area; moved $moved; the new fence $(Fmt $new.windowRect) holds $inNew; left in the area $in1; name box $($box -ne [IntPtr]::Zero)"
  if ($new -and $new.windowRect) { [Mon2]::Click($new.windowRect.x + 60, $new.windowRect.y + 14, $false); Start-Sleep -Milliseconds 400 }
  Chord 0x11 0x5A
  $undone = PfWaitLog 'fence for icons without a cell undone' 10
  Start-Sleep -Seconds 2
  $in2 = @(PfJson item list --fence $a.id).Count
  $still = @(@(PfJson fence list) | Where-Object { $_.id -eq $newId }).Count
  Note '1 undo' "after Ctrl+Z: $in2 icons in the area, the new fence is $(if ($still) { 'still there' } else { 'gone' })"
  Check '1: Ctrl+Z takes the fence away and puts its icons back into the area of that monitor' ([bool]$undone -and $in2 -eq $in0 -and $still -eq 0) "icons in the area $in2 of $in0; the new fence: $still"
  Pf fence delete Cover | Out-Null
  foreach ($n in $many) { Remove-Item -LiteralPath (Join-Path $PfDesk $n) -Force -ErrorAction SilentlyContinue }
  Start-Sleep -Seconds 3
}

if ($Part -match 'S' -and $MB -and $scrB) {
  Case 'S the second monitor''s scale changed and changed back'
  $s0 = AreaState; $c0 = AreaCells
  $was = [int]($MB.dpi * 100 / 96); $other = if ($was -eq 100) { 150 } else { 100 }
  $n = LogLines; $r = [Mon2]::Dpi($scrB.DeviceName, $other); $seen = WaitDisplay $n
  $script:Mons = @(PfJson monitor list); $MB2 = @($script:Mons | Where-Object { -not $_.primary })[0]
  $s1 = AreaState; $off = IconsOn $MB2
  ShotAll 'la-s-scaled'
  Check "S: at $other % the area is loose on the second monitor and every icon of it is on that monitor" ($MB2.dpi -eq [int](96 * $other / 100) -and (Loose (@(Areas)[0])) -and $off -eq '') "scale set: $("$r".Trim()); PecoFence saw it: $seen; monitor dpi $($MB2.dpi); $s1; not on it: $off"
  $n = LogLines; [Mon2]::Dpi($scrB.DeviceName, $was) | Out-Null; $seen = WaitDisplay $n
  $script:Mons = @(PfJson monitor list)
  $s2 = AreaState; $c2 = AreaCells
  Note 'S' "at $was %: $s0 | at $other %: $s1 | back at $was %: $s2"
  Check "S: back at $was % the icons are in the cells they had" ((Loose (@(Areas)[0])) -and $c2 -eq $c0 -and $c0) "before: $s0; back: $s2"
}

if ($Part -match 'U' -and $MB -and $scrB) {
  Case 'U the second monitor goes and comes back'
  Add-Type @'
using System; using System.Collections.Generic; using System.Runtime.InteropServices;
public static class LaSets {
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
  public static int Go(string name) { var k = kept[name]; return SetDisplayConfig((uint)k[0], (byte[])k[1], (uint)k[2], (byte[])k[3], 0x80 | 0x20 | 0x400); }
  // Takes a display out of the desktop (size 0 x 0), as a dynamic change.
  public static int Out(string gdi) {
    var dm = new DEVMODE(); dm.dmSize = (short)Marshal.SizeOf(typeof(DEVMODE));
    dm.dmFields = 0x20 | 0x80000 | 0x100000;
    return ChangeDisplaySettingsExW(gdi, ref dm, IntPtr.Zero, 0, IntPtr.Zero);
  }
}
'@
  $s0 = AreaState; $c0 = AreaCells
  $held = @(PfJson item list --fence (@(Areas)[0]).id).Count
  $pa = [int]($MA.dpi * 100 / 96)
  Log "kept 'both': $([LaSets]::Keep('both'))"
  $n = LogLines; $r = [LaSets]::Out($scrB.DeviceName); $seen = WaitDisplay $n
  # The first monitor alone has a scale of its own in Windows' record: the one it has beside the second.
  if ((([Mon2]::Dpi('', 0)).Trim()) -notmatch "\|$pa\s*$") { $n = LogLines; [Mon2]::Dpi($scrA.DeviceName, $pa) | Out-Null; [void](WaitDisplay $n) }
  Log "the second monitor out: $r, PecoFence saw it: $seen; kept 'alone': $([LaSets]::Keep('alone'))"
  foreach ($round in 1, 2) {
    $script:Mons = @(PfJson monitor list)
    $a = @(Areas) | Select-Object -First 1; $i = FenceGet $fi.id
    $in = @(PfJson item list --fence $a.id).Count
    $s1 = AreaState
    ShotAll "la-u-alone-$round"
    Check "U: with the second monitor gone the area is a fence on the first one with its $held icons, and 「桌面」 is loose there (time $round)" ($script:Mons.Count -eq 1 -and $a -and $a.windowRect -and -not (Loose $a) -and $in -eq $held -and (Loose $i) -and (FenceShown $a) -eq 'shown') "monitors $($script:Mons.Count); $s1; icons in it $in; 「桌面」 $(Fmt $i.windowRect)"
    $n = LogLines; $r = [LaSets]::Go('both'); $seen = WaitDisplay $n
    $script:Mons = @(PfJson monitor list)
    $s2 = AreaState; $c2 = AreaCells
    ShotAll "la-u-back-$round"
    Note "U $round" "both: $s0 | alone: $s1 | both again ($r, seen $seen): $s2"
    Check "U: with the monitor back the area is loose on it with its icons in the cells they had (time $round)" ($script:Mons.Count -eq 2 -and (Loose (@(Areas)[0])) -and (MonAt ((@(Areas)[0]).windowRect.x + 10) ((@(Areas)[0]).windowRect.y + 10)).label -eq $MB.label -and $c2 -eq $c0 -and $c0) "monitors $($script:Mons.Count); before: $s0; back: $s2"
    if ($round -eq 1) { $n = LogLines; $r = [LaSets]::Go('alone'); $seen = WaitDisplay $n; Log "the second monitor goes again: $r, seen $seen" }
  }
}

if ($Part -match 'L' -and $MB) {
  Case 'L the area''s fence deleted'
  $a = @(Areas)[0]
  $names = @(@(PfJson item list --fence $a.id) | ForEach-Object fileName)
  Pf fence delete $a.id | Out-Null; Start-Sleep -Seconds 2
  $now = @($names | ForEach-Object { $w = LaWhere $_; "$_ in '$($w.fence)' ($($w.kind))" })
  Note 'L' "deleted '$($a.title)'; $($now -join '; '); areas left: $(@(Areas).Count)"
  Check 'L: the icons of the deleted area are in 「桌面」' ($names.Count -gt 0 -and @($now | Where-Object { $_ -notmatch '\(inbox\)$' }).Count -eq 0 -and @(Areas).Count -eq 0) "$($now -join '; '); areas left: $(@(Areas).Count)"
}

if ($Part -match '4' -and $MB) {
  Case '4 the only icon of an area deleted, and Ctrl+Z'
  foreach ($f in @(Areas)) { foreach ($it in @(PfJson item list --fence $f.id)) { if ($it.path) { Pf item move $it.path --to $fi.id | Out-Null } } }
  Start-Sleep -Seconds 2
  # Let go there, the icon is selected and its area has the keyboard.
  $w0 = Loosen 'la only.la1' (Bare $MB.workArea 120 -120)
  [G]::Press(0x2E)
  $gone = $false
  for ($i = 0; $i -lt 24 -and -not $gone; $i++) { Start-Sleep -Milliseconds 250; $gone = -not (Test-Path (Join-Path $PfDesk 'la only.la1')) }
  Start-Sleep -Seconds 2
  $a1 = @(Areas) | Select-Object -First 1
  $front = Fg
  Chord 0x11 0x5A
  $back = $false
  for ($i = 0; $i -lt 32 -and -not $back; $i++) { Start-Sleep -Milliseconds 250; $back = Test-Path (Join-Path $PfDesk 'la only.la1') }
  Start-Sleep -Seconds 2
  $w1 = WaitWhere 'la only.la1' 3
  Note '4' "let go: $(Fmtw $w0); deleted: $gone, the area's window then: $(Fmt $a1.windowRect), in front: $front; after Ctrl+Z back: $back; $(Fmtw $w1)"
  Check '4: Delete takes the only icon of the area away with the area''s window, and Ctrl+Z brings it back to its cell on the second monitor' ((OnB $w0 $null) -and $gone -and $a1 -and -not $a1.windowRect -and $back -and (OnB $w1 $null) -and $w1.cell -eq $w0.cell) "let go: $(Fmtw $w0); deleted: $gone; window then: $(Fmt $a1.windowRect); in front then: $front; back: $back; $(Fmtw $w1)"
}

if ($Part -match 'V' -and $MB) {
  Case 'V recorded: the desktop menu''s New > Text Document beside a fence on the second monitor'
  . C:\pf\kit\rec.ps1
  Pf fence create --title Files --rect "$($MB.workArea.x + 520),$($MB.workArea.y + 160),340,240" | Out-Null
  Start-Sleep -Seconds 2
  $at = @(($MB.workArea.x + 300), ($MB.workArea.y + 520))
  ParkMouse
  RecStart "v-$Rec" -X $MB.rect.x -Y $MB.rect.y -W 1100 -H 760 -Fps 15
  RecMark 'right-click on the empty desktop of the second monitor'
  Start-Sleep -Milliseconds 600
  [Mon2]::Click($at[0], $at[1], $true); Start-Sleep -Milliseconds 1500
  RecMark 'New > Text Document'
  $made = (WinMenuClick 'New'); Start-Sleep -Milliseconds 1000; $made = $made -and (WinMenuClick 'Text Document')
  $box = BoxUp 4000; Start-Sleep -Milliseconds 1200
  RecMark 'a name is typed, Enter'
  [G]::Type('report'); Start-Sleep -Milliseconds 800; [G]::Press(0x0D); Start-Sleep -Milliseconds 2000
  RecStop
  $w = WaitWhere 'report.txt' 3
  Note "V $Rec" "menu taken $made; name box $box ms; $(Fmtw $w)"
  Pf fence delete Files | Out-Null
}

if ($Part -match 'J' -and $MB) {
  Case 'J recorded: a loose icon dragged to the second monitor'
  . C:\pf\kit\rec.ps1
  Set-Content -LiteralPath (Join-Path $PfDesk 'la photo.la1') 'x'
  $w0 = WaitWhere 'la photo.la1'
  # First to the right part of the first monitor, so both ends of the drag are in the picture.
  $from = @(($MA.rect.x + $MA.rect.w - 260), ($MA.rect.y + 420))
  LaDrag $w0.pt[0] $w0.pt[1] $from[0] $from[1]
  $w1 = WaitWhere 'la photo.la1'
  $to = @(($MB.rect.x + 420), ($MB.rect.y + 440))
  [LaMouse]::Move($w1.pt[0] + 60, $w1.pt[1] + 120); Nap 300
  RecStart "j-$Rec" -X ($MA.rect.x + $MA.rect.w - 620) -Y ($MA.rect.y + 180) -W 1400 -H 520 -Fps 15
  RecMark 'an icon on the first screen'
  Start-Sleep -Milliseconds 900
  RecMark 'dragged to the empty desktop of the second screen'
  [LaMouse]::Move($w1.pt[0], $w1.pt[1]); Nap 300
  [LaMouse]::Button($true); Nap 250
  for ($i = 1; $i -le 50; $i++) { [LaMouse]::Move([int]($w1.pt[0] + ($to[0] - $w1.pt[0]) * $i / 50), [int]($w1.pt[1] + ($to[1] - $w1.pt[1]) * $i / 50)); Nap 28 }
  Nap 600
  RecMark 'let go'
  [LaMouse]::Button($false); Start-Sleep -Milliseconds 2500
  RecStop
  $w2 = WaitWhere 'la photo.la1' 3
  Note "J $Rec" "from $(Fmtw $w1), let go at $($to -join ','); now $(Fmtw $w2)"
}

Case 'cleanup'
CloseDeskMenu
if (PfAlive) { PfQuit }
Get-ChildItem -LiteralPath $PfDesk -Force | Where-Object { $_.Name -like 'la *.la1' -or $_.Name -like 'la named*' -or $_.Name -like 'report*' -or $_.Name -like 'New Text Document*' -or $_.Name -like 'New folder*' } | Remove-Item -Recurse -Force -ErrorAction SilentlyContinue
Remove-Item -Recurse -Force "$PfRun\la-src", "$PfRun\la-dir", "$PfRun\la-ext" -ErrorAction SilentlyContinue
