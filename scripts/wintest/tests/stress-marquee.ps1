# Stress round 2026-11-27, the rectangle drawn on the empty desktop and the settings window
# (findings marquee-01 to marquee-19 of the round; each part fails on df3bcdc6 and passes after
# its fix):
#   A  marquee-01  a small rectangle brings no new-fence buttons; one a fence fits in does
#   B  marquee-11  a rectangle over a locked fence offers no new fence, the locked fence stays
#   C  marquee-15  Esc while the rectangle is drawn ends it: no rectangle, no buttons
#   D  marquee-05  Ctrl + rectangle inverts the loose icons of 「桌面」 it touches
#   E  marquee-02  the buttons leave when another program's window comes to the front
#   F  marquee-14  「新建栅栏」 changes colour under the pointer and when pressed
#   G  marquee-07  a 1000 Hz mouse: CPU of a 3.2 s drag
#   H  marquee-16  the settings window closed by a sent message while it loads: no crash; it
#                  hides at once and goes when its page is in; opened again meanwhile it stays,
#                  and the page gets the keyboard once it is in the window (given to it before,
#                  5 of 28 held PecoFence 2 s, once a finger was used in the session)
#   I  marquee-18  a fence name typed in Settings and the window closed: the name is kept
#   J  marquee-20  after a click on 「新建栅栏」 the rectangle fades with the buttons
#   K  marquee-09  the buttons come beside the corner where the mouse was released
#   M  marquee-03  a press up to 4 DIPs outside a fence's edge resizes the fence
#   N  marquee-13  the folder picker of 「在此显示文件夹…」 opens at the rectangle's corner (the tray
#                  menu's at the tray); marquee-12: while it is open a file double-clicked in a
#                  fence opens and the command line is answered
#   Q  marquee-06  a rectangle in the empty edge of a loose icon's cell selects nothing; one
#                  that reaches the icon or the rows of its name selects it
#   R  marquee-08  a rectangle over 60 loose icons: most draws of 「桌面」 are of the parts that
#                  changed, and what stands after them equals a whole draw (after a hover too)
#   P  marquee-17  Alt+F4 pressed 150 to 370 ms after the settings window shows closes it
#   L  marquee-04  the settings window while its page loads: the page's background colour from the
#                  first frame, no other colour, the navigation and the title fade in
#   S  perf-01, motion-12  the rectangle reaches to where the last report put the pointer: it is
#                  drawn after one move past the drag threshold, with no report after it
#   --var Desk=shown  the parts run while Windows shows the desktop (Win+D with a window open: the
#                     desktop's window is raised over every window, the fences float over it);
#   --var Desk=left   after the desktop was shown and left so before PecoFence started. The
#                     rectangle, the new-fence buttons and 「桌面」 must work there as ever
#                     (suite lines showdesk-marquee, showdesk-marquee-left: parts A and D).
#   run.sh tests/stress-marquee.ps1                       all parts, about 5 minutes, release build
#   run.sh --var Part=ACD --var Rec=after tests/...       some parts; Rec records rec-<part>-<Rec>
#                                                         for the before / after animations
if (-not (Get-Variable Part -ErrorAction SilentlyContinue)) { $Part = 'ABCDEFGHIJKLMNPQRS' }
if (-not (Get-Variable Rec -ErrorAction SilentlyContinue)) { $Rec = '' }
. C:\pf\kit\rec.ps1
Add-Type @'
using System; using System.Diagnostics; using System.Runtime.InteropServices; using System.Threading; using System.Text;
public static class Mq {
  [DllImport("user32.dll")] static extern void mouse_event(uint f, int dx, int dy, uint d, UIntPtr e);
  [DllImport("user32.dll")] static extern int GetSystemMetrics(int i);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr FindWindowExW(IntPtr p, IntPtr a, string c, string t);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int cmd);
  [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll")] static extern uint GetGuiResources(IntPtr hProcess, uint flags);
  [StructLayout(LayoutKind.Sequential)] struct RC { public int L, T, R, B; }
  [StructLayout(LayoutKind.Sequential)] struct GTI { public int size, flags; public IntPtr active, focus, capture, menu, move, caret; public RC rc; }
  [DllImport("user32.dll")] static extern bool GetGUIThreadInfo(uint tid, ref GTI g);
  [DllImport("user32.dll")] static extern bool IsChild(IntPtr h, IntPtr c);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RC r);
  // Watches the settings window for ms: how many looks found the keyboard in the browser's window while
  // that still stood beside the client area (the page loads), and whether it is there at the end.
  public static int Early; public static bool AtEnd;
  public static void Keyboard(IntPtr h, int ms) {
    Early = 0; var sw = Stopwatch.StartNew();
    while (sw.ElapsedMilliseconds < ms) {
      var g = new GTI(); g.size = Marshal.SizeOf(g); GetGUIThreadInfo(0, ref g); AtEnd = IsChild(h, g.focus);
      IntPtr b = FindWindowExW(h, IntPtr.Zero, "Chrome_WidgetWin_0", null); RC w, c;
      if (AtEnd && IsWindowVisible(h) && b != IntPtr.Zero && GetWindowRect(h, out w) && GetWindowRect(b, out c) && c.L >= w.R - 20) Early++;
      Thread.Sleep(2);
    }
  }
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  public static void MoveTo(int x, int y) {
    int w = GetSystemMetrics(0), h = GetSystemMetrics(1);
    mouse_event(0x8001, x * 65535 / (w - 1), y * 65535 / (h - 1), 0, UIntPtr.Zero);
  }
  public static Thread Glide(int x0, int y0, int x1, int y1, int ms) {
    var t = new Thread(() => {
      var sw = Stopwatch.StartNew(); long last = -1;
      while (true) {
        long now = sw.ElapsedMilliseconds;
        if (now == last) { Thread.SpinWait(200); continue; }
        last = now;
        double k = Math.Min(1.0, now / (double)ms);
        MoveTo((int)Math.Round(x0 + (x1 - x0) * k), (int)Math.Round(y0 + (y1 - y0) * k));
        if (k >= 1.0) break;
      }
    });
    t.IsBackground = true; t.Start(); return t;
  }
  public static Thread GlideStep(int x0, int y0, int x1, int y1, int ms, int stepMs) {
    var t = new Thread(() => {
      var sw = Stopwatch.StartNew();
      while (true) {
        double k = Math.Min(1.0, sw.ElapsedMilliseconds / (double)ms);
        MoveTo((int)Math.Round(x0 + (x1 - x0) * k), (int)Math.Round(y0 + (y1 - y0) * k));
        if (k >= 1.0) break;
        long next = sw.ElapsedMilliseconds + stepMs;
        while (sw.ElapsedMilliseconds < next) Thread.SpinWait(200);
      }
    });
    t.IsBackground = true; t.Start(); return t;
  }
  // How many pixels of two grabs of the same size differ by more than 2 in a colour channel.
  public static int Differ(int[] a, int[] b) {
    int n = 0;
    for (int i = 0; i < a.Length && i < b.Length; i++) {
      int x = a[i], y = b[i];
      if (Math.Abs((x & 255) - (y & 255)) > 2 || Math.Abs(((x >> 8) & 255) - ((y >> 8) & 255)) > 2 || Math.Abs(((x >> 16) & 255) - ((y >> 16) & 255)) > 2) n++;
    }
    return n + Math.Abs(a.Length - b.Length);
  }
  public static IntPtr Vis(string cls) {
    IntPtr h = IntPtr.Zero;
    while ((h = FindWindowExW(IntPtr.Zero, h, cls, null)) != IntPtr.Zero) if (IsWindowVisible(h)) return h;
    return IntPtr.Zero;
  }
  public static int CountVis(string cls) {
    int n = 0; IntPtr h = IntPtr.Zero;
    while ((h = FindWindowExW(IntPtr.Zero, h, cls, null)) != IntPtr.Zero) if (IsWindowVisible(h)) n++;
    return n;
  }
  public static int WaitVis(string cls, int timeoutMs) {
    var sw = Stopwatch.StartNew();
    while (sw.ElapsedMilliseconds < timeoutMs) { if (Vis(cls) != IntPtr.Zero) return (int)sw.ElapsedMilliseconds; Thread.SpinWait(2000); }
    return -1;
  }
  public static int WaitGone(string cls, int timeoutMs) {
    var sw = Stopwatch.StartNew();
    while (sw.ElapsedMilliseconds < timeoutMs) { if (Vis(cls) == IntPtr.Zero) return (int)sw.ElapsedMilliseconds; Thread.SpinWait(2000); }
    return -1;
  }
  public static int WaitCount(string cls, int n, int timeoutMs) {
    var sw = Stopwatch.StartNew();
    while (sw.ElapsedMilliseconds < timeoutMs) { if (CountVis(cls) >= n) return (int)sw.ElapsedMilliseconds; Thread.SpinWait(2000); }
    return -1;
  }
  [StructLayout(LayoutKind.Sequential)] struct CURSORINFO { public int cbSize; public int flags; public IntPtr hCursor; public int x; public int y; }
  [DllImport("user32.dll")] static extern bool GetCursorInfo(ref CURSORINFO ci);
  [DllImport("user32.dll")] static extern IntPtr LoadCursorW(IntPtr inst, IntPtr name);
  public static string Cursor() {
    var ci = new CURSORINFO(); ci.cbSize = Marshal.SizeOf(typeof(CURSORINFO));
    if (!GetCursorInfo(ref ci)) return "?";
    int[] ids = { 32512, 32513, 32642, 32643, 32644, 32645, 32646, 32649, 32648 };
    string[] names = { "arrow", "ibeam", "size-nwse", "size-nesw", "size-we", "size-ns", "size-all", "hand", "no" };
    for (int i = 0; i < ids.Length; i++) if (LoadCursorW(IntPtr.Zero, (IntPtr)ids[i]) == ci.hCursor) return names[i];
    return "other:" + ci.hCursor;
  }
  public static string Res(int pid) {
    var p = Process.GetProcessById(pid); p.Refresh();
    return "handles=" + p.HandleCount + " gdi=" + GetGuiResources(p.Handle, 0) + " user=" + GetGuiResources(p.Handle, 1)
      + " threads=" + p.Threads.Count + " privateMB=" + (p.PrivateMemorySize64 / 1048576.0).ToString("F1")
      + " wsMB=" + (p.WorkingSet64 / 1048576.0).ToString("F1") + " cpuMs=" + (long)p.TotalProcessorTime.TotalMilliseconds;
  }
}
'@
$OFFER = 'PecoFence.MarqueeOffer'
function PfPid() { return (Get-Process pecofence | Select-Object -First 1).Id }
# A drag on the desktop from x0,y0 to x1,y1 in $ms ms with a move every millisecond.
function Marq($x0, $y0, $x1, $y1, $ms = 250, [switch]$NoUp) {
  [G]::MoveTo($x0, $y0); Start-Sleep -Milliseconds 120
  MDown; Start-Sleep -Milliseconds 70
  $t = [Mq]::Glide($x0, $y0, $x1, $y1, $ms); $t.Join()
  Start-Sleep -Milliseconds 50
  if (-not $NoUp) { MUp }
}
function OfferRect() { $h = [Mq]::Vis($OFFER); if ($h -eq [IntPtr]::Zero) { return $null }; return (Rect $h) }
function RS($r) { if ($null -eq $r) { return 'none' }; return "$($r.L),$($r.T),$($r.R),$($r.B)" }
function EscOffer() { [G]::Press(0x1B); [Mq]::WaitGone($OFFER, 1500) | Out-Null; Start-Sleep -Milliseconds 250 }
function FenceLines() { return (@(PfJson fence list) | Where-Object { $_ -and $_.id } | ForEach-Object { "$($_.title)[$($_.kind)] $($_.rect -join ',')" }) -join ' | ' }

Add-Type -ReferencedAssemblies System.Drawing @'
using System; using System.Collections.Generic; using System.Diagnostics; using System.Drawing; using System.Drawing.Imaging;
using System.Runtime.InteropServices; using System.Text; using System.Threading;
public static class OpenShot {
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr FindWindowW(string c, string t);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  public static string Series = "";
  static int[] Px(int x, int y, int w, int h) {
    using (var b = new Bitmap(w, h, PixelFormat.Format32bppArgb)) {
      using (var g = Graphics.FromImage(b)) g.CopyFromScreen(x, y, 0, 0, new Size(w, h));
      var d = b.LockBits(new Rectangle(0, 0, w, h), ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
      var a = new int[w * h]; Marshal.Copy(d.Scan0, a, 0, a.Length); b.UnlockBits(d); return a;
    }
  }
  static int Lum(int c) { return (((c >> 16) & 255) * 299 + ((c >> 8) & 255) * 587 + (c & 255) * 114) / 1000; }
  // Waits for the settings window, then grabs its navigation column (178 x 380 px at 100 %) for ms
  // and reads every frame against the last one and the page's background colour (sheet, 0xRRGGBB):
  //   plain    every pixel is the background colour
  //   fade     the pixels lie between the background colour and their final values, and so does the
  //            frame's brightness (the fade in; up to a tenth of the pixels may be outside: text
  //            is drawn without ClearType while it fades, and a page's own entrance moves)
  //   done     as the last frame
  //   arriving before the first plain frame: the pixels lie between what was on screen when the
  //            window showed (the first frame) and the background colour, and so does the frame's
  //            brightness: Windows brings the window in (with its animations on it fades the
  //            window in over what was there, for about 0.15 s, and starts 0.03 to 0.18 s after
  //            the window showed: 14 openings in the Windows 11 guests on 2026-12-07)
  //   other    anything else (a wrong colour)
  // Returns { plain frames, fade frames, other frames later than 200 ms after the window showed,
  // ms the plain colour stood, ms the fade took, colour of the plain frames or -1 when they differ,
  // background colour of the finished page, lowest and highest mean brightness after those 200 ms,
  // ms of the last frame in which Windows was still bringing the window in (-1: none),
  // frames that show the finished page }.
  public static int[] Run(int ms, int sheet) {
    var sw = Stopwatch.StartNew(); IntPtr h = IntPtr.Zero;
    while (sw.ElapsedMilliseconds < 20000) { h = FindWindowW("PecoFence.Settings", null); if (h != IntPtr.Zero && IsWindowVisible(h)) break; h = IntPtr.Zero; Thread.Sleep(2); }
    if (h == IntPtr.Zero) return new int[] { -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1 };
    RECT r; GetWindowRect(h, out r);
    int x = r.L + 12, y = r.T + 44, w = 178, hh = 380, n = w * hh;
    var frames = new List<int[]>(); var at = new List<long>(); sw.Restart();
    while (sw.ElapsedMilliseconds < ms) { at.Add(sw.ElapsedMilliseconds); frames.Add(Px(x, y, w, hh)); }
    var last = frames[frames.Count - 1];
    long lastSum = 0; for (int k = 0; k < n; k++) lastSum += Lum(last[k] & 0xFFFFFF);
    var first = frames[0];
    long firstSum = 0; for (int k = 0; k < n; k++) firstSum += Lum(first[k] & 0xFFFFFF);
    int lastLum = (int)(lastSum / n), sheetLum = Lum(sheet), firstLum = (int)(firstSum / n);
    int plain = 0, fade = 0, other = 0, colour = -2, lo = 255, hi = 0; long plainFrom = -1, plainTo = -1, fadeFrom = -1, fadeTo = -1, arrived = -1; int finished = 0;
    var sb = new StringBuilder();
    for (int f = 0; f < frames.Count; f++) {
      var px = frames[f]; int offSheet = 0, offLast = 0, outside = 0, outsideFirst = 0; long sum = 0;
      for (int k = 0; k < n; k++) {
        int p = px[k] & 0xFFFFFF, q = last[k] & 0xFFFFFF, d = first[k] & 0xFFFFFF; sum += Lum(p);
        bool s = false, l = false, o = false, a = false;
        for (int c = 0; c <= 16; c += 8) {
          int v = (p >> c) & 255, sv = (sheet >> c) & 255, lv = (q >> c) & 255, dv = (d >> c) & 255;
          if (Math.Abs(v - sv) > 6) s = true;
          if (Math.Abs(v - lv) > 24) l = true;
          if (v < Math.Min(sv, lv) - 16 || v > Math.Max(sv, lv) + 16) o = true;
          if (v < Math.Min(sv, dv) - 16 || v > Math.Max(sv, dv) + 16) a = true;
        }
        if (s) offSheet++; if (l) offLast++; if (o) outside++; if (a) outsideFirst++;
      }
      int mean = (int)(sum / n); string kind;
      if (offSheet <= 20) { kind = "plain"; plain++; if (plainFrom < 0) plainFrom = at[f]; plainTo = at[f];
        int c0 = px[5 * w + 5] & 0xFFFFFF; colour = colour == -2 || colour == c0 ? c0 : -1; }
      else if (offLast <= 40) { kind = "done"; finished++; }
      else if (plainFrom < 0 && outsideFirst <= n / 10 && mean >= Math.Min(sheetLum, firstLum) - 4 && mean <= Math.Max(sheetLum, firstLum) + 4) kind = "arriving";
      else if (outside <= n / 10 && mean >= Math.Min(sheetLum, lastLum) - 4 && mean <= Math.Max(sheetLum, lastLum) + 4) { kind = "fade"; fade++; if (fadeFrom < 0) fadeFrom = at[f]; fadeTo = at[f]; }
      else { kind = "other"; if (at[f] > 200) other++; }
      if (at[f] > 200) { lo = Math.Min(lo, mean); hi = Math.Max(hi, mean); }
      if (kind == "arriving") arrived = at[f];
      sb.Append(at[f] + ":" + kind + ":" + mean + " ");
    }
    Series = sb.ToString().Trim();
    int pageBg = last[(hh - 6) * w + 5] & 0xFFFFFF;
    return new int[] { plain, fade, other, plainFrom < 0 ? 0 : (int)(plainTo - plainFrom), fadeFrom < 0 ? 0 : (int)(fadeTo - fadeFrom), colour, pageBg, lo, hi, (int)arrived, finished };
  }
}
'@

function RecOn($name, $x, $y, $w, $h, $fps = 30) { if ($Rec) { RecStart "$name-$Rec" -X $x -Y $y -W $w -H $h -Fps $fps -InMemory; Start-Sleep -Milliseconds 400 } }
function RecStep($text) { if ($Rec) { RecMark $text } }
function RecOff() { if ($Rec) { Start-Sleep -Milliseconds 500; RecStop } }
function SettingsWin() { return [G]::FindWindowW('PecoFence.Settings', [NullString]::Value) }
function CloseSettings() {
  $h = SettingsWin; $res = [IntPtr]::Zero
  if ($h -ne [IntPtr]::Zero) { [G]::SendMessageTimeoutW($h, 0x10, [IntPtr]0, [IntPtr]0, 2, 5000, [ref]$res) | Out-Null }
  for ($i = 0; $i -lt 50 -and (SettingsWin) -ne [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 100 }
}
# The files selected in the fence that has the keyboard, read with Ctrl+C.
function SelNames() {
  [Windows.Forms.Clipboard]::Clear(); Start-Sleep -Milliseconds 150
  Chord 0x11 0x43; Start-Sleep -Milliseconds 500
  return ((@(ClipFiles) | ForEach-Object { [IO.Path]::GetFileNameWithoutExtension($_) } | Sort-Object) -join ',')
}
# The frames outside the fences' edges that are on screen (one for a fence with an edge to resize).
function GrabFrames() { return [Mq]::CountVis('PecoFence.GrabEdge') }
function FenceWin($title) { return (@([W]::Tops('PecoFence.Fence')) | Where-Object { [W]::Title($_) -eq $title } | Select-Object -First 1) }
function Titles() { return ((@(PfJson fence list) | Where-Object { $_ -and $_.id } | ForEach-Object { $_.title }) -join ',') }

Case 'setup'
CloseWindows
[Anim]::Set($true)
$wp0 = (Get-ItemProperty 'HKCU:\Control Panel\Desktop').WallPaper
$made = @()
function SmNotepad() { Start-Process notepad.exe; for ($i = 0; $i -lt 60 -and -not (@([W]::Tops('Notepad')).Count); $i++) { Start-Sleep -Milliseconds 250 }; Start-Sleep -Seconds 1 }
if ($Desk -eq 'left') { SmNotepad; Chord 0x5B 0x44; Start-Sleep -Seconds 2; Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep -Seconds 1 }
PfStart -Lang 'zh-CN'
Start-Sleep -Seconds 5
Pf settings set featureTips false | Out-Null
Start-Sleep -Seconds 1
# The loose icons are made while PecoFence runs: it gives them the first free cells, one
# column from the top. Made before its start they stood where Windows had put them, and
# that depends on what the job before left on the desktop (a1 in the fifth row, a5 and a6
# in the next column: part D then framed other icons than it meant).
foreach ($n in @('a1.pf3', 'a2.pf3', 'a3.pf3', 'a4.pf3', 'a5.pf3', 'a6.pf3')) { $made += (DeskFile $n) }
Start-Sleep -Seconds 3
$fq = FreeRect 520 400 700 300
Check 'setup: a free 520 x 400 piece of desktop' ($null -ne $fq) "rect=$fq"
$X0 = $fq[0] + 40; $Y0 = $fq[1] + 40
DeskClick $X0 $Y0 | Out-Null
if ($Desk -eq 'shown') {
  SmNotepad; Chord 0x5B 0x44
  # In a session driven by sent keys the minimized window may keep the foreground: the bare
  # desktop is clicked then, as a person's hand would be there.
  if (-not (PfWaitLog 'show desktop: floating the fences above the raised desktop' 4)) { DeskClick $X0 $Y0 | Out-Null; $null = PfWaitLog 'show desktop: floating the fences above the raised desktop' 4 }
  Start-Sleep -Seconds 1
}
if ($Desk) {
  $floats = @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'show desktop: floating the fences above the raised desktop' }).Count
  Check "setup: the desktop is ${Desk}: a window sent to the bottom of all windows stands under the desktop's window" (-not [W]::BottomIsAboveDesktop()) "PecoFence's log says that its fences float over the raised desktop: $floats time(s); in front: $([W]::Info([G]::GetForegroundWindow()))"
}

function PartA() {
  trap { PfTrap $_; continue }
  Case 'A marquee-01: the smallest rectangle that offers a fence'
  DeskClick $X0 $Y0 | Out-Null
  RecOn 'A' ($fq[0] - 150) $fq[1] 670 400
  RecStep '拖一个放得下栅栏的矩形（300 × 200 像素）'
  Marq $X0 $Y0 ($X0 + 300) ($Y0 + 200) 400
  $large = [Mq]::WaitVis($OFFER, 900)
  Start-Sleep -Milliseconds 1500
  EscOffer
  RecStep '再随手拖一个小矩形（100 × 100 像素）'
  Marq $X0 $Y0 ($X0 + 100) ($Y0 + 100) 300
  $small = [Mq]::WaitVis($OFFER, 900)
  Start-Sleep -Milliseconds 700
  RecOff
  EscOffer
  Check 'A a 100 x 100 rectangle brings no buttons' ($small -lt 0) "offer after $small ms"
  Check 'A a 300 x 200 rectangle offers a new fence' ($large -ge 0) "offer after $large ms"
  $seen = @()
  # Feedback #310: a row or a column of icons under the smallest fence (160 x 128) offers one too.
  foreach ($wh in @(@(79, 200), @(200, 63), @(159, 127), @(159, 200), @(200, 127), @(160, 128))) {
    Marq $X0 $Y0 ($X0 + $wh[0]) ($Y0 + $wh[1]) 150
    $seen += "$($wh[0])x$($wh[1]):$([Mq]::WaitVis($OFFER, 700) -ge 0)"
    EscOffer
  }
  Check 'A the limit at 100 %: 160 one way and half the smallest fence (80 or 64) the other way' (($seen -join ' ') -eq '79x200:False 200x63:False 159x127:False 159x200:True 200x127:True 160x128:True') ($seen -join ' ')
  # Feedback #310: the log a report carries says for each rectangle that touched nothing how
  # large it was, how large the smallest fence is and what came of it (19 of the reporter's 28
  # rectangles brought no buttons, and no line said why).
  $why = @(Get-Content (ShareLog) -Encoding UTF8 -ErrorAction SilentlyContinue | Where-Object { $_ -match 'the fence it offers.*fence_w=160 fence_h=128.*offers=false' }).Count
  Check 'A the shareable log says for a rectangle without buttons how large it was and how large the smallest fence is' ($why -ge 3) "lines with offers=false: $why"
}
if ($Part -match 'A') { PartA }

function PartB() {
  trap { PfTrap $_; continue }
  Case 'B marquee-11: a rectangle over a locked fence'
  Pf fence create --title '已锁定' --rect "$($X0 + 70),$($Y0 + 60),240,150" | Out-Null
  # Files of its own, gone with the fence: left on the desktop they stand where Windows has them,
  # beside the icons the parts D and Q draw around (feedback #357).
  $two = @('说明.txt', '预算表.txt' | ForEach-Object { DeskFile $_ }); $script:made += $two
  Start-Sleep -Seconds 3
  Pf item move '说明.txt' '预算表.txt' --to '已锁定' | Out-Null
  Pf fence set '已锁定' locked true | Out-Null
  Start-Sleep -Seconds 1
  DeskClick ($X0 - 20) ($Y0 + 330) | Out-Null
  $was = Rect (FenceWin '已锁定')
  RecOn 'B' $fq[0] $fq[1] 520 520
  RecStep '在锁定的栅栏上拖出一个把它包住的矩形'
  Marq $X0 $Y0 ($X0 + 400) ($Y0 + 250) 400
  $btns = [Mq]::WaitVis($OFFER, 900); $or = OfferRect
  Start-Sleep -Milliseconds 1000
  RecStep '如果出现按钮，就点「新建栅栏」'
  if ($or) {
    [Mq]::MoveTo($or.R - 40, [int](($or.T + $or.B) / 2)); Start-Sleep -Milliseconds 400; MDown; Start-Sleep -Milliseconds 30; MUp
    [Mq]::WaitVis('PecoFence.Rename', 2500) | Out-Null; Start-Sleep -Milliseconds 500; [G]::Press(0x1B)
  }
  Start-Sleep -Milliseconds 1800
  RecOff
  $now = Rect (FenceWin '已锁定')
  Check 'B a rectangle over a locked fence brings no buttons' ($btns -lt 0) "offer after $btns ms"
  Check 'B the locked fence stays where it is' ((RS $now) -eq (RS $was)) "was $(RS $was), now $(RS $now); fences: $(Titles)"
  $new = @(PfJson fence list) | Where-Object { $_ -and $_.title -eq '新栅栏' } | Select-Object -First 1
  if ($new) { Pf fence delete $new.id | Out-Null }
  Pf fence set '已锁定' locked false | Out-Null
  Remove-Item -LiteralPath $two -Force -ErrorAction SilentlyContinue; Start-Sleep -Milliseconds 1500
  Pf fence delete '已锁定' | Out-Null
  Start-Sleep -Milliseconds 800
}
if ($Part -match 'B') { PartB }

function PartC() {
  trap { PfTrap $_; continue }
  Case 'C marquee-15: Esc while the rectangle is drawn'
  DeskClick $X0 $Y0 | Out-Null
  RecOn 'C' $fq[0] $fq[1] 520 400
  RecStep '按住鼠标拖出矩形'
  [G]::MoveTo($X0, $Y0); Start-Sleep -Milliseconds 200; MDown; Start-Sleep -Milliseconds 70
  $th = [Mq]::Glide($X0, $Y0, $X0 + 220, $Y0 + 160, 400); $th.Join(); Start-Sleep -Milliseconds 500
  $drawn = ([Mq]::Vis('PecoFence.MarqueeBand') -ne [IntPtr]::Zero)
  RecStep '不松手，按一下 Esc'
  [G]::Press(0x1B)
  $gone = [Mq]::WaitGone('PecoFence.MarqueeBand', 1000)
  Start-Sleep -Milliseconds 900
  RecStep '继续拖，然后松开'
  $th = [Mq]::Glide($X0 + 220, $Y0 + 160, $X0 + 420, $Y0 + 280, 500); $th.Join(); Start-Sleep -Milliseconds 300
  $again = ([Mq]::Vis('PecoFence.MarqueeBand') -ne [IntPtr]::Zero)
  MUp
  $btns = [Mq]::WaitVis($OFFER, 900)
  Start-Sleep -Milliseconds 1500
  RecOff
  EscOffer
  Check 'C Esc takes the rectangle away while the button is still down' ($drawn -and $gone -ge 0 -and $gone -le 300) "drawn before Esc=$drawn; gone $gone ms after Esc"
  Check 'C the rest of the drag draws nothing and offers nothing' (-not $again -and $btns -lt 0) "rectangle again=$again; offer after $btns ms"
  Marq $X0 $Y0 ($X0 + 300) ($Y0 + 200) 200
  $next = [Mq]::WaitVis($OFFER, 900)
  EscOffer
  Check 'C the next rectangle is drawn and offers a fence as usual' ($next -ge 0) "offer after $next ms"
}
if ($Part -match 'C') { PartC }

function BandRect() {
  # What the rectangle's four edge windows span (its wash window covers the monitors).
  $sw = [Windows.Forms.Screen]::PrimaryScreen.Bounds.Width
  $l = 99999; $t = 99999; $r = -99999; $b = -99999; $n = 0
  foreach ($h in @([W]::Tops('PecoFence.MarqueeBand'))) {
    $q = Rect $h
    if (($q.R - $q.L) -ge $sw) { continue }
    $n++; $l = [math]::Min($l, $q.L); $t = [math]::Min($t, $q.T); $r = [math]::Max($r, $q.R); $b = [math]::Max($b, $q.B)
  }
  if ($n -lt 4) { return $null }
  return @($l, $t, $r, $b)
}
function PartS() {
  trap { PfTrap $_; continue }
  Case 'S perf-01, motion-12: the rectangle reaches to where the last report put the pointer'
  DeskClick $X0 $Y0 | Out-Null
  [G]::MoveTo($X0, $Y0); Start-Sleep -Milliseconds 300; MDown; Start-Sleep -Milliseconds 150
  # one report past the drag threshold, and nothing after it
  [G]::MoveTo($X0 + 40, $Y0 + 40); Start-Sleep -Milliseconds 150
  $b1 = BandRect
  [G]::MoveTo($X0 + 90, $Y0 + 70); Start-Sleep -Milliseconds 150
  $b2 = BandRect
  MUp; Start-Sleep -Milliseconds 400
  EscOffer
  # the border is 1 px wide at 100 %, its hairline 1 px outside the rectangle
  $ok1 = $b1 -and [math]::Abs($b1[2] - ($X0 + 41)) -le 1 -and [math]::Abs($b1[3] - ($Y0 + 41)) -le 1
  $ok2 = $b2 -and [math]::Abs($b2[2] - ($X0 + 91)) -le 1 -and [math]::Abs($b2[3] - ($Y0 + 71)) -le 1
  Check 'S after one move past the drag threshold the rectangle is drawn and reaches to the pointer' $ok1 "pressed at $X0,$Y0, pointer at $($X0 + 40),$($Y0 + 40); rectangle on screen: $(if ($b1) { $b1 -join ',' } else { 'none' })"
  Check 'S after the next move it reaches to the pointer again' $ok2 "pointer at $($X0 + 90),$($Y0 + 70); rectangle on screen: $(if ($b2) { $b2 -join ',' } else { 'none' })"
}
if ($Part -match 'S') { PartS }

function PartD() {
  trap { PfTrap $_; continue }
  Case 'D marquee-05: Ctrl inverts the loose icons'
  $pts = @()
  foreach ($n in 1..6) { $pts += , (ItemPt '桌面' "a$n.pf3") }
  $pts = @($pts | Sort-Object { $_[1] })
  $ix = $pts[0][0]
  DeskClick 600 780 | Out-Null
  RecOn 'D' 0 ($pts[0][1] - 60) 320 560
  RecStep '框选第 2、3 个图标'
  Marq ($ix + 62) ($pts[1][1] - 30) ($ix - 20) ($pts[2][1] + 20) 400
  Start-Sleep -Milliseconds 900
  $plain = SelNames
  RecStep '按住 Ctrl，框选第 3、4 个图标'
  [G]::KeyDown(0x11); Start-Sleep -Milliseconds 80
  Marq ($ix + 62) ($pts[2][1] - 30) ($ix - 20) ($pts[3][1] + 20) 400
  Start-Sleep -Milliseconds 150; [G]::KeyUp(0x11); Start-Sleep -Milliseconds 1200
  [G]::MoveTo($ix + 200, $pts[5][1]); Start-Sleep -Milliseconds 600
  RecOff
  $ctrl = SelNames
  [G]::KeyDown(0x10); Start-Sleep -Milliseconds 80
  Marq ($ix + 62) ($pts[4][1] - 30) ($ix - 20) ($pts[4][1] + 20) 250
  Start-Sleep -Milliseconds 150; [G]::KeyUp(0x10); Start-Sleep -Milliseconds 500
  $shift = SelNames
  DeskClick 600 780 | Out-Null
  Check 'D a plain rectangle selects the icons it touches' ($plain -eq 'a2,a3') "[$plain]"
  Check 'D Ctrl takes a selected icon out and puts another in (Explorer: a2,a4)' ($ctrl -eq 'a2,a4') "[$ctrl]"
  Check 'D Shift adds' ($shift -eq 'a2,a4,a5') "[$shift]"
}
if ($Part -match 'D') { PartD }

function PartE() {
  trap { PfTrap $_; continue }
  Case 'E marquee-02: another window comes to the front'
  $np = Start-Process notepad -PassThru
  Start-Sleep -Seconds 2
  $nh = (Get-Process -Id $np.Id).MainWindowHandle
  [L]::MoveWindow($nh, $fq[0] + 60, $fq[1] + 20, 440, 360, $true) | Out-Null
  Start-Sleep -Milliseconds 400
  [Mq]::ShowWindow($nh, 6) | Out-Null
  Start-Sleep -Milliseconds 800
  DeskClick $X0 $Y0 | Out-Null
  RecOn 'E' $fq[0] $fq[1] 520 400
  RecStep '在桌面上拖出矩形，按钮出现'
  Marq $X0 $Y0 ($X0 + 380) ($Y0 + 250) 400
  $shown = [Mq]::WaitVis($OFFER, 1500)
  Start-Sleep -Milliseconds 700
  RecStep '用键盘切到记事本（Alt+Tab）'
  [Mq]::ShowWindow($nh, 9) | Out-Null
  [G]::SetForegroundWindow($nh) | Out-Null
  $gone = [Mq]::WaitGone($OFFER, 900)
  Start-Sleep -Milliseconds 300
  RecOff
  # Still there: how much longer (the recording took about 0.6 s of it).
  if ($gone -lt 0) { $gone = 1800 + [Mq]::WaitGone($OFFER, 4000) }
  $front = Fg
  Stop-Process -Id $np.Id -Force -ErrorAction SilentlyContinue
  Start-Sleep -Milliseconds 600
  Check 'E the buttons leave within half a second of the other window' ($shown -ge 0 -and $gone -ge 0 -and $gone -le 500) "shown after $shown ms; gone about $gone ms after Notepad was asked to the front (front: $front)"
  DeskClick $X0 $Y0 | Out-Null
  Marq $X0 $Y0 ($X0 + 380) ($Y0 + 250) 200
  $shown = [Mq]::WaitVis($OFFER, 1500); Start-Sleep -Milliseconds 1500
  $stays = ([Mq]::Vis($OFFER) -ne [IntPtr]::Zero)
  EscOffer
  Check 'E on the desktop they stay their three seconds' ($shown -ge 0 -and $stays) "shown after $shown ms; there 1.5 s later=$stays"
}
if ($Part -match 'E') { PartE }

function PartF() {
  trap { PfTrap $_; continue }
  Case 'F marquee-14: the new-fence button answers the pointer'
  GreyWallpaper; Start-Sleep -Seconds 2
  DeskClick $X0 $Y0 | Out-Null
  Marq $X0 $Y0 ($X0 + 380) ($Y0 + 250) 200
  $shown = [Mq]::WaitVis($OFFER, 1500); $or = OfferRect
  $my = [int](($or.T + $or.B) / 2)
  RecOn 'F' ($or.L - 30) ($or.T - 24) (($or.R - $or.L) + 60) (($or.B - $or.T) + 48)
  RecStep '指针在按钮旁边'
  [G]::MoveTo($or.R - 60, $or.B + 16); Start-Sleep -Milliseconds 900
  $rest = MeanRgb ([Px]::Grab($or.R - 10, $my - 6, 6, 12))
  RecStep '指针移到「新建栅栏」上'
  [G]::MoveTo($or.R - 60, $my); Start-Sleep -Milliseconds 1100
  $hover = MeanRgb ([Px]::Grab($or.R - 10, $my - 6, 6, 12))
  RecStep '按住鼠标'
  MDown; Start-Sleep -Milliseconds 1100
  $down = MeanRgb ([Px]::Grab($or.R - 10, $my - 6, 6, 12))
  RecOff
  [G]::MoveTo($or.R - 60, $or.B + 40); Start-Sleep -Milliseconds 150; MUp
  EscOffer
  [G]::SystemParametersInfoW(0x14, 0, $wp0, 3) | Out-Null
  Start-Sleep -Seconds 2
  $dh = [math]::Abs($hover[0] - $rest[0]) + [math]::Abs($hover[1] - $rest[1]) + [math]::Abs($hover[2] - $rest[2])
  $dp = [math]::Abs($down[0] - $hover[0]) + [math]::Abs($down[1] - $hover[1]) + [math]::Abs($down[2] - $hover[2])
  Check 'F under the pointer the button changes colour by 30 levels or more (three channels together)' ($dh -ge 30) "rest $($rest -join ','), under the pointer $($hover -join ','): $dh"
  Check 'F pressed it changes by 30 more' ($dp -ge 30) "pressed $($down -join ','): $dp"
}
if ($Part -match 'F') { PartF }

function PartG() {
  trap { PfTrap $_; continue }
  Case 'G marquee-07: a mouse that reports 1000 times a second'
  $ctl = [G]::FindWindowW('PecoFence.Control', [NullString]::Value)
  $proc = Get-Process -Id (PfPid)
  $cpu = @(); $ping = 0
  foreach ($i in 1..3) {
    DeskClick 1290 800 | Out-Null
    [G]::MoveTo(1290, 800); Start-Sleep -Milliseconds 300
    $proc.Refresh(); $c0 = $proc.TotalProcessorTime.TotalMilliseconds
    MDown; Start-Sleep -Milliseconds 70
    $th = [Mq]::GlideStep(1290, 800, 200, 12, 3000, 1)
    $ping = [math]::Max($ping, [Th]::MaxPing($ctl, 3000))
    $th.Join(); Start-Sleep -Milliseconds 100
    $proc.Refresh(); $cpu += [int]($proc.TotalProcessorTime.TotalMilliseconds - $c0)
    MUp; Start-Sleep -Milliseconds 300; EscOffer
  }
  $mid = ($cpu | Sort-Object)[1]
  Log "G-CPU $Rec $($cpu -join ',') ping $ping"
  Check 'G a 3.2 s drag costs under 1.2 s of CPU (2.0 to 2.3 s before)' ($mid -lt 1200) "CPU ms of three drags: $($cpu -join ', '); UI thread longest answer $ping ms"
}
if ($Part -match 'G') { PartG }

function PartH() {
  trap { PfTrap $_; continue }
  Case 'H marquee-16: the settings window closed by a message while it loads'
  # Closes 5 ms apart, from before the browser is there to after its page is in the window.
  # A close 0.15 to 0.2 s after the page was handed to the browser ended PecoFence inside
  # WebView2 when the page's load came to its end (0xc0000005 at EmbeddedBrowserWebView.dll,
  # since 0.4.0: about 5 of 100 closes sent 0.25 to 0.5 s after the window showed). This part
  # sent 30 closes at 0.23 to 0.37 s before, which met it only on boxes with a slow disk.
  $crashes = 0; $at = @(); $n = 0
  for ($d = 230; $d -le 520; $d += 5) {
    if (-not (PfAlive)) { PfStart -Lang 'zh-CN'; Start-Sleep -Seconds 4 }
    $n++
    Start-Process "$PfApp\pecofence-cli.exe" -ArgumentList 'settings', 'open-ui' -WindowStyle Hidden | Out-Null
    $h = [IntPtr]::Zero
    for ($k = 0; $k -lt 400 -and ($h -eq [IntPtr]::Zero -or -not [G]::IsWindowVisible($h)); $k++) { $h = SettingsWin; Start-Sleep -Milliseconds 5 }
    Start-Sleep -Milliseconds $d
    $res = [IntPtr]::Zero
    [G]::SendMessageTimeoutW($h, 0x10, [IntPtr]0, [IntPtr]0, 2, 5000, [ref]$res) | Out-Null
    Start-Sleep -Milliseconds 900
    if (-not (PfAlive)) { $crashes++; $at += $d }
    elseif ((SettingsWin) -ne [IntPtr]::Zero) { CloseSettings; Start-Sleep -Milliseconds 300 }
  }
  $panics = @(PfLogAll | Where-Object { $_ -cmatch 'PANIC location' }).Count
  $restarted = -not (PfAlive)
  if ($restarted) { PfStart -Lang 'zh-CN'; Start-Sleep -Seconds 4 }
  Check "H $n closes sent 0.23 to 0.52 s after the window showed: PecoFence goes on" ($crashes -eq 0 -and $panics -eq 0) "gone $crashes times (closed after $($at -join ', ') ms); panic lines $panics"
  # The log of this run (a crash starts another): a window closed while its page loads hides
  # at once and is destroyed when the page is in it.
  $log = @(Get-Content (PfLogPath) -Encoding UTF8)
  $hid = @($log | Where-Object { $_ -match 'close asked while the page loads' }).Count
  $went = @($log | Where-Object { $_ -match 'the window asked to close while it loaded goes now' -and $_ -match 'reopened=false' }).Count
  Check 'H a window closed while its page loads hides at once and goes when the page is in it' ($restarted -or ($hid -ge 10 -and $went -eq $hid)) "hidden while the page loads: $hid; gone at the end of the load: $went"

  Case 'H the settings window opened again while it waits hidden'
  # The close 0.3 s after the window showed, the command line's open right behind it: it
  # arrives while the hidden window waits for its page, or just after it went.
  $again = 0; $shown = 0; $keys = @()
  foreach ($i in 1..5) {
    $before = @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'goes now unless it was opened again' -and $_ -match 'reopened=true' }).Count
    Start-Process "$PfApp\pecofence-cli.exe" -ArgumentList 'settings', 'open-ui' -WindowStyle Hidden | Out-Null
    $h = [IntPtr]::Zero
    for ($k = 0; $k -lt 400 -and ($h -eq [IntPtr]::Zero -or -not [G]::IsWindowVisible($h)); $k++) { $h = SettingsWin; Start-Sleep -Milliseconds 5 }
    Start-Sleep -Milliseconds 300
    $res = [IntPtr]::Zero
    [G]::SendMessageTimeoutW($h, 0x10, [IntPtr]0, [IntPtr]0, 2, 5000, [ref]$res) | Out-Null
    Start-Process "$PfApp\pecofence-cli.exe" -ArgumentList 'settings', 'open-ui' -WindowStyle Hidden | Out-Null
    [Mq]::Keyboard($h, 2500)
    $w = SettingsWin
    if ($w -ne [IntPtr]::Zero -and [G]::IsWindowVisible($w)) { $shown++ }
    if ($w -eq $h) { $keys += "$([Mq]::Early) $([Mq]::AtEnd)" }
    $again += @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'goes now unless it was opened again' -and $_ -match 'reopened=true' }).Count - $before
    CloseSettings; Start-Sleep -Milliseconds 600
  }
  Check 'H opened again right behind the close, five times: a settings window is open each time, PecoFence goes on' ($shown -eq 5 -and (PfAlive)) "open and shown $shown of 5; the hidden window itself was shown again $again times"
  Check 'H the hidden window that is opened again stays, with its page' ($again -ge 1) "$again of 5 opens came while the window waited hidden"
  # An ordinary open: the same.
  Start-Process "$PfApp\pecofence-cli.exe" -ArgumentList 'settings', 'open-ui' -WindowStyle Hidden | Out-Null
  $h = [IntPtr]::Zero; for ($k = 0; $k -lt 400 -and $h -eq [IntPtr]::Zero; $k++) { $h = SettingsWin; Start-Sleep -Milliseconds 5 }
  [Mq]::Keyboard($h, 2500); $keys += "$([Mq]::Early) $([Mq]::AtEnd)"; CloseSettings
  Check 'H the page gets the keyboard once it is in the window, opened again while it loads and at an ordinary open' ($keys.Count -ge 2 -and @($keys | Where-Object { $_ -ne '0 True' }).Count -eq 0) "looks with the keyboard in the page before that, and whether the page has it at the end: $($keys -join ', ')"
}
if ($Part -match 'H') { PartH }

function PartI() {
  trap { PfTrap $_; continue }
  Case 'I marquee-18: a fence name typed in Settings, then the window closed'
  # The clicks: 栅栏 in the navigation, the first fence of the list beside the settings (0.5.7), its name box.
  DeskClick $X0 $Y0 | Out-Null
  Pf settings open-ui | Out-Null
  $h = WaitWin 'PecoFence.Settings' 15; Start-Sleep -Seconds 4
  $sr = Rect $h
  [G]::Click($sr.L + 75, $sr.T + 244); Start-Sleep -Milliseconds 1200
  RecOn 'I' 320 0 1280 760 15
  RecStep '在设置的「栅栏」页把「程序」改名为「常用程序」'
  [G]::Click($sr.L + 345, $sr.T + 178); Start-Sleep -Milliseconds 700; [G]::Click($sr.L + 796, $sr.T + 146); Start-Sleep -Milliseconds 400
  Chord 0x11 0x41; Start-Sleep -Milliseconds 100
  [G]::Type('常用程序'); Start-Sleep -Milliseconds 1500
  RecStep '不按 Enter，直接点窗口的关闭按钮'
  [G]::MoveTo($sr.R - 23, $sr.T + 15); Start-Sleep -Milliseconds 500; MDown; Start-Sleep -Milliseconds 20; MUp
  Start-Sleep -Milliseconds 2500
  RecOff
  $closed = ((SettingsWin) -eq [IntPtr]::Zero)
  $names = Titles
  Check 'I the close button closes the window' $closed "settings window gone=$closed"
  Check 'I the name typed before the close button is kept' ($names -match '常用程序') "fences: $names"
  Pf settings open-ui | Out-Null
  $h = WaitWin 'PecoFence.Settings' 15; Start-Sleep -Seconds 3
  $sr = Rect $h
  [G]::Click($sr.L + 75, $sr.T + 244); Start-Sleep -Milliseconds 1200
  [G]::Click($sr.L + 345, $sr.T + 178); Start-Sleep -Milliseconds 700; [G]::Click($sr.L + 796, $sr.T + 146); Start-Sleep -Milliseconds 400
  Chord 0x11 0x41; Start-Sleep -Milliseconds 100
  [G]::Type('我的程序'); Start-Sleep -Milliseconds 600
  Chord 0x12 0x73; Start-Sleep -Milliseconds 2000
  $names = Titles
  Check 'I the name typed before Alt+F4 is kept' ($names -match '我的程序' -and (SettingsWin) -eq [IntPtr]::Zero) "fences: $names"
  Pf settings open-ui | Out-Null
  $h = WaitWin 'PecoFence.Settings' 15; Start-Sleep -Seconds 3
  $res = [IntPtr]::Zero
  [G]::SendMessageTimeoutW($h, 0x10, [IntPtr]0, [IntPtr]0, 2, 5000, [ref]$res) | Out-Null
  Start-Sleep -Milliseconds 40
  Pf settings open-ui | Out-Null
  Start-Sleep -Milliseconds 1500
  $h2 = SettingsWin
  Check 'I opened again right after a close: a settings window is open and shown' ($h2 -ne [IntPtr]::Zero -and [G]::IsWindowVisible($h2)) "window=$h2 visible=$([G]::IsWindowVisible($h2)) fg=$(Fg)"
  CloseSettings
}
if ($Part -match 'I') { PartI }

function PartJ() {
  trap { PfTrap $_; continue }
  Case 'J the rectangle fades with the buttons after a click on new fence'
  $seen = @()
  foreach ($anim in @($true, $false)) {
    [Anim]::Set($anim); Start-Sleep -Milliseconds 600
    DeskClick $X0 $Y0 | Out-Null
    Marq $X0 $Y0 ($X0 + 300) ($Y0 + 200) 250
    $shown = [Mq]::WaitVis($OFFER, 1500); $or = OfferRect
    Start-Sleep -Milliseconds 500
    if ($anim) { RecOn 'J' $fq[0] $fq[1] 520 400; RecStep '矩形和两个按钮还在' }
    [Mq]::MoveTo($or.R - 40, [int](($or.T + $or.B) / 2)); Start-Sleep -Milliseconds 600
    if ($anim) { RecStep '点「新建栅栏」' }
    MDown; Start-Sleep -Milliseconds 20; MUp
    Start-Sleep -Milliseconds 60
    $at60 = ([Mq]::Vis('PecoFence.MarqueeBand') -ne [IntPtr]::Zero)
    $gone = [Mq]::WaitGone('PecoFence.MarqueeBand', 1500)
    [Mq]::WaitVis('PecoFence.Rename', 2500) | Out-Null; Start-Sleep -Milliseconds 800
    if ($anim) { RecOff }
    [G]::Press(0x1B); Start-Sleep -Milliseconds 500
    $new = @(PfJson fence list) | Where-Object { $_ -and $_.title -eq '新栅栏' } | Select-Object -First 1
    if ($new) { Pf fence delete $new.id | Out-Null }
    Start-Sleep -Milliseconds 700
    $seen += "animations=$($anim): there 60 ms after the click=$at60, gone $gone ms later"
    if ($anim) {
      Check 'J 60 ms after the click the rectangle is still there, fading with the buttons' $at60 "$($seen[-1])"
      Check 'J it is gone within 0.3 s' ($gone -ge 0 -and $gone -le 300) "$($seen[-1])"
    } else {
      Check 'J with the animations of Windows off it goes at once' (-not $at60) "$($seen[-1])"
    }
  }
  [Anim]::Set($true)
}
if ($Part -match 'J') { PartJ }

function PartK() {
  trap { PfTrap $_; continue }
  Case 'K marquee-09: the buttons come beside the corner where the mouse was released'
  [Anim]::Set($true)
  DeskClick $X0 $Y0 | Out-Null
  $kx0 = $X0 + 20; $ky0 = $Y0 + 30; $kx1 = $X0 + 420; $ky1 = $Y0 + 290
  $far = @()
  foreach ($d in @(@('down-right', $kx0, $ky0, $kx1, $ky1), @('down-left', $kx1, $ky0, $kx0, $ky1), @('up-right', $kx0, $ky1, $kx1, $ky0), @('up-left', $kx1, $ky1, $kx0, $ky0))) {
    if ($d[0] -eq 'up-left') { RecOn 'K' $fq[0] $fq[1] 520 400; RecStep '从右下往左上拖出矩形' }
    Marq $d[1] $d[2] $d[3] $d[4] 400
    $shown = [Mq]::WaitVis($OFFER, 1500); $or = OfferRect
    if ($d[0] -eq 'up-left') { RecStep '松开鼠标，看按钮出现在哪里'; Start-Sleep -Milliseconds 1500; RecOff }
    $cx = ($or.L + $or.R) / 2; $cy = ($or.T + $or.B) / 2
    $dist = [int][math]::Sqrt(($cx - $d[3]) * ($cx - $d[3]) + ($cy - $d[4]) * ($cy - $d[4]))
    $far += "$($d[0]):$dist"
    Check "K dragged $($d[0]): the buttons are within 200 px of the pointer" ($shown -ge 0 -and $dist -le 200) "buttons $(RS $or), pointer $($d[3]),$($d[4]): $dist px"
    $inside = ($or.L -lt $d[1] -or $or.L -lt $d[3]) -and ($or.B -le [math]::Min($d[2], $d[4]) -or $or.T -ge [math]::Max($d[2], $d[4]))
    Check "K dragged $($d[0]): they stand over or under the rectangle, not on it" $inside "buttons $(RS $or), rectangle $($d[1]),$($d[2]) to $($d[3]),$($d[4])"
    EscOffer
  }
  # released at the top edge of the screen: no room over the rectangle, they go inside it
  $wa = [Windows.Forms.Screen]::PrimaryScreen.WorkingArea
  $ft = FreeRect 320 260 500 ($wa.Top + 4)
  Marq ($ft[2] - 10) ($ft[3] - 10) ($ft[0] + 10) ($wa.Top + 3) 300
  $shown = [Mq]::WaitVis($OFFER, 1500); $or = OfferRect
  EscOffer
  Check 'K released at the top edge of the screen: the buttons are on the screen, inside the rectangle' ($shown -ge 0 -and $or.T -ge $wa.Top -and $or.T -le $wa.Top + 30) "buttons $(RS $or), work area top $($wa.Top)"
}
if ($Part -match 'K') { PartK }

function PartL() {
  trap { PfTrap $_; continue }
  Case 'L marquee-04: the settings window while its page loads'
  foreach ($mode in @('light', 'dark')) {
    [Anim]::Set($true)
    Pf settings set theme $mode | Out-Null; Start-Sleep -Seconds 2
    $sheet = if ($mode -eq 'dark') { 0x202020 } else { 0xF3F3F3 }
    # once to have the browser's files in memory, then the measured opening, then the recorded one
    Pf settings open-ui | Out-Null; WaitWin 'PecoFence.Settings' 15 | Out-Null; Start-Sleep -Seconds 3; CloseSettings; Start-Sleep -Seconds 2
    # An opening in which Windows was done bringing the window in so late that the page came right after
    # shows fewer than three plain frames, or none: nothing to judge. Two of 32 openings in the Windows 11
    # guests on 2026-12-07 and 12-08: the desktop until 303 ms after the window showed and the page in it
    # when it came; Windows' fade until 301 ms and two plain frames before the page's fade at 438 ms. The
    # program had painted the frame after 5 ms and drawn the page after 409 and 453 ms both times; with
    # Windows' animations off the frame is on screen after 15 to 51 ms. Such an opening is opened again,
    # three times at most, and so is one whose page did not come while the frames were taken.
    for ($try = 1; $try -le 3; $try++) {
      Start-Process "$PfApp\pecofence-cli.exe" -ArgumentList 'settings', 'open-ui' -WindowStyle Hidden | Out-Null
      $o = [OpenShot]::Run(1800, $sheet)
      if ($try -eq 3) { break }
      if ($o[0] -lt 3 -and $o[9] -ge 250) {
        Log "L-OPEN $mode try $try, Windows was still bringing the window in $($o[9]) ms after it showed and the page came right after ($($o[0]) plain frames): nothing to judge, opened again; frames: $([OpenShot]::Series)"
      } elseif ($o[10] -eq 0) {
        # The browser started slowly (once on a test box 11 minutes after its start, while Windows installed
        # updates: the controller after 4.2 s where 0.3 s is usual): the plain colour stood all the time.
        Log "L-OPEN $mode try $try, the page was not in the window 1.8 s after it showed: nothing to judge of its coming, opened again; plain frames $($o[0])"
      } else { break }
      CloseSettings; Start-Sleep -Seconds 2
    }
    Log "L-OPEN $mode $Rec plain frames $($o[0]) for $($o[3]) ms, fade frames $($o[1]) over $($o[4]) ms, other frames after 200 ms $($o[2]); plain colour $('{0:X6}' -f $o[5]), page background $('{0:X6}' -f $o[6]); brightness $($o[7]) to $($o[8]); frames (ms:kind:brightness): $([OpenShot]::Series)"
    CloseSettings; Start-Sleep -Seconds 2
    Check "L $mode mode: the window has the page's own background colour until the page shows" ($o[0] -ge 3 -and $o[5] -eq $sheet -and $o[6] -eq $sheet) "plain frames $($o[0]) ($($o[3]) ms) in $('{0:X6}' -f $o[5]); the finished page's background $('{0:X6}' -f $o[6]); expected $('{0:X6}' -f $sheet)"
    Check "L $mode mode: no frame in another colour between the plain frame and the page" ($o[2] -eq 0) "other frames later than 200 ms after the window showed: $($o[2]); brightness $($o[7]) to $($o[8])"
    Check "L $mode mode: the navigation fades in over two frames or more" ($o[1] -ge 2) "fade frames $($o[1]) over $($o[4]) ms"
    if ($Rec) {
      RecOn "L-$mode" 320 96 960 660 30
      RecStep '打开设置窗口'
      Start-Process "$PfApp\pecofence-cli.exe" -ArgumentList 'settings', 'open-ui' -WindowStyle Hidden | Out-Null
      Start-Sleep -Milliseconds 1900
      RecOff
      CloseSettings; Start-Sleep -Seconds 2
    }
    [Anim]::Set($false); Start-Sleep -Milliseconds 600
    Start-Process "$PfApp\pecofence-cli.exe" -ArgumentList 'settings', 'open-ui' -WindowStyle Hidden | Out-Null
    $o = [OpenShot]::Run(1800, $sheet)
    Log "L-OPEN $mode animations off ($([Anim]::All())): plain frames $($o[0]), fade frames $($o[1]), other $($o[2]); frames: $([OpenShot]::Series)"
    CloseSettings; Start-Sleep -Seconds 2
    Check "L $mode mode, the animations of Windows off: the page comes in at once" ($o[1] -le 1 -and $o[0] -ge 3) "fade frames $($o[1]), plain frames $($o[0])"
  }
  [Anim]::Set($true)
  Pf settings set theme light | Out-Null; Start-Sleep -Seconds 1
}
if ($Part -match 'L') { PartL }

function PartM() {
  trap { PfTrap $_; continue }
  Case 'M marquee-03: a press just outside a fence edge resizes the fence'
  [Anim]::Set($true)
  # Windows shows the window's contents while it is sized (an RDP session shows an outline).
  [G]::SystemParametersInfoW(0x25, 1, [NullString]::Value, 3) | Out-Null
  Pf fence create --title '边' --rect "$($X0 + 120),$($Y0 + 60),260,180" | Out-Null
  Start-Sleep -Seconds 2
  DeskClick ($X0 - 20) ($Y0 + 340) | Out-Null
  $fw = FenceWin '边'; $r0 = Rect $fw
  $cur = @()
  foreach ($p in @(@('left', ($r0.L - 2), ($r0.T + 90)), @('right', ($r0.R + 1), ($r0.T + 90)), @('top', ($r0.L + 130), ($r0.T - 2)), @('bottom', ($r0.L + 130), ($r0.B + 1)), @('corner', ($r0.R + 1), ($r0.B + 1)), @('far', ($r0.L - 7), ($r0.T + 90)))) {
    [G]::MoveTo($p[1], $p[2]); Start-Sleep -Milliseconds 350
    $cur += "$($p[0]):$([Mq]::Cursor())"
  }
  Check 'M 2 px outside an edge the pointer is the resize arrow of that edge; 7 px outside it is the plain arrow' (($cur -join ' ') -eq 'left:size-we right:size-we top:size-ns bottom:size-ns corner:size-nwse far:arrow') ($cur -join ' ')
  RecOn 'M' $fq[0] $fq[1] 520 400
  RecStep '指针停在栅栏左边线外 2 像素的地方'
  [G]::MoveTo($r0.L - 2, $r0.T + 90); Start-Sleep -Milliseconds 1000
  RecStep '按住往左拖 80 像素'
  MDown; Start-Sleep -Milliseconds 120
  $th = [Mq]::Glide($r0.L - 2, $r0.T + 90, $r0.L - 82, $r0.T + 100, 500); $th.Join(); Start-Sleep -Milliseconds 400
  $band = ([Mq]::Vis('PecoFence.MarqueeBand') -ne [IntPtr]::Zero)
  MUp; Start-Sleep -Milliseconds 900
  RecOff
  $r1 = Rect $fw
  $btns = ([Mq]::Vis($OFFER) -ne [IntPtr]::Zero)
  EscOffer
  Check 'M a drag that starts 2 px outside the left edge moves that edge' ($r1.L -le $r0.L - 60 -and $r1.R -eq $r0.R -and $r1.T -eq $r0.T) "fence was $(RS $r0), now $(RS $r1)"
  Check 'M it draws no rectangle on the desktop' (-not $band -and -not $btns) "rectangle drawn=$band buttons=$btns"
  # the bottom-right corner from outside
  [G]::MoveTo($r1.R + 1, $r1.B + 1); Start-Sleep -Milliseconds 400
  MDown; Start-Sleep -Milliseconds 120
  $th = [Mq]::Glide($r1.R + 1, $r1.B + 1, $r1.R + 41, $r1.B + 31, 300); $th.Join(); Start-Sleep -Milliseconds 300
  MUp; Start-Sleep -Milliseconds 700
  $r2 = Rect $fw
  Check 'M a drag from just outside the bottom-right corner sizes both edges' ($r2.R -ge $r1.R + 30 -and $r2.B -ge $r1.B + 20 -and $r2.L -eq $r1.L) "fence was $(RS $r1), now $(RS $r2)"
  # a locked fence has no such zone: the desktop there is the desktop
  Pf fence set '边' locked true | Out-Null; Start-Sleep -Milliseconds 1200
  [G]::MoveTo($r2.L - 30, $r2.T + 90); Start-Sleep -Milliseconds 300
  [G]::MoveTo($r2.L - 2, $r2.T + 90); Start-Sleep -Milliseconds 500
  $lockedCur = [Mq]::Cursor()
  Marq ($r2.L - 2) ($r2.T + 90) ($r2.L - 190) ($r2.T + 240) 300
  $lockedBtns = [Mq]::WaitVis($OFFER, 1200)
  EscOffer
  $r3 = Rect $fw
  Check 'M beside a locked fence the pointer is the plain arrow and a drag draws a rectangle on the desktop' ($lockedCur -eq 'arrow' -and $lockedBtns -ge 0 -and (RS $r3) -eq (RS $r2)) "pointer $lockedCur; buttons after $lockedBtns ms; fence $(RS $r3)"
  Pf fence set '边' locked false | Out-Null; Start-Sleep -Milliseconds 1200
  [G]::MoveTo($r2.L - 30, $r2.T + 90); Start-Sleep -Milliseconds 300
  [G]::MoveTo($r2.L - 2, $r2.T + 90); Start-Sleep -Milliseconds 500
  Check 'M unlocked again, the zone is back' ([Mq]::Cursor() -eq 'size-we') "pointer $([Mq]::Cursor())"
  # rolled up: no zone over and under the title row; back after it is expanded
  $o = ClientOrigin $fw
  DblClick ($r2.L + 130) ($r2.T + 14); Start-Sleep -Milliseconds 1500
  $rr = Rect $fw
  [G]::MoveTo($rr.L + 130, $rr.B + 30); Start-Sleep -Milliseconds 300
  [G]::MoveTo($rr.L + 130, $rr.B + 1); Start-Sleep -Milliseconds 500
  $rolledCur = [Mq]::Cursor()
  DblClick ($rr.L + 130) ($rr.T + 14); Start-Sleep -Milliseconds 1500
  $re = Rect $fw
  [G]::MoveTo($re.L + 130, $re.B + 30); Start-Sleep -Milliseconds 300
  [G]::MoveTo($re.L + 130, $re.B + 1); Start-Sleep -Milliseconds 500
  Check 'M under a rolled-up fence the pointer is the plain arrow; expanded again, the resize arrow' ($rolledCur -eq 'arrow' -and [Mq]::Cursor() -eq 'size-ns') "rolled up ($(RS $rr)): $rolledCur; expanded ($(RS $re)): $([Mq]::Cursor())"
  # the strips go and come with their fence
  DeskClick ($X0 - 20) ($Y0 + 340) | Out-Null
  $all = (GrabFrames); $fences = [Mq]::CountVis('PecoFence.Fence')
  DblClick ($X0 - 20) ($Y0 + 340); Start-Sleep -Milliseconds 1200
  $hidden = (GrabFrames); $fencesHidden = [Mq]::CountVis('PecoFence.Fence')
  DblClick ($X0 - 20) ($Y0 + 340); Start-Sleep -Milliseconds 1200
  $back = (GrabFrames)
  Pf fence delete '边' | Out-Null
  Start-Sleep -Milliseconds 1200
  $after = (GrabFrames)
  Check 'M the zones hide with the fences (double-click on the desktop), come back with them, and go with a deleted fence' ($all -ge 1 -and $hidden -eq 0 -and $fencesHidden -eq 0 -and $back -eq $all -and $after -eq $all - 1) "frames shown $all with $fences fences; fences hidden: $hidden frames, $fencesHidden fences; shown again: $back; after the fence was deleted: $after"
}
if ($Part -match 'M') { PartM }

# The folder pickers PecoFence shows, and one closed with a folder typed into it.
function Pickers() { return @(PfDialogs) }
function WaitPicker($ms = 5000) {
  for ($i = 0; $i -lt $ms / 100; $i++) { $pk = Pickers; if ($pk.Count) { return $pk[0] }; Start-Sleep -Milliseconds 100 }
  return [IntPtr]::Zero
}
function WaitNoPicker($ms = 5000) {
  for ($i = 0; $i -lt $ms / 100; $i++) { if (-not (Pickers).Count) { return $true }; Start-Sleep -Milliseconds 100 }
  return $false
}
function PickFolderIn($dlg, $path) {
  [G]::SetForegroundWindow($dlg) | Out-Null; Start-Sleep -Milliseconds 300
  Chord 0x11 0x41; Start-Sleep -Milliseconds 80
  [G]::Type($path); Start-Sleep -Milliseconds 200
  [G]::Press(0x0D); Start-Sleep -Milliseconds 1200
  $bt = @(([W]::Buttons($dlg) -split [char]10) | Where-Object { $_ -match "\tSelect Folder\t" }) | Select-Object -First 1
  if ($bt) { $br = ($bt -split [char]9)[3] -split ','; [G]::Click([int](([int]$br[0] + [int]$br[2]) / 2), [int](([int]$br[1] + [int]$br[3]) / 2)) }
  return (WaitNoPicker 5000)
}
# Clicks the row matching the regex in whichever open menu has it (a submenu opens on the click).
function SubPick($regex) {
  for ($i = 0; $i -lt 20; $i++) {
    foreach ($mw in @([W]::Tops('#32768'))) { $mp = MenuPoint $mw $regex; if ($mp) { [G]::Click($mp[0], $mp[1]); Start-Sleep -Milliseconds 500; return $true } }
    Start-Sleep -Milliseconds 100
  }
  Log "SubPick '$regex' found no row; menus: $((@([W]::Tops('#32768')) | ForEach-Object { MenuTexts $_ }) -join ' || ')"
  return $false
}
function FolderFence($name) { return (@(PfJson fence list) | Where-Object { $_ -and $_.title -eq $name } | Select-Object -First 1) }
# The picker's corner where Windows puts it for an owner at x, y: there, or moved in from the right and the bottom.
function NearCorner($dr, $x, $y) {
  $wa = [Windows.Forms.Screen]::PrimaryScreen.WorkingArea
  $okx = ([math]::Abs($dr.L - $x) -le 60) -or ($x + ($dr.R - $dr.L) -gt $wa.Right -and $dr.R -ge $wa.Right - 60)
  $oky = ([math]::Abs($dr.T - $y) -le 60) -or ($y + ($dr.B - $dr.T) -gt $wa.Bottom - 40 -and $dr.B -ge $wa.Bottom - 100)
  return ($okx -and $oky)
}

function PartN() {
  trap { PfTrap $_; continue }
  Case 'N marquee-13 and marquee-12: the folder picker of the rectangle'
  [Anim]::Set($true)
  $pd = "$env:TEMP\pfmq-folder"
  New-Item -ItemType Directory -Force $pd | Out-Null; 'x' | Set-Content "$pd\in.txt"
  # a fence with a text file, left of where the picker will stand
  $fo = FreeRect 240 200 80 420
  Pf fence create --title '开' --rect "$($fo[0]),$($fo[1]),240,200" | Out-Null
  $note = DeskFile '说明.txt'; $script:made += $note; Start-Sleep -Seconds 3
  Pf item move '说明.txt' --to '开' | Out-Null
  Start-Sleep -Seconds 2
  $ip = ItemPt '开' '说明'
  DeskClick $X0 $Y0 | Out-Null
  $nx0 = $X0 - 30; $ny0 = $Y0 - 30; $nx1 = $X0 + 270; $ny1 = $Y0 + 170
  if ($Rec) { RecStart "N-$Rec" -X 0 -Y 0 -W 1600 -H 900 -Fps 15 -InMemory; Start-Sleep -Milliseconds 400 }
  RecStep '在桌面上拖出一个矩形'
  Marq $nx0 $ny0 $nx1 $ny1 300
  $shown = [Mq]::WaitVis($OFFER, 1500); $or = OfferRect
  RecStep '点「在此显示文件夹…」'
  [G]::MoveTo($or.L + 40, [int](($or.T + $or.B) / 2)); Start-Sleep -Milliseconds 300
  MDown; Start-Sleep -Milliseconds 30; MUp
  $dlg = WaitPicker; Start-Sleep -Milliseconds 700
  $dr = Rect $dlg
  RecStep '文件夹选择框出现的位置'
  if ($Rec) { Start-Sleep -Milliseconds 1500; RecStop }
  Check 'N the folder picker opens at the corner of the rectangle' ($dlg -ne [IntPtr]::Zero -and (NearCorner $dr $nx0 $ny0)) "picker $(RS $dr); rectangle $nx0,$ny0 to $nx1,$ny1; buttons shown after $shown ms"
  # marquee-12: the fences work while the picker is open
  $n0 = @(Get-Process notepad -ErrorAction SilentlyContinue).Count
  $sw = [Diagnostics.Stopwatch]::StartNew()
  $cliOut = & "$PfApp\pecofence-cli.exe" --timeout 4000 fence list 2>&1 | Out-String
  $cliMs = $sw.ElapsedMilliseconds
  DblClick $ip[0] $ip[1]
  $n1 = $n0; for ($i = 0; $i -lt 40 -and $n1 -le $n0; $i++) { Start-Sleep -Milliseconds 100; $n1 = @(Get-Process notepad -ErrorAction SilentlyContinue).Count }
  $still = (Pickers).Count
  Check 'O with the picker open, a file double-clicked in a fence opens' ($n1 -gt $n0 -and $still -eq 1) "Notepad processes $n0 -> $n1 (说明 in 开 at $($ip -join ','), the picker at $(RS $dr)); pickers open $still"
  Check 'O with the picker open, the command line is answered' ($cliMs -lt 2500 -and $cliOut -match '桌面') "fence list took $cliMs ms"
  # Notepad is in front now: Alt+Tab goes back to the picker (it has no button on the taskbar)
  Start-Sleep -Milliseconds 800
  $fg0 = Fg
  Chord 0x12 0x09; Start-Sleep -Milliseconds 1200
  $back = ([L]::GetForegroundWindow() -eq $dlg)
  Check 'N Alt+Tab from the window that opened over it goes back to the picker' $back "in front before: $fg0; after Alt+Tab: $(Fg)"
  Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep -Milliseconds 600
  # asked for again from the tray menu: no second picker, the open one is in front
  [G]::SetForegroundWindow([G]::FindWindowW('Progman', [NullString]::Value)) | Out-Null; Start-Sleep -Milliseconds 300
  $tm2 = TrayMenu; Start-Sleep -Milliseconds 300
  $ok2 = (SubPick '在桌面显示文件夹') -and (SubPick '选择其他文件夹')
  Start-Sleep -Milliseconds 1500
  $open2 = (Pickers).Count
  Check 'N asked for again while it is open: still one picker, and it is in front' ($ok2 -and $open2 -eq 1 -and [L]::GetForegroundWindow() -eq $dlg) "menu rows found=$ok2; pickers open $open2; in front: $(Fg)"
  CloseMenus
  $closed = PickFolderIn $dlg $pd; Start-Sleep -Milliseconds 1500
  $ff = FolderFence 'pfmq-folder'
  $fr = if ($ff) { @([int]$ff.rect.x, [int]$ff.rect.y, [int]$ff.rect.w, [int]$ff.rect.h) } else { @(0, 0, 0, 0) }
  Check 'N the folder picked shows in a fence where the rectangle was' ($closed -and $ff -and [math]::Abs($fr[0] - $nx0) -le 16 -and [math]::Abs($fr[1] - $ny0) -le 16 -and [math]::Abs($fr[2] - ($nx1 - $nx0)) -le 24) "picker closed=$closed; fence $($fr -join ','); rectangle $nx0,$ny0 $($nx1 - $nx0)x$($ny1 - $ny0)"
  if ($ff) { Pf fence delete 'pfmq-folder' | Out-Null; Start-Sleep -Milliseconds 1200; [G]::Press(0x1B) }
  # a second rectangle elsewhere: its picker opens there (Windows on its own opens it where it
  # was closed the last time); cancelled: no fence, the picker is gone
  $before = Titles
  $mx0 = $X0 + 140; $my0 = $Y0 + 100
  Marq $mx0 $my0 ($mx0 + 300) ($my0 + 200) 300
  [Mq]::WaitVis($OFFER, 1500) | Out-Null; $or = OfferRect
  [G]::MoveTo($or.L + 40, [int](($or.T + $or.B) / 2)); Start-Sleep -Milliseconds 300
  MDown; Start-Sleep -Milliseconds 30; MUp
  $dlg = WaitPicker; Start-Sleep -Milliseconds 700
  $dr2 = Rect $dlg
  Check 'N the picker of a second rectangle opens at that rectangle, moved in to fit the screen' ($dlg -ne [IntPtr]::Zero -and (NearCorner $dr2 $mx0 $my0)) "picker $(RS $dr2); rectangle from $mx0,$my0; the first picker was at $(RS $dr)"
  [G]::SetForegroundWindow($dlg) | Out-Null; Start-Sleep -Milliseconds 300; [G]::Press(0x1B)
  $gone = WaitNoPicker 4000; Start-Sleep -Milliseconds 800
  Check 'N Esc in the picker: it closes and no fence is made' ($dlg -ne [IntPtr]::Zero -and $gone -and (Titles) -eq $before -and (PfAlive)) "picker gone=$gone; fences before [$before], now [$(Titles)]"
  # the tray menu's picker opens where its menu was, and its folder shows too
  $tm = TrayMenu; Start-Sleep -Milliseconds 300
  $tr = if ($tm -ne [IntPtr]::Zero) { Rect $tm } else { $null }
  $okSub = (SubPick '在桌面显示文件夹') -and (SubPick '选择其他文件夹')
  $dlg = WaitPicker; Start-Sleep -Milliseconds 700
  $dr = Rect $dlg
  $wa = [Windows.Forms.Screen]::PrimaryScreen.WorkingArea
  Check 'N the picker of the tray menu opens in the corner of the screen where the tray is' ($okSub -and $dlg -ne [IntPtr]::Zero -and $dr.R -ge $wa.Right - 60 -and $dr.L -gt 300) "picker $(RS $dr); tray menu $(RS $tr); menu rows found=$okSub"
  $closed = if ($dlg -ne [IntPtr]::Zero) { PickFolderIn $dlg $pd } else { $false }; Start-Sleep -Milliseconds 1500
  $ff = FolderFence 'pfmq-folder'
  Check 'N the folder picked from the tray menu shows in a fence' ($closed -and [bool]$ff) "picker closed=$closed; fences [$(Titles)]"
  if ($ff) { Pf fence delete 'pfmq-folder' | Out-Null; Start-Sleep -Milliseconds 1200; [G]::Press(0x1B) }
  CloseMenus
  Remove-Item -LiteralPath $note -Force -ErrorAction SilentlyContinue; Start-Sleep -Milliseconds 1500
  Pf fence delete '开' | Out-Null; Start-Sleep -Milliseconds 1200; [G]::Press(0x1B)
  Remove-Item -LiteralPath "$pd\in.txt" -Force -ErrorAction SilentlyContinue; Remove-Item -LiteralPath $pd -Force -ErrorAction SilentlyContinue
}
if ($Part -match 'N') { PartN }

function PartP() {
  trap { PfTrap $_; continue }
  Case 'P marquee-17: Alt+F4 while the settings window loads closes it'
  [Anim]::Set($true)
  Pf settings open-ui | Out-Null; WaitWin 'PecoFence.Settings' 15 | Out-Null; Start-Sleep -Seconds 3; CloseSettings; Start-Sleep -Seconds 2
  $left = @()
  foreach ($d in @(150, 170, 190, 200, 210, 220, 230, 240, 250, 260, 270, 280, 290, 300, 310, 320, 330, 340, 350, 370)) {
    Start-Process "$PfApp\pecofence-cli.exe" -ArgumentList 'settings', 'open-ui' -WindowStyle Hidden | Out-Null
    $h = [IntPtr]::Zero
    for ($k = 0; $k -lt 400 -and ($h -eq [IntPtr]::Zero -or -not [G]::IsWindowVisible($h)); $k++) { $h = SettingsWin; Start-Sleep -Milliseconds 5 }
    Start-Sleep -Milliseconds $d
    Chord 0x12 0x73
    Start-Sleep -Milliseconds 900
    if ((SettingsWin) -ne [IntPtr]::Zero) { $left += $d; CloseSettings; Start-Sleep -Milliseconds 400 }
  }
  Check 'P Alt+F4 pressed 150 to 370 ms after the window shows closes it every time' ($left.Count -eq 0 -and (PfAlive)) "20 openings; still open after Alt+F4 at [$($left -join ', ')] ms"
  # once the page is in, Alt+F4 still closes it, and another program's window in front keeps its own Alt+F4
  Pf settings open-ui | Out-Null; WaitWin 'PecoFence.Settings' 15 | Out-Null; Start-Sleep -Seconds 3
  [G]::SetForegroundWindow((SettingsWin)) | Out-Null; Start-Sleep -Milliseconds 300
  Chord 0x12 0x73; Start-Sleep -Milliseconds 1200
  Check 'P Alt+F4 on the loaded page closes the window' ((SettingsWin) -eq [IntPtr]::Zero) "settings window $(SettingsWin)"
  CloseSettings
}
if ($Part -match 'P') { PartP }

function PartQ() {
  trap { PfTrap $_; continue }
  Case 'Q marquee-06: a rectangle in the empty edge of a loose icon''s cell selects nothing'
  [Anim]::Set($true)
  $qp = ItemPt '桌面' 'a2.pf3'
  $cellR = $qp[0] + 40
  DeskClick 600 780 | Out-Null
  RecOn 'Q' 0 ($qp[1] - 90) 360 240
  RecStep '从图标右边的空白往左拖，矩形只伸进图标格子 7 像素'
  Marq ($cellR + 60) ($qp[1] - 14) ($cellR - 7) ($qp[1] + 14) 500 -NoUp
  Start-Sleep -Milliseconds 700
  RecStep '松开鼠标'
  MUp; Start-Sleep -Milliseconds 900
  RecOff
  $edge = SelNames
  EscOffer; DeskClick 600 780 | Out-Null
  Marq ($cellR + 60) ($qp[1] - 14) ($cellR - 22) ($qp[1] + 14) 300
  Start-Sleep -Milliseconds 700
  $onIcon = SelNames
  EscOffer; DeskClick 600 780 | Out-Null
  Marq ($cellR + 60) ($qp[1] + 38) ($cellR - 7) ($qp[1] + 46) 300
  Start-Sleep -Milliseconds 700
  $onName = SelNames
  EscOffer; DeskClick 600 780 | Out-Null
  Check 'Q a rectangle 7 px into the cell, beside the icon, selects nothing' ($edge -eq '') "selected [$edge]; icon centre $($qp -join ','), cell right $cellR"
  Check 'Q a rectangle that reaches the icon selects it' ($onIcon -eq 'a2') "selected [$onIcon]"
  Check 'Q a rectangle in the rows of the name selects it (the name''s box is as wide as the cell)' ($onName -eq 'a2') "selected [$onName]"
}
if ($Part -match 'Q') { PartQ }

# The content draws of fence $id the app logged since $since: how many drew parts, how many the whole.
function ContentDraws($id, $since) {
  $parts = 0; $whole = 0; $ms = 0.0; $last = ''
  foreach ($l in @(PfLogAll | Where-Object { $_ -match 'content draw' -and $_ -match "fence=$id" })) {
    $at = LogTime $l
    if ($null -eq $at -or $at -lt $since) { continue }
    if ($l -match ' ms=([0-9.]+)') { $ms += [double]$Matches[1] }
    if ($l -match 'part="?cells') { $parts++; $last = 'parts' } else { $whole++; $last = 'whole' }
  }
  return @($parts, $whole, [math]::Round($ms, 1), $last)
}
# Grabs x, y, w, h now, has every fence drawn whole (the label colour set to black and back), grabs again: the pixels that differ.
function PartsVsWhole($x, $y, $w, $h) {
  [G]::MoveTo(1290, 840); Start-Sleep -Milliseconds 1500
  $g1 = [Px]::Grab($x, $y, $w, $h); $p1 = [Px]::Pixels($g1)
  Pf settings set labelColor black | Out-Null; Start-Sleep -Milliseconds 1200
  Pf settings set labelColor auto | Out-Null; Start-Sleep -Milliseconds 1800
  $g2 = [Px]::Grab($x, $y, $w, $h); $p2 = [Px]::Pixels($g2)
  $n = [Mq]::Differ($p1, $p2)
  if ($n -gt 0) { $g1.Save("$PfShots\R-parts-$x-$y.png"); $g2.Save("$PfShots\R-whole-$x-$y.png") }
  $g1.Dispose(); $g2.Dispose()
  return $n
}
function PartR() {
  trap { PfTrap $_; continue }
  Case 'R marquee-08: a rectangle over many loose icons draws only the icons that change'
  [Anim]::Set($true)
  $more = @()
  foreach ($i in 1..60) { $more += (DeskFile "r$i.pf3") }
  Start-Sleep -Seconds 9
  $desk = (@(PfJson fence list) | Where-Object { $_ -and $_.kind -eq 'desktop' } | Select-Object -First 1)
  $n = @(@(PfJson item list --fence '桌面') | Where-Object { $_ -and $_.name }).Count
  $pfp = Get-Process -Id (PfPid)
  DeskClick 660 800 | Out-Null
  [G]::MoveTo(660, 800); Start-Sleep -Milliseconds 400
  $since = (Get-Date).ToUniversalTime(); $c0 = $pfp.TotalProcessorTime.TotalMilliseconds
  MDown; Start-Sleep -Milliseconds 70
  $th = [Mq]::GlideStep(660, 800, 12, 12, 2500, 8); $th.Join(); Start-Sleep -Milliseconds 300
  $pfp.Refresh(); $cpu = [int]($pfp.TotalProcessorTime.TotalMilliseconds - $c0)
  $d = ContentDraws $desk.id $since
  MUp; Start-Sleep -Milliseconds 400
  Check 'R while the rectangle sweeps over the loose icons, most draws of 「桌面」 are of parts' ($n -ge 60 -and $d[0] -ge 20 -and $d[0] -ge 3 * $d[1]) "$n loose icons; draws of parts $($d[0]), of the whole $($d[1]), $($d[2]) ms in all; CPU $cpu ms in the 2.9 s of the drag"
  $diff = PartsVsWhole 0 0 700 800
  Check 'R the selected icons after the sweep look as after a whole draw' ($diff -eq 0) "$diff of 560000 pixels differ"
  EscOffer; DeskClick 660 800 | Out-Null; Start-Sleep -Milliseconds 600
  $diff2 = PartsVsWhole 0 0 700 800
  Check 'R the icons after the selection was taken off look as after a whole draw' ($diff2 -eq 0) "$diff2 of 560000 pixels differ"
  # the pointer over one loose icon, then another, then away
  $h1 = ItemPt '桌面' 'r1.pf3'; $h2 = ItemPt '桌面' 'r2.pf3'
  $since = (Get-Date).ToUniversalTime()
  foreach ($hp in @($h1, $h2, $h1)) { [G]::MoveTo($hp[0], $hp[1]); Start-Sleep -Milliseconds 500 }
  $d2 = ContentDraws $desk.id $since
  $diff3 = PartsVsWhole 0 0 700 800
  Check 'R the icons the pointer went over look as after a whole draw' ($diff3 -eq 0 -and $d2[0] -ge 3) "$diff3 of 560000 pixels differ; draws of parts $($d2[0]), of the whole $($d2[1])"
  foreach ($p in $more) { Remove-Item -LiteralPath $p -Force -ErrorAction SilentlyContinue }
  Start-Sleep -Seconds 4
}
if ($Part -match 'R') { PartR }

Case 'cleanup'
PfQuit
foreach ($p in $made) { Remove-Item -LiteralPath $p -Force -ErrorAction SilentlyContinue }
Check 'cleanup' $true ''
