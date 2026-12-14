# 插件的轻量层, containers (PecoFence 0.5.8): the rows a container draws are the rows the row loop
# draws. The test plugins of assets/plugin-flex show the same eleven rows (plain, bold, large,
# small and coloured, with an emoji, with a Fluent icon, a long Chinese text that wraps, an empty
# one-line box, a filled one, a box of three lines, a clickable row) under one plain row: flexrows
# as top-level rows, flexrows-boxed as the rows of one column container. One fence shows one
# after the other on a plain grey wallpaper; the two pictures are equal pixel for pixel, wide and
# narrow, in Fluent and Liquid Glass, light and dark.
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
Check 'the program is 0.5.8 or later (the test plugins declare it)' ("$(Pf --version)" -match '0\.5\.[89]|0\.[6-9]\.|[1-9]\.\d+\.') "$(Pf --version)"

foreach ($lk in 'fluent-light', 'fluent-dark', 'glass-light', 'glass-dark') {
  Case "rows at top level and in a column container, $lk at $Scale %"
  $p = $lk -split '-'
  Pf settings set themeStyle $(if ($p[0] -eq 'glass') { 'liquidGlass' } else { 'fluent' }) | Out-Null
  Pf settings set theme $p[1] | Out-Null
  ClearFences | Out-Null; Start-Sleep -Seconds 2
  # Wide, and narrow enough for the long text to wrap; in both the rows fit the fence (a fence
  # that scrolls shows its thumb, whose place follows the wheel's stops, not the rows).
  foreach ($w in 420, 320) {
    $fid = PfPluginFence 'Rows' "60,20,$([int]($w * $K)),$([int](560 * $K))" 'flexrows-boxed'
    ParkMouse; Start-Sleep -Seconds 3
    $top = Shown $fid 'flexrows' "$lk-$Scale-$w-top"
    $boxed = Shown $fid 'flexrows-boxed' "$lk-$Scale-$w-boxed"
    $again = Shown $fid 'flexrows' "$lk-$Scale-$w-top-again"
    Check "$lk, $w wide: the rows in a column container are the top-level rows, pixel for pixel" ($top -eq $boxed -and $top -eq $again -and $top) "top $($top.Substring(0, 12)) boxed $($boxed.Substring(0, 12)) top again $($again.Substring(0, 12)); out: $("$(FenceOut $fid)".Substring(0, 40))"
    Pf fence delete $fid | Out-Null; Start-Sleep -Seconds 1
  }
}
[Anim]::Set($AnimWas)
Check 'no errors in the log' (@(PfLogErrors).Count -eq 0) ((PfLogErrors) -join ' | ')
