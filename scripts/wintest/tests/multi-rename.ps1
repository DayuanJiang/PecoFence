# F2 and 重命名 on several selected icons (feedback #392): one name box names all of them, with the
# numbers File Explorer gives. What File Explorer does was measured on Server 2025 on 2026-12-22 in
# a folder window: the icon with the focus comes first and the numbers go on through the view and
# around to its start; each file keeps its extension; two files of one kind: every name is numbered
# from (1); else each takes the plain name and the second of a name is (2); a taken number is passed
# over; "name (7)" counts on from 7; one Ctrl+Z takes all of them back. Before this change F2 named
# the one icon with the focus and the menu of several icons had no 重命名.
#   --var Part=A  icons of a fence, a folder fence, 「桌面」 arranged like the desktop (default)
#   --var Scale=150  the same in a session at 150 % (under tests/free-placement.sh)
#   --var Part=P  icons of the desktop and of the public desktop together (manual: before it
#                 uac.sh admin-on <box>, and as Administrator mr-3.txt and mr-4.txt written into
#                 C:\Users\Public\Desktop with their own names as text; uac.sh admin-off after)

if (-not $Part) { $Part = 'A' }
if (-not $Scale) { $Scale = 100 }
$ScaleBy = [int]$Scale / 100
function S($v) { return [int][Math]::Round($v * $ScaleBy) }
if ($Scale -ne 100) {
  Case "the desktop at $Scale %"
  Set-Content C:\pf\resize-want.txt "$(S 1600)x$(S 900)@$Scale" -Encoding ASCII
  for ($k = 0; $k -lt 150 -and (Test-Path C:\pf\resize-want.txt); $k++) { Start-Sleep -Seconds 1 }
  Start-Sleep -Seconds 5
  Check "the session is at $Scale %" ([Windows.Forms.Screen]::PrimaryScreen.Bounds.Width -eq (S 1600)) "$([Windows.Forms.Screen]::PrimaryScreen.Bounds)"
}
function ScaleBack() {
  if ($Scale -eq 100) { return }
  Set-Content C:\pf\resize-want.txt '1600x900' -Encoding ASCII
  for ($k = 0; $k -lt 150 -and (Test-Path C:\pf\resize-want.txt); $k++) { Start-Sleep -Seconds 1 }
}
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class MrExt {
  [DllImport("shell32.dll")] static extern void SHGetSetSettings(IntPtr p, uint mask, bool set);
  // Explorer's "file name extensions", with the notices File Explorer sends.
  public static void Show(bool show) { IntPtr p = Marshal.AllocHGlobal(64); for (int i = 0; i < 64; i++) Marshal.WriteByte(p, i, 0); SHGetSetSettings(p, 2, false); uint f = (uint)Marshal.ReadInt32(p); f = show ? (f | 2) : (f & ~2u); Marshal.WriteInt32(p, (int)f); SHGetSetSettings(p, 2, true); Marshal.FreeHGlobal(p); }
}
'@
# A file, a folder (name ends in \) or a shortcut that remembers the name it was made with.
function MrMake($dir, [string[]]$names) {
  foreach ($n in $names) {
    $p = Join-Path $dir $n.TrimEnd('\')
    if ($n -match '\\$') { New-Item -ItemType Directory -Force $p | Out-Null; [IO.File]::WriteAllText("$p\was.txt", $n) }
    elseif ($n -match '\.lnk$') { Copy-Item "$PfRun\mr.lnk" $p; $script:MrLnk = $n }
    else { [IO.File]::WriteAllText($p, $n) }
  }
}
# "was=is" of every file of the set, sorted: what each one is called now.
function MrText($p) {
  # Open for others to rename meanwhile; a picture may be open for its thumbnail at that moment.
  for ($k = 0; $k -lt 20; $k++) {
    try { $fs = [IO.File]::Open($p, 'Open', 'Read', 'ReadWrite, Delete'); try { return (New-Object IO.StreamReader($fs)).ReadToEnd() } finally { $fs.Close() } } catch { Start-Sleep -Milliseconds 100 }
  }
  return "unread: $($Error[0])"
}
function MrNow($dir) {
  $o = foreach ($f in (Get-ChildItem -LiteralPath $dir | Where-Object { $_.Name -ne 'desktop.ini' })) {
    if ($f.PSIsContainer) { $w = (MrText "$($f.FullName)\was.txt").TrimEnd('\') }
    elseif ($f.Extension -eq '.lnk') { $w = $script:MrLnk }
    else { $w = MrText $f.FullName }
    "$w=$($f.Name)"
  }
  return ((@($o) | Sort-Object) -join '; ')
}
function MrWait($dir, $want, $sec = 6) {
  $want = (($want -split '; ') | Sort-Object) -join '; '
  for ($k = 0; $k -lt $sec * 5; $k++) { $now = MrNow $dir; if ($now -ceq $want) { return $now }; Start-Sleep -Milliseconds 200 }
  return $now
}
function MrSorted($s) { return ((($s -split '; ') | Sort-Object) -join '; ') }
function MrBox($sec = 3) { return ((WaitWin 'PecoFence.Rename' $sec) -ne [IntPtr]::Zero) }
function MrNoBox($sec = 3) { return (WaitGoneWin 'PecoFence.Rename' $sec) }
# The name an item shows, which ItemPt wants (the extension may be hidden).
function MrName($fence, $file) { return "$((@(PfJson item list --fence $fence) | Where-Object { $_ -and $_.fileName -eq $file } | Select-Object -First 1).name)" }
# Where the icon of a file is in a fence sorted by name (ItemPt, at any scale).
function MrPt($fence, $file) {
  $f = PfJson fence get $fence; if ($f.fence) { $f = $f.fence }
  $i = [array]::IndexOf(@(NameOrder (PfJson item list --fence $fence) | ForEach-Object { $_.fileName }), $file)
  if ($i -lt 0) { return $null }
  $wr = $f.windowRect
  $cols = if ($f.fit -and $f.fit.columns) { [int]$f.fit.columns } else { [Math]::Max(1, [Math]::Floor($wr.w / (S 80))) }
  $pitch = $wr.w / $cols
  return @([int]($wr.x + ($i % $cols) * $pitch + $pitch / 2), [int]($wr.y + (S 44) + [Math]::Floor($i / $cols) * (S 96) + (S 32)))
}
# Selects the icons with the mouse, Ctrl held from the second on: the last one has the focus.
function MrSelect($fence, [string[]]$names) {
  $first = $true
  foreach ($n in $names) {
    $p = MrPt $fence $n
    if (-not $p) { Log "no point for '$n'"; continue }
    if ($first) { [G]::Click($p[0], $p[1]); $first = $false } else { [G]::KeyDown(0x11); Start-Sleep -Milliseconds 60; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 60; [G]::KeyUp(0x11) }
    Start-Sleep -Milliseconds 700
  }
}
function MrInFence($fence) { return ((@(PfJson item list --fence $fence) | Where-Object { $_ } | ForEach-Object { $_.fileName } | Sort-Object) -join '; ') }
# One round: files in $dir, all but the last clicked and then the last (it has the focus), F2 (or
# the menu's 重命名 on the last), the typed name, Enter; then Ctrl+Z.
function MrRound($what, $fence, $dir, [string[]]$pick, $typed, $want, [switch]$Menu, [switch]$ClickAway) {
  trap { PfTrap $_; continue }
  $before = MrNow $dir
  MrSelect $fence $pick
  if ($Menu) {
    $p = MrPt $fence $pick[-1]; [G]::RClick($p[0], $p[1]); $m = MenuWin 8
    Check "$($what): the menu of several icons has 重命名" ((MenuTexts $m) -match 'Rename|重命名') (MenuTexts $m)
    MenuPick '^(Rename|重命名)' $m | Out-Null
  } else { [G]::Press(0x71) }
  $box = MrBox
  Start-Sleep -Milliseconds 300
  [G]::Type($typed); Start-Sleep -Milliseconds 300
  if ($ClickAway) { [G]::Click($MrAway[0], $MrAway[1]) } else { [G]::Press(0x0D) }
  $now = MrWait $dir $want
  Check "$($what): one name for all, numbered as File Explorer does" ($box -and $now -ceq (MrSorted $want)) "box=$box; $now; wanted $(MrSorted $want)"
  $gone = MrNoBox
  Start-Sleep -Milliseconds 700
  $in = MrInFence $fence
  $names = ((Get-ChildItem -LiteralPath $dir | Where-Object { $_.Name -ne 'desktop.ini' } | ForEach-Object { $_.Name } | Sort-Object) -join '; ')
  if ($dir -ne $PfDesk) { Check "$($what): the fence shows the new names" ($in -ceq $names) "fence: $in; folder: $names" }
  if ($ClickAway) { MrSelect $fence @((@($want -split '; ')[0] -split '=')[1]) }
  if (-not $ClickAway) {
    # What Ctrl+C takes is what is selected.
    [Windows.Forms.Clipboard]::Clear(); Chord 0x11 0x43; Start-Sleep -Milliseconds 600
    $sel = @(ClipFiles | ForEach-Object { Split-Path -Leaf $_ } | Sort-Object) -join '; '
    $is = @(($want -split '; ') | Where-Object { $pick -contains ($_ -split '=')[0] } | ForEach-Object { ($_ -split '=')[1] } | Sort-Object) -join '; '
    Check "$($what): the renamed icons are still selected" ($sel -ceq $is) "selected: $sel; wanted: $is"
  }
  Chord 0x11 0x5A
  $back = MrWait $dir $before
  Check "$($what): one Ctrl+Z gives all of them their names back" ($gone -and $back -ceq (MrSorted $before)) "$back"
  Start-Sleep -Milliseconds 700
}

if ($Part -eq 'A') {
Case 'setup'
CloseWindows
$s = (New-Object -ComObject WScript.Shell).CreateShortcut("$PfRun\mr.lnk"); $s.TargetPath = "$env:windir\notepad.exe"; $s.Save()
[MrExt]::Show($false)
Get-ChildItem -LiteralPath $PfDesk | Where-Object { $_.Name -ne 'desktop.ini' } | ForEach-Object { if ($_.PSIsContainer) { [IO.Directory]::Delete($_.FullName, $true) } else { [IO.File]::Delete($_.FullName) } }
$MrDir = "$PfRun\资料"; New-Item -ItemType Directory -Force $MrDir | Out-Null
PfStart
ClearFences
Start-Sleep -Seconds 1
Pf fence create --portal $MrDir --title 资料 --rect "$(S 700),$(S 80),$(S 520),$(S 420)" | Out-Null
Pf fence create --title 照片 --rect "$(S 60),$(S 80),$(S 520),$(S 300)" | Out-Null
$MrAway = FreeSpot (S 640) (S 700)
Start-Sleep -Seconds 1

Case 'icons of a fence'
$pics = '合影.jpg', '海边.jpg', '山路.jpg', '夜景.jpg'
MrMake $PfDesk $pics
for ($k = 0; $k -lt 20 -and @($pics | Where-Object { -not (ItemFence $_) }).Count; $k++) { Start-Sleep -Milliseconds 500 }
Pf item move $pics --to 照片 | Out-Null
Pf fence set 照片 sort name | Out-Null
Start-Sleep -Seconds 1
$order = @(NameOrder (PfJson item list --fence 照片) | ForEach-Object { $_.fileName })
Log "order in the fence: $($order -join ', ')"
# The third has the focus: (1), then the fourth, the first and the second.
$want = "$($order[2])=旅行 (1).jpg; $($order[3])=旅行 (2).jpg; $($order[0])=旅行 (3).jpg; $($order[1])=旅行 (4).jpg"
MrRound 'F2 in a fence' '照片' $PfDesk @($order[0], $order[1], $order[3], $order[2]) '旅行' $want
Check 'the four icons are still in their fence' ((MrInFence 照片) -ceq (($pics | Sort-Object) -join '; ')) (MrInFence 照片)
MrRound 'the menu in a fence' '照片' $PfDesk @($order[1], $order[0]) '旅行' "$($order[0])=旅行 (1).jpg; $($order[1])=旅行 (2).jpg; $($order[2])=$($order[2]); $($order[3])=$($order[3])" -Menu
MrRound 'a click elsewhere takes the name' '照片' $PfDesk @($order[1], $order[0]) '旅行' "$($order[0])=旅行 (1).jpg; $($order[1])=旅行 (2).jpg; $($order[2])=$($order[2]); $($order[3])=$($order[3])" -ClickAway

Case 'a name that cannot be, Esc, and a name left as it is'
MrSelect '照片' @($order[1], $order[0])
[G]::Press(0x71); $box = MrBox
[G]::Type('旅行?'); [G]::Press(0x0D); Start-Sleep -Milliseconds 900
Check 'a forbidden character keeps the box open and renames nothing' ($box -and [G]::IsWindowVisible([G]::FindWindowW('PecoFence.Rename', [NullString]::Value)) -and (MrNow $PfDesk) -ceq (MrSorted (($pics | ForEach-Object { "$_=$_" }) -join '; '))) (MrNow $PfDesk)
[G]::Press(0x1B)
Check 'Esc closes the box and renames nothing' ((MrNoBox) -and (MrNow $PfDesk) -ceq (MrSorted (($pics | ForEach-Object { "$_=$_" }) -join '; '))) (MrNow $PfDesk)
[G]::Press(0x71); $box = MrBox; Start-Sleep -Milliseconds 300; [G]::Press(0x0D); Start-Sleep -Milliseconds 900
Check 'Enter over the unchanged name renames nothing' ($box -and (MrNoBox) -and (MrNow $PfDesk) -ceq (MrSorted (($pics | ForEach-Object { "$_=$_" }) -join '; '))) (MrNow $PfDesk)
MrSelect '照片' @($order[0])
[G]::Press(0x71); $box = MrBox; [G]::Type('一张'); [G]::Press(0x0D)
$one = MrWait $PfDesk ((@("$($order[0])=一张.jpg") + @($order[1..3] | ForEach-Object { "$_=$_" })) -join '; ')
Check 'one selected icon gets the name without a number' ($one -match [regex]::Escape("$($order[0])=一张.jpg")) $one
Chord 0x11 0x5A; Start-Sleep -Seconds 1

Case 'a folder fence: folders, a shortcut and files of several kinds'
MrMake $MrDir @('会议\', '合同\', '报价.pdf', '清单.txt', '说明.txt', '计算.lnk')
for ($k = 0; $k -lt 20 -and @(PfJson item list --fence 资料).Count -lt 6; $k++) { Start-Sleep -Milliseconds 500 }
Pf fence set 资料 sort name | Out-Null
Start-Sleep -Seconds 1
$order = @(NameOrder (PfJson item list --fence 资料) | ForEach-Object { $_.fileName })
Log "order in the folder fence: $($order -join ', ')"
$from = [array]::IndexOf($order, '清单.txt')
$ring = @(0..5 | ForEach-Object { $order[($from + $_) % 6] })
$count = @{}
$want = @($ring | ForEach-Object { $x = [IO.Path]::GetExtension($_); $count[$x] = 1 + $count[$x]; "$_=归档 ($($count[$x]))$x" }) -join '; '
MrRound 'F2 in a folder fence' '资料' $MrDir @(@($ring[1..5]) + '清单.txt') '归档' $want
MrRound 'two folders take the plain name' '资料' $MrDir @('合同', '会议') '归档' (@("$(@($order | Where-Object { $_ -in '合同', '会议' })[0])") | ForEach-Object { '会议=归档; 合同=归档 (2); 报价.pdf=报价.pdf; 清单.txt=清单.txt; 说明.txt=说明.txt; 计算.lnk=计算.lnk' })
[IO.File]::WriteAllText("$MrDir\归档 (2).txt", '归档 (2).txt'); Start-Sleep -Seconds 2
MrRound 'a taken number is passed over' '资料' $MrDir @('说明.txt', '清单.txt') '归档' '清单.txt=归档 (1).txt; 说明.txt=归档 (3).txt; 归档 (2).txt=归档 (2).txt; 会议=会议; 合同=合同; 报价.pdf=报价.pdf; 计算.lnk=计算.lnk'
MrRound 'a typed number counts on' '资料' $MrDir @('说明.txt', '清单.txt') '归档 (7)' '清单.txt=归档 (7).txt; 说明.txt=归档 (8).txt; 归档 (2).txt=归档 (2).txt; 会议=会议; 合同=合同; 报价.pdf=报价.pdf; 计算.lnk=计算.lnk'

Case 'files another program holds open go through the shell'
Remove-Item -LiteralPath "$MrDir\归档 (2).txt"; Start-Sleep -Seconds 1
$held = @('清单.txt', '说明.txt') | ForEach-Object { [IO.File]::Open("$MrDir\$_", 'Open', 'Read', 'Read') }
MrSelect '资料' @('说明.txt', '清单.txt')
[G]::Press(0x71); $box = MrBox; Start-Sleep -Milliseconds 300; [G]::Type('归档'); [G]::Press(0x0D); Start-Sleep -Seconds 2
$asked = @(@([W]::Tops('OperationStatusWindow')) | Where-Object { [G]::IsWindowVisible($_) })
Check 'Windows asks in one box' ($box -and $asked.Count -eq 1) "boxes: $($asked.Count): $(@($asked | ForEach-Object { [L]::Text($_) }) -join ' | ')"
Shot 'held-asked'
$held | ForEach-Object { $_.Close() }
[G]::Press(0x0D); Start-Sleep -Milliseconds 1500
if (@(@([W]::Tops('OperationStatusWindow')) | Where-Object { [G]::IsWindowVisible($_) }).Count) { [G]::Press(0x0D) }
$now = MrWait $MrDir '清单.txt=归档 (1).txt; 说明.txt=归档 (2).txt; 会议=会议; 合同=合同; 报价.pdf=报价.pdf; 计算.lnk=计算.lnk' 10
Check 'let go and tried again, they have their names' ($now -match '清单.txt=归档 \(1\).txt' -and $now -match '说明.txt=归档 \(2\).txt') $now
# Windows' progress window keeps the keyboard for up to 1.3 s after the last name (Windows 11, build 26300).
for ($i = 0; $i -lt 50 -and (Fg) -notmatch 'PecoFence.Fence'; $i++) { Start-Sleep -Milliseconds 100 }; Start-Sleep -Milliseconds 400
[Windows.Forms.Clipboard]::Clear(); Chord 0x11 0x43; Start-Sleep -Milliseconds 600
$sel = @(ClipFiles | ForEach-Object { Split-Path -Leaf $_ } | Sort-Object) -join '; '
Check 'they are still selected' ($sel -ceq '归档 (1).txt; 归档 (2).txt') "selected: $sel; in front: $(Fg)"
MrSelect '资料' @('归档 (1).txt')
Chord 0x11 0x5A
$now = MrWait $MrDir '清单.txt=清单.txt; 说明.txt=说明.txt; 会议=会议; 合同=合同; 报价.pdf=报价.pdf; 计算.lnk=计算.lnk'
Check 'one Ctrl+Z gives both their names back' ($now -match '清单.txt=清单.txt' -and $now -match '说明.txt=说明.txt') $now

Case 'extensions shown: each file keeps its own'
[MrExt]::Show($true); Start-Sleep -Seconds 3
MrRound 'only the name is typed over' '资料' $MrDir @('报价.pdf', '清单.txt') '归档' '清单.txt=归档.txt; 报价.pdf=归档.pdf; 说明.txt=说明.txt; 会议=会议; 合同=合同; 计算.lnk=计算.lnk'
MrSelect '资料' @('报价.pdf', '清单.txt')
[G]::Press(0x71); $box = MrBox; Chord 0x11 0x41; [G]::Type('归档.md'); [G]::Press(0x0D)
$now = MrWait $MrDir '清单.txt=归档.txt; 报价.pdf=归档.pdf; 说明.txt=说明.txt; 会议=会议; 合同=合同; 计算.lnk=计算.lnk'
Check 'another typed extension is left out, at the first Enter' ($box -and $now -match '清单.txt=归档.txt' -and $now -match '报价.pdf=归档.pdf') $now
Chord 0x11 0x5A; Start-Sleep -Seconds 1
[MrExt]::Show($false); Start-Sleep -Seconds 2

Case '「桌面」 arranged like the desktop, with the Recycle Bin among the selected'
$inbox = @(PfJson fence list) | Where-Object { $_.kind -eq 'inbox' } | Select-Object -First 1
Pf item move $pics --to $inbox.id | Out-Null
Pf fence set $inbox.id desktopLayout true | Out-Null; Pf fence set $inbox.id freePlacement true | Out-Null
Start-Sleep -Seconds 2
$list = @(PfJson item list --fence $inbox.id)
Log "on the desktop: $(@($list | ForEach-Object { $_.name }) -join ', ')"
# From the Recycle Bin on: This PC and Edge's shortcut on the public desktop stay out.
function MrCell($file) {
  $f = PfJson fence get $inbox.id; if ($f.fence) { $f = $f.fence }
  $c = $f.desktopCells."$((@($list) | Where-Object { $_.fileName -eq $file } | Select-Object -First 1).id)"
  return @([int]($f.windowRect.x + (S 4) + $c[0] * (S 80) + (S 40)), [int]($f.windowRect.y + (S 4) + $c[1] * (S 96) + (S 30)))
}
$bin = MrCell (@($list | Where-Object { $_.kind -eq 'namespace' })[0].fileName)
[G]::Click($bin[0], $bin[1]); Start-Sleep -Milliseconds 700
foreach ($n in '山路.jpg', '海边.jpg', '夜景.jpg', '合影.jpg') { $pt = MrCell $n; [G]::KeyDown(0x11); Start-Sleep -Milliseconds 60; [G]::Click($pt[0], $pt[1]); Start-Sleep -Milliseconds 60; [G]::KeyUp(0x11); Start-Sleep -Milliseconds 700 }
[G]::Press(0x71); $box = MrBox; Start-Sleep -Milliseconds 300
Shot 'desktop-box'
[G]::Type('旅行'); [G]::Press(0x0D); Start-Sleep -Seconds 2
$got = @(Get-ChildItem -LiteralPath $PfDesk -Filter '*.jpg' | ForEach-Object { $_.Name } | Sort-Object) -join '; '
Check 'all pictures on the desktop are named; the Recycle Bin is left out' ($box -and $got -ceq '旅行 (1).jpg; 旅行 (2).jpg; 旅行 (3).jpg; 旅行 (4).jpg') "box=$box $got"
Shot 'desktop-named'
Chord 0x11 0x5A; Start-Sleep -Seconds 2
$got = MrNow $PfDesk
Check 'one Ctrl+Z gives all of them their names back' ($got -ceq (MrSorted (($pics | ForEach-Object { "$_=$_" }) -join '; '))) $got

Case 'end'
Check 'no error in the log' (@(PfLogErrors).Count -eq 0) "$(@(PfLogErrors) | Select-Object -First 2)"
PfQuit
ScaleBack
}

if ($Part -eq 'P') {
Case 'icons of the desktop and of the public desktop'
CloseWindows
$MrPub = [Environment]::GetFolderPath('CommonDesktopDirectory')
$pub = @(Get-ChildItem -LiteralPath $MrPub -Filter 'mr-*.txt' | ForEach-Object { $_.Name })
Log "on the public desktop: $($pub -join ', ')"
MrMake $PfDesk @('mr-1.txt', 'mr-2.txt')
function MrNow2() { return ((@(Get-ChildItem -LiteralPath $MrPub -Filter '*.txt' | ForEach-Object { "$((MrText $_.FullName).Trim())=$($_.Name)" }) | Sort-Object) -join '; ') }
PfStart
ClearFences
Pf fence create --title 混合 --rect '60,80,520,300' | Out-Null
$all = @('mr-1.txt', 'mr-2.txt') + $pub
for ($k = 0; $k -lt 20 -and @($all | Where-Object { -not (ItemFence $_) }).Count; $k++) { Start-Sleep -Milliseconds 500 }
Pf item move $all --to 混合 | Out-Null
Pf fence set 混合 sort name | Out-Null
Start-Sleep -Seconds 1
MrSelect '混合' @(@($all[1..($all.Count - 1)]) + 'mr-1.txt')
[G]::Press(0x71); $box = MrBox; Start-Sleep -Milliseconds 300
[G]::Type('计划'); [G]::Press(0x0D); Start-Sleep -Seconds 3
Shot 'public-asked'
$asked = @(@([W]::Tops('OperationStatusWindow')) + @([W]::Tops('#32770')))
Check 'Windows asks once for the files of the public desktop' ($asked.Count -eq 1) "windows: $($asked.Count): $(@($asked | ForEach-Object { [L]::Text($_) }) -join ' | ')"
Log "own files now: $(MrNow $PfDesk)"
# Continue, for each file until 「Do this for all current items」 is ticked.
function MrContinue($filter) {
  for ($k = 0; $k -lt 60 -and @(Get-ChildItem -LiteralPath $MrPub -Filter $filter).Count -lt $pub.Count; $k++) {
    if (@(@([W]::Tops('OperationStatusWindow')) | Where-Object { [G]::IsWindowVisible($_) }).Count) { [G]::Press(0x0D) }
    Start-Sleep -Milliseconds 700
  }
}
MrContinue '计划*.txt'
$now = MrNow2
Check 'after Continue the files of the public desktop have the name too' ($now -eq 'mr-3.txt=计划 (3).txt; mr-4.txt=计划 (4).txt' -and (MrNow $PfDesk) -eq 'mr-1.txt=计划 (1).txt; mr-2.txt=计划 (2).txt') "public: $now; own: $(MrNow $PfDesk)"
Start-Sleep -Seconds 1
Check 'all of them are still in the fence' ((MrInFence 混合) -eq '计划 (1).txt; 计划 (2).txt; 计划 (3).txt; 计划 (4).txt') (MrInFence 混合)
MrSelect '混合' @('计划 (1).txt')
Chord 0x11 0x5A; Start-Sleep -Seconds 3
Shot 'public-undo-asked'
MrContinue 'mr-*.txt'
$now = MrNow2
Check 'one Ctrl+Z gives all of them their names back' ($now -eq 'mr-3.txt=mr-3.txt; mr-4.txt=mr-4.txt' -and (MrNow $PfDesk) -eq 'mr-1.txt=mr-1.txt; mr-2.txt=mr-2.txt') "public: $now; own: $(MrNow $PfDesk)"
PfQuit
}
