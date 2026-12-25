# What changes together is on screen in one picture. At every refresh Windows takes over what has changed about the
# windows by then, and a change that was being made at that moment was torn:
#   I  a fence that opens in one step (瞬间) stood for a picture as its row, the fence below it already pushed away
#   C  the same with a row as wide as its title
#   B  a fence with 向上展开 was at its new place with its old height, without its title row
#   R  a row as wide as its title at the right of the screen had its right end elsewhere
#   T  such a row with 标题对齐 at 右 or 居中 stood without its title, or with the title elsewhere, before it opened in
#      one step and after it rolled up
#   N  a row as wide as its title at the right of the screen had its right end elsewhere when its name changed
# PECOFENCE_LATE_CHANGES holds every such change back until that long before a refresh, the moment at which it was
# torn; dwm::clear_of_refresh then lets the refresh pass. Without that 2 to 20 of 24 rolls fail in each part, on
# Windows Server 2025 with 0.3 ms and on Windows Server 2022 with 0.05 ms.
# The pictures are those Windows showed ([Shown]), not reads of the screen, which tear a change by themselves.
#   --var Part=I (C, B, R, T, N), --var Late=<ms> (0: as in normal use), --var Rounds=<n>
if (-not $Part) { $Part = 'ICBRTN' }
if (-not $Rounds) { $Rounds = 20 }
if ($null -eq $Late) { $Late = if ([Environment]::OSVersion.Version.Build -ge 22000) { '0.3' } else { '0.05' } }
trap { PfTrap $_; continue }
Add-Type -ReferencedAssemblies System.Drawing @'
using System; using System.Drawing;
public static class Plate1 {
  // The stretches of a strip that are lighter than the grey wallpaper (a light plate), down its middle column or along
  // its middle line, as "from-to from-to"; shorter ones than 12 px (a line of light, a shadow) do not count.
  public static string Runs(Bitmap b, bool along) {
    int n = along ? b.Width : b.Height, start = -1; string s = "";
    for (int i = 0; i <= n; i++) {
      bool on = false;
      if (i < n) { Color c = along ? b.GetPixel(i, b.Height / 2) : b.GetPixel(b.Width / 2, i); on = c.R + c.G + c.B > 3 * 140; }
      if (on && start < 0) start = i;
      if (!on && start >= 0) { if (i - start >= 12) s += (s == "" ? "" : " ") + start + "-" + (i - 1); start = -1; }
    }
    return s;
  }
  // The first column between x0 and x1 with a dark pixel in lines y0..y1, where the letters on a light plate begin; -1: none.
  public static int Letters(Bitmap b, int y0, int y1, int x0, int x1) { for (int x = x0; x <= x1; x++) for (int y = y0; y <= y1; y++) { Color c = b.GetPixel(x, y); if (c.R + c.G + c.B < 3 * 100) return x; } return -1; }
}
'@
$AnimWas = [Anim]::Get(); [Anim]::Set($true)
$wa = [Windows.Forms.Screen]::PrimaryScreen.WorkingArea
function Win($t) { return (Rect ([G]::FindWindowW('PecoFence.Fence', $t))) }
function Fresh1($more) {
  if ([double]$Late) { $env:PECOFENCE_LATE_CHANGES = "$Late" }
  PfFresh | Out-Null; ClearFences | Out-Null
  Remove-Item Env:PECOFENCE_LATE_CHANGES -ErrorAction SilentlyContinue
  Pf settings set theme light | Out-Null; Pf settings set themeStyle fluent | Out-Null; Pf settings set featureTips false | Out-Null
  ParkMouse ($wa.Left + 60) ($wa.Bottom - 60)
}
# Every picture shown while $t rolls up and opens $Rounds times: @(roll or open and which, picture, its runs).
function Rolls($t, $x, $y, $w, $h, [bool]$along) {
  $all = New-Object Collections.ArrayList
  foreach ($n in 1..[int]$Rounds) { foreach ($act in 'unroll', 'roll') {
    [Shown]::Start($x, $y, $w, $h); Pf fence $act $t | Out-Null; Start-Sleep -Milliseconds 500; [Shown]::Stop()
    for ($i = 0; $i -lt [Shown]::Got.Count; $i++) { [void]$all.Add(@("$act $n", [Shown]::Times[$i], [Plate1]::Runs([Shown]::Got[$i], $along))) }
  } }
  return $all
}
function Report($name, $all, $bad, $allowed = 0) {
  $rolls = @($bad | ForEach-Object { $_[0] } | Select-Object -Unique).Count
  Check $name ($all.Count -ge 3 * [int]$Rounds -and $rolls -le $allowed) "$($all.Count) pictures of $(2 * [int]$Rounds) rolls, late $Late ms; torn in $rolls rolls$(if ($allowed) { ", $allowed allowed" }): $(($bad | Select-Object -First 6 | ForEach-Object { "$($_[0]) at $($_[1]) ms: $($_[2])" }) -join ', ')"
}
function Ends($s) { return @($s -split '[- ]' | Where-Object { $_ } | ForEach-Object { [int]$_ }) }
function Alike($a, $b) { $p = @(Ends $a); $q = @(Ends $b); if ($p.Count -ne $q.Count) { return $false }; for ($i = 0; $i -lt $p.Count; $i++) { if ([math]::Abs($p[$i] - $q[$i]) -gt 2) { return $false } }; return $true }
# Without a graphics card the steps of an animation do not keep clear of the refresh (dwm::steps_wait) and begin when
# they do in normal use, whatever $Late is: B, R and N allow a torn one in twenty there.
$card = @(Get-CimInstance Win32_VideoController | Where-Object { $_.Name -notmatch 'Microsoft' }).Count -gt 0
$few = if ($card) { 0 } else { [math]::Max(1, [int]([int]$Rounds / 10)) }
Log "graphics card: $card"
GreyWallpaper
$X = $wa.Left + 500; $Y = $wa.Top + 60; $W = 400

foreach ($p in 'I', 'C') {
  if ($Part -notmatch $p) { continue }
  Case "$p a fence that opens in one step and the fence it pushes$(if ($p -eq 'C') { ', its row as wide as its title' })"
  Fresh1
  Pf settings set rollUp.rollSpeed instant | Out-Null; Pf settings set rollUp.compactRolled $(if ($p -eq 'C') { 'true' } else { 'false' }) | Out-Null
  Pf fence create --title 'Up1' --rect "$X,$Y,$W,300" | Out-Null; Pf fence set 'Up1' autoHeight false | Out-Null
  Pf fence roll 'Up1' | Out-Null; Start-Sleep -Milliseconds 700
  $r = Win 'Up1'
  Pf fence create --title 'Low1' --rect "$X,$($r.B + 8),$W,150" | Out-Null; Pf fence set 'Low1' autoHeight false | Out-Null; Start-Sleep -Milliseconds 700
  # Down the left edge of both, beside the titles.
  $all = Rolls 'Up1' ($X + 8) $Y 4 ($wa.Bottom - $Y - 60) $false
  # The two states at rest, as they are most of the time; the edges within 2 px.
  $rest = @($all | Group-Object { $_[2] } | Sort-Object Count -Descending | Select-Object -First 2 | ForEach-Object { $_.Name })
  Log "at rest: $($rest -join ' | ')"
  $bad = @($all | Where-Object { -not (Alike $_[2] $rest[0]) -and -not (Alike $_[2] $rest[1]) })
  Report "$p`: in every picture the fence and the one below it are both rolled up or both open" $all $bad
  PfQuit
}
if ($Part -match 'B') {
  Case 'B a fence whose title row stays at the bottom'
  Fresh1
  Pf settings set rollUp.rollSpeed normal | Out-Null
  Pf fence create --title 'Bot1' --rect "$X,$Y,$W,300" | Out-Null; Pf fence set 'Bot1' autoHeight false | Out-Null; Pf fence set 'Bot1' expandUpward true | Out-Null
  Pf fence roll 'Bot1' | Out-Null; Start-Sleep -Milliseconds 700
  $all = Rolls 'Bot1' ($X + 290) $Y 4 320 $false
  $end = (@($all | ForEach-Object { ($_[2] -split '[- ]')[-1] }) | Group-Object | Sort-Object Count -Descending | Select-Object -First 1).Name
  Log "the lower edge is at $end"
  $bad = @($all | Where-Object { $_[2] -match ' ' -or -not $_[2] -or [math]::Abs([int]($_[2] -split '-')[-1] - [int]$end) -gt 2 })
  Report 'B: in every picture the fence reaches down to its lower edge, where its title row is' $all $bad $few
  PfQuit
}
if ($Part -match 'R') {
  Case 'R a title-wide row at the right of the screen'
  Fresh1
  Pf settings set rollUp.rollSpeed normal | Out-Null; Pf settings set rollUp.compactRolled true | Out-Null
  $x0 = $wa.Right - 60 - 520
  Pf fence create --title 'Side1' --rect "$x0,$Y,520,300" | Out-Null; Pf fence set 'Side1' autoHeight false | Out-Null; Start-Sleep -Milliseconds 700
  $all = Rolls 'Side1' ($x0 - 40) ($Y + 3) 600 2 $true
  $end = (@($all | ForEach-Object { ($_[2] -split '[- ]')[-1] }) | Group-Object | Sort-Object Count -Descending | Select-Object -First 1).Name
  Log "the right end is at $end"
  $bad = @($all | Where-Object { -not $_[2] -or [math]::Abs([int]($_[2] -split '[- ]')[-1] - [int]$end) -gt 3 })
  Report 'R: in every picture the right end of the row and of the fence is in its place' $all $bad $few
  PfQuit
}
if ($Part -match 'T') {
  foreach ($kind in 'right', 'center', 'right, two tabs') {
    Case "T a title-wide row, the open fence's title at the $kind"
    Fresh1
    Pf settings set rollUp.rollSpeed instant | Out-Null; Pf settings set rollUp.compactRolled true | Out-Null; Pf settings set titleAlign ($kind -split ',')[0] | Out-Null
    Pf fence create --title 'Name1' --rect "$X,$Y,$W,300" | Out-Null; Pf fence set 'Name1' autoHeight false | Out-Null
    if ($kind -match 'tabs') { Pf fence create --title 'Name2' --rect "$X,$($Y + 320),$W,200" | Out-Null; Pf fence merge 'Name2' --into 'Name1' | Out-Null; Start-Sleep -Milliseconds 900 }
    Pf fence roll 'Name1' | Out-Null; Start-Sleep -Milliseconds 700
    $r = @('Name1', 'Name2' | ForEach-Object { Win $_ } | Where-Object { $_.R -gt $_.L })[0]; $rows = @()
    foreach ($n in 1..[int]$Rounds) { foreach ($act in 'unroll', 'roll') {
      [Shown]::Start($X, $Y, $W, $r.B - $r.T); Pf fence $act 'Name1' | Out-Null; Start-Sleep -Milliseconds 500; [Shown]::Stop()
      for ($i = 0; $i -lt [Shown]::Got.Count; $i++) {
        # The row alone: the plate ends where the row does.
        $b = [Shown]::Got[$i]; $c = $b.GetPixel($r.R - $r.L + 40, 5); if ($c.R + $c.G + $c.B -gt 420) { continue }
        $rows += , @("$act $n", [Shown]::Times[$i], [Plate1]::Letters($b, 12, 24, 8, $r.R - $r.L - 60))
      }
    } }
    $at = [int](@($rows | Group-Object { $_[2] } | Sort-Object Count -Descending)[0].Name)
    $off = @($rows | Where-Object { [math]::Abs($_[2] - $at) -gt 3 })
    Check "T: $kind, in every picture of the row its title is in its place" ($at -gt 0 -and $rows.Count -ge [int]$Rounds -and $off.Count -eq 0) "$($rows.Count) pictures of the row, its title begins at $at, elsewhere in $($off.Count) (-1: no title): $(($off | Select-Object -First 6 | ForEach-Object { "$($_[0]) at $($_[1]) ms: $($_[2])" }) -join ', ')"
    PfQuit
  }
}
if ($Part -match 'N') {
  # The first six steps make no picture (PECOFENCE_HOLD_STEPS): what shows meanwhile is the row as it was.
  Case 'N a title-wide row at the right of the screen takes another width with its name, at instant'
  $env:PECOFENCE_HOLD_STEPS = '6'; Fresh1; Remove-Item Env:PECOFENCE_HOLD_STEPS
  Pf settings set rollUp.rollSpeed instant | Out-Null; Pf settings set rollUp.compactRolled true | Out-Null
  $x0 = $wa.Right - 60 - 520; $names = 'Row1', 'Row1 with a longer name than before'; $all = @()
  Pf fence create --title $names[0] --rect "$x0,$Y,520,300" | Out-Null; Pf fence set $names[0] autoHeight false | Out-Null
  Pf fence roll $names[0] | Out-Null; Start-Sleep -Milliseconds 900
  foreach ($n in 1..[int]$Rounds) { foreach ($i1 in 0, 1) {
    [Shown]::Start(($x0 - 40), ($Y + 3), 600, 2); Pf fence rename $names[$i1] $names[1 - $i1] | Out-Null; Start-Sleep -Milliseconds 600; [Shown]::Stop()
    for ($i = 0; $i -lt [Shown]::Got.Count; $i++) { $all += , @("rename $n.$i1", [Shown]::Times[$i], [Plate1]::Runs([Shown]::Got[$i], $true)) }
  } }
  $end = (@($all | ForEach-Object { ($_[2] -split '[- ]')[-1] }) | Group-Object | Sort-Object Count -Descending | Select-Object -First 1).Name
  Log "the right end is at $end; the row is $(@($all | ForEach-Object { $_[2] } | Select-Object -Unique) -join ' | ')"
  $bad = @($all | Where-Object { -not $_[2] -or [math]::Abs([int]($_[2] -split '[- ]')[-1] - [int]$end) -gt 3 })
  Report 'N: in every picture the right end of the row is in its place' $all $bad $few
  PfQuit
}
[Anim]::Set($AnimWas)
