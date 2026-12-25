# 插件的轻量层, the inputs of a light plugin's view (PecoFence 0.5.7). It grows with the inputs.
# With the kit's test plugin assets/plugin-inputs/inputs:
#   a drop-down (input type "select"): a click opens its choices as a menu under the field, the
#   plugin's new views are shown while the menu is open, a choice goes to the plugin as
#   change {id, value} and shows in the field, a choice that cannot be chosen takes nothing, Esc
#   chooses nothing, a drop-down inside a container, the menu in dark mode (it goes with the
#   fence's text);
#   a box's text while the user types (the event "input"): typing faster than a handler of 30 ms
#   does not stop the plugin and the last text arrives, the box stays open with its text over
#   the plugin's new views, a paste, Enter right after a key (input, then text);
#   a box of several lines is heard the same way, and Ctrl+Enter sends change and submit;
#   autofocus: a box that a click brings into the view opens by itself, it does not open again
#   after the user closed it, and a box that a timer brings does not open.
#   The boxes are typed in on the fence itself (the default since 0.5.7).
# With the kit's test plugin assets/plugin-inputs/controls, HTML's inputs as rows: a check box,
#   a slider (input while it moves, change at the release), radio buttons of one name, a number
#   box (letters refused, the arrows step, a value past max is told as it was typed with
#   valid false, an empty box, every key acting while another plugin fence shows new views)
#   and a colour (Windows' dialog: OK, Cancel, new views meanwhile).
# With the kit's test plugin assets/plugin-inputs/dates, HTML's date and time as they open with
#   a screen reader running (and under a high-contrast theme): the date and time picker of
#   Windows over the field; its calendar drops by F4 and by a click on its arrow while the
#   picker stays; a day by the keyboard and by the mouse, typed digits, Esc, no date (the
#   picker's box unticked) and a date again; a time by the arrow keys; the picker in dark mode
#   (a picture in the shots). Without a screen reader they open PecoFence's flyouts:
#   plugin-date.ps1.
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
  return (WaitWin 'PecoFence.List' 5)
}
# The list in its window: the window has 24 DIPs round the list for its shadow, the key
# shadow's way down and its blur (control_look.rs: SHADOW16_KEY_Y + SHADOW16_KEY_BLUR).
function ListRect($menu) {
  $r = Rect $menu; $d = [int][math]::Round(24 * $K)
  return [pscustomobject]@{ L = $r.L + $d; T = $r.T + $d; R = $r.R - $d; B = $r.B - $d }
}
# A click on entry number of count in the open menu (its entries are equally tall).
function ClickEntry($menu, [int]$number, [int]$count) {
  $r = ListRect $menu
  $x = [int](($r.L + $r.R) / 2); $y = [int]($r.T + ($r.B - $r.T) * ($number - 0.5) / $count)
  [G]::MoveTo($x, $y); Start-Sleep -Milliseconds 300
  [G]::Click($x, $y); Start-Sleep -Milliseconds 700
}

Case 'setup'
CloseWindows
# The date cases type into Windows' picker by the parts of M/d/yyyy: a line that ran on the box
# before may have left it at zh-CN (2026/12/17), where Right from the first part is the month.
Set-Culture en-US
PfPlacePlugin "$Assets\inputs" 'inputs'
PfPlacePlugin "$Assets\controls" 'controls'
PfPlacePlugin "$Assets\dates" 'dates'
PfStart -Lang en -Script (DumpScript 400 30 3000) -LogLevel 'pecofence=debug'
Pf settings set tools.enabled true | Out-Null
Pf settings set theme light | Out-Null
ClearFences | Out-Null
$script:D = PfPluginFence 'Inputs' "60,20,$([int](420 * $K)),$([int](420 * $K))" 'inputs'
Check 'the test plugin runs and its view shows' (WaitOut $script:D 'event: - \| to=ja in=a' 15) (Ev $script:D)
ParkMouse; Start-Sleep -Seconds 1
Check 'the two drop-downs are drawn: one at top level, one inside the card' ((Hit 1) -and (Hit 4) -and (Hit 4).l -gt (Hit 1).l + 40 -and (Hit 4).t -gt (Hit 1).b) (DumpVal (DumpOf 'Inputs' 5) 'script_cells')
$r = (FenceGet $script:D).windowRect
(Crop 'drop-downs' ($r.x - 8) ($r.y - 8) ($r.w + 16) ($r.h + 16)).Dispose()

Case 'a drop-down: its menu, a choice, Esc'
$menu = OpenMenu 1
$field = Mid (Hit 1); $m = if ($menu -ne [IntPtr]::Zero) { ListRect $menu } else { $null }
Check 'a click on the field opens its choices as a menu under it' ($m -and $m.T -ge $field[1] -and $m.T -le $field[1] + [int](30 * $K) -and [math]::Abs($m.L - (Mid (Hit 1))[0]) -lt [int](230 * $K)) "menu $($m.L),$($m.T),$($m.R),$($m.B); the field's middle $($field[0]),$($field[1])"
$fw = if (Hit 1) { [int](((Hit 1).r - (Hit 1).l) * $K) } else { 0 }
Check 'the menu is at least as wide as its field, and at most 12 DIPs wider' ($m -and $fw -gt 0 -and ($m.R - $m.L) -ge $fw -and ($m.R - $m.L) -le $fw + [int](12 * $K)) "menu $($m.R - $m.L) px wide, the field $fw px"
$n = Count $script:D 'n'
Start-Sleep -Milliseconds 2600
$open = @([W]::Tops('PecoFence.List')).Count -gt 0
Check 'the plugin''s new views are shown while the menu is open' ($open -and (Count $script:D 'n') -ge $n + 2) "n $n -> $(Count $script:D 'n'); the menu is open: $open"
if ($m) { Shot 'menu-light' }
ClickEntry $menu 4 4
Check 'the fourth choice: the plugin gets change with the drop-down''s id and the value, and the menu is gone' ((WaitOut $script:D 'event: change to=fr \| to=fr') -and (WaitGoneWin 'PecoFence.List' 3)) (Ev $script:D)
$menu = OpenMenu 1
ClickEntry $menu 3 4
$still = @([W]::Tops('PecoFence.List')).Count -gt 0
[G]::Press(0x1B); Start-Sleep -Milliseconds 600
Check 'a click on the choice that cannot be chosen takes nothing, and Esc closes the menu without a choice' ($still -and (WaitGoneWin 'PecoFence.List' 3) -and (Ev $script:D) -match 'event: change to=fr \| to=fr') "$(Ev $script:D); the menu stayed open: $still"
Check 'the log says so' ([bool](PfWaitLog 'its drop-down closed without a choice' 3)) ''

Case 'a drop-down inside a container'
$menu = OpenMenu 4
ClickEntry $menu 2 2
Check 'the second choice of the drop-down in the card' (WaitOut $script:D 'event: change in=b \| to=fr in=b') (Ev $script:D)

Case 'the list by the keys'
# The list opens on the chosen entry (the fourth). Home goes to the first, down to the second,
# Enter chooses it; a typed letter goes to the entry that starts with it; down from the second
# passes the one that cannot be chosen; Esc leaves without a choice.
$menu = OpenMenu 1
ParkMouse; Start-Sleep -Milliseconds 400
[G]::Press(0x24); Start-Sleep -Milliseconds 150; [G]::Press(0x28); Start-Sleep -Milliseconds 150; [G]::Press(0x0D)
Check 'Home, down and Enter choose the second entry, and the list is gone' ((WaitOut $script:D 'event: change to=ja \| to=ja') -and (WaitGoneWin 'PecoFence.List' 3)) (Ev $script:D)
$menu = OpenMenu 1
ParkMouse; Start-Sleep -Milliseconds 400
[G]::Type('e'); Start-Sleep -Milliseconds 200; [G]::Press(0x0D)
Check 'a typed letter goes to the entry that starts with it' ((WaitOut $script:D 'event: change to=en \| to=en') -and (WaitGoneWin 'PecoFence.List' 3)) (Ev $script:D)
$menu = OpenMenu 1
ParkMouse; Start-Sleep -Milliseconds 400
[G]::Press(0x28); Start-Sleep -Milliseconds 150; [G]::Press(0x28); Start-Sleep -Milliseconds 150; [G]::Press(0x0D)
Check 'down passes the entry that cannot be chosen: from the first, two downs choose the fourth' ((WaitOut $script:D 'event: change to=fr \| to=fr') -and (WaitGoneWin 'PecoFence.List' 3)) (Ev $script:D)
$menu = OpenMenu 1
ParkMouse; Start-Sleep -Milliseconds 400
[G]::Press(0x24); Start-Sleep -Milliseconds 150; [G]::Press(0x1B)
Check 'Esc leaves the list without a choice' ((WaitGoneWin 'PecoFence.List' 3) -and (Ev $script:D) -match 'to=fr ') (Ev $script:D)

Case 'the menu in dark mode'
# The list is drawn with the fence's text, which is picked for the plate behind it whatever the
# colour mode: its ground is colorNeutralBackground1 of the dark theme, #292929, beside light
# text and of the light theme, white, beside dark text (control_look.rs:
# COLOR_NEUTRAL_BACKGROUND1). 文字颜色 白色 and 黑色 give this fence the one text and the other.
Pf settings set theme dark | Out-Null
$grounds = @()
foreach ($ink in 'white', 'black') {
  Pf settings set labelColor $ink | Out-Null; Start-Sleep -Seconds 2
  $menu = OpenMenu 1
  $m = if ($menu -ne [IntPtr]::Zero) { ListRect $menu } else { $null }
  if ($m) {
    $b = [Px]::Grab($m.L + 4, $m.T + 4, 6, 6); $c = $b.GetPixel(1, 1); $b.Dispose()
    $grounds += "$($c.R),$($c.G),$($c.B)"
    Shot "menu-dark-$ink-text"
  }
  [G]::Press(0x1B); Start-Sleep -Milliseconds 600
}
Check 'in dark mode the menu goes with the fence''s text: its ground is #292929 beside light text and white beside dark text' (($grounds -join ' ') -eq '41,41,41 255,255,255') "its corner pixel beside light text and beside dark text: $($grounds -join ' ')"
Pf settings set labelColor auto | Out-Null
Pf settings set theme light | Out-Null; Start-Sleep -Seconds 2

Case 'a box''s text while the user types'
ClickAt (Hit 5)
$ed = OwnBox 'Inputs' 5
$n = Count $script:D 'n'
[G]::Type('hello world 12345'); Start-Sleep -Milliseconds 300
$whole = WaitEv $script:D ' q=hello world 12345$' 10
$stops = @(Get-Content (PfLogPath) | Where-Object { $_ -match 'plugin stopped by PecoFence' }).Count
Check '17 characters typed against a handler of 30 ms: the plugin is not stopped and hears the whole text' ($ed -eq '5' -and $whole -and $stops -eq 0 -and (Count $script:D 'inputs') -ge 1) "$(Ev $script:D); stops in the log: $stops"
Start-Sleep -Milliseconds 2200
$open = [bool](OwnBox 'Inputs' 1)
[G]::Type('!'); Start-Sleep -Milliseconds 300
Check 'the box stays open with its text while the plugin shows new views' ($open -and (Count $script:D 'n') -ge $n + 2 -and (WaitEv $script:D ' q=hello world 12345!$' 8)) "$(Ev $script:D); n was $n; the box is open: $open"
Set-Clipboard -Value ' PASTED'
[G]::KeyDown(0x11); [G]::Press(0x56); [G]::KeyUp(0x11); Start-Sleep -Milliseconds 300
Check 'a paste is heard too' (WaitEv $script:D ' q=hello world 12345! PASTED$' 8) (Ev $script:D)
[G]::Type('z'); [G]::Press(0x0D); Start-Sleep -Milliseconds 800
Check 'Enter right after a key: the typed text, then the box''s text' ((WaitEv $script:D 'event: text q \|.* q=hello world 12345! PASTEDz$' 8) -and (NoOwnBox 'Inputs' 3)) (Ev $script:D)

Case 'a box of several lines while the user types'
ClickAt (Hit 6)
$ed = OwnBox 'Inputs' 5
[G]::Type('ab'); [G]::Press(0x0D); [G]::Type('cd'); Start-Sleep -Milliseconds 300
Check 'it opens, and the plugin hears its two lines as they are typed' ($ed -eq '6' -and (WaitEv $script:D ' memo=ab/cd q=' 8)) (Ev $script:D)
[G]::KeyDown(0x11); [G]::Press(0x0D); [G]::KeyUp(0x11); Start-Sleep -Milliseconds 800
Check 'Ctrl+Enter: the box closes, the plugin gets change and then submit' ((WaitEv $script:D 'event: submit memo \|.* memo=ab/cd q=' 8) -and (NoOwnBox 'Inputs' 3)) (Ev $script:D)

Case 'autofocus: a box that the user''s action brings into the view opens'
ClickAt (Hit 7 0)
$ed = OwnBox 'Inputs' 5
Check 'a click on Add brings a box with autofocus: the box is typed in by itself' ((Hit 8) -and $ed -eq '8') "$(Ev $script:D); the open box's row '$ed'"
[G]::Press(0x1B); Start-Sleep -Milliseconds 600
$n = Count $script:D 'n'
Start-Sleep -Milliseconds 2600
Check 'closed with Esc, it does not open again while the views that follow keep autofocus' ((Count $script:D 'n') -ge $n + 2 -and (NoOwnBox 'Inputs' 1)) "n $n -> $(Count $script:D 'n')"
ClickAt (Hit 7 2)
ClickAt (Hit 7 1)
$came = WaitOut $script:D 'event: timer ' 6
Start-Sleep -Milliseconds 1500
Check 'a box with autofocus that a timer brings does not open' ($came -and (Hit 8) -and (NoOwnBox 'Inputs' 1)) (Ev $script:D)
# The area of cell cell of row row of the Controls fence, and its middle (or the point fx
# across it) on the screen.
function CHit($row, $cell = 0) { return @(CellRects (DumpOf 'Controls' 5) | Where-Object { $_.i -eq $row * 100 + $cell }) | Select-Object -First 1 }
function CMid($r, $fx = 0.5) {
  $w = DumpOf 'Controls' 5
  return @([int]($w.l + [double](DumpVal $w 'content_x') + ($r.l + ($r.r - $r.l) * [double]$fx) * $K), [int]($w.t + [double](DumpVal $w 'content_y') + ($r.t + $r.b) / 2 * $K))
}
function CClick($r) { $p = CMid $r; [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 400; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 600 }

Case 'a check box, radio buttons and a slider as rows'
$script:Ctl = PfPluginFence 'Controls' "$([int](60 + 420 * $K + 30)),20,$([int](340 * $K)),$([int](330 * $K))" 'controls'
Check 'the test plugin runs and its view shows' (WaitEv $script:Ctl 'event: - \| false 40 c 25 #0078d4' 15) (Ev $script:Ctl)
ParkMouse; Start-Sleep -Seconds 1
Check 'each input is drawn: the box, the slider, the two radio buttons, the number box, the colour' ((CHit 0) -and (CHit 1) -and (CHit 2) -and (CHit 3) -and (CHit 4) -and (CHit 5)) (DumpVal (DumpOf 'Controls' 5) 'script_cells')
CClick (CHit 0)
Check 'a click on the check box turns it over: change with checked' (WaitEv $script:Ctl 'event: change wifi true \| true 40 c') (Ev $script:Ctl)
CClick (CHit 3)
Check 'a click on the second radio button chooses it: change with the name and its value' (WaitEv $script:Ctl 'event: change unit f \| true 40 f') (Ev $script:Ctl)
$heard = Count $script:Ctl 'ev'
CClick (CHit 3); Start-Sleep -Milliseconds 800
Check 'a click on the radio button that is chosen sends nothing' ((Count $script:Ctl 'ev') -eq $heard) (Ev $script:Ctl)
CClick (CHit 2)
Check 'a click on the first one chooses it and lets the other go' (WaitEv $script:Ctl 'event: change unit c \| true 40 c') (Ev $script:Ctl)
$p = CMid (CHit 1) 0.8
[G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 400
MDown; Start-Sleep -Milliseconds 500
$pressed = WaitEv $script:Ctl 'event: input vol (75|80|85) ' 5
$q = CMid (CHit 1) 0.2
for ($s = 1; $s -le 8; $s++) { [G]::MoveTo([int]($p[0] + ($q[0] - $p[0]) * $s / 8), $p[1]); Start-Sleep -Milliseconds 60 }
$moved = WaitEv $script:Ctl 'event: input vol (15|20|25) ' 5
MUp; Start-Sleep -Milliseconds 400
Check 'the slider: input at the press and while it moves, change at the release, in steps of 5' ($pressed -and $moved -and (WaitEv $script:Ctl 'event: change vol (15|20|25) as (15|20|25) \| true (15|20|25) c')) (Ev $script:Ctl)

Case 'a number box'
CClick (CHit 4)
$ed = OwnBox 'Controls' 5
[G]::KeyDown(0x11); [G]::Press(0x41); [G]::KeyUp(0x11); Start-Sleep -Milliseconds 200
[G]::Type('3a7'); Start-Sleep -Milliseconds 300
Check 'letters are refused, and a value off its step is told with valid false' ($ed -eq '4' -and (WaitEv $script:Ctl 'event: input num 37 valid=false ')) (Ev $script:Ctl)
[G]::Press(0x26); Start-Sleep -Milliseconds 300
$up = WaitEv $script:Ctl 'event: input num 40 valid=true ' 5
[G]::Press(0x28); Start-Sleep -Milliseconds 200; [G]::Press(0x28); Start-Sleep -Milliseconds 300
Check 'the up arrow goes to the next step, the down arrow back' ($up -and (WaitEv $script:Ctl 'event: input num 30 valid=true ')) (Ev $script:Ctl)
[G]::Press(0x0D); Start-Sleep -Milliseconds 600
Check 'Enter sends the text with its number' ((WaitEv $script:Ctl 'event: text num \[30\] as 30 valid=true \| true \d+ c 30 ') -and (NoOwnBox 'Controls' 3)) (Ev $script:Ctl)
CClick (CHit 4)
$ed = OwnBox 'Controls' 5
[G]::KeyDown(0x11); [G]::Press(0x41); [G]::KeyUp(0x11); Start-Sleep -Milliseconds 200
[G]::Type('500'); [G]::Press(0x0D); Start-Sleep -Milliseconds 600
Check 'a value past max is told as it was typed, with valid false' (WaitEv $script:Ctl 'event: text num \[500\] as 500 valid=false ') (Ev $script:Ctl)
CClick (CHit 4)
$ed = OwnBox 'Controls' 5
[G]::KeyDown(0x11); [G]::Press(0x41); [G]::KeyUp(0x11); Start-Sleep -Milliseconds 200
[G]::Press(0x2E); Start-Sleep -Milliseconds 200; [G]::Press(0x0D); Start-Sleep -Milliseconds 600
Check 'an empty box is no number' (WaitEv $script:Ctl 'event: text num \[\] as null valid=false ') (Ev $script:Ctl)
# Another plugin fence shows new views meanwhile (Inputs, by its timer): every key of the open
# box acts. (The fences draw with one object, which kept where the open box's text was drawn: a
# drawing of another fence took that away, and until the box's own fence drew again the keys
# that go by the laid-out text did nothing, the arrows, Enter, Delete and Ctrl+A among them.)
CClick (CHit 4)
$ed = OwnBox 'Controls' 5
[G]::KeyDown(0x11); [G]::Press(0x41); [G]::KeyUp(0x11); Start-Sleep -Milliseconds 200
[G]::Type('5'); Start-Sleep -Milliseconds 300
$views = Count $script:D 'n'; $carets = @()
foreach ($i in 1..20) {
  [G]::Press(0x26); Start-Sleep -Milliseconds 120
  if ($i % 4 -eq 0) { $carets += "$(DumpVal (DumpOf 'Controls' 3) 'box_caret')" }
}
[G]::Press(0x0D); Start-Sleep -Milliseconds 600
Check 'twenty presses of the up arrow while another plugin fence shows new views: twenty steps, and the box''s caret has its place at every look' ($ed -eq '4' -and (WaitEv $script:Ctl 'event: text num \[105\] as 105 valid=true ') -and (Count $script:D 'n') -gt $views -and @($carets | Where-Object { $_ -notmatch '^\d' }).Count -eq 0) "$(Ev $script:Ctl); the other fence's views $views -> $(Count $script:D 'n'); the caret at five looks: $($carets -join ' ')"

Case 'a colour'
$views = Count $script:Ctl 'n'
CClick (CHit 5)
$dlg = WaitWin '#32770' 6
Start-Sleep -Milliseconds 2300
$more = (Count $script:Ctl 'n') - $views
# Where the dialog stands: beside the fence, its top at the fence's.
$dr = if ($dlg -ne [IntPtr]::Zero) { Rect $dlg } else { $null }
$fr = (FenceGet $script:Ctl).windowRect
[G]::Press(0x0D); Start-Sleep -Milliseconds 800
$right = $dr -and $dr.L -ge $fr.x + $fr.w -and $dr.L -le $fr.x + $fr.w + [int](12 * $K)
$left = $dr -and $dr.R -le $fr.x -and $dr.R -ge $fr.x - [int](12 * $K) -and $dr.L -ge 0
Check 'the colour dialog opens beside the fence (right of it, left where the right has no room), its top at the fence''s' (($right -or $left) -and [math]::Abs($dr.T - $fr.y) -le 2) "the dialog $($dr.L),$($dr.T),$($dr.R),$($dr.B); the fence $($fr.x),$($fr.y) $($fr.w)x$($fr.h)"
Check 'a click on the colour opens the dialog of Windows, the plugin shows new views meanwhile, and OK sends change with the colour' ($dlg -ne [IntPtr]::Zero -and $more -ge 2 -and (WaitEv $script:Ctl 'event: change ink #0078d4 ')) "$(Ev $script:Ctl); views while open: $more"
$heard = Count $script:Ctl 'ev'
CClick (CHit 5)
$dlg = WaitWin '#32770' 6
[G]::Press(0x1B); Start-Sleep -Milliseconds 1000
Check 'Cancel sends nothing' ($dlg -ne [IntPtr]::Zero -and (WaitGoneWin '#32770' 3) -and (Count $script:Ctl 'ev') -eq $heard) (Ev $script:Ctl)

# The area of cell cell of row row of the Dates fence, the point fx across it on the screen, a
# click there, and the popup of the open picker (or zero).
function DHit($row, $cell = 0) { return @(CellRects (DumpOf 'Dates' 5) | Where-Object { $_.i -eq $row * 100 + $cell }) | Select-Object -First 1 }
function DMid($r, $fx = 0.5) {
  $w = DumpOf 'Dates' 5
  return @([int]($w.l + [double](DumpVal $w 'content_x') + ($r.l + ($r.r - $r.l) * [double]$fx) * $K), [int]($w.t + [double](DumpVal $w 'content_y') + ($r.t + $r.b) / 2 * $K))
}
function DClick($r, $fx = 0.5) { $p = DMid $r $fx; [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 400; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 600 }
function Popup() { return [G]::FindWindowW('PecoFence.Rename', [NullString]::Value) }
function Calendar() { return [G]::FindWindowW('DropDown', [NullString]::Value) }
function OpenPicker($row) { DClick (DHit $row); $h = WaitWin 'PecoFence.Rename' 5; Start-Sleep -Milliseconds 500; return $h }

Case 'a date: the picker of Windows over the field, its calendar by the keyboard'
# Windows' picker opens while a screen reader runs: the steps say that one does.
[G]::SystemParametersInfoW(0x47, 1, [NullString]::Value, 2) | Out-Null
$script:Dt = PfPluginFence 'Dates' "$([int](60 + 420 * $K + 30)),$([int](20 + 330 * $K + 20)),$([int](340 * $K)),$([int](170 * $K))" 'dates'
Check 'the test plugin runs and its view shows' (WaitEv $script:Dt 'event: - \| due=\[2026-12-24\] at=09:30' 15) (Ev $script:Dt)
ParkMouse; Start-Sleep -Seconds 1
$ed = OpenPicker 0
$views = Count $script:Dt 'n'
[G]::Press(0x73); Start-Sleep -Milliseconds 1200
$cal = Calendar
Check 'a click on the date opens the picker over the field, and F4 drops its calendar while the picker stays' ($ed -ne [IntPtr]::Zero -and $cal -ne [IntPtr]::Zero -and (Popup) -ne [IntPtr]::Zero) "picker=$(Popup) calendar=$cal"
[G]::Press(0x27); Start-Sleep -Milliseconds 400
[G]::Press(0x0D); Start-Sleep -Milliseconds 900
Check 'Right and Enter in the calendar choose the next day and close the calendar; the picker stays' ((Popup) -ne [IntPtr]::Zero -and (Calendar) -eq [IntPtr]::Zero) "picker=$(Popup) calendar=$(Calendar)"
Start-Sleep -Milliseconds 1300
$more = (Count $script:Dt 'n') - $views
[G]::Press(0x0D); Start-Sleep -Milliseconds 800
Check 'Enter closes the picker and sends change with the day; the plugin showed new views while it was open' ((WaitEv $script:Dt 'event: change due \[2026-12-25\] ') -and (WaitGoneWin 'PecoFence.Rename' 3) -and $more -ge 2) "$(Ev $script:Dt); views while open: $more"

Case 'a date: a day by the mouse, typed digits, Esc, no date'
$ed = OpenPicker 0
$p = DMid (DHit 0) 0.95
[G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 300; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 1200
$cal = Calendar
$rc = New-Object 'G+RECT'; if ($cal -ne [IntPtr]::Zero) { [void][G]::GetWindowRect($cal, [ref]$rc) }
$cx = [int](($rc.L + $rc.R) / 2); $cy = [int]($rc.T + ($rc.B - $rc.T) * 0.55)
[G]::MoveTo($cx, $cy); Start-Sleep -Milliseconds 400; [G]::Click($cx, $cy); Start-Sleep -Milliseconds 900
Check 'a click on the picker''s arrow drops the calendar; a click on a day closes the calendar and the picker stays' ($cal -ne [IntPtr]::Zero -and (Calendar) -eq [IntPtr]::Zero -and (Popup) -ne [IntPtr]::Zero) "calendar=$cal at $($rc.L),$($rc.T),$($rc.R),$($rc.B) picker=$(Popup)"
$p = DMid (DHit 2)
[G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 300; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 900
Check 'a click elsewhere closes the picker and sends the day that was clicked' ((WaitGoneWin 'PecoFence.Rename' 3) -and (WaitEv $script:Dt 'event: change due \[2026-12-(?!25)\d\d\] ')) (Ev $script:Dt)
$ed = OpenPicker 0
[G]::Press(0x27); Start-Sleep -Milliseconds 200
[G]::Type('7'); Start-Sleep -Milliseconds 400
[G]::Press(0x0D); Start-Sleep -Milliseconds 800
Check 'the picker opens on the first part of the date: Right goes to the day, and a typed digit sets it' (WaitEv $script:Dt 'event: change due \[2026-12-07\] ') (Ev $script:Dt)
$heard = Count $script:Dt 'ev'
$ed = OpenPicker 0
[G]::Press(0x27); Start-Sleep -Milliseconds 200; [G]::Press(0x26); Start-Sleep -Milliseconds 300
[G]::Press(0x1B); Start-Sleep -Milliseconds 900
Check 'Esc closes the picker and sends nothing' ($ed -ne [IntPtr]::Zero -and (WaitGoneWin 'PecoFence.Rename' 3) -and (Count $script:Dt 'ev') -eq $heard) (Ev $script:Dt)
$ed = OpenPicker 0
[G]::Press(0x25); Start-Sleep -Milliseconds 200; [G]::Press(0x20); Start-Sleep -Milliseconds 400
[G]::Press(0x0D); Start-Sleep -Milliseconds 800
Check 'Left goes to the picker''s box and Space unticks it: no date, change with an empty value' (WaitEv $script:Dt 'event: change due \[\] ') (Ev $script:Dt)
$ed = OpenPicker 0
[G]::Press(0x20); Start-Sleep -Milliseconds 400
[G]::Press(0x0D); Start-Sleep -Milliseconds 800
Check 'a field without a date opens on the box: Space ticks it and a date is back' (WaitEv $script:Dt 'event: change due \[2026-12-\d\d\] ') (Ev $script:Dt)

Case 'a time, and the picker in dark mode'
$ed = OpenPicker 1
[G]::Press(0x26); Start-Sleep -Milliseconds 400
[G]::Press(0x0D); Start-Sleep -Milliseconds 800
Check 'a click on the time opens its picker; Up and Enter send change with the next hour' ($ed -ne [IntPtr]::Zero -and (WaitEv $script:Dt 'event: change at \[10:30\] ')) (Ev $script:Dt)
Pf settings set theme dark | Out-Null; Start-Sleep -Seconds 2
$heard = Count $script:Dt 'ev'
$ed = OpenPicker 0
[G]::Press(0x73); Start-Sleep -Milliseconds 1000
$cal = Calendar
$r = (FenceGet $script:Dt).windowRect
(Crop 'date-picker-dark' ($r.x - 8) ($r.y - 8) ($r.w + 16) ($r.h + [int](120 * $K))).Dispose()
[G]::Press(0x1B); Start-Sleep -Milliseconds 600
$stays = (Popup) -ne [IntPtr]::Zero
[G]::Press(0x1B); Start-Sleep -Milliseconds 800
Check 'in dark mode the picker and its calendar open (Windows draws them light); Esc closes the calendar, Esc again the picker, and nothing is sent' ($ed -ne [IntPtr]::Zero -and $cal -ne [IntPtr]::Zero -and $stays -and (WaitGoneWin 'PecoFence.Rename' 3) -and (Count $script:Dt 'ev') -eq $heard) "calendar=$cal the picker stayed after the first Esc: $stays; $(Ev $script:Dt)"
Pf settings set theme light | Out-Null
[G]::SystemParametersInfoW(0x47, 0, [NullString]::Value, 2) | Out-Null
Check 'no errors in the log' (@(PfLogErrors).Count -eq 0) ((PfLogErrors) -join ' | ')
