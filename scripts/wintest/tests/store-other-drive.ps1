# GitHub #244: the Store edition installed on another drive, and a shortcut to a program under that drive's
# Users\<name>\AppData. Windows shows every process of such a package the user's own AppData of C: at
# D:\Users\<name>\AppData, so a program really installed there is "not there" for PecoFence and its helper,
# and only for them. The shortcut's icon is read from a copy that a process outside the package makes
# (robocopy), its 属性 is shown by Explorer's own process, and a double-click opens it through rundll32.
# The same program under D:\Apps stands beside it: its icon, its open and its 属性 need none of that.
# A fourth shortcut points to a program in the hidden place that is really gone: Explorer then shows Windows'
# own box and the call waits for it on a thread of its own, while the fences go on answering.
# Manual: the rig first, once, as Administrator (scripts/wintest/assets/store-drive-rig.ps1: the D:
# partition, the tools, a Store package's layout without its startup task, the test certificate, the two
# program folders). The steps put the build under test into that layout, pack and sign it, and install it
# on D: for pf; nothing of it starts at sign-in. They end with the package removed.
# --var Admin=1 adds 以管理员身份运行 of the hidden one: pf must then be an administrator whom UAC does not
# ask (uac.sh admin-on <box> before the job, admin-off after it).
# On 0.5.6 the checks marked (new) fail.
$PfAllowLogErrors = $true
if (-not (Get-Variable Admin -ErrorAction SilentlyContinue)) { $Admin = '' }
trap { PfTrap $_; continue }
Add-Type -AssemblyName System.Drawing
Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices;
[ComImport, Guid("2e941141-7f97-4756-ba1d-9decde894a3d"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface IAppActivation { [PreserveSig] int ActivateApplication([MarshalAs(UnmanagedType.LPWStr)] string id, [MarshalAs(UnmanagedType.LPWStr)] string args, int options, out uint pid); }
[ComImport, Guid("45BA127D-10A8-46EA-8AB7-56EA9078943C")] public class AppActivation {}
public static class Act { public static uint Start(string id) { var m = (IAppActivation)new AppActivation(); uint pid; int hr = m.ActivateApplication(id, "", 0, out pid); if (hr != 0) throw new Exception("activation hr 0x" + hr.ToString("x8")); return pid; } }
'@
$Pfn = 'DayuanJiang.PecoFence_0bme5nfnaj27p'
$Hidden = 'D:\Users\pf\AppData\Local\Programs\WorkBuddy'
$Outside = 'D:\Apps\WorkBuddy'
function UserEnv($name, $value) { [Environment]::SetEnvironmentVariable($name, $value, 'User'); if ($null -eq $value) { Remove-Item "Env:\$name" -ErrorAction SilentlyContinue } else { Set-Item "Env:\$name" $value } }
# The packaged program's log is in the package's own folder (on D: under WpSystem) or, when another edition's
# log is there, in the real folder.
function LogPlaces() {
  $o = @("$env:LOCALAPPDATA\Packages\$Pfn\LocalCache\Local\PecoFence\pecofence.$PfInst.log", "$env:LOCALAPPDATA\PecoFence\pecofence.$PfInst.log")
  $o += @(Get-ChildItem 'D:\WpSystem' -Directory -ErrorAction SilentlyContinue | ForEach-Object { "$($_.FullName)\AppData\Local\Packages\$Pfn\LocalCache\Local\PecoFence\pecofence.$PfInst.log" })
  return $o
}
function PfLogPath() { foreach ($p in LogPlaces) { if (Test-Path -LiteralPath $p) { return $p } }; return (LogPlaces)[0] }
function AppLog($regex) { $p = PfLogPath; if (-not (Test-Path -LiteralPath $p)) { return @() }; return @(Get-Content -LiteralPath $p -Encoding UTF8 | Where-Object { $_ -match $regex }) }
# How far two pictures of one size are apart: the mean difference of a colour channel, 0 to 255.
function Apart($a, $b) {
  $sum = 0; $n = 0
  for ($y = 0; $y -lt $a.Height; $y += 2) { for ($x = 0; $x -lt $a.Width; $x += 2) {
    $p = $a.GetPixel($x, $y); $q = $b.GetPixel($x, $y)
    $sum += [Math]::Abs($p.R - $q.R) + [Math]::Abs($p.G - $q.G) + [Math]::Abs($p.B - $q.B); $n += 3
  } }
  return [int]($sum / [Math]::Max(1, $n))
}
function Sheets() { return @([W]::Tops('#32770') | Where-Object { [L]::Text($_) -match 'Properties' } | ForEach-Object { "'$([L]::Text($_))' of $([W]::ProcOf($_))" }) -join ' | ' }
function CloseSheets() { foreach ($b in @([W]::Tops('#32770'))) { if ([L]::Text($b) -match 'Properties|Shortcut') { [L]::PostMessageW($b, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null } }; Start-Sleep -Milliseconds 800 }

Case 'the build under test as a Store package on D:'
$makeappx = (Get-ChildItem C:\pkg\bt -Recurse -Filter makeappx.exe -ErrorAction SilentlyContinue | Where-Object { $_.FullName -match '\\x64\\' } | Select-Object -First 1).FullName
$signtool = (Get-ChildItem C:\pkg\bt -Recurse -Filter signtool.exe -ErrorAction SilentlyContinue | Where-Object { $_.FullName -match '\\x64\\' } | Select-Object -First 1).FullName
$vol = Get-AppxVolume | Where-Object { $_.PackageStorePath -like 'D:*' } | Select-Object -First 1
Check 'the rig is there (assets/store-drive-rig.ps1)' ($makeappx -and $signtool -and $vol -and (Test-Path C:\pkg\layout\AppxManifest.xml) -and (Test-Path "$Hidden\WorkBuddy.exe") -and (Test-Path "$Outside\WorkBuddy.exe")) "makeappx=$([bool]$makeappx) signtool=$([bool]$signtool) volume=$($vol.PackageStorePath)"
Get-AppxPackage DayuanJiang.PecoFence | Remove-AppxPackage -ErrorAction SilentlyContinue
Remove-Item "$PfRun\layout" -Recurse -Force -ErrorAction SilentlyContinue
Copy-Item C:\pkg\layout "$PfRun\layout" -Recurse
Copy-Item "$PfBin\*.exe" "$PfRun\layout\" -Force
$pack = (& $makeappx pack /d "$PfRun\layout" /p "$PfRun\pf-d.msix" /o 2>&1 | Out-String) -replace '\s+', ' '
$sign = (& $signtool sign /fd SHA256 /f C:\pkg\test-signing.pfx /p pecofence-test "$PfRun\pf-d.msix" 2>&1 | Out-String) -replace '\s+', ' '
$err = ''
try { Add-AppxPackage -Path "$PfRun\pf-d.msix" -Volume $vol -ErrorAction Stop } catch { $err = "$_" -replace '\s+', ' ' }
$p = Get-AppxPackage DayuanJiang.PecoFence
$onD = @(Get-AppxPackage -Volume $vol -ErrorAction SilentlyContinue | Where-Object { $_.Name -eq 'DayuanJiang.PecoFence' }).Count
$same = (Get-FileHash "$PfBin\pecofence.exe").Hash -eq (Get-FileHash "$($p.InstallLocation)\pecofence.exe" -ErrorAction SilentlyContinue).Hash
Check 'the package holds the build under test and is installed on D:' ([bool]$p -and $onD -eq 1 -and $same) "$err pack: $(if ($pack -match 'succeeded') { 'succeeded' } else { $pack }) sign: $(if ($sign -match 'Successfully signed') { 'signed' } else { $sign }) version $($p.Version) $($p.SignatureKind); on D: $onD; the build's pecofence.exe: $same"
Check 'nothing of it starts at sign-in (no startup task in its manifest)' (-not ((Get-AppxPackageManifest $p).OuterXml -match 'startupTask')) ''

Case 'the Store edition runs'
$ws = New-Object -ComObject WScript.Shell
foreach ($s in @(@('WorkBuddy', $Hidden), @('WorkBuddy2', $Outside))) {
  $l = $ws.CreateShortcut("$PfDesk\$($s[0]).lnk"); $l.TargetPath = "$($s[1])\WorkBuddy.exe"; $l.WorkingDirectory = $s[1]; $l.Save()
}
# A third one names the hidden program as its icon file too, as many installers write their shortcuts.
$l = $ws.CreateShortcut("$PfDesk\WorkBuddy3.lnk"); $l.TargetPath = "$Hidden\WorkBuddy.exe"; $l.IconLocation = "$Hidden\WorkBuddy.exe,0"; $l.Save()
# And one to a program in that place that is really gone (a program taken off the PC).
$l = $ws.CreateShortcut("$PfDesk\WorkBuddyGone.lnk"); $l.TargetPath = 'D:\Users\pf\AppData\Local\Programs\Gone\Gone.exe'; $l.Save()
UserEnv 'PECOFENCE_INSTANCE' $PfInst
UserEnv 'RUST_LOG' 'pecofence=debug'
if (-not (Test-Path "$PfApp\pecofence-cli.exe")) { New-Item -ItemType Directory -Force $PfApp | Out-Null; Copy-Item "$PfBin\*" $PfApp -Force }
$appPid = [Act]::Start("$Pfn!PecoFence")
$h = WaitWin 'PecoFence.Control' 30 -Hidden
Start-Sleep -Seconds 6
$proc = Get-Process pecofence -ErrorAction SilentlyContinue | Select-Object -First 1
Check 'PecoFence runs from the package, its data on D:' ($h -ne [IntPtr]::Zero -and "$($proc.Path)" -like '*\WindowsApps\DayuanJiang.PecoFence_*' -and (Test-Path D:\WpSystem)) "pid=$appPid path=$($proc.Path) log=$(PfLogPath)"
Pf settings set language en | Out-Null
Pf settings set featureTips false | Out-Null
ClearFences | Out-Null
Pf fence create --title 'Apps' --rect '300,180,520,320' | Out-Null
Start-Sleep -Seconds 2
Pf item move "$PfDesk\WorkBuddy.lnk" "$PfDesk\WorkBuddy2.lnk" "$PfDesk\WorkBuddy3.lnk" "$PfDesk\WorkBuddyGone.lnk" --to Apps | Out-Null
Pf fence set Apps sort name | Out-Null
Start-Sleep -Seconds 6
ParkMouse

Case 'the icon'
$a = IconCrop 'Apps' 0 'icon-hidden'; $b = IconCrop 'Apps' 1 'icon-outside'
Shot 'sd01-icons'
$apart = Apart $a $b
Check '(new) the shortcut to the hidden program shows the program''s icon, as the one outside does' ($apart -le 6) "mean difference of the two icons: $apart of 255"
$c = IconCrop 'Apps' 2 'icon-hidden-named'
Check '(new) and so does the shortcut that names the hidden program as its icon file' ((Apart $c $b) -le 6) "mean difference: $(Apart $c $b) of 255"
$copied = AppLog 'icon read from a copy that a process outside the package made'
Check '(new) the log says that the picture came through a copy made outside the package' ($copied.Count -ge 1) "lines: $($copied.Count) $(($copied | Select-Object -First 1) -replace '^.*? INFO ', '')"
Check 'no copy is left in the temporary folder' (@(Get-ChildItem $env:TEMP -Directory -Filter 'PecoFence-icon-*' -ErrorAction SilentlyContinue).Count -eq 0) "$env:TEMP"

Case 'the double-click'
Get-Process WorkBuddy -ErrorAction SilentlyContinue | Stop-Process -Force
foreach ($s in @(@('WorkBuddy', $Hidden), @('WorkBuddy2', $Outside))) {
  $pt = ItemPt 'Apps' $s[0]; DoubleClick $pt[0] $pt[1]
  $wb = $null; for ($i = 0; $i -lt 40 -and -not $wb; $i++) { Start-Sleep -Milliseconds 250; $wb = Get-Process WorkBuddy -ErrorAction SilentlyContinue | Select-Object -First 1 }
  Check "a double-click on $($s[0]) starts the program in $($s[1])" ([bool]$wb -and "$($wb.Path)" -like "$($s[1])*") "process=$($wb.Path)"
  Get-Process WorkBuddy -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep -Milliseconds 800
}

Case 'Alt+Enter'
$pt = ItemPt 'Apps' 'WorkBuddy'; [G]::Click($pt[0], $pt[1]); Start-Sleep -Milliseconds 500
Chord 0x12 0x0D
$seen = ''; for ($i = 0; $i -lt 24 -and -not $seen; $i++) { Start-Sleep -Milliseconds 250; $seen = Sheets }
Start-Sleep -Milliseconds 800
Shot 'sd02-properties-hidden'
Check '(new) 属性 of the hidden one opens, shown by Explorer' ($seen -match "'WorkBuddy Properties' of explorer") "sheets: $seen"
CloseSheets
$pt = ItemPt 'Apps' 'WorkBuddy2'; [G]::Click($pt[0], $pt[1]); Start-Sleep -Milliseconds 500
Chord 0x12 0x0D
$seen = ''; for ($i = 0; $i -lt 24 -and -not $seen; $i++) { Start-Sleep -Milliseconds 250; $seen = Sheets }
Check '属性 of the one outside opens as before, shown by the helper' ($seen -match "'WorkBuddy2 Properties' of pecofence-shell") "sheets: $seen"
CloseSheets

Case 'the icon menu of the hidden one'
$m = RClickItem 'Apps' 'WorkBuddy'
Start-Sleep -Milliseconds 800
$rows = @(MenuTexts $m) -join ' | '
Shot 'sd03-menu-hidden'
Check 'its menu comes with Windows'' entries' ($m -ne [IntPtr]::Zero -and $rows -match 'Open file location' -and $rows -match 'Copy as path') "rows: $rows"
$t = MenuPick '^Open file location' $m
Start-Sleep -Seconds 4
$boxes = @([W]::Tops('#32770') | ForEach-Object { "'$([L]::Text($_))' of $([W]::ProcOf($_))" }) -join ' | '
Check '(new) Open file location opens the program''s folder in Explorer, without Windows'' box "Problem with Shortcut"' ((@(Explorers) -join ' ') -match [regex]::Escape($Hidden) -and $boxes -notmatch 'Problem') "explorer: $((Explorers) -join ' ;; '); boxes: $boxes"
CloseSheets; CloseWindows
Add-Type -AssemblyName System.Windows.Forms
[Windows.Forms.Clipboard]::Clear()
$m = RClickItem 'Apps' 'WorkBuddy'; Start-Sleep -Milliseconds 800
$t = MenuPick '^Copy as path' $m
Start-Sleep -Seconds 1
Check 'Copy as path copies the shortcut''s path' ([Windows.Forms.Clipboard]::GetText() -match 'WorkBuddy\.lnk') "clipboard: $([Windows.Forms.Clipboard]::GetText())"
$m = RClickItem 'Apps' 'WorkBuddy'; Start-Sleep -Milliseconds 800
$t = MenuPick '^Add to Favorites' $m
Start-Sleep -Seconds 3
$boxes = @([W]::Tops('#32770') | ForEach-Object { "'$([L]::Text($_))' of $([W]::ProcOf($_))" }) -join ' | '
Check '(new) Add to Favorites brings no box "Problem with Shortcut"' ($t -and $boxes -notmatch 'Problem') "picked '$t'; boxes: $boxes"
CloseSheets; CloseMenus
if ($Admin) {
  # pf is an administrator whom UAC does not ask (uac.sh admin-on <box> before the job, admin-off after it).
  Get-Process WorkBuddy -ErrorAction SilentlyContinue | Stop-Process -Force
  $m = RClickItem 'Apps' 'WorkBuddy'; Start-Sleep -Milliseconds 800
  $t = MenuPick '^Run as administrator' $m
  $wb = $null; for ($i = 0; $i -lt 40 -and -not $wb; $i++) { Start-Sleep -Milliseconds 250; $wb = Get-Process WorkBuddy -ErrorAction SilentlyContinue | Select-Object -First 1 }
  $boxes = @([W]::Tops('#32770') | ForEach-Object { "'$([L]::Text($_))' of $([W]::ProcOf($_))" }) -join ' | '
  Check '(new) Run as administrator starts the hidden program' ([bool]$wb -and $boxes -notmatch 'Problem') "process: $([bool]$wb); boxes: $boxes"
  # The program runs elevated: this job cannot end it (and its window would take the job's clicks), an elevated taskkill can.
  Start-Process taskkill.exe -ArgumentList '/F', '/IM', 'WorkBuddy.exe' -Verb RunAs -WindowStyle Hidden -Wait
  Start-Sleep -Seconds 1
  Check 'the elevated program is ended again' (-not (Get-Process WorkBuddy -ErrorAction SilentlyContinue)) ''
  CloseSheets
}

Case 'a shortcut there whose program is really gone'
# Explorer, asked to run the entry, shows Windows' own box "Missing Shortcut", and the call waits until the box is
# closed. It waits on a thread of its own: the fences go on answering meanwhile.
$asked = @(AppLog 'Explorer.s own process was asked to run the entry').Count
$m = RClickItem 'Apps' 'WorkBuddyGone'; Start-Sleep -Milliseconds 800
$t = MenuPick '^Open file location' $m
$box = ''; for ($i = 0; $i -lt 32 -and $box -notmatch 'Shortcut'; $i++) { Start-Sleep -Milliseconds 250; $box = @([W]::Tops('#32770') | ForEach-Object { "'$([L]::Text($_))' of $([W]::ProcOf($_))" }) -join ' | ' }
Shot 'sd04-gone-program'
Check '(new) Open file location of it: Windows'' box about the missing program comes from Explorer' ($box -match "Shortcut' of explorer") "picked '$t'; boxes: $box"
$waiting = @(AppLog 'Explorer.s own process was asked to run the entry').Count - $asked
$sw = [Diagnostics.Stopwatch]::StartNew(); $list = Pf fence list; $cli = [int]$sw.ElapsedMilliseconds
Get-Process WorkBuddy -ErrorAction SilentlyContinue | Stop-Process -Force
$pt = ItemPt 'Apps' 'WorkBuddy2'; DoubleClick $pt[0] $pt[1]
$wb = $null; for ($i = 0; $i -lt 32 -and -not $wb; $i++) { Start-Sleep -Milliseconds 250; $wb = Get-Process WorkBuddy -ErrorAction SilentlyContinue | Select-Object -First 1 }
Check 'while that box is up, PecoFence answers a command and opens another icon' ($cli -lt 1500 -and [bool]$wb) "fence list in $cli ms; the other program started: $([bool]$wb); the call's log line written meanwhile: $waiting"
Get-Process WorkBuddy -ErrorAction SilentlyContinue | Stop-Process -Force
CloseSheets
Start-Sleep -Seconds 2
if ($waiting -eq 0) { Check '(new) the call ends when the box is closed' ((@(AppLog 'Explorer.s own process was asked to run the entry').Count - $asked) -eq 1) "log lines after the box closed: $(@(AppLog 'Explorer.s own process was asked to run the entry').Count - $asked)" }
CloseWindows

Case 'cleanup'
PfQuit
New-Item -ItemType Directory -Force "$PfRun\logs" | Out-Null
Get-Content -LiteralPath (PfLogPath) -Encoding UTF8 -ErrorAction SilentlyContinue | Set-Content "$PfRun\logs\store-on-d.log" -Encoding UTF8
Get-AppxPackage DayuanJiang.PecoFence | Remove-AppxPackage -ErrorAction SilentlyContinue
foreach ($n in 'PECOFENCE_INSTANCE', 'RUST_LOG') { UserEnv $n $null }
Remove-Item "$PfDesk\WorkBuddy.lnk", "$PfDesk\WorkBuddy2.lnk", "$PfDesk\WorkBuddy3.lnk", "$PfDesk\WorkBuddyGone.lnk" -Force -ErrorAction SilentlyContinue
Check 'the package is removed again' (-not (Get-AppxPackage DayuanJiang.PecoFence)) ''
