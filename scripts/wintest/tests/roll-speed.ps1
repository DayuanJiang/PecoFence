# 展开动画快慢 (settings set rollUp.rollSpeed fast|normal|slow; feedback #280): how long a fence takes to open
# and to roll up. Timed in the app's own log, from its line "roll starts" to the last "height step".
#   T  each speed x each way: the pointer on the title (悬停), a click on the title (rollUp.clickToExpand), a
#      click on the arrow, the command line; a fence with tabs and one with 向上展开. Open 167 / 333 / 667 ms,
#      rolled up 83 / 167 / 333 ms. The wait before a hover opens it (悬停等待时间) is the same at every speed.
#   N  the fence below is pushed away and comes back in step with the fence above it, at fast and at slow
#      (both windows' places read every 3 ms), and a roll turned round half way ends rolled up, by the
#      command line and by the pointer that leaves a fence while it still opens.
#   O  Windows' animation effects off: open and rolled up at once at every speed, without a step.
#   R  frames of the opening and the closing at each speed (rolls-<speed>-<open|close>.png), for a picture.
#   --var Part=...    default TNO
#   --var Scale=150   at 150 %, run by tests/free-placement.sh --part TNO --steps roll-speed.ps1
if (-not $Part) { $Part = 'TNO' }
trap { PfTrap $_; continue }
Add-Type @'
using System; using System.Collections.Generic; using System.Runtime.InteropServices;
public static class Rs {
  [StructLayout(LayoutKind.Sequential)] struct R { public int L, T, R_, B; }
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out R r);
  public static List<int[]> Seen = new List<int[]>();
  static System.Threading.Thread t;
  // Reads both windows' places for ms on a thread of its own: ms, a's bottom, b's top.
  public static void Watch(IntPtr a, IntPtr b, int ms) {
    Seen.Clear();
    t = new System.Threading.Thread(() => {
      var w = System.Diagnostics.Stopwatch.StartNew();
      while (w.ElapsedMilliseconds < ms) {
        R x, y; GetWindowRect(a, out x); GetWindowRect(b, out y);
        Seen.Add(new[] { (int)w.ElapsedMilliseconds, x.B, y.T }); System.Threading.Thread.Sleep(3);
      }
    }); t.Start();
  }
  public static void Join() { t.Join(); }
}
'@
if (-not $Scale) { $Scale = 100 }
$Q = [int]$Scale / 100
function S($v) { return [int]($v * $Q) }
if ($Scale -ne 100) {
  Case "the desktop at $Scale %"
  Set-Content C:\pf\resize-want.txt "$(S 1600)x$(S 900)@$Scale" -Encoding ASCII
  for ($k = 0; $k -lt 150 -and (Test-Path C:\pf\resize-want.txt); $k++) { Start-Sleep -Seconds 1 }
  Start-Sleep -Seconds 6
}

Case 'setup'
CloseWindows
$AnimWas = [Anim]::Get(); [Anim]::Set($true)
GreyWallpaper
function Mine() { return @(Get-ChildItem -LiteralPath $PfDesk -ErrorAction SilentlyContinue | Where-Object { $_.Name -match '^rs ' }) }
Mine | Remove-Item -Force -ErrorAction SilentlyContinue
$files = '季度总结', '预算表', '会议纪要', '合同扫描件', '读书笔记', '旅行照片'
foreach ($f in $files) { Set-Content -LiteralPath (Join-Path $PfDesk "rs $f.txt") 'roll speed' -Encoding UTF8 }
PfStart -Lang 'zh-CN'
Pf settings set featureTips false | Out-Null
Start-Sleep -Seconds 2
ClearFences | Out-Null
$wa = [Windows.Forms.Screen]::PrimaryScreen.WorkingArea
$W = S 360; $H = S 360
function Make($t, $x, $y) {
  Pf fence create --title $t --rect "$x,$y,$W,$H" | Out-Null
  Pf fence set $t autoHeight false | Out-Null
}
Make '工作' (S 60) (S 60)
Pf item move @($files | ForEach-Object { Join-Path $PfDesk "rs $_.txt" }) --to 工作 | Out-Null
Pf fence roll 工作 | Out-Null; Start-Sleep -Milliseconds 700
Pf fence create --title 下面 --rect "$(S 60),$(S 104),$W,$(S 200)" | Out-Null
Pf fence set 下面 autoHeight false | Out-Null
Make '合集' (S 520) (S 60); Make '第二页' (S 960) (S 60)
Pf fence merge 第二页 --into 合集 | Out-Null; Start-Sleep -Milliseconds 700
Pf fence roll 合集 | Out-Null; Start-Sleep -Milliseconds 700
Make '底部' (S 960) ($wa.Bottom - $H)
Pf fence set 底部 expandUpward true | Out-Null
Pf fence roll 底部 | Out-Null; Start-Sleep -Milliseconds 900
FenceIds
function Hwnd($t) { return [G]::FindWindowW('PecoFence.Fence', $t) }
function RowOf($t) { $r = (FenceGet $t).windowRect; return $r }
function Away() { [G]::MoveTo($wa.Left + (S 1450), $wa.Top + (S 400)); Start-Sleep -Milliseconds 400 }
$Fid = @{}; foreach ($t in '工作', '合集', '底部') { $Fid[$t] = "$((FenceGet $t).id)" }
# The roll logged after $pos: when it started, how long its steps took, how many there were.
function RollOf([long]$pos, $t) {
  $fs = [IO.File]::Open((PfLogPath), 'Open', 'Read', 'ReadWrite')
  try { $fs.Position = $pos; $text = (New-Object IO.StreamReader($fs, [Text.Encoding]::UTF8)).ReadToEnd() } finally { $fs.Close() }
  $m = [regex]::Match($text, '(?m)^(\S+Z)\s[^\r\n]*roll starts[^\r\n]*fence=' + $Fid[$t])
  if (-not $m.Success) { return [pscustomobject]@{ ms = -1; n = 0; at = $null } }
  $at = [DateTime]::Parse($m.Groups[1].Value, [Globalization.CultureInfo]::InvariantCulture, [Globalization.DateTimeStyles]::AdjustToUniversal)
  $s = @(StepsSince $pos $Fid[$t])
  $ms = if ($s.Count) { [int]($s[-1].utc - $at).TotalMilliseconds } else { 0 }
  return [pscustomobject]@{ ms = $ms; n = $s.Count; at = $at }
}
$want = @{ fast = @(167, 83); normal = @(333, 167); slow = @(667, 333) }
# The last step comes a few frames before the time is over (the curve ends slowly, its last pixel is
# reached early) or up to three frames of a slow box after it.
function Fits($ms, $w) { return ($ms -ge $w * 0.8 -and $ms -le $w + 70) }
Away
$row = RowOf '工作'
$tx = $row.x + (S 200); $ty = $row.y + (S 18)

if ($Part -match 'T') {
  $waits = @{}
  foreach ($sp in 'normal', 'fast', 'slow') {
    Case "T $sp"
    Pf settings set rollUp.rollSpeed $sp | Out-Null
    $o = $want[$sp][0]; $c = $want[$sp][1]; $said = @(); $good = $true
    $p = StepPos; [G]::MoveTo($tx - 3, $ty); Start-Sleep -Milliseconds 60; [G]::MoveTo($tx, $ty); $came = [DateTime]::UtcNow
    Start-Sleep -Milliseconds 1700
    $r = RollOf $p '工作'; $waits[$sp] = if ($r.at) { [int]($r.at - $came).TotalMilliseconds } else { -1 }
    $p = StepPos; [G]::MoveTo($wa.Left + (S 1450), $wa.Top + (S 400)); Start-Sleep -Milliseconds 1500
    $shut = RollOf $p '工作'
    Check "$($sp): under the pointer it opens in $o ms and rolls up in $c ms" ((Fits $r.ms $o) -and (Fits $shut.ms $c)) "open $($r.ms) ms in $($r.n) steps, rolled up $($shut.ms) ms in $($shut.n) steps"
    foreach ($t in '工作', '合集', '底部') {
      $p = StepPos; Pf fence unroll $t | Out-Null; Start-Sleep -Milliseconds 1100; $r = RollOf $p $t
      $p = StepPos; Pf fence roll $t | Out-Null; Start-Sleep -Milliseconds 700; $shut = RollOf $p $t
      $said += "$t $($r.ms) and $($shut.ms) ms"; $good = $good -and (Fits $r.ms $o) -and (Fits $shut.ms $c)
    }
    Check "$($sp): so from the command line, with tabs and upward" $good ($said -join '; ')
    # The arrow, then the title with 单击标题时.
    $a = RowOf '工作'; $ax = $a.x + $a.w - (S 18)
    $p = StepPos; [G]::Click($ax, $ty); Start-Sleep -Milliseconds 1200; $r = RollOf $p '工作'
    $p = StepPos; [G]::Click($ax, $ty); Start-Sleep -Milliseconds 900; $shut = RollOf $p '工作'
    Away
    Pf settings set rollUp.clickToExpand true | Out-Null; Start-Sleep -Milliseconds 300
    $p = StepPos; [G]::Click($tx, $ty); Start-Sleep -Milliseconds 1700; $r2 = RollOf $p '工作'
    $p = StepPos; [G]::Click($tx, $ty); Start-Sleep -Milliseconds 1500; $shut2 = RollOf $p '工作'
    Pf settings set rollUp.clickToExpand false | Out-Null; Away; Start-Sleep -Milliseconds 700
    Check "$($sp): so by the arrow and by a click on the title" ((Fits $r.ms $o) -and (Fits $shut.ms $c) -and (Fits $r2.ms $o) -and (Fits $shut2.ms $c)) "arrow $($r.ms) and $($shut.ms) ms, title $($r2.ms) and $($shut2.ms) ms"
  }
  $v = @($waits.Values | Sort-Object)
  Check 'the wait before a hover opens the fence is the same at each speed' ($v[0] -gt 250 -and $v[-1] - $v[0] -le 120) "fast $($waits.fast) ms, normal $($waits.normal) ms, slow $($waits.slow) ms"
}

if ($Part -match 'N') {
  foreach ($sp in 'fast', 'slow') {
    Case "N the fence below, $sp"
    Pf settings set rollUp.rollSpeed $sp | Out-Null
    $a = Hwnd '工作'; $b = Hwnd '下面'
    $y0 = (RowOf '下面').y; $gap = $y0 - ($row.y + $row.h)
    foreach ($do in 'unroll', 'roll') {
      [Rs]::Watch($a, $b, 1500); Pf fence $do 工作 | Out-Null; [Rs]::Join()
      $s = @([Rs]::Seen); $lo = ($s | ForEach-Object { $_[1] } | Measure-Object -Minimum -Maximum)
      $mid = @($s | Where-Object { $_[1] -gt $lo.Minimum + 3 -and $_[1] -lt $lo.Maximum - 3 })
      # The two windows move one after the other, on a box without a graphics card up to 20 ms apart (0.5.6 and
      # before too): the fence below stands a gap under a place the edge had in the last 50 ms, never off its way.
      $off = @(for ($i = 0; $i -lt $s.Count; $i++) {
        if ($mid -notcontains $s[$i]) { continue }
        $e = $s | Where-Object { $_[0] -le $s[$i][0] -and $_[0] -ge $s[$i][0] - 50 } | ForEach-Object { $_[1] } | Measure-Object -Minimum -Maximum
        $at = $s[$i][2] - $gap
        if ($at -lt $e.Minimum - 2 -or $at -gt $e.Maximum + 2) { , $s[$i] }
      })
      if ($off.Count) { Log "$sp $($do), ms edge below: $(($s | Where-Object { $_[1] -ne $s[-1][1] -or $_[2] -ne $s[-1][2] } | ForEach-Object { $_ -join ' ' }) -join '; ')" }
      Check "$($do): the fence below keeps its $gap px on the way" ($mid.Count -ge 2 -and $off.Count -eq 0) "$($mid.Count) readings on the way, $($off.Count) out of step; the edge went from $($s[0][1]) to $($s[-1][1])"
    }
    Check 'and it is back where it stood' ((RowOf '下面').y -eq $y0) "$((RowOf '下面').y), was $y0"
  }
  Case 'N turned round half way'
  $p = StepPos; Pf fence unroll 工作 | Out-Null; Start-Sleep -Milliseconds 120; Pf fence roll 工作 | Out-Null; Start-Sleep -Milliseconds 1200
  $e = FenceGet '工作'
  Check 'opened and rolled up again before it was open, it ends rolled up' ($e.rolledUp -and $e.windowRect.h -eq $row.h) "rolledUp=$($e.rolledUp) h=$($e.windowRect.h), its row is $($row.h)"
  Case 'N left while it still opens, slow'
  $p = StepPos; [G]::MoveTo($tx - 3, $ty); Start-Sleep -Milliseconds 60; [G]::MoveTo($tx, $ty)
  for ($k = 0; $k -lt 100 -and @(StepsSince $p $Fid['工作']).Count -lt 2; $k++) { Start-Sleep -Milliseconds 20 }
  $half = (RowOf '工作').h; Away; Start-Sleep -Milliseconds 2200
  $e = (RowOf '工作').h
  Check 'the pointer leaves while the fence still opens: it rolls up again' ($half -gt $row.h -and $half -lt $H -and $e -eq $row.h) "$half px when the pointer left, $e px 2.6 s later, its row is $($row.h)"
}

if ($Part -match 'O') {
  Case 'O Windows'' animation effects off'
  [Anim]::Set($false); Start-Sleep -Milliseconds 1200
  foreach ($sp in 'slow', 'fast') {
    Pf settings set rollUp.rollSpeed $sp | Out-Null
    $p = StepPos
    Pf fence unroll 工作 | Out-Null; $h1 = (RowOf '工作').h
    Pf fence roll 工作 | Out-Null; $h2 = (RowOf '工作').h
    Check "$($sp): open and rolled up at once" ($h1 -eq $H -and $h2 -eq $row.h) "$h1 px as soon as the command line answers, $h2 px rolled up"
  }
  [Anim]::Set($true); Start-Sleep -Milliseconds 800
}

if ($Part -match 'R') {
  Case 'R frames'
  foreach ($sp in 'fast', 'normal', 'slow') {
    Pf settings set rollUp.rollSpeed $sp | Out-Null; Start-Sleep -Milliseconds 300
    foreach ($do in 'unroll', 'roll') {
      Start-Process -WindowStyle Hidden "$PfApp\pecofence-cli.exe" -ArgumentList '--instance', $PfInst, 'fence', $do, '工作'
      [Px]::Burst($row.x - 8, $row.y - 8, $W + 16, (S 640), 1200, 0)
      [Px]::Strip("$PfShots\rolls-$sp-$do.png", 2); Log "$sp $($do): $([Px]::Frames.Count) frames in 1200 ms"
      Start-Sleep -Milliseconds 500
    }
  }
}

Case 'end'
Pf settings set rollUp.rollSpeed normal | Out-Null
[Anim]::Set($AnimWas)
PfQuit
Mine | Remove-Item -Force -ErrorAction SilentlyContinue
