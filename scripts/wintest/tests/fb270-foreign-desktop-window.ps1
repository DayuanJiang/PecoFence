# Feedback #270: "a right-click on the empty desktop does nothing", while the double-click that
# hides the fences worked and the fences' own menus opened; starting PecoFence again did not help,
# a restart of the PC did. One state that gives exactly this: a window of another program inside
# Explorer's desktop window (Progman), above the icon view. A wallpaper player or a desktop widget
# puts its window there; the reporter's log shows one (class TXMiniSkin). Over such a window
# Windows opens no desktop menu, since the click never reaches the icon view, and PecoFence still
# takes a left press there as one on the bare desktop. PecoFence cannot open Windows' menu for
# it; it names the window in its log (once per class), so that a report shows which program it is.
# 2026-12-20: TXMiniSkin is 腾讯桌面整理 (Tencent's desktop organizer; since its version 5 its window
# in the desktop is a Qt one). It opens a menu of its own for the click; while its program does not
# answer, no menu comes, with PecoFence running or not, and after some clicks Windows puts its
# stand-in for a window that does not answer (class Ghost) where the desktop is: a press there is
# none on the desktop, so no rectangle is drawn either, and starting PecoFence again changes
# nothing. All of the report was made that way on a test PC with the real program (5.1.9.17)
# suspended. The log says both: `answers=false` in the line that names the window (checked here
# with the stand-in), and one line for Windows' stand-in (seen with the real program only: a
# stand-in window that takes no message, inside the icon view's window or beside it, with the
# keyboard or without, did not make Explorer's desktop stop answering in 30 s of clicks).
# The stand-in: pf-foreign.exe, a see-through red child window of Progman over x 700..1300,
# y 150..750, above the icon view or below it (where a live wallpaper player belongs); with
# "hang" it stands above the icon view and takes no message (a program that does not answer).
#   run.sh tests/fb270-foreign-desktop-window.ps1      (release build, about 1 minute)
function Compile($src, $exe) {
  $cp = New-Object CodeDom.Compiler.CompilerParameters
  $cp.GenerateExecutable = $true; $cp.OutputAssembly = $exe
  # A layered child window shows only for a program that says it knows Windows 8 or later.
  $cp.CompilerOptions = '/target:winexe /win32manifest:C:\pf\kit\assets\live-wallpaper-standin.manifest'
  $cp.ReferencedAssemblies.Add('System.dll') | Out-Null
  Add-Type -TypeDefinition $src -CompilerParameters $cp
}
# Right-clicks at a point: whether Windows' desktop menu came (it has Refresh).
function DeskMenuOpens($x, $y) {
  [G]::RClick($x, $y)
  $p = ShellMenuPoint 'Refresh' 3
  [G]::Press(0x1B); Start-Sleep -Milliseconds 350; [G]::Press(0x1B); Start-Sleep -Milliseconds 250; CloseMenus
  return ($null -ne $p)
}
function RectLines() { return @(Get-Content (PfLogPath) | Where-Object { $_ -match 'anchor: desktop marquee rect=' }).Count }
# A left-drag of 300 x 260 px from a point: whether PecoFence drew its rectangle (it logs it).
function DragDraws($x, $y) {
  $n0 = RectLines
  [G]::SystemParametersInfoW(0x25, 1, [NullString]::Value, 3) | Out-Null
  DragTo $x $y ($x + 300) ($y + 260)
  Start-Sleep -Milliseconds 900
  $n1 = RectLines
  [G]::Press(0x1B); Start-Sleep -Milliseconds 300
  [G]::Click(($x - 30), ($y - 30)); Start-Sleep -Milliseconds 700
  return ($n1 -gt $n0)
}
function Named() { return @(Get-Content (PfLogPath) | Where-Object { $_ -match "a click on the desktop went to a window of another program inside Explorer's desktop window" }) }
function Foreign($where) {
  Get-Process pf-foreign -ErrorAction SilentlyContinue | Stop-Process -Force
  Start-Sleep -Milliseconds 600
  if ($where) { Start-Process "$PfRun\pf-foreign.exe" -ArgumentList $where; Start-Sleep -Seconds 2 }
}
Get-Process pf-foreign -ErrorAction SilentlyContinue | Stop-Process -Force
Compile @'
using System; using System.Runtime.InteropServices; using System.Threading;
public static class PfForeign {
  delegate IntPtr WndProc(IntPtr h, uint m, IntPtr w, IntPtr l);
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
  struct WNDCLASSEX { public uint cbSize, style; public WndProc lpfnWndProc; public int cbClsExtra, cbWndExtra; public IntPtr hInstance, hIcon, hCursor, hbrBackground; public string lpszMenuName, lpszClassName; public IntPtr hIconSm; }
  [StructLayout(LayoutKind.Sequential)] struct MSG { public IntPtr hwnd; public uint message; public IntPtr wParam, lParam; public uint time; public int x, y; }
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern ushort RegisterClassExW(ref WNDCLASSEX c);
  [DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)] static extern IntPtr CreateWindowExW(uint ex, string cls, string title, uint style, int x, int y, int w, int h, IntPtr parent, IntPtr menu, IntPtr inst, IntPtr p);
  [DllImport("user32.dll")] static extern IntPtr DefWindowProcW(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindowW(string c, string t);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindowExW(IntPtr p, IntPtr a, string c, string t);
  [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int w, int hh, uint f);
  [DllImport("user32.dll")] static extern bool SetLayeredWindowAttributes(IntPtr h, uint key, byte alpha, uint flags);
  [DllImport("user32.dll")] static extern bool PeekMessageW(out MSG m, IntPtr h, uint a, uint b, uint r);
  [DllImport("user32.dll")] static extern bool TranslateMessage(ref MSG m);
  [DllImport("user32.dll")] static extern IntPtr DispatchMessageW(ref MSG m);
  [DllImport("user32.dll")] static extern bool SetProcessDpiAwarenessContext(IntPtr c);
  [DllImport("gdi32.dll")] static extern IntPtr CreateSolidBrush(uint c);
  [DllImport("kernel32.dll", CharSet = CharSet.Unicode)] static extern IntPtr GetModuleHandleW(string n);
  static WndProc proc = (h, m, w, l) => DefWindowProcW(h, m, w, l);
  public static int Main(string[] args) {
    SetProcessDpiAwarenessContext((IntPtr)(-4));
    bool hang = args.Length > 0 && args[0] == "hang";
    bool above = hang || (args.Length > 0 && args[0] == "above");
    IntPtr progman = FindWindowW("Progman", null);
    IntPtr icons = FindWindowExW(progman, IntPtr.Zero, "SHELLDLL_DefView", null);
    var wc = new WNDCLASSEX(); wc.cbSize = (uint)Marshal.SizeOf(typeof(WNDCLASSEX));
    wc.lpfnWndProc = proc; wc.hInstance = GetModuleHandleW(null); wc.lpszClassName = "PfForeign"; wc.hbrBackground = CreateSolidBrush(0x000000FF);
    RegisterClassExW(ref wc);
    IntPtr hwnd = CreateWindowExW(0x00080000u, "PfForeign", "PfForeign", 0x40000000u, 700, 150, 600, 600, progman, IntPtr.Zero, wc.hInstance, IntPtr.Zero);
    if (hwnd == IntPtr.Zero) return 2;
    SetLayeredWindowAttributes(hwnd, 0, 70, 2);
    // SWP_NOACTIVATE | SWP_SHOWWINDOW: at the top of Progman's children, or right below the icon view.
    SetWindowPos(hwnd, above ? IntPtr.Zero : icons, 700, 150, 600, 600, 0x0010 | 0x0040);
    MSG msg;
    if (hang) Thread.Sleep(Timeout.Infinite);
    while (true) { while (PeekMessageW(out msg, IntPtr.Zero, 0, 0, 1)) { TranslateMessage(ref msg); DispatchMessageW(ref msg); } Thread.Sleep(20); }
  }
}
'@ "$PfRun\pf-foreign.exe"

Case 'no other window inside the desktop'
PfStart
Start-Sleep -Seconds 4
$menu0 = DeskMenuOpens 1000 450
$draw0 = DragDraws 760 200
Check 'setup: a right-click on the bare desktop opens Windows'' menu and a left-drag draws the rectangle' ($menu0 -and $draw0) "menu=$menu0 rectangle=$draw0"

Case 'a window of another program below the icon view (a live wallpaper player''s place)'
Foreign 'below'
$menu1 = DeskMenuOpens 1000 450
$draw1 = DragDraws 760 200
Check 'the desktop answers as before' ($menu1 -and $draw1) "menu=$menu1 rectangle=$draw1"
Check 'the log names no window' (@(Named).Count -eq 0) "lines=$(@(Named).Count)"

Case 'a window of another program above the icon view'
Foreign 'above'
$menu2 = DeskMenuOpens 1000 450
$draw2 = DragDraws 760 200
Shot 'above'
Check 'setup: Windows opens no desktop menu over that window, PecoFence still draws its rectangle there' (-not $menu2 -and $draw2) "menu=$menu2 rectangle=$draw2"
$f = FenceGet 'Programs'
[G]::RClick(($f.windowRect.x + 120), ($f.windowRect.y + 100)); Start-Sleep -Milliseconds 900
$m = [G]::FindWindowW('#32768', [NullString]::Value)
$fenceMenu = $m -ne [IntPtr]::Zero -and [G]::IsWindowVisible($m)
$front = Fg
[G]::Press(0x1B); Start-Sleep -Milliseconds 400; CloseMenus
Check 'setup: a right-click inside a fence still opens its menu' ($fenceMenu -or $front -match 'PecoFence') "popup menu=$fenceMenu in front=$front"
$named = @(Named)
Check 'the log names that window once' ($named.Count -eq 1 -and "$named" -match 'class=PfForeign') "lines=$($named.Count) | $(("$($named | Select-Object -First 1)") -replace '^\S+\s+\S+\s+', '')"
$shared = @(Get-Content (ShareLog) -ErrorAction SilentlyContinue | Where-Object { $_ -match "a window of another program inside Explorer's desktop window" })
Check 'the shareable log keeps the line with the class' ($shared.Count -eq 1 -and "$shared" -match 'class=PfForeign') "lines=$($shared.Count)"
# More clicks there add no line.
[void](DeskMenuOpens 1100 500); [void](DragDraws 760 200)
Check 'more clicks there add no line' (@(Named).Count -eq 1) "lines=$(@(Named).Count)"

Case 'a window of another program above the icon view that does not answer'
function Lines($re) { return @(Get-Content (PfLogPath) | Where-Object { $_ -match $re }) }
Foreign 'hang'
# Windows counts a program as not answering once it took no message for five seconds.
Start-Sleep -Seconds 7
$menu4 = DeskMenuOpens 1000 450
$hung = @(Lines 'a click on the desktop went to a window of another program inside .* class=PfForeign answers=false')
Check 'no desktop menu, and the log says that the window''s program does not answer' (-not $menu4 -and $hung.Count -eq 1 -and @(Named).Count -eq 2) "menu=$menu4 lines with answers=false: $($hung.Count), lines in all: $(@(Named).Count)"
$sharedHung = @(Get-Content (ShareLog) -ErrorAction SilentlyContinue | Where-Object { $_ -match 'class=PfForeign answers=false' })
Check 'the shareable log keeps that line' ($sharedHung.Count -eq 1) "lines=$($sharedHung.Count)"

Case 'that window gone'
Foreign ''
$menu3 = DeskMenuOpens 1000 450
Check 'Windows'' desktop menu opens again' $menu3 "menu=$menu3"
Get-Process pf-foreign -ErrorAction SilentlyContinue | Stop-Process -Force
