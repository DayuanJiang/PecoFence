# Stress round 2026-11-27, looks of the icons in a fence: checks of the looks findings.
#   --var Part=R  the name box of a row (list and details views) is as wide as its name (looks-01)
# Each part saves crops in shots\ for the before / after pairs.
if (-not $Part) { $Part = 'R' }
Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices;
public static class LK {
  [DllImport("user32.dll")] static extern void mouse_event(uint f, int dx, int dy, uint d, UIntPtr e);
  [DllImport("user32.dll")] static extern int GetSystemMetrics(int i);
  public static void MoveTo(int x, int y) { int w = GetSystemMetrics(0), h = GetSystemMetrics(1); mouse_event(0x8001, x * 65535 / (w - 1), y * 65535 / (h - 1), 0, UIntPtr.Zero); }
  public static void Click(int x, int y) { MoveTo(x, y); System.Threading.Thread.Sleep(150); mouse_event(2, 0, 0, 0, UIntPtr.Zero); System.Threading.Thread.Sleep(40); mouse_event(4, 0, 0, 0, UIntPtr.Zero); }
}
'@
$animWas = [Anim]::Get(); [Anim]::Set($true)
CloseWindows
function LooksStart($rect) {
  PfStart -Lang 'zh-CN'; Start-Sleep -Seconds 3; CloseNotice | Out-Null; ClearFences
  Pf fence create --title LT --rect $rect | Out-Null; Start-Sleep -Milliseconds 800
  Pf item move --glob 'lt-*' --to LT | Out-Null; Start-Sleep -Milliseconds 1200
  Pf fence set LT sort name | Out-Null; Start-Sleep -Milliseconds 600
}
function Rest() { [G]::Press(0x1B); Start-Sleep -Milliseconds 200; DeskClick 1300 300; Start-Sleep -Milliseconds 300; ParkMouse; Start-Sleep -Milliseconds 300 }

if ($Part -eq 'R') {
  Case 'R the name box of a row'
  Set-Content -LiteralPath "$PfDesk\lt-季度预算.txt" 'x'
  Set-Content -LiteralPath "$PfDesk\lt-图片.png" 'x'
  Set-Content -LiteralPath "$PfDesk\lt-a report.txt" 'x'
  LooksStart '420,60,640,300'
  $wr = (FenceGet LT).windowRect
  foreach ($view in 'list', 'details') {
    Pf fence set LT layout $view | Out-Null; Start-Sleep -Milliseconds 1200
    $top = if ($view -eq 'details') { 36 + 28 + 6 } else { 36 + 6 }
    # the third row: lt-季度预算 (names sort: a report, 图片, 季度预算)
    $y = $wr.y + $top + 28 * 2 + 14
    Rest
    [LK]::Click($wr.x + 60, $y); Start-Sleep -Milliseconds 700
    [G]::Press(0x71); $box = WaitWin 'PecoFence.Rename' 5; Start-Sleep -Milliseconds 500; ParkMouse
    $r = Rect $box; $w1 = $r.R - $r.L
    $crop = [Px]::Grab($wr.x, $y - 20, $wr.w, 40); $crop.Save("$PfShots\R-$view-open.png"); $crop.Dispose()
    Check "R $view view: the name box of a five-letter name is no wider than 200 px" ($box -ne [IntPtr]::Zero -and $w1 -le 200 -and $w1 -ge 90) "box $($r.L),$($r.T) $w1 x $($r.B - $r.T); the fence is $($wr.w) px wide"
    Check "R $view view: the box starts where the name starts" ([math]::Abs($r.L - ($wr.x + 36)) -le 12) "box left $($r.L), fence left $($wr.x)"
    [G]::Type('一个比原来长得多的新名字 a much longer new name'); Start-Sleep -Milliseconds 500
    $r2 = Rect $box; $w2 = $r2.R - $r2.L
    $crop = [Px]::Grab($wr.x, $y - 20, $wr.w, 40); $crop.Save("$PfShots\R-$view-typed.png"); $crop.Dispose()
    Check "R $view view: the box grows with the typed name and stays inside the fence" ($w2 -gt $w1 + 100 -and $r2.R -le $wr.x + $wr.w -and $r2.L -eq $r.L) "width $w1 to $w2; right edge $($r2.R), fence right $($wr.x + $wr.w)"
    foreach ($k in 1..60) { [G]::Press(0x08) }; Start-Sleep -Milliseconds 400
    $r3 = Rect $box
    Check "R $view view: it shrinks again when the name is deleted" (($r3.R - $r3.L) -lt $w1 + 10) "width $($r3.R - $r3.L)"
    [G]::Press(0x1B); Start-Sleep -Milliseconds 500
    Check "R $view view: Esc leaves the name as it was" (Test-Path -LiteralPath "$PfDesk\lt-季度预算.txt") ''
  }
  Pf fence set LT layout icons | Out-Null
}
[Anim]::Set($animWas)
