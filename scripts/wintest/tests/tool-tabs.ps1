# Tool and plugin fences as tabs (0.5.7; feedback #331, #247). Up to 0.5.6 a note, a clock, a script fence
# and a plugin fence took no part in tabs: a drag onto a title row merged nothing and "fence merge" refused
# them. They merge now like fences of icons, in every combination, and the window shows the tool of the
# tab that is shown. On 0.5.6 the checks marked (new) fail.
#   --var Run=M (default)  a note, a clock, a script, a light plugin and two fences of icons: merged by a
#                           drag (a tool onto icons, icons onto a tool, a tool onto a tool) and by the command
#                           line; each tab by a click, Ctrl+Tab and the wheel; what a hidden light plugin is
#                           told; typing in a note that is a tab; a tab torn off and Ctrl+Z; a tool tab deleted
#                           and Ctrl+Z; the tab menu of a tool; 小工具 off and on; drops while a tool is shown;
#                           rolled up; 自动高度; a restart; a snapshot; the configuration exported and imported;
#                           向上展开 with the title row at the bottom (a click on a tab there, 小工具 off, rolled
#                           up, a tab dragged out); a folder fence and a smart fence with a tool; the tabs in a
#                           column on the left.
#   --var Run=W            web plugins as tabs (debug build: the pages are read over CDP): the page of a
#                           hidden tab is kept and is the same page when its tab shows again, it is
#                           suspended after 30 s, three pages in one window, a quick A, B, A, two fences of
#                           one plugin, a tab torn off, a tab deleted, 小工具 off and on, a restart.
#   --var Run=D            the group in the released 0.5.6 and back (manual: run.sh --extra <folder with the
#                           files of the 0.5.6 portable zip>): what 0.5.6 shows of such a configuration, and
#                           that the group is whole again in this build.
#   --var Run=S            every plugin of the store as a tab (manual: run.sh --extra <the folder plugins of
#                           PecoFence-plugins>): each is merged into a fence of icons by the command line, five
#                           to a window, and each tab shows its plugin by a click and by Ctrl+Tab.
#   --var Scale=150         at 150 %, run by tests/free-placement.sh --part A --steps tool-tabs.ps1
#                           (the session is 2400x1350 then; every place and length of the steps times 1.5)
trap { PfTrap $_; continue }
if (-not $Run) { $Run = 'M' }
if (-not $Scale) { $Scale = 100 }
$Q = [int]$Scale / 100
function S($v) { return [int]($v * $Q) }
if ($Scale -ne 100) {
  Case "the desktop at $Scale %"
  Set-Content C:\pf\resize-want.txt "$(S 1600)x$(S 900)@$Scale" -Encoding ASCII
  for ($k = 0; $k -lt 150 -and (Test-Path C:\pf\resize-want.txt); $k++) { Start-Sleep -Seconds 1 }
  Start-Sleep -Seconds 6
}
$wa = [Windows.Forms.Screen]::PrimaryScreen.WorkingArea
# A rect of the 100 % desktop (from the work area's corner) as --rect wants it at the scale of the run.
function SR($x, $y, $w, $h) { return "$($wa.Left + (S $x)),$($wa.Top + (S $y)),$(S $w),$(S $h)" }
function Away() { [G]::MoveTo($wa.Left + (S 1480), $wa.Top + (S 800)); Start-Sleep -Milliseconds 700 }
# What a window's dump line says: what it shows in place of icons (icons, note, clock, rows, web), how many
# web pages it keeps (the shown one and those of hidden tabs), its icons, its first row's text (the dump
# writes the row's spaces as underscores).
function Kind($d) { if ($d -and $d.raw -match ' shows=(\w+)') { return $Matches[1] }; return 'none' }
function Pages($d) { if ($d -and $d.raw -match ' web_pages=(\d+)') { return [int]$Matches[1] }; return -1 }
function Items($d) { if ($d -and $d.raw -match ' items=(\d+)') { return [int]$Matches[1] }; return -1 }
function Row0($d) { if ($d -and $d.raw -match ' row0="((?:[^"\\]|\\.)*)"') { return ($Matches[1] -replace '_', ' ') }; return '' }
function Shown($d) { if (-not $d) { return '' }; FenceIds; return "$($IdTitle[$d.active])" }
function Strip($d) { if (-not $d) { return 'no window' }; return (@($d.tabs) -join ',') }
function SameSet($d, $names) { return ($d -and ((@($d.tabs) | Sort-Object) -join ',') -eq ((@($names) | Sort-Object) -join ',')) }
function State($name) { $d = DumpOf $name; if (-not $d) { return 'no window' }; return "tabs $(Strip $d) | shows $(Shown $d) as $(Kind $d), $(Items $d) icons, $(Pages $d) pages, row '$(Row0 $d)'" }
# The title row is at the window's top, or at its bottom in a fence that opened upward (the dump's row_top).
function TitleY($d) { return [int]($d.t + $d.oy + [int](DumpVal $d 'row_top') + (S 18)) }
function TabX($d, $name) { $i = [array]::IndexOf(@($d.tabs), $name); if ($i -lt 0 -or @($d.rects).Count -le $i) { return -1 }; return [int]($d.l + $d.ox + ($d.rects[$i][0] + $d.rects[$i][1] / 2) * $Q) }
function ClickTab($group, $name, $ms = 900) {
  $d = DumpOf $group; $x = TabX $d $name
  if ($x -lt 0) { Log "ClickTab: no tab $name in $(Strip $d)"; return }
  [G]::Click($x, (TitleY $d)); Start-Sleep -Milliseconds $ms
  if ($ms -ge 500) { Away }
}
# The window of $group shows the tab $name as the kind of thing that fence is, and no icons under a tool.
function Right($group, $name) {
  $d = DumpOf $group
  $ok = ($d -and (Shown $d) -eq $name -and (Kind $d) -eq $Want[$name])
  if ($ok -and $Want[$name] -ne 'icons') { $ok = ((Items $d) -eq 0) }
  return $ok
}
# The title row of the window that shows $from is dragged onto the title row of the one that shows $to.
function DragOnto($from, $to, $toX) {
  $a = DumpOf $from; $b = DumpOf $to
  $x0 = $a.l + (S 60); $y0 = TitleY $a; $x1 = $b.l + (S $toX); $y1 = TitleY $b
  [G]::MoveTo($x0, $y0); Start-Sleep -Milliseconds 300; MDown; Start-Sleep -Milliseconds 150
  Glide $x0 $y0 $x1 $y1 24 30; Start-Sleep -Milliseconds 900; MUp; Start-Sleep -Milliseconds 1500; Away
}
function CtrlZ() { [G]::KeyDown(0x11); [G]::Press(0x5A); [G]::KeyUp(0x11); Start-Sleep -Seconds 2 }
function SubPick($parent, $row) {
  MenuPick $parent | Out-Null; Start-Sleep -Milliseconds 700
  foreach ($m in @([W]::Tops('#32768'))) { if (MenuPoint $m $row) { return (MenuPick $row $m) } }
  Log "no row $row in a submenu of $parent"; CloseMenus; return $null
}
function WaitCount($regex, $min, $sec = 10) {
  for ($i = 0; $i -lt $sec * 4; $i++) { $n = LogCount $regex; if ($n -ge $min) { return $n }; Start-Sleep -Milliseconds 250 }
  return (LogCount $regex)
}
function Finish() {
  ClearFences | Out-Null
  Check 'no error in the log' (@(PfLogErrors).Count -eq 0) "$(@(PfLogErrors) | Select-Object -First 3)"
  PfQuit
  [Anim]::Set($AnimWas)
  if ($Scale -ne 100) {
    Set-Content C:\pf\resize-want.txt '1600x900' -Encoding ASCII
    for ($k = 0; $k -lt 150 -and (Test-Path C:\pf\resize-want.txt); $k++) { Start-Sleep -Seconds 1 }
  }
}

if ($Run -eq 'M') {
  Case 'setup'
  CloseWindows
  $AnimWas = [Anim]::Get(); [Anim]::Set($true)
  PfPlacePlugin 'C:\pf\kit\assets\tab-probe' 'tab-probe'
  PfStart -Script (DumpScript 250 30) -Lang zh-CN
  Pf settings set featureTips false | Out-Null
  Pf settings set tools.enabled true | Out-Null
  Pf settings set rollUp.switchTabOnHover false | Out-Null
  ClearFences | Out-Null
  $fa = DeskFile 'tt-a.txt'; $fb = DeskFile 'tt-b.txt'; $fc = DeskFile 'tt-c.txt'; $fd = DeskFile 'tt-d.txt'; $fe = DeskFile 'tt-e.txt'
  # The folder of case M20, made now: a smart fence asks Everything where it is installed, whose index
  # takes a moment to have new files (a fence made right after its files showed none of them for a minute).
  New-Item -ItemType Directory -Force "$PfRun\tt-folder" | Out-Null
  Set-Content "$PfRun\tt-folder\one.txt" 'one'; Set-Content "$PfRun\tt-folder\two.txt" 'two'
  Start-Sleep -Seconds 2
  $before = VisFences
  Pf fence create --title Files --rect (SR 60 60 760 300) | Out-Null
  Pf item move $fa --to Files | Out-Null; Pf item move $fb --to Files | Out-Null
  Pf fence create --tool note --title Note --text "[ ] first to-do$([char]10)second line" --rect (SR 60 420 320 220) | Out-Null
  Pf fence create --tool clock --title Clock --rect (SR 420 420 260 150) | Out-Null
  Set-Content C:\pf\run\tt-hello.cmd '@echo hello from the script' -Encoding ASCII
  Pf fence create --script C:\pf\run\tt-hello.cmd --title Script --rect (SR 720 420 320 180) | Out-Null
  $probe = PfPluginFence 'Probe' (SR 1080 420 320 180) 'tab-probe'
  Pf fence create --title More --rect (SR 880 60 300 200) | Out-Null
  Pf item move $fc --to More | Out-Null
  Start-Sleep -Seconds 4
  $Want = @{ Files = 'icons'; Note = 'note'; Clock = 'clock'; Script = 'rows'; Probe = 'rows'; More = 'icons' }
  function Probe() { $o = FenceOut $probe; if ($o -match 'shows (\d+) hides (\d+) ticks (\d+)') { return @([int]$Matches[1], [int]$Matches[2], [int]$Matches[3]) }; return @(-1, -1, -1) }
  function NoteText() { return "$((FenceGet Note).noteText)" -replace "$([char]10)", ' / ' }
  Away
  $all = 'Files', 'Note', 'Clock', 'Script', 'Probe', 'More'
  $alone = @($all | Where-Object { $d = DumpOf $_; -not $d -or (Kind $d) -ne $Want[$_] })
  Check 'six fences, each in its own window and showing its kind' ($alone.Count -eq 0) (($all | ForEach-Object { "$_ : $(State $_)" }) -join ' ; ')

  Case 'M1 a tool fence dragged onto a fence of icons'
  DragOnto 'Note' 'Files' 300
  $d = DumpOf 'Files'
  Check 'M1 (new) the note is a tab of the fence of icons' (SameSet $d @('Files', 'Note')) (State 'Files')
  Shot 'm1-note-on-files'
  ClickTab 'Files' 'Note'
  Check 'M1 (new) its tab shows the note, and no icon under it' (Right 'Files' 'Note') (State 'Files')
  ClickTab 'Files' 'Files'
  Check 'M1 (new) the first tab shows its two icons again' ((Right 'Files' 'Files') -and (Items (DumpOf 'Files')) -eq 2) (State 'Files')

  Case 'M2 a fence of icons dragged onto a tool fence'
  DragOnto 'More' 'Clock' 130
  Check 'M2 (new) the fence of icons is a tab of the clock''s window' (SameSet (DumpOf 'Clock') @('Clock', 'More')) (State 'Clock')
  ClickTab 'Clock' 'More'
  Check 'M2 (new) its tab shows its icon' ((Right 'Clock' 'More') -and (Items (DumpOf 'Clock')) -eq 1) (State 'Clock')
  ClickTab 'Clock' 'Clock'
  Check 'M2 (new) the clock''s tab shows the clock' (Right 'Clock' 'Clock') (State 'Clock')
  Shot 'm2-icons-on-clock'

  Case 'M3 a tool fence dragged onto a tool fence'
  DragOnto 'Script' 'Probe' 160
  Check 'M3 (new) the script fence is a tab of the plugin''s window' (SameSet (DumpOf 'Probe') @('Probe', 'Script')) (State 'Probe')
  ClickTab 'Probe' 'Script'
  Check 'M3 (new) its tab shows the script''s line' ((Right 'Probe' 'Script') -and (Row0 (DumpOf 'Probe')) -match 'hello from the script') (State 'Probe')
  ClickTab 'Probe' 'Probe'
  Check 'M3 (new) the plugin''s tab shows the plugin''s row' ((Right 'Probe' 'Probe') -and (Row0 (DumpOf 'Probe')) -match '^probe shows') (State 'Probe')

  Case 'M4 the command line'
  $r1 = "$(Pf fence merge Probe --into Files)"; Start-Sleep -Seconds 2
  $r2 = "$(Pf fence merge Clock --into Files)"; Start-Sleep -Seconds 2
  Check 'M4 (new) fence merge takes a group with tools: one window with the six tabs' (SameSet (DumpOf 'Files') $all) "$(State 'Files') | replies: $r1 | $r2"
  Check 'M4 the six fences share one window' ((VisFences) -eq $before + 1) "fence windows before the six were made $before, now $(VisFences)"
  Shot 'm4-six-tabs'

  Case 'M5 each tab by a click'
  foreach ($t in @((DumpOf 'Files').tabs)) {
    ClickTab 'Files' $t
    Check "M5 (new) a click on $t shows it as $($Want[$t])" (Right 'Files' $t) (State 'Files')
    Shot "m5-$t"
  }

  Case 'M6 Ctrl+Tab and the wheel'
  ClickTab 'Files' 'Files'
  $d = DumpOf 'Files'
  [G]::Click((TabX $d 'Files'), (TitleY $d)); Start-Sleep -Milliseconds 500; Away
  $seen = @(); $wrong = @()
  foreach ($k in 1..6) {
    Chord 0x11 0x09; Start-Sleep -Milliseconds 900
    $n = Shown (DumpOf 'Files'); $seen += $n
    if (-not (Right 'Files' $n)) { $wrong += "$n : $(State 'Files')" }
  }
  Check 'M6 (new) Ctrl+Tab goes through the six tabs and each shows its kind' ((@($seen | Sort-Object -Unique).Count -eq 6) -and $wrong.Count -eq 0) "seen $($seen -join ' > ') | wrong: $($wrong -join ' ; ')"
  $d = DumpOf 'Files'; $seen = @(Shown $d); $wrong = @()
  foreach ($k in 1..3) {
    Wheel (TabX $d (Shown $d)) (TitleY $d) -1; Start-Sleep -Milliseconds 900
    $n = Shown (DumpOf 'Files'); $seen += $n
    if (-not (Right 'Files' $n)) { $wrong += "$n : $(State 'Files')" }
  }
  Away
  Check 'M6 (new) the wheel over the strip goes on tab by tab and each shows its kind' ((@($seen | Sort-Object -Unique).Count -eq 4) -and $wrong.Count -eq 0) "seen $($seen -join ' > ') | wrong: $($wrong -join ' ; ')"

  Case 'M7 the light plugin while its tab is hidden'
  ClickTab 'Files' 'Probe'; Start-Sleep -Seconds 3
  $p1 = Probe; Start-Sleep -Seconds 3; $p2 = Probe
  Check 'M7 shown, its timer runs' ($p2[2] -gt $p1[2]) "ticks $($p1[2]) then $($p2[2])"
  ClickTab 'Files' 'Files'; Start-Sleep -Seconds 2
  $p3 = Probe; Start-Sleep -Seconds 4; $p4 = Probe
  Check 'M7 (new) another tab shown: the plugin is told hide, once' ($p3[1] -eq $p2[1] + 1 -and $p3[0] -eq $p2[0]) "shows/hides $($p2[0])/$($p2[1]) then $($p3[0])/$($p3[1])"
  Check 'M7 (new) its timer waits while it is hidden' ($p4[2] -eq $p3[2]) "ticks $($p3[2]) then $($p4[2]) after 4 s"
  ClickTab 'Files' 'Probe'; Start-Sleep -Seconds 3
  $p5 = Probe
  Check 'M7 (new) its tab shown again: told show, once, and the timer goes on' ($p5[0] -eq $p4[0] + 1 -and $p5[1] -eq $p4[1] -and $p5[2] -gt $p4[2]) "shows/hides/ticks $($p4 -join '/') then $($p5 -join '/')"
  Check 'M7 the window shows the row of now' ((Row0 (DumpOf 'Files')) -match "ticks $($p5[2])|ticks $($p5[2] + 1)|ticks $($p5[2] + 2)") (State 'Files')

  Case 'M7 the text colour changes while the plugin''s tab is hidden'
  # pf.theme is the fence's text colour: dark when the text is light. Over the bright wallpaper the text
  # stays dark in the dark theme too, so the dark theme comes with Windows' dark wallpaper here.
  $th0 = "$([regex]::Match((FenceOut $probe), 'theme \w+').Value)"
  ClickTab 'Files' 'Files'
  [G]::SystemParametersInfoW(0x14, 0, 'C:\Windows\Web\Wallpaper\Windows\img19.jpg', 3) | Out-Null; Start-Sleep -Seconds 2
  Pf settings set theme dark | Out-Null; Start-Sleep -Seconds 6
  ClickTab 'Files' 'Probe'; Start-Sleep -Seconds 3
  $th1 = "$([regex]::Match((FenceOut $probe), 'theme \w+').Value)"
  Shot 'm7-dark'
  [G]::SystemParametersInfoW(0x14, 0, 'C:\Windows\Web\Wallpaper\Windows\img0.jpg', 3) | Out-Null; Start-Sleep -Seconds 2
  Pf settings set theme light | Out-Null; Start-Sleep -Seconds 6
  $th2 = "$([regex]::Match((FenceOut $probe), 'theme \w+').Value)"
  Check 'M7 (new) shown again, the plugin knows that the text is light now (dark); changed back while it shows, light' ($th0 -eq 'theme light' -and $th1 -eq 'theme dark' -and $th2 -eq 'theme light') "before $th0 | shown after the change $th1 | changed back while shown $th2"

  Case 'M8 a note typed in while it is a tab'
  ClickTab 'Files' 'Note'
  $d = DumpOf 'Files'
  [G]::Click($d.l + (S 150), $d.t + (S 36) + (S 34)); $ed = WaitWin 'PecoFence.NoteEdit' 5 -Hidden
  Check 'M8 a click on a line of the note opens its editor' ($ed -ne [IntPtr]::Zero) "editor=$ed"
  [G]::Press(0x23); [G]::Type(' typed'); Start-Sleep -Milliseconds 400
  Wheel (TabX $d 'Note') (TitleY $d) -1; Start-Sleep -Milliseconds 900
  Check 'M8 (new) the wheel over the strip switches no tab away under the editor' ((Shown (DumpOf 'Files')) -eq 'Note' -and (WaitWin 'PecoFence.NoteEdit' 1 -Hidden) -ne [IntPtr]::Zero) (State 'Files')
  ClickTab 'Files' 'Files'
  Check 'M8 (new) a click on another tab ends the editor, keeps the text and shows that tab' ((WaitGoneWin 'PecoFence.NoteEdit' 3) -and (NoteText) -match 'typed' -and (Right 'Files' 'Files')) "note: $(NoteText) | $(State 'Files')"
  ClickTab 'Files' 'Note'
  Check 'M8 (new) the note''s tab shows the note again' (Right 'Files' 'Note') (State 'Files')

  Case 'M9 a tab torn off, and Ctrl+Z'
  $d = DumpOf 'Files'; $order = Strip $d
  $x = TabX $d 'Note'; $y = TitleY $d
  [G]::MoveTo($x, $y); Start-Sleep -Milliseconds 300; MDown; Start-Sleep -Milliseconds 150
  Glide $x $y ($x + (S 60)) ($d.b + (S 200)) 24 30; Start-Sleep -Milliseconds 600; MUp; Start-Sleep -Milliseconds 1500
  $n = DumpOf 'Note'
  Check 'M9 (new) the note dragged out of the strip has a window of its own and shows the note' ($n -and @($n.tabs).Count -le 1 -and (Kind $n) -eq 'note' -and -not (@((DumpOf 'Files').tabs) -contains 'Note')) "Note: $(State 'Note') | group: $(State 'Files')"
  Shot 'm9-torn-off'
  if ($n -and @($n.tabs).Count -le 1) { [G]::Click($n.l + (S 60), (TitleY $n)); Start-Sleep -Milliseconds 500 }
  CtrlZ; Away
  Check 'M9 (new) Ctrl+Z puts it back where it was in the strip' ((Strip (DumpOf 'Files')) -eq $order) "before $order | now $(State 'Files')"

  Case 'M10 a tool tab deleted from its menu, and Ctrl+Z'
  $d = DumpOf 'Files'; $order = Strip $d
  [G]::RClick((TabX $d 'Script'), (TitleY $d)); Start-Sleep -Milliseconds 700
  $h = MenuWin
  $rows = MenuTexts $h
  Check 'M10 (new) the menu of a tool''s tab has 标签页' ($rows -match '标签页') $rows
  MenuPick '删除栅栏' $h | Out-Null; Start-Sleep -Seconds 2; Away
  FenceIds
  Check 'M10 (new) 删除栅栏 on the script''s tab takes that tab away alone' (-not $Id.ContainsKey('Script') -and (SameSet (DumpOf 'Files') @($all | Where-Object { $_ -ne 'Script' }))) (State 'Files')
  $d = DumpOf 'Files'; [G]::Click((TabX $d (Shown $d)), (TitleY $d)); Start-Sleep -Milliseconds 500
  CtrlZ; Away
  Check 'M10 (new) Ctrl+Z brings the script fence back as the tab it was' ((Strip (DumpOf 'Files')) -eq $order) "before $order | now $(State 'Files')"
  ClickTab 'Files' 'Script'; Start-Sleep -Seconds 3
  Check 'M10 (new) and it shows the script''s line' ((Right 'Files' 'Script') -and (Row0 (DumpOf 'Files')) -match 'hello from the script') (State 'Files')

  Case 'M11 the tab menu of a tool: torn off, undone and merged from the menu'
  $d = DumpOf 'Files'; $order = Strip $d
  [G]::RClick((TabX $d 'Probe'), (TitleY $d)); Start-Sleep -Milliseconds 700
  $got = SubPick '标签页' '拆出为独立栅栏'; Start-Sleep -Seconds 2; Away
  $p = DumpOf 'Probe'
  Check 'M11 (new) 标签页 › 拆出为独立栅栏 gives the plugin a window of its own' ($got -and $p -and @($p.tabs).Count -le 1 -and (Kind $p) -eq 'rows') "picked '$got' | $(State 'Probe')"
  if ($p -and @($p.tabs).Count -le 1) {
    [G]::RClick($p.l + (S 60), (TitleY $p)); Start-Sleep -Milliseconds 700
    $h = MenuWin; $rows = MenuTexts $h
    Check 'M11 (new) the menu of a tool fence has 撤销 after that step' ($rows -match '撤销') $rows
    MenuPick '撤销' $h | Out-Null; Start-Sleep -Seconds 2; Away
    Check 'M11 (new) 撤销 puts the tab back' ((Strip (DumpOf 'Files')) -eq $order) "before $order | now $(State 'Files')"
  }
  Pf fence detach Probe | Out-Null; Start-Sleep -Seconds 2
  $p = DumpOf 'Probe'
  if ($p) {
    [G]::RClick($p.l + (S 60), (TitleY $p)); Start-Sleep -Milliseconds 700
    MenuPick '标签页' | Out-Null; Start-Sleep -Milliseconds 700
    $subs = @([W]::Tops('#32768') | ForEach-Object { MenuTexts $_ }) -join ' || '
    CloseMenus
    Check 'M11 (new) the menu of a tool fence alone offers 合并到…' ($subs -match '合并到') $subs
  }
  Pf fence merge Probe --into Files | Out-Null; Start-Sleep -Seconds 2

  Case 'M12 小工具 off and on'
  Pf fence create --tool note --title SoloA --text 'alone' --rect (SR 60 420 300 160) | Out-Null
  Pf fence create --tool note --title SoloB --text 'pair one' --rect (SR 400 420 300 160) | Out-Null
  Pf fence create --tool note --title SoloC --text 'pair two' --rect (SR 740 420 300 160) | Out-Null
  Pf fence merge SoloC --into SoloB | Out-Null; Start-Sleep -Seconds 2
  ClickTab 'Files' 'Note'
  $t0 = (Probe)[2]
  Pf settings set tools.enabled false | Out-Null; Start-Sleep -Seconds 3
  $d = DumpOf 'Files'
  Check 'M12 off: a tool fence alone has no window' (-not (DumpOf 'SoloA')) (State 'SoloA')
  Check 'M12 (new) off: a group of tools alone has no window' (-not (DumpOf 'SoloB')) (State 'SoloB')
  Check 'M12 (new) off: the group with fences of icons keeps its window and every tab' (SameSet $d $all) (State 'Files')
  Check 'M12 (new) off: the note''s tab shows one line that says 小工具 is switched off' ((Shown $d) -eq 'Note' -and (Kind $d) -eq 'rows' -and (Row0 $d) -match '小工具已关闭') (State 'Files')
  Shot 'm12-off'
  ClickTab 'Files' 'Probe'; Start-Sleep -Seconds 3
  $d = DumpOf 'Files'
  Check 'M12 (new) off: the plugin''s tab says the same and the plugin does not run' ((Row0 $d) -match '小工具已关闭' -and (Probe)[2] -le $t0 + 1) "$(State 'Files') | ticks $t0 then $((Probe)[2])"
  ClickTab 'Files' 'Files'
  Check 'M12 off: the tab of icons shows its icons' ((Right 'Files' 'Files') -and (Items (DumpOf 'Files')) -eq 2) (State 'Files')
  ClickTab 'Files' 'Note'
  Pf settings set tools.enabled true | Out-Null; Start-Sleep -Seconds 3
  Check 'M12 on again: the note''s tab shows the note' (Right 'Files' 'Note') (State 'Files')
  Check 'M12 on again: the tool fences alone are back' ((DumpOf 'SoloA') -and (SameSet (DumpOf 'SoloB') @('SoloB', 'SoloC'))) "$(State 'SoloA') | $(State 'SoloB')"
  ClickTab 'Files' 'Probe'; Start-Sleep -Seconds 4
  Check 'M12 on again: the plugin runs and its tab shows its row' ((Row0 (DumpOf 'Files')) -match '^probe shows') (State 'Files')
  Pf fence delete SoloA | Out-Null; Pf fence delete SoloB | Out-Null; Pf fence delete SoloC | Out-Null; Start-Sleep -Seconds 1

  Case 'M13 drops while a tool is shown'
  Pf fence create --title Src --rect (SR 60 420 300 200) | Out-Null
  Pf item move $fd --to Src | Out-Null; Pf item move $fe --to Src | Out-Null; Start-Sleep -Seconds 2
  ClickTab 'Files' 'Note'
  $s = DumpOf 'Src'; $d = DumpOf 'Files'
  $ix = $s.l + (S 50); $iy = $s.t + (S 36) + (S 45)
  [G]::MoveTo($ix, $iy); Start-Sleep -Milliseconds 300; MDown; Start-Sleep -Milliseconds 150
  Glide $ix $iy (TabX $d 'More') (TitleY $d) 20 20; Start-Sleep -Milliseconds 150; MUp; Start-Sleep -Seconds 2; Away
  $inMore = @('tt-d.txt', 'tt-e.txt' | Where-Object { (ItemFence $_) -eq 'More' })
  Check 'M13 (new) a quick drop on the tab of a fence of icons lands in that fence' ($inMore.Count -eq 1) "tt-d in $(ItemFence 'tt-d.txt'), tt-e in $(ItemFence 'tt-e.txt') | $(State 'Files')"
  ClickTab 'Files' 'Note'
  $s = DumpOf 'Src'; $d = DumpOf 'Files'
  [G]::MoveTo($ix, $iy); Start-Sleep -Milliseconds 300; MDown; Start-Sleep -Milliseconds 150
  Glide $ix $iy ($d.l + (S 380)) ($d.t + (S 200)) 20 20; Start-Sleep -Milliseconds 300; MUp; Start-Sleep -Seconds 2; Away
  $left = @('tt-d.txt', 'tt-e.txt' | Where-Object { (ItemFence $_) -eq 'Src' })
  Check 'M13 a drop on the note itself moves nothing' ($left.Count -eq 1 -and (Right 'Files' 'Note')) "tt-d in $(ItemFence 'tt-d.txt'), tt-e in $(ItemFence 'tt-e.txt') | $(State 'Files')"
  Pf fence delete Src | Out-Null; Start-Sleep -Seconds 1

  Case 'M14 rolled up and open again'
  ClickTab 'Files' 'Clock'
  Pf fence roll Files | Out-Null; Start-Sleep -Seconds 2
  $d = DumpOf 'Files'
  Check 'M14 (new) rolled up, the row shows the six tabs' ($d.rolled -and (SameSet $d $all)) (State 'Files')
  Check 'M14 (new) and the pills keep their names: the clock''s time takes no title''s place in a group' ($d.raw -match ' rolled_caption=None') "$([regex]::Match($d.raw, ' rolled_caption=\S+').Value)"
  Shot 'm14-rolled'
  Pf fence unroll Files | Out-Null; Start-Sleep -Seconds 2
  Check 'M14 (new) open again, it shows the clock' ((Right 'Files' 'Clock') -and -not (DumpOf 'Files').rolled) (State 'Files')

  Case 'M15 自动高度 on the group'
  ClickTab 'Files' 'Files'
  $set = "$(Pf fence set Files autoHeight true)"; Start-Sleep -Seconds 2
  $h1 = (DumpOf 'Files').b - (DumpOf 'Files').t
  ClickTab 'Files' 'Note'; Start-Sleep -Seconds 1
  $h2 = (DumpOf 'Files').b - (DumpOf 'Files').t
  ClickTab 'Files' 'Files'; Start-Sleep -Seconds 1
  $h3 = (DumpOf 'Files').b - (DumpOf 'Files').t
  Check 'M15 the window follows the one row of icons' ($h1 -lt (S 300) -and $h1 -gt (S 100)) "height $h1 px | $set"
  Check 'M15 (new) the height stays while the note is shown, and with the icons again' ($h2 -eq $h1 -and $h3 -eq $h1) "icons $h1, note $h2, icons $h3"
  Pf fence set Files autoHeight false | Out-Null
  Pf fence move Files --rect (SR 60 60 760 300) | Out-Null; Start-Sleep -Seconds 1

  Case 'M16 a restart'
  ClickTab 'Files' 'Probe'; Start-Sleep -Seconds 2
  $order = Strip (DumpOf 'Files')
  PfQuit
  PfStart -Script (DumpScript 250 10) -Lang zh-CN
  Start-Sleep -Seconds 6
  $d = DumpOf 'Files'
  Check 'M16 (new) after a restart the group has its six tabs in the same order' ((Strip $d) -eq $order) "before $order | now $(State 'Files')"
  Check 'M16 (new) it shows the plugin''s tab and the plugin runs' ((Right 'Files' 'Probe') -and (Row0 $d) -match '^probe shows') (State 'Files')
  ClickTab 'Files' 'Note'
  Check 'M16 (new) the note has its text' ((Right 'Files' 'Note') -and (NoteText) -match 'typed') "note: $(NoteText) | $(State 'Files')"

  Case 'M17 a snapshot'
  $order = Strip (DumpOf 'Files')
  Pf snapshot save 'tool-tabs' | Out-Null
  $snap = @(Snaps | Where-Object { $_.name -eq 'tool-tabs' })[0]
  Pf fence detach Note | Out-Null; Pf fence detach Clock | Out-Null; Start-Sleep -Seconds 2
  $apart = Strip (DumpOf 'Files')
  Pf snapshot restore $snap.id | Out-Null; Start-Sleep -Seconds 3
  Check 'M17 (new) a restored snapshot brings the tool tabs back into the group, in their order' ((Strip (DumpOf 'Files')) -eq $order -and $apart -ne $order) "saved $order | torn apart $apart | restored $(State 'Files')"
  ClickTab 'Files' 'Clock'
  Check 'M17 (new) and the clock''s tab shows the clock' (Right 'Files' 'Clock') (State 'Files')

  Case 'M18 the configuration exported and imported'
  $file = "$PfRun\tool-tabs-export.json"
  Pf config export $file | Out-Null
  Pf fence detach Note | Out-Null; Start-Sleep -Seconds 1
  $imp = "$(Pf config import $file)"; Start-Sleep -Seconds 4
  $d = DumpOf 'Files'
  $held = "$(Pf settings get tools.enabled)"
  Check 'M18 (new) the imported configuration has the group with its tabs in their order' ((Strip $d) -eq $order) "exported $order | imported $(State 'Files') | tools.enabled $held"
  # An import with script fences switches 小工具 off until the user turns it on (the scripts wait).
  Pf settings set tools.enabled true | Out-Null; Start-Sleep -Seconds 3
  ClickTab 'Files' 'Note'
  Check 'M18 (new) with 小工具 on, the note''s tab shows the note with its text' ((Right 'Files' 'Note') -and (NoteText) -match 'typed') "note: $(NoteText) | $(State 'Files')"

  Case 'M19 向上展开: the title row at the bottom of a group with tools'
  ClickTab 'Files' 'Files'
  Pf fence set Files autoHeight true | Out-Null; Start-Sleep -Seconds 2
  ClickTab 'Files' 'Note'
  Pf fence set Files expandUpward true | Out-Null; Start-Sleep -Seconds 2
  $r0 = DumpOf 'Files'
  Check 'M19 set on the open group, the row with the tabs goes to the bottom and the window keeps its place' ((DumpVal $r0 'title_below') -eq 'true' -and (Right 'Files' 'Note')) "window $($r0.t)..$($r0.b) row_top $(DumpVal $r0 'row_top') | $(State 'Files')"
  Shot 'm19-row-below'
  $wrong = @()
  foreach ($t in 'Probe', 'Files', 'Clock', 'Note') { ClickTab 'Files' $t; if (-not (Right 'Files' $t)) { $wrong += "$t : $(State 'Files')" } }
  Check 'M19 (new) a click on a tab in the row at the bottom shows that tab as its kind' ($wrong.Count -eq 0) "wrong: $($wrong -join ' ; ') | $(State 'Files')"
  Pf settings set tools.enabled false | Out-Null; Start-Sleep -Seconds 3
  $d = DumpOf 'Files'
  Check 'M19 (new) 小工具 off: the note''s tab says so above the row at the bottom' ((Shown $d) -eq 'Note' -and (Row0 $d) -match '小工具已关闭' -and (DumpVal $d 'title_below') -eq 'true') (State 'Files')
  Shot 'm19-off'
  Pf settings set tools.enabled true | Out-Null; Start-Sleep -Seconds 3
  Pf fence roll Files | Out-Null; Start-Sleep -Seconds 2
  $r1 = DumpOf 'Files'
  Pf fence unroll Files | Out-Null; Start-Sleep -Seconds 2
  $r2 = DumpOf 'Files'
  Check 'M19 (new) rolled up, the row rests at the bottom edge; opened, the window has the place and the height it had, and shows the note' ($r1.rolled -and $r1.b -eq $r0.b -and ($r1.b - $r1.t) -lt (S 60) -and $r2.t -eq $r0.t -and $r2.b -eq $r0.b -and (Right 'Files' 'Note')) "open $($r0.t)..$($r0.b), rolled $($r1.t)..$($r1.b), open again $($r2.t)..$($r2.b) | $(State 'Files')"
  # A tab dragged up out of the row at the bottom.
  $d = DumpOf 'Files'; $order = Strip $d
  $x = TabX $d 'Note'; $y = TitleY $d
  [G]::MoveTo($x, $y); Start-Sleep -Milliseconds 300; MDown; Start-Sleep -Milliseconds 150
  Glide $x $y ($x + (S 700)) ($d.t + (S 400)) 24 30; Start-Sleep -Milliseconds 600; MUp; Start-Sleep -Milliseconds 1500
  $n = DumpOf 'Note'
  Check 'M19 (new) the note dragged out of the row at the bottom has a window of its own and shows the note' ($n -and @($n.tabs).Count -le 1 -and (Kind $n) -eq 'note' -and -not (@((DumpOf 'Files').tabs) -contains 'Note')) "Note: $(State 'Note') | group: $(State 'Files')"
  if ($n -and @($n.tabs).Count -le 1) { [G]::Click($n.l + (S 60), (TitleY $n)); Start-Sleep -Milliseconds 500 }
  CtrlZ; Away
  Check 'M19 (new) Ctrl+Z puts it back where it was in the strip' ((Strip (DumpOf 'Files')) -eq $order) "before $order | now $(State 'Files')"
  Pf fence set Files expandUpward false | Out-Null; Pf fence set Files autoHeight false | Out-Null
  Pf fence move Files --rect (SR 60 60 760 300) | Out-Null; Start-Sleep -Seconds 1

  Case 'M20 a folder fence and a smart fence with a tool'
  Pf fence create --portal "$PfRun\tt-folder" --title Folder --rect (SR 60 420 420 240) | Out-Null
  Pf fence create --title Smart --smart-folder "$PfRun\tt-folder" --ext txt --rect (SR 520 420 420 240) | Out-Null
  Pf fence create --tool note --title Memo --text 'beside a folder' --rect (SR 980 420 300 200) | Out-Null
  Start-Sleep -Seconds 3
  DragOnto 'Memo' 'Folder' 250
  $r3 = "$(Pf fence merge Smart --into Memo)"; Start-Sleep -Seconds 2
  $Want['Folder'] = 'icons'; $Want['Smart'] = 'icons'; $Want['Memo'] = 'note'
  Check 'M20 (new) a note dragged onto a folder fence and a smart fence merged into the note: one window of three tabs' (SameSet (DumpOf 'Folder') @('Folder', 'Memo', 'Smart')) "$(State 'Folder') | $($r3.Substring(0, [math]::Min(60, $r3.Length)))"
  foreach ($t in 'Folder', 'Memo', 'Smart') {
    ClickTab 'Folder' $t; Start-Sleep -Seconds 1
    Check "M20 (new) a click on $t shows it as $($Want[$t])" ((Right 'Folder' $t) -and ($Want[$t] -ne 'icons' -or (Items (DumpOf 'Folder')) -eq 2)) (State 'Folder')
  }

  Case 'M21 the tabs in a column on the left'
  Pf settings set tabBar left | Out-Null; Start-Sleep -Seconds 3
  # In the column a tab's rect is (y, height) in DIPs from the window's top.
  function ClickRow($group, $name) {
    $d = DumpOf $group; $i = [array]::IndexOf(@($d.tabs), $name)
    if ($i -lt 0 -or @($d.rects).Count -le $i) { Log "ClickRow: no row $name in $(Strip $d)"; return }
    [G]::Click($d.l + $d.ox + (S 40), [int]($d.t + $d.oy + ($d.rects[$i][0] + $d.rects[$i][1] / 2) * $Q)); Start-Sleep -Milliseconds 900; Away
  }
  $wrong = @()
  foreach ($t in @((DumpOf 'Files').tabs)) { ClickRow 'Files' $t; if (-not (Right 'Files' $t)) { $wrong += "$t : $(State 'Files')" } }
  Check 'M21 (new) a click on each row of the column shows that tab as its kind' ($wrong.Count -eq 0) "wrong: $($wrong -join ' ; ') | $(State 'Files')"
  Shot 'm21-column'
  Pf fence create --tool note --title Late --text 'onto the column' --rect (SR 980 60 300 200) | Out-Null; Start-Sleep -Seconds 2
  $a = DumpOf 'Late'; $b = DumpOf 'Files'
  $x0 = $a.l + (S 60); $y0 = TitleY $a; $x1 = $b.l + (S 40); $y1 = $b.t + (S 150)
  [G]::MoveTo($x0, $y0); Start-Sleep -Milliseconds 300; MDown; Start-Sleep -Milliseconds 150
  Glide $x0 $y0 $x1 $y1 24 30; Start-Sleep -Milliseconds 900; MUp; Start-Sleep -Milliseconds 1500; Away
  Check 'M21 (new) a note dragged onto the column becomes a tab' (@((DumpOf 'Files').tabs) -contains 'Late') (State 'Files')
  Pf settings set tabBar top | Out-Null; Start-Sleep -Seconds 2
  Finish
}

if ($Run -eq 'W') {
  $Demo = 'C:\pf\kit\assets\webdemo'
  # Screen rect of an element of the plugin page in the fence window $h (as in web-plugin.ps1).
  function WebRect($h, [string]$sel) {
    $q = $sel | ConvertTo-Json
    $r = Js "(() => { const e = document.querySelector($q); if (!e) return null; const b = e.getBoundingClientRect(), d = devicePixelRatio; return { x: b.left * d, y: b.top * d, w: b.width * d, h: b.height * d, pw: innerWidth * d, ph: innerHeight * d }; })()"
    if (-not $r) { return $null }
    $w = Rect $h
    return @{ cx = [int]($w.R - $r.pw + $r.x + $r.w / 2); cy = [int]($w.B - $r.ph + $r.y + $r.h / 2) }
  }
  function Loads($plugin) { return (LogCount "web plugin: page loading.*plugin=$plugin\b") }
  function WaitLoads($plugin, $min, $sec = 30) { return (WaitCount "web plugin: page loading.*plugin=$plugin\b" $min $sec) }
  function Sus($plugin) { return @(PfLogAll | Where-Object { $_ -match 'hidden page suspended' -and $_ -match "plugin=$plugin\b" -and $_ -match 'Ok\(true\)' }).Count }
  function Page($plugin) { return (CdpOpen -Url "pecofence-plugin://$plugin/*" -sec 15) }
  function Drop() { if ($script:Cdp) { try { $script:Cdp.Dispose() } catch { }; $script:Cdp = $null } }
  # PecoFence and every process it started (the WebView2 browser and its children): private working set
  # in MB, the median of three readings 5 s apart, and the number of browser processes (as web-plugin.ps1).
  function MemNow([string]$what) {
    $r = @(1..3 | ForEach-Object {
        $pf = Get-Process pecofence -ErrorAction SilentlyContinue | Select-Object -First 1
        $ids = PfGroup $pf.Id 'pecofence-watchdog.exe'
        $ws = 0.0; foreach ($v in (PrivateWs $ids).Values) { $ws += $v }
        $web = @($ids | Where-Object { $p = Get-Process -Id $_ -ErrorAction SilentlyContinue; $p -and $p.Name -eq 'msedgewebview2' }).Count
        Start-Sleep -Seconds 5
        @{ ws = [Math]::Round($ws / 1MB, 1); web = $web }
      })
    $ws = ($r | ForEach-Object { $_.ws } | Sort-Object)[1]
    Add-Content "$PfShots\memory.tsv" "$what$([char]9)$ws$([char]9)$($r[1].web)"
    Log "memory: $what : $ws MB private working set, $($r[1].web) browser processes"
    return $ws
  }

  Case 'setup'
  CloseWindows
  $AnimWas = [Anim]::Get(); [Anim]::Set($true)
  if ($PfDebugBuild) { $env:PECOFENCE_WEBVIEW_ARGS = '--remote-debugging-port=9352' }
  PfPlacePlugin $Demo 'webdemo'; PfPlacePlugin $Demo 'webtwo'; PfPlacePlugin $Demo 'webthree'
  PfStart -Script (DumpScript 250 30) -Lang zh-CN
  Pf settings set featureTips false | Out-Null
  Pf settings set tools.enabled true | Out-Null
  Pf settings set rollUp.switchTabOnHover false | Out-Null
  ClearFences | Out-Null
  $fa = DeskFile 'tw-a.txt'; $fb = DeskFile 'tw-b.txt'
  Start-Sleep -Seconds 2
  Pf fence create --title Files --rect (SR 60 60 760 420) | Out-Null
  Pf item move $fa --to Files | Out-Null; Pf item move $fb --to Files | Out-Null
  $idA = PfPluginFence 'WebA' (SR 880 60 380 320) 'webdemo'
  $Want = @{ Files = 'icons'; WebA = 'web'; WebB = 'web'; WebC = 'web'; WebA2 = 'web' }
  Check 'the page of a web plugin fence alone loads' ((WaitLoads 'webdemo' 1) -ge 1) "loads $(Loads 'webdemo')"
  Start-Sleep -Seconds 3; Away

  Case 'W1 a web plugin fence dragged onto a fence of icons'
  DragOnto 'WebA' 'Files' 300
  Check 'W1 (new) the web plugin is a tab of the fence of icons' (SameSet (DumpOf 'Files') @('Files', 'WebA')) (State 'Files')
  ClickTab 'Files' 'WebA'
  $l1 = WaitLoads 'webdemo' 2
  Start-Sleep -Seconds 3
  $d = DumpOf 'Files'
  Check 'W1 (new) its tab shows its page, made anew in this window' ((Right 'Files' 'WebA') -and $l1 -eq 2 -and (Pages $d) -eq 1) "loads $l1 | $(State 'Files')"
  $reached = Page 'webdemo'
  Js "(window.demo.mark = 'kept', 1)" | Out-Null
  $b = WebRect $d.hwnd '#btn'
  [G]::Click($b.cx, $b.cy); Start-Sleep -Milliseconds 800; Away
  Check 'W1 (new) a click reaches the page' ((Js "window.demo.clicks") -eq 1) "clicks=$(Js 'window.demo.clicks') reached=$reached"
  Shot 'w1-web-tab'

  Case 'W2 the page of a hidden tab is kept'
  ClickTab 'Files' 'Files'; Start-Sleep -Seconds 2
  $d = DumpOf 'Files'
  Check 'W2 (new) the tab of icons shows its icons and the window keeps the page' ((Right 'Files' 'Files') -and (Items $d) -eq 2 -and (Pages $d) -eq 1) (State 'Files')
  Shot 'w2-icons-over-kept-page'
  ClickTab 'Files' 'WebA'; Start-Sleep -Seconds 2
  $ev = Js "window.demo.events.join(',')"
  Check 'W2 (new) shown again it is the same page: no new load, what it held is there, told hide and show' ((Right 'Files' 'WebA') -and (Loads 'webdemo') -eq $l1 -and (Js "window.demo.mark") -eq 'kept' -and $ev -match 'hide' -and $ev -match 'show') "loads $(Loads 'webdemo') mark=$(Js 'window.demo.mark') events=$ev"

  Case 'W3 the hidden page is suspended after 30 s and works when shown again'
  Drop
  $s0 = Sus 'webdemo'
  ClickTab 'Files' 'Files'
  for ($i = 0; $i -lt 50 -and (Sus 'webdemo') -le $s0; $i++) { Start-Sleep -Seconds 1 }
  Check 'W3 (new) the hidden tab''s page is suspended' ((Sus 'webdemo') -eq $s0 + 1) "suspended $s0 then $(Sus 'webdemo')"
  ClickTab 'Files' 'WebA'; Start-Sleep -Seconds 2
  $reached = Page 'webdemo'
  $t1 = Js "window.demo.ticks"; Start-Sleep -Seconds 3; $t2 = Js "window.demo.ticks"
  $d = DumpOf 'Files'; $b = WebRect $d.hwnd '#btn'
  [G]::Click($b.cx, $b.cy); Start-Sleep -Milliseconds 800; Away
  Check 'W3 (new) shown again: the same page, its timer runs, a click reaches it' ((Loads 'webdemo') -eq $l1 -and (Js "window.demo.mark") -eq 'kept' -and $t2 -gt $t1 -and (Js "window.demo.clicks") -eq 2) "loads $(Loads 'webdemo') mark=$(Js 'window.demo.mark') ticks $t1 then $t2 clicks=$(Js 'window.demo.clicks')"

  Case 'W4 three web tabs'
  Drop
  $idB = PfPluginFence 'WebB' (SR 880 60 380 320) 'webtwo'
  Check 'W4 the second plugin''s page loads alone' ((WaitLoads 'webtwo' 1) -ge 1) "loads $(Loads 'webtwo')"
  Pf fence merge WebB --into Files | Out-Null; Start-Sleep -Seconds 2
  $idC = PfPluginFence 'WebC' (SR 880 60 380 320) 'webthree'
  Check 'W4 the third plugin''s page loads alone' ((WaitLoads 'webthree' 1) -ge 1) "loads $(Loads 'webthree')"
  Pf fence merge WebC --into Files | Out-Null; Start-Sleep -Seconds 2
  ClickTab 'Files' 'WebB'; $lb = WaitLoads 'webtwo' 2; Start-Sleep -Seconds 2
  Check 'W4 (new) the second web tab shows its page' ((Right 'Files' 'WebB') -and $lb -eq 2) "loads $lb | $(State 'Files')"
  ClickTab 'Files' 'WebC'; $lc = WaitLoads 'webthree' 2; Start-Sleep -Seconds 2
  Check 'W4 (new) the third web tab shows its page' ((Right 'Files' 'WebC') -and $lc -eq 2) "loads $lc | $(State 'Files')"
  $sa = Sus 'webdemo'; $sb = Sus 'webtwo'; $sc = Sus 'webthree'
  ClickTab 'Files' 'Files'; Start-Sleep -Seconds 1
  Check 'W4 (new) with the icons shown the window keeps the three pages' ((Pages (DumpOf 'Files')) -eq 3) (State 'Files')
  for ($i = 0; $i -lt 55 -and ((Sus 'webdemo') -le $sa -or (Sus 'webtwo') -le $sb -or (Sus 'webthree') -le $sc); $i++) { Start-Sleep -Seconds 1 }
  Check 'W4 (new) each of the three hidden pages is suspended' ((Sus 'webdemo') -gt $sa -and (Sus 'webtwo') -gt $sb -and (Sus 'webthree') -gt $sc) "webdemo $sa > $(Sus 'webdemo'), webtwo $sb > $(Sus 'webtwo'), webthree $sc > $(Sus 'webthree')"

  Case 'W5 three tabs clicked quickly: A, B, A'
  ClickTab 'Files' 'WebA' 250; ClickTab 'Files' 'WebB' 250; ClickTab 'Files' 'WebA' 250
  Start-Sleep -Seconds 3; Away
  $reached = Page 'webdemo'
  $t1 = Js "window.demo.ticks"; Start-Sleep -Seconds 3; $t2 = Js "window.demo.ticks"
  Check 'W5 (new) the window shows the first page, which runs, and keeps the three' ((Right 'Files' 'WebA') -and (Pages (DumpOf 'Files')) -eq 3 -and (Js "window.demo.mark") -eq 'kept' -and $t2 -gt $t1) "$(State 'Files') | mark=$(Js 'window.demo.mark') ticks $t1 then $t2"
  Check 'W5 no page was made anew' ((Loads 'webdemo') -eq $l1 -and (Loads 'webtwo') -eq $lb -and (Loads 'webthree') -eq $lc) "loads $(Loads 'webdemo') $(Loads 'webtwo') $(Loads 'webthree')"
  Drop

  Case 'W6 two fences of one web plugin in one window'
  $idA2 = PfPluginFence 'WebA2' (SR 880 60 380 320) 'webdemo'
  $la = WaitLoads 'webdemo' ($l1 + 1)
  Pf fence merge WebA2 --into Files | Out-Null; Start-Sleep -Seconds 2
  ClickTab 'Files' 'WebA2'; $la2 = WaitLoads 'webdemo' ($la + 1); Start-Sleep -Seconds 2
  Check 'W6 (new) the second fence of the plugin gets a page of its own' ((Right 'Files' 'WebA2') -and $la2 -eq $la + 1 -and (Pages (DumpOf 'Files')) -eq 4) "loads $la then $la2 | $(State 'Files')"
  ClickTab 'Files' 'WebA'; Start-Sleep -Seconds 2
  $reached = Page 'webdemo'
  Check 'W6 (new) the first fence''s tab shows its own page again, none made anew' ((Right 'Files' 'WebA') -and (Loads 'webdemo') -eq $la2 -and (Pages (DumpOf 'Files')) -eq 4) "loads $(Loads 'webdemo') | $(State 'Files')"
  Drop

  Case 'W7 a web tab torn off and a web tab deleted'
  Pf fence detach WebB | Out-Null
  $lb2 = WaitLoads 'webtwo' ($lb + 1); Start-Sleep -Seconds 2
  $b = DumpOf 'WebB'
  Check 'W7 (new) torn off, the fence shows a page made anew in its own window, and the group keeps three' ($b -and @($b.tabs).Count -le 1 -and (Kind $b) -eq 'web' -and $lb2 -eq $lb + 1 -and (Pages (DumpOf 'Files')) -eq 3) "loads $lb then $lb2 | WebB: $(State 'WebB') | group: $(State 'Files')"
  Pf fence delete WebC | Out-Null; Start-Sleep -Seconds 2
  Check 'W7 (new) a deleted web tab takes its page with it' ((Pages (DumpOf 'Files')) -eq 2 -and (SameSet (DumpOf 'Files') @('Files', 'WebA', 'WebA2'))) (State 'Files')
  Pf fence delete WebB | Out-Null; Start-Sleep -Seconds 1

  Case 'W8 小工具 off and on'
  Pf settings set tools.enabled false | Out-Null; Start-Sleep -Seconds 3
  $d = DumpOf 'Files'
  Check 'W8 (new) off: the window stays, keeps no page, and the web tab says 小工具 is switched off' ((SameSet $d @('Files', 'WebA', 'WebA2')) -and (Pages $d) -eq 0 -and (Kind $d) -eq 'rows' -and (Row0 $d) -match '小工具已关闭') (State 'Files')
  $l0 = Loads 'webdemo'
  Pf settings set tools.enabled true | Out-Null
  $l2 = WaitLoads 'webdemo' ($l0 + 1); Start-Sleep -Seconds 2
  Check 'W8 (new) on again: the shown web tab gets its page, the hidden one none until it is shown' ((Right 'Files' 'WebA') -and $l2 -eq $l0 + 1 -and (Pages (DumpOf 'Files')) -eq 1) "loads $l0 then $l2 | $(State 'Files')"

  Case 'W9 a restart'
  PfQuit
  PfStart -Script (DumpScript 250 10) -Lang zh-CN
  $l3 = WaitLoads 'webdemo' ($l2 + 1); Start-Sleep -Seconds 4
  Check 'W9 (new) after a restart the group shows the web tab with its page' ((Right 'Files' 'WebA') -and (SameSet (DumpOf 'Files') @('Files', 'WebA', 'WebA2')) -and (Pages (DumpOf 'Files')) -eq 1) "loads $l2 then $l3 | $(State 'Files')"
  Shot 'w9-restart'

  Case 'W9 向上展开: a web page above the title row at the bottom'
  Pf fence set Files expandUpward true | Out-Null; Start-Sleep -Seconds 3
  $d = DumpOf 'Files'
  $reached = Page 'webdemo'
  $c0 = Js "window.demo.clicks"
  # The page starts at the window's top now, and the row lies under it.
  $r = Js "(() => { const b = document.querySelector('#btn').getBoundingClientRect(), d = devicePixelRatio; return { x: b.left * d, y: b.top * d, w: b.width * d, h: b.height * d, pw: innerWidth * d, ph: innerHeight * d }; })()"
  $w = Rect $d.hwnd
  [G]::Click([int]($w.R - $r.pw + $r.x + $r.w / 2), [int]($w.T + $r.y + $r.h / 2)); Start-Sleep -Milliseconds 800; Away
  $rowTop = [int](DumpVal $d 'row_top')
  Check 'W9 (new) the page ends where the row at the bottom begins, and a click reaches the page' ((DumpVal $d 'title_below') -eq 'true' -and [math]::Abs($r.ph - $rowTop) -le 2 -and (Js "window.demo.clicks") -eq $c0 + 1) "row_top $rowTop px, page $([int]$r.pw) x $([int]$r.ph) px, clicks $c0 then $(Js 'window.demo.clicks') reached=$reached"
  Shot 'w9-row-below'
  $l5 = Loads 'webdemo'
  ClickTab 'Files' 'Files'
  $icons = Right 'Files' 'Files'
  ClickTab 'Files' 'WebA'; Start-Sleep -Seconds 2
  Check 'W9 (new) a click on the tabs in the row at the bottom shows the icons and then the same page again' ($icons -and (Right 'Files' 'WebA') -and (Loads 'webdemo') -eq $l5) "icons shown $icons | loads $l5 then $(Loads 'webdemo') | $(State 'Files')"
  Drop
  Pf fence set Files expandUpward false | Out-Null; Start-Sleep -Seconds 2

  Case 'W10 the memory of two hidden web tabs against the same two fences alone and rolled up'
  ClickTab 'Files' 'WebA2'; WaitLoads 'webdemo' ($l3 + 1) | Out-Null; Start-Sleep -Seconds 3
  $s0 = Sus 'webdemo'
  ClickTab 'Files' 'Files'
  for ($i = 0; $i -lt 70 -and (Sus 'webdemo') -lt $s0 + 2; $i++) { Start-Sleep -Seconds 1 }
  $inGroup = MemNow 'two web tabs hidden and suspended in one window'
  Check 'W10 (new) both hidden tabs'' pages are suspended' ((Sus 'webdemo') -ge $s0 + 2 -and (Pages (DumpOf 'Files')) -eq 2) "suspended $s0 then $(Sus 'webdemo') | $(State 'Files')"
  $l4 = Loads 'webdemo'
  Pf fence detach WebA | Out-Null; Pf fence detach WebA2 | Out-Null
  WaitLoads 'webdemo' ($l4 + 2) | Out-Null; Start-Sleep -Seconds 3
  $s1 = Sus 'webdemo'
  Pf fence roll WebA | Out-Null; Pf fence roll WebA2 | Out-Null
  for ($i = 0; $i -lt 70 -and (Sus 'webdemo') -lt $s1 + 2; $i++) { Start-Sleep -Seconds 1 }
  $alone = MemNow 'the same two web fences alone, rolled up and suspended'
  Check 'W10 the two fences alone are suspended when rolled up' ((Sus 'webdemo') -ge $s1 + 2) "suspended $s1 then $(Sus 'webdemo')"
  Check 'W10 (new) the two hidden tabs take no more memory than the two fences alone and rolled up (a quarter and 20 MB allowed)' ($inGroup -le $alone * 1.25 + 20) "as tabs $inGroup MB, alone $alone MB"
  $env:PECOFENCE_WEBVIEW_ARGS = $null
  Finish
}
if ($Run -eq 'D') {
  Case 'setup'
  CloseWindows
  $AnimWas = [Anim]::Get(); [Anim]::Set($true)
  $old = "$PfExtra\pecofence.exe"
  Check 'the files of the 0.5.6 portable zip are beside the kit (--extra)' (Test-Path $old) $old
  PfPlacePlugin 'C:\pf\kit\assets\tab-probe' 'tab-probe'
  PfStart -Script (DumpScript 250 10) -Lang zh-CN
  Pf settings set featureTips false | Out-Null
  Pf settings set tools.enabled true | Out-Null
  Pf settings set rollUp.switchTabOnHover false | Out-Null
  ClearFences | Out-Null
  $fa = DeskFile 'td-a.txt'; $fb = DeskFile 'td-b.txt'
  Start-Sleep -Seconds 2
  Pf fence create --title Files --rect (SR 60 60 760 300) | Out-Null
  Pf item move $fa --to Files | Out-Null; Pf item move $fb --to Files | Out-Null
  Pf fence create --tool note --title Note --text "[ ] first to-do$([char]10)second line" --rect (SR 60 420 320 220) | Out-Null
  Pf fence create --tool clock --title Clock --rect (SR 420 420 260 150) | Out-Null
  Set-Content C:\pf\run\tt-hello.cmd '@echo hello from the script' -Encoding ASCII
  Pf fence create --script C:\pf\run\tt-hello.cmd --title Script --rect (SR 720 420 320 180) | Out-Null
  $probe = PfPluginFence 'Probe' (SR 1080 420 320 180) 'tab-probe'
  $Want = @{ Files = 'icons'; Note = 'note'; Clock = 'clock'; Script = 'rows'; Probe = 'rows' }
  $five = 'Files', 'Note', 'Clock', 'Script', 'Probe'
  foreach ($t in $five[1..4]) { Pf fence merge $t --into Files | Out-Null }
  Start-Sleep -Seconds 3
  function NoteText() { return "$((FenceGet Note).noteText)" -replace "$([char]10)", ' / ' }
  ClickTab 'Files' 'Note'
  $order = Strip (DumpOf 'Files'); $text = NoteText
  Check 'D0 this build makes the group of five tabs and shows the note' ((SameSet (DumpOf 'Files') $five) -and (Right 'Files' 'Note')) (State 'Files')
  Shot 'd0-this-build'
  PfQuit

  Case 'D1 the same configuration in 0.5.6'
  Copy-Item "$PfExtra\*.exe" $PfApp -Force; Copy-Item "$PfExtra\WebView2Loader.dll" $PfApp -Force
  PfStart -Script (DumpScript 250 10) -Lang zh-CN
  Start-Sleep -Seconds 6
  $d = DumpOf 'Files'
  $wins = (@(PfDump 5) | ForEach-Object { "$($_.title) [tabs: $(@($_.tabs) -join ', ')] items=$(Items $_)" }) -join ' | '
  Log "0.5.6 with the group: $(VisFences) windows: $wins"
  Check 'D1 0.5.6 starts with the configuration and keeps running' (PfAlive) $wins
  Shot 'd1-in-056'
  if ($d) {
    foreach ($t in @($d.tabs)) {
      ClickTab 'Files' $t
      $e = DumpOf 'Files'
      Log "0.5.6, a click on $t : the window shows $(Shown $e), $(Items $e) icons (the picture d1-$t has the rest)"
      Shot "d1-$t"
    }
  }
  Check 'D1 0.5.6 logs no error' (@(PfLogErrors).Count -eq 0) "$(@(PfLogErrors) | Select-Object -First 3)"
  PfQuit

  Case 'D2 back in this build'
  Copy-Item "$PfBin\*" $PfApp -Force
  PfStart -Script (DumpScript 250 10) -Lang zh-CN
  Start-Sleep -Seconds 6
  Check 'D2 the group is as it was: the tabs in their order and the note''s text' ((Strip (DumpOf 'Files')) -eq $order -and (NoteText) -eq $text) "before $order, '$text' | now $(State 'Files'), '$(NoteText)'"
  foreach ($t in @((DumpOf 'Files').tabs)) {
    ClickTab 'Files' $t
    Check "D2 a click on $t shows it as $($Want[$t])" (Right 'Files' $t) (State 'Files')
  }
  Finish
}
if ($Run -eq 'S') {
  Case 'setup'
  CloseWindows
  $AnimWas = [Anim]::Get(); [Anim]::Set($true)
  $ids = @(Get-ChildItem $PfExtra -Directory | Where-Object { Test-Path "$($_.FullName)\plugin.json" } | ForEach-Object { $_.Name } | Sort-Object)
  Check 'the store''s plugins are beside the kit (--extra)' ($ids.Count -ge 20) "$($ids.Count): $($ids -join ', ')"
  $Want = @{}
  foreach ($p in $ids) {
    PfPlacePlugin "$PfExtra\$p" $p
    $layer = "$((Get-Content "$PfExtra\$p\plugin.json" -Raw -Encoding UTF8 | ConvertFrom-Json).layer)"
    $Want[$p] = $(if ($layer -eq 'web') { 'web' } else { 'rows' })
  }
  # The store's 便签 is drawn by PecoFence's own note view.
  if ($Want.ContainsKey('notes')) { $Want['notes'] = 'note' }
  PfStart -Script (DumpScript 250 40) -Lang zh-CN
  Pf settings set featureTips false | Out-Null
  Pf settings set tools.enabled true | Out-Null
  Pf settings set rollUp.switchTabOnHover false | Out-Null
  ClearFences | Out-Null
  $fa = DeskFile 'ts-a.txt'
  Start-Sleep -Seconds 2
  # A fence of icons for every five plugins, two windows in a row.
  $groups = @()
  for ($g = 0; $g * 5 -lt $ids.Count; $g++) {
    $name = "G$($g + 1)"; $Want[$name] = 'icons'
    Pf fence create --title $name --rect (SR (20 + 790 * ($g % 2)) (10 + 280 * [math]::Floor($g / 2)) 770 260) | Out-Null
    $groups += $name
  }
  Pf item move $fa --to G1 | Out-Null
  function WaitRight($group, $name, $sec = 20) {
    for ($k = 0; $k -lt $sec * 2; $k++) { if (Right $group $name) { return $true }; Start-Sleep -Milliseconds 500 }
    return $false
  }

  Case 'S1 every plugin of the store becomes a tab'
  for ($i = 0; $i -lt $ids.Count; $i++) {
    $p = $ids[$i]; $g = "G$([math]::Floor($i / 5) + 1)"
    $fid = PfPluginFence $p (SR 1180 640 360 200) $p
    Start-Sleep -Milliseconds 700
    $r = "$(Pf fence merge $fid --into $g)"
    Start-Sleep -Milliseconds 700
    $d = DumpOf $g
    Check "S1 (new) $p ($($Want[$p])) is a tab of $g" ($d -and @($d.tabs) -contains $p) "$(State $g) | $($r.Substring(0, [math]::Min(80, $r.Length)))"
  }
  Shot 's1-merged'

  Case 'S2 each tab shows its plugin'
  foreach ($g in $groups) {
    foreach ($t in @((DumpOf $g).tabs)) {
      ClickTab $g $t 400
      Check "S2 (new) a click on $t shows it as $($Want[$t])" (WaitRight $g $t) (State $g)
    }
    Shot "s2-$g"
  }

  Case 'S3 Ctrl+Tab through every window'
  foreach ($g in $groups) {
    $d = DumpOf $g
    [G]::Click((TabX $d (Shown $d)), (TitleY $d)); Start-Sleep -Milliseconds 400; Away
    $seen = @(); $wrong = @()
    foreach ($k in 1..@($d.tabs).Count) {
      Chord 0x11 0x09; Start-Sleep -Milliseconds 700
      $n = Shown (DumpOf $g); $seen += $n
      if (-not (WaitRight $g $n 10)) { $wrong += "$n : $(State $g)" }
    }
    Check "S3 (new) $g : Ctrl+Tab goes through its tabs and each shows its kind" ((@($seen | Sort-Object -Unique).Count -eq @($d.tabs).Count) -and $wrong.Count -eq 0) "seen $($seen -join ' > ') | wrong: $($wrong -join ' ; ')"
  }
  Check 'S3 PecoFence runs' (PfAlive) ''
  Finish
}
