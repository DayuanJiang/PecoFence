# The menu of an icon in Windows 11's look on two monitors of different scales: at every edge and corner of
# each, the edge between them too, it comes up beside the pointer on the pointer's own monitor, its buttons at
# the end that is nearer to the pointer, and two quick right clicks run nothing (on one monitor: icon-menu-w11).
# Manual: a console session with two virtual monitors, as hyperv/vdd-prep.ps1 and hyperv/vdd-two-monitors.ps1
# leave it:
#   WINTEST_NO_RDP=1 run.sh --box <console box> --var First=1920x1080@100 --var Second=2560x1440@150 hyperv/vdd-two-monitors.ps1
#   WINTEST_NO_RDP=1 run.sh --box <console box> tests/icon-menu-monitors.ps1      (3 min)
. C:\pf\kit\mon2.ps1
trap { PfTrap $_; continue }
Add-Type -Namespace Im -Name M -MemberDefinition @'
[DllImport("user32.dll")] static extern void mouse_event(uint f, int dx, int dy, uint data, UIntPtr extra);
[DllImport("user32.dll")] static extern int GetSystemMetrics(int i);
// The pointer to a point of the virtual screen, then a right click.
public static void RClick(int x, int y) {
  int vx = GetSystemMetrics(76), vy = GetSystemMetrics(77), vw = GetSystemMetrics(78), vh = GetSystemMetrics(79);
  mouse_event(0xC001, (int)Math.Ceiling((x - vx) * 65536.0 / vw), (int)Math.Ceiling((y - vy) * 65536.0 / vh), 0, UIntPtr.Zero);
  System.Threading.Thread.Sleep(40); mouse_event(8, 0, 0, 0, UIntPtr.Zero); System.Threading.Thread.Sleep(25); mouse_event(16, 0, 0, 0, UIntPtr.Zero);
}
'@
function Commands() { return @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'popup menu closed cmd=' } | ForEach-Object { if ($_ -match 'cmd=(\d+)') { [int]$Matches[1] } }) }

Case 'setup'
$screens = @([Windows.Forms.Screen]::AllScreens)
Log "monitors: $(($screens | ForEach-Object { "$($_.Bounds) work $($_.WorkingArea)" }) -join ' ; '); scales: $([Mon2]::Dpi('', 0) -replace '\r?\n', ' ; ')"
Check 'two monitors' ($screens.Count -eq 2) "$($screens.Count)"
Set-Content -LiteralPath (Join-Path $PfDesk 'report.docx') 'x'
PfStart
Pf settings set featureTips false | Out-Null; Pf settings set menuStyle windows11 | Out-Null
ClearFences | Out-Null
Pf fence create --title BM --rect '300,120,200,200' | Out-Null; Start-Sleep -Seconds 1
Pf item move (Join-Path $PfDesk 'report.docx') --to BM | Out-Null
$null = PfWaitLog 'shell menu prewarmed|shell menu prewarm failed|shell menu not prewarmed' 60; Start-Sleep -Seconds 1

foreach ($s in $screens) {
  $a = $s.WorkingArea; $mid = @([int]($a.X + $a.Width / 2), [int]($a.Y + $a.Height / 2))
  Pf fence move BM --rect "$($mid[0]),$($mid[1]),240,240" | Out-Null; Start-Sleep -Seconds 1
  $z = [G]::GetDpiForWindow([G]::FindWindowW('PecoFence.Fence', 'BM')) / 96.0
  Case "the monitor at $($s.Bounds.X),$($s.Bounds.Y), $([int]($z * 100)) %"
  $fw = [int](120 * $z); $fh = [int](150 * $z); $bad = @(); $said = @()
  foreach ($e in @('top left', $a.X, $a.Y), @('top', $mid[0], $a.Y), @('top right', ($a.Right - $fw), $a.Y), @('right', ($a.Right - $fw), [int]($a.Y + $a.Height * 0.4)), @('bottom right', ($a.Right - $fw), ($a.Bottom - $fh)), @('bottom', $mid[0], ($a.Bottom - $fh)), @('bottom left', $a.X, ($a.Bottom - $fh)), @('left', $a.X, [int]($a.Y + $a.Height * 0.4))) {
    Pf fence move BM --rect "$($e[1]),$($e[2]),$fw,$fh" | Out-Null; Start-Sleep -Milliseconds 800
    $w = (FenceGet BM).windowRect; $p = @([int]($w.x + 46 * $z), [int]($w.y + 76 * $z))
    CloseMenus; [Im.M]::RClick($p[0], $p[1]); $m = MenuWin 8; Start-Sleep -Milliseconds 400; $r = Rect $m
    $rows = @(MenuRows $m | Where-Object { $_.text -match '^(Cut|Copy|Rename|Share|Delete)( ~|$)' })
    $in = $p[0] -ge $r.L -and $p[0] -lt $r.R -and $p[1] -ge $r.T -and $p[1] -lt $r.B
    $here = $r.L -ge $s.Bounds.X -and $r.R -le $s.Bounds.Right -and $r.T -ge $s.Bounds.Y -and $r.B -le $s.Bounds.Bottom
    $half = ($r.T + $r.B) / 2; $end = $rows.Count -eq 5 -and (($p[1] -lt $half) -eq ($rows[0].T -lt $half))
    $said += "$($e[0]): pointer $($p -join ','), menu $($r.L),$($r.T),$($r.R),$($r.B)"
    if ($in -or -not $here -or -not $end) { $bad += "$($said[-1]) (under it $in, on its monitor $here, buttons at the near end $end)" }
    CloseMenus; $n = @(Commands).Count
    [Im.M]::RClick($p[0], $p[1]); Start-Sleep -Milliseconds 120; [Im.M]::RClick($p[0] + $(if ($e[0] -match 'right') { -5 } else { 5 }), $p[1] + $(if ($e[0] -match 'bottom') { -5 } else { 5 })); Start-Sleep -Milliseconds 500; CloseMenus; Start-Sleep -Milliseconds 200
    $ran = @(Commands | Select-Object -Skip $n | Where-Object { $_ }); if ($ran.Count) { $bad += "$($e[0]): two right clicks ran $($ran -join ',')" }
  }
  Log ($said -join ' ;; ')
  Check "beside the pointer at every edge and corner of the monitor at $($s.Bounds.X),$($s.Bounds.Y)" (-not $bad.Count -and (Test-Path (Join-Path $PfDesk 'report.docx'))) ($bad -join ' ;; ')
}
PfQuit
