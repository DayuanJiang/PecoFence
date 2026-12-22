# GitHub #318: a double-click on a folder in a fence. Two presses of the left button at one spot,
# $gap ms apart and $dx px apart, on the name, the icon and the blank part of a row (or the name
# and the icon of a cell), with the item unselected or selected before: what came of it (the
# folder opened, a name box opened, nothing). One line per try in shots\gh318.tsv.
# Windows reports a double-click only when the second press is within 4 x 4 px of the first,
# at every scale and on its own desktop too (2 px away: the icon does nothing, the name goes
# into edit). A fence takes the second press on the same icon within the double-click time for
# a double-click up to the distance at which a drag begins (4 px at 100 %), and a second click
# within the double-click time never starts a rename; a slow second click on the name still does.
#   run.sh [--var View=list|details|icons] [--var Gaps=100,250,450] [--var Offs=0,2,3,4] tests/gh318-double-click.ps1
#   --var Want=1       checks every try against that rule (without it the tries are only written down)
#   --var Rec=before|after   records one double-click on a folder's name, the second press 3 px
#                            from the first, for the before / after clip (list view)
#   --var Explorer=1   the same presses on a folder icon of Windows' own desktop, no PecoFence
trap { PfTrap $_; continue }
if (-not (Get-Variable View -ErrorAction SilentlyContinue)) { $View = 'list' }
$gaps = if (Get-Variable Gaps -ErrorAction SilentlyContinue) { @("$Gaps" -split ',' | ForEach-Object { [int]$_ }) } else { @(100, 250, 450) }
$offs = if (Get-Variable Offs -ErrorAction SilentlyContinue) { @("$Offs" -split ',' | ForEach-Object { [int]$_ }) } else { @(0, 2, 3, 4) }
Add-Type @'
using System; using System.Diagnostics; using System.Runtime.InteropServices; using System.Text; using System.Threading;
public static class Dc {
  [DllImport("user32.dll")] static extern void mouse_event(uint f, int dx, int dy, uint data, UIntPtr extra);
  [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(long pt);
  [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr h, uint flags);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern uint GetDoubleClickTime();
  [DllImport("user32.dll")] public static extern int GetSystemMetrics(int i);
  [DllImport("user32.dll")] public static extern int GetSystemMetricsForDpi(int i, uint dpi);
  [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr c);
  [DllImport("user32.dll")] static extern uint GetDpiForWindow(IntPtr h);
  [DllImport("user32.dll")] static extern IntPtr GetShellWindow();
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindowExW(IntPtr p, IntPtr a, string c, string t);
  [DllImport("user32.dll")] static extern IntPtr SendMessageTimeoutW(IntPtr h, uint m, IntPtr w, IntPtr l, uint f, uint t, out IntPtr r);
  // From here on this thread has every point in the screen's own pixels.
  public static void Aware() { SetThreadDpiAwarenessContext(new IntPtr(-4)); }
  // The scale of the desktop's window, in dots per inch.
  public static uint DeskDpi() { return GetDpiForWindow(GetShellWindow()); }
  // Is a name of Windows' desktop icons in edit (LVM_GETEDITCONTROL)?
  public static bool DeskEdit() {
    IntPtr view = FindWindowExW(GetShellWindow(), IntPtr.Zero, "SHELLDLL_DefView", null);
    IntPtr lv = FindWindowExW(view, IntPtr.Zero, "SysListView32", null), r;
    if (lv == IntPtr.Zero) return false;
    SendMessageTimeoutW(lv, 0x1018, IntPtr.Zero, IntPtr.Zero, 2, 1000, out r);
    return r != IntPtr.Zero;
  }
  static string At(int x, int y) {
    IntPtr h = GetAncestor(WindowFromPoint(((long)y << 32) | (uint)x), 2);
    var s = new StringBuilder(256); GetClassNameW(h, s, 256);
    return s + " 0x" + h.ToInt64().ToString("x");
  }
  static void Spin(Stopwatch sw, long ms) { while (sw.ElapsedMilliseconds < ms) Thread.Sleep(1); }
  // Two clicks: the second press gap ms after the first, dx px to the right of it. Returns the
  // window under the pointer at each press and the real gap.
  public static string Two(int x, int y, int gap, int dx, int hold) {
    SetCursorPos(x, y); Thread.Sleep(150);
    string w1 = At(x, y);
    var sw = Stopwatch.StartNew();
    mouse_event(2, 0, 0, 0, UIntPtr.Zero); Spin(sw, hold); mouse_event(4, 0, 0, 0, UIntPtr.Zero);
    Spin(sw, gap - 15);
    SetCursorPos(x + dx, y);
    Spin(sw, gap);
    string w2 = At(x + dx, y);
    long real = sw.ElapsedMilliseconds;
    mouse_event(2, 0, 0, 0, UIntPtr.Zero); Thread.Sleep(hold); mouse_event(4, 0, 0, 0, UIntPtr.Zero);
    return w1 + " | " + w2 + " | " + real;
  }
}
'@
function Row($cells) { (@($cells) -join [char]9) | Add-Content "$PfShots\gh318.tsv" -Encoding UTF8 }
function Count($rows, $view, $place, $state, $out) { return @($rows | Where-Object { $c = $_ -split [char]9; $c[0] -eq $view -and $c[1] -eq $place -and $c[2] -eq $state -and (-not $out -or $c[5] -eq $out) }).Count }
$G = "$PfRun\gh318"
Remove-Item -Recurse -Force $G -ErrorAction SilentlyContinue
foreach ($n in 'gh318 资料 a', 'gh318 资料 b', 'gh318 资料 c', 'gh318 资料 d') { New-Item -ItemType Directory -Force "$G\$n" | Out-Null; Set-Content -LiteralPath "$G\$n\inside.txt" 'x' }
[Dc]::Aware()
$dpi = [Dc]::DeskDpi(); $s = $dpi / 96.0
Log "GH318 double-click time $([Dc]::GetDoubleClickTime()) ms, rectangle $([Dc]::GetSystemMetrics(36)) x $([Dc]::GetSystemMetrics(37)) px; the desktop's scale $dpi dpi, the rectangle for it $([Dc]::GetSystemMetricsForDpi(36, $dpi)) x $([Dc]::GetSystemMetricsForDpi(37, $dpi)) px"

if (Get-Variable Explorer -ErrorAction SilentlyContinue) {
  Case 'Windows by itself: a folder icon of the desktop'
  . C:\pf\kit\deskicons.ps1
  if (PfAlive) { PfQuit }
  New-Item -ItemType Directory -Force (Join-Path $PfDesk 'gh318 desk') | Out-Null
  Start-Sleep -Seconds 3
  $org = [DeskIcons]::Origin() -split ','
  $pt = $null
  foreach ($l in [DeskIcons]::List()) { $p = $l -split '\s*\|\s*'; if ($p[0] -like '*gh318 desk') { $pt = @(([int]$org[0] + [int]$p[1] + [int](24 * $s)), ([int]$org[1] + [int]$p[2] + [int](24 * $s))) } }
  Check 'setup: the folder is an icon of Windows'' desktop' ($pt -ne $null) "icons: $(([DeskIcons]::List()) -join ' ; ')"
  foreach ($place in 'icon', 'name') {
    $py = if ($place -eq 'name') { $pt[1] + [int](46 * $s) } else { $pt[1] }
    foreach ($gap in $gaps) { foreach ($dx in $offs) {
      CloseWindows
      [G]::Click(700, 600); Start-Sleep -Milliseconds 700
      $w = [Dc]::Two($pt[0], $py, $gap, $dx, 40)
      $opened = $false
      for ($i = 0; $i -lt 12 -and -not $opened; $i++) { Start-Sleep -Milliseconds 150; $opened = @((New-Object -ComObject Shell.Application).Windows()).Count -gt 0 }
      $edit = (-not $opened) -and [Dc]::DeskEdit()
      if (-not $opened -and -not $edit) { Start-Sleep -Milliseconds 400; $edit = [Dc]::DeskEdit() }
      $out = if ($opened) { 'opened' } elseif ($edit) { 'name box' } else { 'nothing' }
      Row @('explorer', $place, 'unselected', $gap, $dx, $out, $w)
      [G]::Press(0x1B); Start-Sleep -Milliseconds 300
    } }
  }
  CloseWindows
  Remove-Item -Recurse -Force (Join-Path $PfDesk 'gh318 desk') -ErrorAction SilentlyContinue
  $rows = @(Get-Content "$PfShots\gh318.tsv" -Encoding UTF8)
  foreach ($place in 'icon', 'name') { Log "GH318 explorer $place : opened $(Count $rows 'explorer' $place 'unselected' 'opened'), name box $(Count $rows 'explorer' $place 'unselected' 'name box') of $(Count $rows 'explorer' $place 'unselected' $null)" }
  Shot 'gh318-explorer'
  Check 'the tries were made' ($rows.Count -eq 2 * $gaps.Count * $offs.Count) "$($rows.Count) rows"
  return
}

Case "a folder fence in $View view"
PfStart
Start-Sleep -Seconds 3
[void](ClearFences)
Pf fence create --portal $G --rect "300,100,$([int](460 * $s)),$([int](360 * $s))" | Out-Null
Start-Sleep -Seconds 2
$fid = (@(PfJson fence list) | Where-Object { $_.kind -eq 'portal' } | Select-Object -First 1).id
Pf fence set $fid layout $View | Out-Null
Start-Sleep -Seconds 2
$f = FenceGet $fid
$wr = $f.windowRect
$names = @(@(PfJson item list --fence $fid) | ForEach-Object name)
Check 'setup: the fence shows the four folders' ($names.Count -eq 4 -and $wr) "items: $($names -join ', '); window $($wr.x),$($wr.y) $($wr.w)x$($wr.h)"
# The second folder: its icon, its name, the blank part of its row (or its cell's icon and name).
if ($View -eq 'icons') {
  # In the screen's pixels at the desktop's scale: the kit's CellPt counts cells of 80 x 96 px,
  # which is right at 100 % only (at 150 % its name point lay on the icon's lower half, and a
  # slow second click there renames nothing).
  $cols = [math]::Max(1, [math]::Floor($wr.w / (80 * $s))); $pitch = $wr.w / $cols
  $cx = [int]($wr.x + (1 % $cols) * $pitch + $pitch / 2)
  $places = [ordered]@{ icon = @($cx, ($wr.y + [int](76 * $s))); name = @($cx, ($wr.y + [int](116 * $s))) }
} else {
  $ry = $wr.y + [int]((36 + 4 + 28 + 14 + $(if ($View -eq 'details') { 28 } else { 0 })) * $s)
  $places = [ordered]@{ icon = @(($wr.x + [int](18 * $s)), $ry); name = @(($wr.x + [int](70 * $s)), $ry); blank = @(($wr.x + $(if ($View -eq 'details') { [int](215 * $s) } else { $wr.w - [int](60 * $s) })), $ry) }
}
function Inside() { return [bool](@(@(PfJson item list --fence $fid) | Where-Object { $_.name -like 'inside*' }).Count) }
function LogLen() { return @(Get-Content (PfLogPath) -Encoding UTF8 -ErrorAction SilentlyContinue).Count }
Shot "gh318-$View"
if (Get-Variable Rec -ErrorAction SilentlyContinue) {
  . C:\pf\kit\rec.ps1
  $pt = $places['name']
  [G]::Click($wr.x + [int](200 * $s), $wr.y + $wr.h - [int](50 * $s)); Start-Sleep -Milliseconds 600
  [G]::MoveTo($pt[0] + 40, $pt[1] + 30); Start-Sleep -Milliseconds 300
  RecStart "dc-$Rec" -X ($wr.x - 20) -Y ($wr.y - 20) -W ($wr.w + 40) -H ([int](260 * $s)) -Fps 20
  RecMark 'a folder fence in list view'
  Start-Sleep -Milliseconds 900
  RecMark 'a double-click on the name of the second folder, the pointer 3 px on at the second press'
  $w = [Dc]::Two($pt[0], $pt[1], 250, 3, 40)
  Start-Sleep -Milliseconds 1800
  RecMark 'what it did'
  Start-Sleep -Milliseconds 1200
  RecStop
  $box = [bool](@([W]::Tops('PecoFence.Rename')).Count)
  Log "GH318 recorded $($Rec): $(if (Inside) { 'opened' } elseif ($box) { 'name box' } else { 'nothing' })"
  if ($box) { [G]::Press(0x1B); Start-Sleep -Milliseconds 400 }
  if (PfAlive) { PfQuit }
  Remove-Item -Recurse -Force $G -ErrorAction SilentlyContinue
  return
}
$n = 0
foreach ($place in $places.Keys) {
  $pt = $places[$place]
  foreach ($state in 'unselected', 'selected') { foreach ($gap in $gaps) { foreach ($dx in $offs) {
    $n++
    # From the root folder, nothing selected (a click on the fence's empty lower part).
    if (Inside) { Pf fence up $fid | Out-Null; Start-Sleep -Milliseconds 500 }
    [G]::Click($wr.x + [int](200 * $s), $wr.y + $wr.h - [int](50 * $s)); Start-Sleep -Milliseconds 300
    if ($state -eq 'selected') { [G]::Click($places['icon'][0], $places['icon'][1]); Start-Sleep -Milliseconds 1100 } else { Start-Sleep -Milliseconds 700 }
    $from = LogLen
    $w = [Dc]::Two($pt[0], $pt[1], $gap, $dx, 40)
    $box = $false; $in = $false
    for ($i = 0; $i -lt 8 -and -not $box -and -not $in; $i++) { Start-Sleep -Milliseconds 150; $box = [bool](@([W]::Tops('PecoFence.Rename')).Count); if (-not $box) { $in = Inside } }
    $log = @(Get-Content (PfLogPath) -Encoding UTF8 -ErrorAction SilentlyContinue | Select-Object -Skip $from)
    $second = @($log | Where-Object { $_ -match 'second click on the selected icon' }).Count
    $out = if ($in) { 'opened' } elseif ($box) { 'name box' } else { 'nothing' }
    Row @($View, $place, $state, $gap, $dx, $out, $w, "second-click lines $second")
    if ($box) { [G]::Press(0x1B); Start-Sleep -Milliseconds 400 }
  } } }
}
if (Inside) { Pf fence up $fid | Out-Null }
$rows = @(Get-Content "$PfShots\gh318.tsv" -Encoding UTF8)
if (Get-Variable Want -ErrorAction SilentlyContinue) {
  $time = [Dc]::GetDoubleClickTime(); $far = [math]::Max([Dc]::GetSystemMetrics(68), [int][math]::Round(4 * $s))
  foreach ($place in $places.Keys) {
    $bad = @(); $all = 0
    foreach ($r in $rows) {
      $c = $r -split [char]9
      if ($c[1] -ne $place) { continue }
      $all++
      $want = if ([int]$c[3] -lt $time - 40) { if ([int]$c[4] -le $far) { 'opened' } else { 'nothing' } } elseif ($place -eq 'name') { 'name box' } else { 'nothing' }
      if ($c[5] -ne $want) { $bad += "$($c[2]) $($c[3]) ms $($c[4]) px: $($c[5]), wanted $want" }
    }
    Check "$View, on the $($place): two presses within the double-click time and $far px open the folder, farther apart they do nothing, a slow second click $(if ($place -eq 'name') { 'renames' } else { 'does nothing' })" ($bad.Count -eq 0 -and $all -gt 0) "$($bad.Count) of $all not so: $(($bad | Select-Object -First 6) -join ' ; ')"
  }
}
Check 'the tries were made' ($rows.Count -eq $n -and $n -gt 0) "$($rows.Count) rows of $n"
foreach ($place in $places.Keys) { foreach ($state in 'unselected', 'selected') {
  Log "GH318 $View $place $state : opened $(Count $rows $View $place $state 'opened'), name box $(Count $rows $View $place $state 'name box'), nothing $(Count $rows $View $place $state 'nothing') of $(Count $rows $View $place $state $null)"
} }

Case 'cleanup'
if (PfAlive) { PfQuit }
Remove-Item -Recurse -Force $G -ErrorAction SilentlyContinue
