# GitHub #307: rolled fences in a column, one opened by a resting pointer; on its way to another one the pointer
# crosses the title rows of the rolled fences between. After one fence has opened on hover, the next rolled
# fence the pointer comes to opens after a short wait (50 ms). That wait counted from the pointer's arrival: at
# 400 to 600 px a second a pointer is 60 to 90 ms on a 36 px title row, so every fence on its way opened, pushed
# the one the person wanted to the bottom of the screen, and that one opened over it (246 px, for as long as the
# pointer stayed). The short wait now counts only while the pointer rests (Windows' hover rectangle).
# Three fences HpA, HpB, HpC rolled up in a column, 8 px apart; the pointer moves at a steady speed:
#   pass-<speed>  it crosses the three title rows and leaves the column: nothing opens (as before)
#   toC-<speed>   it rests on HpA's title until HpA is open, goes to HpC's title, wherever the open fence has
#                 pushed it, and rests there: HpB stays rolled, HpC opens after its wait (the short one when the
#                 pointer comes within a second of HpA's title, else 展开快慢's), no fence lies over another;
#                 then it leaves the column and all roll up
#   rest-jitter   HpA open, the pointer is put on HpB's title and trembles by a pixel, as a hand does: HpB opens
# One row a case in hover-pass.txt, the samples (every 8 ms: time, pointer, top and bottom of each fence) in
# hp-<case>.csv.
#   run.sh hover-pass.ps1 [--var Speeds=200,300,400,500,600,800] [--var Hover=normal|fast|slow] [--var Rec=toC-500]
#   tests/free-placement.sh --steps hover-pass.ps1 --var Scale=125    the same at 125 % (title rows of 45 px)
trap { PfTrap $_; continue }
. C:\pf\kit\rec.ps1
[Anim]::Set($true)
if (-not $Speeds) { $Speeds = '200,300,400,500,600,800' }
if (-not $Hover) { $Hover = 'normal' }
if (-not $Scale) { $Scale = 100 }
$HpS = [int]$Scale / 100
Add-Type @'
using System; using System.Diagnostics; using System.Runtime.InteropServices; using System.Text; using System.Threading;
public static class HpWatch {
  [StructLayout(LayoutKind.Sequential)] struct RECT { public int L, T, R, B; }
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
  [DllImport("winmm.dll")] static extern uint timeBeginPeriod(uint ms);
  [DllImport("winmm.dll")] static extern uint timeEndPeriod(uint ms);
  static void Sample(StringBuilder sb, Stopwatch sw, IntPtr[] hs, int x, int y) {
    sb.Append(sw.ElapsedMilliseconds).Append(';').Append(x).Append(';').Append(y);
    foreach (var h in hs) { RECT r; GetWindowRect(h, out r); sb.Append(';').Append(r.T).Append(';').Append(r.B); }
    sb.Append('\n');
  }
  // From (x, y0) down to (x, y1), then right to (xOut, y1), at pxPerSec; then rests holdMs.
  public static string Pass(IntPtr[] hs, int x, int y0, int y1, int xOut, double pxPerSec, int holdMs) {
    timeBeginPeriod(1); var sb = new StringBuilder(); var sw = Stopwatch.StartNew();
    double total = (y1 - y0) + (xOut - x); long end = -1;
    while (true) {
      double d = sw.ElapsedMilliseconds * pxPerSec / 1000.0;
      int px = x, py = y0;
      if (d <= y1 - y0) { py = y0 + (int)d; } else if (d <= total) { py = y1; px = x + (int)(d - (y1 - y0)); } else { py = y1; px = xOut; if (end < 0) end = sw.ElapsedMilliseconds; }
      SetCursorPos(px, py); Sample(sb, sw, hs, px, py);
      if (end >= 0 && sw.ElapsedMilliseconds - end > holdMs) break;
      Thread.Sleep(8);
    }
    timeEndPeriod(1); return sb.ToString();
  }
  // Rests at (x, y0) for restMs, then goes at pxPerSec to the middle of the title of hs[target], wherever it
  // is at the moment, and rests there holdMs.
  public static string ToTarget(IntPtr[] hs, int target, int x, int y0, int rolledH, double pxPerSec, int restMs, int holdMs) {
    timeBeginPeriod(1); var sb = new StringBuilder(); var sw = Stopwatch.StartNew();
    double py = y0; long last = 0, end = -1;
    while (true) {
      long now = sw.ElapsedMilliseconds;
      if (now > restMs && end < 0) {
        RECT r; GetWindowRect(hs[target], out r); double want = r.T + rolledH / 2.0;
        double step = (now - last) * pxPerSec / 1000.0;
        if (Math.Abs(want - py) <= step) { py = want; end = now; } else { py += want > py ? step : -step; }
      }
      last = now;
      SetCursorPos(x, (int)py); Sample(sb, sw, hs, x, (int)py);
      if (end >= 0 && now - end > holdMs) break;
      Thread.Sleep(8);
    }
    timeEndPeriod(1); return sb.ToString();
  }
  // The pointer at (x, y) for ms; with jitter it goes a pixel right and back every 16 ms.
  public static string Watch(IntPtr[] hs, int x, int y, int ms, bool jitter) {
    timeBeginPeriod(1); var sb = new StringBuilder(); var sw = Stopwatch.StartNew(); int n = 0;
    while (sw.ElapsedMilliseconds < ms) { int px = x + (jitter ? (n++ / 2) % 2 : 0); SetCursorPos(px, y); Sample(sb, sw, hs, px, y); Thread.Sleep(8); }
    timeEndPeriod(1); return sb.ToString();
  }
}
'@
$script:HpRows = @()
function HpClean() { foreach ($t in 'HpA', 'HpB', 'HpC') { try { Pf fence delete $t | Out-Null } catch { } } }
CloseWindows
if ($Scale -ne 100) {
  Case "the desktop at $Scale %"
  Set-Content C:\pf\resize-want.txt "$([int](1600 * $HpS))x$([int](900 * $HpS))@$Scale" -Encoding ASCII
  for ($k = 0; $k -lt 150 -and (Test-Path C:\pf\resize-want.txt); $k++) { Start-Sleep -Seconds 1 }
  Start-Sleep -Seconds 8
}
PfStart
Start-Sleep -Seconds 3
$null = ClearFences
Pf settings set featureTips false | Out-Null
Pf settings set rollUp.hoverSpeed $Hover | Out-Null
Case "setup: three rolled fences in a column, 8 px apart (展开快慢 $Hover, $Scale %)"
$x0 = [int](40 * $HpS); $w = [int](320 * $HpS); $heights = @{ HpA = [int](420 * $HpS); HpB = [int](320 * $HpS); HpC = [int](320 * $HpS) }
$y = [int](30 * $HpS); $hs = @()
foreach ($t in 'HpA', 'HpB', 'HpC') {
  Pf fence create --title $t --rect "$x0,$y,$w,$($heights[$t])" | Out-Null; Start-Sleep -Milliseconds 800
  Pf fence roll $t | Out-Null; Start-Sleep -Milliseconds 1200
  $h = [G]::FindWindowW('PecoFence.Fence', $t); $hs += $h
  $r = Rect $h; $y = $r.B + 8
}
$rA = Rect $hs[0]; $rB = Rect $hs[1]; $rC = Rect $hs[2]
$rolledH = $rA.B - $rA.T
Check "setup: the three fences are rolled up, one 8 px under the other, their title rows $([int][math]::Round(36 * $HpS)) px tall" ($rB.T -eq $rA.B + 8 -and $rC.T -eq $rB.B + 8 -and ($rC.B - $rC.T) -eq $rolledH -and [math]::Abs($rolledH - 36 * $HpS) -le 1) "titles at $($rA.T)..$($rA.B), $($rB.T)..$($rB.B), $($rC.T)..$($rC.B); screen $([G]::GetSystemMetrics(0))x$([G]::GetSystemMetrics(1))"
$px = [int]($x0 + $w / 2)
[IntPtr[]]$hsArr = $hs
function HpAway() {
  [G]::MoveTo([int](1300 * $HpS), [int](700 * $HpS))
  for ($k = 0; $k -lt 60; $k++) { $open = 0; foreach ($h in $hs) { $q = Rect $h; if (($q.B - $q.T) -gt $rolledH) { $open++ } }; if ($open -eq 0) { break }; Start-Sleep -Milliseconds 100 }
  Start-Sleep -Milliseconds 1800
}
function HpRows([string]$csv) { return @($csv -split [char]10 | Where-Object { $_ } | ForEach-Object { , @($_ -split ';' | ForEach-Object { [int]$_ }) }) }
# What the samples of one case say: which fence opened when, how many at once, how far one lay over another.
function HpRead([string]$name, [string]$csv, [string]$what) {
  [IO.File]::WriteAllText("$PfShots\hp-$name.csv", "t;x;y;topA;botA;topB;botB;topC;botC" + [char]10 + $csv)
  $rows = HpRows $csv
  $names = 'A', 'B', 'C'; $parts = @(); $most = 0; $mostMs = 0; $over = @{}; $prev = $null
  $first = @{}; $lastOpen = @{}; $openMs = @{}; $maxH = @{}
  foreach ($r in $rows) {
    $dt = if ($prev) { $r[0] - $prev[0] } else { 0 }; $prev = $r
    $open = @()
    for ($i = 0; $i -lt 3; $i++) {
      $hgt = $r[4 + 2 * $i] - $r[3 + 2 * $i]
      if ($hgt -gt $rolledH + 4) {
        $open += $i; if (-not $first.ContainsKey($i)) { $first[$i] = $r[0] }; $lastOpen[$i] = $r[0]
        $openMs[$i] = [int]$openMs[$i] + $dt; if ($hgt -gt [int]$maxH[$i]) { $maxH[$i] = $hgt }
      }
    }
    if ($open.Count -gt $most) { $most = $open.Count }
    if ($open.Count -ge 2) { $mostMs += $dt }
    for ($i = 0; $i -lt 3; $i++) { for ($j = $i + 1; $j -lt 3; $j++) {
      $ov = [Math]::Min($r[4 + 2 * $i], $r[4 + 2 * $j]) - [Math]::Max($r[3 + 2 * $i], $r[3 + 2 * $j])
      if ($ov -gt 0) { $k = "$($names[$i])$($names[$j])"; if (-not $over.ContainsKey($k)) { $over[$k] = @{ ms = 0; px = 0 } }; $over[$k].ms += $dt; if ($ov -gt $over[$k].px) { $over[$k].px = $ov } }
    } }
  }
  for ($i = 0; $i -lt 3; $i++) {
    if ($first.ContainsKey($i)) { $parts += "$($names[$i]) opens at $($first[$i]) ms, is open $($openMs[$i]) ms, $($maxH[$i]) px tall at most" } else { $parts += "$($names[$i]) stays rolled" }
  }
  $ovText = if ($over.Count) { @($over.Keys | Sort-Object | ForEach-Object { "$_ $($over[$_].px) px for $($over[$_].ms) ms" }) -join ', ' } else { 'none' }
  $ovLong = 0; foreach ($k in $over.Keys) { if ($over[$k].ms -gt $ovLong) { $ovLong = $over[$k].ms } }
  # When the pointer came to rest (its last place), and how long after that C opened.
  $end = $rows[-1]; $rest = $end[0]
  for ($q = $rows.Count - 1; $q -ge 0 -and $rows[$q][1] -eq $end[1] -and $rows[$q][2] -eq $end[2]; $q--) { $rest = $rows[$q][0] }
  $cAfter = if ($first.ContainsKey(2)) { $first[2] - $rest } else { -1 }
  $row = "$name ($what; 展开快慢 $Hover, $Scale %) | $($parts -join '; ') | open at once at most: $most (two or more for $mostMs ms) | one over another: $ovText | the pointer rests from $rest ms at $($end[1]),$($end[2]); C opens $cAfter ms after that"
  Log $row; $script:HpRows += $row
  return @{ opened = @($first.Keys | ForEach-Object { $names[$_] } | Sort-Object) -join ''; most = $most; overMs = $ovLong; cAfter = $cAfter; text = "$($parts -join '; '); one over another: $ovText; C opens $cAfter ms after the pointer came to rest" }
}
$log0 = (Get-Item (PfLogPath)).Length
foreach ($sp in @($Speeds -split ',' | ForEach-Object { [int]$_ } | Where-Object { $_ -in 200, 400, 800 })) {
  $name = "pass-$sp"
  Case "$($name): the pointer crosses the three rolled title rows at $sp px a second and leaves the column"
  HpAway
  [G]::MoveTo($px, $rA.T - 12); Start-Sleep -Milliseconds 600
  $csv = [HpWatch]::Pass($hsArr, $px, $rA.T - 12, $rC.B + 14, $px + [int](420 * $HpS), $sp, 2500)
  $r = HpRead $name $csv "crossing at $sp px/s, title rows $rolledH px tall"
  Check "$($name): no fence opens under a pointer that only crosses the title rows" ($r.opened -eq '') $r.text
}
foreach ($sp in @($Speeds -split ',' | ForEach-Object { [int]$_ })) {
  $name = "toC-$sp"
  Case "$($name): HpA is opened by a resting pointer, then the pointer goes to HpC's title at $sp px a second"
  HpAway
  [G]::MoveTo($px, $rA.T - 12); Start-Sleep -Milliseconds 600
  $doRec = $Rec -match "(^|,)$name(,|$)"
  if ($doRec) { RecStart "hp-$name" -X 0 -Y 0 -W ([int](760 * $HpS)) -H ([int](860 * $HpS)) -Fps 20 -InMemory; RecMark '指针停在第一个栅栏的标题上，它展开后移向第三个栅栏的标题'; Start-Sleep -Milliseconds 300 }
  $csv = [HpWatch]::ToTarget($hsArr, 2, $px, [int]($rA.T + $rolledH / 2), $rolledH, $sp, 1200, 3500)
  if ($doRec) { RecMark '指针离开这一列' }
  # The pointer leaves the column: how long each open fence takes to be rolled up again.
  $leave = HpRows ([HpWatch]::Watch($hsArr, $px + [int](600 * $HpS), [int](700 * $HpS), 2500, $false))
  if ($doRec) { RecStop }
  $r = HpRead $name $csv "A opened by resting 1.2 s on its title, then to C's title at $sp px/s"
  $closed = @(); $slowest = 0
  for ($i = 0; $i -lt 3; $i++) {
    if (($leave[0][4 + 2 * $i] - $leave[0][3 + 2 * $i]) -le $rolledH + 4) { continue }
    $doneAt = -1; foreach ($q in $leave) { if ($doneAt -lt 0 -and ($q[4 + 2 * $i] - $q[3 + 2 * $i]) -le $rolledH) { $doneAt = $q[0] } }
    $closed += "$(('A', 'B', 'C')[$i]) is rolled up after $doneAt ms"; if ($doneAt -lt 0 -or $doneAt -gt $slowest) { $slowest = if ($doneAt -lt 0) { 99999 } else { $doneAt } }
  }
  $row = "$name, the pointer leaves the column | $($closed -join '; ')"
  Log $row; $script:HpRows += $row
  Check "$($name): the fence the pointer only passed stays rolled, the one it rests on opens (before: from 400 px a second the passed one opened too)" ($r.opened -eq 'AC') "opened: $($r.opened); $($r.text)"
  # The short wait when the pointer comes within a second of leaving HpA's title (at 800 px a second it always
  # does), else the wait of 展开快慢 (400 ms).
  $limit = if ($sp -ge 800) { 300 } else { 600 }
  Check "$($name): the fence the pointer came to rest on opens within $limit ms of the rest" ($r.cAfter -ge 0 -and $r.cAfter -lt $limit) "C opens $($r.cAfter) ms after the pointer came to rest"
  Check "$($name): no fence lies over another for more than 0.1 s (before: the wanted one over the passed one, 246 px, as long as the pointer stayed)" ($r.overMs -le 100) $r.text
  Check "$($name): the open fences are rolled up within a second of the pointer leaving the column" ($closed.Count -ge 1 -and $slowest -lt 1000) ($closed -join '; ')
}
Case 'rest-jitter: HpA open, the pointer is put on HpB''s title and trembles by a pixel'
HpAway
$null = [HpWatch]::Watch($hsArr, $px, [int]($rA.T + $rolledH / 2), 1200, $false)
$bNow = Rect $hs[1]
$csv = [HpWatch]::Watch($hsArr, $px, [int]($bNow.T + $rolledH / 2), 1500, $true)
$jr = HpRows $csv; $bAt = -1
foreach ($q in $jr) { if ($bAt -lt 0 -and ($q[6] - $q[5]) -gt $rolledH + 4) { $bAt = $q[0] } }
$row = "rest-jitter | A open, the pointer on B's title at $px,$([int]($bNow.T + $rolledH / 2)), a pixel right and back every 16 ms | B opens after $bAt ms"
Log $row; $script:HpRows += $row
Check 'rest-jitter: a pointer that rests with a hand''s tremble opens the fence after the short wait (within 0.3 s)' ($bAt -ge 0 -and $bAt -lt 300) "B opens after $bAt ms"
HpAway
$fs = [IO.File]::Open((PfLogPath), 'Open', 'Read', 'ReadWrite'); $fs.Position = $log0
$t = (New-Object IO.StreamReader($fs)).ReadToEnd(); $fs.Close()
$armed = @([regex]::Matches($t, 'hover expand armed ms=(\d+) quick=(\w+)') | ForEach-Object { "$($_.Groups[1].Value)$(if ($_.Groups[2].Value -eq 'true') { 'q' })" })
$passed = [regex]::Matches($t, 'hover expand: the pointer went over the rolled title row without resting; not opened').Count
$rested = [regex]::Matches($t, 'hover expand: the pointer rested on the rolled title row for the short wait; opening').Count
$row = "the log: hover waits armed in the order they came (ms; q = the short wait): $($armed -join ' ') | the short wait ended without an opening because the pointer went on: $passed times; it ended with an opening: $rested times"
Log $row; $script:HpRows += $row
[IO.File]::WriteAllLines("$PfShots\hover-pass.txt", [string[]]$script:HpRows)
HpClean
PfQuit
if ($Scale -ne 100) {
  Set-Content C:\pf\resize-want.txt '1600x900' -Encoding ASCII
  for ($k = 0; $k -lt 150 -and (Test-Path C:\pf\resize-want.txt); $k++) { Start-Sleep -Seconds 1 }
}
