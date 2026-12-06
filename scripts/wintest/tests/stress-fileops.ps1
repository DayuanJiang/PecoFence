# Stress round 2026-11-27, package "fileops": renaming, deleting, copying and pasting under load.
# Each part has the check that failed on df3bcdc6 and records the steps for a before / after clip
# (shots/rec-fileops-NN). Parts (run.sh --var Part=...):
#   A  fileops-01: the second click that renames must be on the text of the name
#   B  fileops-02: a click that brings the fence back from behind another window does not rename
#   C  fileops-03: Ctrl+Backspace in the name box deletes a word and leaves no control character
#   D  fileops-06: Delete pressed five times walks down the fence
#   E  fileops-04: Enter with a name another file has keeps the name box open
#   G  fileops-05: the name box stops at the longest name Windows takes
#   H  fileops-10: Tab takes the name
#   F  fileops-18: an Enter that changes the extension is held back once, and a click elsewhere is
#      no confirmation either (review R13: F4 to F6) (restarts PecoFence with
#      Explorer set to show extensions; keep it last)
#   I  fileops-08: a cut icon gets its full look back when another program copies something
#   J  fileops-09: the names follow Explorer's 文件扩展名 setting
#   M  fileops-19: a click on another icon over a name that cannot be taken brings the name box back
#   K  fileops-17: the name box closes when another program deletes its file
#   L  fileops-12: Ctrl+Z after a delete Windows keeps no record of (2,000 files) says where the
#      files are (about a minute; not in the default parts)
#   N  review R2: Ctrl+Z after one file was deleted on a desktop of 2,000: while Windows is still
#      at work on its undo (10 to 60 s there) no notice says the delete cannot be undone (about
#      three minutes; not in the default parts)
#   Y  fileops-23: Ctrl+Z after a delete while Explorer's desktop works through a queue of other
#      commands (refreshes; the undo waits behind them for over a minute): no notice says the
#      delete cannot be undone while Explorer has not got to the undo yet, although Explorer
#      answers a message between two commands (about three minutes; not in the default parts)
#   Q  review 3 T10: 2,000 files of a fence duplicated with Ctrl+C, Ctrl+V: the shell's reports are
#      gone through once each (the fences stood still for 3.2 s after the copy; about two minutes;
#      not in the default parts)
#   R  perf-02: F2 opens the name box without the UI thread waiting for the box's frame (it waited
#      63 ms on the test boxes)
#   S  motion-05: three files pasted into another fence are put into it at once (they were filed
#      into 「桌面」 first and moved from there)
#   X  after Ctrl+Z was handed to Windows, the next file operation's hidden progress window gives
#      the keyboard back to the fence that had it (Explorer's hidden progress window of the undo
#      had been noted as the window in front; found in a flaky stress-dndin run)
#   P  fileops-13: a pasted copy is put into the fence within 75 ms of Ctrl+V (it waited 60 ms
#      for more changes of the folder; Windows' desktop lists the copy after 50 to 58 ms)
#   U  fileops-20: Ctrl+Z after Ctrl+C, Ctrl+V takes the copy away at once, into the Recycle Bin
#      (handed to Windows it took Explorer 17 s with 1,000 files on the desktop, 22 to 136 s
#      with 2,000), and the step before the paste is still the next one
#   V  review R1: Ctrl+Z after a paste takes back the copies the shell reported for that paste,
#      not a file another program made beside them under a like name while it ran
#   W  review R1b: with the Recycle Bin switched off for the drive, Ctrl+Z after a paste leaves the
#      copy where it is and says so (it was deleted for good); the same for a copied folder that
#      is larger than the bin (review 2, S4); restarts PecoFence twice
# Default: all parts.
if (-not $Part) { $Part = 'ABCDEGHIMKJFPUVWRSX' }
# Parts N and Q end by deleting their 2,000 and 4,000 desktop files at once, and the job ends the
# session right after: Explorer is still at work on the deletes then, and PecoFence waits for it
# to show its desktop icons again, 4 s at most, by design. The guard takes that wait for what it
# is, by the program's own line of it. Every other stall of the cleanup still fails the part: the icons go to a 「桌面」 that is
# 像桌面一样排列, most of them in columns past the screen's edge, and when their files are deleted
# the ones out there used to fade out, all of them drawn in every frame (0.6 s and 2.6 s without
# an answer, 1.5 s and more with 4,000).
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
# How long each delete after log line $from took, in ms, as the app's log has it.
function SfDeleteMs($from) {
  $log = @(Get-Content (PfLogPath) -Encoding UTF8)
  $new = if ($log.Count -gt $from) { @($log[$from..($log.Count - 1)]) } else { @() }
  return (@($new | ForEach-Object { if ($_ -match 'shell delete finished.* ms=([\d.]+)') { [int][double]$Matches[1] } }) -join ', ')
}

Add-Type @'
using System; using System.Runtime.InteropServices;
public static class SfShell {
  [DllImport("shell32.dll")] static extern void SHGetSetSettings(byte[] s, uint mask, bool set);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr SendMessageTimeoutW(IntPtr h, uint m, IntPtr w, string l, uint f, uint t, out IntPtr r);
  public static bool ShowExt() { var s = new byte[64]; SHGetSetSettings(s, 0x2, false); return (s[0] & 0x02) != 0; }
  public static void SetShowExt(bool on) {
    var s = new byte[64]; SHGetSetSettings(s, 0x2, false);
    s[0] = on ? (byte)(s[0] | 0x02) : (byte)(s[0] & ~0x02);
    SHGetSetSettings(s, 0x2, true);
    IntPtr r; SendMessageTimeoutW((IntPtr)0xFFFF, 0x1A, IntPtr.Zero, "ShellState", 2, 3000, out r);
  }
}
'@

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
# Tried again when the box does not come (once, after jobs with 20,000 desktop files, the fence lost the
# foreground right after the click: the measure was then nonsense and three checks clicked beside the name).
$b = [IntPtr]::Zero
foreach ($try in 1..3) {
  [G]::Click($p0[0], $p0[1]); Start-Sleep -Milliseconds 500; [G]::Press(0x71); $b = SfWaitRename 2000; Start-Sleep -Milliseconds 300
  if ($b -ne [IntPtr]::Zero) { break }
  Log "setup: no name box after F2, try $try; in front: $(Fg)"; SfEsc; Start-Sleep -Seconds 2
}
Check 'setup: the name box opens on F2, so the place of a name is known' ($b -ne [IntPtr]::Zero) "in front: $(Fg)"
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
  # The first file operation of a run is done before the timed presses: Windows makes its progress
  # window then, and that one delete took 66 to 375 ms in 44 runs. A press while a delete still
  # runs does nothing (the icon is still there, and it is the same icon), so a first delete of
  # 316 ms cost the 300 ms round one file (2026-11-28, ec2-32: 4 of 5).
  $n0 = @(Get-Content (PfLogPath) -Encoding UTF8).Count
  $p = ItemAt 'Del' (@(SfNames 'Del')[0])
  [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 700; ParkMouse
  [G]::Press(0x2E); Start-Sleep -Milliseconds 2000
  Log "D the first delete of this run took $(SfDeleteMs $n0) ms"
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
    $unused = @($new | Where-Object { $_ -match 'Delete while the same icons are still leaving' }).Count
    $next = SfFocusName
    $want = if ($gap -eq 300) { 5 } else { 3 }
    Check "D Delete pressed 5 times, $gap ms apart: the files go one by one and the next icon is selected" ($gone -ge $want -and $failed -eq 0 -and $next -ne '') "files gone: $gone of 5 (at least $want); failed deletes in the log: $failed; presses while a delete still ran: $unused; each delete took $(SfDeleteMs $n0) ms; F2 then names [$next]"
  }
}
if ($Part -match 'E') {
  Case 'E fileops-04 a name another file has'
  $p = ItemAt 'Files' 'f09 文件'
  [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 500; ParkMouse
  RecStart 'fileops-04' -X $RX -Y $RY -W 1180 -H 780 -Fps 12
  Start-Sleep -Milliseconds 300
  RecMark '按 F2，输入另一个文件的名称 f10 文件'
  [G]::Press(0x71); SfWaitRename 2000 | Out-Null; Start-Sleep -Milliseconds 300
  [G]::Type('f10 文件'); Start-Sleep -Milliseconds 800
  RecMark '按 Enter'
  [G]::Press(0x0D); Start-Sleep -Milliseconds 2500
  $text = SfBoxText
  $kept = Test-Path -LiteralPath (Join-Path $PfDesk 'f09 文件.txt')
  RecStop
  Check 'E1 the name box stays open with the typed name' ($text -eq 'f10 文件' -and $kept) "box text [$text]; f09 still has its name: $kept"
  # Only into the open box: on a build that closed it, the keys would go to the fence and open a file.
  if ((SfRenameWin) -ne [IntPtr]::Zero) {
    [G]::KeyDown(0x11); [G]::Press(0x41); [G]::KeyUp(0x11); Start-Sleep -Milliseconds 100
    [G]::Type('f09 新名'); Start-Sleep -Milliseconds 300; [G]::Press(0x0D); Start-Sleep -Milliseconds 1500
  }
  Check 'E2 another name and Enter rename the file' ((Test-Path -LiteralPath (Join-Path $PfDesk 'f09 新名.txt')) -and (SfRenameWin) -eq [IntPtr]::Zero) "f09 新名.txt there: $(Test-Path -LiteralPath (Join-Path $PfDesk 'f09 新名.txt')); box open: $((SfRenameWin) -ne [IntPtr]::Zero)"
  SfEsc; ClearPfNotices; DeskClick | Out-Null
}

if ($Part -match 'G') {
  Case 'G fileops-05 the longest name'
  $p = ItemAt 'Files' 'f11 文件'
  [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 500; ParkMouse
  RecStart 'fileops-05' -X $RX -Y $RY -W 1180 -H 780 -Fps 12
  Start-Sleep -Milliseconds 300
  RecMark '按 F2，输入 300 个字母'
  [G]::Press(0x71); SfWaitRename 2000 | Out-Null; Start-Sleep -Milliseconds 300
  [G]::Type(('x' * 300)); Start-Sleep -Milliseconds 1000
  $len = "$(SfBoxText)".Length
  RecMark '按 Enter'
  [G]::Press(0x0D); Start-Sleep -Milliseconds 2500
  RecStop
  $want = 259 - ($PfDesk.Length + 1) - 4
  $long = @(Get-ChildItem -LiteralPath $PfDesk | Where-Object { $_.Name -match '^x{50}' })
  Check 'G1 the name box takes as many letters as the path has room for' ($len -eq $want) "letters taken: $len (room: $want)"
  Check 'G2 Enter renames the file to that name' ($long.Count -eq 1 -and $long[0].Name.Length -eq $want + 4) "files named x...: $($long.Count), length $(if ($long.Count) { $long[0].Name.Length })"
  ClearPfNotices
  $long | Remove-Item -Force -ErrorAction SilentlyContinue; Start-Sleep -Milliseconds 800
  DeskClick | Out-Null
}

if ($Part -match 'H') {
  Case 'H fileops-10 Tab takes the name'
  $p = ItemAt 'Files' 'f12 文件'
  [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 500; ParkMouse
  RecStart 'fileops-10' -X $RX -Y $RY -W $RW -H 330 -Fps 20
  Start-Sleep -Milliseconds 300
  RecMark '按 F2，输入新名称'
  [G]::Press(0x71); SfWaitRename 2000 | Out-Null; Start-Sleep -Milliseconds 300
  [G]::Type('f12 制表键'); Start-Sleep -Milliseconds 800
  RecMark '按 Tab'
  [G]::Press(0x09); Start-Sleep -Milliseconds 1500
  $open = (SfRenameWin) -ne [IntPtr]::Zero
  RecStop
  Check 'H1 Tab closes the name box and renames the file' (-not $open -and (Test-Path -LiteralPath (Join-Path $PfDesk 'f12 制表键.txt'))) "box open: $open; renamed: $(Test-Path -LiteralPath (Join-Path $PfDesk 'f12 制表键.txt'))"
  SfEsc; DeskClick | Out-Null
}

if ($Part -match 'I') {
  Case 'I fileops-08 a cut icon after another program copies'
  $n = @(SfNames 'Files' | Where-Object { $_ -match '^f14' })[0]
  $p = ItemAt 'Files' $n
  [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 500; ParkMouse; Start-Sleep -Milliseconds 400
  $whole = [Px]::Grab($p[0] - 30, $p[1] - 28, 60, 80)
  RecStart 'fileops-08' -X $RX -Y $RY -W $RW -H 330 -Fps 20
  Start-Sleep -Milliseconds 300
  RecMark '按 Ctrl+X 剪切，图标变淡'
  [G]::KeyDown(0x11); [G]::Press(0x58); [G]::KeyUp(0x11); Start-Sleep -Milliseconds 1200
  $cut = [Px]::Grab($p[0] - 30, $p[1] - 28, 60, 80)
  RecMark '别的程序复制了一段文字'
  Set-Clipboard -Value '别的程序复制的文字'; Start-Sleep -Milliseconds 2000
  $later = [Px]::Grab($p[0] - 30, $p[1] - 28, 60, 80)
  RecStop
  $dCut = [math]::Round([Px]::Diff($whole, $cut, 0, 59, 0, 79), 1); $dLater = [math]::Round([Px]::Diff($whole, $later, 0, 59, 0, 79), 1)
  Check 'I1 the cut icon looks as before two seconds after another program copied text' ($dCut -gt 3 -and $dLater -lt 1) "difference from the uncut icon: $dCut while cut, $dLater after the other copy (0 = as before)"
  [G]::Press(0x1B); DeskClick | Out-Null
}

if ($Part -match 'M') {
  Case 'M fileops-19 a refused name and a click elsewhere'
  $names = @(SfNames 'Files'); $a = @($names | Where-Object { $_ -match '^f02' })[0]; $b = @($names | Where-Object { $_ -match '^f03' })[0]; $c = @($names | Where-Object { $_ -match '^f04' })[0]
  $p = ItemAt 'Files' $a; $q = ItemAt 'Files' $c
  [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 500; ParkMouse
  RecStart 'fileops-19' -X $RX -Y $RY -W 1180 -H 780 -Fps 12
  Start-Sleep -Milliseconds 300
  RecMark '按 F2，输入另一个文件的名称'
  [G]::Press(0x71); SfWaitRename 2000 | Out-Null; Start-Sleep -Milliseconds 300
  [G]::Type($b); Start-Sleep -Milliseconds 800
  RecMark '不按 Enter，直接点另一个图标'
  [G]::Click($q[0], $q[1]); Start-Sleep -Milliseconds 2500
  $text = SfBoxText
  RecStop
  Check 'M1 the name box is back with the typed name' ($text -eq $b -and (Test-Path -LiteralPath (Join-Path $PfDesk "$a.txt"))) "box text [$text]; the file kept its name: $(Test-Path -LiteralPath (Join-Path $PfDesk "$a.txt"))"
  # A second click elsewhere lets the name go: the box closes and the file keeps its name.
  [G]::Click($q[0], $q[1]); Start-Sleep -Milliseconds 1500
  $open = (SfRenameWin) -ne [IntPtr]::Zero
  Check 'M2 a second click elsewhere closes the box and the file keeps its name' (-not $open -and (Test-Path -LiteralPath (Join-Path $PfDesk "$a.txt"))) "box open: $open"
  # A name with a refused character comes back the same way; a changed one is then taken.
  [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 500; [G]::Press(0x71); SfWaitRename 2000 | Out-Null; Start-Sleep -Milliseconds 300
  [G]::Type('a:b'); Start-Sleep -Milliseconds 300
  [G]::Click($q[0], $q[1]); Start-Sleep -Milliseconds 2000
  $text = SfBoxText
  if ($null -ne $text) { [G]::Press(0x08); [G]::Press(0x08); [G]::Type(' 改好了'); Start-Sleep -Milliseconds 200; [G]::Press(0x0D); Start-Sleep -Milliseconds 1500 }
  Check 'M3 a name with a refused character comes back too, and the corrected name is taken' ($text -eq 'a:b' -and (Test-Path -LiteralPath (Join-Path $PfDesk 'a 改好了.txt'))) "box text [$text]; a 改好了.txt there: $(Test-Path -LiteralPath (Join-Path $PfDesk 'a 改好了.txt'))"
  # Esc gives the name up. Typed again in a new name box, it comes back again: "once per name" ends with the box.
  SfEsc; ClearPfNotices
  $names = @(SfNames 'Files'); $d = @($names | Where-Object { $_ -match '^f05' })[0]; $e = @($names | Where-Object { $_ -match '^f06' })[0]
  $pd = ItemAt 'Files' $d; $q = ItemAt 'Files' (@($names | Where-Object { $_ -match '^f04' })[0])
  $again = @()
  foreach ($round in 1, 2) {
    [G]::Click($pd[0], $pd[1]); Start-Sleep -Milliseconds 500; [G]::Press(0x71); SfWaitRename 2000 | Out-Null; Start-Sleep -Milliseconds 300
    [G]::Type($e); Start-Sleep -Milliseconds 300
    [G]::Click($q[0], $q[1]); Start-Sleep -Milliseconds 1500
    $again += "$(SfBoxText)"
    SfEsc; Start-Sleep -Milliseconds 300
  }
  Check 'M4 given up with Esc and typed again in a new name box, the refused name comes back again' ($again[0] -eq $e -and $again[1] -eq $e) "box text after the click elsewhere, first and second time: [$($again -join '] [')]"
  SfEsc; ClearPfNotices; DeskClick | Out-Null
}

if ($Part -match 'K') {
  Case 'K fileops-17 the file under an open name box is deleted by another program'
  DeskFile 'k1 外删.txt' | Out-Null; Start-Sleep -Seconds 2
  Pf item move (Join-Path $PfDesk 'k1 外删.txt') --to Files | Out-Null; Start-Sleep -Seconds 2
  $p = ItemAt 'Files' 'k1 外删'
  [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 500; ParkMouse
  RecStart 'fileops-17' -X $RX -Y $RY -W $RW -H 330 -Fps 12
  Start-Sleep -Milliseconds 300
  RecMark '按 F2，输入新名称，先不按 Enter'
  [G]::Press(0x71); SfWaitRename 2000 | Out-Null; Start-Sleep -Milliseconds 300
  [G]::Type('k1 新名'); Start-Sleep -Milliseconds 800
  RecMark '别的程序把这个文件删掉了'
  Remove-Item -LiteralPath (Join-Path $PfDesk 'k1 外删.txt') -Force; Start-Sleep -Milliseconds 2500
  $open = (SfRenameWin) -ne [IntPtr]::Zero
  RecStop
  Check 'K1 the name box is gone with the icon' (-not $open) "name box still open 2.5 s after the delete: $open; in front: $(Fg)"
  SfEsc; ClearPfNotices; DeskClick | Out-Null
}

if ($Part -match 'J') {
  Case 'J fileops-09 names follow the extensions setting'
  $was = [SfShell]::ShowExt()
  [SfShell]::SetShowExt($false); Start-Sleep -Seconds 3
  $n0 = @(SfNames 'Files')
  RecStart 'fileops-09' -X $RX -Y $RY -W $RW -H 330 -Fps 12
  Start-Sleep -Milliseconds 500
  RecMark '在资源管理器里打开「文件扩展名」'
  [SfShell]::SetShowExt($true); Start-Sleep -Seconds 3
  $n1 = @(SfNames 'Files')
  RecMark '桌面上来了一个新文件'
  DeskFile 'f99 新来的.txt' | Out-Null; Start-Sleep -Seconds 2
  Pf item move (Join-Path $PfDesk 'f99 新来的.txt') --to Files | Out-Null; Start-Sleep -Seconds 2
  RecStop
  $withExt = @($n1 | Where-Object { $_ -match '\.txt$' }).Count
  Check 'J1 every name shows its extension three seconds after the switch' ($n1.Count -gt 0 -and $withExt -eq $n1.Count -and @($n0 | Where-Object { $_ -match '\.txt$' }).Count -eq 0) "names with .txt: $withExt of $($n1.Count); before the switch: $(($n0 | Select-Object -First 3) -join ', '); after: $(($n1 | Select-Object -First 3) -join ', ')"
  [SfShell]::SetShowExt($false); Start-Sleep -Seconds 3
  $n2 = @(SfNames 'Files')
  Check 'J2 switched off again, no name shows it' (@($n2 | Where-Object { $_ -match '\.txt$' }).Count -eq 0) "names: $(($n2 | Select-Object -First 4) -join ', ')"
  [SfShell]::SetShowExt($was)
  Remove-Item -LiteralPath (Join-Path $PfDesk 'f99 新来的.txt') -Force -ErrorAction SilentlyContinue
}

if ($Part -match 'L') {
  Case 'L fileops-12 Ctrl+Z after deleting 2,000 files'
  # A delete Windows can undo: the files come back and no notice follows.
  foreach ($k in 1..3) { DeskFile "u$k 撤销.txt" | Out-Null }
  Start-Sleep -Seconds 2
  SfMk 'Few' '1100,440,340,200' '^u\d 撤销'
  ParkMouse; Start-Sleep -Seconds 2
  $p = CellPt 'Few' 0; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 300
  [G]::KeyDown(0x11); [G]::Press(0x41); [G]::KeyUp(0x11); Start-Sleep -Milliseconds 400; ParkMouse
  [G]::Press(0x2E); Start-Sleep -Milliseconds 2000
  $gone = 3 - (SfCount '^u\d 撤销')
  ClearPfNotices
  [G]::KeyDown(0x11); [G]::Press(0x5A); [G]::KeyUp(0x11)
  $quiet = ToastOcr 'PecoFence' 9
  Check 'L0 three files deleted and undone: they are back and no notice comes' ($gone -eq 3 -and (SfCount '^u\d 撤销') -eq 3 -and -not "$quiet") "deleted: $gone; back: $(SfCount '^u\d 撤销'); notice: [$quiet]"
  Pf fence delete Few | Out-Null
  Pf fence create --title Many --rect '420,440,660,300' | Out-Null
  Pf rule add --name many --ext dat --to Many | Out-Null; Start-Sleep -Seconds 1
  # The mark ends when the 2,000 files are in their fence; what this part checks comes after it.
  PfStallBegin 'the steps write 2,000 files onto the desktop: each batch of the desktop''s changes asks Windows for the desktop folder and for the new files'' names on the UI thread, 0.36 to 0.52 s each once Explorer is busy with the same files (0.5.5 the same; listed for the next version)'
  foreach ($k in 1..2000) { [IO.File]::WriteAllText((Join-Path $PfDesk ('m{0:D4} 多.dat' -f $k)), "file $k") }
  $t = [Diagnostics.Stopwatch]::StartNew(); while (@(SfNames 'Many').Count -lt 2000 -and $t.ElapsedMilliseconds -lt 60000) { Start-Sleep -Milliseconds 800 }
  Start-Sleep -Seconds 2
  PfStallEnd
  $p = CellPt 'Many' 1; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 300
  [G]::KeyDown(0x11); [G]::Press(0x41); [G]::KeyUp(0x11); Start-Sleep -Milliseconds 600; ParkMouse
  [G]::Press(0x2E)
  $t = [Diagnostics.Stopwatch]::StartNew(); while ((SfCount '\.dat$') -gt 0 -and $t.ElapsedMilliseconds -lt 120000) { Start-Sleep -Milliseconds 300 }
  Start-Sleep -Seconds 2
  ClearPfNotices
  RecStart 'fileops-12' -X 420 -Y 440 -W 1180 -H 420 -Fps 6
  Start-Sleep -Milliseconds 500
  RecMark '2000 个文件删进回收站以后，按 Ctrl+Z'
  Chord 0x11 0x5A
  # The look at the files is put off while Explorer's desktop is at work (it is at times busy for
  # a while after so large a delete): the notice comes with the first look that is not put off.
  $n0 = @(Get-Content (PfLogPath) -Encoding UTF8).Count - 3
  $t = [Diagnostics.Stopwatch]::StartNew(); $looked = $false
  while (-not $looked -and $t.ElapsedMilliseconds -lt 150000) {
    Start-Sleep -Milliseconds 500
    $looked = [bool](@(Get-Content (PfLogPath) -Encoding UTF8 | Select-Object -Skip $n0 | Where-Object { $_ -match 'undo of a delete: are the files back' -and $_ -notmatch 'at_work=true' }).Count)
  }
  $lookMs = [int]$t.ElapsedMilliseconds
  $putOff = @(Get-Content (PfLogPath) -Encoding UTF8 | Select-Object -Skip $n0 | Where-Object { $_ -match 'undo of a delete: are the files back' -and $_ -match 'at_work=true' }).Count
  # Read until the notice's own line shows: the first frames of a notice that slides in hold its title only.
  $toast = ToastOcr 'Ctrl|回收站|Recycle' 8
  Start-Sleep -Seconds 2
  RecStop
  $back = SfCount '\.dat$'
  Check 'L1 Windows brings nothing back, and a notice says where the files are' ($back -eq 0 -and "$toast" -match 'Ctrl|回收站|Recycle') "files back: $back of 2000; notice: [$toast]; the look came $lookMs ms after Ctrl+Z, put off $putOff times before because Explorer was still at work"
  ClearPfNotices
  Clear-RecycleBin -Force -ErrorAction SilentlyContinue
}

if ($Part -match 'N') {
  Case 'N review R2: Ctrl+Z after a delete on a desktop of 2,000 files'
  Clear-RecycleBin -Force -ErrorAction SilentlyContinue
  Pf fence create --title Many --rect '420,440,660,300' | Out-Null
  Pf rule add --name many --ext dat --to Many | Out-Null; Start-Sleep -Seconds 1
  # The mark ends when the 2,000 files are in their fence; what this part checks comes after it.
  PfStallBegin 'the steps write 2,000 files onto the desktop: each batch of the desktop''s changes asks Windows for the desktop folder and for the new files'' names on the UI thread, 0.36 to 0.52 s each once Explorer is busy with the same files (0.5.5 the same; listed for the next version)'
  foreach ($k in 1..2000) { [IO.File]::WriteAllText((Join-Path $PfDesk ('m{0:D4} 多.dat' -f $k)), "file $k") }
  $t = [Diagnostics.Stopwatch]::StartNew(); while (@(SfNames 'Many').Count -lt 2000 -and $t.ElapsedMilliseconds -lt 60000) { Start-Sleep -Milliseconds 800 }
  ParkMouse; Start-Sleep -Seconds 2
  PfStallEnd
  Start-Sleep -Seconds 3
  # Three rounds: Windows' undo is quick at times (under a second) and takes 10 to 60 s at others,
  # mostly from the second one on (129 s once, on a busy box); Explorer's desktop thread works all
  # that time and seldom answers a message.
  $rounds = @(); $said = 0; $waited = 0; $allBack = $true
  foreach ($round in 1..3) {
    $p = CellPt 'Many' (2 + $round); [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 400
    [G]::Press(0x2E)
    $t = [Diagnostics.Stopwatch]::StartNew(); while ((SfCount '\.dat$') -ge 2000 -and $t.ElapsedMilliseconds -lt 60000) { Start-Sleep -Milliseconds 200 }
    $deleted = (SfCount '\.dat$') -eq 1999
    Start-Sleep -Milliseconds 2500
    ClearPfNotices
    $n0 = @(Get-Content (PfLogPath) -Encoding UTF8).Count
    Chord 0x11 0x5A
    $t = [Diagnostics.Stopwatch]::StartNew(); while ((SfCount '\.dat$') -lt 2000 -and $t.ElapsedMilliseconds -lt 150000) { Start-Sleep -Milliseconds 700 }
    $ms = [int]$t.ElapsedMilliseconds; $back = (SfCount '\.dat$') -ge 2000
    Start-Sleep -Milliseconds 6500
    $looks = @(Get-Content (PfLogPath) -Encoding UTF8 | Select-Object -Skip $n0 | Where-Object { $_ -match 'undo of a delete: are the files back' })
    $saidNow = @($looks | Where-Object { $_ -match 'back=0' -and $_ -notmatch 'at_work=true' }).Count
    $waitedNow = @($looks | Where-Object { $_ -match 'at_work=true' }).Count
    $said += $saidNow; $waited += $waitedNow; $allBack = $allBack -and $deleted -and $back
    $rounds += "round $($round): deleted $deleted, back $back after $ms ms, looks $($looks.Count), put off $waitedNow, notice $saidNow"
    ClearPfNotices
  }
  Check 'N1 every file comes back, and no notice said meanwhile that this delete cannot be undone' ($allBack -and $said -eq 0) "$($rounds -join '; '); looks put off because Explorer was still at work: $waited"
  ClearPfNotices
  Pf fence delete Many | Out-Null
  Get-ChildItem -LiteralPath $PfDesk -Filter '*.dat' | Remove-Item -Force -ErrorAction SilentlyContinue
  Clear-RecycleBin -Force -ErrorAction SilentlyContinue
}

if ($Part -match 'Y') {
  Case 'Y fileops-23: Ctrl+Z after a delete while Explorer''s desktop is busy with other work'
  # Explorer's desktop thread is given a long queue of refresh commands (F5 on the desktop: some 20 ms
  # each with 400 files there), and Ctrl+Z comes behind them. The undo then waits for over a minute, as
  # it does when Explorer is slow for reasons of its own, and between two refreshes the thread answers
  # a message: an answer alone looked like rest, and the notice came for a file that was on its way.
  Add-Type @'
using System; using System.Diagnostics; using System.Runtime.InteropServices;
public static class SfBusy {
  [DllImport("user32.dll")] static extern IntPtr SendMessageTimeoutW(IntPtr h, uint m, IntPtr w, IntPtr l, uint f, uint t, out IntPtr r);
  [DllImport("user32.dll")] static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  // n refresh commands for the desktop view; how many its queue took.
  public static int Refresh(IntPtr view, int n) { int ok = 0; for (int i = 0; i < n; i++) if (PostMessageW(view, 0x111, (IntPtr)0x7103, IntPtr.Zero)) ok++; return ok; }
  public static bool Answers(IntPtr h, uint ms) { IntPtr r; return SendMessageTimeoutW(h, 0, IntPtr.Zero, IntPtr.Zero, 2, ms, out r) != IntPtr.Zero; }
  // Processor time the window's thread has used so far, in ms.
  public static long CpuMs(IntPtr h) {
    uint pid; uint tid = GetWindowThreadProcessId(h, out pid);
    try { foreach (ProcessThread t in Process.GetProcessById((int)pid).Threads) if (t.Id == (int)tid) return (long)t.TotalProcessorTime.TotalMilliseconds; } catch { }
    return -1;
  }
}
'@
  # Waits until the desktop's thread has used next to no processor time for a second; returns how long that took.
  function SfDesktopRests($view, $maxMs) {
    $t = [Diagnostics.Stopwatch]::StartNew()
    do { $c = [SfBusy]::CpuMs($view); Start-Sleep -Milliseconds 1000 } while ([SfBusy]::CpuMs($view) - $c -gt 50 -and $t.ElapsedMilliseconds -lt $maxMs)
    return [int]$t.ElapsedMilliseconds
  }
  Clear-RecycleBin -Force -ErrorAction SilentlyContinue
  Pf fence create --title Queue --rect '420,440,660,300' | Out-Null
  Pf rule add --name queue --ext que --to Queue | Out-Null; Start-Sleep -Seconds 1
  foreach ($k in 1..400) { [IO.File]::WriteAllText((Join-Path $PfDesk ('q{0:D4} 排.que' -f $k)), "file $k") }
  $t = [Diagnostics.Stopwatch]::StartNew(); while (@(SfNames 'Queue').Count -lt 400 -and $t.ElapsedMilliseconds -lt 60000) { Start-Sleep -Milliseconds 800 }
  ParkMouse
  $view = [W]::DefView()
  SfDesktopRests $view 120000 | Out-Null
  # What one refresh costs here: 150 of them, timed until the thread rests again (the last second is the rest).
  [SfBusy]::Refresh($view, 150) | Out-Null
  $each = [Math]::Max(2.0, ((SfDesktopRests $view 120000) - 1000) / 150.0)
  $count = [Math]::Min(9000, [int](120000 / $each))
  $p = CellPt 'Queue' 2; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 400
  $had = @([IO.Directory]::GetFiles($PfDesk, '*.que'))
  [G]::Press(0x2E)
  $t = [Diagnostics.Stopwatch]::StartNew(); while (@([IO.Directory]::GetFiles($PfDesk, '*.que')).Count -ge 400 -and $t.ElapsedMilliseconds -lt 30000) { Start-Sleep -Milliseconds 200 }
  $gone = @($had | Where-Object { -not [IO.File]::Exists($_) })
  Start-Sleep -Milliseconds 2500
  SfDesktopRests $view 60000 | Out-Null
  ClearPfNotices
  $n0 = @(Get-Content (PfLogPath) -Encoding UTF8).Count
  $cpu0 = [SfBusy]::CpuMs($view)
  $queued = [SfBusy]::Refresh($view, $count)
  Chord 0x11 0x5A
  $t = [Diagnostics.Stopwatch]::StartNew(); $asked = 0; $answered = 0; $shot = $false
  while ($gone.Count -eq 1 -and -not [IO.File]::Exists($gone[0]) -and $t.ElapsedMilliseconds -lt 300000) {
    Start-Sleep -Milliseconds 500
    $asked++; if ([SfBusy]::Answers($view, 100)) { $answered++ }
    # The screen after the first look, for whoever reads a failure: the notice shows there when it came.
    if (-not $shot -and $t.ElapsedMilliseconds -gt 8000) { Shot 'Y1-after-first-look'; $shot = $true }
  }
  $ms = [int]$t.ElapsedMilliseconds; $back = $gone.Count -eq 1 -and [IO.File]::Exists($gone[0]); $cpu = [SfBusy]::CpuMs($view) - $cpu0
  Start-Sleep -Milliseconds 6500
  $looks = @(Get-Content (PfLogPath) -Encoding UTF8 | Select-Object -Skip $n0 | Where-Object { $_ -match 'undo of a delete: are the files back' })
  $said = @($looks | Where-Object { $_ -match 'back=0' -and $_ -notmatch 'at_work=true' }).Count
  $waited = @($looks | Where-Object { $_ -match 'at_work=true' }).Count
  $first = if ($looks.Count) { $looks[0] -replace '^.*are the files back', '' } else { '' }
  Check 'Y1 the file comes back when Explorer gets to the undo, and no notice said meanwhile that this delete cannot be undone' ($back -and $ms -ge 20000 -and $said -eq 0) "deleted $($gone.Count), back $back $ms ms after Ctrl+Z (this check wants 20 s or more) behind $queued refreshes of $([Math]::Round($each, 1)) ms; Explorer's desktop thread used $cpu ms of processor time meanwhile and answered $answered of $asked messages; looks $($looks.Count), put off $waited, notice $said; the first look:$first"
  ClearPfNotices
  Pf fence delete Queue | Out-Null
  Get-ChildItem -LiteralPath $PfDesk -Filter '*.que' | Remove-Item -Force -ErrorAction SilentlyContinue
  Clear-RecycleBin -Force -ErrorAction SilentlyContinue
}

if ($Part -match 'Q') {
  Case 'Q review 3 T10: 2,000 files of a fence duplicated'
  Pf fence create --title Many --rect '420,440,660,300' | Out-Null
  Pf rule add --name many --ext dat --to Many | Out-Null; Start-Sleep -Seconds 1
  $kb = [byte[]](1..1024 | ForEach-Object { 65 })
  foreach ($k in 1..2000) { [IO.File]::WriteAllBytes((Join-Path $PfDesk ('q{0:D4} 多.dat' -f $k)), $kb) }
  $t = [Diagnostics.Stopwatch]::StartNew(); while (@(SfNames 'Many').Count -lt 2000 -and $t.ElapsedMilliseconds -lt 60000) { Start-Sleep -Milliseconds 800 }
  ParkMouse; Start-Sleep -Seconds 6
  $p = CellPt 'Many' 0; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 400
  Chord 0x11 0x41; Start-Sleep -Milliseconds 1500
  Chord 0x11 0x43; Start-Sleep -Milliseconds 3000
  $n0 = @(Get-Content (PfLogPath) -Encoding UTF8).Count
  Chord 0x11 0x56
  # The undo step is noted when the UI thread has gone through what the shell reported of the paste.
  $t = [Diagnostics.Stopwatch]::StartNew(); $noted = $false
  while (-not $noted -and $t.ElapsedMilliseconds -lt 180000) { Start-Sleep -Seconds 1; $noted = [bool](@(Get-Content (PfLogPath) -Encoding UTF8 | Select-Object -Skip $n0) -match 'paste: the copies the shell made') }
  Start-Sleep -Seconds 3
  $new = @(Get-Content (PfLogPath) -Encoding UTF8 | Select-Object -Skip $n0)
  $at = { param($line) [DateTimeOffset]::Parse(($line -split '\s+')[0]) }
  $a = @($new | Where-Object { $_ -match ' pasted duplicates' })[0]; $b = @($new | Where-Object { $_ -match 'paste: the copies the shell made' })[0]
  $endMs = if ($a -and $b) { [int]((& $at $b) - (& $at $a)).TotalMilliseconds } else { -1 }
  $slow = @($new | ForEach-Object { if ($_ -match 'slow (message|command) ms=([0-9.]+)') { [double]$Matches[2] } })
  $max = if ($slow.Count) { [int](($slow | Measure-Object -Maximum).Maximum) } else { 0 }
  $copies = SfCount ' - Copy'
  Check 'Q1 the copies are taken up without holding the fences: 0.5 s at most after the copy ends, no message of a second' ($copies -eq 2000 -and $endMs -ge 0 -and $endMs -le 500 -and $max -lt 1000) "copies: $copies; from the end of the copy to the undo step: $endMs ms; longest message of the UI thread during the paste: $max ms"
  Pf fence delete Many | Out-Null
  Get-ChildItem -LiteralPath $PfDesk -Filter '*.dat' | Remove-Item -Force -ErrorAction SilentlyContinue
}

if ($Part -match 'R') {
  Case 'R perf-02: F2 does not hold the UI thread for the name box''s frame'
  # Whatever icon the parts before left first in the fence.
  $p = ItemAt 'Files' (@(SfNames 'Files')[0])
  $n0 = @(Get-Content (PfLogPath) -Encoding UTF8).Count
  $opened = 0
  foreach ($k in 1..5) {
    [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 700
    [G]::Press(0x71); if ((SfWaitRename 1500) -ne [IntPtr]::Zero) { $opened++ }
    Start-Sleep -Milliseconds 400; SfEsc; Start-Sleep -Milliseconds 300
  }
  $held = @(Get-Content (PfLogPath) -Encoding UTF8 | Select-Object -Skip $n0 | ForEach-Object { if ($_ -match 'slow command ms=([0-9.]+) command="RenameItem"') { [double]$Matches[1] } })
  $max = if ($held.Count) { [math]::Round(($held | Measure-Object -Maximum).Maximum, 1) } else { 0 }
  Check 'R1 the name box opens five times and opening it never holds the UI thread 25 ms' ($opened -eq 5 -and $max -lt 25) "name boxes: $opened of 5; the command that opens it, when logged as slow (4 ms or more): $($held -join ', ') ms"
  DeskClick | Out-Null
}

if ($Part -match 'S') {
  Case 'S motion-05: three files pasted into another fence go straight into it'
  foreach ($k in 1..3) { DeskFile "s$k 复制.txt" | Out-Null }
  Start-Sleep -Seconds 2
  SfMk 'Src' '1100,80,400,200' '^s\d 复制'
  Pf fence create --title Dst --rect '1100,440,400,300' | Out-Null
  ParkMouse; Start-Sleep -Seconds 2
  $p = CellPt 'Src' 0; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 400
  Chord 0x11 0x41; Start-Sleep -Milliseconds 400
  Chord 0x11 0x43; Start-Sleep -Milliseconds 500
  $d = (FenceGet 'Dst').windowRect; [G]::Click([int]($d.x + $d.w - 40), [int]($d.y + $d.h - 40)); Start-Sleep -Milliseconds 600
  $n0 = @(Get-Content (PfLogPath) -Encoding UTF8).Count
  Chord 0x11 0x56
  Start-Sleep -Milliseconds 2500
  $new = @(Get-Content (PfLogPath) -Encoding UTF8 | Select-Object -Skip $n0)
  $inbox = @($new | Where-Object { $_ -match 'desktop item routed' -and $_ -match 'inbox=true' }).Count
  $straight = @($new | Where-Object { $_ -match 'goes straight to the fence' }).Count
  $inDst = @(SfNames 'Dst').Count
  Check 'S1 the three copies are put into the pasted fence at once, none into 「桌面」 first' ($inDst -eq 3 -and $inbox -eq 0 -and $straight -eq 3) "icons in the pasted fence: $inDst; copies filed into 「桌面」 first: $inbox; put straight into the fence: $straight"
  Pf fence delete Dst | Out-Null
  Pf fence delete Src | Out-Null
  Get-ChildItem -LiteralPath $PfDesk -Filter 's? 复制*' | Remove-Item -Force -ErrorAction SilentlyContinue
  DeskClick | Out-Null
}

if ($Part -match 'X') {
  Case 'X after an undo handed to Windows, the next file operation gives the keyboard back to its fence'
  # Explorer makes a hidden progress window for the undo and it comes to the front for a moment. Taken
  # for "the window in front", it was gone at the next file operation: that one's own hidden progress
  # window then looked further (the operation's owner, the desktop) for where the keyboard goes.
  $xs = "$PfRun\xsrc"; New-Item -ItemType Directory -Force $xs | Out-Null
  foreach ($k in 1, 2) { Set-Content -LiteralPath "$xs\x$k 外来.txt" -Value 'x' -Encoding ASCII }
  Pf fence create --title Give --rect '1100,440,400,300' | Out-Null; Start-Sleep -Seconds 2
  function XClip($path) {
    $d = New-Object Windows.Forms.DataObject
    $list = New-Object Collections.Specialized.StringCollection; $list.Add($path) | Out-Null
    $d.SetFileDropList($list)
    $d.SetData('Preferred DropEffect', (New-Object IO.MemoryStream (, [byte[]]@(5, 0, 0, 0))))
    [Windows.Forms.Clipboard]::SetDataObject($d, $true)
  }
  $g = (FenceGet 'Give').windowRect; $blank = @([int]($g.x + $g.w - 40), [int]($g.y + $g.h - 40))
  XClip "$xs\x1 外来.txt"
  [G]::Click($blank[0], $blank[1]); Start-Sleep -Milliseconds 600
  Chord 0x11 0x56
  $t = [Diagnostics.Stopwatch]::StartNew(); while (-not (Test-Path -LiteralPath (Join-Path $PfDesk 'x1 外来.txt')) -and $t.ElapsedMilliseconds -lt 8000) { Start-Sleep -Milliseconds 100 }
  Start-Sleep -Milliseconds 1500
  Chord 0x11 0x5A
  $t = [Diagnostics.Stopwatch]::StartNew(); while ((Test-Path -LiteralPath (Join-Path $PfDesk 'x1 外来.txt')) -and $t.ElapsedMilliseconds -lt 20000) { Start-Sleep -Milliseconds 200 }
  $undone = -not (Test-Path -LiteralPath (Join-Path $PfDesk 'x1 外来.txt'))
  Start-Sleep -Seconds 3
  $fg = Fg
  XClip "$xs\x2 外来.txt"
  $n0 = @(Get-Content (PfLogPath) -Encoding UTF8).Count
  Chord 0x11 0x56
  $t = [Diagnostics.Stopwatch]::StartNew(); while (-not (Test-Path -LiteralPath (Join-Path $PfDesk 'x2 外来.txt')) -and $t.ElapsedMilliseconds -lt 8000) { Start-Sleep -Milliseconds 100 }
  Start-Sleep -Milliseconds 1500
  $line = @(Get-Content (PfLogPath) -Encoding UTF8 | Select-Object -Skip $n0 | Where-Object { $_ -match "a file operation's progress window came to the front" })[0]
  $to = if ("$line" -match 'to=(Some\(\d\)|None)') { $Matches[1] } else { 'no line' }
  $after = Fg
  Check 'X1 the keyboard goes back to the window that was in front, the fence' ($undone -and $to -eq 'Some(0)' -and $after -match "^PecoFence\.Fence 'Give'") "the first paste undone by Windows: $undone; in front before the second paste: $fg; the hidden progress window gave the foreground to candidate $to (0 the window in front before, 1 the operation's owner, 2 the desktop); in front after: $after"
  Pf fence delete Give | Out-Null
  Get-ChildItem -LiteralPath $PfDesk -Filter 'x? 外来*' | Remove-Item -Force -ErrorAction SilentlyContinue
  DeskClick | Out-Null
}

if ($Part -match 'P') {
  Case 'P fileops-13 how soon a pasted copy is put into the fence'
  $n = @(SfNames 'Files' | Where-Object { $_ -match '^f13' })[0]
  $p = ItemAt 'Files' $n
  $n0 = @(Get-Content (PfLogPath) -Encoding UTF8).Count
  foreach ($k in 1..7) {
    [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 300
    [G]::KeyDown(0x11); [G]::Press(0x43); [G]::KeyUp(0x11); Start-Sleep -Milliseconds 300
    [G]::KeyDown(0x11); [G]::Press(0x56); [G]::KeyUp(0x11); Start-Sleep -Milliseconds 1800
  }
  $log = @(Get-Content (PfLogPath) -Encoding UTF8); $new = @($log[$n0..($log.Count - 1)])
  $ms = @(); $t0 = $null
  foreach ($l in $new) {
    if ($l -match '^(\S+Z)\s.*paste copies files within their folder') { $t0 = [DateTimeOffset]::Parse($Matches[1]) }
    elseif ($t0 -and $l -match '^(\S+Z)\s.*desktop change batch') { $ms += [int]([DateTimeOffset]::Parse($Matches[1]) - $t0).TotalMilliseconds; $t0 = $null }
  }
  # The first paste of a run pays for Windows' progress window once: the six after it count.
  $rest = @($ms | Select-Object -Skip 1 | Sort-Object)
  $median = if ($rest.Count) { $rest[[int](($rest.Count - 1) / 2)] } else { -1 }
  Check 'P1 the copy is put into the fence within 75 ms of Ctrl+V (median of six pastes)' ($rest.Count -ge 5 -and $median -ge 0 -and $median -le 75) "ms from Ctrl+V to the fence taking the new file: first paste $($ms | Select-Object -First 1), then $($rest -join ', '); median $median"
  Get-ChildItem -LiteralPath $PfDesk -Filter '* - Copy*' | Remove-Item -Force -ErrorAction SilentlyContinue
}

if ($Part -match 'U') {
  Case 'U fileops-20 Ctrl+Z after a paste'
  Clear-RecycleBin -Force -ErrorAction SilentlyContinue
  foreach ($k in 1..3) { DeskFile "z$k 粘贴.txt" | Out-Null }
  Start-Sleep -Seconds 2
  SfMk 'Undo' '1100,440,340,200' '^z\d 粘贴'
  ParkMouse; Start-Sleep -Seconds 2
  # A step Windows keeps (a delete), then the paste.
  $p = ItemAt 'Undo' (@(SfNames 'Undo' | Where-Object { $_ -match '^z1' })[0])
  [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 400; [G]::Press(0x2E); Start-Sleep -Seconds 2
  $deleted = -not (Test-Path -LiteralPath (Join-Path $PfDesk 'z1 粘贴.txt'))
  $p = ItemAt 'Undo' (@(SfNames 'Undo' | Where-Object { $_ -match '^z2' })[0])
  [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 400
  # Chord holds Ctrl as a person does: when the desktop was in front a moment ago, the first
  # Ctrl+V is PecoFence's shortcut for the desktop, and it sends the V on to the fence.
  Chord 0x11 0x43; Start-Sleep -Milliseconds 400
  Chord 0x11 0x56
  $t = [Diagnostics.Stopwatch]::StartNew(); while ((SfCount '^z2.* - Copy') -eq 0 -and $t.ElapsedMilliseconds -lt 8000) { Start-Sleep -Milliseconds 100 }
  $made = SfCount '^z2.* - Copy'
  Start-Sleep -Milliseconds 1200
  Chord 0x11 0x5A
  $t = [Diagnostics.Stopwatch]::StartNew(); while ((SfCount '^z2.* - Copy') -gt 0 -and $t.ElapsedMilliseconds -lt 8000) { Start-Sleep -Milliseconds 50 }
  $ms = [int]$t.ElapsedMilliseconds; $left = SfCount '^z2.* - Copy'
  Start-Sleep -Milliseconds 800
  $inBin = 0
  foreach ($i in @(Get-ChildItem -LiteralPath (RecycleDir) -Filter '$I*' -Force -ErrorAction SilentlyContinue)) {
    if ([Text.Encoding]::Unicode.GetString([IO.File]::ReadAllBytes($i.FullName)) -match 'z2 粘贴 - Copy') { $inBin++ }
  }
  Check 'U1 Ctrl+Z after a paste: the copy is gone within 1.5 s and is in the Recycle Bin' ($made -eq 1 -and $left -eq 0 -and $ms -le 1500 -and $inBin -eq 1) "copies made: $made; left: $left, $ms ms after Ctrl+Z; in the Recycle Bin: $inBin"
  # Windows' list holds no record of the paste: its newest one is the delete before it.
  Chord 0x11 0x5A
  $t = [Diagnostics.Stopwatch]::StartNew(); while (-not (Test-Path -LiteralPath (Join-Path $PfDesk 'z1 粘贴.txt')) -and $t.ElapsedMilliseconds -lt 10000) { Start-Sleep -Milliseconds 100 }
  Check 'U2 the next Ctrl+Z brings back the file deleted before the paste' ($deleted -and (Test-Path -LiteralPath (Join-Path $PfDesk 'z1 粘贴.txt'))) "deleted before the paste: $deleted; back: $(Test-Path -LiteralPath (Join-Path $PfDesk 'z1 粘贴.txt')) after $([int]$t.ElapsedMilliseconds) ms; z2 and z3 there: $(SfCount '^z[23] 粘贴\.txt$')"
  Pf fence delete Undo | Out-Null
  Clear-RecycleBin -Force -ErrorAction SilentlyContinue
}

if ($Part -match 'V') {
  Case 'V review R1: Ctrl+Z after a paste takes back only what the paste made'
  Clear-RecycleBin -Force -ErrorAction SilentlyContinue
  $vd = Join-Path $PfDesk 'v 资料'; New-Item -ItemType Directory -Force $vd | Out-Null
  $bytes = [byte[]](1..1024 | ForEach-Object { 65 })
  foreach ($k in 1..3000) { [IO.File]::WriteAllBytes("$vd\f$k.bin", $bytes) }
  Start-Sleep -Seconds 2
  SfMk 'Dup' '1100,440,340,200' '^v 资料$'
  ParkMouse; Start-Sleep -Seconds 2
  $p = ItemAt 'Dup' 'v 资料'
  [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 400
  Chord 0x11 0x43; Start-Sleep -Milliseconds 400
  $n0 = @(Get-Content (PfLogPath) -Encoding UTF8).Count
  Chord 0x11 0x56
  Start-Sleep -Milliseconds 600
  # Another program puts a file with a like name into the folder while the copy still runs.
  $other = Join-Path $PfDesk 'v 资料 备注.txt'; Set-Content -LiteralPath $other -Value 'not a copy' -Encoding ASCII
  $running = -not (@(Get-Content (PfLogPath) -Encoding UTF8 | Select-Object -Skip $n0) -match 'pasted duplicates')
  $t = [Diagnostics.Stopwatch]::StartNew()
  while (-not (@(Get-Content (PfLogPath) -Encoding UTF8 | Select-Object -Skip $n0) -match 'pasted duplicates') -and $t.ElapsedMilliseconds -lt 90000) { Start-Sleep -Milliseconds 300 }
  $made = SfCount '^v 资料 - Copy'
  Start-Sleep -Milliseconds 1500
  # What the paste left selected (review 2, S6): Ctrl+C puts the selected icons on the clipboard.
  [Windows.Forms.Clipboard]::Clear(); Chord 0x11 0x43; Start-Sleep -Milliseconds 800
  $sel = (@(ClipFiles) | ForEach-Object { Split-Path $_ -Leaf } | Sort-Object) -join ' | '
  $r = (FenceGet 'Dup').windowRect; [G]::Click([int]($r.x + $r.w - 30), [int]($r.y + $r.h - 30)); Start-Sleep -Milliseconds 400
  Chord 0x11 0x5A
  $t = [Diagnostics.Stopwatch]::StartNew(); while ((SfCount '^v 资料 - Copy') -gt 0 -and $t.ElapsedMilliseconds -lt 60000) { Start-Sleep -Milliseconds 300 }
  Start-Sleep -Seconds 2
  Check 'V1 a file another program made beside the copy while the paste ran stays; the copy goes' ($running -and $made -eq 1 -and (SfCount '^v 资料 - Copy') -eq 0 -and (Test-Path -LiteralPath $other)) "the paste still ran when the other file was written: $running; copies made: $made, left: $(SfCount '^v 资料 - Copy'); the other program's file is there: $(Test-Path -LiteralPath $other); the original is there: $(Test-Path -LiteralPath $vd)"
  Check 'V2 the paste left its copy selected, and not the file the other program made' ($sel -eq 'v 资料 - Copy') "selected after the paste: [$sel]"
  Pf fence delete Dup | Out-Null
  Remove-Item -LiteralPath $vd -Recurse -Force -ErrorAction SilentlyContinue
  Get-ChildItem -LiteralPath $PfDesk -Filter 'v 资料*' | Remove-Item -Recurse -Force -ErrorAction SilentlyContinue
  Clear-RecycleBin -Force -ErrorAction SilentlyContinue
}

if ($Part -match 'W') {
  Case 'W review R1b: Ctrl+Z after a paste never deletes for good'
  # 「不将文件移到回收站」 for the drive, as a user can set it: read when a program first uses the bin.
  PfQuit
  $bb = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\BitBucket\Volume'
  $was = @{}
  foreach ($k in @(Get-ChildItem $bb -ErrorAction SilentlyContinue)) {
    $was[$k.PSPath] = (Get-ItemProperty $k.PSPath -ErrorAction SilentlyContinue).NukeOnDelete
    Set-ItemProperty $k.PSPath -Name NukeOnDelete -Value 1 -Type DWord
  }
  DeskFile 'w1 留下.txt' | Out-Null
  PfStart -Script @('sleep 3600000') -Lang 'zh-CN'
  Start-Sleep -Seconds 4
  SfMk 'Nuke' '1100,440,340,200' '^w1 留下'
  ParkMouse; Start-Sleep -Seconds 2
  $p = ItemAt 'Nuke' (@(SfNames 'Nuke' | Where-Object { $_ -match '^w1' })[0])
  [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 400
  Chord 0x11 0x43; Start-Sleep -Milliseconds 400
  Chord 0x11 0x56
  $t = [Diagnostics.Stopwatch]::StartNew(); while ((SfCount '^w1.* - Copy') -eq 0 -and $t.ElapsedMilliseconds -lt 8000) { Start-Sleep -Milliseconds 100 }
  $made = SfCount '^w1.* - Copy'
  Start-Sleep -Milliseconds 1200
  ClearPfNotices
  $n0 = @(Get-Content (PfLogPath) -Encoding UTF8).Count
  Chord 0x11 0x5A
  $toast = ToastOcr 'PecoFence' 8
  Start-Sleep -Seconds 2
  $left = SfCount '^w1.* - Copy'
  $said = [bool](@(Get-Content (PfLogPath) -Encoding UTF8 | Select-Object -Skip $n0) -match 'could not go to the Recycle Bin and was left')
  Check 'W1 with the Recycle Bin switched off for the drive the copy stays where it is, and a notice says so' ($made -eq 1 -and $left -eq 1 -and $said -and "$toast" -match 'PecoFence') "bin switched off for $($was.Count) volume(s); copies made: $made, left after Ctrl+Z: $left; the log says it was left: $said; notice: [$toast]"
  foreach ($k in $was.Keys) { if ($null -eq $was[$k]) { Remove-ItemProperty $k -Name NukeOnDelete -ErrorAction SilentlyContinue } else { Set-ItemProperty $k -Name NukeOnDelete -Value $was[$k] -Type DWord } }
  ClearPfNotices
  Pf fence delete Nuke | Out-Null
  Get-ChildItem -LiteralPath $PfDesk -Filter 'w1 *' | Remove-Item -Force -ErrorAction SilentlyContinue
  # A copied folder larger than the Recycle Bin (review 2, S4): the bin's size for the drive set to 1 MB,
  # the folder holds 3 MB. Its own entry says 0 bytes, and the copy was deleted for good.
  PfQuit
  $cap = @{}
  foreach ($k in @(Get-ChildItem $bb -ErrorAction SilentlyContinue)) {
    $cap[$k.PSPath] = (Get-ItemProperty $k.PSPath -ErrorAction SilentlyContinue).MaxCapacity
    Set-ItemProperty $k.PSPath -Name MaxCapacity -Value 1 -Type DWord
  }
  $wd = Join-Path $PfDesk 'w2 大文件夹'; New-Item -ItemType Directory -Force $wd | Out-Null
  $mb = New-Object byte[] (1024 * 1024)
  foreach ($k in 1..3) { [IO.File]::WriteAllBytes("$wd\big$k.bin", $mb) }
  PfStart -Script @('sleep 3600000') -Lang 'zh-CN'
  Start-Sleep -Seconds 4
  SfMk 'Nuke2' '1100,440,340,200' '^w2 大文件夹$'
  ParkMouse; Start-Sleep -Seconds 2
  $p = ItemAt 'Nuke2' 'w2 大文件夹'
  [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 400
  Chord 0x11 0x43; Start-Sleep -Milliseconds 400
  Chord 0x11 0x56
  $wc = Join-Path $PfDesk 'w2 大文件夹 - Copy'
  $t = [Diagnostics.Stopwatch]::StartNew(); while (@(Get-ChildItem -LiteralPath $wc -ErrorAction SilentlyContinue).Count -lt 3 -and $t.ElapsedMilliseconds -lt 15000) { Start-Sleep -Milliseconds 200 }
  $made = @(Get-ChildItem -LiteralPath $wc -ErrorAction SilentlyContinue).Count
  Start-Sleep -Milliseconds 1500
  ClearPfNotices
  $n0 = @(Get-Content (PfLogPath) -Encoding UTF8).Count
  Chord 0x11 0x5A
  Start-Sleep -Seconds 5
  $left = @(Get-ChildItem -LiteralPath $wc -ErrorAction SilentlyContinue).Count
  $said = [bool](@(Get-Content (PfLogPath) -Encoding UTF8 | Select-Object -Skip $n0) -match 'could not go to the Recycle Bin and was left')
  $inBin = 0
  foreach ($i in @(Get-ChildItem -LiteralPath (RecycleDir) -Filter '$I*' -Force -ErrorAction SilentlyContinue)) {
    if ([Text.Encoding]::Unicode.GetString([IO.File]::ReadAllBytes($i.FullName)) -match 'w2 大文件夹 - Copy') { $inBin++ }
  }
  Check 'W2 a copied folder larger than the Recycle Bin stays where it is after Ctrl+Z, and the log says so' ($made -eq 3 -and $left -eq 3 -and $said) "bin set to 1 MB for $($cap.Count) volume(s); files in the copy: $made, after Ctrl+Z: $left; in the Recycle Bin: $inBin; the log says it was left: $said"
  foreach ($k in $cap.Keys) { if ($null -eq $cap[$k]) { Remove-ItemProperty $k -Name MaxCapacity -ErrorAction SilentlyContinue } else { Set-ItemProperty $k -Name MaxCapacity -Value $cap[$k] -Type DWord } }
  ClearPfNotices
  Pf fence delete Nuke2 | Out-Null
  Get-ChildItem -LiteralPath $PfDesk -Filter 'w2 *' | Remove-Item -Recurse -Force -ErrorAction SilentlyContinue
  Clear-RecycleBin -Force -ErrorAction SilentlyContinue
}

if ($Part -match 'F') {
  Case 'F fileops-18 an Enter that changes the extension'
  PfQuit
  $extWas = [SfShell]::ShowExt()
  [SfShell]::SetShowExt($true); Start-Sleep -Seconds 2
  foreach ($k in 1..3) { DeskFile "e$k 文档.txt" | Out-Null }
  PfStart -Script @('sleep 3600000') -Lang 'zh-CN'
  Start-Sleep -Seconds 4
  ClearPfNotices
  SfMk 'Ext' '420,440,500,240' '^e\d 文档'
  ParkMouse; Start-Sleep -Seconds 3
  $E = FenceGet 'Ext'
  $p = ItemAt 'Ext' 'e1 文档.txt'
  [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 500; ParkMouse
  RecStart 'fileops-18' -X $E.windowRect.x -Y $E.windowRect.y -W $E.windowRect.w -H $E.windowRect.h -Fps 20
  Start-Sleep -Milliseconds 300
  RecMark '按 F2，把名称改成 e1 文档.pdf'
  [G]::Press(0x71); SfWaitRename 2000 | Out-Null; Start-Sleep -Milliseconds 300
  [G]::KeyDown(0x11); [G]::Press(0x41); [G]::KeyUp(0x11); Start-Sleep -Milliseconds 100
  [G]::Type('e1 文档.pdf'); Start-Sleep -Milliseconds 800
  RecMark '按 Enter'
  [G]::Press(0x0D); Start-Sleep -Milliseconds 2200
  $open = (SfRenameWin) -ne [IntPtr]::Zero
  $still = Test-Path -LiteralPath (Join-Path $PfDesk 'e1 文档.txt')
  RecStop
  Check 'F1 the first Enter keeps the name box open and the file as it is' ($open -and $still) "box open: $open; e1 文档.txt still there: $still"
  if ($open) { [G]::Press(0x0D); Start-Sleep -Milliseconds 1500 }
  Check 'F2 a second Enter renames it' ((Test-Path -LiteralPath (Join-Path $PfDesk 'e1 文档.pdf')) -and (SfRenameWin) -eq [IntPtr]::Zero) "e1 文档.pdf there: $(Test-Path -LiteralPath (Join-Path $PfDesk 'e1 文档.pdf'))"
  # The same extension in another name: no question.
  $p = ItemAt 'Ext' 'e2 文档.txt'
  [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 500; [G]::Press(0x71); SfWaitRename 2000 | Out-Null; Start-Sleep -Milliseconds 300
  [G]::Type('e2 新名'); Start-Sleep -Milliseconds 200; [G]::Press(0x0D); Start-Sleep -Milliseconds 1500
  Check 'F3 a new name with the old extension is taken at the first Enter' (Test-Path -LiteralPath (Join-Path $PfDesk 'e2 新名.txt')) "e2 新名.txt there: $(Test-Path -LiteralPath (Join-Path $PfDesk 'e2 新名.txt'))"
  # A click elsewhere is no confirmation (review R13): the box comes back with the name and the reason,
  # one Enter there takes the name; a second click elsewhere gives the name up.
  SfEsc
  $p = ItemAt 'Ext' 'e3 文档.txt'; $q = ItemAt 'Ext' 'e1 文档.pdf'
  [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 500; [G]::Press(0x71); SfWaitRename 2000 | Out-Null; Start-Sleep -Milliseconds 300
  Chord 0x11 0x41; Start-Sleep -Milliseconds 100
  [G]::Type('e3 文档.md'); Start-Sleep -Milliseconds 400
  [G]::Click($q[0], $q[1]); Start-Sleep -Milliseconds 1800
  $text = SfBoxText
  $kept = (Test-Path -LiteralPath (Join-Path $PfDesk 'e3 文档.txt')) -and -not (Test-Path -LiteralPath (Join-Path $PfDesk 'e3 文档.md'))
  Check 'F4 a changed extension and a click elsewhere: the file keeps its extension and the name box is back with the name' ($text -eq 'e3 文档.md' -and $kept) "box text [$text]; e3 文档.txt kept: $kept"
  if ($null -ne $text) { [G]::Press(0x0D); Start-Sleep -Milliseconds 1500 }
  Check 'F5 one Enter in the box that came back takes the name' ((Test-Path -LiteralPath (Join-Path $PfDesk 'e3 文档.md')) -and (SfRenameWin) -eq [IntPtr]::Zero) "e3 文档.md there: $(Test-Path -LiteralPath (Join-Path $PfDesk 'e3 文档.md'))"
  SfEsc; ClearPfNotices
  $p = ItemAt 'Ext' 'e2 新名.txt'; $q = ItemAt 'Ext' 'e1 文档.pdf'
  [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 500; [G]::Press(0x71); SfWaitRename 2000 | Out-Null; Start-Sleep -Milliseconds 300
  Chord 0x11 0x41; Start-Sleep -Milliseconds 100
  [G]::Type('e2 新名.md'); Start-Sleep -Milliseconds 400
  [G]::Press(0x0D); Start-Sleep -Milliseconds 800
  [G]::Click($q[0], $q[1]); Start-Sleep -Milliseconds 1800
  $text = SfBoxText
  [G]::Click($q[0], $q[1]); Start-Sleep -Milliseconds 1800
  $open = (SfRenameWin) -ne [IntPtr]::Zero
  $kept = (Test-Path -LiteralPath (Join-Path $PfDesk 'e2 新名.txt')) -and -not (Test-Path -LiteralPath (Join-Path $PfDesk 'e2 新名.md'))
  Check 'F6 Enter once, then two clicks elsewhere: the box came back once, then the name was given up and the file keeps its extension' ($text -eq 'e2 新名.md' -and -not $open -and $kept) "box text after the first click [$text]; box open after the second: $open; e2 新名.txt kept: $kept"
  ClearPfNotices
  SfEsc
  PfQuit
  [SfShell]::SetShowExt($extWas)
}
[Anim]::Set($AnimWas)
SfClean
