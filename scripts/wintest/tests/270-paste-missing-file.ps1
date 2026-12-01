# GitHub #270 (its third point): files copied in another place (a VMware guest, by the report's
# time line) and pasted onto the desktop gave 「移动到桌面失败：系统找不到指定的文件。(0x80070002)」,
# while File Explorer pasted them. Such a clipboard names files that are not on this disk and
# also carries their contents (FileGroupDescriptorW + FileContents); Explorer writes the
# contents out. The steps put such a clipboard together and paste it onto the desktop and into
# a folder fence; a file list alone that names a missing file still gives the notice, and files
# that are there are pasted as before. 0.5.1: the first two cases fail. About 2 minutes.
$PfAllowLogErrors = $true
function ClipVirtual([string]$missingPath, [string]$name, [string]$text) {
  $d = New-Object Windows.Forms.DataObject
  if ($missingPath) { $c = New-Object Collections.Specialized.StringCollection; [void]$c.Add($missingPath); $d.SetFileDropList($c) }
  $bytes = [Text.Encoding]::UTF8.GetBytes($text)
  $fgd = New-Object byte[] (4 + 592)
  [BitConverter]::GetBytes([int]1).CopyTo($fgd, 0)
  [BitConverter]::GetBytes([uint32]0x40).CopyTo($fgd, 4)
  [BitConverter]::GetBytes([uint32]$bytes.Length).CopyTo($fgd, 4 + 68)
  [Text.Encoding]::Unicode.GetBytes($name).CopyTo($fgd, 4 + 72)
  $d.SetData('FileGroupDescriptorW', (New-Object IO.MemoryStream(, $fgd)))
  $d.SetData('FileContents', (New-Object IO.MemoryStream(, $bytes)))
  [Windows.Forms.Clipboard]::SetDataObject($d, $false)
}

function ClipPathOnly([string]$path) { $c = New-Object Collections.Specialized.StringCollection; [void]$c.Add($path); [Windows.Forms.Clipboard]::SetFileDropList($c) }
function PasteLines() { return @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'move to desktop failed|move into folder failed|files transferred|placed into folder|pasted through the shell|not on the disk' }) }
$src = "$PfRun\p270-src"; $folder = "$PfRun\p270-folder"
New-Item -ItemType Directory -Force $src, $folder | Out-Null
# Notices of an earlier job still wait in Windows' queue and would show during these steps.
ClearPfNotices
PfStart
Start-Sleep -Seconds 6
$inbox = (@(PfJson fence list) | Where-Object { $_ -and $_.kind -eq 'inbox' } | Select-Object -First 1).title
Pf fence create --portal $folder --rect '900,120,1300,420' | Out-Null
Start-Sleep -Seconds 3

Case 'onto the desktop: a clipboard that names a missing file and carries its contents'
ClipVirtual "$src\p270 a.txt" 'p270 a.txt' 'contents a'
DeskClick; Start-Sleep -Milliseconds 400
$n = @(PasteLines).Count
Chord 0x11 0x56
# A notice of a paste that failed is on screen by now.
Start-Sleep -Milliseconds 1500
Shot 'p270-desktop'
for ($i = 0; $i -lt 40 -and -not (Test-Path "$PfDesk\p270 a.txt"); $i++) { Start-Sleep -Milliseconds 250 }
$new = @(PasteLines | Select-Object -Skip $n) -join ' || '
Check 'the file is on the desktop with its contents' ((Test-Path "$PfDesk\p270 a.txt") -and (Get-Content "$PfDesk\p270 a.txt" -Raw -ErrorAction SilentlyContinue) -match 'contents a') "log: $new"
Check 'it is in the desktop fence' ((WaitItemFence 'p270 a.txt' $inbox 6) -eq $inbox) "in '$(ItemFence 'p270 a.txt')', wanted '$inbox'"
Check 'no notice that the move failed' ($new -notmatch 'failed') "log: $new"

Case 'into a folder fence: the same clipboard'
ClipVirtual "$src\p270 b.txt" 'p270 b.txt' 'contents b'
$w = (FenceGet 'p270-folder').windowRect
[G]::Click($w.x + $w.w - 30, $w.y + $w.h - 24); Start-Sleep -Milliseconds 400
$n = @(PasteLines).Count
Chord 0x11 0x56
for ($i = 0; $i -lt 40 -and -not (Test-Path "$folder\p270 b.txt"); $i++) { Start-Sleep -Milliseconds 250 }
$new = @(PasteLines | Select-Object -Skip $n) -join ' || '
Check 'the file is in the folder with its contents' ((Test-Path "$folder\p270 b.txt") -and (Get-Content "$folder\p270 b.txt" -Raw -ErrorAction SilentlyContinue) -match 'contents b') "log: $new"
Check 'no notice that the move failed' ($new -notmatch 'failed') "log: $new"

Case 'a file list alone that names a missing file still gives the notice'
ClipPathOnly "$src\p270 gone.txt"
DeskClick; Start-Sleep -Milliseconds 400
$n = @(PasteLines).Count
Chord 0x11 0x56
Start-Sleep -Seconds 3
$new = @(PasteLines | Select-Object -Skip $n) -join ' || '
Check 'the paste fails with the file-not-found notice' ($new -match 'move to desktop failed.*0x80070002') "log: $new"

Case 'a file that is there is pasted as before'
Set-Content "$src\p270 c.txt" 'contents c'
ClipPathOnly "$src\p270 c.txt"
DeskClick; Start-Sleep -Milliseconds 400
$n = @(PasteLines).Count
Chord 0x11 0x56
for ($i = 0; $i -lt 40 -and -not (Test-Path "$PfDesk\p270 c.txt"); $i++) { Start-Sleep -Milliseconds 250 }
Start-Sleep -Milliseconds 800
$new = @(PasteLines | Select-Object -Skip $n) -join ' || '
Check 'the copy is on the desktop and the original stays' ((Test-Path "$PfDesk\p270 c.txt") -and (Test-Path "$src\p270 c.txt")) "log: $new"
Check 'it went as files, with no word of missing files' ($new -match 'files transferred' -and $new -notmatch 'not on the disk|through the shell') "log: $new"
[Windows.Forms.Clipboard]::Clear()
PfQuit
# The notice of the third case goes with this job.
ClearPfNotices
Remove-Item -Recurse -Force $src, $folder -ErrorAction SilentlyContinue
