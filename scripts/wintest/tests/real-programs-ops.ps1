# Which operation brings other programs' code into pecofence.exe, one operation at a time, on
# the box of tests/real-programs.ps1 (twelve real programs; tests/real-programs.sh installs
# them). After each operation the module guard looks; what came is written down with what is on
# the desktop then, which tells whether the operation happened: shots\rp-probe.tsv (operation,
# number of modules from outside Windows' and PecoFence's folders, their names, the desktop).
#   A  30 operations in one PecoFence: the start (with a picture shown as its thumbnail), tips,
#      menus, the keys on a file and on a folder, drags, Peek and its search box
#   B  the operations on folders and Peek again, each in a newly started PecoFence: a module
#      is listed once per process, so in part A the first operation that brings one in hides
#      it for the ones after
# Found on 0.5.6's candidate (2026-12-06), and what the check knows as today's state: Ctrl+V
# of a folder, a folder dragged onto a folder or onto a shortcut to one, Delete on a folder
# and Ctrl+Z after a new folder bring the copy hooks (Dropbox, Nutstore, TortoiseGit,
# TortoiseSVN: 14 modules). The first letter typed in Peek brought the icon overlay handlers
# (16 modules) until the rows' icons came out of the system image list by their index; it
# brings nothing now. Windows' file and folder dialogs, which brought the same 16, are shown
# by a process of the helper: tests/dialogs-helper.ps1 on this box, with the module guard on.
# Every other operation brings nothing, and the job fails when one does. When the work that
# moves those out is done (the plan of the version after 0.5.6), $Known becomes empty.
#   run.sh --box <box> tests/real-programs-ops.ps1
trap { PfTrap $_; continue }
$Known = 'Ctrl\+V of a folder|a folder dragged onto|Delete on a folder|Ctrl\+Z after the new folder'
$PfAllowModules = "today's known ways in are listed in shots\rp-probe.tsv and judged by this file's own check"
$PfAllowSlowCommands = '^ItemMenu$'
$script:PbSeen = 0
function Probe($what) {
  Start-Sleep -Milliseconds 1500
  ModLook "the probe '$what'"
  $new = @($script:ModSeen.Values | Where-Object { $_.n -ge $script:PbSeen } | Sort-Object n | ForEach-Object { $_.path } | Where-Object { $_ -notlike "$env:SystemRoot\*" -and $_ -notlike "$PfApp\*" })
  $script:PbSeen = $script:ModSeen.Count
  # What is on the desktop now tells whether the operation happened.
  $desk = (@(Get-ChildItem -LiteralPath $PfDesk -Force | Where-Object { $_.Name -like 'pb *' -or $_.Name -like 'New folder*' } | ForEach-Object { if ($_.PSIsContainer) { "$($_.Name)[$((@(Get-ChildItem -LiteralPath $_.FullName -Force | ForEach-Object { $_.Name })) -join ',')]" } else { $_.Name } }) -join '; ')
  "$what`t$($new.Count)`t$(($new | ForEach-Object { [IO.Path]::GetFileName($_) }) -join ', ')`t$desk" | Add-Content "$PfShots\rp-probe.tsv" -Encoding UTF8
  Log "PROBE $($what): $($new.Count) modules from outside Windows' and PecoFence's folders"
}
function Pt($start) {
  $it = @(@(PfJson item list --fence PB) | Where-Object { $_ -and "$($_.name)" -like "$start*" }) | Select-Object -First 1
  if (-not $it) { Log "Pt: nothing in PB starts with '$start'"; return $null }
  return (ItemPt 'PB' $it.name)
}
function Sel($start) { $p = Pt $start; if ($p) { [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 400 }; return $p }
function Drag($from, $to) { $a = Pt $from; $b = Pt $to; if ($a -and $b) { DragTo $a[0] $a[1] $b[0] $b[1]; Start-Sleep -Seconds 1 } else { Log "Drag: no point for '$from' or '$to'" } }

# Each operation on folders and the Peek search in a PecoFence of its own: a module is listed once
# per process, so the first operation that brings one in hides it for the ones after.
function Fresh($what) {
  PfStart
  $null = PfWaitLog 'shell menu prewarmed|shell menu prewarm failed|shell menu not prewarmed' 60
  Start-Sleep -Seconds 3
  $script:ModSeen = @{}; $script:PbSeen = 0
  Probe "(a new start before: $what)"
}
function MakeDir($name) { $d = Join-Path $PfDesk $name; New-Item -ItemType Directory -Force $d | Out-Null; Set-Content "$d\inside.txt" 'x'; return $d }

Case 'A one PecoFence'
CloseWindows
$adv = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced'
$iconsOnly = (Get-ItemProperty $adv -ErrorAction SilentlyContinue).IconsOnly
# Thumbnails on in Windows before the start (pf's Explorer shows icons only): the picture is asked for as its thumbnail.
Set-ItemProperty $adv -Name IconsOnly -Value 0 -Type DWord
foreach ($n in 'pb a.txt', 'pb b.txt', 'pb c.txt', 'pb d.txt', 'pb e.txt') { DeskFile $n | Out-Null }
foreach ($n in 'pb dir1', 'pb dir2', 'pb dir3', 'pb dir4') { New-Item -ItemType Directory -Force (Join-Path $PfDesk $n) | Out-Null; Set-Content (Join-Path $PfDesk "$n\inside.txt") 'x' }
$s = (New-Object -ComObject WScript.Shell).CreateShortcut((Join-Path $PfDesk 'pb to-dir4.lnk')); $s.TargetPath = (Join-Path $PfDesk 'pb dir4'); $s.Save()
$bmp = New-Object Drawing.Bitmap 64, 64; $g = [Drawing.Graphics]::FromImage($bmp); $g.Clear([Drawing.Color]::Tomato); $g.Dispose(); $bmp.Save((Join-Path $PfDesk 'pb picture.png'), [Drawing.Imaging.ImageFormat]::Png); $bmp.Dispose()
Compress-Archive -Path (Join-Path $PfDesk 'pb a.txt') -DestinationPath (Join-Path $PfDesk 'pb zip.zip') -Force
PfStart
Pf settings set featureTips false | Out-Null
ClearFences | Out-Null
Pf fence create --title PB --rect '300,120,900,260' | Out-Null
Start-Sleep -Seconds 2
Pf item move @(Get-ChildItem -LiteralPath $PfDesk -Force | Where-Object { $_.Name -like 'pb *' } | ForEach-Object { $_.FullName }) --to PB | Out-Null
Pf fence set PB sort name | Out-Null
$null = PfWaitLog 'shell menu prewarmed|shell menu prewarm failed|shell menu not prewarmed' 60
Start-Sleep -Seconds 3
Probe 'the start: a fence with files, folders, a shortcut to a folder, a zip and a picture as its thumbnail is drawn'
Shot 'probe-fence'

$p = Pt 'pb a'; [G]::MoveTo($p[0], $p[1]); Start-Sleep -Seconds 3
Probe 'the pointer rests on a file until its tip shows'
$p = Pt 'pb dir1'; [G]::MoveTo($p[0], $p[1]); Start-Sleep -Seconds 3
Probe 'the pointer rests on a folder until its tip shows'

$p = Sel 'pb a'; [G]::RClick($p[0], $p[1]); $m = MenuWin 15; Start-Sleep -Seconds 1; CloseMenus
Probe 'the menu of a file'
$p = Sel 'pb dir1'; [G]::RClick($p[0], $p[1]); $m = MenuWin 15; Start-Sleep -Seconds 1; CloseMenus
Probe 'the menu of a folder'
$wr = (FenceGet 'PB').windowRect; $bx = [int]($wr.x + $wr.w - 30); $by = [int]($wr.y + $wr.h - 20); [G]::RClick($bx, $by); $m = MenuWin 8; Start-Sleep -Seconds 1; CloseMenus
Probe 'the menu of the fence itself'

$null = Sel 'pb a'; Chord 0x11 0x43; Start-Sleep -Milliseconds 500
Probe 'Ctrl+C on a file'
[G]::Click($bx, $by); Start-Sleep -Milliseconds 300; Chord 0x11 0x56; Start-Sleep -Seconds 2
Probe 'Ctrl+V of a file'
Chord 0x11 0x5A; Start-Sleep -Seconds 2
Probe 'Ctrl+Z after the paste of a file'
$null = Sel 'pb b'; [G]::Press(0x2E); Start-Sleep -Seconds 2
Probe 'Delete on a file'
Chord 0x11 0x5A; Start-Sleep -Seconds 2
Probe 'Ctrl+Z after the delete of a file'
$null = Sel 'pb c'; [G]::Press(0x71); Start-Sleep -Milliseconds 700; [G]::Type('pb c2'); [G]::Press(0x0D); Start-Sleep -Seconds 2
Probe 'F2: a file renamed'
$null = Sel 'pb d'; Chord 0x12 0x0D; Start-Sleep -Seconds 3
foreach ($w in @(@(ProcTops '#32770' 'pecofence-shell') + @(ProcTops '#32770' 'pecofence'))) { [W]::PostMessageW($w, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null }
Probe 'Alt+Enter: the properties of a file'
$p = Pt 'pb e'; DblClick $p[0] $p[1]; Start-Sleep -Seconds 3; Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force
Probe 'a double-click on a text file opens it'
$p = Pt 'pb dir3'; DblClick $p[0] $p[1]; Start-Sleep -Seconds 3; CloseWindows
Probe 'a double-click on a folder opens it'

Drag 'pb d' 'pb dir1'
Probe 'a file dragged onto a folder'
Drag 'pb e' 'pb to-dir4'
Probe 'a file dragged onto a shortcut to a folder'
Drag 'pb picture' 'pb zip'
Probe 'a file dragged onto a zip'
$a = Pt 'pb c2'; $b = Pt 'pb dir1'
if ($a -and $b) { [G]::MoveTo($a[0], $a[1]); Start-Sleep -Milliseconds 200; [G]::mouse_event(8, 0, 0, 0, [UIntPtr]::Zero); Nap 200; Glide $a[0] $a[1] $b[0] $b[1] 15 40; Nap 400; [G]::mouse_event(16, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Seconds 2 }
$dm = MenuWin 3; Log "right-drag menu: $(if ($dm -ne [IntPtr]::Zero) { MenuTexts $dm } else { 'none' })"; CloseMenus
Probe 'a file dragged with the right button onto a folder (the menu of the drop, then Esc)'

$null = Sel 'pb dir2'; [G]::Press(0x71); Start-Sleep -Milliseconds 700; [G]::Type('pb dir2b'); [G]::Press(0x0D); Start-Sleep -Seconds 2
Probe 'F2: a folder renamed'
$null = Sel 'pb dir2b'; Chord 0x11 0x43; Start-Sleep -Milliseconds 500; [G]::Click($bx, $by); Start-Sleep -Milliseconds 300; Chord 0x11 0x56; Start-Sleep -Seconds 3
Probe 'Ctrl+C and Ctrl+V of a folder'
Chord 0x11 0x5A; Start-Sleep -Seconds 3
Probe 'Ctrl+Z after the paste of a folder'
Drag 'pb dir3' 'pb dir1'
Probe 'a folder dragged onto a folder'
$null = Sel 'pb dir2b'; [G]::Press(0x2E); Start-Sleep -Seconds 3
Probe 'Delete on a folder'
Chord 0x11 0x5A; Start-Sleep -Seconds 3
Probe 'Ctrl+Z after the delete of a folder'
[G]::Click($bx, $by); Start-Sleep -Milliseconds 300; [G]::KeyDown(0x11); [G]::KeyDown(0x10); [G]::Press(0x4E); [G]::KeyUp(0x10); [G]::KeyUp(0x11); Start-Sleep -Seconds 2; [G]::Press(0x0D); Start-Sleep -Seconds 2
Probe 'Ctrl+Shift+N: a new folder'
Chord 0x11 0x5A; Start-Sleep -Seconds 3
Probe 'Ctrl+Z after the new folder'


DeskClick | Out-Null; Start-Sleep -Milliseconds 500
PeekKey; Start-Sleep -Seconds 2
Probe 'Peek by its key combination: the fences come over the windows'
[G]::Type('p'); Start-Sleep -Seconds 3
Probe 'a letter typed in Peek: the search box opens with results'
Start-Sleep -Seconds 8
Probe 'ten seconds later, the search box still open'
Shot 'probe-peek-search'
for ($i = 0; $i -lt 4; $i++) { [G]::Press(0x1B); Start-Sleep -Milliseconds 500 }

if ($null -ne $iconsOnly) { Set-ItemProperty $adv -Name IconsOnly -Value $iconsOnly -Type DWord } else { Remove-ItemProperty $adv -Name IconsOnly -ErrorAction SilentlyContinue }
PfQuit
Get-ChildItem -LiteralPath $PfDesk -Force | Where-Object { $_.Name -like 'pb *' -or $_.Name -like 'New folder*' } | Remove-Item -Recurse -Force -ErrorAction SilentlyContinue
"---- part B`t0`t`t" | Add-Content "$PfShots\rp-probe.tsv" -Encoding UTF8

Case 'B a new PecoFence for each operation'
CloseWindows
foreach ($n in 'pb a.txt', 'pb b.txt') { DeskFile $n | Out-Null }
foreach ($n in 'pb dir1', 'pb dir2', 'pb dir3', 'pb dir4', 'pb dir5') { $null = MakeDir $n }
$s = (New-Object -ComObject WScript.Shell).CreateShortcut((Join-Path $PfDesk 'pb to-dir4.lnk')); $s.TargetPath = (Join-Path $PfDesk 'pb dir4'); $s.Save()
PfStart
Pf settings set featureTips false | Out-Null
ClearFences | Out-Null
Pf fence create --title PB --rect '300,120,900,260' | Out-Null
Start-Sleep -Seconds 2
Pf item move @(Get-ChildItem -LiteralPath $PfDesk -Force | Where-Object { $_.Name -like 'pb *' } | ForEach-Object { $_.FullName }) --to PB | Out-Null
Pf fence set PB sort name | Out-Null
Start-Sleep -Seconds 2
$wr = (FenceGet 'PB').windowRect; $bx = [int]($wr.x + $wr.w - 30); $by = [int]($wr.y + $wr.h - 20)

Fresh 'F2 on a folder'
$null = Sel 'pb dir1'; [G]::Press(0x71); Start-Sleep -Milliseconds 700; [G]::Type('pb dir1b'); [G]::Press(0x0D); Start-Sleep -Seconds 2
Probe 'F2: a folder renamed'

Fresh 'Ctrl+C and Ctrl+V of a folder'
$null = Sel 'pb dir2'; Chord 0x11 0x43; Start-Sleep -Milliseconds 500
Probe 'Ctrl+C on a folder'
[G]::Click($bx, $by); Start-Sleep -Milliseconds 300; Chord 0x11 0x56; Start-Sleep -Seconds 3
Probe 'Ctrl+V of a folder'

Fresh 'Ctrl+Z after the paste of a folder'
$null = Sel 'pb dir2'; Chord 0x11 0x43; Start-Sleep -Milliseconds 500; [G]::Click($bx, $by); Start-Sleep -Milliseconds 300; Chord 0x11 0x56; Start-Sleep -Seconds 3
$script:ModSeen = @{}; $script:PbSeen = 0
PfQuit; Get-ChildItem -LiteralPath $PfDesk -Force | Where-Object { $_.Name -like 'pb dir2 - Copy*' } | Remove-Item -Recurse -Force
Fresh 'a folder dragged onto a folder'
Drag 'pb dir3' 'pb dir4'
Probe 'a folder dragged onto a folder'

Fresh 'a folder dragged onto a shortcut to a folder'
Drag 'pb dir5' 'pb to-dir4'
Probe 'a folder dragged onto a shortcut to a folder'

Fresh 'a file dragged onto a folder'
Drag 'pb a' 'pb dir4'
Probe 'a file dragged onto a folder'

Fresh 'Delete on a folder'
$null = Sel 'pb dir2'; [G]::Press(0x2E); Start-Sleep -Seconds 3
Probe 'Delete on a folder'
Chord 0x11 0x5A; Start-Sleep -Seconds 3
Probe 'Ctrl+Z after the delete of a folder (the same PecoFence)'

Fresh 'Ctrl+Shift+N'
[G]::Click($bx, $by); Start-Sleep -Milliseconds 300; [G]::KeyDown(0x11); [G]::KeyDown(0x10); [G]::Press(0x4E); [G]::KeyUp(0x10); [G]::KeyUp(0x11); Start-Sleep -Seconds 2; [G]::Press(0x0D); Start-Sleep -Seconds 2
Probe 'Ctrl+Shift+N: a new folder'
Chord 0x11 0x5A; Start-Sleep -Seconds 3
Probe 'Ctrl+Z after the new folder (the same PecoFence)'

Fresh 'Delete on a file'
$null = Sel 'pb b'; [G]::Press(0x2E); Start-Sleep -Seconds 3
Probe 'Delete on a file'

Fresh 'Peek'
DeskClick | Out-Null; Start-Sleep -Milliseconds 500
PeekKey; Start-Sleep -Seconds 2
Probe 'Peek by its key combination'
[G]::Type('p'); Start-Sleep -Seconds 3
Probe 'a letter typed in Peek: the search box opens with results'
Shot 'probe2-peek-search'
Start-Sleep -Seconds 8
Probe 'ten seconds later, the search box still open'
for ($i = 0; $i -lt 4; $i++) { [G]::Press(0x1B); Start-Sleep -Milliseconds 500 }


Case 'the result'
$lines = @(Get-Content "$PfShots\rp-probe.tsv" -Encoding UTF8 | Where-Object { $_ -notmatch '^(\uFEFF)?---- ' } | ForEach-Object { $f = $_ -split "`t"; [pscustomobject]@{ what = $f[0]; n = [int]$f[1]; mods = $f[2] } })
$with = @($lines | Where-Object { $_.n -gt 0 })
$new = @($with | Where-Object { $_.what -notmatch $Known })
foreach ($l in $with) { Log "brings modules in: $($l.what): $($l.n) ($($l.mods))" }
Check 'every operation was done' ($lines.Count -ge 54) "$($lines.Count) lines"
Check 'no operation but the known ones brings another program''s module into pecofence.exe' ($new.Count -eq 0) "known today: $(($with | Where-Object { $_.what -match $Known } | ForEach-Object { "$($_.what) ($($_.n))" }) -join '; '); others: $(($new | ForEach-Object { "$($_.what): $($_.mods)" }) -join '; ')"
Case 'cleanup'
PfQuit
Get-ChildItem -LiteralPath $PfDesk -Force | Where-Object { $_.Name -like 'pb *' -or $_.Name -like 'New folder*' } | Remove-Item -Recurse -Force -ErrorAction SilentlyContinue
