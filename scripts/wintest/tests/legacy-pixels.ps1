# The rows of today's plugins and scripts, pixel for pixel: every recorded view of
# assets/legacy-views (the 20 light plugins of the store and the kit's test plugins, fixed text)
# is shown by a plugin made for it, in one fence on a plain grey wallpaper, and the picture of
# the fence's rows is kept with its SHA-256 (shots/<look>-<scale>-<view>.png, pixels.tsv in the run's
# folder). A script fence with fixed lines (rows, cells, a picture) goes last, without its footer
# line (it names the time). The same steps on two builds: equal lines in pixels.tsv are equal
# pixels (scripts/wintest/pixels-diff.sh <run A> <run B>). The views with a row whose text is
# sized to the fence have several pictures on a box in every build, one level apart in a few
# pixels: pixels-diff.sh looks into their pictures (its header says why).
#   run.sh --bin target/wintest-bin-debug --var Look=fluent-light [--var Scale=150] tests/legacy-pixels.ps1
# Look: fluent-light, fluent-dark, glass-light, glass-dark, or all (one job, about 15 minutes).
# Scale: the desktop scale of the session (box.sh up with WINTEST_SCALE=150), for the fence's size.
$Views = 'C:\pf\kit\assets\legacy-views\views'
if (-not "$Look") { $Look = 'fluent-light' }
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
# The fence's picture once it has stood still: three equal grabs 300 ms apart (at most 10 s).
# cut: pixels left off at the bottom (a script fence's footer line).
function Still([string]$fid, [string]$name, [int]$cut = 0) {
  # The rows' area: the window without its title row (36 DIPs) and its frame, which stands over
  # the desktop (one pixel of its top edge differed by one level between two runs of one build).
  $r = (FenceGet $fid).windowRect; $top = [int](36 * $K)
  $last = ''; $same = 0; $b = $null
  for ($i = 0; $i -lt 33 -and $same -lt 2; $i++) {
    Start-Sleep -Milliseconds 300
    if ($b) { $b.Dispose() }
    $b = [Px]::Grab($r.x + 2, $r.y + $top, $r.w - 4, $r.h - $top - 2 - $cut)
    $h = [PxHash]::Of($b)
    if ($h -eq $last) { $same++ } else { $same = 0; $last = $h }
  }
  $b.Save("$PfShots\$name.png"); $b.Dispose()
  Add-Content "$PfRun\pixels.tsv" ($name, $last, ($same -ge 2) -join [char]9) -Encoding UTF8
  return ($same -ge 2)
}

Case 'setup'
CloseWindows
GreyWallpaper
$AnimWas = [Anim]::Get(); [Anim]::Set($false)
Add-Type -AssemblyName System.Drawing
# A plugin for each view: its main.js shows the view as recorded.
$all = @(Get-ChildItem "$Views\*.json" | Sort-Object Name | ForEach-Object { [pscustomobject]@{ name = $_.BaseName; json = (Get-Content $_.FullName -Raw -Encoding UTF8).Trim() } })
$utf8 = New-Object Text.UTF8Encoding($false)
$q = [char]34
foreach ($v in $all) {
  $id = "lv-$($v.name)"; $from = "$PfRun\replay\$id"; New-Item -ItemType Directory -Force $from | Out-Null
  $manifest = '{ "id": "ID", "version": "1.0.0", "layer": "light", "name": { "en": "ID" }, "description": { "en": "A recorded view (legacy-pixels.ps1)." }, "author": "DayuanJiang", "minPecoFence": "0.5.0", "permissions": {} }'.Replace('ID', $id)
  [IO.File]::WriteAllText("$from\plugin.json", $manifest, $utf8)
  [IO.File]::WriteAllText("$from\main.js", ('// A recorded view of assets/legacy-views, shown as it is.' + [char]10 + 'pf.on("start", () => pf.show(' + $v.json + '));' + [char]10), $utf8)
  PfPlacePlugin $from $id
  if ($v.json -match '"image":"pic\.png"') {
    # The picture of the data folder: red left, blue right.
    $data = "$script:Config\plugins-data\$id"; New-Item -ItemType Directory -Force $data | Out-Null
    $bmp = New-Object Drawing.Bitmap 200, 80; $g = [Drawing.Graphics]::FromImage($bmp)
    $g.FillRectangle([Drawing.Brushes]::Red, 0, 0, 100, 80); $g.FillRectangle([Drawing.Brushes]::Blue, 100, 0, 100, 80); $g.Dispose()
    $bmp.Save("$data\pic.png"); $bmp.Dispose()
  }
}
PfStart -Lang en -LogLevel 'pecofence=info'
Pf settings set tools.enabled true | Out-Null
ClearFences | Out-Null
$fw = [int](420 * $K); $fh = [int](560 * $K)
Check 'the recorded views are there' ($all.Count -ge 60) "$($all.Count) views; $(Pf --version)"

$looks = if ($Look -eq 'all') { @('fluent-light', 'fluent-dark', 'glass-light', 'glass-dark') } else { @($Look) }
foreach ($lk in $looks) {
  Case "the recorded views, $lk at $Scale %"
  $p = $lk -split '-'
  Pf settings set themeStyle $(if ($p[0] -eq 'glass') { 'liquidGlass' } else { 'fluent' }) | Out-Null
  Pf settings set theme $p[1] | Out-Null
  ClearFences | Out-Null; Start-Sleep -Seconds 2
  $fid = PfPluginFence 'Legacy' "60,20,$fw,$fh" "lv-$($all[0].name)"
  ParkMouse; Start-Sleep -Seconds 3
  $bad = @()
  foreach ($v in $all) {
    $pos = StepPos
    Pf fence set $fid scriptPath "plugin:lv-$($v.name)" | Out-Null
    # Its main.js has started (the log says so), and a second for its view.
    for ($i = 0; $i -lt 40; $i++) {
      Start-Sleep -Milliseconds 150
      $fs = [IO.File]::Open((PfLogPath), 'Open', 'Read', 'ReadWrite'); $fs.Position = $pos
      $sr = New-Object IO.StreamReader($fs, [Text.Encoding]::UTF8); $buf = $sr.ReadToEnd(); $sr.Close()
      if ($buf -match 'starts its main\.js') { break }
    }
    Start-Sleep -Milliseconds 900
    if (-not (Still $fid "$lk-$Scale-$($v.name)")) { $bad += $v.name }
  }
  Check "$lk at $Scale %: every view stood still for its picture" ($bad.Count -eq 0) "$($all.Count) views; moving: $($bad -join ', ')"

  Case "a script fence with fixed lines, $lk at $Scale %"
  $bmp = New-Object Drawing.Bitmap 200, 80; $g = [Drawing.Graphics]::FromImage($bmp)
  $g.FillRectangle([Drawing.Brushes]::Red, 0, 0, 100, 80); $g.FillRectangle([Drawing.Brushes]::Blue, 100, 0, 100, 80); $g.Dispose()
  $bmp.Save("$PfRun\pic.png"); $bmp.Dispose()
  $ps = "$PfRun\legacy-rows.ps1"
  Set-Content $ps -Encoding UTF8 -Value @(
    'Write-Output ":: rows | action=a :: cells | action=a checked=true :: draw | action=a"',
    'Write-Output "event: - | color=gray"', 'Write-Output "normal text"',
    'Write-Output "#1e90ff with an emoji | color=#1e90ff icon=☀️"', 'Write-Output "click me | action=a tooltip=tip"',
    'Write-Output "---"', 'Write-Output "[ ] a to-do | action=a"', 'Write-Output "[x] a done to-do | action=a"',
    ('Write-Output ":: Button | action=b :: ' + [char]0xE768 + ' | action=p :: On | action=o checked=true :: Check | checkbox=true action=c"'),
    'Write-Output ":: Vol :: | slider=0.4 action=s :: 40% | width=40 align=right"',
    'Write-Output ":: A long text that fills the room and ends with an ellipsis | fill=true action=w :: Top | action=t :: Under | under=true action=u"',
    ('Write-Output ":: | image=""' + "$PfRun\pic.png" + '"" height=40 width=80 action=i :: a cell :: Hang | action=h"'),
    ('Write-Output " | image=""' + "$PfRun\pic.png" + '"" height=60"'),
    'Write-Output "一行中文，后面跟着 English words and 12345 | color=green"')
  ClearFences | Out-Null; Start-Sleep -Seconds 1
  $f = PfJson fence create --title 'Script' --script $ps --rect "60,20,$fw,$fh"
  $sid = "$(if ($f.fence) { $f.fence.id } else { $f.id })"
  ParkMouse; Start-Sleep -Seconds 6
  $ok = Still $sid "$lk-$Scale-script-rows" ([int](40 * $K))
  Check "$lk at $Scale %: the script fence stood still for its picture" $ok "$(FenceOut $sid)".Replace([string][char]10, ' / ')
}
[Anim]::Set($AnimWas)
Check 'no errors in the log' (@(PfLogErrors).Count -eq 0) ((PfLogErrors) -join ' | ')
