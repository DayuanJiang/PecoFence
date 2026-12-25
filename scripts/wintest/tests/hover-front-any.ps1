# 「悬停展开时显示在窗口前面」 for EVERY rolled-up fence that a hover opens (GitHub #342 by wd4455: 「鼠标指向时栅栏
# 不会临时置顶，导致打开隐藏的栅栏后还要鼠标点一下才能看到被遮住的部分」; feedback #143). Until 0.5.6 the switch worked
# only for a fence docked at the top edge of its screen. A rolled-up fence in the middle of the screen, a
# window of another program over the lower half of where it opens:
#   A  switch off: the pointer opens the fence behind the window (as in 0.5.6)
#   B  switch on: it opens in front of the window, the window keeps the keyboard; when the pointer leaves it
#      rolls up and is behind the window again, out of the always-on-top band
#   C  switch on, 点击展开: the pointer alone opens and raises nothing
#   F  a window that fills the screen is in front: the pointer does not reach the rolled fence, nothing opens
#   E  (--var Part=E, manual: pf must be an administrator whom UAC does not ask, uac.sh admin-on <box>) the
#      window over the fence runs as administrator: the fence opens in front of it too (that window is
#      shown without the keyboard: the steps' pointer does not arrive while it has the keyboard)
# --var Scale=150 runs at 150 % (free-placement.sh --part ABCF --steps hover-front-any.ps1 --var Scale=150);
# --var Dark=1 the dark look; --var Style=liquidGlass the glass look. Release build.
# On 0.5.6 three checks of B fail (the key is taken and does nothing there).
if (-not $Scale) { $Scale = 100 }
if (-not $Part) { $Part = 'ABCF' }
$Q = [int]$Scale / 100
function S($v) { return [int]($v * $Q) }
function FWin($t) { return [G]::FindWindowW('PecoFence.Fence', $t) }
function SaveCrop($name, $x, $y, $w, $h) { $b = Crop $name $x $y $w $h; $b.Dispose() }
Add-Type -AssemblyName System.Windows.Forms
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
function HoverState($label, $x, $y, $cover) {
  $f = FWin '抽屉'
  $r = Rect $f
  $top = [W]::RootClassAt($x, $y)
  $tm = [Zd]::Topmost($f)
  $fg = ([G]::GetForegroundWindow() -eq $cover)
  Log "$label | fence $($r.T)..$($r.B) topmost=$tm | window at ($x,$y)=$top | the other window has the keyboard=$fg"
  return [pscustomobject]@{ Bottom = $r.B; Top = $top; Topmost = $tm; Fg = $fg }
}
# A window of another program, a WinForms one of a PowerShell of its own: $how is '' or 'elevated'.
function Cover($title, $x, $y, $w, $h, $how = '', $border = 'Sizable') {
  $code = @'
Add-Type -AssemblyName System.Windows.Forms; $f = New-Object System.Windows.Forms.Form; $f.Text = 'TITLE'; $f.FormBorderStyle = 'BORDER'; $f.StartPosition = 'Manual'; $f.Location = New-Object System.Drawing.Point(PX, PY); $f.Size = New-Object System.Drawing.Size(PW, PH); $f.BackColor = [System.Drawing.Color]::FromArgb(40,90,160); $l = New-Object System.Windows.Forms.Label; $l.Text = 'TITLE'; $l.ForeColor = [System.Drawing.Color]::White; $l.AutoSize = $true; $l.Font = New-Object System.Drawing.Font('Segoe UI', 14); $l.Location = New-Object System.Drawing.Point(20, 150); $f.Controls.Add($l); SHOWIT
'@
  # That PowerShell does not know the screen's scale: Windows multiplies its window's place and size by it.
  # 'quiet': shown without taking the keyboard (the steps' own pointer does not arrive while an administrator's
  # window has it: Windows keeps a program's made-up input from a window of higher rights).
  $show = if ($how -eq 'elevated') { 'Add-Type -Name U -Namespace W -MemberDefinition ''[DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int c);''; $f.Add_FormClosed({ [System.Windows.Forms.Application]::Exit() }); [W.U]::ShowWindow($f.Handle, 4) | Out-Null; [W.U]::ShowWindow($f.Handle, 4) | Out-Null; [System.Windows.Forms.Application]::Run()' } else { '$f.Add_Shown({ $f.Activate() }); [System.Windows.Forms.Application]::Run($f)' }
  $code = $code.Replace('SHOWIT', $show)
  $code = $code.Replace('TITLE', $title).Replace('BORDER', $border).Replace('PX', "$([int]($x / $Q))").Replace('PY', "$([int]($y / $Q))").Replace('PW', "$([int]($w / $Q))").Replace('PH', "$([int]($h / $Q))")
  $enc = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($code))
  # The console hides itself (PowerShell's own -WindowStyle): hidden by Start-Process, the form would start hidden too.
  $ps = '-NoProfile', '-WindowStyle', 'Hidden', '-EncodedCommand', $enc
  # The administrator's PowerShell starts hidden, so that its console never has the keyboard; its form shows itself
  # (twice: Windows takes a hidden program's first show as hidden).
  if ($how -eq 'elevated') { Start-Process powershell.exe -Verb RunAs -WindowStyle Hidden -ArgumentList $ps | Out-Null } else { Start-Process powershell.exe -ArgumentList $ps | Out-Null }
  $h = [IntPtr]::Zero
  for ($i = 0; $i -lt 60 -and ($h -eq [IntPtr]::Zero -or -not [G]::IsWindowVisible($h)); $i++) { Start-Sleep -Milliseconds 200; $h = [G]::FindWindowW([NullString]::Value, $title) }
  Start-Sleep -Milliseconds 600
  return $h
}
function CloseCover($h) { if ($h -ne [IntPtr]::Zero) { [L]::PostMessageW($h, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null; Start-Sleep -Milliseconds 500 } }
function Hover() { [G]::MoveTo($script:Hx, $script:Hy); Start-Sleep -Milliseconds 300; [G]::MoveTo($script:Hx + 2, $script:Hy); Start-Sleep -Milliseconds 1700 }
function Leave() { ParkMouse (S 1300) (S 820); Start-Sleep -Milliseconds 1700 }
trap { PfTrap $_; continue }

Case 'setup'
CloseWindows
if ($Scale -ne 100) {
  Set-Content C:\pf\resize-want.txt "$(S 1600)x$(S 900)@$Scale" -Encoding ASCII
  for ($k = 0; $k -lt 150 -and (Test-Path C:\pf\resize-want.txt); $k++) { Start-Sleep -Seconds 1 }
  Start-Sleep -Seconds 3
}
$AnimWas = [Anim]::Get(); [Anim]::Set($true)
[G]::SystemParametersInfoW(0x25, 1, [NullString]::Value, 3) | Out-Null
GreyWallpaper
. C:\pf\kit\rec.ps1
PfStart -Script (DumpScript) -Lang 'zh-CN'
Start-Sleep -Seconds 3
Pf settings set theme $(if ($Dark -eq '1') { 'dark' } else { 'light' }) | Out-Null
if ($Style) { Pf settings set themeStyle $Style | Out-Null }
ClearFences | Out-Null
Pf fence set inbox desktopLayout false | Out-Null
Pf fence move inbox --x (S 1300) --y (S 520) | Out-Null
Pf fence resize inbox --w (S 260) --h (S 260) | Out-Null
Pf fence create --title 抽屉 --rect "$(S 600),$(S 260),$(S 320),$(S 240)" | Out-Null
Start-Sleep -Seconds 1
foreach ($n in '季度报告.docx', '预算表.xlsx', '照片 2026.jpg', '会议记录', '设计稿.png', '合同.pdf') { DeskFile $n | Out-Null }
Start-Sleep -Seconds 2
foreach ($n in '季度报告.docx', '预算表.xlsx', '照片 2026.jpg', '会议记录', '设计稿.png', '合同.pdf') { Pf item move $n --to 抽屉 2>$null | Out-Null }
ParkMouse (S 1300) (S 820)
Pf fence roll 抽屉 | Out-Null; Start-Sleep -Milliseconds 1500
$r = Rect (FWin '抽屉')
Check 'setup: the fence stands rolled up in the middle of the screen, not at its top edge' ($r.T -ge (S 200) -and ($r.B - $r.T) -lt (S 60)) "top $($r.T), height $($r.B - $r.T)"
$hasProp = "$((PfJson fence get 抽屉) | ConvertTo-Json -Depth 3)" -match 'raiseOnHover'
$script:Hx = $r.L + (S 100); $script:Hy = $r.T + (S 18)
# The probe: a point of the open fence that the other window covers.
$px = $r.L + (S 100); $py = $r.T + (S 150)
$cx = $r.L - (S 90); $cy = $r.T - (S 30); $cw = S 520; $ch = S 420

if ($Part -match 'A|B|C') {
  $h = Cover 'An ordinary window' ($r.L - (S 60)) ($r.T + (S 70)) (S 460) (S 300)
  $cls = [L]::Cls($h)
  [G]::Click($r.L + (S 300), $r.T + (S 300)); Start-Sleep -Milliseconds 400
  Leave
  Check 'setup: the other window is there, over the lower half of where the fence opens, with the keyboard' ($h -ne [IntPtr]::Zero -and [W]::RootClassAt($px, $py) -eq $cls -and [G]::GetForegroundWindow() -eq $h) "hwnd=$h at the probe=$([W]::RootClassAt($px, $py)) in front: $(Fg)"
}

if ($Part -match 'A') {
  Case 'A switch off: the fence opens behind the window'
  if ($hasProp) { Pf fence set 抽屉 raiseOnHover false | Out-Null }
  RecStart 'any-off' -X $cx -Y $cy -W $cw -H $ch -Fps 20
  RecMark '指针移到收起的栅栏上'
  Hover
  $s = HoverState 'off, hovering' $px $py $h
  Check 'A the fence opens and stays behind the window, which keeps the keyboard' ($s.Bottom -gt $py -and $s.Top -eq $cls -and -not $s.Topmost -and $s.Fg) "bottom=$($s.Bottom) at point=$($s.Top) topmost=$($s.Topmost) fg=$($s.Fg)"
  SaveCrop 'any-off' $cx $cy $cw $ch
  RecMark '指针移开'
  Leave
  RecStop
}

if ($Part -match 'B') {
  Case 'B switch on: the fence opens in front of the window and goes back under it'
  Pf fence set 抽屉 raiseOnHover true | Out-Null
  $raises = LogCount 'fence raised above the windows for a hover'
  RecStart 'any-on' -X $cx -Y $cy -W $cw -H $ch -Fps 20
  RecMark '指针移到收起的栅栏上'
  Hover
  $s = HoverState 'on, hovering' $px $py $h
  Check 'B the fence opens in front of the window' ($s.Bottom -gt $py -and $s.Top -eq 'PecoFence.Fence') "bottom=$($s.Bottom) at point=$($s.Top) topmost=$($s.Topmost)"
  Check 'B it is always on top while the pointer holds it open, and the log says so' ($s.Topmost -and (LogCount 'fence raised above the windows for a hover') -gt $raises) "topmost=$($s.Topmost) raise lines $raises -> $(LogCount 'fence raised above the windows for a hover')"
  Check 'B the window keeps the keyboard' $s.Fg "$(Fg)"
  SaveCrop 'any-on' $cx $cy $cw $ch
  RecMark '指针移开'
  Leave
  RecStop
  $s = HoverState 'on, pointer left' $px $py $h
  Check 'B after the pointer left the fence is rolled up, no longer always on top, and the window covers the place again' ($s.Bottom -lt $py -and -not $s.Topmost -and $s.Top -eq $cls) "bottom=$($s.Bottom) topmost=$($s.Topmost) at point=$($s.Top)"
  # A second time, and an icon of the raised fence takes a click.
  Hover
  $pt = ItemPt '抽屉' '会议记录'
  if ($pt) { [G]::Click($pt[0], $pt[1]); Start-Sleep -Milliseconds 500 }
  $sel = (PfJson item list --fence 抽屉 | Where-Object { $_.selected }).name
  $s = HoverState 'on, a second hover, an icon clicked' $px $py $h
  Check 'B a second hover raises it again, and it stays in front after a click on an icon in it' ([bool]$pt -and $s.Top -eq 'PecoFence.Fence' -and $s.Topmost -and $s.Bottom -gt $py) "icon point=$($pt -join ',') at point=$($s.Top) topmost=$($s.Topmost) bottom=$($s.Bottom) selected=$sel"
  Leave
  [G]::Click($r.L + (S 300), $r.T + (S 300)); Start-Sleep -Milliseconds 400
  Leave
}

if ($Part -match 'C') {
  Case 'C switch on, 点击展开: the pointer alone opens and raises nothing'
  Pf fence set 抽屉 raiseOnHover true | Out-Null
  Pf settings set rollUp.clickToExpand true | Out-Null
  Hover
  $s = HoverState 'on, click to expand, hovering' $px $py $h
  Check 'C the pointer alone neither opens nor raises the fence' ($s.Bottom -lt $py -and -not $s.Topmost) "bottom=$($s.Bottom) topmost=$($s.Topmost)"
  Leave
  Pf settings set rollUp.clickToExpand false | Out-Null
}
if ($Part -match 'A|B|C') { CloseCover $h }

if ($Part -match 'F') {
  Case 'F a window that fills the screen is in front'
  Pf fence set 抽屉 raiseOnHover true | Out-Null
  $scr = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
  $full = Cover 'A window that fills the screen' 0 0 $scr.Width $scr.Height '' 'None'
  Start-Sleep -Milliseconds 800
  $fcls = [L]::Cls($full)
  Hover
  $s = HoverState 'a window fills the screen, the pointer is where the rolled fence is' $script:Hx $script:Hy $full
  Check 'F the pointer does not reach the rolled fence: nothing opens, nothing is raised' ($s.Top -eq $fcls -and $s.Bottom -lt $py -and -not $s.Topmost) "at point=$($s.Top) bottom=$($s.Bottom) topmost=$($s.Topmost)"
  Leave
  CloseCover $full
}

if ($Part -match 'E') {
  Case 'E the window over the fence runs as administrator'
  Pf fence set 抽屉 raiseOnHover true | Out-Null
  $eh = Cover 'A window run as administrator' ($r.L - (S 60)) ($r.T + (S 70)) (S 460) (S 300) 'elevated'
  $ecls = [L]::Cls($eh)
  Start-Sleep -Milliseconds 800
  Log "administrator's window hwnd=$eh; in front: $(Fg)"
  Hover
  $s = HoverState 'administrator''s window, hovering' $px $py $eh
  Log ("windows from the front to the back while hovering:" + [char]10 + [Zd]::Dump(30, $true))
  SaveCrop 'any-elevated-on' $cx $cy $cw $ch
  # A window of higher rights takes no message that pf posts: that is how the steps know it is one.
  $higher = -not [L]::PostMessageW($eh, 0x0401, [IntPtr]::Zero, [IntPtr]::Zero)
  Check 'E the fence opens in front of the administrator''s window' ($eh -ne [IntPtr]::Zero -and $higher -and $s.Bottom -gt $py -and $s.Top -eq 'PecoFence.Fence' -and $s.Topmost) "hwnd=$eh of higher rights=$higher bottom=$($s.Bottom) at point=$($s.Top) topmost=$($s.Topmost)"
  Leave
  $s = HoverState 'administrator''s window, pointer left' $px $py $eh
  Check 'E after the pointer left the fence is rolled up, no longer always on top, and that window covers the place' ($s.Bottom -lt $py -and -not $s.Topmost -and $s.Top -eq $ecls) "bottom=$($s.Bottom) topmost=$($s.Topmost) at point=$($s.Top)"
  SaveCrop 'any-elevated-left' $cx $cy $cw $ch
}

Case 'end'
[Anim]::Set($AnimWas)
if (PfAlive) { PfQuit }
if ($Scale -ne 100) {
  Set-Content C:\pf\resize-want.txt '1600x900' -Encoding ASCII
  for ($k = 0; $k -lt 150 -and (Test-Path C:\pf\resize-want.txt); $k++) { Start-Sleep -Seconds 1 }
}
