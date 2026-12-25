# GitHub #327, on a real stream: the real-time live wallpaper goes on under a window of another program through
# which the desktop shows, and closes under one that hides it. The same kinds of window as in
# gh327-see-through-cover.ps1, which reads the list of covering windows through a web plugin's page on a test box;
# here the stream itself is watched in the log ("live wallpaper stream started / closed / stays closed").
# Manual: a Hyper-V guest of build 26300 or later (Windows.Graphics.Capture hands a wallpaper player's window out
# only there):   hyperv/run-hyperv.sh --vm PF-Win11-4 tests/gh327-see-through-stream.ps1
# A guest draws in software, where PecoFence opens no stream: PECOFENCE_LIVE_SOFTWARE=1 lets it (next-0.5.7; 0.5.6
# has no such switch and cannot be run here). On next-0.5.7 before the change (b4cb3090) the stream closes about
# 10 s after a per-pixel layered window, a colour-keyed one or one with a hole over the fence came up.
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
$Build = [Environment]::OSVersion.Version.Build
function Lines() { return @(Get-Content (PfLogPath) -Encoding UTF8 -ErrorAction SilentlyContinue) }
function Count($re) { return @(Lines | Where-Object { $_ -match $re }).Count }
function WaitCount($re, $n, $sec) { for ($i = 0; $i -lt $sec * 4; $i++) { if ((Count $re) -ge $n) { return $true }; Start-Sleep -Milliseconds 250 }; return $false }
function Last($re) { return "$((@(Lines | Where-Object { $_ -match $re }) | Select-Object -Last 1) -replace '^\S+\s+\S+\s+\S+\s+', '')" }
Case 'setup: the stand-in player, Liquid Glass, a fence, the stream'
CloseWindows
$cp = New-Object CodeDom.Compiler.CompilerParameters
$cp.GenerateExecutable = $true; $cp.OutputAssembly = "$PfRun\standin.exe"
$cp.CompilerOptions = '/target:winexe /win32manifest:C:\pf\kit\assets\live-wallpaper-standin.manifest'
$cp.ReferencedAssemblies.Add('System.dll') | Out-Null
Add-Type -TypeDefinition (Get-Content 'C:\pf\kit\assets\live-wallpaper-standin.cs' -Raw) -CompilerParameters $cp
$player = Start-Process "$PfRun\standin.exe" -ArgumentList '--log', "$PfRun\standin.log" -PassThru
for ($i = 0; $i -lt 50 -and -not (Get-Content "$PfRun\standin.log" -ErrorAction SilentlyContinue | Where-Object { $_ -match ' ready ' }); $i++) { Start-Sleep -Milliseconds 200 }
Check 'Windows build 26300 or later, and the stand-in player runs' ($Build -ge 26300 -and -not $player.HasExited) "build $Build; $((Get-Content "$PfRun\standin.log" -ErrorAction SilentlyContinue) -join ' / ')"
$env:PECOFENCE_LIVE_SOFTWARE = '1'
PfStart -Lang ''
Pf settings set themeStyle liquidGlass | Out-Null
ClearFences | Out-Null
Pf fence create --title L --rect '500,250,500,300' | Out-Null
Start-Sleep -Seconds 3
ParkMouse | Out-Null
Pf settings set liveWallpaper.realtime true | Out-Null
$started = WaitCount 'live wallpaper stream started.*shown=true' 1 30
Check 'the stream runs and a fence shows it' $started (Last 'live wallpaper stream')
Start-Sleep -Seconds 3
$fr = New-Object psobject -Property @{ L = 500; T = 250; R = 1000; B = 550 }

foreach ($kind in 'per-pixel', 'colour key', 'a hole over the fence', 'alpha 128') {
  Case "a full-screen window of another program through which the desktop shows: $kind"
  $closed0 = Count 'live wallpaper stream closed'; $stays0 = Count 'live wallpaper stream stays closed'
  [Cov]::Show($kind, $fr.L, $fr.T, $fr.R, $fr.B)
  Start-Sleep -Seconds 16
  Shot ("stream-" + ($kind -replace '[^a-z0-9]+', '-'))
  $closed = (Count 'live wallpaper stream closed') - $closed0; $stays = (Count 'live wallpaper stream stays closed') - $stays0
  Log "STREAM | $kind | closed lines $closed | stays-closed lines $stays | $(Last 'live wallpaper stream (closed|stays closed)')"
  Check "$($kind): the stream goes on under it for 16 s" ($closed -eq 0 -and $stays -eq 0) "closed lines $closed, stays-closed lines $stays; $(Last 'live wallpaper stream (closed|stays closed)')"
  $startsBefore = Count 'live wallpaper stream started.*shown=true'
  [Cov]::Hide()
  # A stream that was closed must be open again before the next kind.
  if ($closed) { WaitCount 'live wallpaper stream started.*shown=true' ($startsBefore + 1) 8 | Out-Null }
  Start-Sleep -Seconds 2
}

Case 'a full-screen window that hides the desktop: opaque'
$closed0 = Count 'live wallpaper stream closed'; $starts0 = Count 'live wallpaper stream started.*shown=true'
[Cov]::Show('opaque', $fr.L, $fr.T, $fr.R, $fr.B)
$c = WaitCount 'live wallpaper stream closed' ($closed0 + 1) 16
$line = Last 'live wallpaper stream closed'
Check 'the stream closes under it and the log names the window' ($c -and $line -match 'by=PfSeeThroughCover') $line
[Cov]::Hide()
$s = WaitCount 'live wallpaper stream started.*shown=true' ($starts0 + 1) 8
Check 'the window gone: the stream opens again' $s (Last 'live wallpaper stream started')

Case 'cleanup'
PfQuit
$q = New-Object Threading.EventWaitHandle($false, 'AutoReset', 'Local\PfLiveQuit'); $q.Set() | Out-Null; $q.Dispose()
Start-Sleep -Milliseconds 800
if (-not $player.HasExited) { Stop-Process -Id $player.Id -Force -ErrorAction SilentlyContinue }
Remove-Item Env:\PECOFENCE_LIVE_SOFTWARE -ErrorAction SilentlyContinue
