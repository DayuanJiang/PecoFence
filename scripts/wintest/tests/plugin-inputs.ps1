# 插件的轻量层, the inputs of a light plugin's view (PecoFence 0.5.7). It grows with the inputs.
# With the kit's test plugin assets/plugin-inputs/inputs:
#   a drop-down (input type "select"): a click opens its choices as a menu under the field, the
#   plugin's new views are shown while the menu is open, a choice goes to the plugin as
#   change {id, value} and shows in the field, a choice that cannot be chosen takes nothing, Esc
#   chooses nothing, a drop-down inside a container, the menu in dark mode;
#   a box's text while the user types (the event "input"): typing faster than a handler of 30 ms
#   does not stop the plugin and the last text arrives, the box stays open with its text over
#   the plugin's new views, a paste, Enter right after a key (input, then text);
#   autofocus: a box that a click brings into the view opens by itself, it does not open again
#   after the user closed it, and a box that a timer brings does not open.
#   run.sh --bin target/wintest-bin-debug [--var Scale=150] tests/plugin-inputs.ps1
$Assets = 'C:\pf\kit\assets\plugin-inputs'
if (-not "$Scale") { $Scale = '100' }
$K = [double]$Scale / 100.0

function WaitOut([string]$fid, $pattern, $sec = 8) {
  for ($n = 0; $n -lt $sec * 5; $n++) { if ((FenceOut $fid) -match $pattern) { return $true }; Start-Sleep -Milliseconds 200 }
  return $false
}
function Ev([string]$fid) { return @((FenceOut $fid) -split "`n" | Where-Object { $_ -like 'event:*' })[0] }
function Count([string]$fid, [string]$name) { if ((Ev $fid) -match "\b$name=(\d+)") { return [int]$Matches[1] }; return -1 }
function CellRects($w) {
  $v = DumpVal $w 'script_cells'
  if (-not $v -or $v -eq '-') { return @() }
  return @($v -split ';' | ForEach-Object { $pair = $_ -split ':'; $n = $pair[1] -split ','
    [pscustomobject]@{ i = [int]$pair[0]; l = [double]$n[0]; t = [double]$n[1]; r = [double]$n[2]; b = [double]$n[3] } })
}
function Hit($row, $cell = 0) { $w = DumpOf 'Inputs' 5; return @(CellRects $w | Where-Object { $_.i -eq $row * 100 + $cell }) | Select-Object -First 1 }
# Waits until the plugin's line of what it got last (one line, without the rows after it) matches.
function WaitEv([string]$fid, $pattern, $sec = 8) {
  for ($n = 0; $n -lt $sec * 5; $n++) { if ("$(Ev $fid)".TrimEnd() -match $pattern) { return $true }; Start-Sleep -Milliseconds 200 }
  return $false
}
function ClickAt($r) { $p = Mid $r; [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 400; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 600 }
function Mid($r) {
  $w = DumpOf 'Inputs' 5
  return @([int]($w.l + [double](DumpVal $w 'content_x') + ($r.l + $r.r) / 2 * $K), [int]($w.t + [double](DumpVal $w 'content_y') + ($r.t + $r.b) / 2 * $K))
}
# A click on the field of row row: its menu (Windows' popup menu window), or zero.
function OpenMenu($row) {
  $p = Mid (Hit $row)
  [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 400
  [G]::Click($p[0], $p[1])
  return (WaitWin '#32768' 5)
}
# A click on entry number of count in the open menu (its entries are equally tall).
function ClickEntry($menu, [int]$number, [int]$count) {
  $r = Rect $menu
  $x = [int](($r.L + $r.R) / 2); $y = [int]($r.T + ($r.B - $r.T) * ($number - 0.5) / $count)
  [G]::MoveTo($x, $y); Start-Sleep -Milliseconds 300
  [G]::Click($x, $y); Start-Sleep -Milliseconds 700
}

Case 'setup'
CloseWindows
PfPlacePlugin "$Assets\inputs" 'inputs'
PfStart -Lang en -Script (DumpScript 400 30 3000) -LogLevel 'pecofence=debug'
Pf settings set tools.enabled true | Out-Null
Pf settings set theme light | Out-Null
ClearFences | Out-Null
$script:D = PfPluginFence 'Inputs' "60,20,$([int](420 * $K)),$([int](340 * $K))" 'inputs'
Check 'the test plugin runs and its view shows' (WaitOut $script:D 'event: - \| to=ja in=a' 15) (Ev $script:D)
ParkMouse; Start-Sleep -Seconds 1
Check 'the two drop-downs are drawn: one at top level, one inside the card' ((Hit 1) -and (Hit 4) -and (Hit 4).l -gt (Hit 1).l + 40 -and (Hit 4).t -gt (Hit 1).b) (DumpVal (DumpOf 'Inputs' 5) 'script_cells')
$r = (FenceGet $script:D).windowRect
(Crop 'drop-downs' ($r.x - 8) ($r.y - 8) ($r.w + 16) ($r.h + 16)).Dispose()

Case 'a drop-down: its menu, a choice, Esc'
$menu = OpenMenu 1
$field = Mid (Hit 1); $m = if ($menu -ne [IntPtr]::Zero) { Rect $menu } else { $null }
Check 'a click on the field opens its choices as a menu under it' ($m -and $m.T -ge $field[1] -and $m.T -le $field[1] + [int](30 * $K) -and [math]::Abs($m.L - (Mid (Hit 1))[0]) -lt [int](230 * $K)) "menu $($m.L),$($m.T),$($m.R),$($m.B); the field's middle $($field[0]),$($field[1])"
$n = Count $script:D 'n'
Start-Sleep -Milliseconds 2600
$open = @([W]::Tops('#32768')).Count -gt 0
Check 'the plugin''s new views are shown while the menu is open' ($open -and (Count $script:D 'n') -ge $n + 2) "n $n -> $(Count $script:D 'n'); the menu is open: $open"
if ($m) { Shot 'menu-light' }
ClickEntry $menu 4 4
Check 'the fourth choice: the plugin gets change with the drop-down''s id and the value, and the menu is gone' ((WaitOut $script:D 'event: change to=fr \| to=fr') -and (WaitGoneWin '#32768' 3)) (Ev $script:D)
$menu = OpenMenu 1
ClickEntry $menu 3 4
$still = @([W]::Tops('#32768')).Count -gt 0
[G]::Press(0x1B); Start-Sleep -Milliseconds 600
Check 'a click on the choice that cannot be chosen takes nothing, and Esc closes the menu without a choice' ($still -and (WaitGoneWin '#32768' 3) -and (Ev $script:D) -match 'event: change to=fr \| to=fr') "$(Ev $script:D); the menu stayed open: $still"
Check 'the log says so' ([bool](PfWaitLog 'its drop-down closed without a choice' 3)) ''

Case 'a drop-down inside a container'
$menu = OpenMenu 4
ClickEntry $menu 2 2
Check 'the second choice of the drop-down in the card' (WaitOut $script:D 'event: change in=b \| to=fr in=b') (Ev $script:D)

Case 'the menu in dark mode'
Pf settings set theme dark | Out-Null; Start-Sleep -Seconds 2
$menu = OpenMenu 1
$m = if ($menu -ne [IntPtr]::Zero) { Rect $menu } else { $null }
$dark = $false
if ($m) {
  $b = [Px]::Grab($m.L + 4, $m.T + 4, 6, 6); $c = $b.GetPixel(1, 1); $b.Dispose()
  $dark = ($c.R + $c.G + $c.B) -lt 300
  Shot 'menu-dark'
}
[G]::Press(0x1B); Start-Sleep -Milliseconds 600
Check 'the menu is dark, as PecoFence''s menus' $dark "its corner pixel: $($c.R),$($c.G),$($c.B)"
Pf settings set theme light | Out-Null; Start-Sleep -Seconds 2

Case 'a box''s text while the user types'
ClickAt (Hit 5)
$ed = WaitWin 'PecoFence.Rename' 5
$n = Count $script:D 'n'
[G]::Type('hello world 12345'); Start-Sleep -Milliseconds 300
$whole = WaitEv $script:D ' q=hello world 12345$' 10
$stops = @(Get-Content (PfLogPath) | Where-Object { $_ -match 'plugin stopped by PecoFence' }).Count
Check '17 characters typed against a handler of 30 ms: the plugin is not stopped and hears the whole text' ($ed -ne [IntPtr]::Zero -and $whole -and $stops -eq 0 -and (Count $script:D 'inputs') -ge 1) "$(Ev $script:D); stops in the log: $stops"
Start-Sleep -Milliseconds 2200
$open = @([W]::Tops('PecoFence.Rename')).Count -gt 0
[G]::Type('!'); Start-Sleep -Milliseconds 300
Check 'the box stays open with its text while the plugin shows new views' ($open -and (Count $script:D 'n') -ge $n + 2 -and (WaitEv $script:D ' q=hello world 12345!$' 8)) "$(Ev $script:D); n was $n; the box is open: $open"
Set-Clipboard -Value ' PASTED'
[G]::KeyDown(0x11); [G]::Press(0x56); [G]::KeyUp(0x11); Start-Sleep -Milliseconds 300
Check 'a paste is heard too' (WaitEv $script:D ' q=hello world 12345! PASTED$' 8) (Ev $script:D)
[G]::Type('z'); [G]::Press(0x0D); Start-Sleep -Milliseconds 800
Check 'Enter right after a key: the typed text, then the box''s text' ((WaitEv $script:D 'event: text q \|.* q=hello world 12345! PASTEDz -and (WaitGoneWin 'PecoFence.Rename' 3)) (Ev $script:D)

Case 'autofocus: a box that the user''s action brings into the view opens'
ClickAt (Hit 6 0)
$ed = WaitWin 'PecoFence.Rename' 5
$box = Hit 7; $e = if ($ed -ne [IntPtr]::Zero) { Rect $ed } else { $null }
$bp = if ($box) { Mid $box } else { @(0, 0) }
Check 'a click on Add brings a box with autofocus: its editor opens over it by itself' ($e -and $box -and $bp[0] -gt $e.L -and $bp[0] -lt $e.R -and $bp[1] -gt $e.T - 4 -and $bp[1] -lt $e.B + 4) "$(Ev $script:D); editor $($e.L),$($e.T),$($e.R),$($e.B); the box's middle $($bp[0]),$($bp[1])"
[G]::Press(0x1B); Start-Sleep -Milliseconds 600
$n = Count $script:D 'n'
Start-Sleep -Milliseconds 2600
Check 'closed with Esc, it does not open again while the views that follow keep autofocus' ((Count $script:D 'n') -ge $n + 2 -and @([W]::Tops('PecoFence.Rename')).Count -eq 0) "n $n -> $(Count $script:D 'n')"
ClickAt (Hit 6 2)
ClickAt (Hit 6 1)
$came = WaitOut $script:D 'event: timer ' 6
Start-Sleep -Milliseconds 1500
Check 'a box with autofocus that a timer brings does not open' ($came -and (Hit 7) -and @([W]::Tops('PecoFence.Rename')).Count -eq 0) (Ev $script:D)
Check 'no errors in the log' (@(PfLogErrors).Count -eq 0) ((PfLogErrors) -join ' | ')
 8) -and (WaitGoneWin 'PecoFence.Rename' 3)) (Ev $script:D)

Case 'autofocus: a box that the user''s action brings into the view opens'
ClickAt (Hit 6 0)
$ed = WaitWin 'PecoFence.Rename' 5
$box = Hit 7; $e = if ($ed -ne [IntPtr]::Zero) { Rect $ed } else { $null }
$bp = if ($box) { Mid $box } else { @(0, 0) }
Check 'a click on Add brings a box with autofocus: its editor opens over it by itself' ($e -and $box -and $bp[0] -gt $e.L -and $bp[0] -lt $e.R -and $bp[1] -gt $e.T - 4 -and $bp[1] -lt $e.B + 4) "$(Ev $script:D); editor $($e.L),$($e.T),$($e.R),$($e.B); the box's middle $($bp[0]),$($bp[1])"
[G]::Press(0x1B); Start-Sleep -Milliseconds 600
$n = Count $script:D 'n'
Start-Sleep -Milliseconds 2600
Check 'closed with Esc, it does not open again while the views that follow keep autofocus' ((Count $script:D 'n') -ge $n + 2 -and @([W]::Tops('PecoFence.Rename')).Count -eq 0) "n $n -> $(Count $script:D 'n')"
ClickAt (Hit 6 2)
ClickAt (Hit 6 1)
$came = WaitOut $script:D 'event: timer ' 6
Start-Sleep -Milliseconds 1500
Check 'a box with autofocus that a timer brings does not open' ($came -and (Hit 7) -and @([W]::Tops('PecoFence.Rename')).Count -eq 0) (Ev $script:D)
Check 'no errors in the log' (@(PfLogErrors).Count -eq 0) ((PfLogErrors) -join ' | ')
