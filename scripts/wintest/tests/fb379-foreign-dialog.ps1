# Feedback #379 and #343 (0.5.6): the folder picker closed by itself after five seconds, with the notice
# 文件对话框意外关闭了. Both PCs had a file manager that stands in for Windows' Open, Save and Select folder dialogs:
# rustyfiles' setting registers rustyfiles_dialog.dll for the user as the server of Windows' two dialog classes, and the
# dialog is then a window of rustyfiles (class Zed::Window), not of PecoFence's shell helper. PecoFence looked for a
# dialog of the helper on screen, found none within 5 s and ended the helper, which closed the picker under the
# person's hands.
# The steps take rustyfiles' portable build (downloaded once, 66 MB, to pf's AppData), register its dialog DLL for pf
# as the setting does, and open 选择其他文件夹… of a fence's menu:
#   A  rustyfiles' picker comes, still stands 9 s later, and no notice was shown
#   P  「Select folder」 pressed in it: PecoFence takes the folder and shows it on the desktop
#   B  asked again and closed by the person, PecoFence takes it as cancelled and the fence takes a click again
#   C  with the registration gone, Windows' own dialog comes again
# A manual line: it downloads another program. 15 checks; 6 fail on 0.5.6.
trap { PfTrap $_; continue }
$RfDir = "$env:LOCALAPPDATA\pf-rustyfiles"
$RfZip = 'https://github.com/gelenmedya/rustyfiles/releases/download/v1.3.1/rustyfiles-win-Portable.zip'
$RfKeys = @('{DC1C5A9C-E88A-4dde-A5A1-60F82A20AEF7}', '{C0B4E2F3-BA21-4773-8DBA-335EC946EB8B}') | ForEach-Object { "HKCU:\Software\Classes\CLSID\$_" }
function MenuLine($h) { return ((@(MenuRows $h) | ForEach-Object { if (-not $_.text) { '-' } else { $_.text } }) -join ' | ') }
function MenuWith($regex, $sec = 4) {
  for ($i = 0; $i -lt $sec * 10; $i++) {
    foreach ($m in @([W]::Tops('#32768'))) { if ((MenuLine $m) -match $regex) { return $m } }
    Start-Sleep -Milliseconds 100
  }
  return [IntPtr]::Zero
}
function HoverRow($h, $regex) {
  $p = MenuPoint $h $regex
  if (-not $p) { Log "HoverRow '$regex' not in: $(MenuLine $h)"; return $false }
  [G]::MoveTo($p[0] - 20, $p[1]); Start-Sleep -Milliseconds 150; [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 900
  return $true
}
# 添加到桌面 > 在桌面显示文件夹 > 选择其他文件夹… of the fence's title menu.
function AskPicker() {
  $r = (FenceGet 'Plain').windowRect; [G]::RClick([int]($r.x + 50), [int]($r.y + 14))
  $m = MenuWin 6
  HoverRow $m 'Add to desktop' | Out-Null
  $sub = MenuWith 'Show a folder on the desktop'
  HoverRow $sub 'Show a folder on the desktop' | Out-Null
  $folders = MenuWith 'Choose another folder'
  return [bool](MenuPick 'Choose another folder' $folders)
}
function RfWindows() { return @(@([W]::Tops('Zed::Window')) | Where-Object { [G]::IsWindowVisible($_) }) }
function OwnDialogs() { return @(@([W]::Tops('#32770')) | Where-Object { [W]::ProcOf($_) -eq 'pecofence-shell' -and [G]::IsWindowVisible($_) }) }
function Since($n) { return @(Get-Content (PfLogPath) -Encoding UTF8 | Select-Object -Skip $n) }
# The line of a dialog's answer among the log lines after line $n, waited for.
function Answered($n, $sec = 8) {
  for ($i = 0; $i -lt $sec * 5; $i++) {
    $m = @(Since $n | Where-Object { $_ -match 'file dialog: answered by the helper' }) | Select-Object -Last 1
    if ($m) { return $m }
    Start-Sleep -Milliseconds 200
  }
  return ''
}
function Lost($lines) { return @($lines | Where-Object { $_ -match 'no dialog on screen within the limit|ended before its answer' }).Count }

Case 'setup'
CloseWindows
Set-Culture en-US
$dll = Get-ChildItem -LiteralPath $RfDir -Recurse -Filter 'rustyfiles_dialog.dll' -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $dll) {
  New-Item -ItemType Directory -Force $RfDir | Out-Null
  $ProgressPreference = 'SilentlyContinue'
  Invoke-WebRequest -UseBasicParsing -Uri $RfZip -OutFile "$RfDir\portable.zip"
  Expand-Archive -LiteralPath "$RfDir\portable.zip" -DestinationPath $RfDir -Force
  $dll = Get-ChildItem -LiteralPath $RfDir -Recurse -Filter 'rustyfiles_dialog.dll' | Select-Object -First 1
}
Check 'rustyfiles'' dialog DLL is on the box' ([bool]$dll) "$($dll.FullName)"
foreach ($k in $RfKeys) {
  New-Item -Path "$k\InprocServer32" -Force | Out-Null
  Set-ItemProperty -LiteralPath "$k\InprocServer32" -Name '(default)' -Value $dll.FullName
  Set-ItemProperty -LiteralPath "$k\InprocServer32" -Name 'ThreadingModel' -Value 'Apartment'
}
PfStart -Lang en
Start-Sleep -Seconds 3
ClearFences | Out-Null
Pf fence create --title 'Plain' --rect '300,160,360,220' | Out-Null
Start-Sleep -Seconds 1

Case 'A rustyfiles'' picker stands'
$n0 = (Since 0).Count
$asked = AskPicker
$came = $false
for ($i = 0; $i -lt 40 -and -not $came; $i++) { Start-Sleep -Milliseconds 250; $came = @(RfWindows).Count -gt 0 }
Start-Sleep -Seconds 1
Shot 'a-picker'
Check 'A the menu row was found and rustyfiles'' picker came' ($asked -and $came) "asked=$asked rustyfiles windows=$(@(RfWindows).Count) dialogs of the helper=$(@(OwnDialogs).Count)"
Start-Sleep -Seconds 9
$lines = Since $n0
$made = @($lines | Where-Object { $_ -match 'file dialog: made by' }) | Select-Object -Last 1
Log "A: $("$made" -replace '^\S+\s+', '')"
Shot 'a-after-9s'
Check 'A the picker still stands 9 s later' (@(RfWindows).Count -gt 0) "rustyfiles windows=$(@(RfWindows).Count)"
Check 'A PecoFence did not give the dialog up, and showed no notice for it' ((Lost $lines) -eq 0) "lines of a dialog given up: $(Lost $lines)"
Check 'A the helper says whose dialog it is' ("$made" -match 'module="?rustyfiles_dialog\.dll"? windows_own=false') ("$made" -replace '^\S+\s+\S+\s+', '')

Case 'P a folder picked in rustyfiles'' picker'
# The picker stands in Documents; its button 「Select folder」 is 206 px left of and 47 px above the window's corner.
$fences0 = @(PfJson fence list).Count
$picker = @(RfWindows) | Select-Object -First 1
if ($picker) { $r = Rect $picker; [G]::Click($r.R - 206, $r.B - 47) }
$answered = Answered $n0
Start-Sleep -Seconds 2
Shot 'p-picked'
Check 'P PecoFence takes the folder picked in rustyfiles'' picker' ("$answered" -match 'picked=true' -and (Lost (Since $n0)) -eq 0) ("$answered" -replace '^\S+\s+\S+\s+', '')
$fences1 = @(PfJson fence list)
Check 'P the folder is shown on the desktop: a fence more, named Documents' ($fences1.Count -eq $fences0 + 1 -and @($fences1 | Where-Object { $_.title -eq 'Documents' }).Count -eq 1) "fences $fences0 -> $($fences1.Count): $(($fences1 | ForEach-Object { $_.title }) -join ', ')"

Case 'B closed by the person'
$n2 = (Since 0).Count
$asked = AskPicker
$came = $false
for ($i = 0; $i -lt 40 -and -not $came; $i++) { Start-Sleep -Milliseconds 250; $came = @(RfWindows).Count -gt 0 }
Start-Sleep -Seconds 1
foreach ($w in @(RfWindows)) { [L]::PostMessageW($w, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null }
$answered = Answered $n2
Start-Sleep -Seconds 1
Check 'B PecoFence takes the closed picker as cancelled' ($asked -and $came -and "$answered" -match 'picked=false' -and (Lost (Since $n2)) -eq 0) "asked=$asked came=$came $("$answered" -replace '^\S+\s+\S+\s+', '')"
$r = (FenceGet 'Plain').windowRect; [G]::RClick([int]($r.x + 50), [int]($r.y + 14))
$m = MenuWin 6
Check 'B the fence takes a click again: its menu opens' ($m -ne [IntPtr]::Zero) ''
[G]::Press(0x1B); Start-Sleep -Milliseconds 500

Case 'C Windows'' own dialog without the registration'
foreach ($k in $RfKeys) { Remove-Item -LiteralPath $k -Recurse -Force -ErrorAction SilentlyContinue }
Get-Process rustyfiles -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
# A new PecoFence, so a new helper: the kept one has rustyfiles' DLL loaded and Windows hands it the class from there.
PfQuit; PfStart -Lang en; Start-Sleep -Seconds 3
$n1 = (Since 0).Count
$asked = AskPicker
$own = $false
for ($i = 0; $i -lt 40 -and -not $own; $i++) { Start-Sleep -Milliseconds 250; $own = @(OwnDialogs).Count -gt 0 }
$made = @(Since $n1 | Where-Object { $_ -match 'file dialog: made by' }) | Select-Object -Last 1
Check 'C Windows'' own folder dialog comes, in the helper' ($asked -and $own) "asked=$asked dialogs of the helper=$(@(OwnDialogs).Count)"
Check 'C the helper says it is Windows'' own' ("$made" -match 'module="?comdlg32\.dll"? windows_own=true') ("$made" -replace '^\S+\s+\S+\s+', '')
[G]::Press(0x1B); Start-Sleep -Seconds 1
CloseWindows