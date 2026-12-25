# GitHub #327: a window of another program through which the desktop shows covers no fence.
# PecoFence closes the stream of the real-time live wallpaper and tells a web plugin's page "covered" while a
# window of another program above the fences covers the screen. Up to 0.5.6 every visible window
# that was not click-through counted; the reporter's stream stayed closed after a game while he
# opened icons of a fence with the mouse, so the "cover" let the desktop show and a click through.
# Windows itself tells such windows apart: a layered window that is not opaque as a whole
# (whole-window alpha under 255, a colour key, a picture with per-pixel alpha from
# UpdateLayeredWindow) and a window with a region that leaves the fence out.
# A test box has no stream (Windows.Graphics.Capture hands the desktop out from build 26300 on),
# so the steps read the same list of covering windows through a web plugin's page: the log line
# "web plugin: page occlusion changed". For each kind of full-screen window of the steps' own
# process: whether a click at the fence's middle reaches the fence, and whether the page is told
# covered. Five kinds are told covered on next-0.5.7 before the fix (b4cb3090).
# run.sh with a release build. About a minute.
Add-Type @'
using System; using System.Runtime.InteropServices; using System.Threading;
public static class Cov {
  delegate IntPtr WndProc(IntPtr h, uint m, IntPtr w, IntPtr l);
  [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)] struct WNDCLASSEX { public int cbSize; public uint style; public WndProc proc; public int clsExtra, wndExtra; public IntPtr inst, icon, cursor, brush; public string menu, name; public IntPtr iconSm; }
  [StructLayout(LayoutKind.Sequential)] struct MSG { public IntPtr h; public uint m; public IntPtr w, l; public uint t; public int x, y; }
  [StructLayout(LayoutKind.Sequential)] public struct PT { public int x, y; }
  [StructLayout(LayoutKind.Sequential)] struct SZ { public int cx, cy; }
  [StructLayout(LayoutKind.Sequential)] struct BMI { public int size, w, h; public short planes, bits; public int comp, img, xp, yp, used, imp; public int c0, c1, c2; }
  [StructLayout(LayoutKind.Sequential)] struct BLEND { public byte op, flags, alpha, format; }
  [DllImport("user32.dll", CharSet=CharSet.Unicode, SetLastError=true)] static extern ushort RegisterClassExW(ref WNDCLASSEX c);
  [DllImport("user32.dll", CharSet=CharSet.Unicode, SetLastError=true)] static extern IntPtr CreateWindowExW(uint ex, string cls, string name, uint style, int x, int y, int w, int h, IntPtr parent, IntPtr menu, IntPtr inst, IntPtr p);
  [DllImport("user32.dll")] static extern IntPtr DefWindowProcW(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] static extern int GetMessageW(out MSG m, IntPtr h, uint a, uint b);
  [DllImport("user32.dll")] static extern IntPtr DispatchMessageW(ref MSG m);
  [DllImport("user32.dll")] static extern bool SetLayeredWindowAttributes(IntPtr h, uint key, byte alpha, uint flags);
  [DllImport("user32.dll")] static extern bool UpdateLayeredWindow(IntPtr h, IntPtr dst, ref PT at, ref SZ size, IntPtr src, ref PT from, uint key, ref BLEND b, uint flags);
  [DllImport("user32.dll")] static extern int SetWindowRgn(IntPtr h, IntPtr rgn, bool redraw);
  [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr h, int cmd);
  [DllImport("user32.dll")] static extern bool DestroyWindow(IntPtr h);
  [DllImport("user32.dll")] static extern bool PostThreadMessageW(uint tid, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] static extern int GetSystemMetrics(int i);
  [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(PT p);
  [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr h, uint flags);
  [DllImport("kernel32.dll")] static extern uint GetCurrentThreadId();
  [DllImport("kernel32.dll")] static extern IntPtr GetModuleHandleW(IntPtr n);
  [DllImport("gdi32.dll")] static extern IntPtr CreateRectRgn(int a, int b, int c, int d);
  [DllImport("gdi32.dll")] static extern int CombineRgn(IntPtr dst, IntPtr a, IntPtr b, int mode);
  [DllImport("gdi32.dll")] static extern bool DeleteObject(IntPtr o);
  [DllImport("gdi32.dll")] static extern IntPtr CreateSolidBrush(uint color);
  [DllImport("gdi32.dll")] static extern IntPtr CreateCompatibleDC(IntPtr dc);
  [DllImport("gdi32.dll")] static extern IntPtr CreateDIBSection(IntPtr dc, ref BMI bmi, uint usage, out IntPtr bits, IntPtr sec, uint off);
  [DllImport("gdi32.dll")] static extern IntPtr SelectObject(IntPtr dc, IntPtr o);
  static WndProc keep; static uint tid; static bool registered; public static IntPtr Win;
  static IntPtr Proc(IntPtr h, uint m, IntPtr w, IntPtr l) { return DefWindowProcW(h, m, w, l); }
  // A window over the whole screen of the given kind; (fx, fy, fr, fb): the fence's rectangle, for the hole.
  public static void Show(string kind, int fx, int fy, int fr, int fb) {
    var ready = new ManualResetEvent(false);
    var t = new Thread(() => {
      tid = GetCurrentThreadId();
      if (!registered) { keep = Proc; var c = new WNDCLASSEX(); c.cbSize = Marshal.SizeOf(typeof(WNDCLASSEX)); c.proc = keep; c.inst = GetModuleHandleW(IntPtr.Zero); c.name = "PfSeeThroughCover"; c.brush = CreateSolidBrush(0x00FF00FF); RegisterClassExW(ref c); registered = true; }
      int w = GetSystemMetrics(0), h = GetSystemMetrics(1);
      const uint pop = 0x80000000, noact = 0x08000000, layered = 0x00080000;   // WS_POPUP; WS_EX_NOACTIVATE; WS_EX_LAYERED
      bool lay = kind.StartsWith("alpha") || kind == "per-pixel" || kind == "colour key";
      Win = CreateWindowExW(noact | (lay ? layered : 0), "PfSeeThroughCover", kind, pop, 0, 0, w, h, IntPtr.Zero, IntPtr.Zero, GetModuleHandleW(IntPtr.Zero), IntPtr.Zero);
      switch (kind) {
        case "alpha 0": SetLayeredWindowAttributes(Win, 0, 0, 2); break;
        case "alpha 128": SetLayeredWindowAttributes(Win, 0, 128, 2); break;
        case "alpha 255": SetLayeredWindowAttributes(Win, 0, 255, 2); break;
        case "colour key": SetLayeredWindowAttributes(Win, 0x00FF00FF, 255, 1); break;   // the class brush's colour: all of it
        case "per-pixel": {
          var bmi = new BMI(); bmi.size = 40; bmi.w = w; bmi.h = -h; bmi.planes = 1; bmi.bits = 32; IntPtr bits;
          var mem = CreateCompatibleDC(IntPtr.Zero); SelectObject(mem, CreateDIBSection(mem, ref bmi, 0, out bits, IntPtr.Zero, 0));   // all zero: every pixel transparent
          var at = new PT(); var size = new SZ { cx = w, cy = h }; var from = new PT(); var b = new BLEND { alpha = 255, format = 1 };
          UpdateLayeredWindow(Win, IntPtr.Zero, ref at, ref size, mem, ref from, 0, ref b, 2); break; }
        case "a hole over the fence": { var all = CreateRectRgn(0, 0, w, h); var hole = CreateRectRgn(fx - 20, fy - 20, fr + 20, fb + 20); CombineRgn(all, all, hole, 4); DeleteObject(hole); SetWindowRgn(Win, all, false); break; }   // RGN_DIFF
        case "cut to a strip": SetWindowRgn(Win, CreateRectRgn(0, 0, w, 40), false); break;
        case "cut to the screen": SetWindowRgn(Win, CreateRectRgn(0, 0, w, h), false); break;
      }
      ShowWindow(Win, 4);   // SW_SHOWNOACTIVATE
      ready.Set();
      MSG m; while (GetMessageW(out m, IntPtr.Zero, 0, 0) > 0) DispatchMessageW(ref m);
      DestroyWindow(Win); Win = IntPtr.Zero;
    });
    t.IsBackground = true; t.Start(); ready.WaitOne(5000);
  }
  [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int w, int cy, uint flags);
  public static void Place(IntPtr h, int x, int y, int w, int cy) { SetWindowPos(h, IntPtr.Zero, x, y, w, cy, 0x0004); }
  public static void Hide() { PostThreadMessageW(tid, 0x12, IntPtr.Zero, IntPtr.Zero); }
  public static IntPtr RootAt(int x, int y) { return GetAncestor(WindowFromPoint(new PT { x = x, y = y }), 2); }
}
'@
trap { PfTrap $_; continue }
# What the page was told last: 'true', 'false', or 'never'.
function Told() {
  $l = @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'page occlusion changed' })
  if ($l.Count -and $l[-1] -match 'occluded=(\w+)') { return $Matches[1] }
  return 'never'
}
function WaitTold([string]$want, $sec = 4) {
  for ($i = 0; $i -lt $sec * 5; $i++) { if ((Told) -eq $want) { return $true }; Start-Sleep -Milliseconds 200 }
  return $false
}
Case 'setup: a fence with a web plugin page, nothing over it'
CloseWindows
PfPlacePlugin 'C:\pf\kit\assets\webdemo' 'webdemo'
PfStart
ClearFences | Out-Null
$fid = PfPluginFence 'Web' '200,150,360,300' 'webdemo'
Check 'the page loads' ($null -ne (PfWaitLog 'web plugin: page loading' 30)) ''
Start-Sleep -Seconds 3
DeskClick | Out-Null
# The look at what covers a page begins with a change of the front window: a small window beside the fence.
$old = @(Get-Process notepad -ErrorAction SilentlyContinue | ForEach-Object { $_.Id }); Start-Process notepad
$note = [IntPtr]::Zero; for ($i = 0; $i -lt 40 -and $note -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 250; $p = Get-Process notepad -ErrorAction SilentlyContinue | Where-Object { $old -notcontains $_.Id -and $_.MainWindowHandle -ne 0 } | Select-Object -First 1; if ($p) { $note = $p.MainWindowHandle } }
[Cov]::Place($note, 900, 500, 500, 300)
Start-Sleep -Seconds 2
$fence = @([W]::Tops('PecoFence.Fence') | Where-Object { $r = Rect $_; $r.L -eq 200 -and $r.T -eq 150 }) | Select-Object -First 1
$fr = Rect $fence; $mx = [int](($fr.L + $fr.R) / 2); $my = [int](($fr.T + $fr.B) / 2)
Check 'the fence is found and nothing covers it' ($null -ne $fence -and (Told) -ne 'true' -and [Cov]::RootAt($mx, $my) -eq $fence) "fence=$fence told=$(Told)"
ParkMouse | Out-Null

# kind, whether it hides the fence (the page is told covered)
$kinds = @(
  @('opaque', $true), @('alpha 255', $true), @('cut to the screen', $true),
  @('alpha 0', $false), @('alpha 128', $false), @('per-pixel', $false), @('colour key', $false),
  @('a hole over the fence', $false), @('cut to a strip', $false)
)
foreach ($k in $kinds) {
  $kind = $k[0]; $hides = $k[1]
  Case "a full-screen window of another program: $kind"
  [Cov]::Show($kind, $fr.L, $fr.T, $fr.R, $fr.B)
  $click = if ([Cov]::RootAt($mx, $my) -eq $fence) { 'the fence' } elseif ([Cov]::RootAt($mx, $my) -eq [Cov]::Win) { 'the window over it' } else { 'another window' }
  if ($hides) { $ok = WaitTold 'true' 4 } else { Start-Sleep -Seconds 3; $ok = (Told) -ne 'true' }
  Shot ("cover-" + ($kind -replace '[^a-z0-9]+', '-'))
  Log "COVER | $kind | a click at the fence's middle reaches $click | page told covered: $((Told) -eq 'true') | expected: $hides"
  $word = if ($hides) { 'the page is told covered' } else { 'the fence shows: the page is not told covered' }
  Check "$($kind): $word" $ok "told=$(Told); a click at the fence's middle reaches $click"
  [Cov]::Hide()
  $back = $true; if ($hides) { $back = WaitTold 'false' 4 } else { Start-Sleep -Milliseconds 600 }
  Check "$($kind) gone: the page is not told covered" ($back -and (Told) -ne 'true') "told=$(Told)"
}
# What Windows says about a click, for the record of the report: the three kinds through which a
# click reaches the fence are the ones the reporter's cover can have been.
Case 'cleanup'
CloseWindows
Check 'no error in the log' (@(PfLogErrors).Count -eq 0) "$(@(PfLogErrors).Count)"
