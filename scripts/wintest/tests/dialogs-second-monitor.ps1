# Dialogs asked from the second monitor, which has another scale than the first (round 2026-12-07:
# the file dialogs, the folder operations and the property sheets are windows of pecofence-shell.exe,
# which PecoFence places by hand). Where each stands, on which monitor, at which DPI and how large:
#   F  the file dialog of a script fence's "Choose script" (the fence on the second monitor, then on the first)
#   P  the folder picker of Add to desktop > Show a folder on the desktop > Choose another folder, asked
#      from a fence's title on each monitor
#   S  Export and Import of Settings > Layout, the Settings window on the second monitor
#   D  an icon of a fence on the second monitor: its menu, the question of Shift+Delete for a file (a
#      window of pecofence.exe) and for a folder (the helper's), the property sheet
#   L  the inbox arranged like the desktop, carried to the second monitor: a loose icon's menu, the
#      question of Shift+Delete, the property sheet
# One row per window in shots\dialogs-mon2.txt. 0.5.5 gives the same places and sizes (its dialogs are
# windows of pecofence.exe: the checks on the process fail there). In 0.5.5 the property sheet of an
# icon on the second monitor opened on the first one (two checks failed until 9b5f9c84;
# tests/properties-second-monitor.ps1 has every place of the second monitor).
# A Hyper-V guest with the virtual display, a debug build (the Settings page is read over CDP):
#   run-hyperv.sh --vm PF-Win11-2 --bin target/wintest-bin-debug --prep hyperv/vdd-prep.ps1 \
#     --extra <folder with vdd\> tests/dialogs-second-monitor.ps1        (--var Part=FPDL: a release build)
trap { PfTrap $_; continue }
if (-not $Part) { $Part = 'FPSDL' }
. C:\pf\kit\mon2.ps1
. C:\pf\kit\deskicons.ps1
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Dm {
  [StructLayout(LayoutKind.Sequential)] public struct R { public int L, T, Rt, B; }
  [StructLayout(LayoutKind.Sequential)] struct MI { public int cb; public R mon; public R work; public uint flags; }
  [DllImport("user32.dll")] static extern IntPtr MonitorFromWindow(IntPtr h, uint f);
  [DllImport("user32.dll")] static extern bool GetMonitorInfoW(IntPtr m, ref MI mi);
  [DllImport("user32.dll")] static extern uint GetDpiForWindow(IntPtr h);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out R r);
  [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr c);
  [DllImport("user32.dll")] public static extern bool IsWindowEnabled(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int w, int hh, uint flags);
  // "left,top,right,bottom|its monitor's left,top,right,bottom|dpi", physical pixels of the virtual screen.
  public static string Where(IntPtr h) {
    var old = SetThreadDpiAwarenessContext(new IntPtr(-4));
    R r; GetWindowRect(h, out r);
    var mi = new MI(); mi.cb = Marshal.SizeOf(typeof(MI));
    GetMonitorInfoW(MonitorFromWindow(h, 2), ref mi);
    uint dpi = GetDpiForWindow(h);
    SetThreadDpiAwarenessContext(old);
    return r.L + "," + r.T + "," + r.Rt + "," + r.B + "|" + mi.mon.L + "," + mi.mon.T + "," + mi.mon.Rt + "," + mi.mon.B + "|" + dpi;
  }
}
'@
$script:DmRows = @()
$script:DmT0 = [Diagnostics.Stopwatch]::StartNew()
function Dlgs() { return @(@([W]::Tops('#32770')) | Where-Object { @('pecofence', 'pecofence-shell') -contains [W]::ProcOf($_) -and [G]::IsWindowVisible($_) }) }
function Asked() { $script:DmT0 = [Diagnostics.Stopwatch]::StartNew() }
function WaitDlg($sec = 10) {
  while ($script:DmT0.ElapsedMilliseconds -lt $sec * 1000) { $d = @(Dlgs); if ($d.Count) { $script:DmMs = $script:DmT0.ElapsedMilliseconds; return $d[0] }; [Threading.Thread]::Sleep(5) }
  $script:DmMs = -1
  return [IntPtr]::Zero
}
function WaitNoDlg($sec = 6) { for ($i = 0; $i -lt $sec * 10; $i++) { if (@(Dlgs).Count -eq 0) { return $true }; Start-Sleep -Milliseconds 100 }; return $false }
function Click2($x, $y) { [Mon2]::Click([int]$x, [int]$y, $false); Start-Sleep -Milliseconds 250 }
function RClick2($x, $y) { [Mon2]::Click([int]$x, [int]$y, $true); Start-Sleep -Milliseconds 250 }
function MenuLine($h) { return ((@(MenuRows $h) | ForEach-Object { if (-not $_.text) { '-' } else { $_.text } }) -join ' | ') }
function MenuWith($regex, $sec = 4) {
  for ($i = 0; $i -lt $sec * 10; $i++) {
    foreach ($m in @([W]::Tops('#32768'))) { if ((MenuLine $m) -match $regex) { return $m } }
    Start-Sleep -Milliseconds 100
  }
  return [IntPtr]::Zero
}
function Hover2($h, $regex) {
  $p = MenuPoint $h $regex
  if (-not $p) { Log "Hover2 '$regex' not in: $(MenuLine $h)"; return $false }
  [Mon2]::MoveTo($p[0] - 20, $p[1]); Start-Sleep -Milliseconds 150; [Mon2]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 900
  return $true
}
function Pick2($regex, $h) {
  $p = MenuPoint $h $regex
  if (-not $p) { Log "Pick2 '$regex' not in: $(MenuLine $h)"; return $false }
  Click2 $p[0] $p[1]
  return $true
}
function TitleMenu2($fence) { $r = (FenceGet $fence).windowRect; RClick2 ($r.x + 50) ($r.y + 14); return (MenuWin 6) }
function FenceHwnd($fence) {
  $r = (FenceGet $fence).windowRect
  foreach ($h in @([W]::Tops('PecoFence.Fence'))) { $q = ([Dm]::Where($h) -split '\|')[0] -split ','; if ([int]$q[0] -eq [int]$r.x -and [int]$q[1] -eq [int]$r.y) { return $h } }
  return [IntPtr]::Zero
}
# Writes the row of a window (a dialog, a question, a menu) and gives what the checks read.
function Look($tag, $win, $askL, $askT) {
  Start-Sleep -Milliseconds 700
  if ($win -eq [IntPtr]::Zero) { $row = "$tag | no window"; Log "DM $row"; $script:DmRows += $row; return @{ there = $false; onB = $false; inside = $false; dpi = 0; w = 0; h = 0; proc = ''; front = $false } }
  $p = [Dm]::Where($win) -split '\|'
  $r = @($p[0] -split ',' | ForEach-Object { [int]$_ }); $m = @($p[1] -split ',' | ForEach-Object { [int]$_ }); $dpi = [int]$p[2]
  $inside = ($r[0] -ge $m[0] -and $r[1] -ge $m[1] -and $r[2] -le $m[2] -and $r[3] -le $m[3])
  $proc = [W]::ProcOf($win)
  $front = ([L]::GetForegroundWindow() -eq $win)
  $row = "$tag | $([L]::Cls($win)) of $proc | at $($r[0]),$($r[1]) size $($r[2] - $r[0])x$($r[3] - $r[1]) | from the asking corner $($r[0] - $askL),$($r[1] - $askT) | on the monitor $($m -join ',') | DPI $dpi | whole inside that monitor: $inside | in front: $front ($(Fg)) | after $($script:DmMs) ms"
  Log "DM $row"
  $script:DmRows += $row
  return @{ there = $true; onB = ($m[0] -eq $script:Bx -and $m[1] -eq $script:By); inside = $inside; dpi = $dpi; w = $r[2] - $r[0]; h = $r[3] - $r[1]; proc = $proc; front = $front }
}
function Judge($tag, $k, $wantB, $proc = 'pecofence-shell') {
  $dpiWant = if ($wantB) { $script:DpiB } else { $script:DpiA }
  Check "$($tag): the window is there, a window of $proc, in front" ($k.there -and $k.proc -eq $proc -and $k.front) "process $($k.proc), in front $($k.front)"
  Check "$($tag): it stands on the monitor it was asked from, whole inside it, at that monitor's DPI" ($k.there -and $k.onB -eq $wantB -and $k.inside -and $k.dpi -eq $dpiWant) "on the second monitor $($k.onB) (wanted $wantB), inside $($k.inside), DPI $($k.dpi) (wanted $dpiWant)"
}

Case 'setup'
CloseWindows
Set-Culture en-US
$pair = Mon2Pair 2560 1440 150 125
Start-Sleep -Seconds 3
$screens = @([Windows.Forms.Screen]::AllScreens)
$sb = @($screens | Where-Object { -not $_.Primary }) | Select-Object -First 1
$sa = @($screens | Where-Object { $_.Primary }) | Select-Object -First 1
$script:Bx = if ($sb) { $sb.Bounds.X } else { 0 }; $script:By = if ($sb) { $sb.Bounds.Y } else { 0 }
$script:DpiA = 144; $script:DpiB = 120
Log "screens: $(($screens | ForEach-Object { "$($_.DeviceName) $($_.Bounds.X),$($_.Bounds.Y) $($_.Bounds.Width)x$($_.Bounds.Height) primary=$($_.Primary)" }) -join ' / ')"
Check 'two monitors: the first at 150 %, the second to its right at 125 %' ($screens.Count -eq 2 -and $script:Bx -gt 0) "second monitor at $($script:Bx),$($script:By)"
New-Item -ItemType Directory -Force C:\pf\run\dm, C:\pf\run\dm\folder | Out-Null
foreach ($n in 'one', 'two') { Set-Content "C:\pf\run\dm\$n.ps1" -Value "Write-Output '$n'" -Encoding UTF8 }
foreach ($n in 'dm a.txt', 'dm b.txt', 'dm c.txt', 'dm loose.txt') { DeskFile $n | Out-Null }
$env:PECOFENCE_WEBVIEW_ARGS = '--remote-debugging-port=9352'
PfStart -Script @('sleep 25000', "new-script $($script:Bx + 760) $($script:By + 120) C:\pf\run\dm\one.ps1", 'sleep 3600000') -Lang en
Pf settings set featureTips false | Out-Null
ClearFences | Out-Null
Pf fence create --title PlainB --rect "$($script:Bx + 100),$($script:By + 120),420,260" | Out-Null
Pf fence create --title PlainA --rect '400,300,420,260' | Out-Null
New-Item -ItemType Directory -Force "$PfDesk\dm dir" | Out-Null
Set-Content "$PfDesk\dm dir\inside.txt" 'x'
Start-Sleep -Seconds 2
Pf item move "$PfDesk\dm a.txt" "$PfDesk\dm b.txt" "$PfDesk\dm dir" --to PlainB | Out-Null
Pf item move "$PfDesk\dm c.txt" --to PlainA | Out-Null
$script:DmScript = $null
for ($i = 0; $i -lt 80 -and -not $script:DmScript; $i++) {
  Start-Sleep -Milliseconds 500
  $script:DmScript = @(@(PfJson fence list) | Where-Object { $_ -and $_.script -and "$($_.script.path)" -like '*one.ps1' }) | Select-Object -First 1
}
Start-Sleep -Seconds 2
ShotAll 'setup'
$wb = if ($script:DmScript) { (FenceGet $script:DmScript.id).windowRect } else { $null }
Log "fences: $((@(PfJson fence list) | ForEach-Object { $q = (FenceGet $_.id).windowRect; "$($_.title) [$($_.kind)] $($q.x),$($q.y) $($q.w)x$($q.h)" }) -join '; ')"
Check 'a script fence and a plain fence stand on the second monitor, a plain fence on the first' ($wb -and $wb.x -ge $script:Bx -and (FenceGet 'PlainB').windowRect.x -ge $script:Bx -and (FenceGet 'PlainA').windowRect.x -lt $script:Bx) "script fence at $($wb.x),$($wb.y)"

function PartF {
  trap { PfTrap $_; continue }
  Case 'F the file dialog of a script fence'
  $id = $script:DmScript.id
  $fr = (FenceGet $id).windowRect
  $fence = FenceHwnd $id
  $m = TitleMenu2 $id
  Log "the script fence's menu: $(MenuLine $m)"
  Asked; Pick2 'Choose script' $m | Out-Null; $dlg = WaitDlg
  ShotAll 'f-second'
  $kb = Look 'F asked on the second monitor' $dlg $fr.x $fr.y
  Judge 'F second monitor' $kb $true
  Check 'F: the fence that asked takes no click while the dialog stands' ($fence -ne [IntPtr]::Zero -and -not [Dm]::IsWindowEnabled($fence)) ''
  [G]::Press(0x1B); $gone = WaitNoDlg; Start-Sleep -Milliseconds 800
  Check 'F: after Esc the dialog is gone and the fence takes clicks again' ($gone -and [Dm]::IsWindowEnabled($fence)) "gone=$gone; in front: $(Fg)"
  # The same fence on the first monitor: the dialog's size there, for the comparison.
  Pf fence move $id --rect '1200,200,360,220' | Out-Null
  Start-Sleep -Seconds 2
  $fr = (FenceGet $id).windowRect
  $m = TitleMenu2 $id
  Asked; Pick2 'Choose script' $m | Out-Null; $dlg = WaitDlg
  ShotAll 'f-first'
  $ka = Look 'F asked on the first monitor' $dlg $fr.x $fr.y
  Judge 'F first monitor' $ka $false
  [G]::Press(0x1B); WaitNoDlg | Out-Null; Start-Sleep -Milliseconds 800
  $ratio = if ($ka.w) { [math]::Round($kb.w / $ka.w, 2) } else { 0 }
  Check 'F: the dialog is as large on both monitors in their own units (width 125 / 150 of the first monitor''s)' ($ratio -ge 0.78 -and $ratio -le 0.89) "second $($kb.w)x$($kb.h), first $($ka.w)x$($ka.h), ratio $ratio (0.83 expected)"
  Pf fence move $id --rect "$($script:Bx + 760),$($script:By + 120),360,220" | Out-Null
  Start-Sleep -Seconds 1
}
function Picker($fenceTitle) {
  $m = TitleMenu2 $fenceTitle
  Hover2 $m 'Add to desktop' | Out-Null
  $sub = MenuWith 'Show a folder on the desktop'
  Hover2 $sub 'Show a folder on the desktop' | Out-Null
  $folders = MenuWith 'Choose another folder'
  Asked
  Pick2 'Choose another folder' $folders | Out-Null
  return (WaitDlg)
}
function PartP {
  trap { PfTrap $_; continue }
  Case 'P the folder picker at a point'
  $n0 = @(Get-Content (PfLogPath) -Encoding UTF8).Count
  $dlg = Picker 'PlainB'
  Start-Sleep -Milliseconds 300
  $asked = @(Get-Content (PfLogPath) -Encoding UTF8 | Select-Object -Skip $n0 | Where-Object { $_ -match 'folder picker opens' }) | Select-Object -Last 1
  $ax = 0; $ay = 0
  if ("$asked" -match 'x=(-?\d+) y=(-?\d+)') { $ax = [int]$Matches[1]; $ay = [int]$Matches[2] }
  ShotAll 'p-second'
  $kb = Look 'P asked on the second monitor' $dlg $ax $ay
  Judge 'P second monitor' $kb $true
  [G]::Press(0x1B); WaitNoDlg | Out-Null; Start-Sleep -Milliseconds 800
  $n0 = @(Get-Content (PfLogPath) -Encoding UTF8).Count
  $dlg = Picker 'PlainA'
  Start-Sleep -Milliseconds 300
  $asked = @(Get-Content (PfLogPath) -Encoding UTF8 | Select-Object -Skip $n0 | Where-Object { $_ -match 'folder picker opens' }) | Select-Object -Last 1
  $ax = 0; $ay = 0
  if ("$asked" -match 'x=(-?\d+) y=(-?\d+)') { $ax = [int]$Matches[1]; $ay = [int]$Matches[2] }
  ShotAll 'p-first'
  $ka = Look 'P asked on the first monitor' $dlg $ax $ay
  Judge 'P first monitor' $ka $false
  [G]::Press(0x1B); WaitNoDlg | Out-Null; Start-Sleep -Milliseconds 800
  $ratio = if ($ka.w) { [math]::Round($kb.w / $ka.w, 2) } else { 0 }
  Check 'P: the picker is as large on both monitors in their own units' ($ratio -ge 0.78 -and $ratio -le 0.89) "second $($kb.w)x$($kb.h), first $($ka.w)x$($ka.h), ratio $ratio (0.83 expected)"
}
function PageClick2([string]$sel) {
  $r = PageRect $sel
  if (-not $r) { Log "PageClick2: no element $sel"; return $false }
  Click2 $r.cx $r.cy
  Log "click $sel at $($r.cx),$($r.cy)"
  return $true
}
function PartS {
  trap { PfTrap $_; continue }
  Case 'S the dialogs of Settings on the second monitor'
  if (-not $PfDebugBuild) { Check 'S: a debug build (the page is read over CDP)' $false $PfBin; return }
  $ok = PfSettings
  $h = [G]::FindWindowW('PecoFence.Settings', [NullString]::Value)
  # The window is carried to the second monitor as a drag does: a move, then the size Windows gives it there.
  [Dm]::SetWindowPos($h, [IntPtr]::Zero, $script:Bx + 60, $script:By + 40, 0, 0, 0x0015) | Out-Null
  Start-Sleep -Seconds 2
  $sw = [Dm]::Where($h) -split '\|'
  $sr = @($sw[0] -split ',' | ForEach-Object { [int]$_ })
  Log "Settings on the second monitor: $($sw -join ' | ')"
  Js "document.querySelector('nav a[data-page=layout]').click()" | Out-Null
  Start-Sleep -Seconds 2
  foreach ($one in @(@('cfgExport', 'export'), @('cfgImport', 'import'))) {
    Asked
    PageClick2 "#$($one[0])" | Out-Null
    $dlg = WaitDlg
    ShotAll "s-$($one[1])"
    $k = Look "S $($one[1]) asked from Settings on the second monitor" $dlg $sr[0] $sr[1]
    Judge "S $($one[1])" $k $true
    Check "S $($one[1]): the Settings window takes no click while the dialog stands" (-not [Dm]::IsWindowEnabled($h)) ''
    [G]::Press(0x1B); $gone = WaitNoDlg; Start-Sleep -Milliseconds 900
    Check "S $($one[1]): after Esc the dialog is gone and Settings takes clicks again" ($gone -and [Dm]::IsWindowEnabled($h)) "gone=$gone; in front: $(Fg)"
  }
  [W]::PostMessageW($h, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
  for ($i = 0; $i -lt 50 -and [G]::FindWindowW('PecoFence.Settings', [NullString]::Value) -ne [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 100 }
  Check 'S: Settings closed' ([G]::FindWindowW('PecoFence.Settings', [NullString]::Value) -eq [IntPtr]::Zero) ''
  Start-Sleep -Seconds 1
}
function PartD {
  trap { PfTrap $_; continue }
  Case 'D the question of Shift+Delete and the icon''s menu on the second monitor'
  $fr = (FenceGet 'PlainB').windowRect
  $p = ItemPt 'PlainB' 'dm a'
  RClick2 $p[0] $p[1]
  $menu = MenuWin 8
  $km = Look 'D the menu of an icon on the second monitor' $menu $p[0] $p[1]
  Shot 'd-menu'; ShotAll 'd-menu'
  Check 'D: the icon''s menu opens on the second monitor at the pointer' ($km.there -and $km.onB) "from the pointer: see the row; on the second monitor $($km.onB)"
  [G]::Press(0x1B); Start-Sleep -Milliseconds 600; CloseMenus
  Click2 $p[0] $p[1]
  Start-Sleep -Milliseconds 400
  Asked
  Chord 0x10 0x2E
  $q = WaitDlg
  ShotAll 'd-question'
  # A file's delete runs in pecofence.exe, a folder's in the helper.
  $kq = Look 'D the question of Shift+Delete on a file' $q $fr.x $fr.y
  Judge 'D question for a file' $kq $true 'pecofence'
  [G]::Press(0x1B); $gone = WaitNoDlg; Start-Sleep -Milliseconds 800
  Check 'D: after Esc the question is gone and the file is still there' ($gone -and (Test-Path -LiteralPath "$PfDesk\dm a.txt")) "gone=$gone"
  $pd = ItemPt 'PlainB' 'dm dir'
  Click2 $pd[0] $pd[1]
  Start-Sleep -Milliseconds 400
  Asked
  Chord 0x10 0x2E
  $q = WaitDlg
  ShotAll 'd-question-folder'
  $kq = Look 'D the question of Shift+Delete on a folder' $q $fr.x $fr.y
  Judge 'D question for a folder' $kq $true
  [G]::Press(0x1B); $gone = WaitNoDlg; Start-Sleep -Milliseconds 800
  Check 'D: after Esc the question is gone and the folder is still there' ($gone -and (Test-Path -LiteralPath "$PfDesk\dm dir")) "gone=$gone"
  # 属性 of the icon: the sheet is the helper's too.
  Click2 $p[0] $p[1]; Start-Sleep -Milliseconds 300
  Asked
  Chord 0x12 0x0D
  $sheet = WaitDlg
  ShotAll 'd-properties'
  $ks = Look 'D the property sheet of an icon on the second monitor' $sheet $fr.x $fr.y
  Check 'D: the property sheet comes, a window of the helper' ($ks.there -and $ks.proc -eq 'pecofence-shell') "process $($ks.proc)"
  Check 'D: the property sheet stands on the monitor of its icon' ($ks.there -and $ks.onB) "on the second monitor $($ks.onB), DPI $($ks.dpi)"
  if ($sheet -ne [IntPtr]::Zero) { [W]::PostMessageW($sheet, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null }
  WaitNoDlg | Out-Null
}
# The middle of the cell of a loose icon of 「桌面」 arranged like the desktop (screen px).
function LoosePt($file, $s) {
  $it = @(PfJson item list) | Where-Object { $_ -and $_.fileName -eq $file } | Select-Object -First 1
  if (-not $it) { return $null }
  $f = FenceGet $it.fence
  $c = if ($f.desktopCells) { $f.desktopCells."$($it.id)" } else { $null }
  if (-not $c) { Log "LoosePt: '$file' is in '$($f.title)' with no cell (arranged like the desktop: $($f.desktopLayout))"; return $null }
  $r = $f.windowRect
  return @([int]($r.x + [math]::Round(4 * $s) + ($c[0] + 0.5) * [math]::Round(80 * $s)), [int]($r.y + [math]::Round(4 * $s) + ($c[1] + 0.5) * [math]::Round(96 * $s)), "$($c -join ',')")
}
function PartL {
  trap { PfTrap $_; continue }
  Case 'L loose desktop icons on the second monitor'
  $inbox = @(PfJson fence list) | Where-Object { $_.kind -eq 'inbox' } | Select-Object -First 1
  $mb = @(PfJson monitor list) | Where-Object { -not $_.primary } | Select-Object -First 1
  Log "monitors: $((@(PfJson monitor list) | ForEach-Object { "$($_.id) $($_.rect.x),$($_.rect.y) $($_.rect.w)x$($_.rect.h) dpi $($_.dpi) primary $($_.primary)" }) -join ' / ')"
  # Arranged like the desktop, 「桌面」 stays on its monitor; it is carried over as a fence.
  Pf fence set $inbox.id desktopLayout false | Out-Null
  Start-Sleep -Seconds 2
  Pf fence move $inbox.id --monitor $mb.id | Out-Null
  Start-Sleep -Seconds 2
  Pf fence set $inbox.id desktopLayout true | Out-Null
  Start-Sleep -Seconds 3
  $f = FenceGet $inbox.id
  $row = "L 「桌面」 on the second monitor | arranged like the desktop: $($f.desktopLayout), free placement: $($f.freePlacement) | window $($f.windowRect.x),$($f.windowRect.y) $($f.windowRect.w)x$($f.windowRect.h) | the monitor's work area $($mb.workArea.x),$($mb.workArea.y) $($mb.workArea.w)x$($mb.workArea.h) | icons in it: $(@(PfJson item list --fence $inbox.id).Count)"
  Log "DM $row"; $script:DmRows += $row
  Check 'L: 「桌面」 arranged like the desktop stands on the second monitor' ($f.desktopLayout -and $f.windowRect.x -ge $script:Bx) "window $($f.windowRect.x),$($f.windowRect.y)"
  $p = LoosePt 'dm loose.txt' ($mb.dpi / 96.0)
  ShotAll 'l-loose'
  if (-not $p) { Check 'L: the loose icon has a cell' $false ''; return }
  Log "the loose icon 'dm loose.txt': cell $($p[2]) at $($p[0]),$($p[1])"
  RClick2 $p[0] $p[1]
  $menu = MenuWin 8
  $km = Look 'L the menu of a loose icon on the second monitor' $menu $p[0] $p[1]
  ShotAll 'l-menu'
  Check 'L: the loose icon''s menu opens on the second monitor' ($km.there -and $km.onB) "on the second monitor $($km.onB); rows: $(if ($menu -ne [IntPtr]::Zero) { MenuLine $menu })"
  [G]::Press(0x1B); Start-Sleep -Milliseconds 600; CloseMenus
  Click2 $p[0] $p[1]
  Start-Sleep -Milliseconds 400
  Asked
  Chord 0x10 0x2E
  $q = WaitDlg
  ShotAll 'l-question'
  $kq = Look 'L the question of Shift+Delete on a loose icon' $q $p[0] $p[1]
  Judge 'L question' $kq $true 'pecofence'
  [G]::Press(0x1B); $gone = WaitNoDlg; Start-Sleep -Milliseconds 800
  Check 'L: after Esc the question is gone and the file is still there' ($gone -and (Test-Path -LiteralPath "$PfDesk\dm loose.txt")) "gone=$gone"
  Click2 $p[0] $p[1]; Start-Sleep -Milliseconds 300
  Asked
  Chord 0x12 0x0D
  $sheet = WaitDlg
  ShotAll 'l-properties'
  $ks = Look 'L the property sheet of a loose icon on the second monitor' $sheet $p[0] $p[1]
  Check 'L: the property sheet comes, a window of the helper' ($ks.there -and $ks.proc -eq 'pecofence-shell') "process $($ks.proc)"
  Check 'L: the property sheet stands on the monitor of its icon' ($ks.there -and $ks.onB) "on the second monitor $($ks.onB), DPI $($ks.dpi)"
  if ($sheet -ne [IntPtr]::Zero) { [W]::PostMessageW($sheet, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null }
  WaitNoDlg | Out-Null
}
if ($Part -match 'F') { PartF }
if ($Part -match 'P') { PartP }
if ($Part -match 'S') { PartS }
if ($Part -match 'D') { PartD }
if ($Part -match 'L') { PartL }
[IO.File]::WriteAllLines("$PfShots\dialogs-mon2.txt", [string[]]$script:DmRows)
Remove-Item Env:\PECOFENCE_WEBVIEW_ARGS -ErrorAction SilentlyContinue