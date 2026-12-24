# What changes together is on screen in one picture. At every refresh Windows takes over what has changed about the
# windows by then, and a change that was being made at that moment was torn:
#   I  a fence that opens in one step (瞬间) stood for a picture as its row, the fence below it already pushed away
#   C  the same with a row as wide as its title
#   B  a fence with 向上展开 was at its new place with its old height, without its title row
#   R  a row as wide as its title at the right of the screen had its right end elsewhere
#   T  such a row with 标题对齐 at 右 stood without its title before it opened in one step and after it rolled up
# PECOFENCE_LATE_CHANGES holds every such change back until that long before a refresh, the moment at which it was
# torn; dwm::clear_of_refresh then lets the refresh pass. Without that 2 to 20 of 24 rolls fail in each part, on
# Windows Server 2025 with 0.3 ms and on Windows Server 2022 with 0.05 ms.
# The pictures are those Windows showed ([Shown]), not reads of the screen, which tear a change by themselves.
#   --var Part=I (C, B, R, T), --var Late=<ms> (0: as in normal use), --var Rounds=<n>
if (-not $Part) { $Part = 'ICBRT' }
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
  // How many pixels of line y between x0 and x1 are dark: the letters on a light plate.
  public static int Dark(Bitmap b, int y, int x0, int x1) { int n = 0; for (int x = x0; x <= x1; x++) { Color c = b.GetPixel(x, y); if (c.R + c.G + c.B < 3 * 100) n++; } return n; }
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
function Report($name, $all, $bad) {
  $rolls = @($bad | ForEach-Object { $_[0] } | Select-Object -Unique).Count
  Check $name ($all.Count -ge 3 * [int]$Rounds -and $rolls -eq 0) "$($all.Count) pictures of $(2 * [int]$Rounds) rolls, late $Late ms; torn in $rolls rolls: $(($bad | Select-Object -First 6 | ForEach-Object { "$($_[0]) at $($_[1]) ms: $($_[2])" }) -join ', ')"
}
function Ends($s) { return @($s -split '[- ]' | Where-Object { $_ } | ForEach-Object { [int]$_ }) }
function Alike($a, $b) { $p = @(Ends $a); $q = @(Ends $b); if ($p.Count -ne $q.Count) { return $false }; for ($i = 0; $i -lt $p.Count; $i++) { if ([math]::Abs($p[$i] - $q[$i]) -gt 2) { return $false } }; return $true }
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
  Report 'B: in every picture the fence reaches down to its lower edge, where its title row is' $all $bad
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
  Report 'R: in every picture the right end of the row and of the fence is in its place' $all $bad
  PfQuit
}
if ($Part -match 'T') {
  Case 'T a title-wide row whose title is at the right end of the open fence'
  Fresh1
  Pf settings set rollUp.rollSpeed instant | Out-Null; Pf settings set rollUp.compactRolled true | Out-Null; Pf settings set titleAlign right | Out-Null
  Pf fence create --title 'Name1' --rect "$X,$Y,$W,300" | Out-Null; Pf fence set 'Name1' autoHeight false | Out-Null
  Pf fence roll 'Name1' | Out-Null; Start-Sleep -Milliseconds 700
  $r = Win 'Name1'; $rows = 0; $bare = @()
  foreach ($n in 1..[int]$Rounds) { foreach ($act in 'unroll', 'roll') {
    [Shown]::Start($X, $Y, $W, $r.B - $r.T); Pf fence $act 'Name1' | Out-Null; Start-Sleep -Milliseconds 500; [Shown]::Stop()
    for ($i = 0; $i -lt [Shown]::Got.Count; $i++) {
      # The row alone: the plate ends where the row does.
      $b = [Shown]::Got[$i]; $c = $b.GetPixel($r.R - $r.L + 40, 5); if ($c.R + $c.G + $c.B -gt 420) { continue }
      $rows++; $dark = 0; foreach ($y1 in 12..24) { $dark += [Plate1]::Dark($b, $y1, 8, $r.R - $r.L - 60) }
      if ($dark -lt 20) { $bare += "$act $n at $([Shown]::Times[$i]) ms: $dark" }
    }
  } }
  Check 'T: in every picture of the row its title is there' ($rows -ge [int]$Rounds -and $bare.Count -eq 0) "$rows pictures of the row, $($bare.Count) without the title: $(($bare | Select-Object -First 6) -join ', ')"
  PfQuit
}
[Anim]::Set($AnimWas)
