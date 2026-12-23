# The icon menu is built without the UI thread waiting: while the shell helper builds Windows'
# part of the menu, PecoFence's UI thread goes on handling its messages (the fences answer the
# pointer, paint and animate), and the menu shows when the helper has it. The menu belongs to the
# right-click or key that asked for it: a press of a mouse button, the wheel, a key, a hotkey or
# another window coming to the front before it shows means that no menu comes. After the Menu
# key or Shift+F10 the keys that follow wait for the menu.
#   run.sh --extra target/wintest-shellext scripts/wintest/tests/menu-no-wait.ps1
# The test extension (tools/shellext-fault) makes the build slow (fault.txt: "QueryContextMenu
# slow <ms>") or never return ("QueryContextMenu hang").
#   N  numbers: the first menu after the start, six more, three with a build of 300 ms, one
#      with an extension that hangs (5 s); for each the time to the menu, the program's own
#      times and the longest stretch in which the UI thread took no message (run it with
#      --var GuardMs=50 so that the hang watch writes every stretch from 50 ms on)
#   I  what an input does while a menu is being built (a build of $Slow ms, 3 s): nothing, a
#      click on another icon, a right-click on another icon, Esc, a letter, Delete, a drag, the
#      pointer at rest on another icon, the wheel, a click in another program, the Peek hotkey;
#      after the Menu key: Down and Esc (they wait for the menu, as keys that follow the key
#      that asked for it are meant for it) and a click; and a click during a build that hangs
#   R  (by hand: --var Part=R --var RecTag=before) the three recordings of the before / after
#      clips: a right-click, one with a build of 300 ms, one with an extension that hangs
#      while the pointer goes to other icons and clicks one, a drag begun during a build of
#      3 s and let go where a row of the menu is by then, and a submenu whose extension
#      takes 1.5 s to fill it
#   P  (by hand, for a PC with its own programs' menu extensions; no test extension needed:
#      --var Part=P --var GuardMs=50) five starts, the first three menus after each: the time
#      to the menu and the longest stretch without a message, to compare two builds
#   S  (by hand, a console session with two monitors of different scales, set up by
#      hyperv/vdd-two-monitors.ps1: --var Part=S) the fence on the second monitor: the menu
#      at the click's point and at that monitor's scale, a click there and a right-click on
#      the first monitor during the build
#   T  (by hand: --var Part=T) a finger and a pen, sent as pointer input: a held press brings
#      the menu when it is built, a tap on another icon during the build means no menu
#   E  (by hand: --var Part=E) an input method is composing a word (Microsoft Pinyin, the
#      Japanese and the Korean input method) in Peek's search box, behind a search with
#      results and in an icon's name box when the right-click comes: the menu comes and
#      stays, no letter of the word runs one of its rows, the search, its results and the
#      icon's name are what they were
# Parts: run.sh --var Part=N ... (default: NI). About 5 minutes.
$PfAllowLogErrors = $true
if (-not $Part) { $Part = 'NI' }
if (-not $Slow) { $Slow = 3000 }
$Slow = [int]$Slow
trap { PfTrap $_; continue }

$ExtDir = "$PfRun\ext"
$ExtClsid = '{7C0F1E5A-51B6-4E0C-9C55-70F5C0F3A167}'
# An elevated process does not read the user's COM classes: in an elevated job (run-hyperv.sh
# --elevated) the class is registered for the machine, or the elevated helper never loads it.
$ExtCls = if (([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { 'HKLM' } else { 'HKCU' }
$ExtParents = @('HKCU\Software\Classes\*')
$ExtKeys = @('HKCU\Software\Classes\*\shellex\ContextMenuHandlers\PfFaultTest')
function RegHas($key) { & reg.exe query $key 2>$null | Out-Null; return ($LASTEXITCODE -eq 0) }
function ExtRegister() {
  New-Item -ItemType Directory -Force $ExtDir | Out-Null
  Copy-Item "$PfExtra\pf_shellext_fault.dll" $ExtDir -Force
  $script:ExtHad = @{}
  foreach ($k in $ExtParents) { $script:ExtHad[$k] = (RegHas $k) }
  & reg.exe add "$ExtCls\Software\Classes\CLSID\$ExtClsid" /ve /d 'PecoFence fault test' /f | Out-Null
  & reg.exe add "$ExtCls\Software\Classes\CLSID\$ExtClsid\InprocServer32" /ve /d "$ExtDir\pf_shellext_fault.dll" /f | Out-Null
  & reg.exe add "$ExtCls\Software\Classes\CLSID\$ExtClsid\InprocServer32" /v ThreadingModel /d Apartment /f | Out-Null
  foreach ($k in $ExtKeys) { & reg.exe add $k /ve /d $ExtClsid /f | Out-Null }
}
function ExtUnregister() {
  foreach ($k in $ExtKeys) { & reg.exe delete $k /f 2>$null | Out-Null }
  & reg.exe delete "$ExtCls\Software\Classes\CLSID\$ExtClsid" /f 2>$null | Out-Null
  foreach ($k in $ExtParents) { if ($script:ExtHad -and -not $script:ExtHad[$k]) { & reg.exe delete $k /f 2>$null | Out-Null } }
  return @(@($ExtKeys) + @("$ExtCls\Software\Classes\CLSID\$ExtClsid") | Where-Object { RegHas $_ }).Count
}
function ExtSet($text = '') { if ($text) { Set-Content "$ExtDir\fault.txt" $text -Encoding ASCII } else { Remove-Item "$ExtDir\fault.txt" -ErrorAction SilentlyContinue } }
function ExtCalls($regex) { if (Test-Path "$ExtDir\calls.log") { return @(Get-Content "$ExtDir\calls.log" | Where-Object { $_ -match $regex }).Count }; return 0 }

# The app log from a mark on: the lines written since NwMark.
function NwMark() { $p = PfLogPath; if (Test-Path $p) { return (Get-Item $p).Length }; return 0 }
function NwSince($mark) {
  $p = PfLogPath
  if (-not (Test-Path $p)) { return @() }
  $fs = [IO.File]::Open($p, 'Open', 'Read', 'ReadWrite'); $fs.Position = [Math]::Min($mark, $fs.Length)
  $sr = New-Object IO.StreamReader($fs, [Text.Encoding]::UTF8); $buf = $sr.ReadToEnd(); $sr.Close()
  return @($buf -split "`r?`n" | Where-Object { $_ -and $_ -notmatch 'pecofence::test' })
}
# What the program wrote about the menus since the mark: the build's times, the longest stretch
# without a message (the hang watch), the command's time, why no menu came.
function NwFacts($mark) {
  $l = @(NwSince $mark)
  $o = [ordered]@{ built = ''; onScreen = ''; gap = 0; gaps = 0; slow = ''; closed = ''; without = ''; ended = ''; retired = 0; started = 0 }
  foreach ($x in $l) {
    if ($x -match ': item menu built.* ms=([\d.]+) paths_ms=([\d.]+) bind_ms=([\d.]+) query_ms=([\d.]+)') {
      $o.built += "ms=$($Matches[1]) bind=$($Matches[3]) query=$($Matches[4])"
      if ($x -match ' reason=(\S+)') { $o.built += " reason=$($Matches[1])" }
      $o.built += '; '
    }
    if ($x -match ': item menu on screen ms=([\d.]+) build_ms=([\d.]+) show_ms=([\d.]+)') { $o.onScreen += "ms=$($Matches[1]) build=$($Matches[2]) show=$($Matches[3]); " }
    if ($x -match 'UI thread responding again ms=(\d+)') { $o.gaps++; $o.gap = [Math]::Max($o.gap, [int]$Matches[1]) }
    if ($x -match 'slow command ms=([\d.]+) command="?ItemMenu') { $o.slow += "$($Matches[1]) " }
    if ($x -match ': popup menu closed cmd=(\d+) open_ms=(\d+)') { $o.closed += "cmd=$($Matches[1]) open=$($Matches[2]); " }
    if ($x -match ': item menu: without the Windows part reason=(\w+)') { $o.without += "$($Matches[1]) " }
    if ($x -match ': (item menu not shown.*|search actions: no menu.*)') { $o.ended += $Matches[1] + '; ' }
    if ($x -match ': shell helper retired') { $o.retired++ }
    if ($x -match ': shell helper: starting one') { $o.started++ }
  }
  return $o
}
function NwFactText($o) { return "built: $($o.built)| on screen: $($o.onScreen)| longest stretch without a message: $($o.gap) ms ($($o.gaps) records)| command: $($o.slow)| closed: $($o.closed)| without: $($o.without)| not shown: $($o.ended)| helpers retired $($o.retired), started $($o.started)" }

# Fresh PecoFence with the fence "Nw": six files, three in the first row.
$NwRect = @(300, 160, 300, 150)
function NwStart([string]$Arm = '') {
  if (PfAlive) { PfQuit }
  Get-Process pecofence, pecofence-watchdog, pecofence-shell -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  Start-Sleep -Milliseconds 500
  Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  Get-ChildItem -LiteralPath $PfDesk -Force -ErrorAction SilentlyContinue | Where-Object { $_.Name -like 'nw *' } | Remove-Item -Recurse -Force -ErrorAction SilentlyContinue
  Remove-Item "$ExtDir\calls.log" -ErrorAction SilentlyContinue
  ExtSet $Arm
  $script:NwNames = @('nw a.txt', 'nw b.txt', 'nw c.txt', 'nw d.txt', 'nw e.txt', 'nw f.txt')
  foreach ($f in $script:NwNames) { DeskFile $f | Out-Null }
  PfStart -Script (DumpScript 400 12 4000)
  Pf settings set featureTips false | Out-Null
  ClearFences | Out-Null
  Pf fence create --title 'Nw' --rect ($NwRect -join ',') | Out-Null
  Pf fence create --title 'Nw2' --rect '300,420,300,150' | Out-Null
  Pf item move @($script:NwNames | ForEach-Object { Join-Path $PfDesk $_ }) --to 'Nw' | Out-Null
  Pf fence set 'Nw' sort name | Out-Null
  # The menu built unseen after the start (the extension is called for it).
  for ($i = 0; $i -lt 30 -and (ExtCalls 'QueryContextMenu|hanging now') -eq 0; $i++) { Start-Sleep -Milliseconds 200 }
  Start-Sleep -Milliseconds 1000
  $script:NwPid = (Get-Process pecofence -ErrorAction SilentlyContinue | Select-Object -First 1).Id
  $script:NwA = ItemPt 'Nw' 'nw a'; $script:NwB = ItemPt 'Nw' 'nw b'; $script:NwC = ItemPt 'Nw' 'nw c'
  Log "start: pecofence $($script:NwPid); a=$($script:NwA -join ',') b=$($script:NwB -join ',') c=$($script:NwC -join ','); prewarm calls $(ExtCalls 'QueryContextMenu')"
}
# The fence's line of the newest dump: how many icons are selected and which has the focus.
function NwSel() {
  $w = DumpOf 'Nw' 4
  if ($w -and $w.raw -match ' selected=(\d+) focused=(Some\("[^"]*"\)|\S+)') { return "selected=$($Matches[1]) focused=$($Matches[2])" }
  return 'no dump'
}
# Watches the screen from now until $until ms on $sw: every popup menu that shows, with when it
# came and went, where, and its rows.
function NwWatch($sw, $until) {
  $seen = @(); $cur = $null
  while ($sw.ElapsedMilliseconds -lt $until) {
    $m = @([W]::Tops('#32768')) | Select-Object -First 1
    $now = [int]$sw.ElapsedMilliseconds
    if ($m -and -not $cur) {
      $r = Rect $m
      $cur = [pscustomobject]@{ at = $now; gone = -1; x = $r.L; y = $r.T; b = $r.B; h = $m; texts = ''; lit = '' }
      $seen += $cur
    } elseif ($m -and $cur -and -not $cur.texts -and $now - $cur.at -ge 250) {
      $cur.texts = MenuTexts $m
      # The row a key has lit (MFS_HILITE).
      $cur.lit = (@(MenuRows $m) | Where-Object { $_.text -and ($_.state -band 0x80) } | ForEach-Object { $_.text }) -join ' / '
    } elseif (-not $m -and $cur) { $cur.gone = $now; $cur = $null }
    Start-Sleep -Milliseconds 25
  }
  if ($cur -and -not $cur.texts) { $cur.texts = MenuTexts $cur.h }
  return $seen
}
function NwMenus($seen) {
  if (@($seen).Count -eq 0) { return 'no menu' }
  return ((@($seen) | ForEach-Object { $t = "$($_.texts)"; if ($t.Length -gt 70) { $t = $t.Substring(0, 70) + '...' }; "menu at $($_.at) ms $(if ($_.gone -ge 0) { "gone at $($_.gone) ms" } else { 'still open' }) at $($_.x),$($_.y)$(if ($_.lit) { ", lit row: $($_.lit)" }) [$t]" }) -join ' ; ')
}
function NwEnd() {
  CloseMenus
  for ($i = 0; $i -lt 3 -and [G]::IsWindowVisible([G]::FindWindowW('PecoFence.PeekDimmer', [NullString]::Value)); $i++) { [G]::Press(0x1B); Start-Sleep -Milliseconds 400 }
  $r = [G]::FindWindowW('PecoFence.Rename', [NullString]::Value)
  if ($r -ne [IntPtr]::Zero -and [G]::IsWindowVisible($r)) { [G]::Press(0x1B); Start-Sleep -Milliseconds 300 }
}

# One right-click on $pt and its numbers.
function NwOne($label, $pt, $wait = 9) {
  CloseMenus
  $mark = NwMark
  $sw = [Diagnostics.Stopwatch]::StartNew()
  [G]::RClick($pt[0], $pt[1])
  $m = MenuWin $wait
  $ms = [int]$sw.ElapsedMilliseconds
  Start-Sleep -Milliseconds 500
  $texts = if ($m -ne [IntPtr]::Zero) { MenuTexts $m } else { 'no menu' }
  CloseMenus
  Start-Sleep -Milliseconds 600
  $f = NwFacts $mark
  $short = if ("$texts".Length -gt 90) { "$texts".Substring(0, 90) + '...' } else { "$texts" }
  Log "NUM $label | menu seen after $ms ms (100 ms looks) | $(NwFactText $f) | $short"
  return [pscustomobject]@{ ms = $ms; facts = $f; texts = "$texts"; short = $short }
}

Case 'setup'
CloseWindows
$dll = Test-Path "$PfExtra\pf_shellext_fault.dll"
if ($Part -match '[NIR]') { Check 'the test extension and the helper are on the box' ($dll -and (Test-Path "$PfBin\pecofence-shell.exe")) 'run.sh --extra target/wintest-shellext' }
if ($dll) { ExtRegister }
$boot = (Get-CimInstance Win32_OperatingSystem).LastBootUpTime
Log "the box started $([int]((Get-Date) - $boot).TotalSeconds) s ago; hang watch at $GuardMs ms; the extension's class is registered under $ExtCls; Windows $([Environment]::OSVersion.Version)"

if ($dll -and $Part -match 'N') {
  Case 'N numbers'
  NwStart
  $first = NwOne 'first menu after the start' $script:NwA
  $rows = @()
  foreach ($k in 1..6) { $rows += NwOne "menu $k of six more" $(if ($k % 2) { $script:NwB } else { $script:NwA }); Start-Sleep -Milliseconds 400 }
  ExtSet 'QueryContextMenu slow 300'
  $slow = @()
  foreach ($k in 1..3) { $slow += NwOne "build of 300 ms, menu $k" $(if ($k % 2) { $script:NwB } else { $script:NwA }); Start-Sleep -Milliseconds 400 }
  ExtSet 'QueryContextMenu hang'
  $hang = NwOne 'the extension hangs' $script:NwA
  ExtSet
  $next = NwOne 'the menu after the hang' $script:NwB
  $gapSlow = ($slow | ForEach-Object { $_.facts.gap } | Measure-Object -Maximum).Maximum
  Check 'N a build of 300 ms: the UI thread takes its messages meanwhile (no stretch of 150 ms without one)' ($gapSlow -lt 150 -and @($slow | Where-Object { $_.texts -match 'PF fault test' }).Count -eq 3) "longest stretch without a message in the three menus: $gapSlow ms; menus after $(($slow | ForEach-Object { $_.ms }) -join ', ') ms"
  Check 'N an extension that hangs: the menu comes after 5 s with its own entries, and the UI thread takes its messages meanwhile' ($hang.facts.gap -lt 150 -and $hang.ms -ge 4500 -and $hang.ms -le 5900 -and $hang.texts -match 'Cut' -and $hang.texts -notmatch 'PF fault test') "longest stretch without a message: $($hang.facts.gap) ms; menu after $($hang.ms) ms: $($hang.short)"
  Check 'N the menu after it has Windows'' entries again' ($next.texts -match 'PF fault test') "after $($next.ms) ms: $($next.short); $(NwFactText $next.facts)"
}

if ($Part -match 'P') {
  Case 'P the first three menus after a start, five starts'
  # For a PC with its own programs' menu extensions; the test extension is not needed. Run it with
  # --var GuardMs=50 on the build before and on this one: the SUM lines are the numbers to compare.
  $all = @()
  foreach ($round in 1..5) {
    NwStart
    foreach ($k in 1..3) {
      $o = NwOne "start $round, menu $k" $(if ($k -eq 2) { $script:NwB } else { $script:NwA })
      $on = if ("$($o.facts.onScreen)" -match 'ms=([\d.]+)') { [int][double]$Matches[1] } else { -1 }
      $all += [pscustomobject]@{ k = $k; on = $on; gap = [int]$o.facts.gap; texts = $o.texts }
      Start-Sleep -Milliseconds 400
    }
  }
  foreach ($k in 1..3) {
    $r = @($all | Where-Object { $_.k -eq $k })
    Log "SUM P menu $k after a start, five starts: on screen after $((@($r | ForEach-Object { $_.on }) | Sort-Object) -join ', ') ms (the program's own time); longest stretch without a message $((@($r | ForEach-Object { $_.gap }) | Sort-Object) -join ', ') ms"
  }
  $none = @($all | Where-Object { $_.texts -eq 'no menu' }).Count
  $gap = ($all | ForEach-Object { $_.gap } | Measure-Object -Maximum).Maximum
  Check 'P all fifteen menus came' ($none -eq 0 -and $all.Count -eq 15) "$none of $($all.Count) did not come"
  Check 'P the UI thread took its messages while each menu was built: no stretch of 150 ms without one (the build before fails here where a build takes that long)' ($gap -lt 150) "longest stretch without a message: $gap ms (hang watch at $GuardMs ms)"
}

# One cell of part I: a right-click on "nw a" (or the Menu key), $do at 1 s, the screen watched
# until $until ms. Returns what was seen.
function NwCell($label, [scriptblock]$do, $until = 6500, $arm = '', [switch]$Key, [scriptblock]$Pre = $null) {
  trap { PfTrap $_; continue }
  NwStart
  if ($Pre) { & $Pre | Out-Null }
  ExtSet $(if ($arm) { $arm } else { "QueryContextMenu slow $Slow" })
  $mark = NwMark
  if ($Key) { [G]::Click($script:NwA[0], $script:NwA[1]); Start-Sleep -Milliseconds 500 }
  $sw = [Diagnostics.Stopwatch]::StartNew()
  if ($Key) { [G]::Press(0x5D) } else { [G]::RClick($script:NwA[0], $script:NwA[1]) }
  # The fence right after the click (the icon selected, the pointer on it): what differs from
  # this picture at 1.7 s is the input's doing.
  $seen = @(NwWatch $sw 450)
  $before = Crop "$label-0-after-the-click" $NwRect[0] $NwRect[1] $NwRect[2] $NwRect[3]
  $seen += @(NwWatch $sw 1000)
  if ($do) { & $do | Out-Null }
  $did = [int]$sw.ElapsedMilliseconds
  $seen += @(NwWatch $sw 1700)
  $mid = Crop "$label-1-at-1700" $NwRect[0] $NwRect[1] $NwRect[2] $NwRect[3]
  $seen += @(NwWatch $sw $until)
  [G]::Shot("$PfShots\$($label)-2-end.png")
  $fg = Fg
  $peek = [G]::IsWindowVisible([G]::FindWindowW('PecoFence.PeekDimmer', [NullString]::Value))
  $rename = [G]::IsWindowVisible([G]::FindWindowW('PecoFence.Rename', [NullString]::Value))
  NwEnd
  Start-Sleep -Milliseconds 700
  $sel = NwSel
  $f = NwFacts $mark
  $files = @($script:NwNames | Where-Object { Test-Path -LiteralPath (Join-Path $PfDesk $_) }).Count
  $in2 = @(TJson item list --fence 'Nw2' | Where-Object { $_ -and $_.name }).Count
  $o = [pscustomobject]@{ seen = $seen; menus = (NwMenus $seen); fg = $fg; peek = $peek; rename = $rename; sel = $sel; facts = $f; files = $files; in2 = $in2
    changed = [Math]::Round([Px]::Diff($before, $mid, 0, $NwRect[2], 28, $NwRect[3]), 4); did = $did }
  Log "OBS $label | input done at $did ms | $($o.menus) | in front at the end: $fg | Peek=$peek rename box=$rename | $sel | files left $files of 6, in Nw2: $in2 | fence picture changed by 1.7 s: $($o.changed) | $(NwFactText $f)"
  return $o
}
# Whether a menu shows at the point of a click. With the button row it is taller than the room below the click and slides up beside the pointer.
function NwAt($m, $p) { return ([Math]::Abs($m.x - $p[0]) -le 4 -and ([Math]::Abs($m.y - $p[1]) -le 4 -or ($m.texts -match '(^|\| )Cut ~ Ctrl' -and $m.y -lt $p[1] -and $m.b -gt $p[1]))) }
# The menu of the first right-click: one that shows at the point of that click.
function NwFirstMenu($o) { return @($o.seen | Where-Object { NwAt $_ $script:NwA }) }

if ($dll -and $Part -match 'I') {
  Case 'I what an input does while the menu is being built'
  $lo = $Slow - 300; $hi = $Slow + 1200
  $o = NwCell 'I0-nothing' $null
  $m = @(NwFirstMenu $o)
  Check 'I0 nothing else: the menu comes when it is built, at the point of the click, with Windows'' entries' (@($o.seen).Count -eq 1 -and $m.Count -eq 1 -and $m[0].at -ge $lo -and $m[0].at -le $hi -and $m[0].texts -match 'PF fault test' -and $o.facts.gap -lt 150) "$($o.menus); longest stretch without a message $($o.facts.gap) ms"

  $o = NwCell 'I1-click' { [G]::Click($script:NwB[0], $script:NwB[1]) }
  Check 'I1 a click on another icon: no menu comes, the icon is selected at once' (@($o.seen).Count -eq 0 -and $o.sel -match 'selected=1 focused=Some\("nw b"\)' -and $o.changed -gt 0) "$($o.menus); $($o.sel); $($o.facts.ended)"

  $o = NwCell 'I2-right-click' { [G]::RClick($script:NwB[0], $script:NwB[1]) } 9500
  $mb = @($o.seen | Where-Object { NwAt $_ $script:NwB })
  Check 'I2 a right-click on another icon: one menu, the one of that icon, with Windows'' entries from a new helper' (@($o.seen).Count -eq 1 -and $mb.Count -eq 1 -and $mb[0].texts -match 'PF fault test' -and $o.sel -match 'focused=Some\("nw b"\)') "$($o.menus); $($o.sel); $($o.facts.ended)"

  $o = NwCell 'I3-esc' { [G]::Press(0x1B) }
  Check 'I3 Esc: no menu comes, the icon stays selected' (@($o.seen).Count -eq 0 -and $o.sel -match 'selected=1 focused=Some\("nw a"\)') "$($o.menus); $($o.sel); $($o.facts.ended)"

  $o = NwCell 'I4-letter' { [G]::Press(0x4D) }
  Check 'I4 the letter M: no menu comes and no name box opens' (@($o.seen).Count -eq 0 -and -not $o.rename) "$($o.menus); rename box=$($o.rename); $($o.sel); $($o.facts.ended)"

  $o = NwCell 'I5-delete' { [G]::Press(0x2E) }
  Check 'I5 Delete: no menu comes, the selected icon is deleted as by Delete without a menu' (@($o.seen).Count -eq 0 -and $o.files -eq 5 -and -not (Test-Path -LiteralPath (Join-Path $PfDesk 'nw a.txt'))) "$($o.menus); files left $($o.files); $($o.facts.ended)"

  $o = NwCell 'I6-drag' { DragTo $script:NwB[0] $script:NwB[1] 450 500 }
  Check 'I6 a drag of another icon: no menu comes, the icon lands in the other fence' (@($o.seen).Count -eq 0 -and $o.in2 -eq 1) "$($o.menus); icons in the other fence: $($o.in2); $($o.facts.ended)"

  $o = NwCell 'I7-hover' { Glide $script:NwA[0] $script:NwA[1] $script:NwC[0] $script:NwC[1] 10 20 }
  $m = @(NwFirstMenu $o)
  Check 'I7 the pointer moves to another icon and rests there: that icon lights up at once, and the menu comes at the point of the click' (@($o.seen).Count -eq 1 -and $m.Count -eq 1 -and $m[0].texts -match 'PF fault test' -and $o.changed -gt 0) "$($o.menus); fence picture changed by 1.7 s: $($o.changed)"

  $o = NwCell 'I8-wheel' { Wheel $script:NwB[0] $script:NwB[1] -2 }
  Check 'I8 the wheel: no menu comes, the fence scrolls' (@($o.seen).Count -eq 0 -and $o.changed -gt 0.01) "$($o.menus); fence picture changed by 1.7 s: $($o.changed); $($o.facts.ended)"

  $o = NwCell 'I9-other-program' { [G]::Click(1150, 380) } -Pre {
    Start-Process notepad
    $np = WaitWin 'Notepad' 10
    [L]::MoveWindow($np, 1000, 200, 500, 400, $true)
    Start-Sleep -Milliseconds 800
  }
  Check 'I9 a click in another program''s window: no menu comes, that window stays in front' (@($o.seen).Count -eq 0 -and $o.fg -match 'Notepad') "$($o.menus); in front: $($o.fg); $($o.facts.ended)"

  $o = NwCell 'I10-hotkey' { PeekKey }
  Check 'I10 the Peek hotkey: no menu comes, Peek opens at once' (@($o.seen).Count -eq 0 -and $o.peek) "$($o.menus); Peek=$($o.peek); $($o.facts.ended)"

  # A key that follows the Menu key is meant for the menu: it waits for it.
  $o = NwCell 'I11-menu-key-down' { [G]::Press(0x28) } -Key
  Check 'I11 the Menu key, then Down: the menu comes when it is built, and Down has lit its first row; the icon stays the selected one' (@($o.seen).Count -eq 1 -and $o.seen[0].at -ge $lo -and $o.seen[0].at -le $hi -and $o.seen[0].texts -match 'PF fault test' -and $o.seen[0].lit -match '^Open' -and $o.sel -match 'focused=Some\("nw a"\)' -and $o.facts.gap -lt 150) "$($o.menus); $($o.sel); longest stretch without a message $($o.facts.gap) ms"

  $o = NwCell 'I12-menu-key' $null -Key
  Check 'I12 the Menu key alone: the menu comes when it is built, with Windows'' entries' (@($o.seen).Count -eq 1 -and $o.seen[0].at -ge $lo -and $o.seen[0].at -le $hi -and $o.seen[0].texts -match 'PF fault test') "$($o.menus)"

  $o = NwCell 'I14-menu-key-click' { [G]::Click($script:NwB[0], $script:NwB[1]) } -Key
  Check 'I14 the Menu key, then a click on another icon: no menu comes, the icon is selected at once' (@($o.seen).Count -eq 0 -and $o.sel -match 'selected=1 focused=Some\("nw b"\)') "$($o.menus); $($o.sel); $($o.facts.ended)"

  $o = NwCell 'I15-menu-key-esc' { [G]::Press(0x1B) } -Key
  Check 'I15 the Menu key, then Esc: no menu stays (Esc waits for the menu and closes it as it opens)' (@($o.seen | Where-Object { $_.gone -lt 0 -or $_.gone - $_.at -gt 300 }).Count -eq 0 -and $o.sel -match 'focused=Some\("nw a"\)') "$($o.menus); $($o.sel); $($o.facts.closed)"

  $o = NwCell 'I13-hang-click' { [G]::Click($script:NwB[0], $script:NwB[1]) } 7000 'QueryContextMenu hang'
  Check 'I13 an extension that hangs, a click on another icon after 1 s: no menu comes, the icon is selected at once' (@($o.seen).Count -eq 0 -and $o.sel -match 'selected=1 focused=Some\("nw b"\)' -and $o.facts.gap -lt 150) "$($o.menus); $($o.sel); longest stretch without a message $($o.facts.gap) ms; $($o.facts.ended)"
  ExtSet
  $n = NwOne 'the menu after the cancelled one of a hung helper' $script:NwC 12
  Check 'I13 the next right-click gets its menu with Windows'' entries from a new helper, without waiting for the one that hangs' ($n.texts -match 'PF fault test' -and $n.ms -lt 2000 -and $n.facts.started -eq 1) "after $($n.ms) ms: $($n.short); $(NwFactText $n.facts)"
}

if ($dll -and $Part -match 'R') {
  Case 'R recordings'
  . C:\pf\kit\rec.ps1
  if (-not $RecTag) { $RecTag = 'x' }
  $rx = 240; $ry = 110; $rw = 800; $rh = 620
  NwStart
  Start-Sleep -Seconds 2
  RecStart "normal-$RecTag" -X $rx -Y $ry -W $rw -H $rh -Fps 30
  Start-Sleep -Milliseconds 700
  RecMark 'right-click'
  [G]::RClick($script:NwA[0], $script:NwA[1])
  Start-Sleep -Milliseconds 400
  RecMark 'the menu is open'
  Start-Sleep -Milliseconds 1600
  RecMark 'end'
  Start-Sleep -Milliseconds 300
  RecStop
  $f = NwFacts 0
  Log "REC normal: $(NwFactText $f)"
  NwEnd

  NwStart
  ExtSet 'QueryContextMenu slow 300'
  RecStart "slow300-$RecTag" -X $rx -Y $ry -W $rw -H $rh -Fps 30
  Start-Sleep -Milliseconds 700
  RecMark 'right-click'
  $mark = NwMark
  [G]::RClick($script:NwA[0], $script:NwA[1])
  # To the third icon at once: it lights up while the menu is still being built.
  Glide $script:NwA[0] $script:NwA[1] $script:NwC[0] $script:NwC[1] 4 12
  RecMark 'the pointer is on another icon'
  Start-Sleep -Milliseconds 500
  RecMark 'the menu is open'
  Start-Sleep -Milliseconds 1500
  RecMark 'end'
  Start-Sleep -Milliseconds 300
  RecStop
  Log "REC slow300: $(NwFactText (NwFacts $mark))"
  NwEnd

  NwStart
  ExtSet 'QueryContextMenu hang'
  RecStart "hang-$RecTag" -X $rx -Y $ry -W $rw -H $rh -Fps 30
  Start-Sleep -Milliseconds 700
  RecMark 'right-click'
  $mark = NwMark
  [G]::RClick($script:NwA[0], $script:NwA[1])
  Start-Sleep -Milliseconds 500
  RecMark 'move over the other icons'
  Glide $script:NwA[0] $script:NwA[1] $script:NwB[0] $script:NwB[1] 10 30
  Start-Sleep -Milliseconds 500
  Glide $script:NwB[0] $script:NwB[1] $script:NwC[0] $script:NwC[1] 10 30
  Start-Sleep -Milliseconds 600
  RecMark 'click another icon'
  [G]::Click($script:NwC[0], $script:NwC[1])
  Start-Sleep -Milliseconds 4500
  RecMark 'end'
  Start-Sleep -Milliseconds 1500
  RecStop
  Log "REC hang: $(NwFactText (NwFacts $mark))"
  NwEnd

  # A drag begun while the menu is being built (3 s), let go where the menu's "Edit" row is
  # once the menu is open: over the other fence.
  NwStart
  ExtSet 'QueryContextMenu slow 3000'
  RecStart "drag-$RecTag" -X $rx -Y $ry -W $rw -H $rh -Fps 30
  Start-Sleep -Milliseconds 700
  RecMark 'right-click'
  $mark = NwMark
  $sw = [Diagnostics.Stopwatch]::StartNew()
  [G]::RClick($script:NwA[0], $script:NwA[1])
  Start-Sleep -Milliseconds 600
  RecMark 'drag another icon'
  [G]::MoveTo($script:NwB[0], $script:NwB[1]); Nap 150
  MDown; Nap 200
  Glide $script:NwB[0] $script:NwB[1] 450 443 20 60
  while ($sw.ElapsedMilliseconds -lt 3500) { Nap 20 }
  RecMark 'let go'
  MUp
  Start-Sleep -Milliseconds 3000
  RecMark 'end'
  Start-Sleep -Milliseconds 1200
  RecStop
  $np = @(Get-Process notepad -ErrorAction SilentlyContinue).Count
  $in2 = @(TJson item list --fence 'Nw2' | Where-Object { $_ -and $_.name }).Count
  Log "REC drag: Notepad processes $np; icons in Nw2: $in2; in front: $(Fg); $(NwFactText (NwFacts $mark)); verbs: $((@(NwSince $mark) | Where-Object { $_ -match 'shell verb invoked' } | ForEach-Object { if ($_ -match '(cmd=\d+ verb=\S*)') { $Matches[1] } }) -join ', ')"
  NwEnd
  Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue

  # A submenu of Windows' part whose extension takes 1.5 s to fill it as it opens.
  NwStart
  Set-Content "$ExtDir\popup.txt" '3' -Encoding ASCII
  ExtSet 'HandleMenuMsg slow 1500'
  RecStart "submenu-$RecTag" -X $rx -Y $ry -W $rw -H $rh -Fps 30
  Start-Sleep -Milliseconds 700
  RecMark 'right-click'
  $mark = NwMark
  [G]::RClick($script:NwA[0], $script:NwA[1])
  $m = MenuWin 6
  Start-Sleep -Milliseconds 700
  $p = MenuPoint $m '^PF popup test'
  RecMark 'open the submenu'
  if ($p) { [G]::Click($p[0], $p[1]) }
  Start-Sleep -Milliseconds 500
  # The pointer goes to where the submenu opens, beside the row, and rests there.
  if ($p) { Glide $p[0] $p[1] ($p[0] + 200) $p[1] 10 30 }
  Start-Sleep -Milliseconds 2000
  RecMark 'end'
  Start-Sleep -Milliseconds 1200
  RecStop
  Log "REC submenu: $((@(NwSince $mark) | Where-Object { $_ -match 'a submenu of Windows|rows came after the wait|rows of Windows'' part changed' } | ForEach-Object { $_ -replace '^\S+\s+\S+\s+\S+\s+', '' }) -join ' ; ')"
  NwEnd

  # The same submenu with an extension that never returns from filling it, and a click on the
  # grey row that stands for its rows.
  NwStart
  Set-Content "$ExtDir\popup.txt" '3' -Encoding ASCII
  ExtSet 'HandleMenuMsg hang'
  RecStart "submenuhang-$RecTag" -X $rx -Y $ry -W $rw -H $rh -Fps 30
  Start-Sleep -Milliseconds 700
  RecMark 'right-click'
  $mark = NwMark
  [G]::RClick($script:NwA[0], $script:NwA[1])
  $m = MenuWin 6
  Start-Sleep -Milliseconds 700
  $p = MenuPoint $m '^PF popup test'
  RecMark 'open the submenu'
  $sw = [Diagnostics.Stopwatch]::StartNew()
  if ($p) { [G]::Click($p[0], $p[1]) }
  $subAt = -1
  while ($sw.ElapsedMilliseconds -lt 2800) { if ($subAt -lt 0 -and @([W]::Tops('#32768')).Count -ge 2) { $subAt = [int]$sw.ElapsedMilliseconds }; Start-Sleep -Milliseconds 20 }
  RecMark 'click the grey row'
  $s2 = @([W]::Tops('#32768') | Where-Object { $_ -ne $m }) | Select-Object -First 1
  $grey = if ($s2) { MenuTexts $s2 } else { 'no submenu' }
  if ($p) { Glide $p[0] $p[1] ($p[0] + 200) $p[1] 8 25; [G]::Click($p[0] + 200, $p[1]) }
  Start-Sleep -Milliseconds 1500
  $menus = @([W]::Tops('#32768')).Count
  RecMark 'end'
  Start-Sleep -Milliseconds 1000
  RecStop
  Log "REC submenuhang: the submenu's window after $subAt ms with: $grey; popup menus on screen 1.5 s after the click on the grey row: $menus; $((@(NwSince $mark) | Where-Object { $_ -match 'a submenu of Windows|rows came after the wait|popup menu closed' } | ForEach-Object { $_ -replace '^\S+\s+\S+\s+\S+\s+', '' }) -join ' ; ')"
  NwEnd
  Remove-Item "$ExtDir\popup.txt" -ErrorAction SilentlyContinue
  ExtSet
}

if ($dll -and $Part -match 'S') {
  Case 'S a fence on a second monitor with another scale'
  # By hand, on a console session with two monitors (hyperv/vdd-two-monitors.ps1): the fence stands
  # on the monitor that is not the primary one, clicks go out by [Mon2]::Click.
  . C:\pf\kit\mon2.ps1
  Add-Type 'using System; using System.Runtime.InteropServices; public static class NwDpi { [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h); }'
  NwStart
  $mons = @(PfJson monitor list)
  $m1 = @($mons | Where-Object { $_.primary }) | Select-Object -First 1
  $m2 = @($mons | Where-Object { -not $_.primary }) | Select-Object -First 1
  $two = [bool]($m1 -and $m2 -and $m1.dpi -ne $m2.dpi)
  Check 'S the session has a second monitor with another scale' $two "monitors: $(($mons | ForEach-Object { "$($_.rect.w)x$($_.rect.h) at $($_.rect.x),$($_.rect.y) dpi $($_.dpi)" }) -join ' | ')"
  if ($two) {
    $s1 = $m1.dpi / 96.0; $s2 = $m2.dpi / 96.0
    # High on the monitor, so that the menu fits under the click (Windows moves a menu up that does not).
    Pf fence move 'Nw' --x ($m2.workArea.x + 300) --y ($m2.workArea.y + 40) | Out-Null
    Pf fence resize 'Nw' --w ([int]($NwRect[2] * $s2)) --h ([int]($NwRect[3] * $s2)) | Out-Null
    Pf fence move 'Nw2' --x ($m1.workArea.x + 300) --y ($m1.workArea.y + 700) | Out-Null
    Pf fence resize 'Nw2' --w ([int]($NwRect[2] * $s1)) --h ([int]($NwRect[3] * $s1)) | Out-Null
    Pf item move (Join-Path $PfDesk 'nw f.txt') --to 'Nw2' | Out-Null
    Start-Sleep -Seconds 2
    # ItemPt counts at 100 %: icon $i of a fence's first row at the scale of its monitor.
    function SPt($fence, $i, $s) { $g = FenceGet $fence; $wr = $g.windowRect; $pitch = $wr.w / [int]$g.fit.columns; return @([int]($wr.x + $i * $pitch + $pitch / 2), [int]($wr.y + 76 * $s)) }
    $a = SPt 'Nw' 0 $s2; $b = SPt 'Nw' 1 $s2; $f1 = SPt 'Nw2' 0 $s1
    Log "S: the fence's window $((FenceGet 'Nw').windowRect | ConvertTo-Json -Compress); a=$($a -join ',') b=$($b -join ',') on the second monitor; f=$($f1 -join ',') on the first"
    # One right-click on "nw a" with a build of $Slow ms, $do at 1 s, the menus watched until $until.
    function SCell($label, [scriptblock]$do, $until = 6500) {
      NwEnd
      ExtSet "QueryContextMenu slow $Slow"
      $mark = NwMark
      $sw = [Diagnostics.Stopwatch]::StartNew()
      [Mon2]::Click($a[0], $a[1], $true)
      $seen = @(NwWatch $sw 1000)
      if ($do) { & $do | Out-Null }
      $seen += @(NwWatch $sw $until)
      $dpi = @($seen | Where-Object { $_.gone -lt 0 } | ForEach-Object { [NwDpi]::GetDpiForWindow($_.h) }) -join ','
      ShotAll "$label-end"
      NwEnd
      Start-Sleep -Milliseconds 700
      $o = [pscustomobject]@{ seen = $seen; menus = (NwMenus $seen); dpi = $dpi; sel = (NwSel); facts = (NwFacts $mark) }
      Log "OBS $label | $($o.menus) | menu window dpi: $dpi | $($o.sel) | $(NwFactText $o.facts)"
      return $o
    }
    $near = { param($m, $p) [Math]::Abs($m.x - $p[0]) -le 4 -and [Math]::Abs($m.y - $p[1]) -le 4 }
    $o = SCell 'S0-nothing' $null
    Check 'S0 the menu comes when it is built, at the point of the click on the second monitor, at that monitor''s scale, with Windows'' entries' (@($o.seen).Count -eq 1 -and (& $near $o.seen[0] $a) -and $o.seen[0].texts -match 'PF fault test' -and $o.dpi -eq "$($m2.dpi)" -and $o.facts.gap -lt 150) "$($o.menus); menu window dpi $($o.dpi), the monitor's $($m2.dpi); longest stretch without a message $($o.facts.gap) ms"
    $o = SCell 'S1-click' { [Mon2]::Click($b[0], $b[1], $false) }
    Check 'S1 a click on another icon of that fence: no menu comes, the icon is selected at once' (@($o.seen).Count -eq 0 -and $o.sel -match 'selected=1 focused=Some\("nw b"\)') "$($o.menus); $($o.sel); $($o.facts.ended)"
    $o = SCell 'S2-right-click-on-the-first-monitor' { [Mon2]::Click($f1[0], $f1[1], $true) } 9500
    Check 'S2 a right-click on an icon on the first monitor: one menu, at that point, at the first monitor''s scale' (@($o.seen).Count -eq 1 -and (& $near $o.seen[0] $f1) -and $o.seen[0].texts -match 'PF fault test' -and $o.dpi -eq "$($m1.dpi)") "$($o.menus); menu window dpi $($o.dpi), the first monitor's $($m1.dpi); $($o.facts.ended)"
    ExtSet
  }
}

if ($dll -and $Part -match 'T') {
  Case 'T touch and pen'
  # By hand: a finger and a pen sent as pointer input (InjectTouchInput, a synthetic pen device).
  # A press held for 1.3 s and let go is the right-click of both.
  Add-Type @'
using System; using System.Runtime.InteropServices; using System.Threading;
public static class NwPtr {
  [StructLayout(LayoutKind.Sequential)] public struct POINT { public int x, y; }
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int l, t, r, b; }
  [StructLayout(LayoutKind.Sequential)] public struct POINTER_INFO { public uint pointerType, pointerId, frameId, pointerFlags; public IntPtr sourceDevice, hwndTarget; public POINT ptPixelLocation, ptHimetricLocation, ptPixelLocationRaw, ptHimetricLocationRaw; public uint dwTime, historyCount; public int InputData; public uint dwKeyStates; public ulong PerformanceCount; public int ButtonChangeType; }
  [StructLayout(LayoutKind.Sequential)] public struct POINTER_TOUCH_INFO { public POINTER_INFO pointerInfo; public uint touchFlags, touchMask; public RECT rcContact, rcContactRaw; public uint orientation, pressure; }
  [StructLayout(LayoutKind.Sequential)] public struct POINTER_PEN_INFO { public POINTER_INFO pointerInfo; public uint penFlags, penMask, pressure, rotation; public int tiltX, tiltY; }
  [StructLayout(LayoutKind.Explicit)] public struct POINTER_TYPE_INFO { [FieldOffset(0)] public uint type; [FieldOffset(8)] public POINTER_TOUCH_INFO touchInfo; [FieldOffset(8)] public POINTER_PEN_INFO penInfo; }
  [DllImport("user32.dll", SetLastError = true)] static extern bool InitializeTouchInjection(uint maxCount, uint mode);
  [DllImport("user32.dll", SetLastError = true)] static extern bool InjectTouchInput(uint count, [In] POINTER_TOUCH_INFO[] contacts);
  [DllImport("user32.dll", SetLastError = true)] static extern IntPtr CreateSyntheticPointerDevice(uint type, uint maxCount, uint mode);
  [DllImport("user32.dll", SetLastError = true)] static extern bool InjectSyntheticPointerInput(IntPtr device, [In] POINTER_TYPE_INFO[] info, uint count);
  static bool touchReady; static IntPtr pen;
  const uint INRANGE = 0x2, INCONTACT = 0x4, DOWN = 0x10000, UPDATE = 0x20000, UP = 0x40000;
  static string Touch(int x, int y, uint flags) {
    if (!touchReady) { if (!InitializeTouchInjection(1, 1)) return "InitializeTouchInjection failed: " + Marshal.GetLastWin32Error(); touchReady = true; }
    var c = new POINTER_TOUCH_INFO[1];
    c[0].pointerInfo.pointerType = 2; c[0].pointerInfo.pointerId = 0; c[0].pointerInfo.pointerFlags = flags;
    c[0].pointerInfo.ptPixelLocation.x = x; c[0].pointerInfo.ptPixelLocation.y = y;
    c[0].touchMask = 7; c[0].orientation = 90; c[0].pressure = 32000;
    c[0].rcContact.l = x - 2; c[0].rcContact.r = x + 2; c[0].rcContact.t = y - 2; c[0].rcContact.b = y + 2;
    return InjectTouchInput(1, c) ? "" : "InjectTouchInput failed: " + Marshal.GetLastWin32Error();
  }
  static string Pen(int x, int y, uint flags) {
    if (pen == IntPtr.Zero) { pen = CreateSyntheticPointerDevice(3, 1, 1); if (pen == IntPtr.Zero) return "CreateSyntheticPointerDevice failed: " + Marshal.GetLastWin32Error(); }
    var c = new POINTER_TYPE_INFO[1];
    c[0].type = 3;
    c[0].penInfo.pointerInfo.pointerType = 3; c[0].penInfo.pointerInfo.pointerFlags = flags;
    c[0].penInfo.pointerInfo.ptPixelLocation.x = x; c[0].penInfo.pointerInfo.ptPixelLocation.y = y;
    c[0].penInfo.penMask = 1; c[0].penInfo.pressure = (flags & INCONTACT) != 0 ? 512u : 0u;
    return InjectSyntheticPointerInput(pen, c, 1) ? "" : "InjectSyntheticPointerInput failed: " + Marshal.GetLastWin32Error();
  }
  // A press at x, y held for ms and let go, by a finger (pen = false) or a pen; "" or the first error.
  public static string Press(bool pen, int x, int y, int ms) {
    Func<uint, string> send = f => pen ? Pen(x, y, f) : Touch(x, y, f);
    if (pen) { string h = send(INRANGE | UPDATE); if (h != "") return h; Thread.Sleep(60); }
    string e = send(DOWN | INRANGE | INCONTACT); if (e != "") return e;
    for (int t = 0; t < ms; t += 50) { Thread.Sleep(50); e = send(UPDATE | INRANGE | INCONTACT); if (e != "") return e; }
    e = send(pen ? (UP | INRANGE) : UP); if (e != "") return e;
    if (pen) { Thread.Sleep(40); send(UPDATE); }
    return "";
  }
}
'@
  NwStart
  foreach ($dev in @('touch', 'pen')) {
    $pen = ($dev -eq 'pen')
    # The device's right-click without a slow build first: does a held press bring the menu at all?
    NwEnd; ExtSet
    $mark = NwMark; $sw = [Diagnostics.Stopwatch]::StartNew()
    $err = [NwPtr]::Press($pen, $script:NwA[0], $script:NwA[1], 1300)
    $seen = @(NwWatch $sw 4000)
    [G]::Shot("$PfShots\T-$dev-0.png")
    NwEnd; Start-Sleep -Milliseconds 500
    Log "OBS T $dev held press, plain build | error '$err' | $(NwMenus $seen) | $(NwSel) | $(NwFactText (NwFacts $mark))"
    $works = (-not $err -and @($seen | Where-Object { $_.texts -match 'PF fault test' }).Count -eq 1)
    if (-not $works) { Log "T: a held press of the $dev brings no icon menu on this box (error '$err'): its checks are left out"; continue }
    # The same with a build of $Slow ms.
    ExtSet "QueryContextMenu slow $Slow"
    $mark = NwMark; $sw = [Diagnostics.Stopwatch]::StartNew()
    [void][NwPtr]::Press($pen, $script:NwA[0], $script:NwA[1], 1300)
    $up = [int]$sw.ElapsedMilliseconds
    $seen = @(NwWatch $sw ($up + $Slow + 2500))
    NwEnd; Start-Sleep -Milliseconds 500
    $f = NwFacts $mark
    $m = @($seen | Where-Object { $_.texts -match 'PF fault test' })
    Log "OBS T $dev held press, slow build | let go at $up ms | $(NwMenus $seen) | $(NwSel) | $(NwFactText $f)"
    Check "T a held press of the $dev on an icon: the menu comes when it is built, with Windows' entries" (@($seen).Count -eq 1 -and $m.Count -eq 1 -and $m[0].at -ge ($up + $Slow - 400) -and $f.gap -lt 150) "let go at $up ms; $(NwMenus $seen); not shown: $($f.ended); longest stretch without a message $($f.gap) ms"
    # And a tap on another icon 1 s into the build.
    $mark = NwMark; $sw = [Diagnostics.Stopwatch]::StartNew()
    [void][NwPtr]::Press($pen, $script:NwA[0], $script:NwA[1], 1300)
    $up = [int]$sw.ElapsedMilliseconds
    $seen = @(NwWatch $sw ($up + 1000))
    [void][NwPtr]::Press($pen, $script:NwB[0], $script:NwB[1], 60)
    $seen += @(NwWatch $sw ($up + $Slow + 2500))
    NwEnd; Start-Sleep -Milliseconds 700
    $f = NwFacts $mark; $sel = NwSel
    Log "OBS T $dev held press, then a tap on another icon | $(NwMenus $seen) | $sel | $(NwFactText $f)"
    Check "T a tap of the $dev on another icon while the menu is being built: no menu comes, the icon is selected" (@($seen).Count -eq 0 -and $sel -match 'focused=Some\("nw b"\)') "$(NwMenus $seen); $sel; not shown: $($f.ended)"
  }
  ExtSet
}

if ($dll -and $Part -match 'E') {
  Case 'E an input method is composing when the right-click comes'
  # By hand: a word is being composed (Microsoft Pinyin: bao; the Japanese input method: a kana
  # run, kana; the Korean one: a Hangul syllable, ga) in Peek's search box, in an icon's name box
  # and behind a search of Peek, and an icon or a result row is right-clicked before the word is
  # put in. The menu comes and stays, and nothing of the word is put anywhere. --var Ime=pinyin
  # (or japanese, korean) runs one of them.
  Add-Type @'
using System; using System.Runtime.InteropServices;
public static class NwKl {
  [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] static extern IntPtr GetKeyboardLayout(uint tid);
  public static string Layout() { uint pid; uint tid = GetWindowThreadProcessId(GetForegroundWindow(), out pid); return ((long)GetKeyboardLayout(tid) & 0xFFFF).ToString("x4"); }
}
'@
  # keys: virtual key and scan code of each letter; put: the key that puts the word in; done: what
  # the box then holds; mode: the key that switches the input method to its own letters; inline: the
  # syllable being composed is text of the box already (Hangul), so it is no word to drop: it stays
  # in the search box and changes the search, and a name box that closes takes it as a typed letter.
  $imes = @(
    @{ id = 'pinyin'; name = 'Microsoft Pinyin'; tag = 'zh-Hans-CN'; like = 'zh-Hans*'; layout = '0804'; keys = @(@(0x42, 0x30), @(0x41, 0x1E), @(0x4F, 0x18)); put = 0x20; done = '[一-鿿]'; mode = 0x10 },
    @{ id = 'japanese'; name = 'the Japanese input method'; tag = 'ja'; like = 'ja*'; layout = '0411'; keys = @(@(0x4B, 0x25), @(0x41, 0x1E), @(0x4E, 0x31), @(0x41, 0x1E)); put = 0x0D; done = '[぀-ヿ]'; mode = 0x19 },
    @{ id = 'korean'; name = 'the Korean input method'; tag = 'ko'; like = 'ko*'; layout = '0412'; keys = @(@(0x52, 0x13), @(0x4B, 0x25)); put = 0x27; done = '[가-힣]'; mode = 0x15; inline = $true })
  if ($Ime) { $imes = @($imes | Where-Object { $_.id -eq $Ime }) }
  $langs = Get-WinUserLanguageList
  $first = $langs[0].LanguageTag
  $added = @()
  foreach ($i in $imes) { if (-not ($langs | Where-Object { $_.LanguageTag -like $i.like })) { $langs.Add($i.tag); $added += $i.like } }
  New-Item -Path 'HKCU:\Software\Microsoft\InputMethod\Settings\CHS' -Force | Out-Null
  Set-ItemProperty 'HKCU:\Software\Microsoft\InputMethod\Settings\CHS' -Name 'Default Mode' -Value 0 -Type DWord
  if ($added.Count) { Set-WinUserLanguageList $langs -Force; Start-Sleep -Seconds 3 }
  # Win+Space until the layout is $want. An input method's own code keeps the thread of the program
  # in front when Windows switches to it (imjptip.dll: 0.4 s) and at its first key (1.1 s): those
  # stretches are marked for the UI thread guard.
  function ToLayout($want) {
    if ([NwKl]::Layout() -eq $want) { return $true }
    PfStallBegin 'an input method loads when Windows switches to it'
    for ($n = 0; $n -lt 5 -and [NwKl]::Layout() -ne $want; $n++) { [G]::KeyDown(0x5B); [G]::Press(0x20); [G]::KeyUp(0x5B); Start-Sleep -Milliseconds 1200 }
    PfStallEnd
    return ([NwKl]::Layout() -eq $want)
  }
  function TypeWord($i) { foreach ($k in $i.keys) { [L]::ScanKey($k[0], $k[1], $false); Start-Sleep -Milliseconds 40; [L]::ScanKey($k[0], $k[1], $true); Start-Sleep -Milliseconds 150 } }
  function Peeking() { return [G]::IsWindowVisible([G]::FindWindowW('PecoFence.PeekDimmer', [NullString]::Value)) }
  function EndPeek() { for ($n = 0; $n -lt 4 -and ((Peeking) -or [M]::BoxText() -ne $null); $n++) { [G]::Press(0x1B); Start-Sleep -Milliseconds 700 } }
  function BoxRect() { $bx = [G]::FindWindowW('PecoFence.PeekSearch', [NullString]::Value); if ($bx -eq [IntPtr]::Zero -or -not [G]::IsWindowVisible($bx)) { return '' }; $r = Rect $bx; return "$($r.L),$($r.T) $($r.R - $r.L)x$($r.B - $r.T)" }
  function Names() { return (@(TJson item list --fence 'Nw' | Where-Object { $_ -and $_.name } | ForEach-Object { $_.name } | Sort-Object) -join ', ') }
  # A right-click at $pt with a build of $Slow ms; the menus seen in 6.5 s and what the log says.
  function RcWatch($pt) {
    ExtSet "QueryContextMenu slow $Slow"
    $mark = NwMark
    $sw = [Diagnostics.Stopwatch]::StartNew()
    [G]::RClick($pt[0], $pt[1])
    $seen = @(NwWatch $sw 6500)
    # At the click's point, or moved up by Windows when it does not fit under it.
    $o = [pscustomobject]@{ seen = $seen; said = (NwMenus $seen); box = [M]::BoxText(); rect = (BoxRect); mark = $mark; near = @($seen | Where-Object { [Math]::Abs($_.x - $pt[0]) -le 12 -and $_.y -le $pt[1] + 12 }) }
    return $o
  }
  NwStart
  Pf settings set peek.doubleCtrl true | Out-Null
  Start-Sleep -Seconds 2
  foreach ($i in $imes) {
    DeskClick | Out-Null
    $tag = $i.id
    # The input method is shown to work first: the word typed in Peek's search box and put in.
    DoubleCtrl; Start-Sleep -Milliseconds 1500
    $lay = ToLayout $i.layout
    PfStallBegin "$($i.name) loads at its first key"
    $works = $false; $tries = ''
    foreach ($try in 1..3) {
      if (-not $lay) { break }
      TypeWord $i; Start-Sleep -Milliseconds 1000
      [G]::Press($i.put); Start-Sleep -Milliseconds 900
      $t = [M]::BoxText(); $tries += "try $try box='$t'; "
      Chord 0x11 0x41; [G]::Press(0x08); Start-Sleep -Milliseconds 400
      if ($t -match $i.done) { $works = $true; break }
      [G]::Press($i.mode); Start-Sleep -Milliseconds 700
    }
    PfStallEnd
    if (-not $works) {
      Log "E $($tag): $($i.name) does not compose on this box (layout wanted $($i.layout), now $([NwKl]::Layout()); $tries): its checks are left out"
      EndPeek; [void](ToLayout '0409'); continue
    }
    # E1 composing in Peek's search box, an icon of a fence is right-clicked.
    TypeWord $i; Start-Sleep -Milliseconds 1000
    $during = [M]::BoxText()
    Shot "E1-$tag-composing"
    $o = RcWatch $script:NwA
    [G]::Shot("$PfShots\E1-$tag-end.png")
    NwEnd; Start-Sleep -Milliseconds 600
    $f = NwFacts $o.mark
    Log "OBS E1 $tag | box while composing '$during', with the menu up '$($o.box)' | $($o.said) | $(NwFactText $f)"
    Check "E1 $($i.name), a word being composed in Peek's search box, an icon right-clicked: the menu comes when it is built and stays, with Windows' entries, and $(if ($i.inline) { 'the box holds the syllable as before' } else { 'nothing of the word is in the box' })" (@($o.seen).Count -eq 1 -and $o.near.Count -eq 1 -and $o.near[0].at -ge ($Slow - 300) -and $o.near[0].texts -match 'PF fault test' -and $o.box -eq $(if ($i.inline) { $during } else { '' }) -and $f.gap -lt 150) "box while composing '$during', with the menu up '$($o.box)'; $($o.said); not shown: $($f.ended)"
    EndPeek

    if ($i.inline) { Log "E3 $($tag): left out: the syllable being composed is part of the search already" } else {
    # E3 a search with results ("nw"), a word being composed behind it, a result row right-clicked.
    DeskClick | Out-Null
    [void](ToLayout '0409')
    DoubleCtrl; Start-Sleep -Milliseconds 1500
    [G]::Type('nw'); Start-Sleep -Milliseconds 1600
    $rect0 = BoxRect; $box0 = [M]::BoxText()
    [void](ToLayout $i.layout)
    TypeWord $i; Start-Sleep -Milliseconds 1000
    Shot "E3-$tag-composing"
    $bx = Rect ([G]::FindWindowW('PecoFence.PeekSearch', [NullString]::Value))
    # The fourth row, right of the input method's own list of candidates.
    $row = @(($bx.L + 450), ($bx.T + 144 + 44 * 3))
    $o = RcWatch $row
    [G]::Shot("$PfShots\E3-$tag-end.png")
    NwEnd; Start-Sleep -Milliseconds 600
    $f = NwFacts $o.mark
    Log "OBS E3 $tag | search '$box0' window $rect0; with the menu up: box '$($o.box)' window $($o.rect) | $($o.said) | $(NwFactText $f)"
    Check "E3 $($i.name), a word being composed behind a search, a result row right-clicked: the row's menu comes and stays, the search and its results are what they were" ($box0 -eq 'nw' -and @($o.seen).Count -eq 1 -and $o.near.Count -eq 1 -and $o.near[0].texts -match 'Open' -and $o.box -eq 'nw' -and $o.rect -eq $rect0 -and $rect0) "search '$box0' window $rect0; with the menu up: box '$($o.box)' window $($o.rect); $($o.said); not shown: $($f.ended)"
    EndPeek
    }

    # E2 the name box of "nw b" (F2), a word being composed there, "nw a" right-clicked.
    DeskClick | Out-Null
    $names0 = Names
    [G]::Click($script:NwB[0], $script:NwB[1]); Start-Sleep -Milliseconds 500
    [G]::Press(0x71); Start-Sleep -Milliseconds 900
    $open = [G]::IsWindowVisible([G]::FindWindowW('PecoFence.Rename', [NullString]::Value))
    [void](ToLayout $i.layout)
    TypeWord $i; Start-Sleep -Milliseconds 1000
    Shot "E2-$tag-composing"
    $o = RcWatch $script:NwA
    $still = [G]::IsWindowVisible([G]::FindWindowW('PecoFence.Rename', [NullString]::Value))
    [G]::Shot("$PfShots\E2-$tag-end.png")
    NwEnd; Start-Sleep -Milliseconds 900
    $f = NwFacts $o.mark
    $names1 = Names
    # The names the fence should have: as before; with a syllable that is text of the box, the
    # box closes as after a typed letter and the icon has that name.
    $wantNames = if ($i.inline) { (@(($names0 -split ', ') | ForEach-Object { if ($_ -eq 'nw b') { $during } else { $_ } } | Sort-Object) -join ', ') } else { $names0 }
    Log "OBS E2 $tag | name box open: $open, with the menu up: $still | $($o.said) | names before: $names0; after: $names1 | $(NwFactText $f)"
    Check "E2 $($i.name), a word being composed in an icon's name box, another icon right-clicked: the menu comes when it is built and stays, and $(if ($i.inline) { 'the icon is named by the syllable, as by a typed letter' } else { 'the icon has the name it had' })" ($open -and @($o.seen).Count -eq 1 -and $o.near.Count -eq 1 -and $o.near[0].at -ge ($Slow - 300) -and $o.near[0].texts -match 'PF fault test' -and $names1 -eq $wantNames -and $f.gap -lt 150) "name box open: $open; $($o.said); names before: $names0; after: $names1; not shown: $($f.ended)"
    if ($i.inline) { Get-ChildItem -LiteralPath $PfDesk -File | Where-Object { $_.BaseName -eq $during } | Remove-Item -Force -ErrorAction SilentlyContinue }
    [void](ToLayout '0409')
  }
  ExtSet
  EndPeek
  Pf settings set peek.doubleCtrl false | Out-Null
  if ($added.Count) {
    $all = Get-WinUserLanguageList
    $keep = New-WinUserLanguageList $first
    foreach ($x in $all) { $gone = $false; foreach ($a in $added) { if ($x.LanguageTag -like $a) { $gone = $true } }; if (-not $gone -and $x.LanguageTag -ne $first) { $keep.Add($x.LanguageTag) } }
    Set-WinUserLanguageList $keep -Force
  }
}

Case 'cleanup'
if (PfAlive) { PfQuit }
Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
$left = if ($dll) { ExtUnregister } else { 0 }
Check 'the test extension is unregistered' ($left -eq 0) "registry keys left: $left"
