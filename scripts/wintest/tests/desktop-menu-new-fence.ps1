# 「新建栅栏」 in the menu of Windows' bare desktop (feedback #359; crates/platform/src/desktop_verb.rs,
# crates/app/src/app/desktop_menu.rs). A portable copy without a test instance's name, as Explorer
# starts what the entry names. Windows 11 (and Server 2025) shows such an entry under "Show more
# options"; Shift with the right button opens that menu at once.
#   --var Part=T  only the pictures of the two menus (with 「新建栅栏」 in Chinese)
#   --var Scale=150  the same in a session at 150 % (under tests/free-placement.sh)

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
$DmKey = 'HKCU:\Software\Classes\DesktopBackground'
$DmMy = "$PfRun\my"; New-Item -ItemType Directory -Force $DmMy | Out-Null
Copy-Item "$PfBin\*" $DmMy -Force
$script:CliExe = "$DmMy\pecofence-cli.exe"
Remove-Item Env:PECOFENCE_INSTANCE -ErrorAction SilentlyContinue
PfUseUser
function DmStart($dir, [string[]]$with = @('--portable')) { Start-Process "$dir\pecofence.exe" -ArgumentList $with -WorkingDirectory $dir; WaitWin 'PecoFence.Control' 25 -Hidden | Out-Null; Start-Sleep -Seconds 4 }
function DmEntry() { $k = Get-Item "$DmKey\Shell\PecoFence.NewFence" -ErrorAction SilentlyContinue; if (-not $k) { return 'none' }; return "$($k.GetValue('MUIVerb')) | $($k.GetValue('Icon')) | $((Get-Item "$DmKey\Shell\PecoFence.NewFence\command" -ErrorAction SilentlyContinue).GetValue(''))" }
function DmWaitEntry($match, $sec = 6) { for ($k = 0; $k -lt $sec * 5; $k++) { $e = DmEntry; if ($e -match $match) { return $e }; Start-Sleep -Milliseconds 200 }; return $e }
# The classic menu of the desktop at a point, by the way a person takes.
function DmMenu($p) {
  CloseMenus
  # Windows 11's menu takes no click while it is still coming up: once more then.
  for ($k = 0; $k -lt 3; $k++) {
    [G]::RClick($p[0], $p[1])
    $m = ShellMenuPoint 'Show more options' 6
    Start-Sleep -Milliseconds 500
    if ($m) { [G]::Click($m[0], $m[1]) }
    $h = MenuWin 3
    if ($h -ne [IntPtr]::Zero) { return $h }
    [G]::Press(0x1B); Start-Sleep -Milliseconds 700
  }
  return [IntPtr]::Zero
}
function DmFences() { return @(IpfJson fence list) | Where-Object { $_ -and $_.kind -ne 'inbox' } }
function DmNew($before) { return @(DmFences | Where-Object { @($before | ForEach-Object { $_.id }) -notcontains $_.id }) | Select-Object -First 1 }
# New > Text Document of the classic menu at a point: where 「桌面」 (自由摆放) shows the new file.
function DesktopNewAt($p) {
  $inbox = @(IpfJson fence list) | Where-Object { $_ -and $_.kind -eq 'inbox' } | Select-Object -First 1
  Ipf fence set $inbox.id freePlacement true | Out-Null
  foreach ($r in @((IpfJson rule list).list)) { Ipf rule remove $r.id | Out-Null }
  Start-Sleep -Seconds 1
  $h = DmMenu $p
  MenuPick '^New$' $h | Out-Null; Start-Sleep -Milliseconds 900
  $sub = @([W]::Tops('#32768')) | Where-Object { (MenuTexts $_) -match 'Text Document' } | Select-Object -First 1
  if (-not $sub) { Log 'no New submenu'; return $null }
  # Whole names: Windows Server 2022 has a Rich Text Document above it.
  MenuPick '^Text Document$' $sub | Out-Null; Start-Sleep -Seconds 3
  [G]::Press(0x1B); Start-Sleep -Milliseconds 700
  $f = IpfJson fence get $inbox.id; if ($f.fence) { $f = $f.fence }
  $it = @(IpfJson item list --fence $inbox.id) | Where-Object { $_ -and $_.fileName -match '^New Text Document' } | Select-Object -First 1
  $c = $f.desktopCells."$($it.id)"
  Log "new file '$($it.fileName)' in cell $($c -join ',')"
  # Gone at once: with the file left there Explorer's own undo did nothing any more afterwards, in
  # this job and in the ones after it (2026-12-22, builds before this row too).
  # No file, no name: the path would be the desktop's own folder, and Remove-Item then asks and waits.
  if (-not $it) { return $null }
  Remove-Item -LiteralPath (Join-Path $PfDesk $it.fileName) -ErrorAction SilentlyContinue
  if (-not $c) { return $null }
  return @([int]($f.windowRect.x + (S 4) + $c[0] * (S 80) + (S 40)), [int]($f.windowRect.y + (S 4) + $c[1] * (S 96) + (S 48)))
}
function DmPick($p) {
  $h = DmMenu $p
  $t = MenuPick '^(New fence|新建栅栏)$' $h
  WaitWin 'PecoFence.Rename' 8 | Out-Null
  Start-Sleep -Milliseconds 700
  return $t
}
# Explorer leaves by its own exit command (start-before-shell.ps1), so Windows starts no new one.
# One that has had a folder window keeps its process and is ended. The new one is started here,
# without the name of a test instance: Explorer gives its environment to what the row starts.
Add-Type 'using System; using System.Runtime.InteropServices; public static class Dm { [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l); }'
function DmExplorerLeaves() {
  [Dm]::PostMessageW([G]::FindWindowW('Shell_TrayWnd', [NullString]::Value), 0x5B4, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
  for ($k = 0; $k -lt 40 -and (Get-Process explorer -ErrorAction SilentlyContinue); $k++) { Start-Sleep -Milliseconds 250 }
  foreach ($p in @(Get-Process explorer -ErrorAction SilentlyContinue)) { & taskkill.exe /f /pid $p.Id 2>&1 | Out-Null }
  Start-Sleep -Seconds 1
  return (-not (Get-Process explorer -ErrorAction SilentlyContinue))
}
function DmExplorerBack() {
  Start-Process explorer.exe
  for ($k = 0; $k -lt 60 -and [G]::FindWindowW('Progman', [NullString]::Value) -eq [IntPtr]::Zero; $k++) { Start-Sleep -Milliseconds 500 }
  Start-Sleep -Seconds 12
}
Remove-Item $DmKey -Recurse -Force -ErrorAction SilentlyContinue
CloseWindows
DmExplorerLeaves | Out-Null; DmExplorerBack

if ($Part -eq 'T') {
  Case 'pictures'
  DmStart $DmMy
  Ipf settings set language zh-CN | Out-Null; Ipf settings set desktopMenuNewFence true | Out-Null
  foreach ($f in (DmFences)) { Ipf fence set $f.id rolled true | Out-Null }
  Start-Sleep -Seconds 2
  $p = FreeSpot 820 260
  [G]::RClick($p[0], $p[1]); Start-Sleep -Seconds 3; Shot 'menu-windows11'
  $m = ShellMenuPoint 'Show more options' 6; [G]::Click($m[0], $m[1]); Start-Sleep -Seconds 1
  $h = MenuWin 6; $pt = MenuPoint $h '^新建栅栏$'; [G]::MoveTo($pt[0], $pt[1]); Shot 'menu-more-options'
  [G]::Click($pt[0], $pt[1]); WaitWin 'PecoFence.Rename' 8 | Out-Null; Start-Sleep -Seconds 1; Shot 'new-fence'
  PfQuit
  Check 'the pictures are made' ($null -ne $pt) ''
} else {
Case 'on as it comes, gone by its setting'
DmStart $DmMy
Ipf settings set language en | Out-Null
# A card at the bottom right would take the right-clicks there.
Ipf settings set featureTips false | Out-Null
CloseNotice | Out-Null
$e = DmWaitEntry '^New fence'
Check 'a new copy has the switch on, and the entry starts this copy' ((Ipf settings get desktopMenuNewFence) -match 'true' -and $e -eq "New fence | $DmMy\pecofence.exe,0 | `"$DmMy\pecofence.exe`" --portable --new-fence") $e
$under = try { [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Software\Classes\DesktopBackground\Shell\PecoFence.NewFence', $true).CreateSubKey('x') | Out-Null; 'an ordinary key' } catch { $_.Exception.InnerException.Message }
Check 'Windows drops the entry with the session (its key is volatile)' ($under -match 'volatile') $under
Ipf settings set desktopMenuNewFence false | Out-Null; Start-Sleep -Milliseconds 700
Check 'switched off, nothing is left in the registry' (-not (Test-Path $DmKey)) (DmEntry)
$spot = FreeRect (S 420) (S 320) (S 760) (S 160)
$at = @(($spot[0] + 20), ($spot[1] + 20))
$h = DmMenu $at; $texts = MenuTexts $h; CloseMenus
Check 'and the desktop''s menu has no such row' ($texts -match 'Refresh' -and $texts -notmatch 'New fence') $texts
# Another program's entry beside ours stays.
New-Item "$DmKey\Shell\Other\command" -Force | Out-Null; Set-ItemProperty "$DmKey\Shell\Other" MUIVerb 'Other program'
Ipf settings set desktopMenuNewFence true | Out-Null
$e = DmWaitEntry 'New fence'
Check 'switched on again, the entry is back' ($e -eq "New fence | $DmMy\pecofence.exe,0 | `"$DmMy\pecofence.exe`" --portable --new-fence") $e

Case 'the row makes a fence where the desktop was clicked'
$before = @(DmFences)
$t = DmPick $at
$new = DmNew $before
$r = $new.windowRect; if (-not $r) { $r = $new.rect }
Check 'its corner is where the right-click was' ($t -and $new -and [Math]::Abs($r.x - $at[0]) -le 2 -and [Math]::Abs($r.y - $at[1]) -le 2) "clicked $($at -join ','); fence '$($new.title)' $($r.x),$($r.y) $($r.w)x$($r.h)"
[G]::Type('Work'); [G]::Press(0x0D); Start-Sleep -Milliseconds 900
$named = DmFences | Where-Object { $_.id -eq $new.id }
Check 'its name box has the keyboard' ($named.title -eq 'Work') "title '$($named.title)'; in front: $(Fg)"
Check 'one PecoFence runs and no settings window opened' (@(Get-Process pecofence).Count -eq 1 -and -not [G]::IsWindowVisible([G]::FindWindowW('PecoFence.Settings', [NullString]::Value))) "$(@(Get-Process pecofence).Count) processes"
Chord 0x11 0x5A; Start-Sleep -Seconds 1
Check 'Ctrl+Z takes the new fence away' (-not (DmFences | Where-Object { $_.id -eq $new.id })) "$(@(DmFences | ForEach-Object { $_.title }) -join ', ')"
$pt = DesktopNewAt $at
Check 'a new file from the same menu lands at the right-click too' ($pt -and [Math]::Abs($pt[0] - $at[0]) -le (S 90) -and [Math]::Abs($pt[1] - $at[1]) -le (S 110)) "clicked $($at -join ','); the icon's cell is at $($pt -join ',')"
$wa = [Windows.Forms.Screen]::PrimaryScreen.WorkingArea
$edge = FreeSpot ($wa.Right - 30) ($wa.Bottom - 30) 20
$before = @(DmFences); DmPick $edge | Out-Null; [G]::Press(0x1B); Start-Sleep -Milliseconds 700
$new = DmNew $before; $r = $new.windowRect; if (-not $r) { $r = $new.rect }
Check 'near the corner of the screen it stays inside the work area' ($new -and ($r.x + $r.w) -le $wa.Right -and ($r.y + $r.h) -le $wa.Bottom -and $r.x -ge $wa.Left) "clicked $($edge -join ','); $($r.x),$($r.y) $($r.w)x$($r.h) in $wa"
$beside = FreeSpot ($r.x - (S 60)) ($r.y + (S 40)) 15
$before = @(DmFences); DmPick $beside | Out-Null; [G]::Press(0x1B); Start-Sleep -Milliseconds 700
$new2 = DmNew $before; $q = $new2.windowRect; if (-not $q) { $q = $new2.rect }
Check 'where it has no room it takes the nearest free place' ($new2 -and (($q.x + $q.w) -le $r.x -or $q.x -ge ($r.x + $r.w) -or ($q.y + $q.h) -le $r.y -or $q.y -ge ($r.y + $r.h))) "clicked $($beside -join ','); $($q.x),$($q.y) $($q.w)x$($q.h) beside $($r.x),$($r.y) $($r.w)x$($r.h)"

Case 'the entry follows the language, the end and the folder'
Ipf settings set language zh-CN | Out-Null
$e = DmWaitEntry '新建栅栏'; Check 'its caption changes with the interface language' ($e -match '^新建栅栏 ') $e
TrayPick '^(Exit|退出) PecoFence' | Out-Null; WaitNoPf | Out-Null
Check 'PecoFence ended: the entry is gone and the other program''s stays' ((DmEntry) -eq 'none' -and (Test-Path "$DmKey\Shell\Other")) (DmEntry)
Remove-Item "$DmKey\Shell\Other" -Recurse -Force
$moved = "$PfRun\moved"; Move-Item $DmMy $moved; $script:CliExe = "$moved\pecofence-cli.exe"
DmStart $moved
$e = DmWaitEntry 'moved'; Check 'started from another folder, the entry starts the copy there' ($e -match [regex]::Escape("$moved\pecofence.exe`" --portable --new-fence")) $e
Get-Process pecofence-watchdog, pecofence -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep -Seconds 1
Check 'a copy that is ended by force leaves it' ((DmEntry) -match 'moved') (DmEntry)
$spot = FreeSpot (S 900) (S 300)
$h = DmMenu $spot; $t = MenuPick '^新建栅栏$' $h
WaitWin 'PecoFence.Control' 25 -Hidden | Out-Null; $box = (WaitWin 'PecoFence.Rename' 15) -ne [IntPtr]::Zero
Check 'and the row then starts PecoFence, which makes the fence' ($t -and $box) "row '$t', name box $box"
[G]::Press(0x1B); Start-Sleep -Milliseconds 700

Case 'two copies in two folders'
$second = "$PfRun\second"; New-Item -ItemType Directory -Force $second | Out-Null; Copy-Item "$PfBin\*" $second -Force
Start-Process "$second\pecofence.exe" -ArgumentList '--portable' -WorkingDirectory $second; Start-Sleep -Seconds 5
[Dm]::PostMessageW([G]::FindWindowW('PecoFence.Settings', [NullString]::Value), 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
Check 'the second one started beside the first leaves the entry as it is' ((DmEntry) -match [regex]::Escape("$moved\pecofence.exe`" --portable") -and @(Get-Process pecofence).Count -eq 1) (DmEntry)
Get-Process pecofence-watchdog, pecofence -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep -Seconds 1
$script:CliExe = "$second\pecofence-cli.exe"
DmStart $second
$e = DmWaitEntry 'second'; Check 'started after a crash of the first, it has the entry' ($e -match [regex]::Escape("$second\pecofence.exe`" --portable --new-fence")) $e
PfQuit
Check 'its end takes the entry away' (-not (Test-Path $DmKey)) (DmEntry)

Case 'a start while Explorer is not there yet'
if (-not (DmExplorerLeaves)) { Log 'Explorer did not leave' }
Start-Process "$second\pecofence.exe" -ArgumentList '--portable' -WorkingDirectory $second; Start-Sleep -Seconds 6
$gone = -not (Get-Process explorer -ErrorAction SilentlyContinue)
DmExplorerBack
$e = DmWaitEntry 'second' 20
Ipf settings set featureTips false | Out-Null; CloseNotice | Out-Null; CloseWindows
$spot = FreeSpot (S 900) (S 300); $before = @(DmFences)
$t = DmPick $spot; $new = DmNew $before; [G]::Press(0x1B); Start-Sleep -Milliseconds 700
Check 'the entry is there and its row makes a fence' ($gone -and $e -match 'second' -and $t -and $new) "no Explorer at the start: $gone; $e; fence '$($new.title)'"

Case 'the folder deleted after a crash'
Get-Process pecofence-watchdog, pecofence -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep -Seconds 2
Remove-Item $second -Recurse -Force -ErrorAction SilentlyContinue
$h = DmMenu $spot; $t = MenuPick '^(New fence|新建栅栏)$' $h; Start-Sleep -Seconds 3
$boxes = @([W]::Tops('#32770')); $front = Fg; Shot 'folder-deleted'
# Windows 11 says nothing; Windows Server 2022 has a box of its own, 'explorer.exe: Application not found'.
$says = [Environment]::OSVersion.Version.Build -lt 22000
Check 'the row stands until the session ends; a click on it does nothing (before Windows 11: Windows says that the program is not there)' ((-not (Test-Path "$second\pecofence.exe")) -and $t -and $(if ($says) { $boxes.Count -le 1 -and $front -match 'explorer\.exe|Progman|WorkerW' } else { $boxes.Count -eq 0 -and $front -match 'Progman|WorkerW' })) "row '$t'; $($boxes.Count) boxes; in front: $front"
if ($says -and $boxes.Count) { [G]::Press(0x1B); Start-Sleep -Milliseconds 700 }
$script:CliExe = "$moved\pecofence-cli.exe"
DmStart $moved
$e = DmWaitEntry 'moved'; Check 'the next start of any copy takes the entry over' ($e -match [regex]::Escape("$moved\pecofence.exe`"")) $e
PfQuit
Check 'nothing is left after its end' (-not (Test-Path $DmKey)) "$(@(Get-ChildItem $DmKey -Recurse -ErrorAction SilentlyContinue | ForEach-Object { $_.Name }) -join ', ')"
$bad = @(Get-Content (UserLog) | Select-String ' (ERROR|WARN) ' | Where-Object { $_ -notmatch 'stale icons-hidden marker|wallpaper unavailable at startup|no icon host found' } | Select-Object -First 3)
Check 'no error in the log' ($bad.Count -eq 0) "$bad"
ScaleBack
}
