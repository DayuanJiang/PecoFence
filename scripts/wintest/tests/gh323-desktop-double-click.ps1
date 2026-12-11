# GitHub #323: another program's double-click on the desktop while PecoFence hides Windows' icons. With
# 双击桌面空白处隐藏或显示栅栏 switched off, a double-click on the bare desktop is nothing PecoFence uses, but
# programs that act on it listen at Explorer's icon view, and Windows gives a hidden view no click: Listary's
# menu (double-click on the desktop) came in 0 of 3 with the view hidden, by PecoFence or by Windows' own
# 显示桌面图标 without PecoFence. PecoFence now hands such a double-click on to the hidden view.
#   A  the switch off: Listary's menu comes at each double-click on the bare desktop (0 of 3 on 0.5.6)
#   B  a double-click where a hidden icon of Windows stands (a file that is in a fence): the file is not
#      opened, Listary's menu comes; Explorer's icon view does not keep the mouse afterwards
#   C  the switch on: the double-click hides and shows the fences, Listary's menu does not come
#   D  the switch off and Windows' icons shown: Explorer gets the double-click itself, nothing is handed on
# Manual: Listary must be on the box (tests/peek-listary.ps1 says how to install it).
trap { PfTrap $_; continue }
. C:\pf\kit\deskicons.ps1
if (-not $X) { $X = 800 }; if (-not $Y) { $Y = 500 }
Add-Type @'
using System; using System.Collections.Generic; using System.Diagnostics; using System.Runtime.InteropServices; using System.Text; using System.Threading;
public static class D3 {
  [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(long pt);
  [DllImport("user32.dll")] static extern IntPtr GetParent(IntPtr h);
  [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr h, uint f);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowTextW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindowW(string c, string t);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindowExW(IntPtr p, IntPtr a, string c, string t);
  [DllImport("user32.dll")] static extern IntPtr SendMessageTimeoutW(IntPtr h, uint m, IntPtr w, IntPtr l, uint f, uint t, out IntPtr r);
  [DllImport("user32.dll")] static extern void mouse_event(uint f, int dx, int dy, uint data, UIntPtr extra);
  [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr c);
  [DllImport("user32.dll")] static extern uint GetDoubleClickTime();
  delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc p, IntPtr l);
  public static void Aware() { SetThreadDpiAwarenessContext(new IntPtr(-4)); }
  static string Cls(IntPtr h) { var s = new StringBuilder(256); GetClassNameW(h, s, 256); return s.ToString(); }
  static string Proc(IntPtr h) { uint pid; GetWindowThreadProcessId(h, out pid); try { return Process.GetProcessById((int)pid).ProcessName; } catch { return "?"; } }
  // The window under the point and its parents up to the top-level one: class (process).
  public static string Under(int x, int y) {
    IntPtr h = WindowFromPoint(((long)y << 32) | (uint)x); var parts = new List<string>();
    while (h != IntPtr.Zero) { parts.Add(Cls(h) + " (" + Proc(h) + ")"); h = GetParent(h); }
    return string.Join(" < ", parts);
  }
  // The desktop's icon view (SysListView32 under SHELLDLL_DefView under Progman or a WorkerW) and whether it shows.
  public static IntPtr DefView() {
    IntPtr dv = FindWindowExW(FindWindowW("Progman", null), IntPtr.Zero, "SHELLDLL_DefView", null);
    IntPtr w = IntPtr.Zero;
    while (dv == IntPtr.Zero && (w = FindWindowExW(IntPtr.Zero, w, "WorkerW", null)) != IntPtr.Zero) dv = FindWindowExW(w, IntPtr.Zero, "SHELLDLL_DefView", null);
    return dv;
  }
  public static string IconView() { IntPtr dv = DefView(); IntPtr lv = FindWindowExW(dv, IntPtr.Zero, "SysListView32", null); return "DefView " + (dv != IntPtr.Zero) + ", icon view there " + (lv != IntPtr.Zero) + ", shows " + (lv != IntPtr.Zero && IsWindowVisible(lv)); }
  public static bool IconsShow() { IntPtr lv = FindWindowExW(DefView(), IntPtr.Zero, "SysListView32", null); return lv != IntPtr.Zero && IsWindowVisible(lv); }
  // Windows' own switch 显示桌面图标 (the desktop menu's command).
  public static void ToggleIcons() { IntPtr r; SendMessageTimeoutW(DefView(), 0x111, new IntPtr(0x7402), IntPtr.Zero, 2, 3000, out r); }
  public static List<string> Tops() {
    var all = new List<string>();
    EnumWindows((h, l) => { if (IsWindowVisible(h)) { var t = new StringBuilder(200); GetWindowTextW(h, t, 200); all.Add(Proc(h) + " | " + Cls(h) + " | " + t); } return true; }, IntPtr.Zero);
    return all;
  }
  // Two presses of the left button at the point, gap ms apart.
  public static void Double(int x, int y, int gap) {
    SetCursorPos(x, y); Thread.Sleep(300);
    mouse_event(2, 0, 0, 0, UIntPtr.Zero); Thread.Sleep(30); mouse_event(4, 0, 0, 0, UIntPtr.Zero);
    Thread.Sleep(gap);
    mouse_event(2, 0, 0, 0, UIntPtr.Zero); Thread.Sleep(30); mouse_event(4, 0, 0, 0, UIntPtr.Zero);
  }
  public static uint DblTime() { return GetDoubleClickTime(); }
  [StructLayout(LayoutKind.Sequential)] struct GUI { public int size, flags; public IntPtr active, focus, capture, menuOwner, moveSize, caret; public int l, t, r, b; }
  [DllImport("user32.dll")] static extern bool GetGUIThreadInfo(uint thread, ref GUI g);
  // Whether the thread of Explorer's icon view holds the mouse (a window of it has the capture).
  public static bool ViewHoldsMouse() { uint pid; uint th = GetWindowThreadProcessId(DefView(), out pid); var g = new GUI(); g.size = Marshal.SizeOf(typeof(GUI)); return GetGUIThreadInfo(th, ref g) && g.capture != IntPtr.Zero; }
}
'@
[D3]::Aware()
function Handed() { return @(Get-Content (PfLogPath) -Encoding UTF8 -ErrorAction SilentlyContinue | Where-Object { $_ -match "handed on to Windows' hidden icon view" }).Count }
# Three double-clicks at a point; each: whether a window of Listary came up within 1.5 s, and the fences on screen.
function Doubles($x, $y, [int]$times = 3) {
  $came = 0; $hid = 0; $notes = @()
  for ($i = 1; $i -le $times; $i++) {
    $before = @([D3]::Tops()); $f0 = VisFences
    [D3]::Double($x, $y, 120); Start-Sleep -Milliseconds 1500
    $new = @([D3]::Tops() | Where-Object { $before -notcontains $_ -and $_ -match '^Listary ' })
    $f1 = VisFences
    if ($new) { $came++ }; if ($f1 -lt $f0) { $hid++ }
    $notes += "$($new.Count) window(s) of Listary, fences $f0 -> $f1"
    [G]::Press(0x1B); Start-Sleep -Milliseconds 700
    if ($f1 -lt $f0) { [D3]::Double($x, $y, 120); Start-Sleep -Milliseconds 1200 }
  }
  return @{ came = $came; hid = $hid; text = ($notes -join '; ') }
}

Case 'setup'
if (PfAlive) { PfQuit }
CloseWindows
$li = 'C:\Program Files\Listary\Listary.exe'
Check 'Listary is installed (the head of this file says how)' (Test-Path $li) $li
Get-Process Listary* -ErrorAction SilentlyContinue | Where-Object { $_.ProcessName -ne 'Listary.Service' -and $_.SessionId -ne 0 } | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Process $li; Start-Sleep -Seconds 12
foreach ($p in @(Get-Process Listary* -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne 0 })) { $null = $p.CloseMainWindow() }
Start-Sleep -Seconds 2
# Files that the first start's rules take into a fence: their icons of Windows stay where Windows put them, hidden.
$files = @(1..8 | ForEach-Object { $f = "$PfDesk\d3 file $_.txt"; Set-Content $f 'x'; $f })
if (-not [D3]::IconsShow()) { [D3]::ToggleIcons(); Start-Sleep -Seconds 1 }
Start-Sleep -Seconds 2
PfStart
Pf settings set featureTips false | Out-Null
Start-Sleep -Seconds 3
Log "D3 Listary $((Get-Item $li).VersionInfo.FileVersion); $([D3]::IconView()); under the point: $([D3]::Under($X, $Y))"
Check 'PecoFence runs and Windows'' icons are hidden' ((PfAlive) -and -not [D3]::IconsShow()) ([D3]::IconView())

Case 'A: the switch off'
Pf settings set quickHide.enabled false | Out-Null; Start-Sleep -Seconds 2
$h0 = Handed
$a = Doubles $X $Y
Check 'A Listary''s menu comes at each double-click on the bare desktop' ($a.came -eq 3 -and $a.hid -eq 0) "menu in $($a.came) of 3: $($a.text)"
Check 'A each of them was handed on to Windows'' hidden icon view (the log says so)' ((Handed) - $h0 -eq 3) "$((Handed) - $h0) log lines"

Case 'B: where a hidden icon of Windows stands'
$o = [DeskIcons]::Origin() -split ','; $sp = [DeskIcons]::Spacing() -split ','
$spot = $null
foreach ($line in @([DeskIcons]::List())) {
  $p = $line -split '\|'
  if ($p[0] -notmatch 'd3 file') { continue }
  $sx = [int]$o[0] + [int]$p[1] + 30; $sy = [int]$o[1] + [int]$p[2] + 30
  if ([W]::RootClassAt($sx, $sy) -match '^(Progman|WorkerW)$') { $spot = @($sx, $sy, $p[0]); break }
}
Check 'B setup: a file of a fence whose hidden icon of Windows lies on bare desktop' ([bool]$spot) "$(if ($spot) { "$($spot[2]) at $($spot[0]),$($spot[1])" } else { ([DeskIcons]::List()) -join ' ;; ' })"
if ($spot) {
  $np0 = @(Get-Process notepad -ErrorAction SilentlyContinue).Count; $h1 = Handed
  $b = Doubles $spot[0] $spot[1] 1
  Start-Sleep -Seconds 2
  $np1 = @(Get-Process notepad -ErrorAction SilentlyContinue).Count
  Check 'B the file under the hidden icon is not opened, and Listary''s menu comes' ($np1 -eq $np0 -and $b.came -eq 1 -and (Handed) - $h1 -eq 1) "Notepad $np0 -> $np1; menu in $($b.came) of 1; handed on $((Handed) - $h1)"
  Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
}
Check 'B Explorer''s icon view does not keep the mouse' (-not [D3]::ViewHoldsMouse()) "capture held: $([D3]::ViewHoldsMouse())"

Case 'C: the switch on'
Pf settings set quickHide.enabled true | Out-Null; Start-Sleep -Seconds 2
$h2 = Handed
$c = Doubles $X $Y
Check 'C the double-click hides the fences, Listary''s menu does not come, nothing is handed on' ($c.hid -eq 3 -and $c.came -eq 0 -and (Handed) -eq $h2) "hid in $($c.hid) of 3, menu in $($c.came): $($c.text); handed on $((Handed) - $h2)"

Case 'D: the switch off, Windows'' icons shown'
Pf settings set quickHide.enabled false | Out-Null
Pf settings set hideRealIcons false | Out-Null; Start-Sleep -Seconds 3
$h3 = Handed
$d = Doubles $X $Y
Check 'D Explorer gets the double-click itself: Listary''s menu comes, nothing is handed on' ($d.came -eq 3 -and (Handed) -eq $h3 -and [D3]::IconsShow()) "menu in $($d.came) of 3; handed on $((Handed) - $h3); $([D3]::IconView())"
Pf settings set hideRealIcons true | Out-Null; Start-Sleep -Seconds 3

Case 'cleanup'
PfQuit
Get-Process Listary* -ErrorAction SilentlyContinue | Where-Object { $_.ProcessName -ne 'Listary.Service' -and $_.SessionId -ne 0 } | Stop-Process -Force -ErrorAction SilentlyContinue
foreach ($f in $files) { Remove-Item -LiteralPath $f -Force -ErrorAction SilentlyContinue }
if (-not [D3]::IconsShow()) { [D3]::ToggleIcons() }
Check 'cleanup' $true ''
