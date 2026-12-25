# Feedback #225 ("无法创建文件夹 文件系统错误（16389）" at 新建 › 文件夹 on the desktop): Windows
# 11's desktop menu makes what its New makes inside the icon that is selected in the desktop's
# icon list when the menu opens. A list on screen takes its selection away at the press that
# opens the menu; the list PecoFence hides keeps it, and it gets one whenever Explorer's desktop
# takes a drop (the file let go there is selected). With a file selected the menu ends in
# Explorer's box "Unable to create folder ... File system error (16389)"; with a folder selected
# the new folder lands unseen inside that folder. PecoFence takes the selection of the hidden
# list away as soon as the list reports one.
#   A  a file dragged from a File Explorer window onto the bare desktop, then the desktop menu's
#      New > Folder: the folder is made on the desktop, no box
#   B  the same with a folder dragged there: the new folder is on the desktop, not inside it
#   C  a selection the hidden list gets in any other way (made through the view here) is gone
#      within two seconds
#   D  Windows' icons shown: a selection of theirs stays (it is the user's)
# An English box (the menu rows New and Folder).
trap { PfTrap $_; continue }
. C:\pf\kit\deskicons.ps1
$Src = "$PfRun\fb225-src"
function HsClean() { Get-ChildItem -LiteralPath $PfDesk -Force -ErrorAction SilentlyContinue | Where-Object { $_.Name -like 'fb225*' -or $_.Name -like 'New folder*' } | Remove-Item -Recurse -Force -ErrorAction SilentlyContinue }
function HsDirs() { return @(Get-ChildItem -LiteralPath $PfDesk -Directory -Force -ErrorAction SilentlyContinue | ForEach-Object Name) }
# Clicks the row of an open menu of Windows by its name (Windows 11's menu, or the classic one).
function HsMenuClick($name) {
  $cond = New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::NameProperty, $name)
  try { $null = [Windows.Automation.AutomationElement]::RootElement.FindAll([Windows.Automation.TreeScope]::Children, [Windows.Automation.Condition]::TrueCondition) } catch { }
  for ($i = 0; $i -lt 12; $i++) {
    foreach ($h in @([W]::Tops('Microsoft.UI.Content.PopupWindowSiteBridge')) + @([W]::Tops('XamlExplorerHostIslandWindow_WASDK')) + @([W]::Tops('#32768'))) {
      try { $e = [Windows.Automation.AutomationElement]::FromHandle($h).FindFirst([Windows.Automation.TreeScope]::Descendants, $cond) } catch { $e = $null }
      if ($e) { $r = $e.Current.BoundingRectangle; if ($r.Width -gt 0) { [G]::Click([int]($r.X + $r.Width / 2), [int]($r.Y + $r.Height / 2)); return $true } }
    }
    foreach ($h in @([W]::Tops('#32768'))) { $p = MenuPoint $h "^$([regex]::Escape($name))$"; if ($p) { [G]::Click($p[0], $p[1]); return $true } }
    Start-Sleep -Milliseconds 300
  }
  Log "menu row '$name' not found"
  return $false
}
# Explorer's message boxes on screen: their titles; each is closed.
function HsBoxes() {
  $out = @()
  foreach ($h in @([W]::Tops('#32770'))) {
    if (-not [G]::IsWindowVisible($h) -or [W]::ProcOf($h) -ne 'explorer') { continue }
    $out += [W]::Title($h)
    [L]::PostMessageW($h, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
    Start-Sleep -Milliseconds 500
  }
  return ($out -join ' | ')
}
# $name (a file or a folder of $Src) dragged from a File Explorer window onto the bare desktop.
function HsDrop($name) {
  Start-Process explorer.exe $Src
  $w = $null
  for ($k = 0; $k -lt 30 -and -not $w; $k++) { Start-Sleep -Milliseconds 300; $w = @((New-Object -ComObject Shell.Application).Windows()) | Where-Object { try { $_.Document.Folder.Self.Path -eq $Src } catch { $false } } | Select-Object -First 1 }
  if (-not $w) { Log 'no File Explorer window'; return $false }
  [L]::MoveWindow([IntPtr]$w.HWND, 60, 60, 760, 460, $true) | Out-Null
  Start-Sleep -Seconds 2
  $li = New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::ControlTypeProperty, [Windows.Automation.ControlType]::ListItem)
  $row = @([Windows.Automation.AutomationElement]::FromHandle([IntPtr]$w.HWND).FindAll([Windows.Automation.TreeScope]::Descendants, $li)) | Where-Object { $_.Current.Name -like "$([IO.Path]::GetFileNameWithoutExtension($name))*" } | Select-Object -First 1
  $to = FreeSpot 1150 640
  if ($row -and $to) { $r = $row.Current.BoundingRectangle; DragTo ([int]($r.X + 30)) ([int]($r.Y + $r.Height / 2)) $to[0] $to[1] 25 }
  $there = $false
  for ($k = 0; $k -lt 20 -and -not $there; $k++) { $there = Test-Path -LiteralPath (Join-Path $PfDesk $name); if (-not $there) { Start-Sleep -Milliseconds 250 } }
  Start-Sleep -Seconds 2
  try { $w.Quit() } catch { }
  Start-Sleep -Milliseconds 800
  return $there
}
# The desktop menu's New > Folder at a bare spot: what it made on the desktop, what anywhere
# under the desktop, and Explorer's boxes.
function HsNewFolder() {
  $before = HsDirs
  $under = @(Get-ChildItem -LiteralPath $PfDesk -Recurse -Directory -Force -ErrorAction SilentlyContinue | ForEach-Object FullName)
  $p = FreeSpot 700 620
  [G]::RClick($p[0], $p[1]); Start-Sleep -Milliseconds 1300
  $ok = HsMenuClick 'New'; Start-Sleep -Milliseconds 900
  $ok = $ok -and (HsMenuClick 'Folder'); Start-Sleep -Milliseconds 2500
  $made = @(HsDirs | Where-Object { $before -notcontains $_ })
  $inside = @(Get-ChildItem -LiteralPath $PfDesk -Recurse -Directory -Force -ErrorAction SilentlyContinue | ForEach-Object FullName | Where-Object { $under -notcontains $_ } | ForEach-Object { $_.Substring($PfDesk.Length + 1) })
  $boxes = HsBoxes
  if (-not $ok) { for ($i = 0; $i -lt 3; $i++) { [G]::Press(0x1B); Start-Sleep -Milliseconds 300 } }
  # Esc ends the name box of the new folder.
  [G]::Press(0x1B); Start-Sleep -Milliseconds 700
  foreach ($d in $inside) { Remove-Item -LiteralPath (Join-Path $PfDesk $d) -Recurse -Force -ErrorAction SilentlyContinue }
  Start-Sleep -Milliseconds 1500
  return @{ ok = $ok; made = $made; inside = $inside; boxes = $boxes }
}
function HsWaitNoSelection($sec = 3) {
  for ($k = 0; $k -lt $sec * 5; $k++) { if (-not [DeskIcons]::Selected()) { return $true }; Start-Sleep -Milliseconds 200 }
  return $false
}

Case 'setup'
CloseWindows
HsClean
Remove-Item -Recurse -Force $Src -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $Src, "$Src\fb225 folder" | Out-Null
Set-Content -LiteralPath "$Src\fb225 file.txt" 'x'
DeskFile 'fb225 stays.txt' | Out-Null
PfStart
Start-Sleep -Seconds 5
Check 'a fresh start hides Windows'' own desktop icons' (-not [W]::IconsVisible()) "Windows icons shown=$([W]::IconsVisible()); selected: '$([DeskIcons]::Selected())'"

Case 'A a file dragged from File Explorer onto the bare desktop'
$there = HsDrop 'fb225 file.txt'
Check 'the file is on the desktop' $there "in '$(ItemFence 'fb225 file.txt')'"
$none = HsWaitNoSelection
Check 'the hidden icon list has no selected icon after the drop' $none "selected: '$([DeskIcons]::Selected())'"
$line = PfWaitLog 'hidden desktop icons were selected' 3
Check 'the log says the selection was taken away' ([bool]$line) "$($line -replace '^\S+\s+\S+\s+', '')"
$n = HsNewFolder
Check 'the desktop menu''s New > Folder makes the folder on the desktop' ($n.ok -and $n.made.Count -eq 1) "menu taken=$($n.ok); made on the desktop: '$($n.made -join ', ')'; new under the desktop: '$($n.inside -join ', ')'"
Check 'Explorer shows no "Unable to create folder" box' (-not $n.boxes) "boxes: '$($n.boxes)'"

Case 'B a folder dragged from File Explorer onto the bare desktop'
$there = HsDrop 'fb225 folder'
Check 'the folder is on the desktop' $there "in '$(ItemFence 'fb225 folder')'"
[void](HsWaitNoSelection)
$n = HsNewFolder
Check 'New > Folder makes the folder on the desktop, not inside the folder let go there' ($n.ok -and $n.made.Count -eq 1 -and $n.inside.Count -eq 1) "menu taken=$($n.ok); made on the desktop: '$($n.made -join ', ')'; new under the desktop: '$($n.inside -join ', ')'; boxes: '$($n.boxes)'"

Case 'C a selection of the hidden list from any other source'
$hr = [DeskIcons]::Select('fb225 stays.txt', 1)
$none = HsWaitNoSelection 2
Check 'an icon selected through the view loses the selection within 2 s' ($hr -eq 'hr=0x0' -and $none) "select: $hr; selected now: '$([DeskIcons]::Selected())'"

Case 'D Windows'' icons shown: their selection stays'
Pf settings set hideRealIcons false | Out-Null
Start-Sleep -Seconds 3
$hr = [DeskIcons]::Select('fb225 stays.txt', 1)
Start-Sleep -Seconds 2
$sel = [DeskIcons]::Selected()
Check 'an icon selected while Windows shows its icons stays selected' ([W]::IconsVisible() -and $sel -like 'fb225 stays*') "Windows icons shown=$([W]::IconsVisible()); select: $hr; selected after 2 s: '$sel'"
[void][DeskIcons]::Select('', 4)
Pf settings set hideRealIcons true | Out-Null
Start-Sleep -Seconds 3

Case 'cleanup'
PfQuit
HsClean
Remove-Item -Recurse -Force $Src -ErrorAction SilentlyContinue
