# Stress round 2026-11-27, package "fileops": renaming, deleting, copying and pasting under load.
# Each part has the check that failed on df3bcdc6 and records the steps for a before / after clip
# (shots/rec-fileops-NN). Parts (run.sh --var Part=...):
#   A  fileops-01: the second click that renames must be on the text of the name
#   B  fileops-02: a click that brings the fence back from behind another window does not rename
#   C  fileops-03: Ctrl+Backspace in the name box deletes a word and leaves no control character
#   D  fileops-06: Delete pressed five times walks down the fence
# Default: all parts.
if (-not $Part) { $Part = 'ABCD' }
trap { PfTrap $_; continue }
. C:\pf\kit\rec.ps1
function SfClean() {
  Get-ChildItem -LiteralPath $PfDesk -ErrorAction SilentlyContinue | Where-Object { $_.Name -notmatch '^EC2 ' } | Remove-Item -Recurse -Force -ErrorAction SilentlyContinue
}
function SfRenameWin() {
  $h = [G]::FindWindowW('PecoFence.Rename', [NullString]::Value)
  if ($h -ne [IntPtr]::Zero -and [G]::IsWindowVisible($h)) { return $h }
  return [IntPtr]::Zero
}
function SfWaitRename($ms = 1500) {
  $sw = [Diagnostics.Stopwatch]::StartNew()
  while ($sw.ElapsedMilliseconds -lt $ms) { $h = SfRenameWin; if ($h -ne [IntPtr]::Zero) { return $h }; Start-Sleep -Milliseconds 20 }
  return [IntPtr]::Zero
}
function SfBoxText() { $b = SfRenameWin; if ($b -eq [IntPtr]::Zero) { return $null }; return [W]::Text([M]::FindWindowExW($b, [IntPtr]::Zero, 'EDIT', [NullString]::Value)) }
function SfEsc() { if ((SfRenameWin) -ne [IntPtr]::Zero) { [G]::Press(0x1B); Start-Sleep -Milliseconds 400 } }
function SfNames($fence) { return @(@(PfJson item list --fence $fence) | Where-Object { $_ -and $_.name } | ForEach-Object { $_.name }) }
function SfCount($pat) { return @(Get-ChildItem -LiteralPath $PfDesk -Force | Where-Object { $_.Name -match $pat }).Count }
function SfMk($title, $rect, $pattern) {
  Pf fence create --title $title --rect $rect | Out-Null
  $files = @(Get-ChildItem -LiteralPath $PfDesk -Force | Where-Object { $_.Name -match $pattern } | ForEach-Object { $_.FullName })
  Pf item move $files --to $title | Out-Null
}
function SfCodes($s) { return (($s.ToCharArray() | ForEach-Object { '{0:X2}' -f [int]$_ }) -join ' ') }
# What F2 would rename now: the icon that has the selection and the keyboard ('' when none).
function SfFocusName() { [G]::Press(0x71); $b = SfWaitRename 1200; Start-Sleep -Milliseconds 150; $t = SfBoxText; SfEsc; if ($null -eq $t) { return '' }; return $t }

Case 'setup'
CloseWindows
Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
SfClean
$AnimWas = [Anim]::Get(); [Anim]::Set($true)
foreach ($k in 1..14) { DeskFile ('f{0:D2} 文件.txt' -f $k) | Out-Null }
DeskFile 'ab.txt' | Out-Null
PfStart -Script @('sleep 3600000') -Lang 'zh-CN'
Start-Sleep -Seconds 3
ClearFences | Out-Null
ClearPfNotices
Pf settings set featureTips false | Out-Null
Start-Sleep -Seconds 1
SfMk 'Files' '420,80,660,330' '^(f\d\d 文件|ab)'
ParkMouse; Start-Sleep -Seconds 3
$F = FenceGet 'Files'
$RX = $F.windowRect.x; $RY = $F.windowRect.y; $RW = $F.windowRect.w; $RH = $F.windowRect.h
# Where a name stands under its icon: the name box of a one-line name sits on it.
$p0 = ItemAt 'Files' 'f01 文件'
[G]::Click($p0[0], $p0[1]); Start-Sleep -Milliseconds 500; [G]::Press(0x71); $b = SfWaitRename 2000; Start-Sleep -Milliseconds 300
$br = Rect $b; $dy = [int](($br.T + $br.B) / 2) - $p0[1]; $lineH = $br.B - $br.T
SfEsc; DeskClick | Out-Null
Log "name line $dy px under the icon centre, $lineH px high"

if ($Part -match 'A') {
  Case 'A fileops-01 the second click must be on the text of the name'
  $p = ItemAt 'Files' 'ab'
  RecStart 'fileops-01' -X $RX -Y $RY -W $RW -H 200 -Fps 20
  Start-Sleep -Milliseconds 300
  RecMark '点一下图标 ab，把它选中'
  [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 1000
  RecMark '在名称右边的空白处再点一下'
  [G]::Click($p[0] + 24, $p[1] + $dy); $box = SfWaitRename 1500; Start-Sleep -Milliseconds 600
  $beside = ($box -ne [IntPtr]::Zero)
  RecStop
  SfEsc; DeskClick | Out-Null
  Check 'A1 a second click 24 px right of the two letters only keeps the icon selected' (-not $beside) "name box opened: $beside"
  [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 1000
  [G]::Click($p[0], $p[1] + $dy + $lineH - 4); $box = SfWaitRename 1500
  $under = ($box -ne [IntPtr]::Zero); SfEsc; DeskClick | Out-Null
  Check 'A2 a second click on the empty line under a one-line name only keeps it selected' (-not $under) "name box opened: $under"
  [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 1000
  [G]::Click($p[0], $p[1] + $dy); $box = SfWaitRename 1500
  $onText = ($box -ne [IntPtr]::Zero); SfEsc; DeskClick | Out-Null
  Check 'A3 a second click on the letters opens the name box' $onText "name box opened: $onText"
  $q = ItemAt 'Files' 'f03 文件'
  [G]::Click($q[0], $q[1]); Start-Sleep -Milliseconds 1000
  [G]::Click($q[0] + 12, $q[1] + $dy); $box = SfWaitRename 1500
  $onLong = ($box -ne [IntPtr]::Zero); SfEsc; DeskClick | Out-Null
  Check 'A4 a second click on a longer name, 12 px right of its centre, opens the name box' $onLong "name box opened: $onLong"
  # The list view: on the name, and far right of it in the same row.
  Pf fence set Files layout list | Out-Null; Start-Sleep -Milliseconds 1200
  $rowY = $RY + 36 + 14 + 28 * 3
  [G]::Click($RX + 70, $rowY); Start-Sleep -Milliseconds 1000; [G]::Click($RX + 320, $rowY); $box = SfWaitRename 1500
  $rowBlank = ($box -ne [IntPtr]::Zero); SfEsc; DeskClick | Out-Null
  Check 'A5 list view: a second click 250 px right of the name only keeps the row selected' (-not $rowBlank) "name box opened: $rowBlank"
  $rowY = $RY + 36 + 14 + 28 * 5
  [G]::Click($RX + 70, $rowY); Start-Sleep -Milliseconds 1000; [G]::Click($RX + 70, $rowY); $box = SfWaitRename 1500
  $rowText = ($box -ne [IntPtr]::Zero); SfEsc; DeskClick | Out-Null
  Check 'A6 list view: a second click on the name opens the name box' $rowText "name box opened: $rowText"
  Pf fence set Files layout icons | Out-Null; Start-Sleep -Milliseconds 1200
}

if ($Part -match 'B') {
  Case 'B fileops-02 a click that brings the fence back does not rename'
  Start-Process notepad.exe -WorkingDirectory C:\pf
  $np = WaitWin 'Notepad' 15; Start-Sleep -Seconds 2
  [L]::MoveWindow($np, 60, 300, 340, 300, $true) | Out-Null; Start-Sleep -Milliseconds 800
  $p = ItemAt 'Files' 'f05 文件'
  RecStart 'fileops-02' -X 40 -Y $RY -W ($RX + $RW - 40) -H 540 -Fps 20
  Start-Sleep -Milliseconds 300
  RecMark '点一个图标，把它选中'
  [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 900
  RecMark '点一下记事本，记事本到了最前面'
  [G]::Click(60 + 170, 300 + 160); Start-Sleep -Milliseconds 1000
  $front = Fg
  RecMark '回到栅栏，在这个图标的名称上点一下'
  [G]::Click($p[0], $p[1] + $dy); $box = SfWaitRename 1500; Start-Sleep -Milliseconds 600
  $back = ($box -ne [IntPtr]::Zero)
  RecStop
  SfEsc
  Check 'B1 the click that brings the fence back only keeps the icon selected' (-not $back -and $front -match 'Notepad') "name box opened: $back; in front before the click: $front"
  # The fence is in front now: the next click on the name renames, as before.
  Start-Sleep -Milliseconds 700
  [G]::Click($p[0], $p[1] + $dy); $box = SfWaitRename 1500
  $then = ($box -ne [IntPtr]::Zero); SfEsc
  Check 'B2 with the fence in front, the next click on the name opens the name box' $then "name box opened: $then"
  Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  DeskClick | Out-Null
}

if ($Part -match 'C') {
  Case 'C fileops-03 Ctrl+Backspace in the name box'
  $p = ItemAt 'Files' 'f07 文件'
  [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 500; ParkMouse
  RecStart 'fileops-03' -X $RX -Y $RY -W $RW -H 200 -Fps 20
  Start-Sleep -Milliseconds 300
  RecMark '按 F2，输入 abc def'
  [G]::Press(0x71); SfWaitRename 2000 | Out-Null; Start-Sleep -Milliseconds 300
  [G]::Type('abc def'); Start-Sleep -Milliseconds 900
  RecMark '按 Ctrl+Backspace'
  [G]::KeyDown(0x11); Start-Sleep -Milliseconds 30; [G]::Press(0x08); Start-Sleep -Milliseconds 30; [G]::KeyUp(0x11); Start-Sleep -Milliseconds 1200
  $text = SfBoxText
  RecMark '按 Enter'
  [G]::Press(0x0D); Start-Sleep -Milliseconds 1500
  RecStop
  $file = @(Get-ChildItem -LiteralPath $PfDesk | Where-Object { $_.Name -match '^abc' } | ForEach-Object { $_.Name })
  Check 'C1 Ctrl+Backspace takes the word before the caret away' ($text -eq 'abc ') "box text [$text] codes $(SfCodes "$text")"
  Check 'C2 the file name has no control character' ($file.Count -eq 1 -and $file[0] -eq 'abc.txt') "files: $(($file | ForEach-Object { $_ + ' = ' + (SfCodes $_) }) -join '; ')"
  # Ctrl+Z in the box brings the word back; a selection goes as a whole.
  $n = @(SfNames 'Files' | Where-Object { $_ -match '^f08' })[0]
  $p = ItemAt 'Files' $n; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 500; [G]::Press(0x71); SfWaitRename 2000 | Out-Null; Start-Sleep -Milliseconds 300
  [G]::KeyDown(0x11); [G]::Press(0x08); [G]::KeyUp(0x11); Start-Sleep -Milliseconds 300
  $sel = SfBoxText
  [G]::Type('one two'); Start-Sleep -Milliseconds 200
  [G]::KeyDown(0x11); [G]::Press(0x08); [G]::KeyUp(0x11); Start-Sleep -Milliseconds 300
  [G]::KeyDown(0x11); [G]::Press(0x5A); [G]::KeyUp(0x11); Start-Sleep -Milliseconds 300
  $undo = SfBoxText
  SfEsc
  Check 'C3 with the name selected Ctrl+Backspace empties the box; Ctrl+Z brings a deleted word back' ($sel -eq '' -and $undo -eq 'one two') "after Ctrl+Backspace on the selected name [$sel]; after typing, Ctrl+Backspace, Ctrl+Z [$undo]"
  DeskClick | Out-Null
}

if ($Part -match 'D') {
  Case 'D fileops-06 Delete pressed five times'
  foreach ($k in 1..12) { DeskFile ('d{0:D2} 删除.txt' -f $k) | Out-Null }
  Start-Sleep -Seconds 3
  SfMk 'Del' '420,440,660,240' '^d\d\d 删除'
  ParkMouse; Start-Sleep -Seconds 3
  $D = FenceGet 'Del'
  foreach ($gap in 300, 150) {
    $before = SfCount '^d\d\d 删除'
    $first = @(SfNames 'Del')[0]
    $p = ItemAt 'Del' $first
    $n0 = @(Get-Content (PfLogPath) -Encoding UTF8).Count
    if ($gap -eq 300) { RecStart 'fileops-06' -X $D.windowRect.x -Y $D.windowRect.y -W $D.windowRect.w -H $D.windowRect.h -Fps 20; Start-Sleep -Milliseconds 300; RecMark '点选第一个图标' }
    [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 700; ParkMouse
    if ($gap -eq 300) { RecMark '每隔 0.3 秒按一次 Delete，一共 5 次' }
    foreach ($k in 1..5) { [G]::Press(0x2E); Start-Sleep -Milliseconds $gap }
    Start-Sleep -Milliseconds 2200
    if ($gap -eq 300) { RecMetric ($before - (SfCount '^d\d\d 删除')); RecStop }
    $gone = $before - (SfCount '^d\d\d 删除')
    $log = @(Get-Content (PfLogPath) -Encoding UTF8); $new = if ($log.Count -gt $n0) { @($log[$n0..($log.Count - 1)]) } else { @() }
    $failed = @($new | Where-Object { $_ -match 'shell delete failed' }).Count
    $next = SfFocusName
    $want = if ($gap -eq 300) { 5 } else { 3 }
    Check "D Delete pressed 5 times, $gap ms apart: the files go one by one and the next icon is selected" ($gone -ge $want -and $failed -eq 0 -and $next -ne '') "files gone: $gone of 5 (at least $want); failed deletes in the log: $failed; F2 then names [$next]"
  }
}
[Anim]::Set($AnimWas)
SfClean
