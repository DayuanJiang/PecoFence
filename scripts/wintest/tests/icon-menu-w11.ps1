# The menu of an icon in Windows 11's look (菜单样式 Windows 11): its button row and what it
# shares with every menu. The buttons are items of a Windows menu that has one command per line:
# each has a part of the row's height for its place and draws its button over the whole height,
# and PecoFence takes the pointer and the arrow keys to the button the eye sees (menu_w11.rs).
# Checked, by mouse, touch and pen: the button under the pointer is the highlighted one at every
# height of the row; a press on its icon and on its label runs its own command and no other
# (剪切 and 复制 by the clipboard, 重命名 by the name box, 删除 by the file); a press let go
# elsewhere, Esc and a click beside the menu run none; with a submenu open the row still answers;
# the letters, the arrow keys, Enter; the icons are File Explorer's own; the row is at the bottom of a menu that comes up over the
# icon; the Recycle Bin has no buttons and a folder no Share; more rows than the screen is tall and
# a screen reader get plain rows; no row of the compact menu is missing.
trap { PfTrap $_; continue }
Add-Type @'
using System; using System.Runtime.InteropServices; using System.Threading;
public static class Ptr {
  [StructLayout(LayoutKind.Sequential)] public struct POINT { public int x, y; }
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int l, t, r, b; }
  [StructLayout(LayoutKind.Sequential)] public struct POINTER_INFO { public uint pointerType, pointerId, frameId, pointerFlags; public IntPtr sourceDevice, hwndTarget; public POINT ptPixelLocation, ptHimetricLocation, ptPixelLocationRaw, ptHimetricLocationRaw; public uint dwTime, historyCount; public int InputData; public uint dwKeyStates; public ulong PerformanceCount; public int ButtonChangeType; }
  [StructLayout(LayoutKind.Sequential)] public struct POINTER_TOUCH_INFO { public POINTER_INFO pointerInfo; public uint touchFlags, touchMask; public RECT rcContact, rcContactRaw; public uint orientation, pressure; }
  [StructLayout(LayoutKind.Sequential)] public struct POINTER_PEN_INFO { public POINTER_INFO pointerInfo; public uint penFlags, penMask, pressure, rotation; public int tiltX, tiltY; }
  [StructLayout(LayoutKind.Explicit)] public struct POINTER_TYPE_INFO { [FieldOffset(0)] public uint type; [FieldOffset(8)] public POINTER_TOUCH_INFO touchInfo; [FieldOffset(8)] public POINTER_PEN_INFO penInfo; }
  [DllImport("user32.dll", SetLastError = true)] static extern bool InitializeTouchInjection(uint maxCount, uint mode);
  [DllImport("user32.dll", SetLastError = true)] static extern bool InjectTouchInput(uint count, [In] POINTER_TOUCH_INFO[] contacts);
  [DllImport("user32.dll", SetLastError = true)] static extern IntPtr CreateSyntheticPointerDevice(uint type, uint maxCount, uint mode);
  [DllImport("user32.dll", SetLastError = true)] static extern bool InjectSyntheticPointerInput(IntPtr device, [In] POINTER_TYPE_INFO[] info, uint count);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindowExW(IntPtr p, IntPtr a, string c, string t);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern IntPtr SendMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] static extern uint GetMenuItemID(IntPtr m, int pos);
  [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] static extern void mouse_event(uint f, int dx, int dy, uint d, UIntPtr e);
  [DllImport("user32.dll")] static extern void keybd_event(byte v, byte s, uint f, UIntPtr e);
  static bool Up() { IntPtr h = IntPtr.Zero; while ((h = FindWindowExW(IntPtr.Zero, h, "#32768", null)) != IntPtr.Zero) if (IsWindowVisible(h)) return true; return false; }
  static bool Wait(bool up, int ms) { for (int t = 0; t < ms; t += 5) { if (Up() == up) return true; Thread.Sleep(5); } return false; }
  // The command of the item at a position of an open menu.
  public static uint Id(IntPtr menu, int pos) { return GetMenuItemID(SendMessageW(menu, 0x1E1, IntPtr.Zero, IntPtr.Zero), pos); }
  // Opens the menu of the icon at ix, iy once for each point and presses there, by a finger or the mouse; Esc where that left the menu open. How often it did, or -1: no menu came.
  public static int Each(int ix, int iy, int[] xs, int[] ys, bool finger) {
    int left = 0;
    for (int i = 0; i < xs.Length; i++) {
      SetCursorPos(ix, iy); mouse_event(1, 1, 0, 0, UIntPtr.Zero); mouse_event(1, -1, 0, 0, UIntPtr.Zero); Thread.Sleep(15); mouse_event(8, 0, 0, 0, UIntPtr.Zero); Thread.Sleep(10); mouse_event(16, 0, 0, 0, UIntPtr.Zero);
      if (!Wait(true, 5000)) return -1;
      Thread.Sleep(50);
      if (finger) { string e = Press(false, xs[i], ys[i], 0); if (e != "") throw new Exception(e); }
      else { SetCursorPos(xs[i], ys[i]); mouse_event(1, 1, 0, 0, UIntPtr.Zero); mouse_event(1, -1, 0, 0, UIntPtr.Zero); Thread.Sleep(20); mouse_event(2, 0, 0, 0, UIntPtr.Zero); Thread.Sleep(30); mouse_event(4, 0, 0, 0, UIntPtr.Zero); }
      if (!Wait(false, 1500)) { left++; keybd_event(0x1B, 0, 0, UIntPtr.Zero); keybd_event(0x1B, 0, 2, UIntPtr.Zero); Wait(false, 2000); }
      Thread.Sleep(20);
    }
    return left;
  }
  static bool touchReady; static IntPtr pen;
  const uint INRANGE = 0x2, INCONTACT = 0x4, DOWN = 0x10000, UPDATE = 0x20000, UP = 0x40000;
  static string Touch(int x, int y, uint flags) {
    if (!touchReady) { if (!InitializeTouchInjection(1, 1)) return "InitializeTouchInjection failed: " + Marshal.GetLastWin32Error(); touchReady = true; }
    var c = new POINTER_TOUCH_INFO[1];
    c[0].pointerInfo.pointerType = 2; c[0].pointerInfo.pointerId = 0; c[0].pointerInfo.pointerFlags = flags;
    c[0].pointerInfo.ptPixelLocation.x = x; c[0].pointerInfo.ptPixelLocation.y = y;
    c[0].touchMask = 7; c[0].orientation = 90; c[0].pressure = 32000;
    c[0].rcContact.l = x - 2; c[0].rcContact.r = x + 2; c[0].rcContact.t = y - 2; c[0].rcContact.b = y + 2;
    return InjectTouchInput(1, c) ? "" : "InjectTouchInput failed: " + Marshal.GetLastWin32Error();
  }
  static string Pen(int x, int y, uint flags) {
    if (pen == IntPtr.Zero) { pen = CreateSyntheticPointerDevice(3, 1, 1); if (pen == IntPtr.Zero) return "CreateSyntheticPointerDevice failed: " + Marshal.GetLastWin32Error(); }
    var c = new POINTER_TYPE_INFO[1];
    c[0].type = 3;
    c[0].penInfo.pointerInfo.pointerType = 3; c[0].penInfo.pointerInfo.pointerFlags = flags;
    c[0].penInfo.pointerInfo.ptPixelLocation.x = x; c[0].penInfo.pointerInfo.ptPixelLocation.y = y;
    c[0].penInfo.penMask = 1; c[0].penInfo.pressure = (flags & INCONTACT) != 0 ? 512u : 0u;
    return InjectSyntheticPointerInput(pen, c, 1) ? "" : "InjectSyntheticPointerInput failed: " + Marshal.GetLastWin32Error();
  }
  [StructLayout(LayoutKind.Sequential)] struct INPUT { public uint type, pad; public int dx, dy; public uint data, flags, time; public IntPtr extra; }
  [DllImport("user32.dll")] static extern uint SendInput(uint n, INPUT[] i, int size);
  [DllImport("user32.dll")] static extern int GetSystemMetrics(int i);
  static INPUT To(int x, int y) { int w = GetSystemMetrics(0), h = GetSystemMetrics(1); return new INPUT { type = 0, dx = (int)Math.Ceiling(x * 65535.0 / (w - 1)), dy = (int)Math.Ceiling(y * 65535.0 / (h - 1)), flags = 0x8001 }; }
  // A click at x, y as UI Automation sends it: in one go, and back to where the pointer was.
  public static void Invoke(int x, int y, int bx, int by) { SendInput(4, new INPUT[] { To(x, y), new INPUT { flags = 2 }, new INPUT { flags = 4 }, To(bx, by) }, Marshal.SizeOf(typeof(INPUT))); }
  // A press at x, y held for ms and let go, by a finger (pen = false) or a pen; "" or the first error.
  public static string Press(bool pen, int x, int y, int ms) {
    Func<uint, string> send = f => pen ? Pen(x, y, f) : Touch(x, y, f);
    if (pen) { string h = send(INRANGE | UPDATE); if (h != "") return h; Thread.Sleep(60); }
    string e = send(DOWN | INRANGE | INCONTACT); if (e != "") return e;
    for (int t = 0; t < ms; t += 50) { Thread.Sleep(50); e = send(UPDATE | INRANGE | INCONTACT); if (e != "") return e; }
    e = send(pen ? (UP | INRANGE) : UP); if (e != "") return e;
    if (pen) { Thread.Sleep(40); send(UPDATE); }
    return "";
  }
}
'@

function Hil($m) { return ((@(MenuRows $m) | Where-Object { $_.state -band 0x80 } | ForEach-Object { ($_.text -split ' ~ ')[0] }) -join '|') }
# The buttons of the open menu: the first or last items, each lower than any row is.
function Buttons($m) {
  $rows = @(MenuRows $m); $tall = @($rows | Where-Object { $_.text -match '^Open' }) | Select-Object -First 1
  $b = @($rows | Where-Object { $_.text -and ($_.B - $_.T) -lt 0.7 * ($tall.B - $tall.T) })
  if (-not $b.Count) { return @() }
  $top = ($b | ForEach-Object { $_.T } | Measure-Object -Minimum).Minimum; $bottom = ($b | ForEach-Object { $_.B } | Measure-Object -Maximum).Maximum
  $w = $b[0].R - $b[0].L; $i = 0
  return @($b | ForEach-Object { [pscustomobject]@{ name = ($_.text -split ' ~ ')[0]; L = [int]($_.L + $w * $i / $b.Count); R = [int]($_.L + $w * ++$i / $b.Count); T = $top; B = $bottom } })
}
# ItemPt reckons in px at 100 %: below the fence's top the places grow with the scale.
$Z = if ($Scale) { [double]$Scale / 100 } else { 1.0 }
function Pt($name) { $p = ItemPt BM $name; if ($Z -ne 1) { $top = (FenceGet BM).windowRect.y; $p = @($p[0], [int]($top + ($p[1] - $top) * $Z)) }; return $p }
function OpenOn($name) { CloseMenus; $p = Pt $name; [G]::RClick($p[0], $p[1]); $m = MenuWin 8; Start-Sleep -Milliseconds 500; return $m }
function FenceTo($x, $y) { Pf fence move BM --rect "$([int]($x * $Z)),$([int]($y * $Z)),$([int](460 * $Z)),$([int](300 * $Z))" | Out-Null; Start-Sleep -Seconds 1 }
# The last menu's lines: whether it had room for buttons, and its look.
function Look() { $l = @(PfLogAll); return "$($l | Where-Object { $_ -match 'popup menu: its row of buttons' } | Select-Object -Last 1) $($l | Where-Object { $_ -match 'popup menu look' } | Select-Object -Last 1)" }
function Put($name) { Set-Content -LiteralPath (Join-Path $PfDesk $name) 'x'; for ($i = 0; $i -lt 40; $i++) { $l = @(@(PfJson item list) | Where-Object { $_.fileName -eq $name }); if ($l.Count) { break }; Start-Sleep -Milliseconds 200 }; Pf item move (Join-Path $PfDesk $name) --to BM | Out-Null; Start-Sleep -Milliseconds 600 }
# A press on the button by a device at a part of its height; what it did.
function PressOn($dev, $name, $part) {
  $m = OpenOn 'report.docx'
  $b = @(Buttons $m | Where-Object { $_.name -eq $name }) | Select-Object -First 1
  if (-not $b) { return "no button $name in $(MenuTexts $m)" }
  $x = [int](($b.L + $b.R) / 2) + 9; $y = [int]($b.T + ($b.B - $b.T) * $part)
  [Windows.Forms.Clipboard]::Clear()
  switch ($dev) {
    'mouse' { [G]::Click($x, $y) }
    'touch' { $e = [Ptr]::Press($false, $x, $y, 60); if ($e) { return $e } }
    'pen' { $e = [Ptr]::Press($true, $x, $y, 60); if ($e) { return $e } }
  }
  Start-Sleep -Milliseconds 900
  $did = @()
  $effect = ClipEffect; if ($effect -eq 2) { $did += 'Cut' } elseif ($effect -ge 0) { $did += 'Copy' }
  if (@([W]::Tops('#32768')).Count) { $did += 'the menu is still open'; CloseMenus }
  if ((WaitWin 'PecoFence.Rename' 1) -ne [IntPtr]::Zero) { $did += 'Rename'; [G]::Press(0x1B); Start-Sleep -Milliseconds 400 }
  if (-not (Test-Path (Join-Path $PfDesk 'report.docx'))) { $did += 'Delete'; Put 'report.docx' }
  return ($did -join ' and ')
}

Case 'setup'
if ($Z -ne 1) {
  Set-Content C:\pf\resize-want.txt "$([int](1600 * $Z))x$([int](900 * $Z))@$Scale" -Encoding ASCII
  for ($k = 0; $k -lt 150 -and (Test-Path C:\pf\resize-want.txt); $k++) { Start-Sleep -Seconds 1 }
  Start-Sleep -Seconds 10
  Check "the desktop is at $Scale % (tests/free-placement.sh answers the request: a suite line of the kind resize)" ([G]::GetSystemMetrics(0) -eq [int](1600 * $Z)) "screen $([G]::GetSystemMetrics(0))x$([G]::GetSystemMetrics(1))"
}
foreach ($n in 'report.docx', 'photo.png') { Set-Content -LiteralPath (Join-Path $PfDesk $n) 'x' }
New-Item -ItemType Directory -Force (Join-Path $PfDesk 'project') | Out-Null
if ($Columns) { $env:PECOFENCE_TEST_MENU_DRY = '1' }
PfStart
Remove-Item Env:\PECOFENCE_TEST_MENU_DRY -ErrorAction SilentlyContinue
Pf settings set featureTips false | Out-Null
ClearFences | Out-Null
Pf fence create --title BM --rect '300,120,460,300' | Out-Null
FenceTo 300 120
Pf item move @('report.docx', 'photo.png', 'project' | ForEach-Object { Join-Path $PfDesk $_ }) --to BM | Out-Null
$null = PfWaitLog 'shell menu prewarmed|shell menu prewarm failed|shell menu not prewarmed' 60
$compact = @{}
foreach ($style in 'compact', 'windows11') {
  CloseMenus
  Pf settings set menuStyle $style | Out-Null; Start-Sleep -Milliseconds 400
  foreach ($n in 'report.docx', 'project') {
    $m = OpenOn $n; Start-Sleep -Milliseconds 500; Shot "$style-$($n -replace '\W', '')"
    $t = @(MenuRows $m | Where-Object { $_.text } | ForEach-Object { (($_.text -split ' ~ ')[0] -replace '\W+$', '') } | Sort-Object)
    if ($style -eq 'compact') { $compact[$n] = $t; continue }
    Check "every row of the compact menu of $n is in it" (-not @(Compare-Object $compact[$n] $t).Count) "compact: $($compact[$n] -join '|') ;; windows11: $($t -join '|')"
    $b = (@(Buttons $m) | ForEach-Object { $_.name }) -join '|'
    Check "the buttons of $n" ($b -eq $(if ($n -eq 'project') { 'Cut|Copy|Rename|Delete' } else { 'Cut|Copy|Rename|Share|Delete' })) $b
  }
}

# A menu comes up beside the pointer, at every edge and corner of the screen: where there is no room at the right Windows slid it under the pointer, onto Delete. Two right clicks, the second a little beside the first, run nothing.
function Commands() { return @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'popup menu closed cmd=' } | ForEach-Object { if ($_ -match 'cmd=(\d+)') { [int]$Matches[1] } }) }
Case 'at the edges and in the corners of the screen'
Pf item move @('photo.png', 'project' | ForEach-Object { Join-Path $PfDesk $_ }) --to inbox | Out-Null; Start-Sleep -Seconds 1
$sw = [G]::GetSystemMetrics(0); $wa = [Windows.Forms.Screen]::PrimaryScreen.WorkingArea; $fw = [int](120 * $Z); $fh = [int](150 * $Z); $bad = @(); $said = @()
foreach ($e in @('top left', 0, 0), @('top', ([int]($sw / 2)), 0), @('top right', ($sw - $fw), 0), @('right', ($sw - $fw), ([int]($wa.Bottom * 0.4))), @('bottom right', ($sw - $fw), ($wa.Bottom - $fh)), @('bottom', ([int]($sw / 2)), ($wa.Bottom - $fh)), @('bottom left', 0, ($wa.Bottom - $fh)), @('left', 0, ([int]($wa.Bottom * 0.4)))) {
  Pf fence move BM --rect "$($e[1]),$($e[2]),$fw,$fh" | Out-Null; Start-Sleep -Milliseconds 700
  $p = Pt 'report.docx'
  foreach ($off in 0, 30) {
    # Also a little nearer to the edge, on the icon's name side.
    $q = @([int]($p[0] + $(if ($e[0] -match 'right') { $off * $Z } elseif ($e[0] -match 'left') { -$off * $Z } else { 0 })), $p[1])
    CloseMenus; [G]::RClick($q[0], $q[1]); $m = MenuWin 8; Start-Sleep -Milliseconds 350; $r = Rect $m; $b = @(Buttons $m)
    # Where the pointer really is: the click's place is rounded on its way.
    $q = @([Windows.Forms.Cursor]::Position.X, [Windows.Forms.Cursor]::Position.Y)
    $in = $q[0] -ge $r.L -and $q[0] -lt $r.R -and $q[1] -ge $r.T -and $q[1] -lt $r.B
    $near = if ($b.Count) { [math]::Min([math]::Abs($b[0].T - $q[1]), [math]::Abs($b[0].B - $q[1])) } else { -1 }
    $mid = ($r.T + $r.B) / 2; $right = ($q[1] -lt $mid) -eq ($b.Count -and $b[0].T -lt $mid)
    $said += "$($e[0])+$($off): pointer $($q -join ','), menu $($r.L),$($r.T),$($r.R),$($r.B), buttons $near away"
    if ($in -or $b.Count -ne 5 -or -not $right) { $bad += $said[-1] }
    if (-not $off) { Shot "edge-$($e[0] -replace ' ')" }
    CloseMenus; $n = @(Commands).Count
    [G]::RClick($q[0], $q[1]); Start-Sleep -Milliseconds 120; [G]::RClick($q[0] + $(if ($e[0] -match 'right') { -5 } else { 5 }), $q[1] + $(if ($e[0] -match 'bottom') { -5 } else { 5 })); Start-Sleep -Milliseconds 500; CloseMenus; Start-Sleep -Milliseconds 200
    $ran = @(Commands | Select-Object -Skip $n | Where-Object { $_ }); if ($ran.Count) { $bad += "$($e[0])+$($off): two right clicks ran $($ran -join ',')" }
  }
}
Log ($said -join ' ;; ')
Check 'the pointer is beside the menu, the buttons are at its end, and two right clicks run nothing' (-not $bad.Count -and (Test-Path (Join-Path $PfDesk 'report.docx'))) ($bad -join ' ;; ')
FenceTo 300 120; Pf item move @('photo.png', 'project' | ForEach-Object { Join-Path $PfDesk $_ }) --to BM | Out-Null; Start-Sleep -Seconds 1

# --var Columns=1 (a debug build: the menu's command is noted and not carried out): a finger on every column of
# pixels of the row, and the mouse on every fourth, with the row at the top and at the bottom of the menu. The
# button under the finger is the one between the lines in the picture of the row.
if ($Columns) {
  foreach ($place in 'top', 'bottom') {
    Case "every column of the row at the $place"
    if ($place -eq 'top') { FenceTo 300 120 } else { FenceTo 300 520 }
    $p = Pt 'report.docx'; $m = OpenOn 'report.docx'; [G]::MoveTo([int](1500 * $Z), [int](20 * $Z)); Start-Sleep -Milliseconds 500
    $b = @(Buttons $m); $rows = @(MenuRows $m | Where-Object { $_.text -match '^(Cut|Copy|Rename|Share|Delete)( ~|$)' }); $L = $rows[0].L; $R = $rows[0].R; $T = $b[0].T; $h = $b[0].B - $T
    $ids = @($rows | ForEach-Object { [Ptr]::Id($m, $_.i) })
    $g = [Px]::Grab($L, $T, $R - $L, $h); $line = @()
    for ($c = 0; $c -lt $R - $L; $c++) { $v = @(0.3, 0.5, 0.7 | ForEach-Object { $g.GetPixel($c, [int]($h * $_)).R }); if ($v[0] -eq $v[1] -and $v[1] -eq $v[2] -and $v[0] -lt 0xF0 -and $v[0] -gt 0xC0) { $line += $c } }
    $g.Dispose(); Shot "columns-$place"; CloseMenus
    # The last column of each line: a line two pixels wide is two of them side by side.
    $ends = @($line | Where-Object { $line -notcontains ($_ + 1) })
    Check "$($place): four lines between the five buttons" ($ends.Count -eq 4 -and $rows.Count -eq 5) "row $L to $R, $T to $($T + $h); lines at $($line -join ',')"
    foreach ($by in 'a finger', 'the mouse') {
      $step = if ($by -eq 'a finger') { 1 } else { 4 }
      $cols = @(for ($c = 0; $c -lt $R - $L; $c += $step) { $c }); $k = 0
      $ys = @($cols | ForEach-Object { $T + ($k++ * 7) % $h })
      $before = @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'popup menu closed cmd=' }).Count
      $left = [Ptr]::Each($p[0], $p[1], [int[]]@($cols | ForEach-Object { $L + $_ }), [int[]]$ys, $by -eq 'a finger')
      Start-Sleep 1
      $ran = @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'popup menu closed cmd=' } | Select-Object -Skip $before | ForEach-Object { if ($_ -match 'cmd=(\d+)') { [int]$Matches[1] } })
      $bad = @(); for ($k = 0; $k -lt $cols.Count; $k++) { $c = $cols[$k]; $want = $ids[@($ends | Where-Object { $_ -lt $c }).Count]; if ($ran[$k] -ne $want) { $bad += "column $c at height $($ys[$k] - $T): $($ran[$k]) for $want" } }
      Check "$($place): $by on $($cols.Count) columns runs the button that is seen there" ($ran.Count -eq $cols.Count -and $left -eq 0 -and -not $bad.Count) "menus $($ran.Count), left open $left, wrong $($bad.Count): $(($bad | Select-Object -First 8) -join '; '); commands $($ids -join ',')"
    }
  }
  if ($Z -ne 1) { Set-Content C:\pf\resize-want.txt '1600x900' -Encoding ASCII; for ($k = 0; $k -lt 150 -and (Test-Path C:\pf\resize-want.txt); $k++) { Start-Sleep -Seconds 1 }; Start-Sleep -Seconds 8 }
  return
}

Case 'the button under the pointer is the highlighted one'
$m = OpenOn 'report.docx'; $bad = @(); $n = 0
foreach ($b in Buttons $m) { foreach ($px in 0.05, 0.5, 0.95) { foreach ($py in 0.05, 0.3, 0.5, 0.75, 0.95) {
  [G]::MoveTo([int]($b.L + ($b.R - $b.L) * $px), [int]($b.T + ($b.B - $b.T) * $py)); Start-Sleep -Milliseconds 70; $n++
  $h = Hil $m; if ($h -ne $b.name) { $bad += "$($b.name) at $px,$py is '$h'" }
} } }
Check 'at every place of the row' ($n -eq 75 -and -not $bad.Count) "$n places; $($bad -join ' ;; ')"
# The columns are drawn from whole pixels: the first pixel of each is its button's.
$bad = @(); $b = @(Buttons $m); $item = @(MenuRows $m)[0]; $i = 0
foreach ($one in $b) { foreach ($off in 0, 1) { [G]::MoveTo([int]($item.L + [math]::Floor(($item.R - $item.L) * $i / $b.Count) + $off), $one.T + 20); Start-Sleep -Milliseconds 120; $h = Hil $m; if ($h -ne $one.name) { $bad += "$($one.name)+$off is '$h'" } }; $i++ }
Check 'at the first pixels of each button' (-not $bad.Count) "row $($item.L) to $($item.R); $($bad -join ' ;; ')"
$row = @(MenuRows $m | Where-Object { $_.text -match '^Move to fence' }) | Select-Object -First 1
[G]::MoveTo($row.L + 60, [int](($row.T + $row.B) / 2)); Start-Sleep -Milliseconds 300
Check 'and a row when the pointer goes on to it' ((Hil $m) -eq 'Move to fence') (Hil $m)
Start-Sleep -Milliseconds 900
$subs = @([W]::Tops('#32768')).Count
$b = @(Buttons $m)[1]; [G]::MoveTo([int](($b.L + $b.R) / 2) + 5, $b.T + 20); Start-Sleep -Milliseconds 700
Check 'with a submenu open the pointer comes back to a button: the submenu closes' ($subs -eq 2 -and @([W]::Tops('#32768')).Count -eq 1 -and (Hil $m) -eq 'Copy') "menus $subs then $(@([W]::Tops('#32768')).Count), highlighted '$(Hil $m)'"
Shot 'hover'
CloseMenus

Case 'a press runs the command of its button'
foreach ($dev in 'mouse', 'touch', 'pen') {
  foreach ($name in 'Cut', 'Copy', 'Rename', 'Delete') { foreach ($part in 0.3, 0.75) {
    $did = PressOn $dev $name $part
    Check "$dev on $name, $(if ($part -lt 0.5) { 'its icon' } else { 'its label' })" ($did -eq $name) "did: '$did'"
  } }
}

# The items lie one under the other, and the middle of each is in the middle of the row, on Rename: a finger or a pen that comes down there means Rename, at every height; so does the mouse.
foreach ($dev in 'touch', 'pen', 'mouse') {
  $did = @(); $m = OpenOn 'report.docx'; $five = @(MenuRows $m | Where-Object { $_.text -match '^(Cut|Copy|Rename|Share|Delete)( ~|$)' }); CloseMenus
  foreach ($r in $five) {
    $m = OpenOn 'report.docx'; [Windows.Forms.Clipboard]::Clear(); $at = @([int][math]::Floor(($r.L + $r.R) / 2), [int](($r.T + $r.B) / 2))
    $e = if ($dev -eq 'mouse') { [G]::Click($at[0], $at[1]) } else { [Ptr]::Press($dev -eq 'pen', $at[0], $at[1], 60) }; Start-Sleep -Milliseconds 900
    $one = @(); if ($e) { $one += $e }; if ((ClipEffect) -ge 0) { $one += "effect $(ClipEffect)" }
    if ((WaitWin 'PecoFence.Rename' 1) -ne [IntPtr]::Zero) { $one += 'Rename'; [G]::Press(0x1B); Start-Sleep -Milliseconds 400 }
    if (-not (Test-Path (Join-Path $PfDesk 'report.docx'))) { $one += 'Delete'; Put 'report.docx' }
    $did += $one -join ' and '
  }
  Check "$dev in the middle of the button Rename, at five heights" (($did -join ',') -eq 'Rename,Rename,Rename,Rename,Rename') ($did -join ',')
}
# Windows' UI Automation (a screen reader, voice control) invokes an item with a click in the middle of its place, sent in one go: there, down, up and back. That click means the item, wherever the pointer rests; the same place under a hand is Rename.
foreach ($name in 'Cut', 'Delete') { foreach ($rest in 'away', 'on Rename', 'on Delete') {
  $m = OpenOn 'report.docx'; $r = @(MenuRows $m | Where-Object { $_.text -match "^$name" }) | Select-Object -First 1; $b = @(Buttons $m); [Windows.Forms.Clipboard]::Clear()
  $at = switch ($rest) { 'away' { @([int](1300 * $Z), [int](700 * $Z)) } 'on Rename' { @(($b[2].L + 12), ($b[2].T + 9)) } default { @(($b[-1].L + 12), ($b[-1].T + 9)) } }
  [G]::MoveTo($at[0], $at[1]); Start-Sleep -Milliseconds 300
  [Ptr]::Invoke([int][math]::Floor(($r.L + $r.R) / 2), [int][math]::Floor(($r.T + $r.B) / 2), $at[0], $at[1]); Start-Sleep -Milliseconds 900
  $box = (WaitWin 'PecoFence.Rename' 1) -ne [IntPtr]::Zero; if ($box) { [G]::Press(0x1B); Start-Sleep -Milliseconds 400 }
  $gone = -not (Test-Path (Join-Path $PfDesk 'report.docx')); if ($gone) { Put 'report.docx' }
  Check "the item $name invoked, the pointer $rest" (-not $box -and $(if ($name -eq 'Cut') { (ClipEffect) -eq 2 } else { $gone })) "item $($r.L),$($r.T),$($r.R),$($r.B); effect $(ClipEffect), deleted $gone, name box $box"
} }

Case 'what runs nothing'
# The right button chooses a row and no button: where the menu has no room at its right the pointer is on Delete when it opens, and two quick right clicks deleted the file.
$m = OpenOn 'report.docx'; [Windows.Forms.Clipboard]::Clear()
foreach ($b in Buttons $m) { [G]::RClick([int](($b.L + $b.R) / 2) + 5, $b.T + 20); Start-Sleep -Milliseconds 150 }
Check 'the right button on each of them' ((ClipEffect) -eq -1 -and @([W]::Tops('#32768')).Count -eq 1 -and (WaitWin 'PecoFence.Rename' 1) -eq [IntPtr]::Zero -and (Test-Path (Join-Path $PfDesk 'report.docx'))) "effect $(ClipEffect), menus $(@([W]::Tops('#32768')).Count), file there $(Test-Path (Join-Path $PfDesk 'report.docx'))"
CloseMenus
Pf fence move BM --rect "$([G]::GetSystemMetrics(0) - [int](110 * $Z)),$([int](120 * $Z)),$([int](120 * $Z)),$([int](300 * $Z))" | Out-Null; Start-Sleep -Seconds 1
$p = Pt 'report.docx'; [G]::RClick($p[0], $p[1]); Start-Sleep -Milliseconds 160; [G]::RClick($p[0] + 4, $p[1] + 4); Start-Sleep -Milliseconds 700
$m = MenuWin 2; $r = if ($m -ne [IntPtr]::Zero) { Rect $m }; Shot 'right-edge'
Check 'two right clicks on an icon at the right edge of the screen' ((Test-Path (Join-Path $PfDesk 'report.docx')) -and (ClipEffect) -eq -1) "icon $($p -join ','), menu $($r.L),$($r.T),$($r.R),$($r.B)"
CloseMenus; if (-not (Test-Path (Join-Path $PfDesk 'report.docx'))) { Put 'report.docx' }; FenceTo 300 120
$m = OpenOn 'report.docx'; $b = @(Buttons $m); [Windows.Forms.Clipboard]::Clear()
[G]::MoveTo([int](($b[0].L + $b[0].R) / 2), $b[0].T + 20); Start-Sleep -Milliseconds 200; MDown; Start-Sleep -Milliseconds 100; [G]::MoveTo([int](($b[1].L + $b[1].R) / 2), $b[1].T + 20); Start-Sleep -Milliseconds 200; MUp; Start-Sleep -Milliseconds 500
Check 'a press on Cut let go on Copy' ((ClipEffect) -eq -1 -and @([W]::Tops('#32768')).Count -eq 1) "effect $(ClipEffect), menus $(@([W]::Tops('#32768')).Count)"
CloseMenus
$m = OpenOn 'report.docx'; [Windows.Forms.Clipboard]::Clear()
$b = @(Buttons $m)[0]; $r = Rect $m
[G]::MoveTo([int](($b.L + $b.R) / 2), $b.T + 20); Start-Sleep -Milliseconds 200; MDown; Start-Sleep -Milliseconds 100; [G]::MoveTo($r.R + 200, $r.T + 40); Start-Sleep -Milliseconds 200; MUp; Start-Sleep -Milliseconds 500
Check 'a press on Cut let go beside the menu' ((ClipEffect) -eq -1) "effect $(ClipEffect), menus $(@([W]::Tops('#32768')).Count)"
$m = OpenOn 'report.docx'; $b = @(Buttons $m)[1]; [G]::MoveTo([int](($b.L + $b.R) / 2) + 5, $b.T + 20); Start-Sleep -Milliseconds 200; [G]::Press(0x1B); Start-Sleep -Milliseconds 500
Check 'Esc over Copy' ((ClipEffect) -eq -1 -and -not @([W]::Tops('#32768')).Count) "effect $(ClipEffect)"

Case 'another program''s window over the buttons'
# A window in front of everything that takes no focus and does not answer: a tip or an overlay of a busy program.
$flag = "$PfRun\over.txt"; Remove-Item $flag -ErrorAction SilentlyContinue
@'
param($flag)
Add-Type -AssemblyName System.Windows.Forms
Add-Type 'using System; using System.Runtime.InteropServices; public static class O { [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr c); [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int w, int g, uint f); [DllImport("user32.dll")] public static extern int SetWindowLongW(IntPtr h, int i, int v); }'
[void][O]::SetProcessDpiAwarenessContext([IntPtr](-4)); $f = New-Object Windows.Forms.Form; $f.FormBorderStyle = 'None'; $f.ShowInTaskbar = $false; $f.BackColor = 'Orange'; $h = $f.Handle
[void][O]::SetWindowLongW($h, -20, 0x08000088)
while (-not (Test-Path $flag)) { Start-Sleep -Milliseconds 50 }
$p = (Get-Content $flag) -split ','
[void][O]::SetWindowPos($h, [IntPtr](-1), $p[0], $p[1], 60, 30, 0x50); Set-Content "$flag.up" x
# The thread sleeps on and answers nobody.
[Threading.Thread]::Sleep(12000)
'@ | Set-Content "$PfRun\over.ps1" -Encoding ASCII
$over = Start-Process powershell.exe -WindowStyle Hidden -PassThru -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "$PfRun\over.ps1", $flag
Start-Sleep -Seconds 3
$m = OpenOn 'report.docx'; $b = @(Buttons $m)[2]
Set-Content $flag "$($b.L + 5),$($b.T + 10)"; for ($i = 0; $i -lt 100 -and -not (Test-Path "$flag.up"); $i++) { Start-Sleep -Milliseconds 100 }
$there = [W]::RootClassAt($b.L + 20, $b.T + 20)
[G]::MoveTo($b.L + 20, $b.T + 20); Start-Sleep -Milliseconds 400; $t = Get-Date; [G]::Press(0x1B)
for ($i = 0; $i -lt 100 -and @([W]::Tops('#32768')).Count; $i++) { Start-Sleep -Milliseconds 50 }
$ms = [int]((Get-Date) - $t).TotalMilliseconds
Check 'the pointer on it does not hold the menu: Esc closes it at once' ($there -match 'WindowsForms' -and $ms -lt 1000) "closed after $ms ms; under the pointer: $there"
Stop-Process -Id $over.Id -Force; Remove-Item $flag, "$flag.up" -ErrorAction SilentlyContinue; CloseMenus

Case 'keys'
$m = OpenOn 'report.docx'; [G]::MoveTo([int](1300 * $Z), [int](700 * $Z)); Start-Sleep -Milliseconds 300
$seen = @(); foreach ($vk in 0x28, 0x26, 0x25, 0x25, 0x27, 0x27, 0x27, 0x27, 0x27, 0x27, 0x28) { [G]::Press($vk); Start-Sleep -Milliseconds 180; $seen += Hil $m }
Check 'Down, Up, Left, Left, Right six times, Down' (($seen -join '|') -eq 'Open|Delete|Share|Rename|Share|Delete|Delete|Delete|Delete|Delete|Open') ($seen -join '|')
CloseMenus
foreach ($k in @(@(0x54, 'Cut'), @(0x43, 'Copy'), @(0x44, 'Delete'))) {
  $m = OpenOn 'report.docx'; [Windows.Forms.Clipboard]::Clear(); [G]::Press($k[0]); Start-Sleep -Milliseconds 900
  $e = ClipEffect; $did = @(); if ($e -eq 2) { $did += 'Cut' } elseif ($e -ge 0) { $did += 'Copy' }
  if ((WaitWin 'PecoFence.Rename' 1) -ne [IntPtr]::Zero) { $did += 'Rename'; [G]::Press(0x1B); Start-Sleep -Milliseconds 400 }
  if (-not (Test-Path (Join-Path $PfDesk 'report.docx'))) { $did += 'Delete'; Put 'report.docx' }
  Check "the letter $([char]$k[0])" (($did -join ' and ') -eq $k[1]) ($did -join ' and ')
  CloseMenus
}
$m = OpenOn 'report.docx'; [Windows.Forms.Clipboard]::Clear(); foreach ($vk in 0x28, 0x26, 0x25, 0x25, 0x25, 0x0D) { [G]::Press($vk); Start-Sleep -Milliseconds 150 }; Start-Sleep -Milliseconds 600
Check 'Enter on Copy' ((ClipEffect) -eq 5) "effect $(ClipEffect)"

# The pointer rests on a button while the keyboard works: Windows sends a move of the mouse, without one, when a submenu's window comes.
$m = OpenOn 'report.docx'; $b = @(Buttons $m)[0]; [G]::MoveTo([int](($b.L + $b.R) / 2) + 5, $b.T + 20); Start-Sleep -Milliseconds 900
$n = 0; while ((Hil $m) -ne 'Move to fence' -and $n++ -lt 12) { [G]::Press(0x28); Start-Sleep -Milliseconds 150 }
$at = Hil $m; [G]::Press(0x27); Start-Sleep -Milliseconds 1200
Check 'with the pointer at rest on Cut the keys go to a row and open its submenu, which stays' ($at -eq 'Move to fence' -and @([W]::Tops('#32768')).Count -eq 2 -and (Hil $m) -eq 'Move to fence') "went to '$at'; menus $(@([W]::Tops('#32768')).Count), highlighted '$(Hil $m)'"
CloseMenus

Case 'where the row is'
FenceTo 300 520
$p = Pt 'report.docx'; [G]::Click($p[0], $p[1]); [G]::MoveTo([int](1300 * $Z), [int](300 * $Z)); Start-Sleep -Milliseconds 300; Chord 0x10 0x79; $m = MenuWin 8; Start-Sleep -Milliseconds 500
$b = @(Buttons $m); [G]::Press(0x26); Start-Sleep -Milliseconds 300
Check 'the first Up in a menu with the buttons at its bottom goes to Properties, not to Delete' ($b.Count -eq 5 -and $b[0].T -gt (Rect $m).T + 100 -and (Hil $m) -eq 'Properties') "highlighted '$(Hil $m)', buttons at $($b[0].T) in $((Rect $m).T) to $((Rect $m).B)"
CloseMenus
$p = Pt 'report.docx'; $m = OpenOn 'report.docx'; $b = @(Buttons $m); $r = Rect $m
Check 'a menu that comes up over the icon has the buttons at its bottom' ($b.Count -eq 5 -and $b[0].T -gt ($r.T + $r.B) / 2) "buttons $(($b | ForEach-Object { $_.name }) -join '|') at $($b[0].T), menu $($r.T) to $($r.B), icon $($p -join ',')"
Shot 'bottom'
$b = $b[1]; [Windows.Forms.Clipboard]::Clear(); [G]::Click([int](($b.L + $b.R) / 2) + 7, $b.T + 40); Start-Sleep -Milliseconds 700
Check 'and they work there' ((ClipEffect) -eq 5) "effect $(ClipEffect)"
Check 'the look is said in the log' ((Look) -match 'buttons=5' -and (Look) -match 'fits=true') (Look)
FenceTo 300 120

Case 'the icons are File Explorer''s own'
# Its files have a part in blue (#0078D4 in a light menu): the icon of the button Cut and the one of the fence
# menu's Rename have it, and a Windows without the files has the font's grey glyph.
function Blue($x, $y, $r) { $n = 0; $b = [Px]::Grab($x - $r, $y - $r, 2 * $r, 2 * $r); for ($i = 0; $i -lt 2 * $r; $i++) { for ($j = 0; $j -lt 2 * $r; $j++) { $c = $b.GetPixel($i, $j); if ($c.B - $c.R -gt 60) { $n++ } } }; $b.Dispose(); return $n }
$said = "$(PfLogAll | Where-Object { $_ -match 'menu icons:' } | Select-Object -Last 1)"
$found = if ($said -match ' files=(\d+)') { [int]$Matches[1] } else { -1 }
$m = OpenOn 'report.docx'; [G]::MoveTo([int](1300 * $Z), [int](700 * $Z)); Start-Sleep -Milliseconds 300
$b = @(Buttons $m)[0]; $cut = Blue ([int](($b.L + $b.R) / 2)) ([int]($b.T + 17 * $Z)) ([int](8 * $Z)); CloseMenus
$f = FenceGet BM; [G]::RClick([int]($f.windowRect.x + $f.windowRect.w - 60 * $Z), [int]($f.windowRect.y + $f.windowRect.h - 40 * $Z)); $m = MenuWin 8; Start-Sleep -Milliseconds 400
$row = @(MenuRows $m | Where-Object { $_.text -match '^Rename' }) | Select-Object -First 1; [G]::MoveTo([int](1300 * $Z), [int](700 * $Z)); Start-Sleep -Milliseconds 300
$ren = Blue ([int]($row.L + 20 * $Z)) ([int](($row.T + $row.B) / 2)) ([int](8 * $Z)); CloseMenus
Check 'the buttons and the fence menu have them' ($found -ge 0 -and $(if ($found) { $cut -gt 5 -and $ren -gt 5 } else { $cut -eq 0 -and $ren -eq 0 })) "files $found; blue pixels: Cut $cut, Rename $ren; $said"

Case 'where there are no buttons'
# A row as tall as the others is no button.
function Plain($m) { $h = @(MenuRows $m | Where-Object { $_.text -match '^(Cut|Copy|Rename|Share|Delete)( ~|$)' } | ForEach-Object { $_.B - $_.T }); $o = @(MenuRows $m | Where-Object { $_.text -match '^Open ~' }) | Select-Object -First 1; return ($h.Count -eq 5 -and -not @($h | Where-Object { $_ -ne $o.B - $o.T }).Count) }
Add-Type 'using System; using System.Runtime.InteropServices; public static class Bm { [DllImport("user32.dll")] static extern bool SystemParametersInfoW(uint a, uint p, IntPtr v, uint f); [DllImport("user32.dll")] static extern bool SystemParametersInfoW(uint a, uint p, byte[] v, uint f); public static void Reader(bool on) { SystemParametersInfoW(0x47, on ? 1u : 0u, IntPtr.Zero, 2); } public static byte[] Metrics() { var b = new byte[504]; BitConverter.GetBytes(504).CopyTo(b, 0); SystemParametersInfoW(0x29, 504, b, 0); return b; } public static void Metrics(byte[] b) { SystemParametersInfoW(0x2A, 504, b, 2); } }'
[Bm]::Reader($true)
$m = OpenOn 'report.docx'
Check 'a screen reader gets the five as rows' ((Plain $m) -and (Look) -match 'buttons=0' -and (Look) -match 'screen_reader=true') "$(MenuTexts $m) ;; $(Look)"
CloseMenus; [Bm]::Reader($false)
$many = 0..31 | ForEach-Object { "HKCU:\Software\Classes\*\shell\pfmany$_" }
foreach ($k in $many) { & reg.exe add $k.Replace(':', '') /ve /d "PF many $($k -replace '\D')" /f | Out-Null; & reg.exe add "$($k.Replace(':', ''))\command" /ve /d 'cmd.exe /c rem' /f | Out-Null }
$m = OpenOn 'report.docx'; $n = @(MenuRows $m).Count
Check 'a menu taller than the screen has the five as rows' ((Plain $m) -and (Look) -match 'buttons=0' -and (Look) -match 'fits=false') "$n rows ;; $(Look)"
Shot 'many'
CloseMenus
foreach ($k in $many) { & reg.exe delete $k.Replace(':', '') /f | Out-Null }

Case 'Windows'' text size'
# The menu font of Windows, 12 px at 100 %, as 设置 › 辅助功能 › 文本大小 makes it larger.
$was = [Bm]::Metrics(); $big = $was.Clone()
# lfMenuFont is after the size, five numbers, two fonts of 92 bytes and four numbers.
$at = 4 + 20 + 92 + 8 + 92 + 8; $h = [BitConverter]::ToInt32($was, $at)
[BitConverter]::GetBytes([int]($h * 1.5)).CopyTo($big, $at)
$m = OpenOn 'report.docx'; $r0 = @(MenuRows $m | Where-Object { $_.text -match '^Open ~' }) | Select-Object -First 1; CloseMenus
[Bm]::Metrics($big); Start-Sleep -Milliseconds 500
$m = OpenOn 'project'; $r1 = @(MenuRows $m | Where-Object { $_.text -match '^Open ~' }) | Select-Object -First 1; Shot 'large-text'; $look = Look; CloseMenus
[Bm]::Metrics($was)
Check 'the rows grow with it' ($look -match 'text_factor=1.5' -and ($r1.B - $r1.T) -gt ($r0.B - $r0.T)) "menu font $h px, rows $($r0.B - $r0.T) then $($r1.B - $r1.T) px; $look"

if ($Z -ne 1) {
  Case 'the desktop at 100 % again'
  Set-Content C:\pf\resize-want.txt '1600x900' -Encoding ASCII
  for ($k = 0; $k -lt 150 -and (Test-Path C:\pf\resize-want.txt); $k++) { Start-Sleep -Seconds 1 }
  Start-Sleep -Seconds 8
}
