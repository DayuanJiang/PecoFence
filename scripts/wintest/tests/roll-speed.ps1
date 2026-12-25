# 展开动画快慢 (settings set rollUp.rollSpeed instant|fast|normal; feedback #280): how long a fence takes to open
# and to roll up. Timed in the app's own log, from its line "roll starts" to the last "height step".
#   D  a new installation is fast; slow, of the test builds of 0.5.7, is read as normal.
#   T  each speed x each way: the pointer on the title (悬停), a click on the title (rollUp.clickToExpand), a
#      click on the arrow, the command line; a fence with tabs and one with 向上展开. Open in 167 (fast) or
#      333 ms (normal), rolled up in 83 or 167 ms; at instant in one step. The wait before a hover opens it
#      (悬停等待时间) is the same at every speed.
#   N  the fence below is pushed away and comes back in step with the fence above it, at each speed (both
#      windows' places read every 3 ms), and a roll turned round half way ends rolled up, by the command line
#      and by the pointer that leaves a fence while it still opens.
#   I  instant, picture by picture, in Fluent and in Liquid Glass, downward and upward: no picture of the
#      inside of the fence and of the one it pushes but the rolled and the open one
#      (instant-<style>-<fence>-<open|close>.png).
#   O  Windows' animation effects off: open and rolled up at once at every speed, without a step.
#   R  frames of the opening and the closing at each speed (rolls-<speed>-<open|close>.png), for a picture.
#   --var Part=...    default DTNIO
#   --var Scale=150   at 150 %, run by tests/free-placement.sh --part DTNIO --steps roll-speed.ps1
if (-not $Part) { $Part = 'DTNIO' }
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
$want = @{ instant = @(0, 0); fast = @(167, 83); normal = @(333, 167) }
# The last step comes a few frames before the time is over (the curve ends slowly, its last pixel is
# reached early) or up to three frames of a slow box after it. At instant there is one step.
function Fits($r, $w) { return ($r.n -ge 1 -and ($w -gt 0 -or $r.n -eq 1) -and $r.ms -ge $w * 0.8 -and $r.ms -le $w + 70) }
Away
$row = RowOf '工作'
$tx = $row.x + (S 200); $ty = $row.y + (S 18)

if ($Part -match 'D') {
  Case 'D the default'
  $was = (PfJson settings get).rollUp.rollSpeed
  Check 'a new installation opens its fences fast' ($was -eq 'fast') "rollSpeed $was"
  Pf settings set rollUp.rollSpeed slow | Out-Null; $slow = (PfJson settings get).rollUp.rollSpeed
  $no = "$(Pf settings set rollUp.rollSpeed quick 2>&1)"; $then = (PfJson settings get).rollUp.rollSpeed
  Check 'slow is read as normal, and a word nobody knows is refused' ($slow -eq 'normal' -and $then -eq 'normal' -and $no -match 'rollSpeed') "slow: $slow; quick: $then, '$no'"
}

if ($Part -match 'T') {
  $waits = @{}
  foreach ($sp in 'normal', 'fast', 'instant') {
    Case "T $sp"
    Pf settings set rollUp.rollSpeed $sp | Out-Null
    $o = $want[$sp][0]; $c = $want[$sp][1]; $said = @(); $good = $true
    $p = StepPos; [G]::MoveTo($tx - 3, $ty); Start-Sleep -Milliseconds 60; [G]::MoveTo($tx, $ty); $came = [DateTime]::UtcNow
    Start-Sleep -Milliseconds 1700
    $r = RollOf $p '工作'; $waits[$sp] = if ($r.at) { [int]($r.at - $came).TotalMilliseconds } else { -1 }
    $p = StepPos; [G]::MoveTo($wa.Left + (S 1450), $wa.Top + (S 400)); Start-Sleep -Milliseconds 1500
    $shut = RollOf $p '工作'
    Check "$($sp): under the pointer it opens in $o ms and rolls up in $c ms" ((Fits $r $o) -and (Fits $shut $c)) "open $($r.ms) ms in $($r.n) steps, rolled up $($shut.ms) ms in $($shut.n) steps"
    foreach ($t in '工作', '合集', '底部') {
      $p = StepPos; Pf fence unroll $t | Out-Null; Start-Sleep -Milliseconds 1100; $r = RollOf $p $t
      $p = StepPos; Pf fence roll $t | Out-Null; Start-Sleep -Milliseconds 700; $shut = RollOf $p $t
      $said += "$t $($r.ms) and $($shut.ms) ms ($($r.n) and $($shut.n) steps)"; $good = $good -and (Fits $r $o) -and (Fits $shut $c)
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
    Check "$($sp): so by the arrow and by a click on the title" ((Fits $r $o) -and (Fits $shut $c) -and (Fits $r2 $o) -and (Fits $shut2 $c)) "arrow $($r.ms) and $($shut.ms) ms, title $($r2.ms) and $($shut2.ms) ms"
  }
  $v = @($waits.Values | Sort-Object)
  Check 'the wait before a hover opens the fence is the same at each speed' ($v[0] -gt 250 -and $v[-1] - $v[0] -le 120) "instant $($waits.instant) ms, fast $($waits.fast) ms, normal $($waits.normal) ms"
}

if ($Part -match 'N') {
  foreach ($sp in 'instant', 'fast', 'normal') {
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
      if ($sp -eq 'instant') {
        # On the way: the edge is where it ends, the fence below is not yet.
        $late = @($s | Where-Object { $_[1] -eq $s[-1][1] -and $_[2] -ne $s[-1][2] })
        $ms = if ($late.Count) { $late[-1][0] - $late[0][0] } else { 0 }
        Check "$($do), instant: the edge and the fence below are at their place at once" ($mid.Count -eq 0 -and $ms -le 50 -and $s[0][1] -ne $s[-1][1] -and $s[-1][2] - $s[-1][1] -ge $gap) "$($mid.Count) readings on the way, the fence below $ms ms after the edge; the edge went from $($s[0][1]) to $($s[-1][1]), the fence below from $($s[0][2]) to $($s[-1][2])"
        continue
      }
      Check "$($do): the fence below keeps its $gap px on the way" ($mid.Count -ge 2 -and $off.Count -eq 0) "$($mid.Count) readings on the way, $($off.Count) out of step; the edge went from $($s[0][1]) to $($s[-1][1])"
    }
    Check 'and it is back where it stood' ((RowOf '下面').y -eq $y0) "$((RowOf '下面').y), was $y0"
  }
  Case 'N turned round half way'
  Pf settings set rollUp.rollSpeed normal | Out-Null
  $p = StepPos; Pf fence unroll 工作 | Out-Null; Start-Sleep -Milliseconds 120; Pf fence roll 工作 | Out-Null; Start-Sleep -Milliseconds 1200
  $e = FenceGet '工作'
  Check 'opened and rolled up again before it was open, it ends rolled up' ($e.rolledUp -and $e.windowRect.h -eq $row.h) "rolledUp=$($e.rolledUp) h=$($e.windowRect.h), its row is $($row.h)"
  Case 'N left while it still opens, normal'
  $p = StepPos; [G]::MoveTo($tx - 3, $ty); Start-Sleep -Milliseconds 60; [G]::MoveTo($tx, $ty)
  for ($k = 0; $k -lt 100 -and @(StepsSince $p $Fid['工作']).Count -lt 2; $k++) { Start-Sleep -Milliseconds 20 }
  $r = Rect (Hwnd '工作'); $half = $r.B - $r.T; Away; Start-Sleep -Milliseconds 2200
  $e = (RowOf '工作').h
  Check 'the pointer leaves while the fence still opens: it rolls up again' ($half -gt $row.h -and $half -lt $H -and $e -eq $row.h) "$half px when the pointer left, $e px 2.6 s later, its row is $($row.h)"
}

if ($Part -match 'I') {
  Pf settings set rollUp.rollSpeed instant | Out-Null
  foreach ($style in 'fluent', 'liquidGlass') {
    Pf settings set themeStyle $style | Out-Null; Start-Sleep -Milliseconds 1500; Away
    foreach ($t in '工作', '底部') {
      Case "I $style $t"
      $o = Rect (Hwnd $t); $up = $t -eq '底部'; $in = S 10
      # The open fence's inside, away from its shadow and its corners, and the fence below it, which it pushes:
      # that one is at its new place in the picture that shows the fence open.
      $x0 = $o.L + $in; $y0 = if ($up) { $o.B - $H + $in } else { $o.T + $in }
      $tall = if ($up) { $H - 2 * $in } else { $H + (S 180) }
      foreach ($do in 'unroll', 'roll') {
        ShownStart $x0 $y0 ($W - 2 * $in) $tall
        Start-Process -WindowStyle Hidden "$PfApp\pecofence-cli.exe" -ArgumentList '--instance', $PfInst, 'fence', $do, $t
        ShownStop 900
        $f = [Px]::Frames; $last = $f.Count - 1; $w1 = $f[0].Width - 1; $h1 = $f[0].Height - 1
        $odd = @(for ($i = 1; $i -lt $last; $i++) {
          $a = [Px]::Diff($f[$i], $f[0], 0, $w1, 0, $h1); $b = [Px]::Diff($f[$i], $f[$last], 0, $w1, 0, $h1)
          if ([math]::Min($a, $b) -gt 0.6) { "$i ($([Px]::Times[$i]) ms): $([math]::Round($a, 1)) and $([math]::Round($b, 1))" }
        })
        $far = [Px]::Diff($f[0], $f[$last], 0, $w1, 0, $h1)
        [Px]::Strip("$PfShots\instant-$style-$(if ($up) { 'upward' } else { 'downward' })-$do.png", 1)
        Check "$style, $t, $($do): every picture is the rolled or the open fence" ($far -gt 2 -and $odd.Count -eq 0) "$($f.Count) pictures, the ends differ by $([math]::Round($far, 1)); others: $(($odd | Select-Object -First 6) -join '; ')"
        Start-Sleep -Milliseconds 400
      }
    }
  }
  Pf settings set themeStyle fluent | Out-Null; Start-Sleep -Milliseconds 1200
}

if ($Part -match 'O') {
  Case 'O Windows'' animation effects off'
  [Anim]::Set($false); Start-Sleep -Milliseconds 1200
  foreach ($sp in 'normal', 'fast') {
    Pf settings set rollUp.rollSpeed $sp | Out-Null
    $p = StepPos; Pf fence unroll 工作 | Out-Null; Start-Sleep -Milliseconds 400; $h1 = (RowOf '工作').h; $r = RollOf $p '工作'
    $p = StepPos; Pf fence roll 工作 | Out-Null; Start-Sleep -Milliseconds 400; $h2 = (RowOf '工作').h; $shut = RollOf $p '工作'
    Check "$($sp): open and rolled up at once" ($h1 -eq $H -and $h2 -eq $row.h -and (Fits $r 0) -and (Fits $shut 0)) "$h1 px $($r.ms) ms after it began, in $($r.n) steps; $h2 px rolled up after $($shut.ms) ms, in $($shut.n) steps"
  }
  [Anim]::Set($true); Start-Sleep -Milliseconds 800
}

if ($Part -match 'R') {
  Case 'R frames'
  foreach ($sp in 'instant', 'fast', 'normal') {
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
