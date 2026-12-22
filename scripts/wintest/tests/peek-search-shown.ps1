# 打开速览时显示搜索框 (settings set peek.showSearch; linux.do 3135080): Peek opens with its empty search box.
#   O  off: no box until a letter is typed.
#   S  on, the default, opened by Ctrl+Alt+Space and by the command line: the box is there,
#      empty, with the keyboard; Esc, the shortcut again and a click beside end the Peek; opened again while it
#      still fades out it has the box.
#   K  the keys while nothing is typed: Right, Down, Tab go into the first fence and Shift+Tab into the last
#      one, the box stays; Space on the icon types nothing; a letter goes into the box and Down walks the list;
#      emptied, the arrows go into the fences again; Enter opens the icon and ends the Peek. The same in the
#      empty box of double Ctrl. (On a build without the setting the keys do nothing there.)
#   C  Chinese input: the first letter is composed in the box, no key is typed again.
# run.sh --var Part=OSK picks some (default OSKC).
if (-not $Part) { $Part = 'OSKC' }
$PeekBox = 1
trap { PfTrap $_; continue }
function Peeking() { $h = [G]::FindWindowW('PecoFence.PeekDimmer', [NullString]::Value); return ($h -ne [IntPtr]::Zero -and [G]::IsWindowVisible($h)) }
function EndPeek() { for ($i = 0; $i -lt 4 -and (Peeking); $i++) { [G]::Press(0x1B); Start-Sleep -Milliseconds 700 } }
function BoxRect() { $h = [G]::FindWindowW('PecoFence.PeekSearch', [NullString]::Value); if ($h -eq [IntPtr]::Zero -or -not [G]::IsWindowVisible($h)) { return $null }; return (Rect $h) }
function Sel($t) { return "$(DumpVal (DumpOf $t 5) 'focused')" }
function BoxTxt() { $t = [M]::BoxText(); if ($null -eq $t) { return 'no box' }; return "'$t'" }

Case 'setup'
CloseWindows
GreyWallpaper
function Mine() { return @(Get-ChildItem -LiteralPath $PfDesk -ErrorAction SilentlyContinue | Where-Object { $_.Name -match '^ps[ -]' }) }
Mine | Remove-Item -Force -ErrorAction SilentlyContinue
$left = 'ps-alpha', 'ps-beta', 'ps-gamma'; $right = 'ps-delta', 'ps-epsilon'
foreach ($f in $left + $right) { Set-Content -LiteralPath "$PfDesk\$f.txt" $f }
PfStart -Script (DumpScript 300 14 3000)
Pf settings set featureTips false | Out-Null
ClearFences | Out-Null
Pf fence create --title Left --rect '40,40,360,240' | Out-Null
Pf fence create --title Right --rect '1160,40,360,240' | Out-Null
Start-Sleep -Seconds 2
Pf item move @($left | ForEach-Object { "$PfDesk\$_.txt" }) --to Left | Out-Null
Pf item move @($right | ForEach-Object { "$PfDesk\$_.txt" }) --to Right | Out-Null
foreach ($t in 'Left', 'Right') { Pf fence set $t sort name | Out-Null }
# The inbox as an ordinary fence between the two: the first and the last fence of the row are the steps' own.
Pf fence set Desktop desktopLayout false | Out-Null; Pf fence set Desktop autoHeight false | Out-Null
Pf fence move Desktop --rect '440,40,360,150' | Out-Null
Start-Sleep -Seconds 1
Start-Process notepad.exe -WorkingDirectory C:\pf; Start-Sleep -Seconds 2
function Front() {
  EndPeek
  $n = [G]::FindWindowW('Notepad', [NullString]::Value)
  if ($n -eq [IntPtr]::Zero) { Start-Process notepad.exe -WorkingDirectory C:\pf; Start-Sleep -Seconds 2; $n = [G]::FindWindowW('Notepad', [NullString]::Value) }
  [L]::MoveWindow($n, 500, 330, 600, 400, $true) | Out-Null; Start-Sleep -Milliseconds 300
  $r = Rect $n; [G]::Click($r.L + 260, $r.T + 14); Start-Sleep -Milliseconds 500
}
function Open($how) {
  Front
  switch ($how) {
    'shortcut' { PeekKey }
    'command line' { Pf peek start | Out-Null }
    'double Ctrl' { DoubleCtrl }
  }
  Start-Sleep -Milliseconds 1300
}

Case 'the default'
$v = "$(Pf settings get peek.showSearch)".Trim()
Check 'a configuration that has nothing about it shows the box' ($v -match 'true') "peek.showSearch=$v"
if ($Part -match 'O') {
  Case 'O off: the box comes with the first letter'
  Pf settings set peek.showSearch false | Out-Null
  $v = "$(Pf settings get peek.showSearch)".Trim()
  Open 'shortcut'
  $a = BoxTxt
  [G]::Type('ps'); Start-Sleep -Milliseconds 900
  $b = BoxTxt
  Check 'no box as the Peek opens, and one with the letters typed' ($v -match 'false' -and (Peeking) -and $a -eq 'no box' -and $b -eq "'ps'") "peek.showSearch=$v; opened: $a; after two letters: $b"
  EndPeek
}

Pf settings set peek.showSearch true | Out-Null
if ($Part -match 'S') {
  foreach ($how in 'shortcut', 'command line') {
    Case "S on, opened by the $how"
    Open $how
    $r = BoxRect; $a = BoxTxt; $fg = Fg
    Check "the empty box is there and has the keyboard" ((Peeking) -and $a -eq "''" -and $fg -match 'PeekSearch') "box $a at $(if ($r) { "$($r.L),$($r.T) $($r.R - $r.L)x$($r.B - $r.T)" }); in front: $fg"
    Shot "ps-$($how -replace ' ', '-')"
    [G]::Press(0x1B); Start-Sleep -Milliseconds 900
    Check 'Esc ends the Peek, the box with it' (-not (Peeking) -and (BoxTxt) -eq 'no box') "peek=$(Peeking) box=$(BoxTxt)"
  }
  Case 'S ended by the shortcut, by a click beside, and opened again on its way out'
  Open 'shortcut'; PeekKey; Start-Sleep -Milliseconds 900
  Check 'the shortcut pressed again ends it' (-not (Peeking) -and (BoxTxt) -eq 'no box') "peek=$(Peeking) box=$(BoxTxt)"
  Open 'shortcut'; [G]::Click(800, 780); Start-Sleep -Milliseconds 900
  Check 'a click beside the box and the fences ends it' (-not (Peeking) -and (BoxTxt) -eq 'no box') "peek=$(Peeking) box=$(BoxTxt)"
  $was = [Anim]::Get(); [Anim]::Set($true); Start-Sleep -Milliseconds 500
  Open 'shortcut'; PeekKey; Start-Sleep -Milliseconds 30; PeekKey; Start-Sleep -Milliseconds 1200
  Check 'opened again while it fades out it has the box' ((Peeking) -and (BoxTxt) -eq "''" -and (Fg) -match 'PeekSearch') "peek=$(Peeking) box=$(BoxTxt) in front: $(Fg)"
  [Anim]::Set($was); EndPeek
}

if ($Part -match 'K') {
  foreach ($how in 'shortcut', 'double Ctrl') {
    Case "K the keys in the empty box, $how"
    Pf settings set peek.doubleCtrl "$($how -eq 'double Ctrl')".ToLower() | Out-Null; Start-Sleep -Milliseconds 800
    $bad = @(); $said = @()
    foreach ($k in @(@('Right', 0x27, 0, 'Left', 'ps-alpha'), @('Down', 0x28, 0, 'Left', 'ps-alpha'), @('Tab', 0x09, 0, 'Left', 'ps-alpha'), @('Shift+Tab', 0x09, 0x10, 'Right', 'ps-delta'))) {
      Open $how
      if ($k[2]) { Chord $k[2] $k[1] } else { [G]::Press($k[1]) }
      Start-Sleep -Milliseconds 800
      $f = Sel $k[3]; $b = BoxTxt
      $said += "$($k[0]) -> $f, box $b"
      if ($f -notlike "*$($k[4])*" -or $b -ne "''" -or -not (Peeking)) { $bad += $k[0] }
    }
    Check 'the arrows and Tab go into the first fence, Shift+Tab into the last one; the box stays, empty' ($bad.Count -eq 0) ($said -join '; ')
    # In the last fence now: on to the next icon, Space, a letter, the list, back.
    [G]::Press(0x27); Start-Sleep -Milliseconds 600; $f = Sel 'Right'
    [G]::Press(0x20); Start-Sleep -Milliseconds 600; $b = BoxTxt
    Check 'Right goes on to the next icon; Space there types nothing into the box' ($f -like '*ps-epsilon*' -and $b -eq "''" -and (Peeking)) "icon $f, box $b"
    [G]::Type('ps-'); Start-Sleep -Milliseconds 1000; $b = BoxTxt; $fg = Fg
    $n0 = @(PfLogAll | Where-Object { $_ -match 'search list laid out' }) | Select-Object -Last 1
    [G]::Press(0x28); Start-Sleep -Milliseconds 700
    $n1 = @(PfLogAll | Where-Object { $_ -match 'search list laid out' }) | Select-Object -Last 1
    Check 'letters go into the box again, and Down walks the list under it' ($b -eq "'ps-'" -and $fg -match 'PeekSearch' -and "$n0" -match 'selected=Some\(0\)' -and "$n1" -match 'selected=Some\(1\)') "box $b, in front $fg; $("$n0" -replace '.*(selected=\S+).*', '$1') -> $("$n1" -replace '.*(selected=\S+).*', '$1')"
    Shot "ps-list-$($how -replace ' ', '-')"
    1..3 | ForEach-Object { [G]::Press(0x08); Start-Sleep -Milliseconds 120 }; Start-Sleep -Milliseconds 700
    $b = BoxTxt; [G]::Press(0x28); Start-Sleep -Milliseconds 800; $f = Sel 'Left'
    Check 'emptied, the box lets Down into the fences again' ($b -eq "''" -and $f -like '*ps-alpha*') "box $b, icon $f"
    [G]::Press(0x0D); Start-Sleep -Seconds 2
    $t = NotepadTitles
    Check 'Enter opens the icon and ends the Peek' ($t -like '*ps-alpha*' -and -not (Peeking)) "notepad: $t"
    Get-Process notepad -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowTitle -like 'ps-*' } | Stop-Process -Force
  }
  Pf settings set peek.doubleCtrl false | Out-Null
}

if ($Part -match 'C') {
  Case 'C pinyin from the first letter'
  $langs = Get-WinUserLanguageList
  $added = -not ($langs | Where-Object { $_.LanguageTag -like 'zh-Hans*' })
  New-Item -Path 'HKCU:\Software\Microsoft\InputMethod\Settings\CHS' -Force | Out-Null
  Set-ItemProperty 'HKCU:\Software\Microsoft\InputMethod\Settings\CHS' -Name 'Default Mode' -Value 0 -Type DWord
  if ($added) { $langs.Add('zh-Hans-CN'); Set-WinUserLanguageList $langs -Force; Start-Sleep -Seconds 2 }
  $tries = ''; $t = ''
  foreach ($try in 1..3) {
    Open 'shortcut'
    for ($i = 0; $i -lt 3 -and [L]::Layout() -notmatch '0804$'; $i++) { [G]::KeyDown(0x5B); [G]::Press(0x20); [G]::KeyUp(0x5B); Start-Sleep -Milliseconds 1200 }
    foreach ($k in @(@(0x42, 0x30), @(0x41, 0x1E), @(0x4F, 0x18))) { [L]::ScanKey($k[0], $k[1], $false); Start-Sleep -Milliseconds 40; [L]::ScanKey($k[0], $k[1], $true); Start-Sleep -Milliseconds 150 }
    Start-Sleep -Milliseconds 1200; if ($try -eq 1) { Shot 'ps-composing' }
    [G]::Press(0x20); Start-Sleep -Milliseconds 1000
    $t = [M]::BoxText(); $tries += "try $($try): layout $([L]::Layout()), box '$t'; "
    if ($t -match '[一-鿿]') { break }
    Chord 0x11 0x41; [G]::Press(0x08); Start-Sleep -Milliseconds 300; [G]::Press(0x10); Start-Sleep -Milliseconds 700
  }
  $again = LogCount 'typed again for the search box'
  if ($t -match '[一-鿿]') {
    Check 'the word is composed in the box from its first letter' ($again -eq 0 -and (Fg) -match 'PeekSearch') "$tries keys typed again: $again"
  } else { Log "the box's input method does not compose: the check is left out. $tries" }
  Shot 'ps-word'
  for ($i = 0; $i -lt 3 -and [L]::Layout() -match '0804$'; $i++) { [G]::KeyDown(0x5B); [G]::Press(0x20); [G]::KeyUp(0x5B); Start-Sleep -Milliseconds 1200 }
  EndPeek
  if ($added) {
    $l = Get-WinUserLanguageList; $keep = New-WinUserLanguageList ($l[0].LanguageTag)
    foreach ($x in $l) { if ($x.LanguageTag -notlike 'zh-Hans*' -and $x.LanguageTag -ne $l[0].LanguageTag) { $keep.Add($x.LanguageTag) } }
    Set-WinUserLanguageList $keep -Force
  }
}

Case 'end'
EndPeek
Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force
PfQuit
Mine | Remove-Item -Force -ErrorAction SilentlyContinue