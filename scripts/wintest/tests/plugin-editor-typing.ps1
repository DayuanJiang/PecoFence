# 插件的轻量层, a box typed in on the fence itself (the setting tools.ownEditor): every letter
# shows at once. 240 letters are typed into the box, each timed from its key to the first picture
# of the box's rectangle that differs from the one before the key; none may take more than 50 ms
# (the rectangle is grabbed every 30 ms or so on a test box, and the letter is in the first grab
# after the key).
# What makes the count mean something: the test plugin shows its view again at every `input`
# and by its own timer every second, and PecoFence lets a plugin's view through at most ten times
# a second, so for about one key in ten the plugin's view comes 20 to 110 ms after the key. The
# fence draws the letter at the key and does not wait for the plugin: those keys must be as
# quick as the others (the last check counts them, from the log).
# The box is the plugin's first row and stays where it is. (In the kit's ime plugin the row over
# the box grows with every key and the box moves down: a rectangle taken once at the start shows
# that row after a few keys, and a run on 2026-12-18 timed the plugin's view in place of the
# letter, 124 ms for 2 keys of 40.)
#   --var Own=1   the box typed in on the fence (the default)
#   --var Own=0   today's popup, for a comparison: it opens over the same rectangle
#   --var Keys=240
# 100 % only (the rectangle is taken in pixels). With the kit's test plugin
# assets/plugin-editor-typing/typing.
#   run.sh --bin target/wintest-bin tests/plugin-editor-typing.ps1
$Assets = 'C:\pf\kit\assets\plugin-editor-typing'
$script:BoxFence = 'Typing'
. C:\pf\kit\editbox.ps1
if (-not "$Own") { $Own = '1' }
if (-not "$Keys") { $Keys = '240' }
Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @'
using System;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
public static class Typ {
  public static int X, Y, W, H;
  static int[] Grab() {
    using (var b = new Bitmap(W, H, PixelFormat.Format32bppRgb)) {
      using (var g = Graphics.FromImage(b)) g.CopyFromScreen(X, Y, 0, 0, new Size(W, H));
      var d = b.LockBits(new Rectangle(0, 0, W, H), ImageLockMode.ReadOnly, PixelFormat.Format32bppRgb);
      var a = new int[W * H]; Marshal.Copy(d.Scan0, a, 0, a.Length); b.UnlockBits(d); return a;
    }
  }
  // Pixels that differ by more than 6 levels in a channel.
  static int Differ(int[] a, int[] b) {
    int n = 0;
    for (int i = 0; i < a.Length; i++) {
      int p = a[i], q = b[i];
      if (p == q) continue;
      if (Math.Abs((p & 255) - (q & 255)) > 6 || Math.Abs(((p >> 8) & 255) - ((q >> 8) & 255)) > 6 || Math.Abs(((p >> 16) & 255) - ((q >> 16) & 255)) > 6) n++;
    }
    return n;
  }
  // Grabs the rectangle, runs act, and grabs for ms: { the ms of the first grab in which at
  // least min pixels differ from the grab before act (-1: none), the ms a grab took }.
  public static int[] Watch(int ms, Action act, int min) {
    var before = Grab(); int first = -1, n = 0;
    var sw = Stopwatch.StartNew();
    act();
    while (sw.ElapsedMilliseconds < ms) {
      var cur = Grab(); n++;
      if (first < 0 && Differ(cur, before) >= min) first = (int)sw.ElapsedMilliseconds;
    }
    return new[] { first, ms / Math.Max(1, n) };
  }
}
'@
function Got() { return "$(@((FenceOut $script:F) -split [char]10 | Where-Object { $_ -like 'got:*' })[0])".TrimEnd() }
function Pct($list, $p) { $s = @($list | Sort-Object); if ($s.Count -eq 0) { return -1 }; return $s[[math]::Min($s.Count - 1, [int][math]::Floor($s.Count * $p))] }
function LogEnd() { $p = PfLogPath; if (-not (Test-Path $p)) { return 0 }; $fs = [IO.File]::Open($p, 'Open', 'Read', 'ReadWrite'); $n = $fs.Length; $fs.Close(); return $n }

Case 'setup'
CloseWindows
PfPlacePlugin "$Assets\typing" 'typing'
PfStart -Lang en -Script (DumpScript 400 30 3000) -LogLevel 'pecofence=debug,pecofence::script_frame=trace'
Pf settings set tools.enabled true | Out-Null
Pf settings set theme light | Out-Null
if ($Own -ne '1') { Pf settings set tools.ownEditor false | Out-Null }
ClearFences | Out-Null
$script:F = PfPluginFence 'Typing' '60,20,420,320' 'typing'
$shown = $false; foreach ($i in 1..75) { if ((Got) -match '^got: n=\d+ ') { $shown = $true; break }; Start-Sleep -Milliseconds 200 }
Check 'the test plugin runs and its view shows' $shown (Got)
ParkMouse; Start-Sleep -Seconds 2
$w = DumpOf 'Typing' 5; $r = Hit 0
[Typ]::X = [int]($w.l + [double](DumpVal $w 'content_x') + $r.l); [Typ]::Y = [int]($w.t + [double](DumpVal $w 'content_y') + $r.t)
[Typ]::W = [int]($r.r - $r.l); [Typ]::H = [int]($r.b - $r.t)
$pt = Mid $r
# One opening and closing that is not counted (the first use of the box's code in the process).
[G]::MoveTo($pt[0], $pt[1]); Start-Sleep -Milliseconds 700; [G]::Click($pt[0], $pt[1]); Start-Sleep -Milliseconds 900
$popups = @([W]::Tops('PecoFence.Rename')).Count
Check 'the box opens as the setting says: typed in on the fence, or today''s popup' (($Own -eq '1' -and $popups -eq 0 -and (Box) -like '0 *') -or ($Own -ne '1' -and $popups -eq 1)) "own=$Own; popups $popups; in front $([Bx]::FgClass()); box '$(Box)'; watched $([Typ]::X),$([Typ]::Y) $([Typ]::W)x$([Typ]::H)"
[G]::Press(0x1B); Start-Sleep -Milliseconds 700

Case 'a letter after its key'
[G]::MoveTo($pt[0], $pt[1]); Start-Sleep -Milliseconds 700; [G]::Click($pt[0], $pt[1]); Start-Sleep -Milliseconds 1200
$from = LogEnd
$first = @(); $per = @(); $late = @()
foreach ($n in 1..([int]$Keys)) {
  $vk = [uint16][int][char]('ABCDEFGHIJ'[($n - 1) % 10])
  $t = [Typ]::Watch(200, [Action]{ [G]::Press($vk) }, 2)
  $first += $t[0]; $per += $t[1]
  if ($t[0] -lt 0 -or $t[0] -gt 50) { $late += "key $n $($t[0]) ms" }
  Start-Sleep -Milliseconds 80
  # The box is emptied every forty keys: the text stays inside it.
  if ($n % 40 -eq 0) { Chord 0x11 0x41; [G]::Press(0x08); Start-Sleep -Milliseconds 500 }
}
Log "every key (ms): $($first -join ' ')"
$got = Got
Check "of $($first.Count) letters none shows more than 50 ms after its key" ($first.Count -eq [int]$Keys -and $late.Count -eq 0) "late: $($late.Count) ($(($late | Select-Object -First 12) -join '; ')); median $(Pct $first 0.5) ms, 95th $(Pct $first 0.95), most $(($first | Measure-Object -Maximum).Maximum); a grab takes $(Pct $per 0.5) ms"
$heard = if ($got -match ' inputs=(\d+) ') { [int]$Matches[1] } else { -1 }
Check 'the plugin heard every key' ($heard -ge [int]$Keys) $got
# From the log: the keys whose next drawing of the fence (the plugin's view) came more than
# 16 ms after the drawing with the letter.
$p = PfLogPath; $fs = [IO.File]::Open($p, 'Open', 'Read', 'ReadWrite'); $fs.Position = $from
$sr = New-Object IO.StreamReader($fs, [Text.Encoding]::UTF8); $buf = $sr.ReadToEnd(); $sr.Close()
$typed = 0; $alone = 0; $wait = $null; $gaps = @()
foreach ($l in @($buf -split "`r?`n")) {
  if ($l -notmatch '^(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d+)Z') { continue }
  $stamp = $Matches[1]
  $isKey = $l -match 'typed in its text box'; $isFrame = $l -match 'script frame'
  if (-not ($isKey -or $isFrame)) { continue }
  $at = [DateTime]::Parse($stamp + 'Z', [Globalization.CultureInfo]::InvariantCulture, [Globalization.DateTimeStyles]::AdjustToUniversal).Ticks / 10000.0
  if ($isKey) { $typed++; $wait = $at }
  elseif ($wait) { $gap = $at - $wait; $wait = $null; if ($gap -gt 16) { $alone++; $gaps += [int]$gap } }
}
$detail = "$alone of $typed keys in the log; the plugin's view came after (ms): $(($gaps | Select-Object -First 30) -join ' ')"
if ($Own -eq '1') { Check 'the run had keys whose letter was on the screen before the plugin''s view came (five or more)' ($alone -ge 5) $detail }
else { Check 'today''s popup: the keys whose plugin view came later, for the record' $true $detail }
[G]::Press(0x1B); Start-Sleep -Milliseconds 500
PfQuit
