# 插件的轻量层, containers (PecoFence 0.5.7): the rows a container draws are the rows the row loop
# draws. The test plugins of assets/plugin-flex show the same rows (plain, bold, large,
# small and coloured, with an emoji, with a Fluent icon, a long Chinese text that wraps, an empty
# one-line box, a filled one, a box of three lines, to-dos, a bar, pieces, a blurred text, three
# rows of cells: buttons, a slider, a cell that fills the room) under one plain row: flexrows
# as top-level rows, flexrows-boxed as the rows of one column container. In a container the gap
# is the only distance and a row's box is its content's, so the boxed plugin gives its rows the
# distances of top-level rows (its main.js says them: 6 between two rows of text, 8 where one
# of the two is a control, a to-do in a line as tall as a control). One fence shows one
# after the other on a plain grey wallpaper; the two pictures are equal pixel for pixel, wide and
# narrow, in Fluent and Liquid Glass, light and dark.
# At a scale that is not whole (--var Scale=150 on a box whose session has that scale) the
# program draws the left corners of a hairline frame (a text box, an open to-do's box) in one
# of two ways from one fence to the next, in the row loop too and in the build before the
# containers: up to 10 of 255 levels in 8 pixels a frame, with the same numbers given to
# Direct2D. There the two pictures may differ by such pixels: at most 100 of them, none by more
# than 12 levels. The same holds for the top-level rows shown a second time in the same fence:
# since the quiet plate of a command cell (one hairline frame more in the view) the first
# showing in a new fence now and then has the other of the two ways (3 of 5 runs had one such
# width and look, 61 to 83 pixels of at most 11 levels at the left corners of the boxes; none in
# 8 runs of the build before). The screen is tall enough for a fence of 700 DIPs (WINTEST_SIZE=1600x1200 at
# 150 %).
#   run.sh --bin target/wintest-bin-debug [--var Scale=150] tests/plugin-flex-rows.ps1
$Assets = 'C:\pf\kit\assets\plugin-flex'
if (-not "$Scale") { $Scale = '100' }
$K = [double]$Scale / 100.0
$script:Config = "$PfApp\config"
Add-Type -ReferencedAssemblies System.Drawing @'
using System; using System.Drawing; using System.Drawing.Imaging; using System.Runtime.InteropServices; using System.Security.Cryptography;
public static class PxHash {
  public static string Of(Bitmap b) {
    var d = b.LockBits(new Rectangle(0, 0, b.Width, b.Height), ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
    var a = new byte[b.Width * b.Height * 4]; Marshal.Copy(d.Scan0, a, 0, a.Length); b.UnlockBits(d);
    using (var s = SHA256.Create()) return BitConverter.ToString(s.ComputeHash(a)).Replace("-", "").ToLower();
  }
  static byte[] Bytes(string path) {
    using (var b = new Bitmap(path)) {
      var d = b.LockBits(new Rectangle(0, 0, b.Width, b.Height), ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
      var a = new byte[b.Width * b.Height * 4]; Marshal.Copy(d.Scan0, a, 0, a.Length); b.UnlockBits(d);
      return a;
    }
  }
  // "pixels that differ, largest difference of a channel" of two pictures of one size ("-1 255" otherwise).
  public static string Diff(string pa, string pb) {
    byte[] x = Bytes(pa), y = Bytes(pb);
    if (x.Length != y.Length) return "-1 255";
    int n = 0, max = 0;
    for (int i = 0; i < x.Length; i += 4) {
      int d = Math.Max(Math.Abs(x[i] - y[i]), Math.Max(Math.Abs(x[i + 1] - y[i + 1]), Math.Abs(x[i + 2] - y[i + 2])));
      if (d > 0) { n++; if (d > max) max = d; }
    }
    return n + " " + max;
  }
}
'@
# The fence's picture once it has stood still (three equal grabs 300 ms apart): its hash.
function Still([string]$fid, [string]$name) {
  # The rows' area: the window without its title row (36 DIPs) and its frame, which stands over
  # the desktop (one pixel of its top edge differed by one level between two runs of one build).
  $r = (FenceGet $fid).windowRect; $top = [int](36 * $K)
  $last = ''; $same = 0; $b = $null
  for ($i = 0; $i -lt 33 -and $same -lt 2; $i++) {
    Start-Sleep -Milliseconds 300
    if ($b) { $b.Dispose() }
    $b = [Px]::Grab($r.x + 2, $r.y + $top, $r.w - 4, $r.h - $top - 2)
    $h = [PxHash]::Of($b)
    if ($h -eq $last) { $same++ } else { $same = 0; $last = $h }
  }
  $b.Save("$PfShots\$name.png"); $b.Dispose()
  Add-Content "$PfRun\pixels.tsv" ($name, $last, ($same -ge 2) -join [char]9) -Encoding UTF8
  return $last
}
# Plugin id shown in fence fid: its picture's hash once its main.js has started.
function Shown([string]$fid, [string]$id, [string]$name) {
  $pos = StepPos
  Pf fence set $fid scriptPath "plugin:$id" | Out-Null
  for ($i = 0; $i -lt 40; $i++) {
    Start-Sleep -Milliseconds 150
    $fs = [IO.File]::Open((PfLogPath), 'Open', 'Read', 'ReadWrite'); $fs.Position = $pos
    $sr = New-Object IO.StreamReader($fs, [Text.Encoding]::UTF8); $buf = $sr.ReadToEnd(); $sr.Close()
    if ($buf -match 'starts its main\.js') { break }
  }
  Start-Sleep -Milliseconds 900
  return (Still $fid $name)
}

Case 'setup'
CloseWindows
GreyWallpaper
$AnimWas = [Anim]::Get(); [Anim]::Set($false)
PfPlacePlugin "$Assets\flexrows" 'flexrows'; PfPlacePlugin "$Assets\flexrows-boxed" 'flexrows-boxed'
PfStart -Lang en -LogLevel 'pecofence=info'
Pf settings set tools.enabled true | Out-Null
Log "the program reports $(Pf --version); the test plugins declare 0.5.7 (a build before the release's version commit counts as 0.5.7 for a plugin)"

foreach ($lk in 'fluent-light', 'fluent-dark', 'glass-light', 'glass-dark') {
  Case "rows at top level and in a column container, $lk at $Scale %"
  $p = $lk -split '-'
  Pf settings set themeStyle $(if ($p[0] -eq 'glass') { 'liquidGlass' } else { 'fluent' }) | Out-Null
  Pf settings set theme $p[1] | Out-Null
  ClearFences | Out-Null; Start-Sleep -Seconds 2
  # Wide, and narrow enough for the long text to wrap; in both the rows fit the fence (a fence
  # that scrolls shows its thumb, whose place follows the wheel's stops, not the rows).
  foreach ($w in 420, 320) {
    $fid = PfPluginFence 'Rows' "60,20,$([int]($w * $K)),$([int](700 * $K))" 'flexrows-boxed'
    ParkMouse; Start-Sleep -Seconds 3
    $tall = (FenceGet $fid).windowRect.h
    Check "$lk, $w wide: the fence is as tall as asked (the screen has room for it)" ($tall -ge [int](700 * $K) - 2) "$tall of $([int](700 * $K)) pixels"
    $top = Shown $fid 'flexrows' "$lk-$Scale-$w-top"
    $boxed = Shown $fid 'flexrows-boxed' "$lk-$Scale-$w-boxed"
    $again = Shown $fid 'flexrows' "$lk-$Scale-$w-top-again"
    $same = ($top -eq $boxed); $twice = ($top -eq $again); $how = 'pixel for pixel'
    $d = [PxHash]::Diff("$PfShots\$lk-$Scale-$w-top.png", "$PfShots\$lk-$Scale-$w-boxed.png") -split ' '
    $note = "; $($d[0]) pixels differ, by at most $($d[1]) of 255 levels"
    if ($Scale -ne '100') {
      $how = 'but for faint corner pixels of hairline frames'
      $same = ([int]$d[0] -ge 0 -and [int]$d[0] -le 100 -and [int]$d[1] -le 12)
      $a = [PxHash]::Diff("$PfShots\$lk-$Scale-$w-top.png", "$PfShots\$lk-$Scale-$w-top-again.png") -split ' '
      $twice = ([int]$a[0] -ge 0 -and [int]$a[0] -le 100 -and [int]$a[1] -le 12)
      $note += "; shown again: $($a[0]) pixels, at most $($a[1]) levels"
    }
    Check "$lk, $w wide: the rows in a column container, at the distances of top-level rows, are the top-level rows, $how" ($same -and $twice -and $top) "top $($top.Substring(0, 12)) boxed $($boxed.Substring(0, 12)) top again $($again.Substring(0, 12))$note; out: $("$(FenceOut $fid)".Substring(0, 40))"
    Pf fence delete $fid | Out-Null; Start-Sleep -Seconds 1
  }
}
[Anim]::Set($AnimWas)
Check 'no errors in the log' (@(PfLogErrors).Count -eq 0) ((PfLogErrors) -join ' | ')
