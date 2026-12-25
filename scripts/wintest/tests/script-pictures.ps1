# Pictures of script fence and plugin rows are decoded off the UI thread (round 2026-12-07). The draw
# decoded a row's picture on the UI thread when it was new: a photo of 1 MB took 11 to 17 ms and one of
# 20 MB 104 to 192 ms on a test box, and no fence did anything meanwhile; a blurred picture was decoded
# once more, sharp, when the pointer came to it. Now new rows of a fence that shows rows wait until a
# worker thread has decoded their pictures (a blurred one with its sharp form), the rows on screen stay
# until then, and rows and pictures are put on screen in one draw. A picture of a small file (64 KB at
# most) is decoded in the draw as before.
#   N  new output of a script that showed two lines of text: the old lines stay until the new rows and
#      both photos are there, in one frame, at their final places
#   F  the first result of a new fence, after 正在运行…: text and photos fade in together, the lines
#      at their final places from the first frame
#   H  a plugin's blurred photo under the pointer: the picture is there in every frame
#   I  an icon-size picture: decoded in the draw, the rows do not wait
#   C  a click on a row while new rows wait for their photos: the row on screen runs (its copy=), not the row
#      with the same number of the new output; the new rows come afterwards
#   T  the same for a plugin's to-do: a tick on the old row while the plugin's new view waits tells the plugin
#      the old row's id
#   S  a script that keeps printing, twelve screens 120 ms apart, each a line and a photo of 20 MB from a file of
#      its own (200 ms to decode): screens come on screen while it prints, each with its line and its photo in
#      one frame, the last one printed is the one shown at the end, and none is decoded in a draw
# (A script fence that is a tab of another fence, 0.5.7 on: its rows wait for their pictures only while its
# tab is the one shown, tool-tabs.ps1.)
# Every part says the longest message of the UI thread. On a build before the change the checks marked
# (new) fail. The text is red and the pictures blue, on a grey wallpaper: the frames are read by colour.
trap { PfTrap $_; continue }
if (-not $Part) { $Part = 'NFHICTS' }
Add-Type -AssemblyName System.Drawing
Add-Type -ReferencedAssemblies System.Drawing @'
using System; using System.Collections.Generic; using System.Diagnostics; using System.Drawing; using System.Drawing.Imaging; using System.Runtime.InteropServices; using System.Text;
public static class SpCam {
  [DllImport("user32.dll")] static extern void mouse_event(uint f, int dx, int dy, uint d, UIntPtr e);
  [DllImport("user32.dll")] static extern int GetSystemMetrics(int i);
  public static List<int[]> Frames = new List<int[]>(); public static List<long> Times = new List<long>(); static int W, H;
  // Looks at a place of the screen for ms and keeps every picture that differs from the one before it;
  // how many times it looked. moveAt >= 0: the pointer goes to mx,my that long after the begin.
  public static int Run(int x, int y, int w, int h, int ms, int moveAt, int mx, int my) {
    Frames.Clear(); Times.Clear(); W = w; H = h; int looks = 0; bool moved = moveAt < 0;
    var sw = Stopwatch.StartNew();
    using (var b = new Bitmap(w, h, PixelFormat.Format32bppArgb)) using (var g = Graphics.FromImage(b)) {
      while (sw.ElapsedMilliseconds < ms) {
        long at = sw.ElapsedMilliseconds;
        if (!moved && at >= moveAt) { moved = true; mouse_event(0x8001, mx * 65535 / (GetSystemMetrics(0) - 1), my * 65535 / (GetSystemMetrics(1) - 1), 0, UIntPtr.Zero); }
        g.CopyFromScreen(x, y, 0, 0, new Size(w, h));
        var d = b.LockBits(new Rectangle(0, 0, w, h), ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
        var px = new int[w * h]; Marshal.Copy(d.Scan0, px, 0, px.Length); b.UnlockBits(d); looks++;
        bool same = Frames.Count > 0;
        if (same) { var last = Frames[Frames.Count - 1]; for (int i = 0; i < px.Length; i += 3) if (px[i] != last[i]) { same = false; break; } }
        if (!same) { Frames.Add(px); Times.Add(at); }
      }
    }
    return looks;
  }
  static int Red(int c) { int r = (c >> 16) & 255, g = (c >> 8) & 255, b = c & 255; return r - Math.Max(g, b); }
  static int Blue(int c) { int r = (c >> 16) & 255, b = c & 255; return b - r; }
  static int Count(int[] px, int y0, int y1, int min) { int n = 0; for (int y = Math.Max(0, y0); y < Math.Min(H, y1); y++) for (int x = 0; x < W; x++) if (Blue(px[y * W + x]) >= min) n++; return n; }
  // Each kept picture as "ms|tops of the red text lines|blue pixels between y0 and y1|between y1 and y2".
  // Red and blue count from three tenths of their strength in the last picture, so a text and a picture
  // that fade in together are counted from the same frame.
  public static string Read(int y0, int y1, int y2) {
    if (Frames.Count == 0) return "";
    var end = Frames[Frames.Count - 1]; int redFull = 1, blueFull = 1;
    for (int i = 0; i < end.Length; i++) { redFull = Math.Max(redFull, Red(end[i])); blueFull = Math.Max(blueFull, Blue(end[i])); }
    int redMin = Math.Max(20, redFull * 3 / 10), blueMin = Math.Max(20, blueFull * 3 / 10);
    var sb = new StringBuilder();
    for (int f = 0; f < Frames.Count; f++) {
      var px = Frames[f]; var tops = new List<int>(); bool inLine = false;
      for (int y = 0; y < H; y++) {
        int n = 0; for (int x = 0; x < W; x++) if (Red(px[y * W + x]) >= redMin) n++;
        if (n >= 3 && !inLine) { tops.Add(y); inLine = true; } else if (n < 3) inLine = false;
      }
      sb.Append(Times[f] + "|" + string.Join(",", tops) + "|" + Count(px, y0, y1, blueMin) + "|" + Count(px, y1, y2, blueMin) + "\n");
    }
    return sb.ToString().Trim();
  }
  // A photo that does not compress, in shades of blue (the frames tell it from the red text): noise with a few
  // big shapes on it, as a JPEG of about mb MB and at most maxSide pixels wide; "width x height".
  public static string Photo(string path, double mb, int maxSide) {
    double want = mb * 1048576 / 0.9; int w = 0, h = 0;
    for (int t = 0; t < 4; t++) {
      w = Math.Min(maxSide, (int)Math.Sqrt(want * 4 / 3)); h = w * 3 / 4;
      using (var b = new Bitmap(w, h, PixelFormat.Format24bppRgb)) {
        var d = b.LockBits(new Rectangle(0, 0, w, h), ImageLockMode.WriteOnly, PixelFormat.Format24bppRgb);
        var row = new byte[d.Stride]; uint s = 12345;
        for (int y = 0; y < h; y++) {
          for (int x = 0; x < w; x++) { s ^= s << 13; s ^= s >> 17; s ^= s << 5; row[x * 3] = (byte)(190 + (s & 63)); row[x * 3 + 1] = (byte)((s >> 8) & 255); row[x * 3 + 2] = (byte)((s >> 16) % 60); }
          Marshal.Copy(row, 0, IntPtr.Add(d.Scan0, y * d.Stride), d.Stride);
        }
        b.UnlockBits(d);
        using (var g = Graphics.FromImage(b)) using (var dark = new SolidBrush(Color.FromArgb(0, 20, 200))) using (var light = new SolidBrush(Color.FromArgb(40, 250, 255))) {
          g.FillEllipse(dark, w / 10, h / 8, w / 3, h / 2); g.FillEllipse(light, w / 2, h / 3, w / 3, h / 2); g.FillRectangle(dark, w * 3 / 4, h / 10, w / 6, h / 5);
        }
        ImageCodecInfo codec = null; foreach (var c in ImageCodecInfo.GetImageEncoders()) if (c.MimeType == "image/jpeg") codec = c;
        var p = new EncoderParameters(1); p.Param[0] = new EncoderParameter(System.Drawing.Imaging.Encoder.Quality, 90L);
        b.Save(path, codec, p);
      }
      double got = new System.IO.FileInfo(path).Length / 1048576.0;
      if ((got >= mb * 0.9 && got <= mb * 1.1) || (w == maxSide && got < mb)) break;
      want = want * mb / got;
    }
    return w + "x" + h;
  }
  public static void Save(int f, string path) {
    using (var b = new Bitmap(W, H, PixelFormat.Format32bppArgb)) {
      var d = b.LockBits(new Rectangle(0, 0, W, H), ImageLockMode.WriteOnly, PixelFormat.Format32bppArgb);
      Marshal.Copy(Frames[f], 0, d.Scan0, Frames[f].Length); b.UnlockBits(d); b.Save(path, ImageFormat.Png);
    }
  }
}
'@
# A photo in shades of blue (the frames tell it from the red text), as a JPEG.
function SpPhoto([string]$path, [int]$w, [int]$h, [int]$seed, [long]$quality) {
  $bmp = New-Object Drawing.Bitmap $w, $h, ([Drawing.Imaging.PixelFormat]::Format24bppRgb)
  $g = [Drawing.Graphics]::FromImage($bmp)
  $rnd = New-Object Random $seed
  $g.Clear([Drawing.Color]::FromArgb(255, 30, 110, 220))
  $n = [Math]::Max(40, [int]($w * $h / 30000))
  for ($i = 0; $i -lt $n; $i++) {
    $b = New-Object Drawing.SolidBrush ([Drawing.Color]::FromArgb(255, $rnd.Next(60), $rnd.Next(60, 200), $rnd.Next(190, 256)))
    $g.FillEllipse($b, $rnd.Next($w), $rnd.Next($h), $rnd.Next(8, 300), $rnd.Next(8, 300)); $b.Dispose()
  }
  $g.Dispose()
  if ($path -like '*.png') { $bmp.Save($path, [Drawing.Imaging.ImageFormat]::Png) }
  else {
    $codec = [Drawing.Imaging.ImageCodecInfo]::GetImageEncoders() | Where-Object { $_.MimeType -eq 'image/jpeg' }
    $p = New-Object Drawing.Imaging.EncoderParameters 1
    $p.Param[0] = New-Object Drawing.Imaging.EncoderParameter ([Drawing.Imaging.Encoder]::Quality, $quality)
    $bmp.Save($path, $codec, $p)
  }
  $bmp.Dispose()
  return "$([math]::Round((Get-Item $path).Length / 1MB, 2)) MB"
}
$script:SpFrom = 0
$script:SpBytes = 0
function SpMark() { $script:SpFrom = @(Get-Content (PfLogPath) -Encoding UTF8).Count; $script:SpBytes = (Get-Item (PfLogPath)).Length }
function SpSince() {
  $all = @(Get-Content (PfLogPath) -Encoding UTF8)
  if ($all.Count -le $script:SpFrom) { return @() }
  return @($all[$script:SpFrom..($all.Count - 1)])
}
# What the log has since the mark: the longest message of the UI thread, the pictures decoded in a draw and on a
# worker thread, whether rows waited for their pictures.
function SpSaid() {
  $l = @(SpSince)
  $longest = 0.0
  foreach ($x in $l) { if ($x -match 'slow message ms=([\d.]+)' -and [double]$Matches[1] -gt $longest) { $longest = [double]$Matches[1] } }
  $draw = @($l | ForEach-Object { if ($_ -match 'script fence picture decoded in the draw.* ms=([\d.]+) file_bytes=(\d+)') { "$($Matches[1]) ms ($([math]::Round([double]$Matches[2] / 1MB, 1)) MB)" } })
  $worker = @($l | ForEach-Object { if ($_ -match 'script fence picture decoded on a worker thread.* ms=([\d.]+) file_bytes=(\d+).* forms=(\d+)') { "$($Matches[1]) ms ($([math]::Round([double]$Matches[2] / 1MB, 1)) MB, $($Matches[3]) form(s))" } })
  $waited = @($l | Where-Object { $_ -match 'the new rows are kept aside until their pictures are decoded' }).Count
  $shown = @($l | ForEach-Object { if ($_ -match 'rows and pictures are shown together') { if ($_ -match 'waited_ms=(\d+)') { [int]$Matches[1] } else { 0 } } })
  return @{ longest = [int]$longest; draw = $draw; worker = $worker; waited = $waited; shown = $shown; text = "longest message of the UI thread $([int]$longest) ms; decoded in a draw: $(if ($draw.Count) { $draw -join ', ' } else { 'none' }); on a worker thread: $(if ($worker.Count) { $worker -join ', ' } else { 'none' }); rows waited for pictures $waited time(s)$(if ($shown.Count) { ", shown after $($shown -join ', ') ms" })" }
}
# The kept frames as objects: ms, tops (of the red text lines), a and b (blue pixels of the two pictures' places).
function SpFrames([int]$y0 = 0, [int]$y1 = 0, [int]$y2 = 0) {
  return @(([SpCam]::Read($y0, $y1, $y2) -split [char]10) | Where-Object { $_ } | ForEach-Object {
    $p = $_ -split '\|'
    [pscustomobject]@{ ms = [int]$p[0]; tops = @($p[1] -split ',' | Where-Object { $_ } | ForEach-Object { [int]$_ }); a = [int]$p[2]; b = [int]$p[3] }
  })
}
function SpLine($f) { return "$($f.ms) ms: text lines at y $($f.tops -join ','); blue pixels of the upper picture $($f.a), of the lower $($f.b)" }
# The place the frames are taken from: the fence at 120,110 420x420 and a little around it.
$CamX = 100; $CamY = 90; $CamW = 460; $CamH = 460
# A frame's kind: where its lines of red text are, and whether each picture is there.
function SpKind($f) { return "$($f.tops -join ',')|$($f.a -gt 20)|$($f.b -gt 20)" }
$Cli = "$PfApp\pecofence-cli.exe"
$Rows = @()
function SpSay($row) { Log "SP $row"; $script:Rows += $row; [IO.File]::WriteAllLines("$PfRun\pictures.txt", [string[]]$script:Rows) }

Case 'setup'
CloseWindows
Set-Culture en-US
GreyWallpaper
$mbOf = { param($f) "$([math]::Round((Get-Item $f).Length / 1MB, 1)) MB" }
$d1 = [SpCam]::Photo("$PfRun\sp-1mb.jpg", 1, 20000); $m1 = & $mbOf "$PfRun\sp-1mb.jpg"
$d20 = [SpCam]::Photo("$PfRun\sp-20mb.jpg", 20, 20000); $m20 = & $mbOf "$PfRun\sp-20mb.jpg"
# A plugin's picture has 4096 pixels on a side at most.
$dp = [SpCam]::Photo("$PfRun\sp-plugin.jpg", 20, 4000); $mp = & $mbOf "$PfRun\sp-plugin.jpg"
SpPhoto "$PfRun\sp-icon.png" 48 48 5 90 | Out-Null
SpSay "pictures: JPEG $d1 of $m1, JPEG $d20 of $m20, the plugin's JPEG $dp of $mp, a 48x48 PNG of $([math]::Round((Get-Item "$PfRun\sp-icon.png").Length / 1KB, 1)) KB"
$nl = [Environment]::NewLine
$photos = '"a photo of 20 MB | color=#ff0000"' + $nl + '" | image=""' + "$PfRun\sp-20mb.jpg" + '"" height=120"' + $nl + '"a photo of 1 MB | color=#ff0000"' + $nl + '" | image=""' + "$PfRun\sp-1mb.jpg" + '"" height=80"' + $nl + '"the end | color=#ff0000"'
# With the flag file the script prints the photos, without it two lines of text.
Set-Content "$PfRun\sp-rows.ps1" -Value ('if (Test-Path "' + "$PfRun\sp-flag.txt" + '") {' + $nl + $photos + $nl + '} else {' + $nl + '"no photos yet | color=#ff0000"' + $nl + '"a second line | color=#ff0000"' + $nl + '}') -Encoding UTF8
Set-Content "$PfRun\sp-first.ps1" -Value $photos -Encoding UTF8
Set-Content "$PfRun\sp-icon.ps1" -Value ('"an icon | color=#ff0000"' + $nl + '" | image=""' + "$PfRun\sp-icon.png" + '"" height=48"') -Encoding UTF8
# A plugin whose view is a blurred photo of its data folder between two lines.
New-Item -ItemType Directory -Force "$PfRun\sp-plugin" | Out-Null
Set-Content "$PfRun\sp-plugin\plugin.json" '{ "id": "sp-blur", "version": "1.0.0", "api": 1, "layer": "light", "name": { "en": "Blurred photo" }, "description": { "en": "For tests/script-pictures.ps1." }, "author": "DayuanJiang", "minPecoFence": "0.4.0", "permissions": {} }' -Encoding UTF8
Set-Content "$PfRun\sp-plugin\main.js" 'pf.on("start", () => pf.show({ rows: [{ text: "a blurred photo", color: "#ff0000" }, { image: "photo.jpg", height: 120, blur: true }, { text: "the end", color: "#ff0000" }] }));' -Encoding UTF8
Set-Content "$PfRun\sp-plugin\README.md" '# Blurred photo' -Encoding UTF8
PfPlacePlugin "$PfRun\sp-plugin" 'sp-blur'
# Parts C and T: three photos of 20 MB in the script's new rows and ten in the plugin's new view, so that they wait
# more than half a second.
foreach ($n in 'bcdefghijkl'.ToCharArray()) { Copy-Item "$PfRun\sp-20mb.jpg" "$PfRun\sp-20mb-$n.jpg" -Force }
# Part S: a script that keeps running: twelve screens 120 ms apart, each a line and a photo of 20 MB from a file of
# its own, then it says when the last one was printed and stays.
$stream = @'
# <pecofence.type>streamable</pecofence.type>
$files = @('sp-20mb.jpg') + @('bcdefghijkl'.ToCharArray() | ForEach-Object { "sp-20mb-$_.jpg" })
foreach ($k in 1..12) {
  $name = if ($k -eq 12) { 'the last screen' } else { "screen $k" }
  Write-Output ("~~~" + [char]10 + "$name | color=#ff0000" + [char]10 + ' | image="RUN\' + $files[$k - 1] + '" height=120')
  if ($k -eq 1) { [IO.File]::WriteAllText('RUN\sp-stream-first.txt', [DateTime]::UtcNow.ToString('o')) }
  if ($k -eq 12) { [IO.File]::WriteAllText('RUN\sp-stream-last.txt', [DateTime]::UtcNow.ToString('o')) }
  Start-Sleep -Milliseconds 120
}
Start-Sleep -Seconds 120
'@
Set-Content "$PfRun\sp-stream.ps1" -Value ($stream -replace 'RUN', $PfRun) -Encoding UTF8
$three = (@('sp-20mb.jpg', 'sp-20mb-b.jpg', 'sp-20mb-c.jpg') | ForEach-Object { '" | image=""' + "$PfRun\$_" + '"" height=60"' }) -join $nl
Set-Content "$PfRun\sp-click.ps1" -Value ('if (Test-Path "' + "$PfRun\sp-click-flag.txt" + '") {' + $nl + '"new first | copy=NEW-ONE"' + $nl + $three + $nl + '"new second | copy=NEW-TWO"' + $nl + '} else {' + $nl + '"old first | copy=OLD-ONE"' + $nl + '"old second | copy=OLD-TWO"' + $nl + '}') -Encoding UTF8
New-Item -ItemType Directory -Force "$PfRun\sp-tick" | Out-Null
Set-Content "$PfRun\sp-tick\plugin.json" '{ "id": "sp-tick", "version": "1.0.0", "api": 1, "layer": "light", "name": { "en": "Tick" }, "description": { "en": "For tests/script-pictures.ps1." }, "author": "DayuanJiang", "minPecoFence": "0.4.0", "permissions": {} }' -Encoding UTF8
Set-Content "$PfRun\sp-tick\main.js" @'
let got = "nothing";
const first = () => pf.show({ rows: [{ text: "old task", todo: false, id: "old" }, { text: "go", id: "go" }, { text: "got: " + got }] });
const second = () => pf.show({ rows: [{ text: "new task", todo: false, id: "new" }].concat("abcdefghij".split("").map((n) => ({ image: n + ".jpg", height: 24 })), [{ text: "got: " + got }]) });
pf.on("start", first);
pf.on("click", (c) => { if (c.id === "go") second(); });
pf.on("change", (c) => { got = c.id + " " + c.value; pf.show({ rows: [{ text: "got: " + got }] }); });
'@ -Encoding UTF8
Set-Content "$PfRun\sp-tick\README.md" '# Tick' -Encoding UTF8
PfPlacePlugin "$PfRun\sp-tick" 'sp-tick'
New-Item -ItemType Directory -Force "$PfApp\config\plugins-data\sp-tick" | Out-Null
foreach ($n in 'abcdefghij'.ToCharArray()) { Copy-Item "$PfRun\sp-plugin.jpg" "$PfApp\config\plugins-data\sp-tick\$n.jpg" -Force }
New-Item -ItemType Directory -Force "$PfApp\config\plugins-data\sp-blur" | Out-Null
Copy-Item "$PfRun\sp-plugin.jpg" "$PfApp\config\plugins-data\sp-blur\photo.jpg" -Force
PfStart -Script (DumpScript 500 25 3000)
Pf settings set featureTips false | Out-Null
Pf settings set tools.enabled true | Out-Null
Start-Sleep -Seconds 2
ClearFences
ParkMouse 1300 800
Check 'setup: the photos are drawn' ((Test-Path "$PfRun\sp-20mb.jpg") -and (Test-Path "$PfRun\sp-1mb.jpg")) "$m1, $m20, $mp"

# The clickable rows of a script fence as the test script's dump has them, and the screen point of row $line.
function SpRowPt($title, $line) {
  $w = DumpOf $title 5
  $v = DumpVal $w 'script_rows'
  if (-not $v -or $v -eq '-') { return $null }
  $p = @($v -split ';' | ForEach-Object { $pair = $_ -split ':'; $n = $pair[1] -split ','; [pscustomobject]@{ i = [int]$pair[0]; l = [double]$n[0]; t = [double]$n[1]; r = [double]$n[2]; b = [double]$n[3] } } | Where-Object { $_.i -eq $line }) | Select-Object -First 1
  if (-not $p) { return $null }
  $sc = [double](DumpVal $w 'content_y') / 36.0
  return @([int]($w.l + [double](DumpVal $w 'content_x') + ($p.l + $p.r) / 2 * $sc), [int]($w.t + [double](DumpVal $w 'content_y') + ($p.t + $p.b) / 2 * $sc))
}
# Waits until the log has a line like $regex after the mark, looking every 15 ms; the line, or $null after $ms.
function SpWaitLine([string]$regex, [int]$ms) {
  $sw = [Diagnostics.Stopwatch]::StartNew()
  while ($sw.ElapsedMilliseconds -lt $ms) {
    # Only what was written since the mark is read: the whole log takes a tenth of a second.
    $fs = [IO.File]::Open((PfLogPath), 'Open', 'Read', 'ReadWrite, Delete')
    [void]$fs.Seek($script:SpBytes, 'Begin')
    $buf = New-Object byte[] ([Math]::Max(0, $fs.Length - $script:SpBytes)); [void]$fs.Read($buf, 0, $buf.Length); $fs.Close()
    $hit = @([Text.Encoding]::UTF8.GetString($buf) -split [char]10 | Where-Object { $_ -match $regex }) | Select-Object -First 1
    if ($hit) { return $hit }
    Start-Sleep -Milliseconds 10
  }
  return $null
}
function SpAt($line) { if ("$line" -match '^\S+T(\d\d:\d\d:\d\d\.\d{3})') { return $Matches[1] }; return 'no line' }

function SpClick() {
  trap { PfTrap $_; continue }
  Case 'C a click on a row while the new rows wait for their photos'
  Remove-Item "$PfRun\sp-click-flag.txt" -ErrorAction SilentlyContinue
  Pf fence create --script "$PfRun\sp-click.ps1" --title Click --rect '120,110,420,420' | Out-Null
  for ($k = 0; $k -lt 40 -and (FenceOut 'Click') -notmatch 'old second'; $k++) { Start-Sleep -Milliseconds 250 }
  Start-Sleep -Seconds 2
  $at = SpRowPt 'Click' 0
  Set-Clipboard 'nothing copied'
  Set-Content "$PfRun\sp-click-flag.txt" 'x' -Encoding ASCII
  if ($at) { [G]::MoveTo($at[0], $at[1]) }
  Start-Sleep -Milliseconds 300
  SpMark
  Start-Process $Cli -ArgumentList 'fence', 'refresh', 'Click' -WindowStyle Hidden
  # The moment the new rows are kept aside: the first row, still the old one on screen, is clicked.
  $kept = SpWaitLine 'the new rows are kept aside until their pictures are decoded' 8000
  if ($at) { [G]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 30; [G]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero) }
  $shown = SpWaitLine 'rows and pictures are shown together' 8000
  for ($k = 0; $k -lt 40 -and (FenceOut 'Click') -notmatch 'new second'; $k++) { Start-Sleep -Milliseconds 250 }
  Start-Sleep -Milliseconds 500
  $clicked = @(SpSince | Where-Object { $_ -match 'script row clicked' }) | Select-Object -First 1
  $copied = "$(Get-Clipboard)"
  $said = SpSaid
  ParkMouse 1300 800
  SpSay "C click in the wait | the new rows were kept aside at $(SpAt $kept), the click on the first row was taken at $(SpAt $clicked), rows and photos were shown at $(SpAt $shown) | the clipboard has: $copied | the fence shows afterwards: $((FenceOut 'Click') -replace '\s+', ' ') | $($said.text)"
  Check 'C (new) the new rows waited, and the click came while the old rows were on screen' ($kept -and $clicked -and $shown -and (SpAt $kept) -le (SpAt $clicked) -and (SpAt $clicked) -le (SpAt $shown)) "kept aside at $(SpAt $kept), click taken at $(SpAt $clicked), shown at $(SpAt $shown)"
  Check 'C (new) the click ran the row on screen: the old first row''s text is copied' ($copied -eq 'OLD-ONE') "the clipboard has '$copied' (OLD-ONE: the row on screen; NEW-ONE: the row with the same number of the output that waited)"
  Check 'C the new rows are shown afterwards' ((FenceOut 'Click') -match 'new first' -and (FenceOut 'Click') -match 'new second') "$((FenceOut 'Click') -replace '\s+', ' ')"
  # A click now runs the new row.
  $at = SpRowPt 'Click' 0
  if ($at) { [G]::Click($at[0], $at[1]) }; Start-Sleep -Milliseconds 800
  Check 'C a click on the first row afterwards runs the new row' ("$(Get-Clipboard)" -eq 'NEW-ONE') "the clipboard has '$(Get-Clipboard)'"
  ParkMouse 1300 800
  Pf fence delete Click | Out-Null; Start-Sleep -Seconds 1
}

function SpTick() {
  trap { PfTrap $_; continue }
  Case 'T a tick on a plugin''s to-do while its new view waits for its photos'
  $id = PfPluginFence 'Tick' '120,110,420,420' 'sp-tick'
  for ($k = 0; $k -lt 60 -and (FenceOut $id) -notmatch 'got: nothing'; $k++) { Start-Sleep -Milliseconds 250 }
  Start-Sleep -Seconds 2
  $task = SpRowPt 'Tick' 0; $go = SpRowPt 'Tick' 1
  SpMark
  if ($go) { [G]::Click($go[0], $go[1]) }
  # The to-do's box is at the row's left end.
  $w = DumpOf 'Tick' 5
  $box = if ($task) { @([int]($w.l + [double](DumpVal $w 'content_x') + 22), $task[1]) } else { $null }
  if ($box) { [G]::MoveTo($box[0], $box[1]) }
  $kept = SpWaitLine 'the new rows are kept aside until their pictures are decoded' 8000
  if ($box) { [G]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 30; [G]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero) }
  for ($k = 0; $k -lt 40 -and (FenceOut $id) -notmatch 'got: (old|new)'; $k++) { Start-Sleep -Milliseconds 250 }
  Start-Sleep -Milliseconds 500
  $clicked = @(SpSince | Where-Object { $_ -match 'plugin fence: row clicked' }) | Select-Object -Last 1
  $shows = "$(FenceOut $id)" -replace '\s+', ' '
  $said = SpSaid
  ParkMouse 1300 800
  SpSay "T tick in the wait | the new view was kept aside at $(SpAt $kept), the tick was taken at $(SpAt $clicked) | the plugin shows: $shows | $($said.text)"
  $worker = @(SpSince | Where-Object { $_ -match 'the worker thread is through' }) | Select-Object -First 1
  Check 'T (new) the plugin''s new view waited for its photos when the tick came' ($kept -and $clicked -and $worker -and (SpAt $kept) -le (SpAt $clicked) -and (SpAt $clicked) -le (SpAt $worker)) "kept aside at $(SpAt $kept), tick taken at $(SpAt $clicked), the photos decoded at $(SpAt $worker)"
  Check 'T (new) the tick told the plugin the row on screen: the old task' ($shows -match 'got: old true') "the plugin shows: $shows (old: the row on screen; new: the row with the same number of the view that waited)"
  Pf fence delete $id | Out-Null; Start-Sleep -Seconds 1
}

function SpStream() {
  trap { PfTrap $_; continue }
  Case 'S a script that keeps printing screens with photos'
  # Each of the twelve photos is read once before the stream begins. The checks below time how soon a screen
  # follows its photo, and they stand on a photo that decodes in about 0.2 s. On a box in its first quarter of an
  # hour the first read of such a file from the disk took 1 to 3.6 s now and then (18 of 120 first reads of a copy
  # made 30 s before, by a plain loop of 4 KB reads without PecoFence; none of 60 on a box that had run for
  # hours; 2026-12-15): Windows' own work after a start keeps the disk busy. PecoFence then decoded one photo in
  # 1.1 to 3.2 s on its worker thread, the thread of the windows never waited over 27 ms, and two checks of this
  # case failed in 10 of 11 runs on such boxes. Read once, a file comes from memory.
  foreach ($f in @('sp-20mb.jpg') + @('bcdefghijkl'.ToCharArray() | ForEach-Object { "sp-20mb-$_.jpg" })) { [void][IO.File]::ReadAllBytes("$PfRun\$f") }
  Remove-Item "$PfRun\sp-stream-first.txt", "$PfRun\sp-stream-last.txt" -ErrorAction SilentlyContinue
  SpMark
  Start-Process $Cli -ArgumentList 'fence', 'create', '--script', "$PfRun\sp-stream.ps1", '--title', 'Stream', '--rect', '120,110,420,420' -WindowStyle Hidden
  $looks = [SpCam]::Run($CamX, $CamY, $CamW, $CamH, 8000, -1, 0, 0)
  $f = @(SpFrames 0 $CamH $CamH)
  $said = SpSaid
  $log = @(SpSince)
  $apart = @($f | Where-Object { ($_.tops.Count -gt 0) -ne ($_.a -gt 500) })
  $screens = @($f | Where-Object { $_.tops.Count -gt 0 -and $_.a -gt 500 })
  # The screens that came on screen, by the program's own line, and when (ms after the script's first screen).
  $stamp = { param($file) if (Test-Path $file) { [datetime]::Parse((Get-Content $file)).ToUniversalTime() } else { $null } }
  $firstAt = & $stamp "$PfRun\sp-stream-first.txt"; $lastAt = & $stamp "$PfRun\sp-stream-last.txt"
  $took = @($log | Where-Object { $_ -match 'the rows kept aside take their place' } | ForEach-Object { if ($_ -match '^(\S+Z)\s') { [DateTimeOffset]::Parse($Matches[1]).UtcDateTime } })
  $tookMs = @($took | ForEach-Object { if ($firstAt) { [int]($_ - $firstAt).TotalMilliseconds } })
  $whilePrinting = @($took | Where-Object { $lastAt -and $_ -lt $lastAt }).Count
  $overtaken = (@($log | ForEach-Object { if ($_ -match 'they wait behind them.* overtaken=(\d+)') { [int]$Matches[1] } }) | Measure-Object -Sum).Sum
  $lag = if ($lastAt -and $took.Count) { [int]($took[-1] - $lastAt).TotalMilliseconds } else { -1 }
  $n = 0; foreach ($x in $screens) { [SpCam]::Save([array]::IndexOf($f, $x), "$PfShots\s-screen-$n-at-$($x.ms)ms.png"); $n++; if ($n -ge 10) { break } }
  $out = "$(FenceOut 'Stream')" -replace '\s+', ' '
  SpSay "S stream | looked $looks times in 8 s, $($f.Count) different frames, $($screens.Count) with a line and its photo, with one and not the other: $($apart.Count) | screens that took their place after their photo was decoded: $($took.Count), at $($tookMs -join ', ') ms after the script printed its first; $whilePrinting of them while it still printed (the last was printed at $(if ($firstAt -and $lastAt) { [int]($lastAt - $firstAt).TotalMilliseconds }) ms) | the last screen was shown $lag ms after it was printed | the fence shows: $out | $($said.text)"
  Check 'S every screen that is shown has its line and its photo in the same frame' ($screens.Count -ge 1 -and $apart.Count -eq 0) "$($screens.Count) frames with a line and its photo, $($apart.Count) with one and not the other$(if ($apart.Count) { ': ' + (($apart | Select-Object -First 3 | ForEach-Object { SpLine $_ }) -join ' / ') })"
  Check 'S the last screen the script printed is the one shown at the end' ($out -match 'the last screen' -and (@($f | Select-Object -Last 1).a -gt 500)) "the fence shows: $out"
  Check 'S (new) screens come on screen while the script still prints' ($whilePrinting -ge 3) "$whilePrinting screens took their place before the last one was printed, at $($tookMs -join ', ') ms after the first was printed"
  Check 'S (new) no photo is decoded in a draw, and the UI thread''s longest message stays under 50 ms' ($said.draw.Count -eq 0 -and $said.longest -lt 50 -and $said.worker.Count -ge 2) $said.text
  Check 'S no screen waits for good: the last one is shown within 1.5 s of being printed' ($lag -ge 0 -and $lag -lt 1500) "the last screen took its place $lag ms after the script printed it"
  Pf fence delete Stream | Out-Null; Start-Sleep -Seconds 1
}

function SpNew() {
  trap { PfTrap $_; continue }
  Case 'N new output with two photos takes the place of two lines of text'
  Remove-Item "$PfRun\sp-flag.txt" -ErrorAction SilentlyContinue
  Pf fence create --script "$PfRun\sp-rows.ps1" --title Photos --rect '120,110,420,420' | Out-Null
  for ($k = 0; $k -lt 40 -and (FenceOut 'Photos') -notmatch 'a second line'; $k++) { Start-Sleep -Milliseconds 250 }
  Start-Sleep -Seconds 2
  Set-Content "$PfRun\sp-flag.txt" 'x' -Encoding ASCII
  SpMark
  Start-Process $Cli -ArgumentList 'fence', 'refresh', 'Photos' -WindowStyle Hidden
  $looks = [SpCam]::Run($CamX, $CamY, $CamW, $CamH, 5000, -1, 0, 0)
  $end = @(SpFrames) | Select-Object -Last 1
  $t = @($end.tops)
  $f = if ($t.Count -ge 3) { @(SpFrames $t[0] $t[1] $t[2]) } else { @(SpFrames) }
  for ($i = 0; $i -lt $f.Count; $i++) { [SpCam]::Save($i, "$PfShots\n-frame-$i-at-$($f[$i].ms)ms.png") }
  $said = SpSaid
  $old = $f[0]; $new = $f[$f.Count - 1]
  # The kinds of frames in their order (a frame that differs only outside the text and the photos, as by the
  # footer's words, is of the kind before it).
  $kinds = @(); foreach ($x in $f) { if (-not $kinds.Count -or (SpKind $kinds[$kinds.Count - 1]) -ne (SpKind $x)) { $kinds += $x } }
  SpSay "N new output | looked $looks times in 5 s, $($f.Count) different frames of $($kinds.Count) kinds | $(($kinds | ForEach-Object { SpLine $_ }) -join ' / ') | $($said.text)"
  Check 'N the new rows have three lines of text and both photos' ($t.Count -eq 3 -and $new.a -gt 500 -and $new.b -gt 500) (SpLine $new)
  Check 'N the old lines stay until the new rows and both photos come in one frame, at their final places' ($kinds.Count -eq 2 -and $old.tops.Count -eq 2 -and $old.a -eq 0 -and $old.b -eq 0) "$($kinds.Count) kinds of frames (two are right: the old lines, then the new rows with their photos): $(($kinds | ForEach-Object { SpLine $_ }) -join ' / ')"
  Check 'N (new) the UI thread''s longest message stays under 50 ms' ($said.longest -lt 50) $said.text
  Check 'N (new) the rows waited for the photos, which a worker thread decoded; none was decoded in a draw' ($said.waited -ge 1 -and $said.worker.Count -eq 2 -and $said.draw.Count -eq 0) $said.text
  # The pointer over the rows, a refresh with the same photos, a wider fence: nothing is decoded again.
  SpMark
  $w = DumpOf 'Photos' 5
  for ($k = 0; $k -lt 10; $k++) { [G]::MoveTo($w.l + 150 + $k * 8, $w.t + 80 + $k * 20); Start-Sleep -Milliseconds 150 }
  ParkMouse 1300 800
  Pf fence refresh Photos | Out-Null; Start-Sleep -Seconds 3
  Pf fence move Photos --rect '120,110,440,430' | Out-Null; Start-Sleep -Seconds 2
  $again = SpSaid
  Check 'N the pointer over the rows, a refresh and a new size decode nothing again' ($again.draw.Count -eq 0 -and $again.worker.Count -eq 0 -and $again.longest -lt 50) $again.text
  Pf fence delete Photos | Out-Null; Start-Sleep -Seconds 1
}

function SpFirst() {
  trap { PfTrap $_; continue }
  Case 'F the first result of a new fence has two photos'
  SpMark
  Start-Process $Cli -ArgumentList 'fence', 'create', '--script', "$PfRun\sp-first.ps1", '--title', 'First', '--rect', '120,110,420,420' -WindowStyle Hidden
  $looks = [SpCam]::Run($CamX, $CamY, $CamW, $CamH, 6000, -1, 0, 0)
  $end = @(SpFrames) | Select-Object -Last 1
  $t = @($end.tops)
  $f = if ($t.Count -ge 3) { @(SpFrames $t[0] $t[1] $t[2]) } else { @(SpFrames) }
  $said = SpSaid
  $new = $f[$f.Count - 1]
  # A frame is wrong when it has text without both photos or a photo without text, or a line of text at another
  # place than in the end.
  $apart = @($f | Where-Object { ($_.tops.Count -gt 0) -ne ($_.a -gt 20) -or ($_.tops.Count -gt 0) -ne ($_.b -gt 20) })
  $jumps = @($f | Where-Object { @($_.tops | Where-Object { $y = $_; -not ($t | Where-Object { [Math]::Abs($_ - $y) -le 1 }) }).Count -gt 0 })
  $firstWith = @($f | Where-Object { $_.tops.Count -gt 0 -or $_.a -gt 20 -or $_.b -gt 20 }) | Select-Object -First 1
  $n = 0; foreach ($x in $f) { if ($x.tops.Count -gt 0 -or $x.a -gt 20) { [SpCam]::Save([array]::IndexOf($f, $x), "$PfShots\f-frame-$n-at-$($x.ms)ms.png"); $n++; if ($n -ge 8) { break } } }
  SpSay "F first result | looked $looks times in 6 s, $($f.Count) different frames | the first frame with text or a photo: $(if ($firstWith) { SpLine $firstWith }) | the last: $(SpLine $new) | frames with text and photos apart: $($apart.Count) | frames with a line at another place: $($jumps.Count) | $($said.text)"
  Check 'F the result has three lines of text and both photos' ($t.Count -eq 3 -and $new.a -gt 500 -and $new.b -gt 500) (SpLine $new)
  Check 'F text and photos come in the same frame' ($firstWith -and $apart.Count -eq 0) "frames with one and not the other: $($apart.Count)$(if ($apart.Count) { ': ' + (($apart | Select-Object -First 3 | ForEach-Object { SpLine $_ }) -join ' / ') }); the first frame with any: $(if ($firstWith) { SpLine $firstWith })"
  Check 'F no line of text is at another place than in the end' ($jumps.Count -eq 0) "frames with a line elsewhere: $($jumps.Count)$(if ($jumps.Count) { ': ' + (($jumps | Select-Object -First 3 | ForEach-Object { SpLine $_ }) -join ' / ') })"
  Check 'F (new) the UI thread''s longest message stays under 50 ms' ($said.longest -lt 50) $said.text
  Check 'F (new) the rows waited for the photos, which a worker thread decoded; none was decoded in a draw' ($said.waited -ge 1 -and $said.worker.Count -eq 2 -and $said.draw.Count -eq 0) $said.text
  Pf fence delete First | Out-Null; Start-Sleep -Seconds 1
}

function SpHover() {
  trap { PfTrap $_; continue }
  Case 'H a plugin''s blurred photo under the pointer'
  SpMark
  $id = PfPluginFence 'Blur' '120,110,420,420' 'sp-blur'
  for ($k = 0; $k -lt 60 -and (FenceOut $id) -notmatch 'the end'; $k++) { Start-Sleep -Milliseconds 250 }
  Start-Sleep -Seconds 3
  $first = SpSaid
  ParkMouse 1300 800; Start-Sleep -Milliseconds 500
  $blurred = [Px]::Grab($CamX, $CamY, $CamW, $CamH)
  SpMark
  # The pointer goes onto the photo's middle 400 ms after the frames begin (the photo is 160x120 in the middle of
  # its row, under the first line).
  $looks = [SpCam]::Run($CamX, $CamY, $CamW, $CamH, 2500, 400, $CamX + 230, $CamY + 142)
  $f = @(SpFrames 0 $CamH $CamH)
  $said = SpSaid
  $sharp = [Px]::Grab($CamX, $CamY, $CamW, $CamH)
  $diff = [math]::Round([Px]::Diff($blurred, $sharp, 150, 310, 82, 202), 2)
  for ($i = 0; $i -lt [Math]::Min($f.Count, 6); $i++) { [SpCam]::Save($i, "$PfShots\h-frame-$i-at-$($f[$i].ms)ms.png") }
  $least = ($f | ForEach-Object { $_.a } | Measure-Object -Minimum).Minimum
  ParkMouse 1300 800
  SpSay "H blurred photo | the view came: $($first.text) | the pointer onto it: looked $looks times in 2.5 s, $($f.Count) different frames, the fewest blue pixels of the photo in a frame $least (first frame $($f[0].a), last $($f[$f.Count - 1].a)); the picture under the pointer differs from the blurred one by $diff | $($said.text)"
  Check 'H the photo is blurred, and sharp under the pointer' ($f.Count -ge 2 -and $diff -gt 1) "$($f.Count) different frames; mean difference of the photo's place blurred and under the pointer: $diff"
  Check 'H the photo is there in every frame while the pointer comes' ($least -gt [int]($f[0].a / 2)) "the fewest blue pixels of the photo in a frame: $least (blurred, before the pointer came: $($f[0].a))"
  Check 'H (new) the UI thread''s longest message stays under 50 ms when the pointer comes' ($said.longest -lt 50 -and $said.draw.Count -eq 0) $said.text
  Check 'H (new) the blurred photo and its sharp form were decoded together on a worker thread' (@($first.worker | Where-Object { $_ -match '2 form' }).Count -eq 1 -and $first.draw.Count -eq 0) $first.text
  $blurred.Dispose(); $sharp.Dispose()
  Pf fence delete $id | Out-Null; Start-Sleep -Seconds 1
}

function SpIcon() {
  trap { PfTrap $_; continue }
  Case 'I an icon-size picture'
  SpMark
  Pf fence create --script "$PfRun\sp-icon.ps1" --title Icon --rect '120,110,420,420' | Out-Null
  for ($k = 0; $k -lt 40 -and (FenceOut 'Icon') -notmatch 'an icon'; $k++) { Start-Sleep -Milliseconds 250 }
  Start-Sleep -Seconds 2
  $said = SpSaid
  [SpCam]::Run($CamX, $CamY, $CamW, $CamH, 200, -1, 0, 0) | Out-Null
  $f = @(SpFrames 0 $CamH $CamH) | Select-Object -Last 1
  SpSay "I icon | $(SpLine $f) | $($said.text)"
  Check 'I the icon is shown, and its rows did not wait for it' ($f.tops.Count -eq 1 -and $f.a -gt 200 -and $said.waited -eq 0 -and $said.worker.Count -eq 0 -and $said.longest -lt 50) "$(SpLine $f); $($said.text)"
  Pf fence delete Icon | Out-Null
}

if ($Part -match 'N') { SpNew }
if ($Part -match 'F') { SpFirst }
if ($Part -match 'H') { SpHover }
if ($Part -match 'I') { SpIcon }
if ($Part -match 'C') { SpClick }
if ($Part -match 'T') { SpTick }
if ($Part -match 'S') { SpStream }
