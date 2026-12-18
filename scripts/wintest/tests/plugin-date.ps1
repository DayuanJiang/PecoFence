# 插件的轻量层: the flyouts of a light plugin's date and time inputs (PecoFence 0.5.7). A click on
# a date opens a calendar that PecoFence draws after WinUI's CalendarDatePicker, a click on a time
# its columns after WinUI's TimePicker, in a window of their own (class PecoFence.Flyout). With
# the kit's test plugin assets/plugin-date/pickdates. The test script's dump names the open
# flyout: its window, its state and where its parts stand.
#   date:    opening and its place, a day by the pointer and by the keys, the views by the header,
#            by Ctrl and by a choice, the arrows, the wheel, min and max, the button that takes
#            the value away, a field without a value, what closing sends (Esc, a press outside,
#            the chosen day: nothing)
#   time:    the columns by the region's clock, the keys, typed digits, the pointer, a column's
#            arrow buttons and their repeat, the wheel, the tick and the cross, Alt
#   open:    what happens while a flyout is open: new views, the input moved, removed, retyped,
#            without its id, a value that the plugin supplied, a restart held, a text box open
#            at the click, another window in front, a display change, Peek, the input method,
#            Windows' picker for a screen reader, the end of the session
#   regions: en-US, zh-CN, ja-JP, th-TH (Buddhist years), the user's own first day and clock
#   places:  a field at the screen's bottom and right edges, the largest text size
#   ime:     (only with --var Part=ime) Microsoft Pinyin in Chinese mode: a letter in the time
#            flyout starts no word
#   run.sh --bin target/wintest-bin-debug [--var Scale=150] [--var Part=date] tests/plugin-date.ps1
$Assets = 'C:\pf\kit\assets\plugin-date'
if (-not "$Part") { $Part = 'all' }
if (-not "$Scale") { $Scale = '100' }
$K = [double]$Scale / 100.0
$NL = [char]10

function Ev([string]$fid) { return @((FenceOut $fid) -split $NL | Where-Object { $_ -like 'event:*' })[0] }
function Count([string]$fid, [string]$name) { if ((Ev $fid) -match "\b$name=(\d+)") { return [int]$Matches[1] }; return -1 }
function WaitEv([string]$fid, $pattern, $sec = 8) {
  for ($n = 0; $n -lt $sec * 5; $n++) { if ("$(Ev $fid)".TrimEnd() -match $pattern) { return $true }; Start-Sleep -Milliseconds 200 }
  return $false
}
# The areas of the view's inputs and rows with an id, in DIPs of the content: row * 100 + cell.
function Cells($title) {
  $w = DumpOf $title 5
  $v = DumpVal $w 'script_cells'
  if (-not $v -or $v -eq '-') { return @() }
  return @($v -split ';' | ForEach-Object { $pair = $_ -split ':'; $n = $pair[1] -split ','
    [pscustomobject]@{ i = [int]$pair[0]; l = [double]$n[0]; t = [double]$n[1]; r = [double]$n[2]; b = [double]$n[3] } })
}
# The screen point of row row's field (cell cell), fx across it.
function RowPt($title, [int]$row, $fx = 0.5, [int]$cell = 0) {
  $w = DumpOf $title 5
  $c = @(Cells $title | Where-Object { $_.i -eq $row * 100 + $cell }) | Select-Object -First 1
  if (-not $c) { throw "no row $row in $title" }
  return @([int]($w.l + [double](DumpVal $w 'content_x') + ($c.l + ($c.r - $c.l) * $fx) * $K), [int]($w.t + [double](DumpVal $w 'content_y') + ($c.t + $c.b) / 2 * $K))
}
function ClickPt($p, $ms = 500) { [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 350; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds $ms }
# The open flyout as the test dump writes it next: its window (L, T, R, B on the screen) and
# its state's fields by name; null when no dump names one in time.
function Fly($sec = 4) {
  $p = PfLogPath
  $fs = [IO.File]::Open($p, 'Open', 'Read', 'ReadWrite'); $start = $fs.Length; $fs.Close()
  $deadline = (Get-Date).AddSeconds($sec)
  while ((Get-Date) -lt $deadline) {
    Start-Sleep -Milliseconds 150
    $fs = [IO.File]::Open($p, 'Open', 'Read', 'ReadWrite'); $fs.Position = $start
    $sr = New-Object IO.StreamReader($fs, [Text.Encoding]::UTF8); $buf = $sr.ReadToEnd(); $sr.Close()
    $m = [regex]::Matches($buf, '\] flyout rect=\((-?\d+),(-?\d+),(-?\d+),(-?\d+)\) ([^\r\n]*)')
    if ($m.Count -gt 0) {
      $g = $m[$m.Count - 1].Groups
      $o = @{ L = [int]$g[1].Value; T = [int]$g[2].Value; R = [int]$g[3].Value; B = [int]$g[4].Value; raw = $g[5].Value }
      foreach ($kv in $g[5].Value -split ' ') { $i = $kv.IndexOf('='); if ($i -gt 0) { $o[$kv.Substring(0, $i)] = $kv.Substring($i + 1) } }
      return $o
    }
  }
  return $null
}
# A click on row row's field: the flyout's window, or zero.
function OpenFly($title, [int]$row) { ClickPt (RowPt $title $row) 300; return (WaitWin 'PecoFence.Flyout' 5) }
function FlyGone($sec = 3) { return (WaitGoneWin 'PecoFence.Flyout' $sec) }
# The screen point of a named part of the flyout (header, prev, next, clear, accept, dismiss).
function PartPt($f, [string]$name) { $xy = $f[$name] -split ','; return @(($f.L + [int]$xy[0]), ($f.T + [int]$xy[1])) }
# The screen point of a day of the month view, and of place i of a year or decade view.
function DayPt($f, [string]$day) {
  $n = ([datetime]$day - [datetime]$f.from).Days
  $xy = $f.cell0 -split ','
  return @(($f.L + [int]$xy[0] + ($n % 7) * [int]$f.right), ($f.T + [int]$xy[1] + [math]::Floor($n / 7) * [int]$f.down))
}
function PlacePt($f, [int]$i) {
  $xy = $f.cell0 -split ','
  return @(($f.L + [int]$xy[0] + ($i % 4) * [int]$f.right), ($f.T + [int]$xy[1] + [math]::Floor($i / 4) * [int]$f.down))
}
# The screen point of the item rows under the chosen one of a time column (hour, minute, period).
function ItemPt($f, [string]$column, [int]$rows = 0) {
  $c = @($f.columns -split ';' | Where-Object { $_ -like "$column@*" })[0]
  $xy = ($c -split '@')[1] -split ','
  return @(($f.L + [int]$xy[0]), ($f.T + [int]$xy[1] + $rows * [int]$f.row))
}

function Info($name, $detail) { Check $name $true $detail }
function Does([string]$name) { return ($Part -eq 'all' -or $Part -eq $name) }
# The room round a flyout in its window for its shadow (24 DIPs).
$Room = [int][math]::Round(24 * $K)
# Row row's field on the screen: L, T, R, B.
function FieldRect($title, [int]$row) {
  $w = DumpOf $title 5
  $c = @(Cells $title | Where-Object { $_.i -eq $row * 100 }) | Select-Object -First 1
  $x = $w.l + [double](DumpVal $w 'content_x'); $y = $w.t + [double](DumpVal $w 'content_y')
  return [pscustomobject]@{ L = [int]($x + $c.l * $K); T = [int]($y + $c.t * $K); R = [int]($x + $c.r * $K); B = [int]($y + $c.b * $K) }
}
# A point of the bare desktop, right of the fence and of every flyout.
function Outside() { $r = (FenceGet $script:Dt).windowRect; return @(($r.x + $r.w + [int](420 * $K)), ($r.y + 30)) }
function Near($a, $b, $by = 2) { return ([math]::Abs($a - $b) -le $by) }
function Tap($p, $ms = 500) { ClickPt $p $ms }
function Key([int]$vk, $ms = 250) { [G]::Press($vk); Start-Sleep -Milliseconds $ms }
function Wheel([int]$delta) { [G]::mouse_event(0x0800, 0, 0, [uint32]([int64]$delta -band 0xFFFFFFFFL), [UIntPtr]::Zero); Start-Sleep -Milliseconds 250 }
function Heard() { return (Count $script:Dt 'ev') }
function CloseFly() { [G]::Press(0x1B); Start-Sleep -Milliseconds 400; return (FlyGone 3) }
# The plugin starts again: its values are the first ones.
function Fresh() {
  Pf fence refresh $script:Dt | Out-Null
  if (-not (WaitEv $script:Dt 'event: - \| due=\[2026-12-24\] free=\[\] ranged=\[2026-12-15\].* mode= ' 15)) { Check 'the plugin started again' $false (Ev $script:Dt) }
  Start-Sleep -Milliseconds 600
}
# PecoFence started in a region (and with the user's own settings of it), with the Dates fence.
function StartIn([string]$culture, $own = @{}, [string]$rect = '') {
  if (PfAlive) { PfQuit }
  Set-Culture $culture
  foreach ($name in $own.Keys) { Set-ItemProperty 'HKCU:\Control Panel\International' -Name $name -Value $own[$name] }
  PfStart -Lang en -Script (DumpScript 400 40 3000) -LogLevel 'pecofence=debug'
  Pf settings set tools.enabled true | Out-Null
  # The boxes of this file are the popup's, the small window with Windows' edit control that the
  # setting tools.ownEditor off brings back (it is on by default since 0.5.7): the box typed in on
  # the fence itself is plugin-editor.ps1's and plugin-editor-keys.ps1's.
  Pf settings set tools.ownEditor false | Out-Null
  Pf settings set theme light | Out-Null
  ClearFences | Out-Null
  ParkMouse
  if (-not $rect) { $rect = "60,40,$([int](400 * $K)),$([int](400 * $K))" }
  $script:Dt = PfPluginFence 'Dates' $rect 'pickdates'
  $ok = WaitEv $script:Dt 'event: - \| due=\[2026-12-24\]' 15
  Start-Sleep -Seconds 2
  return $ok
}

Case 'setup'
CloseWindows
PfPlacePlugin "$Assets\pickdates" 'pickdates'
Check 'the test plugin runs and its view shows (en-US)' (StartIn 'en-US') (Ev $script:Dt)
$Today = (Get-Date).ToString('yyyy-MM-dd')

if (Does 'date') {
Case 'a date: the flyout opens under its field on its value'
$fr = FieldRect 'Dates' 1
$h = OpenFly 'Dates' 1
$f = Fly
Check 'a click on the date opens the flyout: the month of its value, the value chosen, the keys on it, Sunday first' ($h -ne [IntPtr]::Zero -and $f -and $f.kind -eq 'date' -and $f.view -eq 'Month' -and $f.chosen -eq '2026-12-24' -and $f.focus -eq '2026-12-24' -and $f.from -eq '2026-11-29' -and $f.keys -eq 'False' -and $f.today -eq $Today) "$($f.raw)"
Check 'it stands under its field, their left edges in line, 2 px apart' ($f -and (Near ($f.L + $Room) $fr.L) -and (Near ($f.T + $Room) ($fr.B + 2))) "flyout $($f.L + $Room),$($f.T + $Room); field $($fr.L),$($fr.T),$($fr.R),$($fr.B)"
$views = Count $script:Dt 'n'; Start-Sleep -Milliseconds 2600
Check 'the plugin shows new views while it is open, and PecoFence answers the command line' ((Count $script:Dt 'n') -ge $views + 2 -and (FlyGone 1) -eq $false) "views $views -> $(Count $script:Dt 'n')"
$heard = Heard
Tap (DayPt $f '2026-12-25')
Check 'a click on a day closes it and sends change with the day, text and value alike' ((FlyGone 3) -and (WaitEv $script:Dt 'event: change due \[2026-12-25\] \|') -and (Heard) -eq $heard + 1) (Ev $script:Dt)
$h = OpenFly 'Dates' 1; $f = Fly; $heard = Heard
Tap (DayPt $f '2026-12-25')
Check 'a click on the chosen day closes it and sends nothing' ($f.chosen -eq '2026-12-25' -and (FlyGone 3) -and (Heard) -eq $heard) (Ev $script:Dt)
$h = OpenFly 'Dates' 1; $f = Fly
Tap (DayPt $f '2027-01-02')
Check 'a day of the neighbouring month is chosen as any day' ((FlyGone 3) -and (WaitEv $script:Dt 'event: change due \[2027-01-02\] ')) (Ev $script:Dt)

Case 'a date: what is no click, and leaving'
Fresh
$h = OpenFly 'Dates' 1; $f = Fly; $heard = Heard
$a = DayPt $f '2026-12-08'; $b = DayPt $f '2026-12-10'
[G]::MoveTo($a[0], $a[1]); Start-Sleep -Milliseconds 300; MDown; Start-Sleep -Milliseconds 150; [G]::MoveTo($b[0], $b[1]); Start-Sleep -Milliseconds 200; MUp; Start-Sleep -Milliseconds 500
Check 'a press on one day and a release on another does nothing' ((FlyGone 1) -eq $false -and (Heard) -eq $heard) (Ev $script:Dt)
[G]::MoveTo($a[0] - 12, $a[1] - 12); Start-Sleep -Milliseconds 300; MDown; Start-Sleep -Milliseconds 150; [G]::MoveTo($a[0] + 12, $a[1] + 12); Start-Sleep -Milliseconds 200; MUp; Start-Sleep -Milliseconds 500
Check 'a swipe inside one day is no tap' ((FlyGone 1) -eq $false -and (Heard) -eq $heard) (Ev $script:Dt)
[G]::MoveTo($a[0], $a[1]); Start-Sleep -Milliseconds 300; [G]::mouse_event(8, 0, 0, 0, [UIntPtr]::Zero); [G]::mouse_event(16, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 500
Check 'the right button inside does nothing' ((FlyGone 1) -eq $false -and (Heard) -eq $heard) (Ev $script:Dt)
Key 0x35; Key 0x41; Key 0x12
$g = Fly
Check 'digits, letters and a lone Alt do nothing' ($g -and $g.focus -eq '2026-12-24' -and $g.view -eq 'Month' -and (Heard) -eq $heard) "$($g.raw)"
Tap (Outside)
Check 'a press outside closes it and sends nothing' ((FlyGone 3) -and (Heard) -eq $heard) (Ev $script:Dt)
$h = OpenFly 'Dates' 1
Tap (RowPt 'Dates' 1)
Check 'a click on its field while it is open closes it and it stays closed' ((FlyGone 3) -and (WaitWin 'PecoFence.Flyout' 1) -eq [IntPtr]::Zero -and (Heard) -eq $heard) (Ev $script:Dt)
$h = OpenFly 'Dates' 1
Check 'Esc closes it and sends nothing' ((CloseFly) -and (Heard) -eq $heard) (Ev $script:Dt)

Case 'a date: the keys'
Fresh
$h = OpenFly 'Dates' 1
# Each key and the day the keys stand on after it.
$walk = @(@(0x27, '2026-12-25'), @(0x28, '2027-01-01'), @(0x25, '2026-12-31'), @(0x26, '2026-12-24'), @(0x24, '2026-12-01'), @(0x23, '2026-12-31'), @(0x22, '2027-01-31'), @(0x22, '2027-02-28'), @(0x21, '2027-01-28'), @(0x21, '2026-12-28'))
$bad = @()
foreach ($step in $walk) { Key $step[0]; $g = Fly; if (-not $g -or $g.focus -ne $step[1] -or $g.keys -ne 'True') { $bad += "key $('{0:x}' -f $step[0]): $($g.focus), wanted $($step[1])" } }
Check 'Right, Down, Left, Up, Home, End, Page Down twice, Page Up twice: the keys'' day, and the month shown follows it' ($bad.Count -eq 0) ($bad -join '; ')
Chord 0x11 0x26; $y = Fly; Key 0x27; $y2 = Fly
Chord 0x11 0x26; $d = Fly; Key 0x28; $d2 = Fly
Check 'Ctrl+Up: the year view, Right a month on; Ctrl+Up: the decade view, Down four years on' ($y.view -eq 'Year' -and $y2.focus -eq '2027-01-28' -and $d.view -eq 'Decade' -and $d2.focus -eq '2031-01-28') "$($y.view) $($y2.focus) $($d.view) $($d2.focus)"
Chord 0x11 0x26; $d3 = Fly; Key 0x0D; $y3 = Fly; Key 0x20; $m3 = Fly
Check 'Ctrl+Up does nothing more in the decade view; Enter on a year: the year view; Space on a month: the month view' ($d3.view -eq 'Decade' -and $y3.view -eq 'Year' -and $m3.view -eq 'Month' -and $m3.focus -eq '2031-01-28') "$($d3.view) $($y3.view) $($m3.view) $($m3.focus)"
Chord 0x11 0x26; Chord 0x11 0x28; $m4 = Fly
Key 0x0D
Check 'Ctrl+Down goes back to the month view; Enter on a day sends it' ($m4.view -eq 'Month' -and (FlyGone 3) -and (WaitEv $script:Dt 'event: change due \[2031-01-28\] ')) (Ev $script:Dt)
$h = OpenFly 'Dates' 1; Key 0x25; Key 0x20
Check 'Space on a day sends it' ((FlyGone 3) -and (WaitEv $script:Dt 'event: change due \[2031-01-27\] ')) (Ev $script:Dt)

Case 'a date: the header, the arrows and the wheel'
Fresh
$h = OpenFly 'Dates' 1; $f = Fly
Tap (PartPt $f 'header'); $y = Fly; Tap (PartPt $y 'header'); $d = Fly; Tap (PartPt $d 'header'); $d2 = Fly
Check 'a click on the header: the year view, the decade view, and nothing more there' ($y.view -eq 'Year' -and $d.view -eq 'Decade' -and $d2.view -eq 'Decade') "$($y.view) $($d.view) $($d2.view)"
Tap (PlacePt $d2 8); $y2 = Fly; Tap (PlacePt $y2 1); $m = Fly
Check 'a click on a year, then on a month: the month view of it with the keys'' day kept' ($y2.view -eq 'Year' -and $y2.focus -eq '2028-12-24' -and $m.view -eq 'Month' -and $m.focus -eq '2028-02-24') "$($y2.focus) $($m.view) $($m.focus)"
Tap (PartPt $m 'prev'); $p1 = Fly; Tap (PartPt $m 'next'); Tap (PartPt $m 'next'); $p2 = Fly
Check 'the arrows: a month back, two months on' ($p1.focus -eq '2028-01-24' -and $p2.focus -eq '2028-03-24') "$($p1.focus) $($p2.focus)"
$p = DayPt $p2 '2028-03-15'; [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 300
Wheel 120; $w1 = Fly; Wheel -120; Wheel -120; $w2 = Fly
foreach ($n in 1..4) { Wheel 30 }; $w3 = Fly
Check 'the wheel: away from the user a month back, towards the user a month on, and four deltas of 30 are one step' ($w1.focus -eq '2028-02-24' -and $w2.focus -eq '2028-04-24' -and $w3.focus -eq '2028-03-24') "$($w1.focus) $($w2.focus) $($w3.focus)"
$heard = Heard
Check 'Esc sends nothing after all of it' ((CloseFly) -and (Heard) -eq $heard) (Ev $script:Dt)

Case 'a date: min and max'
Fresh
$h = OpenFly 'Dates' 3; $f = Fly; $heard = Heard
Check 'the field with min and max opens on its value; the arrow back is off, the arrow on is on' ($f.chosen -eq '2026-12-15' -and $f.back -eq 'False' -and $f.on -eq 'True') "$($f.raw)"
# A day outside the range is not drawn, as WinUI's calendar shows none before MinDate: its place is the
# flyout's ground, one colour. (The pointer is parked first: a day under it has a plate.)
[G]::MoveTo($f.L + 8, $f.T + 8); Start-Sleep -Milliseconds 500
$ink = @('2026-12-09', '2026-12-10') | ForEach-Object {
  $at = DayPt $f $_; $e = [int](10 * $K); $b = [Px]::Grab($at[0] - $e, $at[1] - $e, 2 * $e, 2 * $e); $px = [Px]::Pixels($b); $b.Dispose()
  @($px | Where-Object { $_ -ne $px[0] }).Count
}
Check 'the day before min is not drawn; min itself is' ($ink[0] -eq 0 -and $ink[1] -gt 0) "pixels that differ from the ground at 12-09: $($ink[0]), at 12-10: $($ink[1])"
Tap (DayPt $f '2026-12-09'); Tap (PartPt $f 'prev'); $g = Fly
Check 'a click on a day before min and on the arrow that is off do nothing' ((FlyGone 1) -eq $false -and $g.focus -eq '2026-12-15' -and (Heard) -eq $heard) "$($g.raw)"
Key 0x24; $k1 = Fly; Key 0x21; $k2 = Fly; Key 0x25; $k3 = Fly
Check 'Home, Page Up and Left stop at min' ($k1.focus -eq '2026-12-10' -and $k2.focus -eq '2026-12-10' -and $k3.focus -eq '2026-12-10') "$($k1.focus) $($k2.focus) $($k3.focus)"
Tap (PartPt $f 'next'); $n1 = Fly; Key 0x23; Key 0x27; $n2 = Fly
Check 'the arrow on shows January with the keys on max; End and Right stay there; the arrow on is off now' ($n1.focus -eq '2027-01-05' -and $n1.on -eq 'False' -and $n1.back -eq 'True' -and $n2.focus -eq '2027-01-05') "$($n1.raw)"
Tap (DayPt $n1 '2027-01-06'); $still = (FlyGone 1) -eq $false
Tap (DayPt $n1 '2027-01-05')
Check 'a day after max takes nothing; max itself is sent' ($still -and (FlyGone 3) -and (WaitEv $script:Dt 'event: change ranged \[2027-01-05\] ') -and (Heard) -eq $heard + 1) (Ev $script:Dt)

Case 'a date: the button that takes the value away, and a field without a value'
Fresh
$h = OpenFly 'Dates' 1; $f = Fly
Key 0x09; $t1 = Fly; Key 0x09; $t2 = Fly; Key 0x09; Key 0x27; $t3 = Fly
Check 'Tab puts the keys on the clear button, Tab again back on the grid, and an arrow key too' ($f.clear -ne '-' -and $t1.on_clear -eq 'True' -and $t2.on_clear -eq 'False' -and $t3.on_clear -eq 'False' -and $t3.focus -eq '2026-12-25') "$($t1.on_clear) $($t2.on_clear) $($t3.raw)"
Key 0x09; Key 0x0D
Check 'Tab and Enter: no date, change with the empty value' ((FlyGone 3) -and (WaitEv $script:Dt 'event: change due \[\] ')) (Ev $script:Dt)
$h = OpenFly 'Dates' 1; $f = Fly; $heard = Heard
Key 0x09; $t4 = Fly
Check 'the field without a value opens on today''s month with nothing chosen and without the button; Tab does nothing' ($f.chosen -eq '-' -and $f.clear -eq '-' -and $f.focus -eq $Today -and $t4.on_clear -eq 'False') "$($f.raw)"
Key 0x0D
Check 'Enter takes the keys'' day: today' ((FlyGone 3) -and (WaitEv $script:Dt "event: change due \[$Today\] ")) (Ev $script:Dt)
$h = OpenFly 'Dates' 1; $f = Fly
Tap (PartPt $f 'clear')
Check 'a click on the clear button: no date' ((FlyGone 3) -and (WaitEv $script:Dt 'event: change due \[\] ')) (Ev $script:Dt)
$h = OpenFly 'Dates' 7; $f = Fly
Tap (DayPt $f '2026-12-31')
Check 'a date inside a region that scrolls opens its flyout and takes a day' ($f -and $f.chosen -eq '2026-12-24' -and (WaitEv $script:Dt 'event: change inner \[2026-12-31\] ')) (Ev $script:Dt)
}

if (Does 'time') {
Case 'a time: the columns over its field, twelve hours (en-US)'
Fresh
$fr = FieldRect 'Dates' 4
$h = OpenFly 'Dates' 4; $f = Fly
$hour = ItemPt $f 'hour'
Check 'a click on the time opens its columns on the value: hour, minute, AM and PM, the keys on the hour' ($h -ne [IntPtr]::Zero -and $f.kind -eq 'time' -and $f.value -eq '09:30' -and $f.twelve -eq 'True' -and $f.period_first -eq 'False' -and $f.columns -match '^hour@.*;minute@.*;period@' -and $f.column -eq '0') "$($f.raw)"
Check 'the flyout is as wide as its field and its chosen row lies over the field' ((Near ($f.R - $f.L - 2 * $Room) ([math]::Max($fr.R - $fr.L, [int](242 * $K))) 3) -and (Near ($f.L + $Room) $fr.L 3) -and (Near $hour[1] (($fr.T + $fr.B) / 2) 3)) "flyout $($f.L + $Room)..$($f.R - $Room), row at $($hour[1]); field $($fr.L),$($fr.T),$($fr.R),$($fr.B)"
$walk = @(@(0x28, '10:30'), @(0x26, '09:30'), @(0x27, '09:30'), @(0x26, '09:29'), @(0x22, '09:33'), @(0x21, '09:29'), @(0x24, '09:00'), @(0x26, '09:59'), @(0x23, '09:59'), @(0x28, '09:00'), @(0x27, '09:00'), @(0x28, '21:00'), @(0x28, '21:00'), @(0x26, '09:00'), @(0x26, '09:00'), @(0x25, '09:00'), @(0x25, '09:00'), @(0x26, '08:00'), @(0x24, '00:00'), @(0x26, '11:00'))
$bad = @()
foreach ($step in $walk) { Key $step[0]; $g = Fly; if (-not $g -or $g.value -ne $step[1]) { $bad += "key $('{0:x}' -f $step[0]): $($g.value), wanted $($step[1])" } }
Check 'Up and Down step and go round in the hour and the minute, Page Up and Down four, Home and End the ends; AM and PM stop at their ends; Left and Right change the column' ($bad.Count -eq 0) ($bad -join '; ')
Key 0x0D
Check 'Enter takes the time' ((FlyGone 3) -and (WaitEv $script:Dt 'event: change at \[11:00\] ')) (Ev $script:Dt)

Case 'a time: digits, the pointer, the arrow buttons, the wheel'
Fresh
$h = OpenFly 'Dates' 4
Key 0x31 80; Key 0x31 80; $d1 = Fly; Key 0x27; Key 0x34 80; Key 0x35 80; $d2 = Fly
Start-Sleep -Milliseconds 1300; Key 0x37; $d3 = Fly
Key 0x20
Check 'typed digits: 1 1 is 11 o''clock, 4 5 the minute 45, and after a second 7 is 07; Space takes the time' ($d1.value -eq '11:30' -and $d2.value -eq '11:45' -and $d3.value -eq '11:07' -and (FlyGone 3) -and (WaitEv $script:Dt 'event: change at \[11:07\] ')) "$($d1.value) $($d2.value) $($d3.value); $(Ev $script:Dt)"
$h = OpenFly 'Dates' 4; $f = Fly
Tap (ItemPt $f 'hour' 2); $c1 = Fly; Tap (ItemPt $f 'minute' -3); $c2 = Fly; Tap (ItemPt $f 'period' 1); $c3 = Fly
Check 'a click on an item makes it the chosen one of its column: two hours on, three minutes back, PM' ($c1.value -eq '13:07' -or $c1.value -eq '01:07') "$($c1.value) $($c2.value) $($c3.value)"
Check 'and the values after the three clicks' ($c2.value -match ':04$' -and $c3.value -eq '13:04') "$($c1.value) $($c2.value) $($c3.value)"
$m0 = ItemPt $c3 'minute' 4
[G]::MoveTo($m0[0], $m0[1] + [int]$c3.row / 2 - 4); Start-Sleep -Milliseconds 400
$down = @($m0[0], ($f.T + [int](($f.accept -split ',')[1]) - [int](38 * $K)))
Tap $down; $b1 = Fly
[G]::MoveTo($down[0], $down[1]); Start-Sleep -Milliseconds 200; MDown; Start-Sleep -Milliseconds 1300; MUp; Start-Sleep -Milliseconds 400; $b2 = Fly
Check 'a column''s arrow button steps one item at a click and goes on while it is held' ($b1.value -eq '13:05' -and [int]($b2.value -split ':')[1] -ge 12) "$($b1.value) $($b2.value)"
$p = ItemPt $b2 'minute' 1; [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 300
$before = [int]($b2.value -split ':')[1]
Wheel 120; $w1 = Fly; foreach ($n in 1..4) { Wheel -30 }; $w2 = Fly
$p = PartPt $b2 'accept'; [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 300; Wheel 120; $w3 = Fly
Check 'the wheel over the minutes: a notch away is a minute back, four deltas of 30 towards the user a minute on; over the tick nothing' ([int]($w1.value -split ':')[1] -eq $before - 1 -and [int]($w2.value -split ':')[1] -eq $before -and $w3.value -eq $w2.value) "$($b2.value) $($w1.value) $($w2.value) $($w3.value)"
Tap (PartPt $b2 'accept')
Check 'the tick takes the time' ((FlyGone 3) -and (WaitEv $script:Dt "event: change at \[$($w3.value)\] ")) (Ev $script:Dt)

Case 'a time: leaving sends nothing; Alt'
Fresh
$heard = Heard
$h = OpenFly 'Dates' 4; Key 0x28
Check 'Esc sends nothing' ((CloseFly) -and (Heard) -eq $heard) (Ev $script:Dt)
$h = OpenFly 'Dates' 4; $f = Fly; Key 0x28; Tap (PartPt $f 'dismiss')
Check 'the cross sends nothing' ((FlyGone 3) -and (Heard) -eq $heard) (Ev $script:Dt)
$h = OpenFly 'Dates' 4; Key 0x28; Tap (Outside)
Check 'a press outside sends nothing' ((FlyGone 3) -and (Heard) -eq $heard) (Ev $script:Dt)
$h = OpenFly 'Dates' 4; Key 0x12; $a1 = (FlyGone 1) -eq $false
Key 0x28; Chord 0x12 0x28
Check 'a lone Alt leaves it open; Alt+Down takes the time' ($a1 -and (FlyGone 3) -and (WaitEv $script:Dt 'event: change at \[10:30\] ')) (Ev $script:Dt)
$h = OpenFly 'Dates' 4; $heard = Heard; Key 0x0D
Check 'Enter with the value unchanged sends nothing' ((FlyGone 3) -and (Heard) -eq $heard) (Ev $script:Dt)
}

# A picture of the fence and the open flyout together.
function FShot([string]$name) {
  Start-Sleep -Milliseconds 450
  $f = Fly; $r = (FenceGet $script:Dt).windowRect
  if (-not $f) { Check "a flyout is open for the picture $name" $false ''; return }
  $l = [math]::Min($r.x, $f.L) - 6; $t = [math]::Min($r.y, $f.T) - 6
  $rr = [math]::Max($r.x + $r.w, $f.R) + 6; $b = [math]::Max($r.y + $r.h, $f.B) + 6
  (Crop $name $l $t ($rr - $l) ($b - $t)).Dispose()
}
function Peeking() { $h = [G]::FindWindowW('PecoFence.PeekDimmer', [NullString]::Value); return ($h -ne [IntPtr]::Zero -and [G]::IsWindowVisible($h)) }
# A message sent to a window, as Windows sends it to every top-level window.
function Tell($h, [int]$message, [int]$w = 0, [int]$l = 0) { $r = [IntPtr]::Zero; [G]::SendMessageTimeoutW($h, $message, [IntPtr]$w, [IntPtr]$l, 2, 5000, [ref]$r) | Out-Null; Start-Sleep -Milliseconds 400 }
# A click on button number of the row of buttons (Drop, Move, Retype, Unname, Supply, Back).
function Button([int]$number) { Tap (RowPt 'Dates' 9 0.5 $number) 300 }

if (Does 'open') {
Case 'while it is open: the input moves, goes, changes its type, loses its id, gets the value'
Fresh
Button 1; $h = OpenFly 'Dates' 1; $f = Fly; $heard = Heard
$moved = WaitEv $script:Dt 'event: mode move ' 6
$stays = (FlyGone 1) -eq $false
Tap (DayPt $f '2026-12-26')
Check 'the date moved to another row while its flyout was open: the flyout stays and the day goes to it, once' ($moved -and $stays -and (WaitEv $script:Dt 'event: change due \[2026-12-26\] \| due=\[2026-12-26\]') -and (Heard) -eq $heard + 1) (Ev $script:Dt)
foreach ($case in @(@(0, 'drop', 'taken out of the view'), @(2, 'retype', 'made a box of another type with the same id'), @(3, 'unname', 'replaced by a date without an id'))) {
  Fresh
  Button $case[0]; $h = OpenFly 'Dates' 1; $heard = Heard
  $done = WaitEv $script:Dt "event: mode $($case[1]) " 6
  $closed = FlyGone 4
  Check "the date was $($case[2]) while its flyout was open: the flyout closes by itself and nothing is sent" ($h -ne [IntPtr]::Zero -and $done -and $closed -and (Heard) -eq $heard -and $null -ne (PfWaitLog 'the new view has no such input, its open list or flyout closes' 3)) (Ev $script:Dt)
}
Fresh
Button 4; $h = OpenFly 'Dates' 1; $f = Fly; $heard = Heard
$supplied = WaitEv $script:Dt 'event: supplied \| due=\[2026-12-30\]' 6
Tap (DayPt $f '2026-12-30')
Start-Sleep -Milliseconds 1200
Check 'the plugin gave the date a value while its flyout was open: the same day chosen then sends nothing' ($supplied -and (FlyGone 3) -and (Heard) -eq $heard -and (Ev $script:Dt) -match 'due=\[2026-12-30\]') (Ev $script:Dt)

Case 'while it is open: a restart waits, the plugin''s stop closes it'
Fresh
$h = OpenFly 'Dates' 1; $f = Fly
Pf fence refresh $script:Dt | Out-Null; Start-Sleep -Milliseconds 800
$held = $null -ne (PfWaitLog 'restart or stop held while its input is open' 3)
$stays = (FlyGone 1) -eq $false
Tap (DayPt $f '2026-12-27')
$ran = $null -ne (PfWaitLog 'the held restart runs now' 5)
Check 'a restart of the plugin waits while the flyout is open; the day picked then is heard by the new run' ($held -and $stays -and $ran -and (WaitEv $script:Dt 'event: change due \[2026-12-27\] \| due=\[2026-12-27\].* ev=1$')) "held=$held stays=$stays ran=$ran; $(Ev $script:Dt)"
Fresh
$h = OpenFly 'Dates' 1; $heard = Heard
Pf settings set tools.enabled false | Out-Null
$closed = FlyGone 4
Pf settings set tools.enabled true | Out-Null
Check 'the plugins switched off: the flyout closes' ($h -ne [IntPtr]::Zero -and $closed) "closed=$closed"
if (-not (WaitEv $script:Dt 'event: - \| due=\[2026-12-24\]' 15)) { Check 'the plugin runs again' $false (Ev $script:Dt) }
Start-Sleep -Seconds 1

Case 'while it is open: a text box before it, another window, the screens, a session''s end that is cancelled'
Fresh
Tap (RowPt 'Dates' 8); $box = WaitWin 'PecoFence.Rename' 5
[G]::Type('abc'); Start-Sleep -Milliseconds 400
$h = OpenFly 'Dates' 4
Check 'a click on a time while a text box is open: the box closes with its text, then the flyout opens' ($box -ne [IntPtr]::Zero -and $h -ne [IntPtr]::Zero -and (WaitGoneWin 'PecoFence.Rename' 3) -and (WaitEv $script:Dt 'event: text note \[abc\] ')) (Ev $script:Dt)
$heard = Heard
Check 'Esc closes it' ((CloseFly) -and (Heard) -eq $heard) (Ev $script:Dt)
$h = OpenFly 'Dates' 1
Start-Process notepad; $np = WaitWin 'Notepad' 10; Start-Sleep -Milliseconds 800
Check 'another program comes to the front: the flyout closes and sends nothing' ($np -ne [IntPtr]::Zero -and (FlyGone 3) -and (Heard) -eq $heard) (Ev $script:Dt)
Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep -Milliseconds 800
$h = OpenFly 'Dates' 1; Tell $h 0x7E
Check 'the screens change: the flyout closes and sends nothing' ($h -ne [IntPtr]::Zero -and (FlyGone 3) -and (Heard) -eq $heard) (Ev $script:Dt)
$h = OpenFly 'Dates' 4; Tell $h 0x11 0 1; Tell $h 0x16 0 1
Check 'a session''s end that is asked and cancelled: the flyout closes, sends nothing, and PecoFence goes on' ($h -ne [IntPtr]::Zero -and (FlyGone 3) -and (Heard) -eq $heard -and (PfAlive)) (Ev $script:Dt)

Case 'a flyout in a Peek'
Fresh
Start-Process notepad; $np = WaitWin 'Notepad' 10; Start-Sleep -Milliseconds 800
PeekKey; Start-Sleep -Milliseconds 1500
$peek = Peeking
$h = OpenFly 'Dates' 1; $f = Fly
$during = Peeking
Tap (DayPt $f '2026-12-28'); Start-Sleep -Milliseconds 800
Check 'a date opened in a Peek: the Peek stays while the flyout is open and after a day is picked' ($peek -and $h -ne [IntPtr]::Zero -and $during -and (Peeking) -and (WaitEv $script:Dt 'event: change due \[2026-12-28\] ')) "peek before=$peek, while open=$during, after=$(Peeking); $(Ev $script:Dt)"
$h = OpenFly 'Dates' 4; $heard = Heard
$closed = CloseFly
Check 'Esc closes a flyout in a Peek and the Peek stays' ($h -ne [IntPtr]::Zero -and $closed -and (Peeking) -and (Heard) -eq $heard) "after=$(Peeking)"
[G]::Press(0x1B); Start-Sleep -Milliseconds 1200
Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep -Milliseconds 800

Case 'Windows'' picker for a screen reader and for an input without an id'
Fresh
[G]::SystemParametersInfoW(0x47, 1, [NullString]::Value, 2) | Out-Null
Tap (RowPt 'Dates' 1) 300; $picker = WaitWin 'PecoFence.Rename' 5
Check 'with a screen reader running a date opens Windows'' picker, as before, and no flyout' ($picker -ne [IntPtr]::Zero -and (WaitWin 'PecoFence.Flyout' 1) -eq [IntPtr]::Zero) "picker=$picker"
[G]::Press(0x1B); Start-Sleep -Milliseconds 800
[G]::SystemParametersInfoW(0x47, 0, [NullString]::Value, 2) | Out-Null
Button 3; WaitEv $script:Dt 'event: mode unname ' 6 | Out-Null; Start-Sleep -Milliseconds 600
$w = DumpOf 'Dates' 5; $c = @(Cells 'Dates' | Where-Object { $_.i -eq 200 })[0]
# (The date without an id has no area of its own in the dump: it stands one row over "free".)
$p = @([int]($w.l + [double](DumpVal $w 'content_x') + ($c.l + $c.r) / 2 * $K), [int]($w.t + [double](DumpVal $w 'content_y') + ($c.t - ($c.b - $c.t) / 2 - 4) * $K))
Tap $p 300; $picker = WaitWin 'PecoFence.Rename' 5
Check 'a date without an id opens Windows'' picker' ($picker -ne [IntPtr]::Zero -and (WaitWin 'PecoFence.Flyout' 1) -eq [IntPtr]::Zero) "picker=$picker at $($p[0]),$($p[1])"
[G]::Press(0x1B); Start-Sleep -Milliseconds 800
}

if (Does 'places') {
Case 'a field at the screen''s bottom and right edges, and the largest text'
$wa = [Windows.Forms.Screen]::PrimaryScreen.WorkingArea
$w = [int](400 * $K); $hgt = [int](400 * $K)
Pf fence move $script:Dt --rect "$($wa.Right - $w - 8),$($wa.Bottom - $hgt - 8),$w,$hgt" | Out-Null; Start-Sleep -Seconds 2
Fresh
$fr = FieldRect 'Dates' 1
$h = OpenFly 'Dates' 1; $f = Fly
Check 'a date near the bottom edge: the flyout stands over its field, 2 px apart, with its shadow''s room inside the work area' ($f -and (Near ($f.B - $Room) ($fr.T - 2)) -and $f.T -ge $wa.Top -and $f.R -le $wa.Right) "flyout $($f.L + $Room),$($f.T + $Room),$($f.R - $Room),$($f.B - $Room); field $($fr.L),$($fr.T); work area $($wa.Left),$($wa.Top),$($wa.Right),$($wa.Bottom)"
FShot 'place-bottom-date'
CloseFly | Out-Null
$h = OpenFly 'Dates' 4; $f = Fly
Check 'a time near the bottom edge: the flyout is inside the work area with its shadow''s room' ($f -and $f.T -ge $wa.Top -and $f.B -le $wa.Bottom -and $f.R -le $wa.Right) "flyout $($f.L + $Room),$($f.T + $Room),$($f.R - $Room),$($f.B - $Room)"
FShot 'place-bottom-time'
CloseFly | Out-Null
Pf fence move $script:Dt --rect "$($wa.Right - [int](230 * $K) - 8),40,$([int](230 * $K)),$hgt" | Out-Null; Start-Sleep -Seconds 2
$h = OpenFly 'Dates' 1; $f = Fly
Check 'a date in a narrow fence at the right edge: the flyout is moved left until its shadow''s room ends at the work area''s edge' ($f -and (Near $f.R $wa.Right)) "flyout $($f.L + $Room)..$($f.R - $Room), its window to $($f.R), work area to $($wa.Right)"
CloseFly | Out-Null
# (Before this check the flyout's top lay on the screen's edge here, its shadow's room outside the screen.)
Pf fence move $script:Dt --rect "60,0,$w,$hgt" | Out-Null; Start-Sleep -Seconds 2
$h = OpenFly 'Dates' 4; $f = Fly
Check 'a time in a fence at the screen''s top: the flyout is moved down, its shadow''s room inside the work area' ($f -and $f.T -ge $wa.Top -and $f.L -ge $wa.Left) "flyout's window $($f.L),$($f.T),$($f.R),$($f.B); work area from $($wa.Left),$($wa.Top)"
FShot 'place-top-time'
CloseFly | Out-Null
Pf fence move $script:Dt --rect "60,40,$w,$([int](560 * $K))" | Out-Null
$set = PfJson fence set $script:Dt textSize extraLarge; Start-Sleep -Seconds 2
$h = OpenFly 'Dates' 1; $f = Fly
Check 'the largest text size: the calendar is larger and still inside the work area' ($f -and [int]$f.right -gt [int](42 * $K) -and $f.B -le $wa.Bottom -and $f.T -ge $wa.Top) "a day is $($f.right) px wide; flyout $($f.T + $Room)..$($f.B - $Room), work area $($wa.Top)..$($wa.Bottom); textSize=$($set.fence.textSize)"
FShot 'place-largest-text'
Tap (DayPt $f '2026-12-11')
Check 'a day is found by the dump''s places at that size' (WaitEv $script:Dt 'event: change due \[2026-12-11\] ') (Ev $script:Dt)
PfJson fence set $script:Dt textSize normal | Out-Null
}

if (Does 'regions') {
Case 'regions: zh-CN, ja-JP, the user''s own first day and clock'
# Each: the region, the user's own settings, the first day shown for December 2026, twelve hours, AM and PM first.
$regions = @(
  @('zh-CN', @{}, '2026-11-30', 'False', 'False'),
  @('ja-JP', @{}, '2026-11-29', 'False', 'False'),
  @('zh-CN', @{ sShortTime = 'tt h:mm' }, '2026-11-30', 'True', 'True'),
  @('en-US', @{ iFirstDayOfWeek = '0'; sShortTime = 'h:mm t' }, '2026-11-30', 'True', 'False'),
  # (Thai: the region's calendar counts Buddhist years; the field and the header write them,
  # the grid has the same months and days, and the value is HTML's.)
  @('th-TH', @{}, '2026-11-30', 'False', 'False'))
$n = 0
foreach ($r in $regions) {
  $n++; $tag = "$n-$($r[0])"
  $own = ($r[1].Keys | ForEach-Object { "$_=$($r[1][$_])" }) -join ' '
  $ok = StartIn $r[0] $r[1]
  $h = OpenFly 'Dates' 1; $f = Fly
  FShot "region-$tag-date"
  if ($r[2]) { Check "$($tag) $($own): the calendar's first day" ($ok -and $f -and $f.from -eq $r[2]) "$($f.raw)" } else { Info "$($tag): the calendar" "$($f.raw)" }
  Tap (DayPt $f '2026-12-25')
  Check "$($tag): the day is sent as HTML writes it" (WaitEv $script:Dt 'event: change due \[2026-12-25\] ') (Ev $script:Dt)
  $h = OpenFly 'Dates' 4; $f = Fly
  FShot "region-$tag-time"
  $columns = if ($r[3] -eq 'True') { 3 } else { 2 }
  if ($r[3]) { Check "$($tag): the clock's form (twelve hours $($r[3]), AM and PM first $($r[4]))" ($f -and $f.twelve -eq $r[3] -and $f.period_first -eq $r[4] -and @($f.columns -split ';').Count -eq $columns) "$($f.raw)" } else { Info "$($tag): the clock" "$($f.raw)" }
  Key 0x28; Key 0x0D
  Check "$($tag): the time is sent as HTML writes it" (WaitEv $script:Dt 'event: change at \[10:30\] ') (Ev $script:Dt)
  ParkMouse; Start-Sleep -Milliseconds 600
  $fr = (FenceGet $script:Dt).windowRect
  (Crop "region-$tag-fields" ($fr.x - 6) ($fr.y - 6) ($fr.w + 12) ($fr.h + 12)).Dispose()
}
StartIn 'en-US' | Out-Null
}

# The input method (Microsoft Pinyin; the pf user's language list gets zh-Hans-CN for the run).
if ($Part -eq 'ime') {
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Kl {
  [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] static extern IntPtr GetKeyboardLayout(uint tid);
  public static string Layout() { uint pid; uint tid = GetWindowThreadProcessId(GetForegroundWindow(), out pid); return ((long)GetKeyboardLayout(tid) & 0xFFFF).ToString("x4"); }
}
'@
function Keys([string]$letters) { foreach ($ch in $letters.ToUpper().ToCharArray()) { [G]::Press([uint16][int]$ch); Start-Sleep -Milliseconds 120 } }
# Win+Space until the window in front types Chinese (PRC), and back.
function ChineseLayout() {
  for ($i = 0; $i -lt 3 -and [Kl]::Layout() -ne '0804'; $i++) { [G]::KeyDown(0x5B); [G]::Press(0x20); [G]::KeyUp(0x5B); Start-Sleep -Milliseconds 1200 }
  return [Kl]::Layout()
}
function EnglishLayout() {
  for ($i = 0; $i -lt 3 -and [Kl]::Layout() -eq '0804'; $i++) { [G]::KeyDown(0x5B); [G]::Press(0x20); [G]::KeyUp(0x5B); Start-Sleep -Milliseconds 1200 }
}
# Does the box's own Microsoft Pinyin compose at all? "nihao" and Space in Notepad give 你好.
function PinyinInNotepad() {
  Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force
  Start-Process notepad
  $np = WaitWin 'Notepad' 10
  [L]::MoveWindow($np, 700, 300, 500, 300, $true) | Out-Null
  Start-Sleep -Milliseconds 800
  [G]::Click(950, 480); Start-Sleep -Milliseconds 500
  $layout = ChineseLayout
  $e = [M]::FindWindowExW($np, [IntPtr]::Zero, 'Edit', [NullString]::Value)
  $text = ''
  foreach ($try in 1..2) {
    Keys 'nihao'; [G]::Press(0x20)
    $sw = [Diagnostics.Stopwatch]::StartNew()
    while ($sw.ElapsedMilliseconds -lt 4000 -and $text -notmatch '你好') {
      Start-Sleep -Milliseconds 200
      $res = [IntPtr]::Zero
      $answered = [G]::SendMessageTimeoutW($np, 0, [IntPtr]0, [IntPtr]0, 2, 1000, [ref]$res) -ne [IntPtr]::Zero
      if ($answered -and $e -ne [IntPtr]::Zero) { $text = [W]::Text($e) }
    }
    if ($text -match '你好') { break }
    # Pinyin remembers its English mode (the tray's 英): empty the window, a Shift tap, once more.
    Chord 0x11 0x41; [G]::Press(0x08); Start-Sleep -Milliseconds 300; [G]::Press(0x10); Start-Sleep -Milliseconds 700
  }
  EnglishLayout
  Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force
  Start-Sleep -Milliseconds 500
  return @{ text = $text; layout = $layout }
}

Case 'the input method is off on a flyout'
$langs = Get-WinUserLanguageList
$script:AddedZh = -not ($langs | Where-Object { $_.LanguageTag -like 'zh-Hans*' })
New-Item -Path 'HKCU:\Software\Microsoft\InputMethod\Settings\CHS' -Force | Out-Null
Set-ItemProperty 'HKCU:\Software\Microsoft\InputMethod\Settings\CHS' -Name 'Default Mode' -Value 0 -Type DWord
if ($script:AddedZh) { $langs.Add('zh-Hans-CN'); Set-WinUserLanguageList $langs -Force }
$np = PinyinInNotepad
$works = $np.text -match '你好'
Check 'Notepad takes Chinese from Microsoft Pinyin (the box''s input method works)' $works "layout $($np.layout)"
if ($works) {
  Fresh
  Start-Process notepad; $note = WaitWin 'Notepad' 10
  [L]::MoveWindow($note, 900, 420, 500, 300, $true) | Out-Null; Start-Sleep -Milliseconds 800
  [G]::Click(1150, 600); Start-Sleep -Milliseconds 500
  $layout = ChineseLayout
  $h = OpenFly 'Dates' 4; Start-Sleep -Milliseconds 500
  $in = [Kl]::Layout()
  Keys 'a'; Start-Sleep -Milliseconds 400
  Key 0x28; Key 0x0D
  Check 'Microsoft Pinyin in Chinese mode, then a letter, Down and Enter in the time flyout: the time is taken at once, no word is composed' ($layout -eq '0804' -and $in -eq '0804' -and (FlyGone 3) -and (WaitEv $script:Dt 'event: change at \[10:30\] ')) "layout in Notepad $layout, with the flyout in front $in; $(Ev $script:Dt)"
  [G]::Click(1150, 600); Start-Sleep -Milliseconds 500
  EnglishLayout
  Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force
}
if ($script:AddedZh) {
  $l = Get-WinUserLanguageList
  $keep = New-WinUserLanguageList ($l[0].LanguageTag)
  foreach ($x in $l) { if ($x.LanguageTag -notlike 'zh-Hans*' -and $x.LanguageTag -ne $l[0].LanguageTag) { $keep.Add($x.LanguageTag) } }
  Set-WinUserLanguageList $keep -Force
}
}

Case 'the end: PecoFence is asked to quit with a flyout open'
$h = OpenFly 'Dates' 1
$sw = [Diagnostics.Stopwatch]::StartNew()
PfQuit
Check 'it ends at once' ($h -ne [IntPtr]::Zero -and -not (PfAlive) -and $sw.ElapsedMilliseconds -lt 6000) "$($sw.ElapsedMilliseconds) ms"
Check 'no errors in the log' (@(PfLogErrors).Count -eq 0) ((PfLogErrors) -join ' | ')
Set-Culture en-US
