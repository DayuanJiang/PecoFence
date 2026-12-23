# 「新建栅栏」 in Windows' desktop menu, the Store edition (feedback #359): the command the package declares
# (packaging/msix/AppxManifest.xml, crates/deskmenu, crates/app/src/app/desktop_menu.rs). The build's files as a
# loose package with the Store's identity (developer mode: run.sh --devmode), the startup task taken out of the
# manifest so that nothing starts at a sign-in. The row stands in Windows 11's menu itself, on the desktop alone and
# while PecoFence runs with the setting on. Before Windows 11 22H2 there is none (on such a box one short case runs).
# Manual (not in the suite's own runs): it registers a package for pf.
#   run.sh --devmode --extra packaging/msix scripts/wintest/tests/store-desktop-menu.ps1
#   --var Part=T  only the pictures (with 「新建栅栏」 in Chinese)
#   --var Msix=<path>  a packed, test-signed package on the box instead of the loose one (its certificate trusted there,
#                      the startup task taken out of its manifest before packing)
$PfAllowLogErrors = $true
trap { PfTrap $_; continue }
$Pkg = "$env:USERPROFILE\pf-store-pkg"
$Pfn = 'DayuanJiang.PecoFence_0bme5nfnaj27p'
$PkgData = "$env:LOCALAPPDATA\Packages\$Pfn"
$HasPlace = [Environment]::OSVersion.Version.Build -ge 22621
Remove-Item Env:\PECOFENCE_INSTANCE, Env:\RUST_LOG -ErrorAction SilentlyContinue
PfUseUser
function StoreQuit() {
  $h = [G]::FindWindowW('PecoFence.Control', [NullString]::Value); $r = [IntPtr]::Zero
  if ($h -ne [IntPtr]::Zero) { [G]::SendMessageTimeoutW($h, 0x11, [IntPtr]0, [IntPtr]1, 2, 5000, [ref]$r) | Out-Null; [G]::SendMessageTimeoutW($h, 0x16, [IntPtr]1, [IntPtr]1, 2, 5000, [ref]$r) | Out-Null }
  for ($i = 0; $i -lt 40 -and (Get-Process pecofence -ErrorAction SilentlyContinue); $i++) { Start-Sleep -Milliseconds 250 }
  Get-Process pecofence, pecofence-watchdog, pecofence-shell -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
}
function StoreOut() { StoreQuit; Get-AppxPackage DayuanJiang.PecoFence -ErrorAction SilentlyContinue | Remove-AppxPackage -ErrorAction SilentlyContinue }
function StoreIn() {
  if ($Msix) { try { Add-AppxPackage $Msix -ErrorAction Stop; return '' } catch { return "$_" } }
  New-Item -ItemType Directory -Force "$Pkg\Assets" | Out-Null
  Copy-Item "$PfBin\*.exe", "$PfBin\*.dll" $Pkg -Force
  Add-Type -AssemblyName System.Drawing
  $bmp = New-Object Drawing.Bitmap 150, 150; $g = [Drawing.Graphics]::FromImage($bmp); $g.Clear([Drawing.Color]::RoyalBlue); $g.Dispose()
  foreach ($n in 'StoreLogo', 'Square150x150Logo', 'Square44x44Logo', 'Wide310x150Logo', 'SmallTile', 'LargeTile', 'SplashScreen') { $bmp.Save("$Pkg\Assets\$n.png", [Drawing.Imaging.ImageFormat]::Png) }
  $bmp.Dispose()
  $ver = (Get-Item "$Pkg\pecofence.exe").VersionInfo.ProductVersion -replace '^(\d+\.\d+\.\d+).*$', '$1'
  $m = [IO.File]::ReadAllText("$PfExtra\AppxManifest.xml")
  $m = $m -replace '__IDENTITY_NAME__', 'DayuanJiang.PecoFence' -replace '__IDENTITY_PUBLISHER__', 'CN=94E0B5CF-FE67-4C83-862C-83AAB7BFABF1' -replace '__VERSION__', "$ver.0" -replace '__PUBLISHER_DISPLAY_NAME__', 'PecoFence test' -replace 'ms-resource:SettingsEntry', 'PecoFence Settings'
  $m = [regex]::Replace($m, '(?s)<desktop:Extension Category="windows.startupTask".*?</desktop:Extension>', '')
  [IO.File]::WriteAllText("$Pkg\AppxManifest.xml", $m)
  try { Add-AppxPackage -Register "$Pkg\AppxManifest.xml" -ErrorAction Stop; return '' } catch { return "$_" }
}
function StoreStart() {
  Start-Process explorer.exe "shell:AppsFolder\$Pfn!PecoFence"
  WaitWin 'PecoFence.Control' 60 -Hidden | Out-Null; Start-Sleep -Seconds 5
  $script:CliExe = "$env:LOCALAPPDATA\Microsoft\WindowsApps\$Pfn\pecofence-cli.exe"
}
function StoreLog() { return "$PkgData\LocalCache\Local\PecoFence\pecofence.log" }
function EscAll() { for ($i = 0; $i -lt 3; $i++) { [G]::Press(0x1B); Start-Sleep -Milliseconds 300 } }
# The rows of the menu that a right-click opens: Windows 11's own menu, or the classic one.
function RowsNow($sec = 5) {
  $item = New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::ControlTypeProperty, [Windows.Automation.ControlType]::MenuItem)
  for ($i = 0; $i -lt $sec * 4; $i++) {
    $m = @([W]::Tops('#32768')); if ($m.Count) { return (MenuTexts $m[0]) }
    foreach ($h in @(@([W]::Tops('Microsoft.UI.Content.PopupWindowSiteBridge')) + @([W]::Tops('XamlExplorerHostIslandWindow_WASDK')))) {
      $rows = @([Windows.Automation.AutomationElement]::FromHandle($h).FindAll([Windows.Automation.TreeScope]::Descendants, $item) | ForEach-Object { $_.Current.Name } | Where-Object { $_ })
      if ($rows.Count -ge 3) { return ($rows -join ' | ') }
    }
    Start-Sleep -Milliseconds 250
  }
  return 'no menu'
}
# A right-click at a point and the rows it shows, one second after the menu is there; the menu closes again.
function RightRows($p) { [G]::RClick($p[0], $p[1]); $null = RowsNow; Start-Sleep -Milliseconds 1000; $t = RowsNow; EscAll; return $t }
# The same with Shift: the classic menu (Windows 11's 「显示更多选项」) at once.
function ClassicRows($p) { [G]::KeyDown(0x10); [G]::RClick($p[0], $p[1]); $h = MenuWin 6; [G]::KeyUp(0x10); $t = MenuTexts $h; CloseMenus; return $t }
function StoreFences() { return @(IpfJson fence list) | Where-Object { $_ -and $_.kind -ne 'inbox' } }
function NewOne($before) { return @(StoreFences | Where-Object { @($before | ForEach-Object { $_.id }) -notcontains $_.id }) | Select-Object -First 1 }
function RectOf($f) { if ($f.windowRect) { return $f.windowRect }; return $f.rect }
function NameBox() { $h = WaitWin 'PecoFence.Rename' 8; Start-Sleep -Milliseconds 700; return ($h -ne [IntPtr]::Zero) }
function FolderAt($path) { Start-Process explorer.exe $path; Start-Sleep -Seconds 4; $x = @([W]::Tops('CabinetWClass'))[0]; [L]::MoveWindow($x, 120, 260, 900, 560, $true) | Out-Null; Start-Sleep -Seconds 1; return @(820, 740) }
function Surrogates() { return @(Get-CimInstance Win32_Process -Filter "Name='dllhost.exe'" | Where-Object { $_.CommandLine -match '8F6B1D3C' }) }

Case 'the package'
CloseWindows; StoreOut
Remove-Item -Recurse -Force $Pkg, $PkgData, "$env:APPDATA\PecoFence", "$env:LOCALAPPDATA\PecoFence" -ErrorAction SilentlyContinue
$err = StoreIn; $p = Get-AppxPackage DayuanJiang.PecoFence
Check 'the package with the menu command installs' ($p -and $p.PackageFamilyName -eq $Pfn) "$($p.PackageFullName) $($p.SignatureKind) $err"
# (Windows takes a new package's menu commands over a few seconds later.)
Start-Sleep -Seconds 12

if ($Part -eq 'T') {
  Case 'pictures'
  StoreStart
  Ipf settings set language zh-CN | Out-Null; Ipf settings set featureTips false | Out-Null; CloseNotice | Out-Null
  # (The first tip's card is up already: its close box.)
  $c = @([W]::Tops('PecoFence.Notice') + [W]::Tops('PecoFence.Tip'))[0]; if ($c) { $r = Rect $c; [G]::Click($r.R - 24, $r.T + 24); Start-Sleep -Seconds 1 }
  $at = FreeSpot 820 420
  [G]::RClick($at[0], $at[1]); $r = ShellMenuPoint '新建栅栏' 6; Start-Sleep -Milliseconds 800; if ($r) { [G]::MoveTo($r[0], $r[1]) }; Start-Sleep -Milliseconds 700; Shot 'menu'
  if ($r) { [G]::Click($r[0], $r[1]) }; $null = NameBox; Start-Sleep -Milliseconds 700; Shot 'new-fence'; [G]::Press(0x0D); Start-Sleep -Seconds 1
  $f = FolderAt $PfDesk; [G]::RClick($f[0], $f[1]); $null = RowsNow; Start-Sleep -Seconds 1; Shot 'folder-window'; EscAll; CloseWindows
  Check 'the pictures are made' ($null -ne $r) ''
} elseif (-not $HasPlace) {
Case 'a Windows without a place for it'
StoreStart
Ipf settings set language en | Out-Null; Ipf settings set featureTips false | Out-Null; CloseNotice | Out-Null
$at = FreeSpot 700 400
$t = RightRows $at; $c = ClassicRows $at
Check 'PecoFence runs and the desktop''s menu has no row of ours' (@([W]::Tops('PecoFence.Fence')).Count -gt 0 -and $t -match 'Refresh' -and "$t $c" -notmatch 'New fence') "$t; with Shift: $c"
$lines = @(Get-Content (StoreLog) -Encoding UTF8 -ErrorAction SilentlyContinue)
Check 'its log does not say that one is offered, and has no error' ($lines.Count -gt 0 -and -not @($lines | Where-Object { $_ -match "offered to Windows' desktop menu" -or $_ -cmatch ' ERROR |panicked' }).Count) "$($lines.Count) lines"
Start-Process explorer.exe "shell:AppsFolder\$Pfn!PecoFenceSettings"; $s = WaitWin 'PecoFence.Settings' 30; Start-Sleep -Seconds 5
# (The page's names come some time after the first question for them.)
$names = @(); for ($k = 0; $k -lt 20 -and -not ($names -match 'New fence').Count; $k++) { Start-Sleep -Milliseconds 700; $names = @([Windows.Automation.AutomationElement]::FromHandle($s).FindAll([Windows.Automation.TreeScope]::Descendants, [Windows.Automation.Condition]::TrueCondition) | ForEach-Object { $_.Current.Name }) }
Check 'and Settings does not show the switch' (($names -match 'New fence').Count -gt 0 -and -not ($names -match 'desktop.s right-click menu').Count) "$(@($names -match 'New fence|right-click' | Select-Object -Unique) -join ' | ')"
} else {
Case 'installed, PecoFence not running'
$at = FreeSpot 700 400
$t = RightRows $at
Check 'the desktop''s menu has no row of ours' ($t -match 'Refresh' -and $t -notmatch 'fence') $t
$t = ClassicRows $at
Check 'nor has the classic one' ($t -match 'Refresh' -and $t -notmatch 'fence') $t

Case 'on the desktop'
StoreStart
Ipf settings set language en | Out-Null; Ipf settings set featureTips false | Out-Null; CloseNotice | Out-Null
$spot = FreeRect 420 320 700 160; $at = @(($spot[0] + 20), ($spot[1] + 20))
[G]::Click($at[0], $at[1]); Start-Sleep -Milliseconds 400
# The first menu after an install or an update can lack the row: Windows does not ask a new command then.
Log "the first menu: $(RightRows $at)"
$t = RightRows $at
Check 'the row is in the menu itself, once' (([regex]::Matches($t, 'New fence')).Count -eq 1) $t
$t = ClassicRows $at
Check 'and in the classic one, once' (([regex]::Matches($t, 'New fence')).Count -eq 1) $t
$before = @(StoreFences)
[G]::RClick($at[0], $at[1]); $r = ShellMenuPoint 'New fence' 6; Start-Sleep -Milliseconds 700; Shot 'menu'
if ($r) { [G]::Click($r[0], $r[1]) }
$box = NameBox; Shot 'new-fence'
$new = NewOne $before; $q = RectOf $new
Check 'a click makes a fence whose corner is where the right-click was' ($box -and $new -and [Math]::Abs($q.x - $at[0]) -le 2 -and [Math]::Abs($q.y - $at[1]) -le 2) "clicked $($at -join ','); fence '$($new.title)' $($q.x),$($q.y) $($q.w)x$($q.h)"
[G]::Type('Work'); [G]::Press(0x0D); Start-Sleep -Milliseconds 900
$named = StoreFences | Where-Object { $_.id -eq $new.id }
Check 'its name box has the keyboard' ($named.title -eq 'Work') "title '$($named.title)'; in front: $(Fg)"
Check 'one PecoFence runs and no settings window opened' (@(Get-Process pecofence).Count -eq 1 -and -not [G]::IsWindowVisible([G]::FindWindowW('PecoFence.Settings', [NullString]::Value))) "$(@(Get-Process pecofence).Count) processes"
Chord 0x11 0x5A; Start-Sleep -Seconds 1
Check 'Ctrl+Z takes the new fence away' (-not (StoreFences | Where-Object { $_.id -eq $new.id })) "$(@(StoreFences | ForEach-Object { $_.title }) -join ', ')"
$before = @(StoreFences)
[G]::KeyDown(0x10); [G]::RClick($at[0], $at[1]); $h = MenuWin 6; [G]::KeyUp(0x10); Shot 'classic'; $null = MenuPick '^New fence$' $h
$box = NameBox; [G]::Type('Classic'); [G]::Press(0x0D); Start-Sleep -Milliseconds 900; $new = NewOne $before; $q = RectOf $new
Check 'the classic menu''s row does the same' ($box -and $new.title -eq 'Classic' -and [Math]::Abs($q.x - $at[0]) -le 2 -and [Math]::Abs($q.y - $at[1]) -le 2) "fence '$($new.title)' $($q.x),$($q.y)"
if ($new) { Ipf fence delete $new.id | Out-Null }
$before = @(StoreFences)
[G]::Click($at[0], $at[1]); Start-Sleep -Milliseconds 400
[G]::KeyDown(0x10); [G]::Press(0x79); [G]::KeyUp(0x10); $r = ShellMenuPoint 'New fence' 6; Start-Sleep -Milliseconds 500; if ($r) { [G]::Click($r[0], $r[1]) }
$box = NameBox; [G]::Type('Keys'); [G]::Press(0x0D); Start-Sleep -Milliseconds 900; $new = NewOne $before
Check 'and so does the menu opened by Shift+F10' ($box -and $new.title -eq 'Keys') "fence '$($new.title)'"
if ($new) { Ipf fence delete $new.id | Out-Null }
$first = @(); foreach ($i in 1..3) { for ($k = 0; $k -lt 60 -and @(Surrogates).Count; $k++) { Start-Sleep -Milliseconds 500 }; $left = @(Surrogates).Count; [G]::RClick($at[0], $at[1]); $null = RowsNow; Start-Sleep -Milliseconds 1000; $first += "$left $([bool]((RowsNow) -match 'New fence'))"; EscAll }
Check 'the first right-click after Windows ended its helper process shows the row too' (($first -join ',') -eq '0 True,0 True,0 True') "helper processes before, row: $($first -join ', ')"

Case 'beside and in folder windows'
$f = FolderAt $PfDesk
$t = RightRows $f; Shot 'folder-window'
Check 'the Desktop folder in a window has no row' ($t -match 'Properties' -and $t -notmatch 'New fence') $t
$t = ClassicRows $f
Check 'nor in its classic menu' ($t -match 'Properties' -and $t -notmatch 'New fence') $t
$side = FreeSpot 1200 700
$t = RightRows $side
Check 'the desktop beside that window has it' ($t -match 'New fence') $t
$t = RightRows $f
Check 'back in the window it is not there' ($t -match 'Properties' -and $t -notmatch 'New fence') $t
CloseWindows
$f = FolderAt "$env:USERPROFILE\Documents"
$t = RightRows $f
Check 'another folder has none' ($t -match 'Properties' -and $t -notmatch 'New fence') $t
CloseWindows
Start-Process notepad.exe; Start-Sleep -Seconds 4; Chord 0x11 0x4F
for ($k = 0; $k -lt 40 -and -not @([W]::Tops('#32770')).Count; $k++) { Start-Sleep -Milliseconds 250 }
$d = @([W]::Tops('#32770'))[0]; Start-Sleep -Seconds 2; $r = Rect $d
[G]::RClick($r.R - 60, $r.B - 170); Start-Sleep -Milliseconds 1500; $t = RowsNow 2; Shot 'file-dialog'; EscAll
Check 'the file list of another program''s dialog has none' ($t -ne 'no menu' -and $t -notmatch 'New fence') $t
Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue; CloseWindows

Case 'the switch, the language and the end'
Ipf settings set desktopMenuNewFence false | Out-Null; Start-Sleep -Milliseconds 700
$t = RightRows $at
Check 'switched off, the row is gone' ($t -match 'Refresh' -and $t -notmatch 'New fence') $t
Ipf settings set desktopMenuNewFence true | Out-Null; Start-Sleep -Milliseconds 700
$t = RightRows $at
Check 'switched on, it is back' ($t -match 'New fence') $t
$key = Test-Path 'HKCU:\Software\Classes\DesktopBackground\Shell\PecoFence.NewFence'
Check 'nothing of it is in the registry of the other editions' (-not $key) "$key"
Ipf settings set language zh-CN | Out-Null; Start-Sleep -Milliseconds 900
$t = RightRows $at
Check 'its text follows the interface language' ($t -match '新建栅栏' -and $t -notmatch 'New fence') $t
Get-Process pecofence-watchdog, pecofence -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep -Seconds 1
$t = RightRows $at
Check 'a PecoFence that is ended by force has no row' ($t -match 'Refresh' -and $t -notmatch '新建栅栏') $t
StoreStart
$t = RightRows $at
Check 'started again, the row is back' ($t -match '新建栅栏') $t
Copy-Item (StoreLog) "$PfRun\logs-store-desktop-menu.log" -Force -ErrorAction SilentlyContinue
$lines = @(Get-Content (StoreLog) -Encoding UTF8 -ErrorAction SilentlyContinue)
Check 'the log says that the row is offered, and has no error' (@($lines | Where-Object { $_ -match "offered to Windows' desktop menu" }).Count -ge 1 -and -not @($lines | Where-Object { $_ -cmatch ' ERROR |panicked' }).Count) "$(@($lines | Where-Object { $_ -match "offered to Windows' desktop menu" }).Count) lines"
StoreQuit
$t = RightRows $at
Check 'after its end there is none' ($t -match 'Refresh' -and $t -notmatch '新建栅栏') $t
# The ZIP edition running while the package is installed: its own entry, in the classic menu alone.
$zip = "$PfRun\zip"; New-Item -ItemType Directory -Force $zip | Out-Null; Copy-Item "$PfBin\*.exe", "$PfBin\WebView2Loader.dll" $zip
Start-Process "$zip\pecofence.exe" -ArgumentList '--portable' -WorkingDirectory $zip; WaitWin 'PecoFence.Control' 25 -Hidden | Out-Null; Start-Sleep -Seconds 4
$script:CliExe = "$zip\pecofence-cli.exe"; Ipf settings set language en | Out-Null; Ipf settings set featureTips false | Out-Null; CloseNotice | Out-Null; Start-Sleep -Milliseconds 700
$at = FreeSpot 700 400
$t = RightRows $at; $c = ClassicRows $at
Check 'with the ZIP edition running instead there is one row, its own' ($t -match 'Refresh' -and $t -notmatch 'New fence' -and ([regex]::Matches($c, 'New fence')).Count -eq 1) "$t; classic: $c"
StoreQuit
}

Case 'removed'
StoreOut; Start-Sleep -Seconds 6
$at = FreeSpot 700 400
$t = RightRows $at; Start-Sleep -Seconds 1
Check 'uninstalled: no package, no row, no helper process, no class of ours in the registry' (-not (Get-AppxPackage DayuanJiang.PecoFence) -and $t -match 'Refresh' -and $t -notmatch 'fence|栅栏' -and -not @(Surrogates).Count -and -not (Get-ChildItem 'HKCU:\Software\Classes\PackagedCom\ClassIndex' -ErrorAction SilentlyContinue | Where-Object { $_.PSChildName -match '8F6B1D3C' })) $t
Remove-Item -Recurse -Force $Pkg -ErrorAction SilentlyContinue
