# 插件的轻量层, a light plugin's text box typed in on the fence itself (the setting
# tools.ownEditor, off by default; first part: a one-line box). With the kit's test plugin
# assets/plugin-input-ime/ime (a box "q" at top level, a box "c" in a card, a Reset button; it
# writes what it hears as code points):
#   a press opens the box on the fence: no popup window, the fence has the keyboard, the whole
#   text is selected; characters, Left, Right, Home, End with and without Shift, Backspace,
#   Delete, Ctrl+A; the plugin hears input for each change; Enter and Tab close with text,
#   Esc closes and the row keeps its text; a press on another box, on a button and in another
#   program closes the box with its text first; the system caret stands where the caret is
#   drawn; Microsoft Pinyin composes in the row's own text (no window of Windows with the
#   letters), its list stands clear of the word, Space puts the word in once, and a word being
#   composed is kept when the box closes; the open box shows the look's focus line in the four
#   looks, in the colour of the popup's; with the setting off the popup opens as before.
#   run.sh --bin target/wintest-bin-debug tests/plugin-editor.ps1
$Assets = 'C:\pf\kit\assets\plugin-input-ime'
. C:\pf\kit\editbox.ps1
function Reset() { ClickAt (Hit 5); Start-Sleep -Milliseconds 300 }
# The six pixels down the bottom edge of row $r, in its middle, each as "r,g,b".
function EdgeInk($r) {
  $at = At $r 0.5 1.0
  $bmp = [Px]::Grab($at[0], $at[1] - 4, 1, 6)
  $ink = @(0..5 | ForEach-Object { $c = $bmp.GetPixel(0, $_); "$($c.R),$($c.G),$($c.B)" })
  $bmp.Dispose()
  return $ink
}
# How far two pixels "r,g,b" are apart: the greatest difference of a channel.
function Apart([string]$one, [string]$two) {
  $a = @($one -split ',' | ForEach-Object { [int]$_ }); $z = @($two -split ',' | ForEach-Object { [int]$_ })
  if ($a.Count -ne 3 -or $z.Count -ne 3) { return 999 }
  return [Math]::Max([Math]::Abs($a[0] - $z[0]), [Math]::Max([Math]::Abs($a[1] - $z[1]), [Math]::Abs($a[2] - $z[2])))
}
# The pixel of the edge that changed most between two readings of it: how far, and the new pixel.
function EdgeChange($before, $after) {
  $most = -1; $ink = ''
  foreach ($y in 0..5) { $d = Apart $before[$y] $after[$y]; if ($d -gt $most) { $most = $d; $ink = $after[$y] } }
  return @($most, $ink)
}
# The first row of two pictures of one strip of the screen in which half of the pixels or more are
# apart by more than 20 levels (every fourth column is read): where something that came up over
# the strip is seen to begin. -1: no such row.
function SeenTop($one, $two) {
  $cols = @(0..([int][Math]::Floor(($one.Width - 1) / 4)) | ForEach-Object { $_ * 4 })
  foreach ($y in 0..($one.Height - 1)) {
    $n = 0
    foreach ($x in $cols) { $a = $one.GetPixel($x, $y); $z = $two.GetPixel($x, $y); if ((Apart "$($a.R),$($a.G),$($a.B)" "$($z.R),$($z.G),$($z.B)") -gt 20) { $n++ } }
    if ($n * 2 -ge $cols.Count) { return $y }
  }
  return -1
}
# Windows 11 shows a card "Turn on suggestions from Bing" under Microsoft Pinyin's list the first
# time or two an account composes a word, and the card takes the next Space or Enter. It is
# answered "Not now": when a window that came with the word is as tall as the card makes the
# list's (257 px at 100 %, the list alone 72), the button is pressed where it stands in that
# window. True when a card was answered.
function PinyinCard($before) {
  foreach ($w in @([Bx]::Tops() | Where-Object { $before -notcontains $_ })) {
    $r = @(($w -split ' \| ')[1] -split ',' | ForEach-Object { [int]$_ })
    if (($r[3] - $r[1]) -lt 200) { continue }
    Shot 'pinyin-card'
    $k = ($r[3] - $r[1]) / 257.0
    $x = [int]($r[0] + 235 * $k); $y = [int]($r[1] + 194 * $k)
    [G]::MoveTo($x, $y); Start-Sleep -Milliseconds 300; [G]::Click($x, $y); Start-Sleep -Milliseconds 900
    ParkMouse; Start-Sleep -Milliseconds 300
    Log "Microsoft Pinyin's card was up ($w): 'Not now' pressed at $x,$y; new windows after it: $(@([Bx]::Tops() | Where-Object { $before -notcontains $_ }) -join ' ## ')"
    return $true
  }
  return $false
}
# Before the checks: the test's word is composed once, a card that comes with it is answered, and
# the word is dropped again. Where no card comes (Windows 10, a server, an account that has
# answered it) nothing else happens.
function PinyinCardAway($before) {
  Compose 'nihao' | Out-Null; Start-Sleep -Milliseconds 800
  $card = PinyinCard $before
  foreach ($i in 1..3) { if ((Box) -eq 'closed' -or ((Box) -split ' ')[3] -eq '-') { break }; [G]::Press(0x1B); Start-Sleep -Milliseconds 400 }
  Log "Microsoft Pinyin's first word in this account: card $card; box '$(Box)'"
}

Case 'setup'
CloseWindows
$langs = Get-WinUserLanguageList
$script:AddedZh = -not ($langs | Where-Object { $_.LanguageTag -like 'zh-Hans*' })
New-Item -Path 'HKCU:\Software\Microsoft\InputMethod\Settings\CHS' -Force | Out-Null
Set-ItemProperty 'HKCU:\Software\Microsoft\InputMethod\Settings\CHS' -Name 'Default Mode' -Value 0 -Type DWord
if ($script:AddedZh) { $langs.Add('zh-Hans-CN'); Set-WinUserLanguageList $langs -Force }
# Microsoft Pinyin is the language's one input method for the run, whatever else the box has
# installed (with Sogou Pinyin installed the language came with Sogou's).
$langs = Get-WinUserLanguageList; $zh = @($langs | Where-Object { $_.LanguageTag -like 'zh-Hans*' })[0]
if ($zh) { $zh.InputMethodTips.Clear(); $zh.InputMethodTips.Add('0804:{81D4E9C9-1D3B-41BC-9E6C-4B40BF79E35E}{FA550B04-5AD7-411F-A5AC-CA038EC515D7}'); Set-WinUserLanguageList $langs -Force }
Start-Process notepad
$np = WaitWin 'Notepad' 10
[L]::MoveWindow($np, 700, 300, 500, 300, $true) | Out-Null
PfPlacePlugin "$Assets\ime" 'ime'
PfStart -Lang en -Script (DumpScript 400 30 3000) -LogLevel 'pecofence=debug'
Pf settings set tools.enabled true | Out-Null
Pf settings set theme light | Out-Null
Pf settings set tools.ownEditor true | Out-Null
ClearFences | Out-Null
$script:F = PfPluginFence 'Ime' '60,20,420,320' 'ime'
Check 'the test plugin runs and its view shows' (WaitEv 'event: - \| n=\d+ inputs=0 seq= q= c= end' 15) (Ev $script:F)
ParkMouse; Start-Sleep -Seconds 1

Case 'a press opens the box on the fence'
ClickAt (Hit 1)
$b = Box
Check 'no popup window: the fence has the keyboard and its dump names the box' ($b -like '1 - 0..0 - *' -and @([W]::Tops('PecoFence.Rename')).Count -eq 0 -and [Bx]::FgClass() -eq 'PecoFence.Fence') "box '$b'; in front $([Bx]::FgClass()); popups $(@([W]::Tops('PecoFence.Rename')).Count)"
$caret = [Bx]::Caret()
Check 'the system caret stands where the fence draws the caret' ($caret -ne '-' -and $caret -eq ($b -split ' ')[4]) "system caret $caret; the box's caret $(($b -split ' ')[4])"

Case 'typing and the keys'
Keys 'ab'; [G]::Press(0x20); Keys 'cd'
$b = Box
Check 'characters go into the box and the plugin hears each change' ($b -like '1 61,62,20,63,64 5..5 - *' -and (WaitEv ' inputs=5 seq=iiiii q=61,62,20,63,64 ')) "box '$b'; $(Ev $script:F)"
[G]::Press(0x25); [G]::Press(0x25)
$a = Box
[G]::KeyDown(0x10); [G]::Press(0x25); [G]::KeyUp(0x10)
$s = Box
Check 'Left moves the caret, Shift+Left selects' ($a -like '1 * 3..3 *' -and $s -like '1 * 2..3 *') "after Left twice '$a'; after Shift+Left '$s'"
[G]::Press(0x24); $h = Box
[G]::KeyDown(0x10); [G]::Press(0x23); [G]::KeyUp(0x10); $e = Box
Check 'Home goes to the start, Shift+End selects to the end' ($h -like '1 * 0..0 *' -and $e -like '1 * 0..5 *') "after Home '$h'; after Shift+End '$e'"
[G]::Press(0x24); [G]::Press(0x2E); $d = Box
[G]::Press(0x23); [G]::Press(0x08); $k = Box
Check 'Delete takes the character after the caret, Backspace the one before' ($d -like '1 62,20,63,64 0..0 *' -and $k -like '1 62,20,63 3..3 *') "after Home, Delete '$d'; after End, Backspace '$k'"
Chord 0x11 0x41; $all = Box
Keys 'z'; $z = Box
Check 'Ctrl+A selects the whole text and a character takes its place' ($all -like '1 * 0..3 *' -and $z -like '1 7a 1..1 *') "after Ctrl+A '$all'; after z '$z'"
$caret = [Bx]::Caret()
Check 'the system caret followed the typing' ($caret -eq ($z -split ' ')[4]) "system caret $caret; the box's caret $(($z -split ' ')[4])"

Case 'Enter, Esc, Tab'
$seq0 = Field 'seq'
[G]::Press(0x0D)
Check 'Enter closes the box with its text: the plugin hears text after its last input' ((WaitEv 'event: text q=7a \|') -and (Box) -eq 'closed' -and (Field 'seq') -eq "$($seq0)t" -and [Bx]::FgClass() -eq 'PecoFence.Fence') "box '$(Box)'; seq $seq0 -> $(Field 'seq'); in front $([Bx]::FgClass()); $(Ev $script:F)"
ClickAt (Hit 1)
$b = Box
Check 'the box opens again with its whole text selected' ($b -like '1 7a 0..1 - *') "box '$b'"
# (The input of the typed letter has reached the plugin before the order is read: on a box
# fresh from the image it came after, and the check took it for an event of the Esc.)
Keys 'q'; WaitEv 'event: input q=71 \|' 5 | Out-Null; $seq1 = Field 'seq'
[G]::Press(0x1B)
Start-Sleep -Milliseconds 800
Check 'Esc closes the box and its row keeps the text it had: no text event' ((Box) -eq 'closed' -and (Field 'seq') -eq $seq1 -and (Ev $script:F) -notmatch 'event: text') "box '$(Box)'; seq $seq1 -> $(Field 'seq'); $(Ev $script:F)"
ClickAt (Hit 1); Keys 'w'
[G]::Press(0x09)
Check 'Tab closes the box with its text, and the keyboard stays with this fence' ((WaitEv 'event: text q=77 \|') -and (Box) -eq 'closed' -and [Bx]::FgClass() -eq 'PecoFence.Fence') "box '$(Box)'; $(Ev $script:F)"

Case 'a press elsewhere'
Reset
ClickAt (Hit 1); Keys 'ab'
ClickAt (Hit 4)
$b = Box
Check 'a press on another box closes the first with its text, then opens the other' ((Field 'q') -eq '61,62' -and (Field 'seq') -match '^i+t$' -and $b -like '4 - 0..0 *') "box '$b'; $(Ev $script:F)"
Keys 'c'
ClickAt (Hit 5)
Check 'a press on a button closes the box with its text first, then the button acts' ((WaitEv 'event: click reset \|') -and (Box) -eq 'closed') "box '$(Box)'; $(Ev $script:F)"
ClickAt (Hit 1); Keys 'n'
[G]::Click(950, 480); Start-Sleep -Milliseconds 800
Check 'a press in another program closes the box with its text' ((WaitEv 'event: text q=6e \|') -and (Box) -eq 'closed' -and [Bx]::FgClass() -eq 'Notepad') "box '$(Box)'; in front $([Bx]::FgClass()); $(Ev $script:F)"

Case 'Microsoft Pinyin'
Reset
ClickAt (Hit 1)
$layout = LayoutTo '0804'
# (The windows as they are before any word is composed: the list's window of Windows 11 stays
# among the visible windows for a while after a word, with nothing drawn in it.)
$before = [Bx]::Tops()
PinyinCardAway $before
Reset
ClickAt (Hit 1)
$i0 = [int](Field 'inputs')
# (The box is empty: its caret stands where the word will start.)
$c0 = @((((Box) -split ' ')[4]) -split ',' | ForEach-Object { [int]$_ })
$start = $c0[0]
# The candidate list is judged by what is seen of it: Windows 11's list window has a see-through
# margin round the list (19 px at 100 %) that reaches over the word's line, so the window's
# rectangle says nothing there. A strip of the screen right of where the word will stand (past
# the placeholder), from over the caret's line to 40 px under it, is grabbed before the word and
# with the list up: the list begins at the first row where the strip changed.
$strip = @(($start + 110), ($c0[1] - 6), 200, ($c0[2] + 46))
$clear = [Px]::Grab($strip[0], $strip[1], $strip[2], $strip[3])
$b = Compose 'nihao'
# (The card can come at the second word too: answered here, the word stays composed.)
if (PinyinCard $before) { $b = Box }
$wins = @([Bx]::Tops() | Where-Object { $before -notcontains $_ })
$up = [Px]::Grab($strip[0], $strip[1], $strip[2], $strip[3])
$seen = SeenTop $clear $up
$seenY = if ($seen -ge 0) { $strip[1] + $seen } else { -1 }
$clear.Dispose(); $up.Dispose()
Shot 'pinyin-composing'
$p = $b -split ' '
Check 'a word is composed in the row''s own text: the dump names its place, the plugin hears nothing' ($layout -eq '0804' -and $p[3] -eq '0..6' -and $p[1] -eq '6e,69,27,68,61,6f' -and [int](Field 'inputs') -eq $i0) "layout $layout; box '$b'; inputs $i0 -> $(Field 'inputs')"
$caret = @($p[4] -split ',' | ForEach-Object { [int]$_ })
$letters = @($wins | Where-Object { $_ -like 'MSCTFIME Composition*' })
# Clear of the word: the list is seen to begin at the bottom of the caret's line or under it.
$under = $seenY -ge ($caret[1] + $caret[2] - 2)
# The list stands under the word's start, as under today's edit control, not at the caret.
$atStart = @($wins | Where-Object { [Math]::Abs([int]((($_ -split ' \| ')[1] -split ',')[0]) - $start) -le 12 })
Check 'Windows draws no window with the letters, and the candidate list stands clear of the word, at the word''s start' ($wins.Count -ge 1 -and $letters.Count -eq 0 -and $under -and $atStart.Count -ge 1) "the word starts at x $start; caret $($p[4]); the list is seen from y $seenY on; windows $($wins -join ' ## ')"
[G]::Press(0x20)
Check 'Space puts the word into the box: one input with it' ((WaitEv 'event: input q=4f60,597d \|') -and [int](Field 'inputs') -eq $i0 + 1 -and (Box) -like '1 4f60,597d 2..2 - *') "box '$(Box)'; inputs $i0 -> $(Field 'inputs'); $(Ev $script:F)"
[G]::Press(0x0D); Start-Sleep -Milliseconds 600
# (The candidate list of the top box stands over the card: the card's box is typed in, and the
# top box is pressed.)
ClickAt (Hit 4)
$b = Compose 'shijie'
ClickAt (Hit 1)
Check 'a press on another box while a word is composed: the word is kept in the first box, the plugin hears it as input and then text, nothing of it is in the other' ((Field 'c') -match '^73,68,69(,27)?,6a,69,65$' -and (Field 'seq') -match 'it$' -and (Box) -like '1 4f60,597d 0..2 *' -and (Field 'q') -eq '4f60,597d') "box '$(Box)'; $(Ev $script:F)"
[G]::Press(0x1B); Start-Sleep -Milliseconds 500
LayoutTo '0409' | Out-Null

Case 'the focus line'
# The open box shows the look's focus mark, the accent along its bottom edge, as today's popup
# paints it over its box: in the four looks, read from the screen at rest and open.
$marks = @(); $lines = 0; $fence = @{}
foreach ($look in @(@('fluent', 'light'), @('fluent', 'dark'), @('liquidGlass', 'light'), @('liquidGlass', 'dark'))) {
  Pf settings set themeStyle $look[0] | Out-Null; Pf settings set theme $look[1] | Out-Null
  Start-Sleep -Seconds 6
  ParkMouse; Start-Sleep -Milliseconds 600
  $rest = EdgeInk (Hit 1)
  ClickAt (Hit 1); ParkMouse; Start-Sleep -Milliseconds 700
  $open = EdgeInk (Hit 1)
  [G]::Press(0x1B); Start-Sleep -Milliseconds 500
  # (Judged by what changed at the edge, not by how coloured it is: over a wallpaper of one
  # strong colour the box's own ground is as coloured as the accent.)
  $line = EdgeChange $rest $open
  if ($line[0] -ge 40) { $lines++ }
  $fence["$($look -join ' ')"] = $line[1]
  $marks += "$($look -join ' '): the edge changed by $($line[0]) to $($line[1])"
}
Check 'the open box shows the accent line along its bottom edge in the four looks' ($lines -eq 4) ($marks -join '; ')
Pf settings set themeStyle fluent | Out-Null; Pf settings set theme light | Out-Null
Start-Sleep -Seconds 6

Case 'the setting off'
Pf settings set tools.ownEditor false | Out-Null
Start-Sleep -Milliseconds 500
ClickAt (Hit 1)
$pop = WaitWin 'PecoFence.Rename' 5
Check 'with tools.ownEditor off the popup opens as before' ($pop -ne [IntPtr]::Zero -and (Box) -eq 'closed') "popup $pop; box '$(Box)'"
ParkMouse; Start-Sleep -Milliseconds 700
$popup = EdgeInk (Hit 1)
$far = @($popup | ForEach-Object { Apart $_ "$($fence['fluent light'])" } | Sort-Object)[0]
Check 'the popup''s focus line and the line of the box on the fence have one colour' ($far -le 12) "the popup's edge $($popup -join ' '), the fence's line $($fence['fluent light']); apart $far"
[G]::Press(0x1B); Start-Sleep -Milliseconds 500

Case 'the end'
Check 'no errors in the log' (@(PfLogErrors).Count -eq 0) ((PfLogErrors) -join ' | ')
PfQuit
Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force
if ($script:AddedZh) {
  $l = Get-WinUserLanguageList
  $keep = New-WinUserLanguageList ($l[0].LanguageTag)
  foreach ($x in $l) { if ($x.LanguageTag -notlike 'zh-Hans*' -and $x.LanguageTag -ne $l[0].LanguageTag) { $keep.Add($x.LanguageTag) } }
  Set-WinUserLanguageList $keep -Force
}