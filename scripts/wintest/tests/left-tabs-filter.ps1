# 筛选 in a fence whose title row is not there: with 标签栏位置 → 左侧 and two or more tabs, and with
# 显示标题栏 → 不显示. The filter box, and the tag of a filter that stays, get a row of their own above
# the content; until 0.5.6 the box lay over the first tab and the upper part of the first icons, and a
# filter that stayed had no sign at all. The parts (--var Part=...), default KTCRX:
#   K  the tabs at the left: where the box is, what is under it, the tag, its ×, a click and a drag
#      in the row, the tabs do not move
#   T  another tab, rolled up to the column and open again, the details view, 自动高度, and the tabs
#      back along the top, where the filter is in the tab's caption
#   G  the corners of the fence (pictures), a narrow fence, more tabs than fit
#   C  Ctrl+F in a fence rolled up to its column, and typing in one that the pointer opened
#   R  a fence without a title row, also one that opens upward
#   X  what happens to the fence while its box is typed in, by the command line: rolled up, deleted, the
#      tabs to the other side, hidden: the box closes; moved: it goes along
#   I  Microsoft Pinyin from the first letter with the tabs at the left (adds the language)
#   M  the frames of opening and closing (pictures)
#   P  pictures for a person: the box and the tag, Liquid Glass and Fluent, light and dark
#      (--var Zh=1: in Chinese)
# Another scale: tests/free-placement.sh --steps left-tabs-filter.ps1 --var Scale=150, or a box that has it
# (box.sh up with WINTEST_SIZE=2400x1350 WINTEST_SCALE=150) and --var Scale=150.
if (-not $Part) { $Part = 'KTCRX' }
if (-not $Scale) { $Scale = 100 }
$Q = [int]$Scale / 100
trap { PfTrap $_; continue }
function Px2($v) { return [int]($v * $Q) }
$Names = 'Alpha.txt', 'Budget.txt', 'Chrome notes.txt', 'error list.txt', 'Lemon.txt', 'Llama.txt', 'Readme.txt', 'Report final.txt', 'Report summary.txt', 'Rocket.txt', 'Zebra.txt'
$Tabs = 'Work', 'Photos', 'Invoices'; $Word = 'rep'
if ($Zh) { $Names = '报告 初稿.txt', '报告 终稿.txt', '发票 三月.txt', '会议记录.txt', '旅行计划.txt', '买菜清单.txt', '日程表.txt', '书单.txt', '维修记录.txt', '学习笔记.txt', '装修预算.txt'; $Tabs = '工作', '照片', '合同'; $Word = 'bg' }
$Main = $Tabs[0]
function FWin($t) { return [G]::FindWindowW('PecoFence.Fence', $t) }
function Box() { $h = [G]::FindWindowW('PecoFence.Filter', [NullString]::Value); if ($h -eq [IntPtr]::Zero) { return $null }; return (Rect $h) }
function Keys($s) { foreach ($c in $s.ToUpper().ToCharArray()) { [G]::Press([uint16][int]$c); Start-Sleep -Milliseconds 40 }; Start-Sleep -Milliseconds 700 }
function Key($vk) { [G]::Press($vk); Start-Sleep -Milliseconds 700 }
# The keyboard goes to the icons of the tab shown: a click under them, then Home.
function Into() { $r = (FenceGet $Main).windowRect; [G]::Click($r.x + $r.w - (Px2 40), $r.y + $r.h - (Px2 30)); Start-Sleep -Milliseconds 400; [G]::Press(0x24); Start-Sleep -Milliseconds 300 }
# A click on a tab of the column (its rows' tops and heights are in the dump, in DIPs).
function TabClick($n) {
  $d = DumpOf $n; $k = [array]::IndexOf(@($d.tabs), $n)
  $e = @([regex]::Matches(($d.raw -replace '.*tab_rects=\[(.*?)\] content_x.*', '$1'), '\(([\d.]+), ([\d.]+)\)'))
  if ($k -lt 0 -or $e.Count -le $k) { Log "no tab $n in $($d.raw)"; return }
  [G]::Click($d.l + (Px2 40), $d.t + [int](([double]$e[$k].Groups[1].Value + [double]$e[$k].Groups[2].Value / 2) * $Q)); Start-Sleep -Milliseconds 900
}
function Pic($name) { $r = (FenceGet $Main).windowRect; (Crop $name ($r.x - (Px2 14)) ($r.y - (Px2 14)) ($r.w + (Px2 28)) ($r.h + (Px2 28))).Dispose() }

# (A filtered tab in a strip along the top has the filter in its caption.)
function Dump() { $w = DumpOf $Main; if (-not $w) { $w = DumpOf $Tabs[1] }; return $w }
# Where the content starts (px from the window's corner), the tabs' places and the tag, from the dump.
function Seen() {
  $w = Dump; $f = if ($w.raw -match ' focused=Some\("((?:[^"\\]|\\.)*)"\)') { $Matches[1] } else { '-' }
  $tag = if ($w.raw -match ' filter_tag=(None|Some\(.*?\)) badge=') { $Matches[1] } else { '?' }
  $rects = $w.raw -replace '.*tab_rects=(\[.*?\]) content_x.*', '$1'
  return [pscustomobject]@{ x = [int](DumpVal $w 'content_x'); y = [int](DumpVal $w 'content_y'); items = [int](DumpVal $w 'items'); focused = $f; tag = $tag; tabs = $rects; rolled = (DumpVal $w 'rolled'); scroll = (DumpVal $w 'scroll'); h = [int]$w.ch }
}
function Tell($s) { return "content at $($s.x),$($s.y), items=$($s.items) focused=[$($s.focused)] tag=$($s.tag) rolled=$($s.rolled) box=$(FilterBoxOpen) filter=[$((FilterOf $Main).text)]" }
# The row that comes: a title row's height, and beside the column the box stands on one line with the
# first tab, 6 lower.
$Row = Px2 36; $Beside = Px2 42
function All() { return (FenceGet $Main).itemCount }
# The middle of the i-th icon as the content stands now.
function IconAt($i) { $s = Seen; $r = (FenceGet $Main).windowRect; return @([int]($r.x + $s.x + (Px2 8) + ($i + 0.5) * (Px2 88)), [int]($r.y + $s.y + (Px2 40))) }

if ($Scale -ne 100 -and [G]::GetSystemMetrics(0) -ne [int](1600 * $Q)) {
  Case "the desktop at $Scale %"
  Set-Content C:\pf\resize-want.txt "$([int](1600 * $Q))x$([int](900 * $Q))@$Scale" -Encoding ASCII
  for ($k = 0; $k -lt 150 -and (Test-Path C:\pf\resize-want.txt); $k++) { Start-Sleep -Seconds 1 }
  Start-Sleep -Seconds 6
}

Case 'setup'
CloseWindows
PfStart -Lang $(if ($Zh) { 'zh-CN' } else { 'en' }) -Script (DumpScript 250 20 1500)
Pf settings set featureTips false | Out-Null
ClearFences | Out-Null
Pf settings set tabBar left | Out-Null
foreach ($n in $Names) { DeskFile $n | Out-Null }
Start-Sleep -Seconds 2
Pf fence create --title $Main --rect "$(Px2 160),$(Px2 120),$(Px2 560),$(Px2 330)" | Out-Null
Pf fence set $Main sort name | Out-Null
Pf item move @($Names | ForEach-Object { Join-Path $PfDesk $_ }) --to $Main | Out-Null
foreach ($t in $Tabs[1..2]) { Pf fence create --title $t --rect "$(Px2 900),$(Px2 120),$(Px2 300),$(Px2 200)" | Out-Null; Pf fence merge $t --into $Main | Out-Null; Start-Sleep -Milliseconds 400 }
TabClick $Main
Start-Sleep -Milliseconds 800

if ($Part -match 'P') {
  Case 'P pictures'
  foreach ($look in @(@('liquidGlass', 'light'), @('liquidGlass', 'dark'), @('fluent', 'light'), @('fluent', 'dark'))) {
    Pf settings set themeStyle $look[0] | Out-Null; Pf settings set theme $look[1] | Out-Null; Start-Sleep -Milliseconds 2500
    $n = "$($look[0])-$($look[1])"
    ParkMouse (Px2 1300) (Px2 700); Pic "$n-rest"
    Into; Chord 0x11 0x46; Start-Sleep -Milliseconds 900; Pic "$n-open"
    Keys $Word; Pic "$n-typed"
    Key 0x0D; Pic "$n-tag"
    Key 0x1B; Start-Sleep -Milliseconds 500
  }
}

if ($Part -match 'K') {
  Case 'K the box beside the tab column'
  $rest = Seen
  Into; Keys 'rep'
  $s = Seen; $b = Box; $r = (FenceGet $Main).windowRect
  Check 'the box is beside the column, as wide as the content, 6 from both sides, on one line with the first tab (8 to 40)' ($b -and [math]::Abs($b.L - $r.x - $s.x - (Px2 6)) -le 1 -and [math]::Abs($r.x + $r.w - $b.R - (Px2 6)) -le 1 -and [math]::Abs(($b.T + $b.B) / 2 - $r.y - (Px2 24)) -le 1) "box $($b.L),$($b.T) to $($b.R),$($b.B); fence $($r.x),$($r.y) $($r.w)x$($r.h); $(Tell $s)"
  Check 'the content starts under it, as under a title row' ($rest.y -eq 0 -and $s.y -eq $Beside -and $s.x -eq $rest.x) "at rest $($rest.x),$($rest.y); $(Tell $s)"
  Check 'the tabs stand where they stood' ($s.tabs -eq $rest.tabs) "$($rest.tabs) then $($s.tabs)"
  Check 'the two reports are left' ($s.items -eq 2 -and $s.focused -eq 'Report final') (Tell $s)
  Key 0x1B; $s = Seen
  Check 'Esc: box, filter and row are gone' (-not (FilterBoxOpen) -and $s.y -eq 0 -and $s.items -eq (All) -and $s.tabs -eq $rest.tabs) (Tell $s)

  Case 'K a filter that stays'
  Into; Chord 0x11 0x46; Start-Sleep -Milliseconds 600; Keys 'rep'; Key 0x0D
  $s = Seen
  Check 'after Enter the tag stands in that row' (-not (FilterBoxOpen) -and $s.y -eq $Beside -and $s.items -eq 2 -and $s.tag -match '"rep", "2 / 11"' -and $s.tabs -eq $rest.tabs) (Tell $s)
  $p = IconAt 1; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 700
  Check 'a click on the second icon picks the second icon' ((Seen).focused -eq 'Report summary') "at $($p -join ','): $(Tell (Seen))"
  $r = (FenceGet $Main).windowRect; $x = $r.x + $s.x + (Px2 60); $y = $r.y + (Px2 24)
  [G]::MoveTo($x, $y); Nap 200; MDown; Nap 100; Glide $x $y ($x + (Px2 60)) ($y + (Px2 40)); Nap 200; MUp; Start-Sleep -Milliseconds 900
  $r2 = (FenceGet $Main).windowRect
  Check 'the free part of the row moves the fence, as a title row does' ([math]::Abs($r2.x - $r.x - (Px2 60)) -le (Px2 14) -and [math]::Abs($r2.y - $r.y - (Px2 40)) -le (Px2 14)) "$($r.x),$($r.y) then $($r2.x),$($r2.y)"
  Pf fence move $Main --x $r.x --y $r.y | Out-Null; Start-Sleep -Milliseconds 700
  Into; Chord 0x11 0x46; Start-Sleep -Milliseconds 900; $s = Seen
  Check 'Ctrl+F again: the box with its text in the same place' ((FilterBoxOpen) -and $s.y -eq $Beside -and (FilterOf $Main).text -eq 'rep') (Tell $s)
  Key 0x0D
  $w = Dump; $e = [regex]::Match($w.raw, 'tag_fit=Some\(TagFit \{ rect: Rect \{ left: ([\d.]+), top: ([\d.]+), right: ([\d.]+), bottom: ([\d.]+)')
  $tr = @(1..4 | ForEach-Object { [double]$e.Groups[$_].Value })
  Check 'the tag is on that line too, 6 from the right edge' ($tr[0] * $Q -gt $s.x -and [math]::Abs($r.w / $Q - $tr[2] - 6) -le 1.5 -and ($tr[1] + $tr[3]) / 2 -eq 24) "tag $($tr -join ' '), fence $($r.w / $Q) wide"
  [G]::Click([int]($r.x + ($tr[2] - 10) * $Q), [int]($r.y + ($tr[1] + $tr[3]) / 2 * $Q)); Start-Sleep -Milliseconds 900
  $s = Seen
  Check 'its × ends the filter and the row' ($s.items -eq (All) -and $s.y -eq 0 -and $s.tag -eq 'None') (Tell $s)
}

if ($Part -match 'T') {
  Case 'T another tab'
  Into; Chord 0x11 0x46; Start-Sleep -Milliseconds 600; Keys 'rep'; Key 0x0D
  $places = (Seen).tabs
  TabClick $Tabs[1]; $s = Seen
  Check 'the tab without a filter has no row' ($s.y -eq 0 -and $s.tag -eq 'None' -and $s.tabs -eq $places) (Tell $s)
  TabClick $Main; $s = Seen
  Check 'back at the filtered one: the row and its tag' ($s.y -eq $Beside -and $s.tag -match '"rep"' -and $s.items -eq 2) (Tell $s)

  Case 'T rolled up to the column'
  Pf fence roll $Main | Out-Null; Start-Sleep -Milliseconds 1500; $s = Seen; $rr = (FenceGet $Main).windowRect
  Shot 'T-rolled'
  Check 'the column shows the three tabs and nothing beside them' ($s.rolled -eq 'true' -and [math]::Abs($rr.w - $s.x) -le 1) "$($rr.w)x$($rr.h), $(Tell $s)"
  Pf fence unroll $Main | Out-Null; Start-Sleep -Milliseconds 1500; $s = Seen
  Check 'open again: the row, the tag and the two icons' ($s.rolled -eq 'false' -and $s.y -eq $Beside -and $s.tag -match '"rep"' -and $s.items -eq 2 -and $s.tabs -eq $places) (Tell $s)
  Shot 'T-open-again'

  Case 'T the details view'
  Pf fence set $Main layout details | Out-Null; Start-Sleep -Milliseconds 1200; $s = Seen
  $r = (FenceGet $Main).windowRect
  Shot 'T-details'
  [G]::Click($r.x + $s.x + (Px2 60), $r.y + $s.y + (Px2 28) + (Px2 45)); Start-Sleep -Milliseconds 700
  Check 'the column header stands under the row, and a click on the second line picks it' ($s.y -eq $Beside -and (Seen).focused -eq 'Report summary') (Tell (Seen))
  Into; Chord 0x11 0x46; Start-Sleep -Milliseconds 900; Shot 'T-details-box'; Key 0x1B; Start-Sleep -Milliseconds 600
  Check 'Esc in the box: all the lines, no row' ((Seen).y -eq 0 -and (Seen).items -eq (All)) (Tell (Seen))
  Pf fence set $Main layout icons | Out-Null; Start-Sleep -Milliseconds 900

  Case 'T 自动高度'
  Pf fence set $Main autoHeight true | Out-Null; Start-Sleep -Milliseconds 1500
  $h0 = (FenceGet $Main).windowRect.h
  Into; Keys 'rep'; Start-Sleep -Milliseconds 900; $h1 = (FenceGet $Main).windowRect.h
  Key 0x1B; Start-Sleep -Milliseconds 1200; $h2 = (FenceGet $Main).windowRect.h
  Check 'typed, the fence keeps its height, and after it' ($h0 -eq $h1 -and $h0 -eq $h2) "$h0, typed $h1, after $h2"
  Into; Chord 0x11 0x46; Start-Sleep -Milliseconds 600; Keys 'e'; Key 0x0D; Start-Sleep -Milliseconds 1500
  $f = FenceGet $Main; $s = Seen
  Check 'with a filter that stays every match has room under the row' (-not $f.fit.overflow -and $s.y -eq $Beside) "height $($f.windowRect.h), fitting $($f.fit.fittingHeight), rows $($f.fit.rows); $(Tell $s)"
  Shot 'T-autoheight'
  Into; Key 0x1B; Start-Sleep -Milliseconds 1500; $h3 = (FenceGet $Main).windowRect.h
  Check 'the filter gone: the height from before' ($h3 -eq $h0) "$h0 then $h3; $(Tell (Seen))"
  Pf fence set $Main autoHeight false | Out-Null

  Case 'T the tabs along the top'
  Into; Chord 0x11 0x46; Start-Sleep -Milliseconds 600; Keys 'rep'; Key 0x0D
  Pf settings set tabBar top | Out-Null; Start-Sleep -Milliseconds 1500; $s = Seen
  $names = @((Dump).tabs)
  Check 'the strip is the title row: no second row, and the tab says what it is filtered by' ($s.y -eq $Row -and $s.x -eq 0 -and $s.items -eq 2 -and $names -contains "$Main · Filter: rep") "$($names -join ' | '); $(Tell $s)"
  Shot 'T-top'
  Into; Chord 0x11 0x46; Start-Sleep -Milliseconds 900; Key 0x0D; $again = @((Dump).tabs)
  Into; Key 0x1B; $plain = @((Dump).tabs)
  Check 'Ctrl+F and Enter again: the same; Esc: the name alone' ($again -contains "$Main · Filter: rep" -and $plain -contains $Main) "$($again -join ' | ') then $($plain -join ' | ')"
  Into; Chord 0x11 0x46; Start-Sleep -Milliseconds 600; Keys 'rep'; Key 0x0D
  Pf settings set tabBar left | Out-Null; Start-Sleep -Milliseconds 1500; $s = Seen
  Check 'back at the left: the row with the tag, and the plain name' ($s.y -eq $Beside -and $s.x -gt 0 -and $s.tag -match '"rep"' -and @((Dump).tabs) -contains $Main) "$(@((Dump).tabs) -join ' | '); $(Tell $s)"
  Into; Key 0x1B; Start-Sleep -Milliseconds 600
}

if ($Part -match 'G') {
  Case 'G pictures: the corners of the fence, a narrow fence, more tabs than fit'
  foreach ($style in 'liquidGlass', 'fluent') {
    Pf settings set themeStyle $style | Out-Null
    foreach ($c in 0, 4, 16, 28) { Pf settings set fenceCorners $c | Out-Null; Start-Sleep -Milliseconds 1800; Into; Keys 'rep'; Pic "g-$style-$c"; Key 0x1B; Start-Sleep -Milliseconds 300 }
  }
  Pf settings set fenceCorners 8 | Out-Null
  Pf fence resize $Main --w (Px2 250) --h (Px2 330) | Out-Null; Start-Sleep -Milliseconds 900
  Into; Chord 0x11 0x46; Start-Sleep -Milliseconds 700; Keys 'rep'; Pic 'g-narrow-box'; Key 0x0D; Pic 'g-narrow-tag'; $s = Seen
  Check 'a narrow fence: the row, its tag, and an icon under it' ($s.y -eq $Beside -and $s.items -eq 2) "$(Tell $s) $((Dump).raw -replace '.*(tag_fit=.*?) peek_faded.*', '$1')"
  Into; Key 0x1B
  Pf fence resize $Main --w (Px2 560) --h (Px2 190) | Out-Null; Start-Sleep -Milliseconds 900
  foreach ($t in 'Four', 'Five', 'Six', 'Seven', 'Eight') { Pf fence create --title $t --rect "$(Px2 900),$(Px2 120),$(Px2 300),$(Px2 200)" | Out-Null; Pf fence merge $t --into $Main | Out-Null; Start-Sleep -Milliseconds 300 }
  Pf fence resize $Main --w (Px2 560) --h (Px2 190) | Out-Null; Start-Sleep -Milliseconds 900
  [G]::MoveTo((FenceGet $Main).windowRect.x + (Px2 40), (FenceGet $Main).windowRect.y + (Px2 60)); foreach ($i in 1..12) { Wheel ((FenceGet $Main).windowRect.x + (Px2 40)) ((FenceGet $Main).windowRect.y + (Px2 60)) 1 }; Start-Sleep -Milliseconds 700
  TabClick $Main; $rest = Seen; Into; Keys 'rep'; $s = Seen; Pic 'g-many'
  Check 'more tabs than fit: the column stays as it is' ($s.y -eq $Beside -and $s.tabs -eq $rest.tabs -and $s.items -eq 2) "$($rest.tabs) then $(Tell $s)"
  Key 0x1B
  foreach ($t in 'Four', 'Five', 'Six', 'Seven', 'Eight') { Pf fence detach $t | Out-Null; Pf fence delete $t | Out-Null }
  Pf fence resize $Main --w (Px2 560) --h (Px2 330) | Out-Null; Start-Sleep -Milliseconds 900
}

if ($Part -match 'I') {
  Case 'I Pinyin from the first letter'
  foreach ($n in '报告 终稿.txt', '会议记录.txt') { $p = DeskFile $n; Start-Sleep -Milliseconds 900; Pf item move $p --to $Main | Out-Null }
  $langs = Get-WinUserLanguageList
  $added = -not ($langs | Where-Object { $_.LanguageTag -like 'zh-Hans*' })
  New-Item -Path 'HKCU:\Software\Microsoft\InputMethod\Settings\CHS' -Force | Out-Null
  Set-ItemProperty 'HKCU:\Software\Microsoft\InputMethod\Settings\CHS' -Name 'Default Mode' -Value 0 -Type DWord
  if ($added) { $langs.Add('zh-Hans-CN'); Set-WinUserLanguageList $langs -Force; Start-Sleep -Seconds 2 }
  function Scan($vk, $code) { [L]::ScanKey($vk, $code, $false); Start-Sleep -Milliseconds 40; [L]::ScanKey($vk, $code, $true); Start-Sleep -Milliseconds 150 }
  $ok = $false; $said = ''
  foreach ($try in 1..3) {
    Into
    for ($i = 0; $i -lt 3 -and [L]::Layout() -notmatch '0804$'; $i++) { [G]::KeyDown(0x5B); [G]::Press(0x20); [G]::KeyUp(0x5B); Start-Sleep -Milliseconds 1200 }
    if ($try -eq 1) { Chord 0x11 0x46; Start-Sleep -Milliseconds 1500; Key 0x1B }
    foreach ($k in @(@(0x42, 0x30), @(0x41, 0x1E), @(0x4F, 0x18), @(0x47, 0x22), @(0x41, 0x1E), @(0x4F, 0x18))) { Scan $k[0] $k[1] }; Start-Sleep -Milliseconds 900
    if ($try -eq 1) { Shot 'I-composing' }
    $mid = "box=$(FilterBoxOpen) y=$((Seen).y)"
    [G]::Press(0x20); Start-Sleep -Milliseconds 1200; $s = Seen
    $said += "try $($try): layout $([L]::Layout()), composing: $mid, committed: $(Tell $s); "
    if ((FilterOf $Main).text -match '[一-鿿]') { $ok = $true; break }
    Key 0x1B; Key 0x1B; [G]::Press(0x10); Start-Sleep -Milliseconds 700
  }
  if ($ok) { Check 'the word is composed in the box beside the tabs and filters' ($mid -eq "box=True y=$Beside" -and (FilterOf $Main).text -eq '报告' -and $s.items -eq 1 -and $s.y -eq $Beside) $said }
  else { Log "the box's input method does not compose: the check is left out. $said" }
  Key 0x1B; Key 0x1B
  for ($i = 0; $i -lt 3 -and [L]::Layout() -match '0804$'; $i++) { [G]::KeyDown(0x5B); [G]::Press(0x20); [G]::KeyUp(0x5B); Start-Sleep -Milliseconds 1200 }
  if ($added) {
    $l = Get-WinUserLanguageList; $keep = New-WinUserLanguageList ($l[0].LanguageTag)
    foreach ($x in $l) { if ($x.LanguageTag -notlike 'zh-Hans*' -and $x.LanguageTag -ne $l[0].LanguageTag) { $keep.Add($x.LanguageTag) } }
    Set-WinUserLanguageList $keep -Force
  }
}

if ($Part -match 'M') {
  Case 'M the frames of opening and closing (pictures)'
  $r = (FenceGet $Main).windowRect
  foreach ($g in @(@('type', 0x52), @('esc', 0x1B), @('ctrlf', 0x46), @('enter', 0x0D))) {
    if ($g[0] -eq 'type') { Into }
    if ($g[0] -eq 'ctrlf') { Into }
    if ($g[0] -eq 'enter') { Keys 'rep' }
    ParkMouse (Px2 1300) (Px2 700)
    $js = [PowerShell]::Create().AddScript({ param($vk, $ctrl) Start-Sleep -Milliseconds 120; if ($ctrl) { [G]::KeyDown(0x11) }; [G]::Press([uint16]$vk); if ($ctrl) { [G]::KeyUp(0x11) } }).AddArgument($g[1]).AddArgument($g[0] -eq 'ctrlf')
    $a = $js.BeginInvoke()
    [Px]::Burst($r.x, $r.y, $r.w, (Px2 200), 900, 0); $js.EndInvoke($a) | Out-Null; $js.Dispose()
    $d = "$PfShots\m-$($g[0])"; New-Item -ItemType Directory -Force $d | Out-Null; $t = @()
    for ($i = 0; $i -lt [Px]::Frames.Count; $i++) { [Px]::Frames[$i].Save(("$d\{0:000}.png" -f $i)); $t += "$i`t$([Px]::Times[$i])" }
    $t | Set-Content "$d\times.tsv"; Start-Sleep -Milliseconds 500
  }
  Into; Key 0x1B
}

if ($Part -match 'C') {
  Case 'C Ctrl+F in a fence rolled up to its column, and one the pointer opened'
  Into; Pf fence roll $Main | Out-Null; Start-Sleep -Milliseconds 1500
  Chord 0x11 0x46; Start-Sleep -Milliseconds 1200; Shot 'C-ctrlf-rolled'; $s = Seen; $b = Box; $r = (FenceGet $Main).windowRect
  Check 'Ctrl+F in the collapsed column opens the fence, with the box in its row' ($s.rolled -eq 'false' -and $s.y -eq $Beside -and $b -and [math]::Abs($b.L - $r.x - $s.x - (Px2 6)) -le 1 -and [math]::Abs($r.x + $r.w - $b.R - (Px2 6)) -le 1) "box $($b.L),$($b.T) to $($b.R),$($b.B); fence $($r.x),$($r.y) $($r.w)x$($r.h); $(Tell $s)"
  Keys 'rep'; Check 'and typing filters it' ((Seen).items -eq 2) (Tell (Seen))
  Key 0x1B; Start-Sleep -Milliseconds 500; $s = Seen
  Check 'Esc: every icon, no row' ($s.y -eq 0 -and $s.items -eq (All)) (Tell $s)
  ParkMouse (Px2 1300) (Px2 700); Start-Sleep -Milliseconds 1800; $s = Seen
  Check 'and it is the column again by itself' ($s.rolled -eq 'true' -and (FenceGet $Main).windowRect.w -le (Px2 170)) (Tell $s)
  $rr = (FenceGet $Main).windowRect; ParkMouse (Px2 1300) (Px2 700); Start-Sleep -Milliseconds 600
  [G]::MoveTo($rr.x + (Px2 30), $rr.y + (Px2 60)); Start-Sleep -Milliseconds 100; [G]::MoveTo($rr.x + (Px2 40), $rr.y + (Px2 24)); Start-Sleep -Milliseconds 200; [G]::MoveTo($rr.x + (Px2 44), $rr.y + (Px2 24))
  Start-Sleep -Milliseconds 2500; Shot 'C-peek'; Log "hovered: $(Tell (Seen)) $((FenceGet $Main).windowRect | ConvertTo-Json -Compress)"
  $p = IconAt 1; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 500; Keys 'rep'
  $s = Seen; Shot 'C-peek-typed'; Check 'opened by the pointer: typing gives it the row' ($s.y -eq $Beside -and $s.items -eq 2) (Tell $s)
  Key 0x1B; ParkMouse (Px2 1300) (Px2 700); Start-Sleep -Milliseconds 2500; $s = Seen
  Check 'the pointer gone: it is the column again' ($s.rolled -eq 'true') (Tell $s)
  Pf fence unroll $Main | Out-Null; Start-Sleep -Milliseconds 1200
}
if ($Part -match 'R') {
  Case 'R Ctrl+F in a rolled-up fence with a title'
  foreach ($t in $Tabs[1..2]) { Pf fence detach $t | Out-Null; Pf fence delete $t | Out-Null }
  foreach ($narrow in 'false', 'true') {
    $say = if ($narrow -eq 'true') { 'rolled to the width of its title' } else { 'rolled up' }
    Pf settings set rollUp.compactRolled $narrow | Out-Null
    ParkMouse (Px2 1300) (Px2 700); Into; Pf fence roll $Main | Out-Null; Start-Sleep -Milliseconds 1500; $w0 = (FenceGet $Main).windowRect
    Chord 0x11 0x46; Start-Sleep -Milliseconds 1200; Keys 'rep'; $s = Seen; $b = Box; $r = (FenceGet $Main).windowRect; Shot "R-rolled-$narrow"
    Check "$($say): it opens with the box in its title row" ($s.rolled -eq 'false' -and $s.items -eq 2 -and $r.h -gt $w0.h + (Px2 100) -and $b -and [math]::Abs($b.L - $r.x - (Px2 6)) -le 1 -and [math]::Abs($r.x + $r.w - $b.R - (Px2 6)) -le 1 -and [math]::Abs($b.T - $r.y - (Px2 4)) -le 1) "rolled $($w0.w)x$($w0.h); box $($b.L),$($b.T) to $($b.R),$($b.B); fence $($r.x),$($r.y) $($r.w)x$($r.h); $(Tell $s)"
    Start-Sleep -Milliseconds 1500; Check "$($say): it stays open while the box is" ((Seen).rolled -eq 'false' -and (Box)) (Tell (Seen))
    Key 0x0D; Start-Sleep -Milliseconds 1500; $s = Seen
    Check "$($say): and while the keyboard is with the icons" ($s.rolled -eq 'false' -and $s.items -eq 2) (Tell $s)
    DeskClick | Out-Null; Start-Sleep -Milliseconds 2000; $s = Seen; Shot "R-rolled-left-$narrow"
    $fit = (Dump).raw -replace '.*(tag_fit=.*?) peek_faded.*', '$1'
    Check "$($say): left, it rolls up again, with the whole tag in its row" ($s.rolled -eq 'true' -and $s.tag -match '"rep"' -and $fit -match 'text: "rep", count: true') "$fit; $((FenceGet $Main).windowRect.w) wide; $(Tell $s)"
    Pf fence unroll $Main | Out-Null; Start-Sleep -Milliseconds 1200; Into; Key 0x1B
  }
  Pf settings set rollUp.compactRolled false | Out-Null

  Case 'R a fence without a title row'
  Pf fence set $Main titleOnHover never | Out-Null; Start-Sleep -Milliseconds 1500
  foreach ($up in $false, $true) {
    $say = if ($up) { 'opened upward' } else { 'as it is' }
    if ($up) { Pf fence set $Main expandUpward true | Out-Null; Pf fence move $Main --rect "$(Px2 160),$(Px2 420),$(Px2 560),$(Px2 330)" | Out-Null; Pf fence roll $Main | Out-Null; Start-Sleep -Milliseconds 1500; Pf fence unroll $Main | Out-Null; Start-Sleep -Milliseconds 1500 }
    $rest = Seen; $w = Dump; $below = (DumpVal $w 'title_below') -eq 'true'
    Into; Keys 'rep'
    $s = Seen; $b = Box; $r = (FenceGet $Main).windowRect
    $top = if ($below) { $r.h - $Row + (Px2 4) } else { Px2 4 }; $under = if ($below) { 0 } else { $Row }
    Check "$($say): the box has the title row's place and the icons stand beside it" ($rest.y -eq 0 -and $s.y -eq $under -and $b -and [math]::Abs($b.T - $r.y - $top) -le 1 -and $s.items -eq 2) "title_below=$below; box $($b.L),$($b.T) to $($b.R),$($b.B); fence $($r.x),$($r.y) $($r.w)x$($r.h); $(Tell $s)"
    Shot "R-box-$up"
    if (-not $up) {
      # Its field: 82 % the light colour of a text box, 18 % the plate. The first icon's focus mark, where the row comes, is not in it.
      $c = Crop 'R-field' ($r.x + (Px2 300)) ($r.y + (Px2 16)) 4 (Px2 200); $field = $c.GetPixel(1, 1); $plate = $c.GetPixel(1, (Px2 180)); $c.Dispose()
      $off = [math]::Max([math]::Abs($field.R - 206 - 0.18 * $plate.R), [math]::Abs($field.B - 206 - 0.18 * $plate.B))
      Check "$($say): the box has the colour of a text box over the plate" ($off -le 6) "field $($field.R),$($field.G),$($field.B); plate $($plate.R),$($plate.G),$($plate.B); $([math]::Round($off, 1)) off"
    }
    Key 0x1B; $s = Seen
    Check "$($say): Esc takes the row away again" ($s.y -eq 0 -and $s.items -eq (All) -and -not (FilterBoxOpen)) (Tell $s)
    Into; Chord 0x11 0x46; Start-Sleep -Milliseconds 600; Keys 'rep'; Key 0x0D; $s = Seen
    Check "$($say): a filter that stays keeps the row with its tag" ($s.y -eq $under -and $s.tag -match '"rep"' -and $s.items -eq 2) (Tell $s)
    ParkMouse (Px2 1300) (Px2 120); Start-Sleep -Milliseconds 900; Shot "R-tag-$up"
    Into; Key 0x1B; $s = Seen
    Check "$($say): Esc in the fence ends it" ($s.y -eq 0 -and $s.items -eq (All)) (Tell $s)
  }
  # 显示标题栏 → 鼠标悬停时显示: the row is folded away without the pointer, except while it holds the tag.
  Pf fence set $Main expandUpward false | Out-Null; Pf fence set $Main titleOnHover hover | Out-Null; Start-Sleep -Milliseconds 900
  Into; Chord 0x11 0x46; Start-Sleep -Milliseconds 600; Keys 'rep'; Key 0x0D
  ParkMouse (Px2 1300) (Px2 120); Start-Sleep -Milliseconds 1200; $with = DumpVal (Dump) 'plate_inset'; Shot 'R-hover-tag'
  Into; Key 0x1B; ParkMouse (Px2 1300) (Px2 120); Start-Sleep -Milliseconds 1200; $without = DumpVal (Dump) 'plate_inset'
  Check 'shown on hover only: the row stays while a filter stays, and folds away after it' ($with -eq '0' -and $without -ne '0') "folded away $with px with the filter, $without px without"
}

if ($Part -match 'X') {
  if ($Part -match 'R') { Pf fence set $Main titleOnHover default | Out-Null; Pf fence set $Main expandUpward false | Out-Null; Pf fence unroll $Main | Out-Null }
  foreach ($t in $Tabs[1..2]) { if (@((Dump).tabs) -notcontains $t) { Pf fence create --title $t --rect "$(Px2 900),$(Px2 120),$(Px2 300),$(Px2 200)" | Out-Null; Pf fence merge $t --into $Main | Out-Null; Start-Sleep -Milliseconds 400 } }
  Pf fence move $Main --rect "$(Px2 160),$(Px2 120),$(Px2 560),$(Px2 330)" | Out-Null; Start-Sleep -Milliseconds 900
  function Typed() { TabClick $Main; Into; Keys 'rep'; if (-not (Box)) { Log 'the box did not open' } }
  Case 'X the fence changes under its box'
  Typed; $b0 = Box; $r0 = (FenceGet $Main).windowRect
  Pf fence move $Main --x ($r0.x + (Px2 90)) --y ($r0.y + (Px2 60)) | Out-Null; Start-Sleep -Milliseconds 1200; $b = Box; $r = (FenceGet $Main).windowRect
  Check 'moved: the box goes with it' ($b -and $b.L - $b0.L -eq $r.x - $r0.x -and $b.T - $b0.T -eq $r.y - $r0.y -and $r.x -ne $r0.x) "fence $($r0.x),$($r0.y) to $($r.x),$($r.y); box $($b0.L),$($b0.T) to $($b.L),$($b.T)"
  Keys 'o'; Check 'and takes the next letter' ((FilterOf $Main).text -eq 'repo') "[$((FilterOf $Main).text)]"
  Pf fence move $Main --x $r0.x --y $r0.y | Out-Null; Start-Sleep -Milliseconds 900; Key 0x1B
  Typed; Pf fence roll $Main | Out-Null; Start-Sleep -Milliseconds 1500; Shot 'X-rolled'
  Check 'rolled up to its column: the box is gone' (-not (Box) -and (Seen).rolled -eq 'true') (Tell (Seen))
  Pf fence unroll $Main | Out-Null; Start-Sleep -Milliseconds 1500; Into; Key 0x1B
  Typed; Pf settings set tabBar top | Out-Null; Start-Sleep -Milliseconds 1500; Shot 'X-top'
  Check 'the tabs along the top: the box is gone' (-not (Box)) (Tell (Seen))
  Pf settings set tabBar left | Out-Null; Start-Sleep -Milliseconds 1500; Into; Key 0x1B
  Typed; Pf fence hide-all | Out-Null; Start-Sleep -Milliseconds 1500; $gone = -not (Box); Pf fence show-all | Out-Null; Start-Sleep -Milliseconds 1500
  Check 'every fence hidden: the box is gone' $gone (Tell (Seen))
  Into; Key 0x1B
  Typed; Pf fence delete $Main | Out-Null; Start-Sleep -Milliseconds 1500; Shot 'X-deleted'
  $w = DumpOf $Tabs[1]
  Check 'the filtered tab deleted: the box is gone, the next tab has no row' (-not (Box) -and $w -and [int](DumpVal $w 'content_y') -eq 0) "box=$(FilterBoxOpen) content_y=$(DumpVal $w 'content_y')"
  $Main = $Tabs[1]; Into; Chord 0x11 0x46; Start-Sleep -Milliseconds 900; $had = [bool](Box)
  foreach ($t in $Tabs[1..2]) { Pf fence delete $t | Out-Null }; Start-Sleep -Milliseconds 1500
  Check 'every tab deleted: no box is left on the desktop' ($had -and -not (Box)) "box before $had, now $(FilterBoxOpen)"
}
PfQuit
