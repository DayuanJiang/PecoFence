# 「悬停展开时显示在窗口前面」 (raiseOnHover, PR #295): a fence docked at the top of the screen that
# the pointer opens stands in front of an ordinary window while it is open, with the option off
# it stays behind; the window keeps the keyboard; an icon of the raised drawer takes a click and
# its menu opens above it; a window another program pinned stays above the drawer, also when
# that window is the lowest of the topmost band (the drawer stayed behind then: a normal window
# placed after the last topmost window stays normal); with 点击展开 the pointer alone raises nothing.
# Runs on a 1600x900 box at 100 %, release build.
function FWin($t) { return [G]::FindWindowW('PecoFence.Fence', $t) }
function SaveCrop($name, $x, $y, $w, $h) { $b = Crop $name $x $y $w $h; $b.Dispose() }
Add-Type @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class Zd {
  [DllImport("user32.dll")] static extern IntPtr GetTopWindow(IntPtr h);
  [DllImport("user32.dll")] static extern IntPtr GetWindow(IntPtr h, uint cmd);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll", EntryPoint = "GetWindowLongW")] public static extern int GetWindowLong(IntPtr h, int i);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowTextW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr window, IntPtr after, int x, int y, int width, int height, uint flags);
  [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr h, int a, out int v, int s);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  public static bool Topmost(IntPtr h) { return (GetWindowLong(h, -20) & 8) != 0; }
  // Top of the z-order first. T = topmost style, V = visible, C = cloaked.
  public static string Dump(int max, bool onlyVisibleOrTopmost) {
    var sb = new StringBuilder(); int i = 0;
    for (IntPtr h = GetTopWindow(IntPtr.Zero); h != IntPtr.Zero && i < max; h = GetWindow(h, 2)) {
      bool top = Topmost(h), vis = IsWindowVisible(h); int cloak = 0; DwmGetWindowAttribute(h, 14, out cloak, 4);
      if (onlyVisibleOrTopmost && !top && !vis) continue;
      var c = new StringBuilder(128); GetClassNameW(h, c, 128); var t = new StringBuilder(64); GetWindowTextW(h, t, 64);
      RECT r; GetWindowRect(h, out r);
      string title = t.ToString(); if (title.Length > 24) title = title.Substring(0, 24);
      sb.AppendFormat("{0,3} {1}{2}{3} {4} '{5}' {6},{7},{8},{9}\n", i, top ? "T" : "-", vis ? "V" : "-", cloak != 0 ? "C" : "-", c, title, r.L, r.T, r.R, r.B);
      i++;
    }
    return sb.ToString();
  }
  // Puts topmost window w below every other topmost window (it stays topmost).
  public static bool SinkInBand(IntPtr w) {
    IntPtr last = IntPtr.Zero;
    for (IntPtr h = GetTopWindow(IntPtr.Zero); h != IntPtr.Zero; h = GetWindow(h, 2)) { if (h != w && Topmost(h)) last = h; }
    if (last == IntPtr.Zero) return false;
    return SetWindowPos(w, last, 0, 0, 0, 0, 0x0013);
  }
  // How many topmost windows lie below the last VISIBLE topmost one (any state).
  public static string TopmostTail() {
    int visTop = 0, hiddenAfter = 0, hiddenBefore = 0; int total = 0;
    // first pass: index of the last visible topmost window
    int idx = 0, last = -1;
    for (IntPtr h = GetTopWindow(IntPtr.Zero); h != IntPtr.Zero; h = GetWindow(h, 2), idx++) { if (Topmost(h) && IsWindowVisible(h)) last = idx; }
    idx = 0;
    for (IntPtr h = GetTopWindow(IntPtr.Zero); h != IntPtr.Zero; h = GetWindow(h, 2), idx++) {
      if (!Topmost(h)) continue; total++;
      if (IsWindowVisible(h)) visTop++; else if (idx > last) hiddenAfter++; else hiddenBefore++;
    }
    return "topmost windows " + total + ": visible " + visTop + ", hidden above the last visible one " + hiddenBefore + ", hidden below it " + hiddenAfter;
  }
}
'@

function HoverState($label, $fenceTitle, $x, $y, $cover) {
  $f = FWin $fenceTitle
  $r = Rect $f
  $top = [W]::RootClassAt($x, $y)
  $tm = [Zd]::Topmost($f)
  $fgIsCover = ([G]::GetForegroundWindow() -eq $cover)
  Log "$label | fence bottom=$($r.B) topmost=$tm | window at ($x,$y)=$top | cover has the keyboard=$fgIsCover"
  return [pscustomobject]@{ Bottom = $r.B; Top = $top; Topmost = $tm; Fg = $fgIsCover }
}

Case 'setup'
CloseWindows
$AnimWas = [Anim]::Get(); [Anim]::Set($true)
[G]::SystemParametersInfoW(0x25, 1, [NullString]::Value, 3) | Out-Null
GreyWallpaper
. C:\pf\kit\rec.ps1
PfStart -Script (DumpScript) -Lang 'zh-CN'
Start-Sleep -Seconds 3
Pf settings set theme light | Out-Null
ClearFences | Out-Null
Pf fence set inbox desktopLayout false | Out-Null
Pf fence move inbox --x 1300 --y 500 | Out-Null
Pf fence resize inbox --w 280 --h 300 | Out-Null
Pf fence create --title 抽屉 --rect '700,300,320,240' | Out-Null
Start-Sleep -Seconds 1
# A few files in the drawer so that the picture shows what is covered.
foreach ($n in '季度报告.docx', '预算表.xlsx', '照片 2026.jpg', '会议记录', '设计稿.png', '合同.pdf') {
  DeskFile $n | Out-Null
}
Start-Sleep -Seconds 2
foreach ($n in '季度报告.docx', '预算表.xlsx', '照片 2026.jpg', '会议记录', '设计稿.png', '合同.pdf') {
  Pf item move $n --to 抽屉 2>$null | Out-Null
}
ParkMouse 1200 820
Pf fence dock-top 抽屉 | Out-Null; Start-Sleep -Milliseconds 1800
$r = Rect (FWin '抽屉')
Check 'setup: the fence stands rolled up at the top edge' ($r.T -eq 0 -and ($r.B - $r.T) -lt 60) "top $($r.T), height $($r.B - $r.T)"
$hasProp = "$((PfJson fence get 抽屉) | ConvertTo-Json -Depth 3)" -match 'raiseOnHover'
Log "this build knows raiseOnHover: $hasProp"

$cover = Start-Process powershell.exe -WindowStyle Hidden -PassThru -ArgumentList '-NoProfile', '-Command', 'Add-Type -AssemblyName System.Windows.Forms; $form = New-Object System.Windows.Forms.Form; $form.Text = ''Dock hover cover''; $form.BackColor = [System.Drawing.Color]::FromArgb(40,90,160); $l = New-Object System.Windows.Forms.Label; $l.Text = ''An ordinary window''; $l.ForeColor = [System.Drawing.Color]::White; $l.AutoSize = $true; $l.Font = New-Object System.Drawing.Font(''Segoe UI'', 14); $l.Location = New-Object System.Drawing.Point(20, 150); $form.Controls.Add($l); [System.Windows.Forms.Application]::Run($form)'
$h = [IntPtr]::Zero
for ($i = 0; $i -lt 40 -and $h -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 200; $h = [G]::FindWindowW([NullString]::Value, 'Dock hover cover') }
Check 'setup: the ordinary window is there' ($h -ne [IntPtr]::Zero) "hwnd=$h"
$x = $r.L + 100; $y = $r.T + 120
[L]::MoveWindow($h, ($r.L - 60), ($r.T + 70), 460, 300, $true) | Out-Null
[Zd]::SetWindowPos($h, [IntPtr]::Zero, 0, 0, 0, 0, 0x0057) | Out-Null
[G]::Click($r.L + 300, $r.T + 300); Start-Sleep -Milliseconds 400
$coverClass = [L]::Cls($h)
ParkMouse 1200 820; Start-Sleep -Milliseconds 800
$cx = $r.L - 80; $cw = 520; $ch = 400

Case 'option off: the open drawer lies behind the window'
if ($hasProp) { Pf fence set 抽屉 raiseOnHover false | Out-Null }
RecStart 'H-off' -X $cx -Y 0 -W $cw -H $ch -Fps 20
RecMark '指针移到停靠的栅栏上'
[G]::MoveTo($x, ($r.T + 18)); Start-Sleep -Milliseconds 300; [G]::MoveTo($x + 2, ($r.T + 18)); Start-Sleep -Milliseconds 1600
$s = HoverState 'off, hovering' '抽屉' $x $y $h
Check 'off: the fence opens and stays behind the window, the window keeps the keyboard' ($s.Bottom -gt $y -and $s.Top -eq $coverClass -and -not $s.Topmost -and $s.Fg) "bottom=$($s.Bottom) at point=$($s.Top) topmost=$($s.Topmost) fg=$($s.Fg)"
SaveCrop 'hover-off' $cx 0 $cw $ch
RecMark '指针移开'
ParkMouse 1200 820; Start-Sleep -Milliseconds 1500
RecStop

if (-not $hasProp) {
  Log 'this build has no raiseOnHover: the rest is skipped'
} else {
  Case 'option on: the open drawer comes in front of the window'
  Pf fence set 抽屉 raiseOnHover true | Out-Null
  Log ([Zd]::TopmostTail())
  RecStart 'H-on' -X $cx -Y 0 -W $cw -H $ch -Fps 20
  RecMark '指针移到停靠的栅栏上'
  [G]::MoveTo($x, ($r.T + 18)); Start-Sleep -Milliseconds 300; [G]::MoveTo($x + 2, ($r.T + 18)); Start-Sleep -Milliseconds 1600
  $s = HoverState 'on, hovering' '抽屉' $x $y $h
  Log ("z-order while hovering (visible or topmost windows, top first):" + [char]10 + [Zd]::Dump(60, $true))
  Log ([Zd]::TopmostTail())
  Check 'on: the fence opens in front of the window' ($s.Bottom -gt $y -and $s.Top -eq 'PecoFence.Fence') "bottom=$($s.Bottom) at point=$($s.Top) topmost=$($s.Topmost)"
  Check 'on: the fence is in the topmost band while open' $s.Topmost "topmost=$($s.Topmost)"
  Check 'on: the window keeps the keyboard' $s.Fg "$(Fg)"
  SaveCrop 'hover-on' $cx 0 $cw $ch
  RecMark '指针移开'
  ParkMouse 1200 820; Start-Sleep -Milliseconds 1500
  RecStop
  $s = HoverState 'on, pointer left' '抽屉' $x $y $h
  Check 'on: after the pointer left the fence is rolled up, out of the topmost band and behind the window again' ($s.Bottom -lt $y -and -not $s.Topmost -and $s.Top -eq $coverClass) "bottom=$($s.Bottom) topmost=$($s.Topmost) at point=$($s.Top)"
  [L]::MoveWindow($h, ($r.L - 60), $r.T, 460, 300, $true) | Out-Null; Start-Sleep -Milliseconds 400
  $over = [W]::RootClassAt($x, ($r.T + 18))
  Check 'on: a window moved over the rolled title covers it (the fence is at the desktop again)' ($over -eq $coverClass) "at title=$over"
  [L]::MoveWindow($h, ($r.L - 60), ($r.T + 70), 460, 300, $true) | Out-Null; Start-Sleep -Milliseconds 400

  Case 'on: a click on an icon in the raised drawer'
  [G]::MoveTo($x, ($r.T + 18)); Start-Sleep -Milliseconds 300; [G]::MoveTo($x + 2, ($r.T + 18)); Start-Sleep -Milliseconds 1500
  $pt = ItemPt '抽屉' '会议记录'
  if ($pt) {
    [G]::Click($pt[0], $pt[1]); Start-Sleep -Milliseconds 500
    $s = HoverState 'on, after a click on an icon' '抽屉' $x $y $h
    $sel = (PfJson item list --fence 抽屉 | Where-Object { $_.selected }).name
    Check 'on: an icon in the raised drawer takes the click' ($s.Top -eq 'PecoFence.Fence') "at point=$($s.Top) selected=$sel topmost=$($s.Topmost) cover has keyboard=$($s.Fg) fg=$(Fg)"
    SaveCrop 'hover-on-click' $cx 0 $cw $ch
    [G]::MoveTo($pt[0], $pt[1]); [G]::RClick($pt[0], $pt[1]); Start-Sleep -Milliseconds 1200
    $m = MenuWin 6
    $mr = if ($m -ne [IntPtr]::Zero) { Rect $m } else { $null }
    $atMenu = if ($mr) { [W]::RootClassAt($mr.L + 20, $mr.T + 20) } else { '' }
    Check 'on: the icon menu opens above the raised drawer' ($mr -and $atMenu -ne 'PecoFence.Fence' -and $atMenu -ne $coverClass) "menu=$m at menu=$atMenu"
    SaveCrop 'hover-on-menu' $cx 0 ($cw + 200) ($ch + 200)
    [G]::KeyDown(0x1B); [G]::KeyUp(0x1B); Start-Sleep -Milliseconds 500
  } else { Check 'on: an icon in the raised drawer takes the click' $false 'no point for the icon' }
  ParkMouse 1200 820; Start-Sleep -Milliseconds 1800
  $s = HoverState 'on, after the click and leaving' '抽屉' $x $y $h
  Check 'on: after the click and leaving, the fence is rolled up and out of the topmost band' ($s.Bottom -lt $y -and -not $s.Topmost) "bottom=$($s.Bottom) topmost=$($s.Topmost)"
  [G]::Click($r.L + 300, $r.T + 300); Start-Sleep -Milliseconds 400

  Case 'on: a window pinned on top stays above the drawer'
  [Zd]::SetWindowPos($h, [IntPtr](-1), 0, 0, 0, 0, 0x0013) | Out-Null
  [G]::MoveTo($x, ($r.T + 18)); Start-Sleep -Milliseconds 300; [G]::MoveTo($x + 2, ($r.T + 18)); Start-Sleep -Milliseconds 1500
  $s = HoverState 'on, cover pinned, hovering' '抽屉' $x $y $h
  Check 'on: the pinned window stays above the open drawer' ($s.Bottom -gt $y -and $s.Top -eq $coverClass) "bottom=$($s.Bottom) at point=$($s.Top) fence topmost=$($s.Topmost)"
  SaveCrop 'hover-on-pinned' $cx 0 $cw $ch
  ParkMouse 1200 820; Start-Sleep -Milliseconds 1500
  Check 'on: the pinned window is still pinned, the fence is not' ([Zd]::Topmost($h) -and -not [Zd]::Topmost((FWin '抽屉'))) "cover topmost=$([Zd]::Topmost($h)) fence topmost=$([Zd]::Topmost((FWin '抽屉')))"
  [Zd]::SetWindowPos($h, [IntPtr](-2), 0, 0, 0, 0, 0x0013) | Out-Null
  [G]::Click($r.L + 300, $r.T + 300); Start-Sleep -Milliseconds 400

  Case 'on: another program''s pinned window is the lowest of the topmost band'
  $pin = Start-Process powershell.exe -WindowStyle Hidden -PassThru -ArgumentList '-NoProfile', '-Command', 'Add-Type -AssemblyName System.Windows.Forms; $form = New-Object System.Windows.Forms.Form; $form.Text = ''Pinned note''; $form.TopMost = $true; $form.ShowInTaskbar = $false; $form.StartPosition = ''Manual''; $form.Location = New-Object System.Drawing.Point(1180, 90); $form.Size = New-Object System.Drawing.Size(200, 110); $form.BackColor = [System.Drawing.Color]::FromArgb(250,220,90); [System.Windows.Forms.Application]::Run($form)'
  $ph = [IntPtr]::Zero
  for ($i = 0; $i -lt 40 -and $ph -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 200; $ph = [G]::FindWindowW([NullString]::Value, 'Pinned note') }
  [G]::Click($r.L + 300, $r.T + 300); Start-Sleep -Milliseconds 500
  $sunk = [Zd]::SinkInBand($ph); Start-Sleep -Milliseconds 300
  Log "pinned note hwnd=$ph sunk=$sunk still topmost=$([Zd]::Topmost($ph)); $([Zd]::TopmostTail())"
  Log ("z-order before hovering:" + [char]10 + [Zd]::Dump(40, $true))
  [G]::MoveTo($x, ($r.T + 18)); Start-Sleep -Milliseconds 300; [G]::MoveTo($x + 2, ($r.T + 18)); Start-Sleep -Milliseconds 1600
  $s = HoverState 'on, a pinned window lowest in the band, hovering' '抽屉' $x $y $h
  Log ("z-order while hovering:" + [char]10 + [Zd]::Dump(40, $true))
  Check 'pinned window lowest in the band: the drawer still comes in front of the ordinary window' ($s.Bottom -gt $y -and $s.Top -eq 'PecoFence.Fence' -and $s.Topmost) "bottom=$($s.Bottom) at point=$($s.Top) fence topmost=$($s.Topmost)"
  SaveCrop 'hover-on-lowest-pinned' $cx 0 ($cw + 320) $ch
  ParkMouse 1200 820; Start-Sleep -Milliseconds 1500
  Check 'pinned window lowest in the band: afterwards the note is still pinned, the fence is not' ([Zd]::Topmost($ph) -and -not [Zd]::Topmost((FWin '抽屉'))) "note topmost=$([Zd]::Topmost($ph)) fence topmost=$([Zd]::Topmost((FWin '抽屉')))"
  if (-not $pin.HasExited) { $reply = [IntPtr]::Zero; [G]::SendMessageTimeoutW($ph, 0x10, [IntPtr]::Zero, [IntPtr]::Zero, 2, 3000, [ref]$reply) | Out-Null }
  Start-Sleep -Milliseconds 500
  [G]::Click($r.L + 300, $r.T + 300); Start-Sleep -Milliseconds 400

  Case 'on: with 点击展开 the pointer alone opens nothing'
  Pf settings set rollUp.clickToExpand true | Out-Null
  [G]::MoveTo($x, ($r.T + 18)); Start-Sleep -Milliseconds 300; [G]::MoveTo($x + 2, ($r.T + 18)); Start-Sleep -Milliseconds 1500
  $s = HoverState 'on, click to expand, hovering' '抽屉' $x $y $h
  Check 'click to expand: the pointer alone neither opens nor raises' ($s.Bottom -lt $y -and -not $s.Topmost) "bottom=$($s.Bottom) topmost=$($s.Topmost)"
  [G]::Click($x, ($r.T + 18)); Start-Sleep -Milliseconds 1500
  $s = HoverState 'on, click to expand, after a click on the title' '抽屉' $x $y $h
  Log "click to expand, title clicked: bottom=$($s.Bottom) at point=$($s.Top) topmost=$($s.Topmost) fg=$(Fg)"
  SaveCrop 'hover-on-click-to-expand' $cx 0 $cw $ch
  ParkMouse 1200 820; Start-Sleep -Milliseconds 1500
  Pf settings set rollUp.clickToExpand false | Out-Null
  Pf fence set 抽屉 rolledUp true 2>$null | Out-Null
  [G]::Click($r.L + 300, $r.T + 300); Start-Sleep -Milliseconds 600
  Log "after click to expand: $((PfJson fence get 抽屉 | Select-Object rolledUp, rect | ConvertTo-Json -Compress))"
}

if ($hasProp) {
  Case 'a fence that is not docked: the key is taken and does nothing'
  # 抽屉 away from the top edge, rolled up, under the same window; the key stays on.
  Pf fence set 抽屉 raiseOnHover true | Out-Null
  Pf fence unroll 抽屉 | Out-Null; Start-Sleep -Milliseconds 600
  Pf fence move 抽屉 --x 700 --y 20 | Out-Null; Start-Sleep -Milliseconds 800
  Pf fence roll 抽屉 | Out-Null; Start-Sleep -Milliseconds 1200
  $r2 = Rect (FWin '抽屉')
  $get = "$((Pf fence get 抽屉) -replace '\s+', ' ')"
  Check 'not docked: the fence stands rolled up 20 px under the top edge, the key is on' ($r2.T -eq 20 -and ($r2.B - $r2.T) -lt 60 -and $get -match '"raiseOnHover": ?true') "top $($r2.T), height $($r2.B - $r2.T), raiseOnHover on=$($get -match '"raiseOnHover": ?true')"
  [L]::MoveWindow($h, ($r2.L - 60), ($r2.T + 70), 460, 300, $true) | Out-Null
  [G]::Click($r2.L + 300, $r2.T + 300); Start-Sleep -Milliseconds 400
  ParkMouse 1200 820; Start-Sleep -Milliseconds 800
  $before = LogCount 'docked fence raised above the windows for a hover'
  [G]::MoveTo($x, ($r2.T + 18)); Start-Sleep -Milliseconds 300; [G]::MoveTo($x + 2, ($r2.T + 18)); Start-Sleep -Milliseconds 1600
  $s = HoverState 'not docked, key on, hovering' '抽屉' $x ($r2.T + 150) $h
  Check 'not docked: the pointer opens the fence behind the window, as without the key' ($s.Bottom -gt ($r2.T + 150) -and $s.Top -eq $coverClass -and -not $s.Topmost -and $s.Fg) "bottom=$($s.Bottom) at point=$($s.Top) topmost=$($s.Topmost) fg=$($s.Fg)"
  Check 'not docked: the log has no raise for it' ((LogCount 'docked fence raised above the windows for a hover') -eq $before) "raise lines before $before, after $(LogCount 'docked fence raised above the windows for a hover')"
  SaveCrop 'hover-not-docked' $cx 0 $cw $ch
  ParkMouse 1200 820; Start-Sleep -Milliseconds 1500
}

Case 'end'
if (-not $cover.HasExited -and $h -ne [IntPtr]::Zero) {
  $reply = [IntPtr]::Zero
  [G]::SendMessageTimeoutW($h, 0x10, [IntPtr]::Zero, [IntPtr]::Zero, 2, 3000, [ref]$reply) | Out-Null
}
[Anim]::Set($AnimWas)
if (PfAlive) { PfQuit }