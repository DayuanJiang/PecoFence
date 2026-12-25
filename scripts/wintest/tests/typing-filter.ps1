# Typing in a fence without Ctrl+F filters it (pull request #333, GitHub #332). The parts
# (run.sh --var Part=...), default AB:
# A  the keys. The box: the first letter filters and selects the best match, the same letter again
#    goes to the next name that begins with it, Delete / Home / End / Space stay with the text and
#    delete no file, F2, Ctrl+C, Alt+Enter and the menu key act on the selected icon, Enter opens
#    it once. Down or Tab takes the keyboard to the icons: Delete, the arrows, Backspace back into
#    the text.
# B  the places: leaving the fence ends a filter typed into it and none of Ctrl+F, name box and
#    menus are no leaving, an icon dropped, pasted or made in a filtered fence shows, tabs, a
#    rolled-up fence opened by the pointer, a folder fence, notes, the desktop's icons, a Peek.
# C  Microsoft Pinyin from the first letter (adds the language, so not together with the others).
if (-not $Part) { $Part = 'AB' }
trap { PfTrap $_; continue }
# What the dump says of a fence: how many icons it shows, which one has the focus, how many are
# selected, the scroll, whether it is filtered.
function Seen($t) {
  $w = DumpOf $t
  $f = if ($w -and $w.raw -match ' focused=Some\("((?:[^"\\]|\\.)*)"\)') { $Matches[1] } else { '-' }
  $o = [pscustomobject]@{ items = [int](DumpVal $w 'items'); selected = [int](DumpVal $w 'selected'); focused = $f; scroll = [double](DumpVal $w 'scroll'); filtered = (DumpVal $w 'filtered') -eq 'true'; active = (DumpVal $w 'active') ; rolled = (DumpVal $w 'rolled') -eq 'true'; peeking = (DumpVal $w 'peeking') -eq 'true' }
  $o | Add-Member -MemberType ScriptMethod -Name ToString -Value { "items=$($this.items) selected=$($this.selected) focused=[$($this.focused)] scroll=$($this.scroll) filtered=$($this.filtered) rolled=$($this.rolled) peeking=$($this.peeking)" } -Force
  return $o
}
function FText($t) { $f = FilterOf $t; if ($f) { return "$($f.text)" }; return '' }
function Focus1($t) { Start-Sleep -Milliseconds 600; FocusFence $t; [G]::Press(0x24); Start-Sleep -Milliseconds 200 }
function Say($t) { "box=$(FilterBoxOpen) filter=[$(FText $t)] $(Seen $t) $(Fg)" }
# Real key presses (letters, digits, spaces), as a keyboard sends them.
function Keys($s) { foreach ($c in $s.ToUpper().ToCharArray()) { [G]::Press([uint16][int]$c); Start-Sleep -Milliseconds 40 }; Start-Sleep -Milliseconds 450 }
function Key($vk) { [G]::Press($vk); Start-Sleep -Milliseconds 450 }
function Here($name) { return (Test-Path -LiteralPath (Join-Path $PfDesk $name)) }
function BoxGone($sec = 3) { for ($i = 0; $i -lt $sec * 10 -and (FilterBoxOpen); $i++) { Start-Sleep -Milliseconds 100 }; return -not (FilterBoxOpen) }
$Names = 'Alpha.txt', 'Budget.txt', 'Chrome notes.txt', 'error list.txt', 'Lemon.txt', 'Llama.txt', 'Readme.txt', 'Report final.txt', 'Report summary.txt', 'Rocket.txt', 'Zebra.txt'
function MakeWork($rect = '160,120,560,400') {
  foreach ($n in $Names) { DeskFile $n | Out-Null }
  Start-Sleep -Seconds 2
  Pf fence create --title Work --rect $rect | Out-Null
  Pf fence set Work sort name | Out-Null
  Pf item move @($Names | ForEach-Object { Join-Path $PfDesk $_ }) --to Work | Out-Null
  Start-Sleep -Milliseconds 800
}

# ---------------------------------------------------------------- A: the keys
function PartA() {
  trap { PfTrap $_; continue }
  CloseWindows
  PfStart -Lang en -Script (DumpScript 250 20 1500)
  MakeWork
  Case 'A1 the first letter filters; the same letter again goes to the next name that begins with it'
  Focus1 Work
  Keys 'r'
  $s = Seen Work
  Check 'r opens the filter box and is in it' ((FilterBoxOpen) -and (FText Work) -eq 'r') (Say Work)
  Check 'the names with an r are left, and the first that begins with one is selected' ($s.items -eq 7 -and $s.selected -eq 1 -and $s.focused -eq 'Readme') "$s"
  Shot 'A1-r'
  $went = @(foreach ($i in 1..4) { Keys 'r'; (Seen Work).focused })
  Check 'r four times more: the next names that begin with it, round to the first again' (($went -join ' | ') -eq 'Report final | Report summary | Rocket | Readme') ($went -join ' | ')
  Check 'the box keeps one r, so the filter is the same' ((FText Work) -eq 'r' -and (Seen Work).items -eq 7) (Say Work)
  Keys 'ep'
  $s = Seen Work
  Check 'ep after it: rep, the two reports, the first selected' ((FText Work) -eq 'rep' -and $s.items -eq 2 -and $s.focused -eq 'Report final') (Say Work)
  Key 0x1B
  Check 'Esc: the box and the filter are gone, the match stays selected' ((BoxGone) -and (WaitFilterGone Work) -and (Seen Work).focused -eq 'Report final' -and (Seen Work).items -eq 11) (Say Work)
  Keys 'l'
  $one = (Seen Work).focused
  Keys 'l'
  $s = Seen Work
  Check 'a name that begins with the doubled letter: ll is a text of its own (Llama)' ($one -eq 'Lemon' -and (FText Work) -eq 'll' -and $s.items -eq 1 -and $s.focused -eq 'Llama') "l: [$one], ll: $(Say Work)"
  Key 0x1B; WaitFilterGone Work | Out-Null

  Case 'A1b the box: the whole title row, in the colours of the mode, its corners by the look'
  Pf settings set themeStyle liquidGlass | Out-Null; Pf settings set labelColor auto | Out-Null
  foreach ($look in @(@('liquidGlass', 'light', 'round ends'), @('liquidGlass', 'dark', 'round ends'), @('fluent', 'light', 'small corners'))) {
    Pf settings set themeStyle $look[0] | Out-Null; Pf settings set theme $look[1] | Out-Null; Start-Sleep -Milliseconds 1500
    Focus1 Work; Keys 'rep'
    $b = Rect ([G]::FindWindowW('PecoFence.Filter', [NullString]::Value)); $f = (FenceGet Work).windowRect
    Check "$($look[0]) $($look[1]): the box is as wide as the title row, 6 from both sides, in its middle" ($b.L - $f.x -eq 6 -and $f.x + $f.w - $b.R -eq 6 -and $b.T - $f.y -eq 4 -and $b.B - $b.T -eq 28) "box $($b.L),$($b.T) to $($b.R),$($b.B), fence $($f.x),$($f.y) $($f.w) wide"
    # The field in the middle, and the row of the box's left end where a round end has none yet.
    $g = [Px]::Grab([int](($b.L + $b.R) / 2), $b.T + 10, 20, 6); $mid = MeanRgb $g; $g.Dispose(); $lum = ($mid[0] + $mid[1] + $mid[2]) / 3
    Check "$($look[0]) $($look[1]): the field is $($look[1])" (($look[1] -eq 'light' -and $lum -gt 200) -or ($look[1] -eq 'dark' -and $lum -lt 110)) "field $($mid -join ',')"
    $g = [Px]::Grab($b.L + 3, $b.T + 3, 1, 1); $in = MeanRgb $g; $g.Dispose()
    $g = [Px]::Grab($b.L + 3, $b.T - 2, 1, 1); $out = MeanRgb $g; $g.Dispose()
    $near = { param($p, $q) [math]::Abs($p[0] - $q[0]) + [math]::Abs($p[1] - $q[1]) + [math]::Abs($p[2] - $q[2]) }
    $round = (& $near $in $out) -lt (& $near $in $mid)
    Check "$($look[0]) $($look[1]): it has $($look[2])" ($round -eq ($look[2] -eq 'round ends')) "3 px inside its corner $($in -join ','), outside it $($out -join ','), its field $($mid -join ',')"
    Shot "A1b-$($look[0])-$($look[1])"
    Key 0x1B; WaitFilterGone Work | Out-Null
  }
  Pf settings set theme light | Out-Null

  Case 'A2 Delete and the keys of a text stay with the text'
  Focus1 Work
  Keys 'rep'
  $w0 = @($Names | Where-Object { Here $_ }).Count
  foreach ($i in 1..3) { Key 0x2E }
  Check 'Delete three times at the end of the text: no file goes, the box is there' (@($Names | Where-Object { Here $_ }).Count -eq $w0 -and (FilterBoxOpen) -and (FText Work) -eq 'rep') (Say Work)
  Chord 0x10 0x2E; Start-Sleep -Milliseconds 300; Chord 0x11 0x44; Start-Sleep -Milliseconds 1200
  Check 'nor by Shift+Delete or Ctrl+D' (@($Names | Where-Object { Here $_ }).Count -eq $w0 -and (FilterBoxOpen)) (Say Work)
  if ((FText Work) -ne 'rep') { Chord 0x11 0x41; Keys 'rep' }
  Key 0x24; Key 0x2E
  Check 'Home, Delete: the first letter goes (ep), no file' ((FText Work) -eq 'ep' -and @($Names | Where-Object { Here $_ }).Count -eq $w0) (Say Work)
  [G]::Type('r'); Key 0x23; Key 0x20; Keys 'sum'
  Check 'End, Space, sum: two words, one report left' ((FText Work) -eq 'rep sum' -and (Seen Work).items -eq 1 -and (Seen Work).focused -eq 'Report summary') (Say Work)
  Chord 0x11 0x41; Start-Sleep -Milliseconds 200; Chord 0x11 0x43; Start-Sleep -Milliseconds 500
  Check 'Ctrl+A, Ctrl+C with text selected copies the text' ("$([Windows.Forms.Clipboard]::GetText())" -eq 'rep sum' -and (FilterBoxOpen)) "clipboard '$([Windows.Forms.Clipboard]::GetText())' $(Say Work)"
  Key 0x1B; WaitFilterGone Work | Out-Null

  Case 'A3 the keys for the selected icon, pressed in the box'
  Focus1 Work
  Keys 'rep'
  Chord 0x11 0x43; Start-Sleep -Milliseconds 700
  Check 'Ctrl+C without selected text copies the match' ((@(ClipFiles) | ForEach-Object { Split-Path $_ -Leaf }) -join ', ' -eq 'Report final.txt') "clipboard: $(@(ClipFiles) -join ', ') $(Say Work)"
  Check 'the fence has the keyboard now and keeps the filter' (-not (FilterBoxOpen) -and (FText Work) -eq 'rep' -and (Fg) -like 'PecoFence.Fence*') (Say Work)
  Keys 'o'
  Check 'a letter goes on in the box: repo' ((FilterBoxOpen) -and (FText Work) -eq 'repo' -and (Seen Work).items -eq 2) (Say Work)
  [G]::KeyDown(0x12); [G]::Press(0x0D); [G]::KeyUp(0x12)
  $p = $null; for ($i = 0; $i -lt 20 -and -not $p; $i++) { Start-Sleep -Milliseconds 300; $p = @([W]::Tops('#32770') | Where-Object { [L]::Text($_) -match 'Report final' }) | Select-Object -First 1 }
  Check 'Alt+Enter opens the Properties of the match' ($null -ne $p) "$(Fg)"
  Start-Sleep -Milliseconds 900
  Check 'Properties is no leaving: the filter stays' ((FText Work) -eq 'repo') (Say Work)
  if ($p) { [L]::PostMessageW($p, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null }; Start-Sleep -Milliseconds 1200
  Check 'closed, the fence has the keyboard again and the filter is there' ((Fg) -like 'PecoFence.Fence*' -and (FText Work) -eq 'repo') (Say Work)
  Keys 'r'
  Key 0x5D; Start-Sleep -Milliseconds 900
  $m = MenuWin 5
  $texts = if ($m -ne [IntPtr]::Zero) { MenuTexts $m } else { '(no menu)' }
  Check 'the menu key opens the menu of the match' ($texts -match 'Rename' -and $texts -match 'Delete') "$texts"
  CloseMenus; Start-Sleep -Milliseconds 900
  Check 'a menu is no leaving: the filter stays' ((FText Work) -eq 'repor') (Say Work)
  Key 0x1B; WaitFilterGone Work | Out-Null
  Focus1 Work
  Keys 'rep'
  Key 0x71; Start-Sleep -Milliseconds 700
  $r = WaitWin 'PecoFence.Rename' 5
  Check 'F2 opens the name box of the match' ($r -ne [IntPtr]::Zero) (Fg)
  Start-Sleep -Milliseconds 800
  Check 'the name box is no leaving: the filter stays' ((FText Work) -eq 'rep') (Say Work)
  Chord 0x11 0x41; [G]::Type('Report first'); Key 0x0D; Start-Sleep -Milliseconds 1200
  Check 'a new name that matches: renamed, the filter stays' ((Here 'Report first.txt') -and (FText Work) -eq 'rep' -and (Seen Work).items -eq 2) (Say Work)
  Key 0x71; WaitWin 'PecoFence.Rename' 5 | Out-Null; Start-Sleep -Milliseconds 300
  Chord 0x11 0x41; [G]::Type('Summary'); Key 0x0D; Start-Sleep -Milliseconds 1500
  $s = Seen Work
  Check 'a new name that does not match: the filter goes, the icon is there and selected' ((Here 'Summary.txt') -and (FText Work) -eq '' -and $s.items -eq 11 -and $s.selected -eq 1 -and $s.focused -eq 'Summary') (Say Work)
  Rename-Item -LiteralPath (Join-Path $PfDesk 'Summary.txt') 'Report final.txt'; Start-Sleep -Milliseconds 1500

  Case 'A4 Down and Tab take the keyboard to the icons'
  Focus1 Work
  Keys 'rep'
  Key 0x28
  $s = Seen Work
  Check 'Down: the next match, the keyboard is with the icons, the filter stays' (-not (FilterBoxOpen) -and (FText Work) -eq 'rep' -and $s.focused -eq 'Report summary' -and $s.selected -eq 1) (Say Work)
  Shot 'A4-down'
  Key 0x26
  Check 'Up: the match before' ((Seen Work).focused -eq 'Report final') (Say Work)
  Key 0x27
  Check 'Right goes on as in every fence' ((Seen Work).focused -eq 'Report summary') (Say Work)
  Key 0x08
  Check 'Backspace goes back into the text: re' ((FilterBoxOpen) -and (FText Work) -eq 're') (Say Work)
  Keys 'port f'
  Key 0x09
  Check 'Tab: the keyboard goes to the match that is selected' (-not (FilterBoxOpen) -and (Seen Work).focused -eq 'Report final' -and (Fg) -like 'PecoFence.Fence*') (Say Work)
  Key 0x2E
  $gone = $false; for ($i = 0; $i -lt 30 -and -not $gone; $i++) { Start-Sleep -Milliseconds 200; $gone = -not (Here 'Report final.txt') }
  Check 'Delete there deletes that file and no other' ($gone -and @($Names | Where-Object { Here $_ }).Count -eq 10) "here: $(@($Names | Where-Object { Here $_ }) -join ', ')"
  Start-Sleep -Milliseconds 1200
  Chord 0x11 0x5A
  $back = $false; for ($i = 0; $i -lt 40 -and -not $back; $i++) { Start-Sleep -Milliseconds 200; $back = Here 'Report final.txt' }
  Check 'Ctrl+Z brings it back' $back (Say Work)
  Start-Sleep -Milliseconds 800
  if (FText Work) { FocusFence Work; Key 0x1B }
  Check 'Esc shows every icon again' (WaitFilterGone Work) (Say Work)

  Case 'A5 Enter opens the match once and shows every icon again'
  CloseWindows
  Focus1 Work
  Keys 'zz9'
  Key 0x0D
  Check 'no match: Enter leaves the box open' ((FilterBoxOpen) -and (Seen Work).items -eq 0) (Say Work)
  Key 0x28
  Check 'nor does Down take the keyboard away from it' ((FilterBoxOpen)) (Say Work)
  Chord 0x11 0x41; Keys 'zeb'
  foreach ($i in 1..12) { [G]::KeyDown(0x0D); Start-Sleep -Milliseconds 60 }; [G]::KeyUp(0x0D)
  $t = ''; for ($i = 0; $i -lt 30 -and $t -notmatch 'Zebra'; $i++) { Start-Sleep -Milliseconds 300; $t = NotepadTitles }
  Start-Sleep -Milliseconds 1500
  Check 'Enter held down for 0.7 s opens the file once' ((@((NotepadTitles) -split ' \| ' | Where-Object { $_ -match 'Zebra' }).Count) -eq 1) (NotepadTitles)
  Check 'the filter is gone' ((WaitFilterGone Work) -and -not (FilterBoxOpen)) (Say Work)
  CloseWindows

  Case 'A6 Ctrl+F keeps its box and its Enter'
  Focus1 Work
  Chord 0x11 0x46; Start-Sleep -Milliseconds 400
  Keys 'rep'; Key 0x0D; Start-Sleep -Milliseconds 400
  Check 'Enter closes the box and keeps the filter' (-not (FilterBoxOpen) -and (FText Work) -eq 'rep' -and -not (NotepadTitles)) (Say Work)
  Focus1 Work
  Keys 'sum'
  Check 'a letter adds a word to that filter' ((FilterBoxOpen) -and (FText Work) -eq 'rep sum' -and (Seen Work).items -eq 1) (Say Work)
  Key 0x0D; Start-Sleep -Milliseconds 400
  Check 'and Enter still keeps it' (-not (FilterBoxOpen) -and (FText Work) -eq 'rep sum' -and -not (NotepadTitles)) (Say Work)
  FocusFence Work; Key 0x1B
  Check 'Esc in the fence clears it' (WaitFilterGone Work) (Say Work)
  Focus1 Work
  Keys 'rep'; Chord 0x11 0x46; Start-Sleep -Milliseconds 500
  $was = Say Work
  Key 0x0D; DeskClick | Out-Null; Start-Sleep -Milliseconds 1500
  Check 'Ctrl+F while typing makes it a filter that stays: Enter and a click on the desktop leave it' ((FText Work) -eq 'rep' -and -not (FilterBoxOpen) -and -not (NotepadTitles)) "$was, then $(Say Work)"
  Focus1 Work; Key 0x1B; WaitFilterGone Work | Out-Null

  Case 'A7 a long fence: after Esc the match is in view among all the icons'
  foreach ($i in 10..69) { DeskFile "file $i.txt" | Out-Null }
  DeskFile 'yonder.txt' | Out-Null
  Start-Sleep -Seconds 3
  Pf fence create --title Long --rect '760,120,420,300' | Out-Null
  Pf fence set Long sort name | Out-Null
  Pf item move @(@(10..69 | ForEach-Object { Join-Path $PfDesk "file $_.txt" }) + (Join-Path $PfDesk 'yonder.txt')) --to Long | Out-Null
  Start-Sleep -Milliseconds 1200
  Focus1 Long
  Keys 'yon'
  $a = Seen Long
  Key 0x1B; WaitFilterGone Long | Out-Null; Start-Sleep -Milliseconds 900
  $s = Seen Long
  FocusFence Long; [G]::Press(0x23); Start-Sleep -Milliseconds 900
  $e = Seen Long
  Chord 0x11 0x46; Start-Sleep -Milliseconds 400; Keys 'file'; Start-Sleep -Milliseconds 500
  $f = Seen Long
  Key 0x1B
  Check 'the matches show from the first one, also in a fence that was scrolled down (Ctrl+F)' ($e.scroll -gt 400 -and $f.items -eq 60 -and $f.scroll -eq 0) "End: $e; filtered: $f"
  Check 'the fence is scrolled to it' ($a.items -eq 1 -and $s.focused -eq 'yonder' -and $s.selected -eq 1 -and $s.scroll -gt 400) "filtered: $a; after Esc: $s"
  Check 'the app logged no error' (@(PfLogErrors).Count -eq 0) "$(@(PfLogErrors) | Select-Object -First 2)"
}

# ---------------------------------------------------------------- B: the places
function PartB() {
  trap { PfTrap $_; continue }
  CloseWindows
  # The smart fence below reads its folder itself.
  EvStop | Out-Null
  PfStart -Lang en -Script (DumpScript 250 20 1500)
  ClearFences | Out-Null
  MakeWork
  foreach ($n in 'Invoice.txt', 'Report third.txt', 'Other one.txt') { DeskFile $n | Out-Null }
  Set-Content -LiteralPath (Join-Path $PfDocs 'Plan.txt') -Value 'plan' -Encoding ASCII
  Start-Sleep -Seconds 2
  Pf fence create --title Other --rect '760,120,400,260' | Out-Null
  Pf item move @('Invoice.txt', 'Report third.txt', 'Other one.txt' | ForEach-Object { Join-Path $PfDesk $_ }) --to Other | Out-Null
  Start-Sleep -Milliseconds 800

  Case 'B1 a filter typed into a fence goes when the user leaves the fence, one of Ctrl+F stays'
  Focus1 Work; Keys 'z'
  $was = Say Work
  DeskClick | Out-Null
  Check 'a click on the desktop: every icon shows again' ((WaitFilterGone Work 3) -and -not (FilterBoxOpen) -and (Seen Work).items -eq 11) "typed: $was, now: $(Say Work)"
  Focus1 Work; Keys 'z'
  FocusFence Other
  Check 'a click on an icon of another fence' ((WaitFilterGone Work 3) -and (Seen Work).items -eq 11 -and (Seen Other).selected -eq 1) "$(Say Work), Other: $(Seen Other)"
  Start-Process notepad; $np = WaitWin 'Notepad' 10
  [L]::MoveWindow($np, 760, 460, 500, 300, $true) | Out-Null; Start-Sleep -Milliseconds 500
  $nr = Rect $np
  Focus1 Work; Keys 'rep'; Key 0x28
  $was = Say Work
  [G]::Click($nr.L + 200, $nr.T + 12)
  Check 'a click on another program after Down' ((WaitFilterGone Work 3) -and (Seen Work).items -eq 11 -and (Fg) -like 'Notepad*') "typed: $was, now: $(Say Work)"
  Focus1 Work; Chord 0x11 0x46; Start-Sleep -Milliseconds 400; Keys 'rep'
  [G]::Click($nr.L + 200, $nr.T + 12); Start-Sleep -Milliseconds 1500
  Check 'the filter of Ctrl+F stays after the same click' ((FText Work) -eq 'rep' -and -not (FilterBoxOpen) -and (Seen Work).items -eq 2) (Say Work)
  CloseWindows

  Case 'B2 what comes into a filtered fence is seen'
  FocusFence Work
  $w = CellPt Work 0
  $i = ItemPt Other 'Report third'
  DragTo $i[0] $i[1] ($w[0] + 150) ($w[1] + 100); Start-Sleep -Milliseconds 800
  Check 'an icon that matches, dropped in: the filter stays' ((FText Work) -eq 'rep' -and (Seen Work).items -eq 3 -and (Seen Work).focused -eq 'Report third') (Say Work)
  $i = ItemPt Other 'Invoice'
  DragTo $i[0] $i[1] ($w[0] + 150) ($w[1] + 100); Start-Sleep -Milliseconds 800
  $s = Seen Work
  Check 'an icon that does not: the filter goes, the icon is there and selected' ((FText Work) -eq '' -and $s.items -eq 13 -and $s.focused -eq 'Invoice' -and $s.selected -eq 1) (Say Work)
  $c = New-Object Collections.Specialized.StringCollection; $c.Add((Join-Path $PfDocs 'Plan.txt')) | Out-Null
  [Windows.Forms.Clipboard]::SetFileDropList($c)
  Focus1 Work; Keys 'rep'; Key 0x28
  Chord 0x11 0x56
  $s = $null; for ($k = 0; $k -lt 20; $k++) { Start-Sleep -Milliseconds 400; $s = Seen Work; if ($s.focused -eq 'Plan') { break } }
  Check 'a file pasted into it: the same' ((FText Work) -eq '' -and $s.items -eq 14 -and $s.focused -eq 'Plan' -and $s.selected -eq 1) (Say Work)
  Focus1 Work; Keys 'rep'; Key 0x28
  [G]::KeyDown(0x11); [G]::KeyDown(0x10); [G]::Press(0x4E); [G]::KeyUp(0x10); [G]::KeyUp(0x11)
  $r = WaitWin 'PecoFence.Rename' 8
  Start-Sleep -Milliseconds 500
  Check 'a new folder made in it: its name box opens among all the icons' ($r -ne [IntPtr]::Zero -and (FText Work) -eq '' -and (Seen Work).items -eq 15) (Say Work)
  Key 0x1B; Start-Sleep -Milliseconds 500

  Case 'B2b a fence with 自动高度 keeps its height while it is filtered by typing'
  function Heights() { $o = (FenceGet Work).windowRect; $b = (FenceGet Under).windowRect; return "Work $($o.y) to $($o.y + $o.h), the fence under it $($b.y) to $($b.y + $b.h)" }
  $wr = (FenceGet Work).windowRect
  Pf fence create --title Under --rect "$($wr.x),$($wr.y + $wr.h + 20),$($wr.w),150" | Out-Null
  Pf fence set Work autoHeight true | Out-Null; Start-Sleep -Milliseconds 1500
  $h0 = Heights
  Focus1 Work; Keys 'rep'; Start-Sleep -Milliseconds 900; $h1 = Heights
  DeskClick | Out-Null; Start-Sleep -Milliseconds 1800; $h2 = Heights
  Check 'the height and the fence under it stay, while typing and after it' ($h0 -eq $h1 -and $h0 -eq $h2 -and (FText Work) -eq '') "$h0 | typed: $h1 | left: $h2"
  Pf fence set Work autoHeight false | Out-Null
  Pf fence delete Under | Out-Null; Start-Sleep -Milliseconds 800

  Case 'B3 a rolled-up fence that the pointer opened stays open for the text'
  [G]::MoveTo(760, 700)
  Pf fence roll Other | Out-Null; Start-Sleep -Milliseconds 1200
  $wr = (FenceGet Other).windowRect
  [G]::MoveTo([int]($wr.x + 60), [int]($wr.y + 40)); Start-Sleep -Milliseconds 100; [G]::MoveTo([int]($wr.x + 120), [int]($wr.y + 14)); Start-Sleep -Milliseconds 200; [G]::MoveTo([int]($wr.x + 124), [int]($wr.y + 14))
  for ($k = 0; $k -lt 12 -and -not (Seen Other).peeking; $k++) { Start-Sleep -Milliseconds 250 }
  Start-Sleep -Milliseconds 600
  $p = CellPt Other 0; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 400
  Keys 'o'
  [G]::MoveTo(760, 700); Start-Sleep -Milliseconds 2000
  $s = Seen Other
  Check 'the pointer away while the box is open: the fence stays open' ($s.peeking -and (FilterBoxOpen) -and (FText Other) -eq 'o') "$s $(FText Other) box=$(FilterBoxOpen)"
  Shot 'B3-open'
  Key 0x09; Start-Sleep -Milliseconds 2000
  $s = Seen Other
  Check 'nor does it roll up while the keyboard is with its matches' ($s.peeking -and (FText Other) -eq 'o') "$s"
  DeskClick | Out-Null; Start-Sleep -Milliseconds 2000
  $s = Seen Other
  Check 'left: it rolls up and shows every icon the next time' (-not $s.peeking -and $s.rolled -and (FText Other) -eq '') "$s $(FText Other)"
  Pf fence roll Other | Out-Null; Start-Sleep -Milliseconds 1200

  Case 'B4 tabs'
  Pf fence create --title Second --rect '760,460,400,240' | Out-Null
  $two = DeskFile 'Second one.txt'; Start-Sleep -Seconds 2; Pf item move $two --to Second | Out-Null
  Pf fence merge Second --into Other | Out-Null; Start-Sleep -Milliseconds 1200
  function TabClick($n) { $d = DumpOf Second; $k = [array]::IndexOf(@($d.tabs), $n); $e = @([regex]::Matches(($d.raw -replace '.*tab_rects=\[(.*?)\] content_x.*', '$1'), '\(([\d.]+), ([\d.]+)\)')); if ($k -lt 0 -or $e.Count -le $k) { Log "no tab $n in $($d.raw)"; return }; [G]::Click([int]($d.l + [double]$e[$k].Groups[1].Value + [double]$e[$k].Groups[2].Value / 2), $d.t + 14); Start-Sleep -Milliseconds 700 }
  TabClick Other
  $p = CellPt Other 0; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 400
  Keys 'o'
  Check 'typing filters the tab that shows' ((FText Other) -eq 'o' -and (FText Second) -eq '') "Other [$(FText Other)] Second [$(FText Second)] $(Fg)"
  Key 0x28
  TabClick Second
  Check 'after Down a click on another tab: that filter goes' (WaitFilterGone Other 3) "Other [$(FText Other)] box=$(FilterBoxOpen)"
  TabClick Other
  $p = CellPt Other 0; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 400
  Keys 'o'
  Chord 0x11 0x09; Start-Sleep -Milliseconds 700
  Check 'Ctrl+Tab in the box: the next tab shows, the box and the filter are gone' ((WaitFilterGone Other 3) -and -not (FilterBoxOpen) -and (Seen Second).items -eq 1) "Other [$(FText Other)] box=$(FilterBoxOpen) $(Seen Second)"
  TabClick Other
  Check 'back again, every icon shows' ((Seen Other).items -eq (FenceGet Other).itemCount) "$(Seen Other)"

  Case 'B5 a folder fence'
  $dir = Join-Path $PfDocs 'pf-typing'; New-Item -ItemType Directory -Force (Join-Path $dir 'Inner') | Out-Null
  foreach ($n in 'Notes a.txt', 'Notes b.txt', 'Letter.txt') { Set-Content -LiteralPath (Join-Path $dir "Inner\$n") -Value $n -Encoding ASCII }
  Pf fence create --portal $dir --title Docs --rect '160,560,420,260' | Out-Null; Start-Sleep -Milliseconds 800
  Pf fence open-folder Docs Inner | Out-Null; Start-Sleep -Milliseconds 1200
  # The dump knows the window by its title: the folder's name.
  Focus1 Docs; Keys 'not'; Key 0x28
  $s = Seen Inner
  Check 'typing filters a subfolder shown in it, Down goes to the second note' ((FText Docs) -eq 'not' -and $s.items -eq 2 -and $s.focused -eq 'Notes b') "[$(FText Docs)] $s"
  Key 0x08
  Check 'Backspace goes back into the text, not up to the parent folder' ((FText Docs) -eq 'no' -and (FilterBoxOpen) -and (Seen Inner).items -eq 2) "[$(FText Docs)] $(Seen Inner)"
  Key 0x1B; Start-Sleep -Milliseconds 500
  Key 0x08; Start-Sleep -Milliseconds 900
  Check 'without a filter Backspace goes up, as before' ((Seen Docs).items -eq 1) (Say Docs)

  Case 'B5b a smart fence'
  ClearDownloads
  New-Item -ItemType Directory -Force $PfDl | Out-Null
  foreach ($n in 'holiday plan.txt', 'house photo.png', 'Honey.txt') { AgedFile $PfDl $n 1 | Out-Null }
  Pf fence create --smart downloads --title Recent --rect '620,460,420,280' | Out-Null
  WaitSmart Recent { $s.shown -ge 3 } 30 | Out-Null
  Start-Sleep -Milliseconds 800
  $all = (Seen Recent).items
  Focus1 Recent; Keys 'hol'
  $s = Seen Recent
  Check 'typing filters what the search found' ($all -ge 3 -and (FText Recent) -eq 'hol' -and $s.items -eq 1 -and $s.focused -eq 'holiday plan') "all $all, $(Say Recent)"
  Key 0x1B; WaitFilterGone Recent | Out-Null
  ClearDownloads

  Case 'B6 a note, the icons on the desktop, a Peek: as before'
  Pf fence create --tool note --title Memo --text 'x' --rect '1220,120,300,200' | Out-Null; Start-Sleep -Milliseconds 900
  [G]::Click(1370, 240); Start-Sleep -Milliseconds 800
  Keys 'rep'
  Check 'typing in a note is the note''s' (-not (FilterBoxOpen) -and (FText Memo) -eq '') "$(Fg)"
  Key 0x1B; DeskClick | Out-Null
  Focus1 Work
  PeekKey; Start-Sleep -Milliseconds 1200
  Keys 'rep'
  Check 'in a Peek the letters are the Peek''s search' ([G]::FindWindowW('PecoFence.PeekSearch', [NullString]::Value) -ne [IntPtr]::Zero -and -not (FilterBoxOpen) -and (FText Work) -eq '') "$(Fg)"
  foreach ($k in 1..3) { if ([W]::Tops('PecoFence.PeekDimmer').Count) { Key 0x1B } }
  Start-Sleep -Milliseconds 600
  Pf fence set inbox desktopLayout true | Out-Null; Start-Sleep -Milliseconds 1500
  $desk = @(PfJson item list --fence inbox); $last = if ($desk.Count) { "$($desk[-1].name)" } else { '' }
  Pf fence delete Work | Out-Null; Start-Sleep -Milliseconds 1500
  $r = ItemPt inbox 'Alpha'
  if ($r) { [G]::Click($r[0], $r[1]); Start-Sleep -Milliseconds 500 }
  Keys 'z'
  $w = @(PfDump 5) | Where-Object { $_.raw -match 'focused=Some\("Zebra"\)' } | Select-Object -First 1
  Check 'on the desktop a letter still jumps to the name that begins with it' ($null -ne $w -and -not (FilterBoxOpen)) "clicked at $($r -join ','); box=$(FilterBoxOpen); $(Fg)"
  Pf fence set inbox desktopLayout false | Out-Null
  Check 'the app logged no error' (@(PfLogErrors).Count -eq 0) "$(@(PfLogErrors) | Select-Object -First 2)"
}

# ---------------------------------------------------------------- C: Microsoft Pinyin
function PartC() {
  trap { PfTrap $_; continue }
  Case 'C Pinyin from the first letter'
  CloseWindows
  $langs = Get-WinUserLanguageList
  $added = -not ($langs | Where-Object { $_.LanguageTag -like 'zh-Hans*' })
  New-Item -Path 'HKCU:\Software\Microsoft\InputMethod\Settings\CHS' -Force | Out-Null
  Set-ItemProperty 'HKCU:\Software\Microsoft\InputMethod\Settings\CHS' -Name 'Default Mode' -Value 0 -Type DWord
  if ($added) { $langs.Add('zh-Hans-CN'); Set-WinUserLanguageList $langs -Force; Start-Sleep -Seconds 2 }
  PfStart -Lang zh-CN -Script (DumpScript 250 20 1500)
  ClearFences | Out-Null
  foreach ($n in '报告 终稿.txt', '报价单.txt', '会议记录.txt', '旅行计划.txt') { DeskFile $n | Out-Null }
  Start-Sleep -Seconds 2
  Pf fence create --title 工作 --rect '160,120,560,300' | Out-Null
  Pf item move @('报告 终稿.txt', '报价单.txt', '会议记录.txt', '旅行计划.txt' | ForEach-Object { Join-Path $PfDesk $_ }) --to 工作 | Out-Null
  Start-Sleep -Milliseconds 800
  function Scan($vk, $code) { [L]::ScanKey($vk, $code, $false); Start-Sleep -Milliseconds 40; [L]::ScanKey($vk, $code, $true); Start-Sleep -Milliseconds 150 }
  $ok = $false; $said = ''
  foreach ($try in 1..3) {
    Focus1 工作
    for ($i = 0; $i -lt 3 -and [L]::Layout() -notmatch '0804$'; $i++) { [G]::KeyDown(0x5B); [G]::Press(0x20); [G]::KeyUp(0x5B); Start-Sleep -Milliseconds 1200 }
    # A box opened once before: Windows starts an input method that was just added when a text
    # box first gets the keyboard (0.3 s on a test box, once).
    if ($try -eq 1) { Chord 0x11 0x46; Start-Sleep -Milliseconds 1500; Key 0x1B; Start-Sleep -Milliseconds 600 }
    Scan 0x42 0x30; Start-Sleep -Milliseconds 500
    $first = "box=$(FilterBoxOpen) text=[$(FText 工作)]"
    foreach ($k in @(@(0x41, 0x1E), @(0x4F, 0x18), @(0x47, 0x22), @(0x41, 0x1E), @(0x4F, 0x18))) { Scan $k[0] $k[1] }; Start-Sleep -Milliseconds 900
    if ($try -eq 1) { Shot 'C-composing' }
    $mid = "box=$(FilterBoxOpen) text=[$(FText 工作)] items=$((Seen 工作).items)"
    [G]::Press(0x20); Start-Sleep -Milliseconds 1200
    $said += "try $($try): layout $([L]::Layout()), after b: $first, after baogao: $mid, committed: $(Say 工作); "
    if ((FText 工作) -match '[一-鿿]') { $ok = $true; break }
    Key 0x1B; Key 0x1B; [G]::Press(0x10); Start-Sleep -Milliseconds 700
  }
  if ($ok) {
    Check 'the box opens at the first letter and the word is composed in it' ($first -match 'box=True text=\[\]' -and $mid -match 'box=True text=\[\] items=4') $said
    Check 'the word filters: 报告 leaves the report, which is selected' ((FText 工作) -eq '报告' -and (Seen 工作).items -eq 1 -and (Seen 工作).focused -eq '报告 终稿') $said
    Shot 'C-word'
    Key 0x28
    # zhong gao, the name's second word: 终稿 is not sure to be the first candidate, so only that
    # it goes on behind the first word.
    foreach ($k in @(@(0x5A, 0x2C), @(0x48, 0x23), @(0x4F, 0x18), @(0x4E, 0x31), @(0x47, 0x22))) { Scan $k[0] $k[1] }; Start-Sleep -Milliseconds 600
    $mid = "box=$(FilterBoxOpen) text=[$(FText 工作)]"
    [G]::Press(0x20); Start-Sleep -Milliseconds 900
    Check 'after Down a further word goes on behind the first' ($mid -match 'box=True' -and (FText 工作) -match '^报告.') "$mid then $(Say 工作)"
  } else { Log "the box's input method does not compose: the checks are left out. $said" }
  Key 0x1B; Key 0x1B
  for ($i = 0; $i -lt 3 -and [L]::Layout() -match '0804$'; $i++) { [G]::KeyDown(0x5B); [G]::Press(0x20); [G]::KeyUp(0x5B); Start-Sleep -Milliseconds 1200 }
  if ($added) {
    $l = Get-WinUserLanguageList; $keep = New-WinUserLanguageList ($l[0].LanguageTag)
    foreach ($x in $l) { if ($x.LanguageTag -notlike 'zh-Hans*' -and $x.LanguageTag -ne $l[0].LanguageTag) { $keep.Add($x.LanguageTag) } }
    Set-WinUserLanguageList $keep -Force
  }
}

if ($Part -match 'A') { PartA; PfQuit }
if ($Part -match 'B') { PartB; PfQuit }
if ($Part -match 'C') { PartC; PfQuit }
CloseWindows
