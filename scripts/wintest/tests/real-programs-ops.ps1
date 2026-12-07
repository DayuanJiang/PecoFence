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
# Found on 0.5.6's candidate (2026-12-06): Ctrl+V of a folder, a folder dragged onto a folder or
# onto a shortcut to one, Delete on a folder and Ctrl+Z after a new folder brought the copy
# hooks (Dropbox, Nutstore, TortoiseGit, TortoiseSVN: 14 modules), a paste or drop of what is no
# plain list of files the drag-and-drop handlers (13 to 16), and the first letter typed in Peek
# the icon overlay handlers (16), as did Windows' file and folder dialogs. The operations on
# folders and those drops run in the shell helper now (plan-rest.md steps 3 and 4): each of them
# must leave a line "ran in helper" in the log, no line may say "done in pecofence.exe", and
# none brings a module. Peek's rows take their icons out of the system image list by their
# index (step 1) and bring nothing; the dialogs are shown by a process of the helper (step 2:
# tests/dialogs-helper.ps1 on this box, with the module guard on). Nothing is known as a way in
# any more ($Known matches no operation): every operation brings nothing, and the job fails
# when one does.
#   run.sh --box <box> tests/real-programs-ops.ps1
trap { PfTrap $_; continue }
$Known = '(?!)'
$PfAllowModules = "no way in is known any more; what an operation brings is listed in shots\rp-probe.tsv and judged by this file's own check"
$PfAllowSlowCommands = '^ItemMenu$'
$script:PbSeen = 0
$script:PbLog = @{}
# The lines "ran in helper" of every log of this job so far.
function PbRan() { return @(PfLogAll | Where-Object { $_ -match 'ran in helper what="?(files|drop)' }).Count }
# -Helper: the operation is one the shell helper does; its line must have come since the probe before.
function Probe($what, [switch]$Helper) {
  Start-Sleep -Milliseconds 1500
  $ran = PbRan
  if ($Helper) { $script:PbLog["$($script:PbLog.Count + 1). $what"] = $ran - $script:PbRanBefore }
  $script:PbRanBefore = $ran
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
Add-Type -AssemblyName Microsoft.VisualBasic
# A File Explorer window of $path, and the point of one of its items (selected).
function PbExOpen($path, $x, $y, $w, $h) {
  Start-Process explorer.exe ('"' + $path + '"')
  for ($i = 0; $i -lt 60; $i++) {
    foreach ($win in @((New-Object -ComObject Shell.Application).Windows())) {
      $p = try { $win.Document.Folder.Self.Path } catch { '' }
      if ($p -eq $path) { $hw = [IntPtr]$win.HWND; [L]::MoveWindow($hw, $x, $y, $w, $h, $true) | Out-Null; Start-Sleep -Milliseconds 1200; return $hw }
    }
    Start-Sleep -Milliseconds 250
  }
  return [IntPtr]::Zero
}
function PbExPick($hw, $leaf) {
  if ($hw -eq [IntPtr]::Zero) { return $null }
  $root = [Windows.Automation.AutomationElement]::FromHandle($hw)
  $isItem = New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::ControlTypeProperty, [Windows.Automation.ControlType]::ListItem)
  $el = $null
  for ($k = 0; $k -lt 20 -and -not $el; $k++) {
    foreach ($n in @($leaf, [IO.Path]::GetFileNameWithoutExtension($leaf))) {
      $by = New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::NameProperty, $n)
      if (-not $el) { $el = $root.FindFirst([Windows.Automation.TreeScope]::Descendants, (New-Object Windows.Automation.AndCondition($isItem, $by))) }
    }
    if (-not $el) { Start-Sleep -Milliseconds 250 }
  }
  if (-not $el) { Log "PbExPick: '$leaf' not in the window"; return $null }
  $el.GetCurrentPattern([Windows.Automation.SelectionItemPattern]::Pattern).Select(); Start-Sleep -Milliseconds 150
  $r = $el.Current.BoundingRectangle
  return @([int]($r.Left + 40), [int](($r.Top + $r.Bottom) / 2))
}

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
Probe 'Ctrl+C and Ctrl+V of a folder' -Helper
Chord 0x11 0x5A; Start-Sleep -Seconds 3
Probe 'Ctrl+Z after the paste of a folder' -Helper
Drag 'pb dir3' 'pb dir1'
Probe 'a folder dragged onto a folder' -Helper
$null = Sel 'pb dir2b'; [G]::Press(0x2E); Start-Sleep -Seconds 3
Probe 'Delete on a folder' -Helper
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
Probe 'Ctrl+V of a folder' -Helper

Fresh 'Ctrl+Z after the paste of a folder'
$null = Sel 'pb dir2'; Chord 0x11 0x43; Start-Sleep -Milliseconds 500; [G]::Click($bx, $by); Start-Sleep -Milliseconds 300; Chord 0x11 0x56; Start-Sleep -Seconds 3
$script:ModSeen = @{}; $script:PbSeen = 0
PfQuit; Get-ChildItem -LiteralPath $PfDesk -Force | Where-Object { $_.Name -like 'pb dir2 - Copy*' } | Remove-Item -Recurse -Force
Fresh 'a folder dragged onto a folder'
Drag 'pb dir3' 'pb dir4'
Probe 'a folder dragged onto a folder' -Helper

Fresh 'a folder dragged onto a shortcut to a folder'
Drag 'pb dir5' 'pb to-dir4'
Probe 'a folder dragged onto a shortcut to a folder' -Helper

Fresh 'a file dragged onto a folder'
Drag 'pb a' 'pb dir4'
Probe 'a file dragged onto a folder'

Fresh 'Delete on a folder'
$null = Sel 'pb dir2'; [G]::Press(0x2E); Start-Sleep -Seconds 3
Probe 'Delete on a folder' -Helper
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

Fresh 'the Recycle Bin emptied'
$binned = MakeDir 'pb binned'; Start-Sleep -Milliseconds 500
[Microsoft.VisualBasic.FileIO.FileSystem]::DeleteDirectory($binned, 'OnlyErrorDialogs', 'SendToRecycleBin')
Start-Sleep -Seconds 1
$inbox = "$((@(PfJson fence list) | Where-Object { $_ -and $_.kind -eq 'inbox' } | Select-Object -First 1).title)"
$m = RClickItem $inbox 'Recycle Bin'
if ($m -ne [IntPtr]::Zero -and (MenuPick '^Empty Recycle Bin' $m)) { Start-Sleep -Seconds 2; [G]::Press(0x59); Start-Sleep -Seconds 4 } else { CloseMenus; Log 'no Empty Recycle Bin in the menu of the bin' }
Probe 'Empty Recycle Bin with a folder in it' -Helper

Fresh 'a rename Windows refuses'
# A folder pf may not rename: the helper's rename shows Windows' box, Esc leaves it.
$locked = "$PfRun\pb locked"
New-Item -ItemType Directory -Force "$locked\pb inner" | Out-Null
& icacls.exe "$locked\pb inner" /deny ($env:USERNAME + ':(DE)') | Out-Null
& icacls.exe $locked /deny ($env:USERNAME + ':(DC)') | Out-Null
Pf fence create --portal $locked --rect '300,420,500,220' | Out-Null
Start-Sleep -Seconds 3
$p = ItemPt 'pb locked' 'pb inner'
if ($p) { [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 500; [G]::Press(0x71); Start-Sleep -Milliseconds 700; [G]::Type('pb renamed'); [G]::Press(0x0D); Start-Sleep -Seconds 4 }
foreach ($w in @([W]::Tops('OperationStatusWindow'))) { if ([G]::IsWindowVisible($w)) { [G]::SetForegroundWindow($w) | Out-Null; Start-Sleep -Milliseconds 300; [G]::Press(0x1B); Start-Sleep -Seconds 2 } }
Probe 'F2 on a folder that pf may not rename (Windows'' box, then Esc)' -Helper
& icacls.exe $locked /remove:d $env:USERNAME | Out-Null
& icacls.exe "$locked\pb inner" /remove:d $env:USERNAME | Out-Null
Pf fence delete 'pb locked' | Out-Null

Fresh 'files out of a zip'
# What is no plain list of files: a file inside a zip, pasted and dragged.
New-Item -ItemType Directory -Force "$PfRun\pbzip" | Out-Null
foreach ($k in 'a', 'b') { Set-Content -LiteralPath "$PfRun\pbzip\pb zipped $k.txt" "from a zip $k" }
Compress-Archive -Path "$PfRun\pbzip\*" -DestinationPath "$PfRun\pb pack.zip" -Force
$ex = PbExOpen "$PfRun\pb pack.zip" 20 440 860 400
$a = PbExPick $ex 'pb zipped a.txt'
if ($a) { [G]::Click($a[0], $a[1]); Start-Sleep -Milliseconds 300; Chord 0x11 0x43; Start-Sleep -Milliseconds 500 }
[G]::Click($bx, $by); Start-Sleep -Milliseconds 300; Chord 0x11 0x56; Start-Sleep -Seconds 3
Probe 'a file copied inside a zip, Ctrl+V in a fence' -Helper
$a = PbExPick $ex 'pb zipped b.txt'
if ($a) { [G]::MoveTo($a[0], $a[1]); Start-Sleep -Milliseconds 150; MDown; Nap 200; Glide $a[0] $a[1] ($a[0] + 14) ($a[1] + 14) 3 30; Glide ($a[0] + 14) ($a[1] + 14) $bx $by 14 30; Nap 400; [G]::MoveTo($bx + 1, $by + 1); Nap 300; MUp; Start-Sleep -Seconds 3 }
Probe 'a file dragged out of a zip onto a fence' -Helper
CloseWindows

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
Check 'every operation was done' ($lines.Count -ge 61) "$($lines.Count) lines"
$unseen = @($script:PbLog.Keys | Where-Object { $script:PbLog[$_] -lt 1 })
Check 'each operation the shell helper does left its line "ran in helper" in the log' ($script:PbLog.Count -ge 12 -and $unseen.Count -eq 0) "$($script:PbLog.Count) such operations; without a line: $($unseen -join '; ')"
$here = @(PfLogAll | Where-Object { $_ -match 'done in pecofence\.exe' })
Check 'no line says that an operation was done in pecofence.exe' ($here.Count -eq 0) "$($here.Count) lines; $(($here | Select-Object -First 2) -join ' | ')"
Check 'no operation but the known ones brings another program''s module into pecofence.exe' ($new.Count -eq 0) "known today: $(($with | Where-Object { $_.what -match $Known } | ForEach-Object { "$($_.what) ($($_.n))" }) -join '; '); others: $(($new | ForEach-Object { "$($_.what): $($_.mods)" }) -join '; ')"
Case 'cleanup'
PfQuit
Get-ChildItem -LiteralPath $PfDesk -Force | Where-Object { $_.Name -like 'pb *' -or $_.Name -like 'New folder*' } | Remove-Item -Recurse -Force -ErrorAction SilentlyContinue
