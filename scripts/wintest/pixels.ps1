# scripts/wintest/pixels.ps1: pixel reads of screen regions, loaded by lib.ps1.

# Pixel reads of screen regions: crops, an ink profile (how far each column departs from its
# row's median brightness, colourless pixels only), the accent marker under the active tab, a
# frame burst around a click, and a filmstrip PNG of the burst.
Add-Type -ReferencedAssemblies System.Drawing @'
using System; using System.Text; using System.Drawing; using System.Drawing.Imaging;
using System.Collections.Generic; using System.Diagnostics; using System.Runtime.InteropServices;
public static class Px {
  [DllImport("user32.dll")] static extern void mouse_event(uint f, int dx, int dy, uint d, UIntPtr e);
  public static Bitmap Grab(int x, int y, int w, int h) {
    var b = new Bitmap(w, h, PixelFormat.Format32bppArgb);
    using (var g = Graphics.FromImage(b)) g.CopyFromScreen(x, y, 0, 0, new Size(w, h));
    return b;
  }
  [DllImport("user32.dll")] static extern bool PrintWindow(IntPtr h, IntPtr dc, uint flags);
  // A window's own picture as the window manager has it (PW_RENDERFULLCONTENT), whatever lies
  // over the window on screen: a notification of Windows over a card, for one.
  public static Bitmap GrabWindow(IntPtr h, int w, int ht) {
    var b = new Bitmap(w, ht, PixelFormat.Format32bppRgb);
    using (var g = Graphics.FromImage(b)) { IntPtr dc = g.GetHdc(); PrintWindow(h, dc, 2); g.ReleaseHdc(dc); }
    return b;
  }
  public static int[] Pixels(Bitmap b) {
    var d = b.LockBits(new Rectangle(0, 0, b.Width, b.Height), ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
    var a = new int[b.Width * b.Height]; Marshal.Copy(d.Scan0, a, 0, a.Length); b.UnlockBits(d); return a;
  }
  static int Lum(int c) { return (((c >> 16) & 255) * 299 + ((c >> 8) & 255) * 587 + (c & 255) * 114) / 1000; }
  static int Sat(int c) { int r = (c >> 16) & 255, g = (c >> 8) & 255, b = c & 255; return Math.Max(r, Math.Max(g, b)) - Math.Min(r, Math.Min(g, b)); }
  public static int[] Ink(Bitmap b, int y0, int y1) { return Ink(Pixels(b), b.Width, b.Height, y0, y1); }
  public static int[] Ink(int[] px, int w, int h, int y0, int y1) {
    var prof = new int[w];
    for (int y = Math.Max(0, y0); y <= Math.Min(h - 1, y1); y++) {
      var row = new int[w]; for (int x = 0; x < w; x++) row[x] = Lum(px[y * w + x]);
      var s = (int[])row.Clone(); Array.Sort(s); int med = s[w / 2];
      for (int x = 0; x < w; x++) { if (Sat(px[y * w + x]) > 40) continue; int d = Math.Abs(row[x] - med); if (d > prof[x]) prof[x] = d; }
    }
    return prof;
  }
  // First column in [x0, x1] whose ink in rows y0..y1 reaches thr; -1 when none.
  public static int FirstInk(Bitmap b, int x0, int x1, int y0, int y1, int thr) {
    var p = Ink(b, y0, y1);
    for (int x = Math.Max(0, x0); x <= Math.Min(b.Width - 1, x1); x++) if (p[x] >= thr) return x;
    return -1;
  }
  public static int MaxInk(Bitmap b, int x0, int x1, int y0, int y1) {
    var p = Ink(b, y0, y1); int m = 0;
    for (int x = Math.Max(0, x0); x <= Math.Min(b.Width - 1, x1); x++) m = Math.Max(m, p[x]);
    return m;
  }
  // Centre x of the accent marker (a saturated run 12 to 30 px long) in rows y0..y1, the lowest
  // such row winning; -1 when none. `sat`: how far apart a pixel's channels are at least (70:
  // the accent itself; 40 also takes the pale shade the marker has on a plate of middle
  // brightness, where it moves towards the text's colour).
  public static double Marker(Bitmap b, int y0, int y1) { return Marker(Pixels(b), b.Width, b.Height, y0, y1, 70); }
  public static double Marker(Bitmap b, int y0, int y1, int sat) { return Marker(Pixels(b), b.Width, b.Height, y0, y1, sat); }
  public static double Marker(int[] px, int w, int h, int y0, int y1) { return Marker(px, w, h, y0, y1, 70); }
  public static double Marker(int[] px, int w, int h, int y0, int y1, int sat) {
    for (int y = Math.Min(h - 1, y1); y >= Math.Max(0, y0); y--) {
      int run = 0;
      for (int x = 0; x <= w; x++) {
        bool s = x < w && Sat(px[y * w + x]) >= sat;
        if (s) { run++; continue; }
        if (run >= 12 && run <= 30) return x - run / 2.0 - 0.5;
        run = 0;
      }
    }
    return -1;
  }
  public static string Runs(Bitmap b, int y0, int y1) {
    var px = Pixels(b); int w = b.Width; var sb = new StringBuilder();
    for (int y = Math.Max(0, y0); y <= Math.Min(b.Height - 1, y1); y++) {
      int run = 0;
      for (int x = 0; x <= w; x++) {
        bool s = x < w && Sat(px[y * w + x]) >= 70;
        if (s) { run++; continue; }
        if (run >= 3) sb.Append("y" + y + ":" + (x - run) + "-" + (x - 1) + " ");
        run = 0;
      }
    }
    return sb.ToString();
  }
  // Mean brightness difference of two same-size crops in a sub-rectangle.
  public static double Diff(Bitmap a, Bitmap b, int x0, int x1, int y0, int y1) {
    var pa = Pixels(a); var pb = Pixels(b); int w = a.Width; double sum = 0; int n = 0;
    for (int y = Math.Max(0, y0); y <= Math.Min(a.Height - 1, y1); y++)
      for (int x = Math.Max(0, x0); x <= Math.Min(w - 1, x1); x++) { sum += Math.Abs(Lum(pa[y * w + x]) - Lum(pb[y * w + x])); n++; }
    return n == 0 ? 0 : sum / n;
  }
  public static List<Bitmap> Frames = new List<Bitmap>();
  public static List<long> Times = new List<long>();
  // Frames of a region for `ms` ms; action 1 clicks where the pointer is after the first frame,
  // 2 presses the left button only, 3 lets it go (the end of a drag that is being held).
  public static void Burst(int x, int y, int w, int h, int ms, int action) {
    foreach (var f in Frames) f.Dispose();
    Frames.Clear(); Times.Clear();
    var sw = Stopwatch.StartNew();
    Frames.Add(Grab(x, y, w, h)); Times.Add(0);
    if (action == 3) mouse_event(4, 0, 0, 0, UIntPtr.Zero);
    else if (action >= 1) mouse_event(2, 0, 0, 0, UIntPtr.Zero);
    if (action == 1) { System.Threading.Thread.Sleep(30); mouse_event(4, 0, 0, 0, UIntPtr.Zero); }
    while (sw.ElapsedMilliseconds < ms) { Frames.Add(Grab(x, y, w, h)); Times.Add(sw.ElapsedMilliseconds); }
  }
  static int BestShift(int[] a, int[] b, int max) {
    int w = a.Length, best = 0; double bc = double.MaxValue;
    for (int s = -max; s <= max; s++) {
      double c = 0; int n = 0;
      for (int x = 0; x < w; x++) { int xb = x + s; if (xb < 0 || xb >= w) continue; c += Math.Abs(a[x] - b[xb]); n++; }
      if (n < w / 2) continue; c /= n;
      if (c < bc - 0.01 || (Math.Abs(c - bc) <= 0.01 && Math.Abs(s) < Math.Abs(best))) { bc = c; best = s; }
    }
    return best;
  }
  // "ms:marker:shift" per frame: the accent marker's centre and how far the ink profile of rows
  // y0..y1 moved since the frame before (negative = to the left).
  public static string Track(int y0, int y1, int my0, int my1) {
    var sb = new StringBuilder(); int[] prev = null;
    for (int f = 0; f < Frames.Count; f++) {
      var b = Frames[f]; var px = Pixels(b);
      var m = Marker(px, b.Width, b.Height, my0, my1);
      var p = Ink(px, b.Width, b.Height, y0, y1);
      int s = prev == null ? 0 : BestShift(prev, p, 140);
      sb.Append(Times[f] + ":" + m.ToString("0.#") + ":" + s + " ");
      prev = p;
    }
    return sb.ToString().Trim();
  }
  public static void Strip(string path, int every) {
    if (Frames.Count == 0) return;
    int n = (Frames.Count + every - 1) / every, w = Frames[0].Width, h = Frames[0].Height;
    using (var o = new Bitmap(w, n * (h + 2))) using (var g = Graphics.FromImage(o)) {
      g.Clear(Color.Magenta);
      for (int i = 0, k = 0; i < Frames.Count; i += every, k++) g.DrawImage(Frames[i], 0, k * (h + 2));
      o.Save(path, ImageFormat.Png);
    }
  }
}
'@
# The pictures Windows really showed, one after the other (desktop duplication): start, do something, stop, and they
# are in [Shown]::Got with their times (ShownStart, ShownStop below: in [Px]::Frames). [Px]::Burst reads the screen again and again (BitBlt), and every such read
# makes Windows take over what has changed about the windows at that moment: a change that is being made is torn far
# more often than for somebody who only looks at the screen.
Add-Type -ReferencedAssemblies System.Drawing @'
using System; using System.Collections.Generic; using System.Diagnostics; using System.Drawing; using System.Drawing.Imaging;
using System.Runtime.InteropServices; using System.Threading;
public static class Shown {
  [DllImport("dxgi.dll")] static extern int CreateDXGIFactory1(ref Guid iid, out IntPtr f);
  [DllImport("d3d11.dll")] static extern int D3D11CreateDevice(IntPtr ad, int type, IntPtr sw, uint flags, IntPtr levels, uint n, uint sdk, out IntPtr dev, IntPtr level, out IntPtr ctx);
  delegate int Get(IntPtr t, uint i, out IntPtr o);
  delegate int Dup(IntPtr t, IntPtr dev, out IntPtr o);
  delegate int Next(IntPtr t, uint ms, byte[] info, out IntPtr o);
  delegate int Plain(IntPtr t);
  delegate int MakeTex(IntPtr t, int[] desc, IntPtr init, out IntPtr o);
  delegate void Copy(IntPtr t, IntPtr dst, uint sub, uint x, uint y, uint z, IntPtr src, uint ssub, int[] box);
  delegate int MapIt(IntPtr t, IntPtr res, uint sub, int how, uint flags, out Mapped m);
  delegate void Unmap(IntPtr t, IntPtr res, uint sub);
  [StructLayout(LayoutKind.Sequential)] struct Mapped { public IntPtr p; public int row, depth; }
  static T V<T>(IntPtr o, int i) { return (T)(object)Marshal.GetDelegateForFunctionPointer(Marshal.ReadIntPtr(Marshal.ReadIntPtr(o), i * IntPtr.Size), typeof(T)); }
  static void Ok(int hr, string what) { if (hr < 0) throw new Exception(what + " 0x" + hr.ToString("X8")); }
  static IntPtr As(IntPtr o, string iid) { Guid g = new Guid(iid); IntPtr r; Ok(Marshal.QueryInterface(o, ref g, out r), "interface"); return r; }
  static Thread worker; static volatile bool on, ready; static string error;
  public static List<Bitmap> Got = new List<Bitmap>(); public static List<long> Times = new List<long>();
  public static void Start(int x, int y, int w, int h) {
    foreach (var f in Got) f.Dispose(); Got = new List<Bitmap>(); Times = new List<long>(); error = null; ready = false; on = true;
    worker = new Thread(() => { try { Run(x, y, w, h); } catch (Exception e) { error = e.Message; ready = true; } }); worker.IsBackground = true; worker.Start();
    while (!ready) Thread.Sleep(5);
    if (error != null) throw new Exception("no shown pictures: " + error);
  }
  public static void Stop() { on = false; worker.Join(); if (error != null) throw new Exception("shown pictures: " + error); }
  static void Run(int x, int y, int w, int h) {
    Guid ff = new Guid("770aae78-f26f-4dba-a829-253c83d1b387"); IntPtr fac, ad, op, dev, ctx, dup, tex;
    Ok(CreateDXGIFactory1(ref ff, out fac), "factory"); Ok(V<Get>(fac, 7)(fac, 0, out ad), "adapter"); Ok(V<Get>(ad, 7)(ad, 0, out op), "output");
    Ok(D3D11CreateDevice(ad, 0, IntPtr.Zero, 0x20, IntPtr.Zero, 0, 7, out dev, IntPtr.Zero, out ctx), "device");
    IntPtr op1 = As(op, "00cddea8-939b-4b83-a340-a685226666cc"); Ok(V<Dup>(op1, 22)(op1, dev, out dup), "duplication");
    // width, height, mips, array, BGRA, samples, quality, staging, bind, read by the processor, misc
    Ok(V<MakeTex>(dev, 5)(dev, new int[] { w, h, 1, 1, 87, 1, 0, 3, 0, 0x20000, 0 }, IntPtr.Zero, out tex), "texture");
    var next = V<Next>(dup, 8); var release = V<Plain>(dup, 14); var copy = V<Copy>(ctx, 46); var map = V<MapIt>(ctx, 14); var unmap = V<Unmap>(ctx, 15);
    var box = new int[] { x, y, 0, x + w, y + h, 1 }; var info = new byte[48]; long t0 = Stopwatch.GetTimestamp();
    try {
      while (on) {
        IntPtr res; int hr = next(dup, 20, info, out res);
        if (hr == unchecked((int)0x887A0027)) { ready = true; continue; }
        Ok(hr, "next picture"); long at = BitConverter.ToInt64(info, 0);
        // One without a time brings the pointer alone, or nothing yet (the first).
        ready = true;
        if (at != 0) {
          IntPtr src = As(res, "6f15aaf2-d208-4e89-9ab4-489535d34f9c"); copy(ctx, tex, 0, 0, 0, 0, src, 0, box); Marshal.Release(src);
          Mapped m; Ok(map(ctx, tex, 0, 1, 0, out m), "map"); var b = new Bitmap(w, h, PixelFormat.Format32bppArgb);
          var d = b.LockBits(new Rectangle(0, 0, w, h), ImageLockMode.WriteOnly, PixelFormat.Format32bppArgb); var line = new int[w];
          for (int r = 0; r < h; r++) { Marshal.Copy(m.p + r * m.row, line, 0, w); for (int c = 0; c < w; c++) line[c] |= unchecked((int)0xFF000000); Marshal.Copy(line, 0, d.Scan0 + r * d.Stride, w); }
          b.UnlockBits(d); unmap(ctx, tex, 0); Got.Add(b); Times.Add(Math.Max(0, (at - t0) * 1000 / Stopwatch.Frequency));
        }
        Marshal.Release(res); release(dup);
      }
    } finally { foreach (var o in new IntPtr[] { tex, dup, op1, op, ad, fac, ctx, dev }) Marshal.Release(o); }
  }
}
'@

# The pictures shown from here to ShownStop <ms>, in [Px]::Frames and [Px]::Times; the first is the screen as it was.
function ShownStart($x, $y, $w, $h) { $script:ShownBefore = [Px]::Grab($x, $y, $w, $h); [Shown]::Start($x, $y, $w, $h) }
function ShownStop([int]$ms) {
  Start-Sleep -Milliseconds $ms; [Shown]::Stop()
  [Shown]::Got.Insert(0, $script:ShownBefore); [Shown]::Times.Insert(0, 0); [Px]::Frames = [Shown]::Got; [Px]::Times = [Shown]::Times
}
function Crop($name, $x, $y, $w, $h) { $b = [Px]::Grab($x, $y, $w, $h); $b.Save("$PfShots\$name.png"); Log "crop $name"; return $b }

# A plain grey wallpaper, so pixel reads see only the fences.
function GreyWallpaper() {
  $b = New-Object Drawing.Bitmap 32, 32; $g = [Drawing.Graphics]::FromImage($b); $g.Clear([Drawing.Color]::FromArgb(128, 128, 128)); $g.Dispose()
  $b.Save("$PfRun\grey.bmp", [Drawing.Imaging.ImageFormat]::Bmp); $b.Dispose()
  [G]::SystemParametersInfoW(0x14, 0, "$PfRun\grey.bmp", 3) | Out-Null
}

# Mean colours of the icons Explorer shows for some files in a Large icons view of their folder
# (one window; name -> @(r, g, b)).
function ExplorerIconRgb($folder, [string[]]$names) {
  Start-Process explorer.exe $folder
  $w = $null
  for ($k = 0; $k -lt 30 -and -not $w; $k++) { Start-Sleep -Milliseconds 300; $w = @((New-Object -ComObject Shell.Application).Windows()) | Where-Object { try { $_.Document.Folder.Self.Path -eq $folder } catch { $false } } | Select-Object -First 1 }
  $out = @{}
  if (-not $w) { return $out }
  [L]::MoveWindow([IntPtr]$w.HWND, 40, 100, 700, 500, $true) | Out-Null
  $w.Document.CurrentViewMode = 1; $w.Document.IconSize = 96
  Start-Sleep -Seconds 3
  $li = New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::ControlTypeProperty, [Windows.Automation.ControlType]::ListItem)
  $rows = @([Windows.Automation.AutomationElement]::FromHandle([IntPtr]$w.HWND).FindAll([Windows.Automation.TreeScope]::Descendants, $li))
  foreach ($name in $names) {
    $row = $rows | Where-Object { $_.Current.Name -like "$name*" } | Select-Object -First 1
    if (-not $row) { continue }
    $r = $row.Current.BoundingRectangle
    $out[$name] = MeanRgb (Crop "explorer-$name" ([int]($r.X + $r.Width / 2 - 20)) ([int]($r.Y + 30)) 40 40)
  }
  return $out
}
# Mean colour of a crop: "r g b".
function MeanRgb($b) {
  $px = [Px]::Pixels($b); $r = 0; $g = 0; $bl = 0
  foreach ($c in $px) { $r += ($c -shr 16) -band 255; $g += ($c -shr 8) -band 255; $bl += $c -band 255 }
  $n = [math]::Max(1, $px.Count)
  return @([int]($r / $n), [int]($g / $n), [int]($bl / $n))
}

# Text on screen by Windows' OCR (Windows.Media.Ocr), for what UI Automation cannot see: a toast
# sits in a window band a normal program cannot read, the settings page of a release build.
# The crop is enlarged twice first; '' when no OCR language is installed.
function OcrRead($x, $y, $w, $h, $name = 'ocr', $bitmap = $null) {
  Add-Type -AssemblyName System.Runtime.WindowsRuntime
  $null = [Windows.Media.Ocr.OcrEngine, Windows.Foundation, ContentType = WindowsRuntime]
  $null = [Windows.Graphics.Imaging.BitmapDecoder, Windows.Graphics, ContentType = WindowsRuntime]
  $null = [Windows.Storage.StorageFile, Windows.Storage, ContentType = WindowsRuntime]
  $asTask = @([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object { $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' })[0]
  $await = { param($op, $type) $t = $asTask.MakeGenericMethod($type).Invoke($null, @($op)); $t.Wait(-1) | Out-Null; $t.Result }
  $src = if ($bitmap) { $bitmap } else { [Px]::Grab($x, $y, $w, $h) }
  $big = New-Object Drawing.Bitmap ($w * 2), ($h * 2)
  $g = [Drawing.Graphics]::FromImage($big); $g.InterpolationMode = 'HighQualityBicubic'; $g.DrawImage($src, 0, 0, $w * 2, $h * 2); $g.Dispose()
  $path = "$PfShots\$name.png"; $big.Save($path); $big.Dispose(); $src.Dispose()
  $eng = [Windows.Media.Ocr.OcrEngine]::TryCreateFromUserProfileLanguages()
  if (-not $eng) { Log 'ocr: no OCR language'; return $null }
  $file = & $await ([Windows.Storage.StorageFile]::GetFileFromPathAsync($path)) ([Windows.Storage.StorageFile])
  $stream = & $await ($file.OpenAsync([Windows.Storage.FileAccessMode]::Read)) ([Windows.Storage.Streams.IRandomAccessStream])
  $dec = & $await ([Windows.Graphics.Imaging.BitmapDecoder]::CreateAsync($stream)) ([Windows.Graphics.Imaging.BitmapDecoder])
  $bmp = & $await ($dec.GetSoftwareBitmapAsync()) ([Windows.Graphics.Imaging.SoftwareBitmap])
  $res = & $await ($eng.RecognizeAsync($bmp)) ([Windows.Media.Ocr.OcrResult])
  $stream.Dispose()
  return $res
}
function OcrText($x, $y, $w, $h, $name = 'ocr') { $r = OcrRead $x $y $w $h $name; if ($r) { return "$($r.Text)" }; return '' }
# The text of a window from the window's own picture, not from the screen: what lies over the
# window (a notification of Windows over a card of PecoFence) is not read.
function OcrWindow($hwnd, $name = 'ocr') {
  $q = Rect $hwnd; $w = $q.R - $q.L; $h = $q.B - $q.T
  if ($w -le 0 -or $h -le 0) { return '' }
  $r = OcrRead 0 0 $w $h $name ([Px]::GrabWindow($hwnd, $w, $h))
  if ($r) { return "$($r.Text)" }; return ''
}
# Where a text is on screen: the centre of the first, shortest run of OCR words in the box that
# matches $want (a regex: anchor it, '^Fluent$', when a line may hold more), as @(x, y) in screen
# pixels, or $null. Settings pages, dialogs and cards move their controls between builds; their
# labels stay, so a release build can be clicked by label.
function OcrFind($want, $x = 0, $y = 0, $w = 0, $h = 0) {
  if ($w -le 0) { $w = [G]::GetSystemMetrics(0) - $x }
  if ($h -le 0) { $h = [G]::GetSystemMetrics(1) - $y }
  $r = OcrRead $x $y $w $h 'ocr-find'
  if (-not $r) { return $null }
  foreach ($line in $r.Lines) {
    if ($line.Text -notmatch $want) { continue }
    $words = @($line.Words)
    for ($n = 1; $n -le $words.Count; $n++) {
      for ($i = 0; $i + $n -le $words.Count; $i++) {
        $run = @($words[$i..($i + $n - 1)])
        if ((($run | ForEach-Object { $_.Text }) -join ' ') -notmatch $want) { continue }
        $b = @($run | ForEach-Object { $_.BoundingRect })
        $l = ($b | ForEach-Object { $_.X } | Measure-Object -Minimum).Minimum
        $t = ($b | ForEach-Object { $_.Y } | Measure-Object -Minimum).Minimum
        $rr = ($b | ForEach-Object { $_.X + $_.Width } | Measure-Object -Maximum).Maximum
        $bb = ($b | ForEach-Object { $_.Y + $_.Height } | Measure-Object -Maximum).Maximum
        # The crop was enlarged twice for OCR.
        $pt = @([int]($x + ($l + $rr) / 4), [int]($y + ($t + $bb) / 4))
        Log "OcrFind '$want' -> $($pt -join ',') (in '$($line.Text)')"
        return $pt
      }
    }
  }
  Log "OcrFind '$want': not found in '$($r.Text)'"
  return $null
}
# Clicks the label found by OcrFind; $false when it is not on screen.
function OcrClick($want, $x = 0, $y = 0, $w = 0, $h = 0) {
  $pt = OcrFind $want $x $y $w $h
  if (-not $pt) { return $false }
  [G]::Click($pt[0], $pt[1]); Start-Sleep -Milliseconds 400
  return $true
}
# The toast at the bottom right, read by OCR until it says `$want` (or $sec run out).
# A toast slides in from the right: a picture taken on its way has the start of every line and
# not its end (2026-12-01, shellext-menu-off: 'Windows entries in icon m' matched, the check then
# missed the module's name at the end of the text). So the toast is read once more when it has
# come in, and that text is the answer.
function ToastOcr($want = 'PecoFence', $sec = 8) {
  $t = ''
  for ($i = 0; $i -lt $sec; $i++) {
    $t = OcrText 1200 640 400 210 "toast-$i"
    if ($t -match $want) {
      Start-Sleep -Milliseconds 700
      $whole = OcrText 1200 640 400 210 "toast-$i-whole"
      if ($whole -match $want) { return $whole }
      return $t
    }
    Start-Sleep -Milliseconds 700
  }
  return $t
}
