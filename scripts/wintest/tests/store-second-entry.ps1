# The Store edition's second Start menu entry, PecoFence Settings (packaging/msix/AppxManifest.xml: the Application
# PecoFenceSettings = pecofence.exe --open-settings, which carries the command line program's alias). The build's
# files as a loose package with the Store's identity (developer mode: run.sh --devmode), the startup task taken
# out of the manifest so that nothing starts at a sign-in, the entry's name as plain text (its string resource is
# made by scripts/make-msix.ps1 only). The entry while PecoFence does not run, while it runs (in its first 30 s
# too), from the Start menu's search; the first entry; the command line program's alias from cmd.exe.
# Manual (not in the suite's own runs): it registers a package for pf.
#   run.sh --devmode --extra packaging/msix scripts/wintest/tests/store-second-entry.ps1
$PfAllowLogErrors = $true
trap { PfTrap $_; continue }
$Pkg = "$env:USERPROFILE\pf-store-pkg"
$Pfn = 'DayuanJiang.PecoFence_0bme5nfnaj27p'
$PkgData = "$env:LOCALAPPDATA\Packages\$Pfn"
$Apps = "$env:LOCALAPPDATA\Microsoft\WindowsApps"
Remove-Item Env:\PECOFENCE_INSTANCE, Env:\RUST_LOG -ErrorAction SilentlyContinue
function StoreLog() { return @(Get-Item "$PkgData\LocalCache\Local\PecoFence\pecofence.log", "$env:LOCALAPPDATA\PecoFence\pecofence.log" -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending | Select-Object -First 1 | ForEach-Object { $_.FullName }) }
function LogLines() { $f = StoreLog; if (-not $f) { return @() }; return @(Get-Content -LiteralPath $f -Encoding UTF8) }
function There($path) { return [bool](Get-Item -LiteralPath $path -Force -ErrorAction SilentlyContinue) }
function Procs() { return @(Get-Process pecofence -ErrorAction SilentlyContinue | ForEach-Object { $_.Id }) }
function StartAt() {
  $tasks = @(Get-ScheduledTask -ErrorAction SilentlyContinue | Where-Object { $_.TaskName -match 'PecoFence' -or "$($_.Actions.Execute)" -match 'pecofence' } | ForEach-Object { "$($_.TaskPath)$($_.TaskName)" }) -join ', '
  $run = "$((Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -ErrorAction SilentlyContinue).PecoFence)"
  $key = "HKCU:\Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\SystemAppData\$Pfn"
  $st = @(Get-ChildItem $key -ErrorAction SilentlyContinue | ForEach-Object { $v = Get-ItemProperty $_.PSPath; if ($null -ne $v.State) { "$($_.PSChildName): State=$($v.State)" } }) -join '; '
  return [pscustomobject]@{ tasks = $tasks; run = $run; startupTask = $st }
}
function QuitAll() {
  $h = [G]::FindWindowW('PecoFence.Control', [NullString]::Value); $r = [IntPtr]::Zero
  if ($h -ne [IntPtr]::Zero) { [G]::SendMessageTimeoutW($h, 0x11, [IntPtr]0, [IntPtr]1, 2, 5000, [ref]$r) | Out-Null; [G]::SendMessageTimeoutW($h, 0x16, [IntPtr]1, [IntPtr]1, 2, 5000, [ref]$r) | Out-Null }
  for ($i = 0; $i -lt 40 -and (Get-Process pecofence -ErrorAction SilentlyContinue); $i++) { Start-Sleep -Milliseconds 250 }
  Get-Process pecofence, pecofence-watchdog, pecofence-shell -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
}
function CloseSettings() {
  $h = [G]::FindWindowW('PecoFence.Settings', [NullString]::Value); $r = [IntPtr]::Zero
  if ($h -ne [IntPtr]::Zero) { [G]::SendMessageTimeoutW($h, 0x10, [IntPtr]0, [IntPtr]0, 2, 5000, [ref]$r) | Out-Null }
  for ($i = 0; $i -lt 40; $i++) { $h = [G]::FindWindowW('PecoFence.Settings', [NullString]::Value); if ($h -eq [IntPtr]::Zero -or -not [G]::IsWindowVisible($h)) { return $true }; Start-Sleep -Milliseconds 250 }
  return $false
}

Case 'setup'
QuitAll
Get-AppxPackage DayuanJiang.PecoFence -ErrorAction SilentlyContinue | Remove-AppxPackage -ErrorAction SilentlyContinue
Remove-Item -Recurse -Force $Pkg, $PkgData, "$env:APPDATA\PecoFence", "$env:LOCALAPPDATA\PecoFence" -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $Pkg | Out-Null
New-Item -ItemType Directory -Force "$Pkg\Assets" | Out-Null
Copy-Item "$PfBin\*.exe", "$PfBin\*.dll" $Pkg -Force
Add-Type -AssemblyName System.Drawing
$bmp = New-Object Drawing.Bitmap 150, 150; $g = [Drawing.Graphics]::FromImage($bmp); $g.DrawImage([Drawing.Icon]::ExtractAssociatedIcon("$PfBin\pecofence.exe").ToBitmap(), 0, 0, 150, 150); $g.Dispose()
foreach ($n in 'StoreLogo', 'Square150x150Logo', 'Square44x44Logo', 'Wide310x150Logo', 'SmallTile', 'LargeTile', 'SplashScreen') { $bmp.Save("$Pkg\Assets\$n.png", [Drawing.Imaging.ImageFormat]::Png) }
$bmp.Dispose()
$ver = (Get-Item "$Pkg\pecofence.exe").VersionInfo.ProductVersion -replace '^(\d+\.\d+\.\d+).*$', '$1'
$m = [IO.File]::ReadAllText("$PfExtra\AppxManifest.xml")
$m = $m -replace '__IDENTITY_NAME__', 'DayuanJiang.PecoFence' -replace '__IDENTITY_PUBLISHER__', 'CN=94E0B5CF-FE67-4C83-862C-83AAB7BFABF1' -replace '__VERSION__', "$ver.0" -replace '__PUBLISHER_DISPLAY_NAME__', 'PecoFence test' -replace 'ms-resource:SettingsEntry', 'PecoFence Settings'
$m = [regex]::Replace($m, '(?s)<desktop:Extension Category="windows.startupTask".*?</desktop:Extension>', '')
[IO.File]::WriteAllText("$Pkg\AppxManifest.xml", $m)
$err = ''
try { Add-AppxPackage -Register "$Pkg\AppxManifest.xml" -ErrorAction Stop } catch { $err = "$_" }
$p = Get-AppxPackage DayuanJiang.PecoFence
Check 'the build''s files are registered as a loose package with the Store''s identity' ($p -and $p.PackageFamilyName -eq $Pfn -and "$($p.Version)" -eq "$ver.0") "family name $($p.PackageFamilyName) version $($p.Version) signature $($p.SignatureKind) $err"
Start-Sleep -Seconds 5
$man = Get-AppxPackageManifest $p
$appList = @($man.Package.Applications.Application | ForEach-Object { "$($_.Id)=$($_.Executable) [$($_.Parameters)]: $((@($_.Extensions.ChildNodes | Where-Object { $_.NodeType -eq 'Element' }) | ForEach-Object { $_.Category + ' -> ' + $_.Executable }) -join '; ')" }) -join ' || '
Check 'two Applications: the main program with its alias and the desktop menu''s command, and the settings entry with the command line program''s alias; no startup task in this run' ($appList -eq 'PecoFence=pecofence.exe []: windows.appExecutionAlias -> pecofence.exe; windows.comServer -> ; windows.fileExplorerContextMenus ->  || PecoFenceSettings=pecofence.exe [--open-settings]: windows.appExecutionAlias -> pecofence-cli.exe') $appList
$start = (@(Get-StartApps | Where-Object { $_.AppID -like "$Pfn*" } | ForEach-Object { "$($_.Name) = $($_.AppID)" }) | Sort-Object) -join '; '
Check 'the Start menu lists PecoFence and PecoFence Settings' ($start -eq "PecoFence = $Pfn!PecoFence; PecoFence Settings = $Pfn!PecoFenceSettings") $start
$s = StartAt
Check 'before any start: no scheduled task, no Run value, no startup task kept by Windows, no PecoFence process' (-not $s.tasks -and -not $s.run -and -not $s.startupTask -and (Procs).Count -eq 0) "tasks='$($s.tasks)' run='$($s.run)' startup task='$($s.startupTask)' processes $((Procs) -join ',')"

Case 'the second entry while PecoFence does not run'
[G]::Click(700, 450); Start-Sleep -Milliseconds 300
$sw = [Diagnostics.Stopwatch]::StartNew()
Start-Process explorer.exe "shell:AppsFolder\$Pfn!PecoFenceSettings"
$hc = WaitWin 'PecoFence.Control' 60 -Hidden
$started = Get-Date
$hs = WaitWin 'PecoFence.Settings' 60
$tSettings = [int]$sw.ElapsedMilliseconds
Start-Sleep -Seconds 4
$l = LogLines
$id = @($l | Where-Object { $_ -match 'install=' }) | Select-Object -First 1
$fences = @([W]::Tops('PecoFence.Fence')).Count
$pids1 = Procs
Shot 'A-entry-not-running'
Check 'PecoFence starts as the Store edition, with its fences, and its Settings window opens' ($hc -ne [IntPtr]::Zero -and $hs -ne [IntPtr]::Zero -and $fences -gt 0 -and "$id" -match 'Microsoft Store' -and "$id" -match 'packaged=true') "control window $hc, Settings window $hs after $tSettings ms, fences $fences; $("$id" -replace '^\S+\s+\S+\s+\S+\s+', '' | ForEach-Object { if ($_.Length -gt 200) { $_.Substring(0, 200) } else { $_ } })"
Check 'one PecoFence process' ($pids1.Count -eq 1) "pecofence.exe: $($pids1 -join ', ')"
Log "foreground: $(Fg)"

Case 'the second entry while PecoFence runs'
Check 'the Settings window closes and PecoFence keeps running' ((CloseSettings) -and (Procs).Count -eq 1) "processes $((Procs) -join ',')"
Start-Sleep -Seconds 2
$age = [int]((Get-Date) - $started).TotalSeconds
$n = @(LogLines).Count
$sw = [Diagnostics.Stopwatch]::StartNew()
Start-Process explorer.exe "shell:AppsFolder\$Pfn!PecoFenceSettings"
$hs = WaitWin 'PecoFence.Settings' 30
$tSettings = [int]$sw.ElapsedMilliseconds
Start-Sleep -Seconds 4
$pids2 = Procs
Shot 'B-entry-running'
Check 'Settings opens in the running PecoFence, in its first 30 s too' ($hs -ne [IntPtr]::Zero -and $age -lt 30) "Settings window $hs after $tSettings ms; PecoFence was $age s old"
Check 'still the one process of before' ($pids2.Count -eq 1 -and $pids2[0] -eq $pids1[0]) "before $($pids1 -join ','), now $($pids2 -join ',')"
$said = @(LogLines | Select-Object -Skip $n | Where-Object { $_ -match 'settings|second|instance|open' } | ForEach-Object { ($_ -replace '^\S+\s+', '') } | ForEach-Object { if ($_.Length -gt 150) { $_.Substring(0, 150) } else { $_ } } | Select-Object -First 6) -join ' || '
Log "the running PecoFence's log at the second entry: $said"

Case 'the second entry from the Start menu''s search'
CloseSettings | Out-Null; Start-Sleep -Seconds 2
[G]::Press(0x5B); Start-Sleep -Seconds 3
foreach ($c in 'PECOFENCE SETTINGS'.ToCharArray()) { [G]::Press([int][char]$c); Start-Sleep -Milliseconds 120 }
Start-Sleep -Seconds 6
Shot 'C-start-search'
[G]::Press(0x0D)
$hs = WaitWin 'PecoFence.Settings' 30
Start-Sleep -Seconds 3
$pids3 = Procs
Shot 'C-after-enter'
Check 'typed in Start and opened with Enter: Settings opens, one process' ($hs -ne [IntPtr]::Zero -and $pids3.Count -eq 1 -and $pids3[0] -eq $pids1[0]) "Settings window $hs; processes $($pids3 -join ','); foreground $(Fg)"
if ($hs -eq [IntPtr]::Zero) { [G]::Press(0x1B); Start-Sleep -Milliseconds 600; [G]::Press(0x1B) }

Case 'the first entry while PecoFence runs'
CloseSettings | Out-Null
# A second start without an argument opens nothing in PecoFence's first 30 s.
$wait = 32 - ((Get-Date) - $started).TotalSeconds
if ($wait -gt 0) { Start-Sleep -Seconds ([int]$wait + 1) }
Start-Process explorer.exe "shell:AppsFolder\$Pfn!PecoFence"
$hs = WaitWin 'PecoFence.Settings' 30
Start-Sleep -Seconds 3
$pids4 = Procs
Check 'a second start by the first entry opens Settings as before, one process' ($hs -ne [IntPtr]::Zero -and $pids4.Count -eq 1 -and $pids4[0] -eq $pids1[0]) "Settings window $hs; processes $($pids4 -join ',')"
CloseSettings | Out-Null

Case 'the command line program''s alias from a console'
$al = "package folder: pecofence.exe=$(There "$Apps\$Pfn\pecofence.exe") pecofence-cli.exe=$(There "$Apps\$Pfn\pecofence-cli.exe"); plain: pecofence.exe=$(There "$Apps\pecofence.exe") pecofence-cli.exe=$(There "$Apps\pecofence-cli.exe")"
Check 'all four alias files are there' ((There "$Apps\$Pfn\pecofence-cli.exe") -and (There "$Apps\$Pfn\pecofence.exe") -and (There "$Apps\pecofence.exe") -and (There "$Apps\pecofence-cli.exe")) $al
$verOut = & cmd.exe /c 'pecofence-cli --version 2>&1' | Out-String
Check 'cmd.exe: pecofence-cli --version answers' ("$verOut" -match [regex]::Escape($ver) -and $LASTEXITCODE -eq 0) "$($verOut.Trim()) exit $LASTEXITCODE"
$list = & cmd.exe /c 'pecofence-cli fence list 2>&1' | Out-String; $code = $LASTEXITCODE
$parsed = $null; try { $parsed = $list | ConvertFrom-Json } catch { }
Check 'cmd.exe: pecofence-cli fence list reaches the running PecoFence and answers JSON' ($code -eq 0 -and $null -ne $parsed) "exit $code; $(if ($list.Length -gt 160) { $list.Substring(0, 160) } else { $list })"
$ver2 = & "$Apps\$Pfn\pecofence-cli.exe" --version 2>&1 | Out-String
Check 'the alias in the package''s folder answers too' ("$ver2" -match [regex]::Escape($ver)) "$($ver2.Trim())"
Check 'after the command line calls: one PecoFence process, no Settings window' ((Procs).Count -eq 1 -and (Procs)[0] -eq $pids1[0] -and -not [G]::IsWindowVisible([G]::FindWindowW('PecoFence.Settings', [NullString]::Value))) "processes $((Procs) -join ',')"

Case 'after'
$s = StartAt
Check 'no scheduled task, no Run value, no startup task kept by Windows' (-not $s.tasks -and -not $s.run -and -not $s.startupTask) "tasks='$($s.tasks)' run='$($s.run)' startup task='$($s.startupTask)'"
$errs = @(LogLines | Where-Object { $_ -cmatch ' ERROR |panicked' })
Check 'no error line in the log' ($errs.Count -eq 0) (($errs | Select-Object -First 3) -join ' || ')
$warns = @(LogLines | Where-Object { $_ -cmatch ' WARN ' } | ForEach-Object { ($_ -replace '^\S+\s+', '') } | ForEach-Object { if ($_.Length -gt 160) { $_.Substring(0, 160) } else { $_ } } | Select-Object -Unique)
Log "warnings: $($warns -join ' || ')"
QuitAll
Copy-Item (StoreLog) "$PfRun\logs-store-second-entry.log" -Force -ErrorAction SilentlyContinue
Get-AppxPackage DayuanJiang.PecoFence | Remove-AppxPackage
Start-Sleep -Seconds 3
$s = StartAt
Check 'removed: no package, no alias, nothing that starts at a sign-in, no process' (-not (Get-AppxPackage DayuanJiang.PecoFence) -and -not (There "$Apps\pecofence-cli.exe") -and -not (There "$Apps\pecofence.exe") -and -not $s.tasks -and -not $s.run -and -not $s.startupTask -and (Procs).Count -eq 0) "tasks='$($s.tasks)' run='$($s.run)' startup task='$($s.startupTask)'"
Remove-Item -Recurse -Force $Pkg -ErrorAction SilentlyContinue