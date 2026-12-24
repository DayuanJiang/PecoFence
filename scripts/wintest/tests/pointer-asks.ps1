# How often Windows asks "which window is under the pointer" while a fence animates somewhere else.
# After a top-level window changes its place, size or shape, Windows makes a mouse move of its own for the
# pointer that rests, and finds the window under it anew (a hit test: WM_NCHITTEST to that window). On a PC
# with a full-screen layered window under the pointer (NVIDIA's overlay: class CEF-OSC-WIDGET, whole-window
# alpha 0) that hit test reads the layered window's picture from the graphics card and holds the window
# manager's lock for up to a display refresh; PecoFence's UI thread waits behind it in its next call
# (owner's PC, 2026-12-08: 12 to 13 frames of 12 ms and more in six rolls and six openings with the pointer
# beside the fence, none with the pointer on it).
# A box has no graphics card to wait for, so the steps count the questions: a plain window of the steps lies
# under the resting pointer (below a full-screen layered window with whole-window alpha 0, as the overlay
# has) and counts the WM_NCHITTEST it gets. First for single window calls, then for a roll and an opening.
if (-not (Get-Variable Rounds -ErrorAction SilentlyContinue)) { $Rounds = 4 }
if (-not (Get-Variable AppEnv -ErrorAction SilentlyContinue)) { $AppEnv = '' }
# 2026-12-08: a fence that sized its window and its shadow's at every step: 81 questions in 129 frames of
# four rolls and four openings (0.63 a frame). Sized once per animation (the window at the larger of its
# two ends, the steps by the clip; the shadow's window likewise, only its picture changing): 18 in 131
# (0.14: the one new size of each window and the resize strips going and coming).
# The program sizes at every step unless PECOFENCE_SIZE_ONCE is in its environment (0.5.6: the first
# pictures of an animation after a rest reach the screen late on a PC with a graphics card, and a
# window that keeps its size shows nothing of a roll-up until they come), so 1 a frame is allowed.
# $AppEnv: NAME=VALUE;... for the program's environment (PECOFENCE_SIZE_ONCE=1 with --var
# MaxPerFrame=0.3 is the one size per animation: the suite's line pointer-asks-once).
# run.sh with a release build. About a minute.
if (-not (Get-Variable MaxPerFrame -ErrorAction SilentlyContinue)) { $MaxPerFrame = 1.0 }
Add-Type @'
using System; using System.Runtime.InteropServices; using System.Threading;
public static class Under {
  delegate IntPtr WndProc(IntPtr h, uint m, IntPtr w, IntPtr l);
  [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)] struct WNDCLASSEX { public int cbSize; public uint style; public WndProc proc; public int clsExtra, wndExtra; public IntPtr inst, icon, cursor, brush; public string menu, name; public IntPtr iconSm; }
  [StructLayout(LayoutKind.Sequential)] struct MSG { public IntPtr h; public uint m; public IntPtr w, l; public uint t; public int x, y; }
  [StructLayout(LayoutKind.Sequential)] struct PT { public int x, y; }
  [StructLayout(LayoutKind.Sequential)] struct SZ { public int cx, cy; }
  [StructLayout(LayoutKind.Sequential)] struct BMI { public int size, w, h; public short planes, bits; public int comp, img, xp, yp, used, imp; public int c0, c1, c2; }
  [StructLayout(LayoutKind.Sequential)] struct BLEND { public byte op, flags, alpha, format; }
  [DllImport("user32.dll", CharSet=CharSet.Unicode, SetLastError=true)] static extern ushort RegisterClassExW(ref WNDCLASSEX c);
  [DllImport("user32.dll", CharSet=CharSet.Unicode, SetLastError=true)] static extern IntPtr CreateWindowExW(uint ex, string cls, string name, uint style, int x, int y, int w, int h, IntPtr parent, IntPtr menu, IntPtr inst, IntPtr p);
  [DllImport("user32.dll")] static extern IntPtr DefWindowProcW(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] static extern int GetMessageW(out MSG m, IntPtr h, uint a, uint b);
  [DllImport("user32.dll")] static extern IntPtr DispatchMessageW(ref MSG m);
  [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int w, int hh, uint flags);
  [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr h, int cmd);
  [DllImport("user32.dll")] static extern bool SetLayeredWindowAttributes(IntPtr h, uint key, byte alpha, uint flags);
  [DllImport("user32.dll")] static extern bool UpdateLayeredWindow(IntPtr h, IntPtr dst, ref PT at, ref SZ size, IntPtr src, ref PT from, uint key, ref BLEND b, uint flags);
  [DllImport("user32.dll")] static extern int SetWindowRgn(IntPtr h, IntPtr rgn, bool redraw);
  [DllImport("user32.dll")] static extern IntPtr BeginDeferWindowPos(int n);
  [DllImport("user32.dll")] static extern IntPtr DeferWindowPos(IntPtr b, IntPtr h, IntPtr after, int x, int y, int w, int hh, uint flags);
  [DllImport("user32.dll")] static extern bool EndDeferWindowPos(IntPtr b);
  [DllImport("user32.dll")] static extern bool DestroyWindow(IntPtr h);
  [DllImport("user32.dll")] static extern bool PostThreadMessageW(uint tid, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] static extern int GetSystemMetrics(int i);
  [DllImport("kernel32.dll")] static extern uint GetCurrentThreadId();
  [DllImport("kernel32.dll")] static extern IntPtr GetModuleHandleW(IntPtr n);
  [DllImport("gdi32.dll")] static extern IntPtr CreateRectRgn(int a, int b, int c, int d);
  [DllImport("gdi32.dll")] static extern IntPtr CreateCompatibleDC(IntPtr dc);
  [DllImport("gdi32.dll")] static extern IntPtr CreateDIBSection(IntPtr dc, ref BMI bmi, uint usage, out IntPtr bits, IntPtr sec, uint off);
  [DllImport("gdi32.dll")] static extern IntPtr SelectObject(IntPtr dc, IntPtr o);
  static WndProc keep; static uint tid; static long asks, moves, cursors;
  public static IntPtr Floor, Cover, Plain, Other, Layer; static IntPtr mem;
  static IntPtr Proc(IntPtr h, uint m, IntPtr w, IntPtr l) {
    if (h == Floor) { if (m == 0x84) Interlocked.Increment(ref asks); else if (m == 0x200) Interlocked.Increment(ref moves); else if (m == 0x20) Interlocked.Increment(ref cursors); }
    return DefWindowProcW(h, m, w, l);
  }
  // The floor window at x, y (300 x 200), the acting windows right of it, and (cover) the full-screen layered window over them all.
  public static void Start(int x, int y, bool cover) {
    var ready = new ManualResetEvent(false);
    var t = new Thread(() => {
      tid = GetCurrentThreadId(); keep = Proc;
      var c = new WNDCLASSEX(); c.cbSize = Marshal.SizeOf(typeof(WNDCLASSEX)); c.proc = keep; c.inst = GetModuleHandleW(IntPtr.Zero); c.name = "PfUnderPointer"; RegisterClassExW(ref c);
      const uint pop = 0x90000000, tool = 0x08000080;   // WS_POPUP | WS_VISIBLE; WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE
      Floor = CreateWindowExW(tool, c.name, "floor", pop, x, y, 300, 200, IntPtr.Zero, IntPtr.Zero, c.inst, IntPtr.Zero);
      Plain = CreateWindowExW(tool, c.name, "plain", pop, x + 400, y, 200, 150, IntPtr.Zero, IntPtr.Zero, c.inst, IntPtr.Zero);
      Other = CreateWindowExW(tool, c.name, "other", pop, x + 400, y + 200, 200, 60, IntPtr.Zero, IntPtr.Zero, c.inst, IntPtr.Zero);
      Layer = CreateWindowExW(tool | 0x00080020, c.name, "layer", pop, x + 650, y, 200, 150, IntPtr.Zero, IntPtr.Zero, c.inst, IntPtr.Zero);   // WS_EX_LAYERED | WS_EX_TRANSPARENT
      var bmi = new BMI(); bmi.size = 40; bmi.w = 200; bmi.h = -300; bmi.planes = 1; bmi.bits = 32; IntPtr bits;
      mem = CreateCompatibleDC(IntPtr.Zero); SelectObject(mem, CreateDIBSection(mem, ref bmi, 0, out bits, IntPtr.Zero, 0));
      for (int i = 0; i < 200 * 300; i++) Marshal.WriteInt32(bits, i * 4, 0x40202020);
      Present(x + 650, y, 150);
      if (cover) { Cover = CreateWindowExW(tool | 0x00080000, c.name, "cover", pop, 0, 0, GetSystemMetrics(0), GetSystemMetrics(1), IntPtr.Zero, IntPtr.Zero, c.inst, IntPtr.Zero); SetLayeredWindowAttributes(Cover, 0, 0, 2); }
      ready.Set();
      MSG m; while (GetMessageW(out m, IntPtr.Zero, 0, 0) > 0) DispatchMessageW(ref m);
      foreach (var h in new[] { Cover, Layer, Other, Plain, Floor }) if (h != IntPtr.Zero) DestroyWindow(h);
    });
    t.IsBackground = true; t.Start(); ready.WaitOne(5000);
  }
  public static void Stop() { PostThreadMessageW(tid, 0x12, IntPtr.Zero, IntPtr.Zero); }
  public static long Asks { get { return Interlocked.Read(ref asks); } }
  public static long Moves { get { return Interlocked.Read(ref moves); } }
  static void Present(int x, int y, int h) { var at = new PT { x = x, y = y }; var size = new SZ { cx = 200, cy = h }; var from = new PT(); var b = new BLEND { alpha = 255, format = 1 }; UpdateLayeredWindow(Layer, IntPtr.Zero, ref at, ref size, mem, ref from, 0, ref b, 2); }
  // One call of the kind, the i-th time (so that every call changes something).
  public static void Act(string kind, int i, int x, int y) {
    const uint keep = 0x0214;   // SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOOWNERZORDER
    int d = i % 2 == 0 ? 20 : 0;
    switch (kind) {
      case "size": SetWindowPos(Plain, IntPtr.Zero, 0, 0, 200, 150 + d, keep | 2); break;
      case "move": SetWindowPos(Plain, IntPtr.Zero, x + 400 + d, y, 0, 0, keep | 1); break;
      case "same": SetWindowPos(Plain, IntPtr.Zero, 0, 0, 0, 0, keep | 3); break;
      case "size, no redraw": SetWindowPos(Plain, IntPtr.Zero, 0, 0, 200, 150 + d, keep | 2 | 8 | 0x100 | 0x400); break;
      case "show and hide": ShowWindow(Other, i % 2 == 0 ? 0 : 4); break;
      case "region": SetWindowRgn(Plain, CreateRectRgn(0, 0, 200, 100 + d), false); break;
      case "two in one batch": { var b = BeginDeferWindowPos(2); b = DeferWindowPos(b, Plain, IntPtr.Zero, 0, 0, 200, 150 + d, keep | 2); b = DeferWindowPos(b, Other, IntPtr.Zero, x + 400 + d, y + 200, 0, 0, keep | 1); EndDeferWindowPos(b); break; }
      case "layered: new size": Present(x + 650, y, 150 + d); break;
      case "layered: new place": Present(x + 650 + d, y, 150); break;
    }
  }
  public static void Repaint(int x, int y) { Present(x + 650, y, 150); }
}
'@
trap { PfTrap $_; continue }
$ux = 900; $uy = 500
function AskCount([scriptblock]$act) { Nap 150; $a = [Under]::Asks; & $act; Nap 250; return [Under]::Asks - $a }

Case 'setup: a window of the steps under the resting pointer, below a full-screen layered window'
[Under]::Start($ux, $uy, $true); Nap 400
[G]::MoveTo($ux + 150, $uy + 100); Nap 500
$a0 = [Under]::Asks; [G]::MoveTo($ux + 160, $uy + 110); Nap 300; $moved = [Under]::Asks - $a0
$idle = AskCount { Nap 1000 }
Check 'the window under the pointer hears the pointer, through the layered window over it' ($moved -ge 1) "a move of the pointer by 10 px: $moved questions"
Check 'no question while nothing changes' ($idle -eq 0) "$idle questions in a second of rest"

Case 'which single window calls make Windows ask'
$kinds = 'size', 'move', 'same', 'size, no redraw', 'show and hide', 'region', 'two in one batch', 'layered: new size', 'layered: new place', 'layered: same place and size, new picture'
$found = @(); $got = @{}
foreach ($k in $kinds) {
  $n = AskCount { for ($i = 0; $i -lt 20; $i++) { if ($k -like 'layered: same*') { [Under]::Repaint($ux, $uy) } else { [Under]::Act($k, $i, $ux, $uy) }; Nap 30 } }
  $found += "$($k): $n"; $got[$k] = $n
  Log "ASKS call | $k | 20 calls | $n questions"
}
# What a roll without questions rests on: a window that keeps its place and size is not asked about, whatever
# its picture does; every change of place, size, shape or visibility is, once per call or per batch.
Check 'a new place or size is asked about, a new picture in the same place is not' ($got['size'] -ge 15 -and $got['move'] -ge 15 -and $got['layered: new size'] -ge 15 -and $got['two in one batch'] -le 22 -and $got['same'] -eq 0 -and $got['layered: same place and size, new picture'] -eq 0) ("questions after 20 calls of each kind: " + ($found -join '; '))

Case 'a roll and an opening of a fence beside the pointer'
$uaAnim = [Anim]::Get(); [Anim]::Set($true)
foreach ($e in @($AppEnv -split ';' | Where-Object { $_ })) { $n, $v = $e -split '=', 2; Set-Item "Env:\$n" $v }
$dir = "$PfRun\many"; New-Item -ItemType Directory -Force $dir | Out-Null
1..60 | ForEach-Object { [IO.File]::WriteAllText(("$dir\f{0:D3}.txt" -f $_), 'x') }
PfStart
# 普通: the steps look at a fence on its way, and it is there for twice as long as with 快, the default.
Pf settings set rollUp.rollSpeed normal | Out-Null
Pf fence create --portal $dir --title Many --rect '40,60,420,600' | Out-Null; Start-Sleep -Seconds 4
[G]::MoveTo($ux + 150, $uy + 100); Nap 800
$fs = [IO.File]::Open((PfLogPath), 'Open', 'Read', 'ReadWrite'); $pos = $fs.Length; $fs.Close()
$rest = AskCount { Nap 1000 }
$asks = AskCount { for ($i = 0; $i -lt [int]$Rounds; $i++) { Pf fence roll Many | Out-Null; Start-Sleep -Milliseconds 700; Pf fence unroll Many | Out-Null; Start-Sleep -Milliseconds 700 } }
$fs = [IO.File]::Open((PfLogPath), 'Open', 'Read', 'ReadWrite'); $fs.Position = $pos; $text = (New-Object IO.StreamReader($fs, [Text.Encoding]::UTF8)).ReadToEnd(); $fs.Close()
$frames = 0; foreach ($m in [regex]::Matches($text, 'animation run frames=(\d+)')) { $frames += [int]$m.Groups[1].Value }
$per = if ($frames) { [math]::Round($asks / $frames, 2) } else { -1 }
Log "ASKS roll | env '$AppEnv' | $([int]$Rounds) rolls and openings | $frames frames | $asks questions | $per per frame | at rest $rest in a second"
Check 'the fence animated' ($frames -ge 8 * [int]$Rounds) "$frames frames"
Check 'Windows is not asked what is under the pointer at every frame' ($per -ge 0 -and $per -le [double]$MaxPerFrame) "$asks questions in $frames frames of $([int]$Rounds) rolls and openings: $per per frame (allowed: $MaxPerFrame); at rest $rest in a second"

Case 'cleanup'
PfQuit
[Anim]::Set($uaAnim)
[Under]::Stop()
Remove-Item -LiteralPath $dir -Recurse -Force -ErrorAction SilentlyContinue
