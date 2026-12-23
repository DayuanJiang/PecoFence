# The icon menu in the Microsoft Store edition (by hand): the build under test as a loose package
# with the Store's identity (developer mode), started as a user starts it. A plain right-click, one
# with a build of 3 s, and a click on another icon 1 s into such a build.
#   run.sh --devmode --extra <dir> scripts/wintest/tests/menu-no-wait-packaged.ps1
# <dir> holds pf_shellext_fault.dll (target/wintest-shellext) and StoreManifest.xml (a copy of
# packaging/msix/AppxManifest.xml).
$PfAllowLogErrors = $true
trap { PfTrap $_; continue }
$Pkg = "$env:USERPROFILE\pf-store-pkg"
$Pfn = 'DayuanJiang.PecoFence_0bme5nfnaj27p'
$PkgData = "$env:LOCALAPPDATA\Packages\$Pfn"
$Cli = "$Pkg\pecofence-cli.exe"
$Desk = [Environment]::GetFolderPath('Desktop')
$ExtDir = "$PfRun\ext"
$ExtClsid = '{7C0F1E5A-51B6-4E0C-9C55-70F5C0F3A167}'
$ExtKey = 'HKCU\Software\Classes\*\shellex\ContextMenuHandlers\PfFaultTest'
Remove-Item Env:\PECOFENCE_INSTANCE, Env:\RUST_LOG -ErrorAction SilentlyContinue
function StoreLog() { return @(Get-Item "$PkgData\LocalCache\Local\PecoFence\pecofence.log", "$env:LOCALAPPDATA\PecoFence\pecofence.log" -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending | Select-Object -First 1 | ForEach-Object { $_.FullName }) }
function LogSince($n) { $f = StoreLog; if (-not $f) { return @() }; return @(Get-Content -LiteralPath $f -Encoding UTF8 | Select-Object -Skip $n) }
function LogLen() { $f = StoreLog; if (-not $f) { return 0 }; return @(Get-Content -LiteralPath $f -Encoding UTF8).Count }
function Cx() { $r = & $Cli @args 2>&1 | Out-String; return $r }
function QuitAll() {
  $h = [G]::FindWindowW('PecoFence.Control', [NullString]::Value); $r = [IntPtr]::Zero
  if ($h -ne [IntPtr]::Zero) { [G]::SendMessageTimeoutW($h, 0x11, [IntPtr]0, [IntPtr]1, 2, 5000, [ref]$r) | Out-Null; [G]::SendMessageTimeoutW($h, 0x16, [IntPtr]1, [IntPtr]1, 2, 5000, [ref]$r) | Out-Null }
  for ($i = 0; $i -lt 40 -and (Get-Process pecofence -ErrorAction SilentlyContinue); $i++) { Start-Sleep -Milliseconds 250 }
  Get-Process pecofence, pecofence-watchdog, pecofence-shell -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
}
function Watch($sw, $until) {
  $seen = @(); $cur = $null
  while ($sw.ElapsedMilliseconds -lt $until) {
    $m = @([W]::Tops('#32768')) | Select-Object -First 1; $now = [int]$sw.ElapsedMilliseconds
    if ($m -and -not $cur) { $r = Rect $m; $cur = [pscustomobject]@{ at = $now; x = $r.L; y = $r.T; h = $m; texts = '' }; $seen += $cur }
    elseif ($m -and $cur -and -not $cur.texts -and $now - $cur.at -ge 250) { $cur.texts = MenuTexts $m }
    elseif (-not $m -and $cur) { $cur = $null }
    Start-Sleep -Milliseconds 25
  }
  if ($cur -and -not $cur.texts) { $cur.texts = MenuTexts $cur.h }
  return $seen
}
function Said($seen) { if (@($seen).Count -eq 0) { return 'no menu' }; return ((@($seen) | ForEach-Object { $t = "$($_.texts)"; if ($t.Length -gt 60) { $t = $t.Substring(0, 60) + '...' }; "menu at $($_.at) ms at $($_.x),$($_.y) [$t]" }) -join ' ; ') }

Case 'setup'
QuitAll
Get-AppxPackage DayuanJiang.PecoFence -ErrorAction SilentlyContinue | Remove-AppxPackage -ErrorAction SilentlyContinue
Remove-Item -Recurse -Force $Pkg, $PkgData, "$env:APPDATA\PecoFence", "$env:LOCALAPPDATA\PecoFence" -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $Pkg, "$Pkg\Assets", $ExtDir | Out-Null
Copy-Item "$PfBin\*.exe", "$PfBin\*.dll" $Pkg -Force
Add-Type -AssemblyName System.Drawing
$bmp = New-Object Drawing.Bitmap 150, 150; $g = [Drawing.Graphics]::FromImage($bmp); $g.DrawImage([Drawing.Icon]::ExtractAssociatedIcon("$PfBin\pecofence.exe").ToBitmap(), 0, 0, 150, 150); $g.Dispose()
foreach ($n in 'StoreLogo', 'Square150x150Logo', 'Square44x44Logo', 'Wide310x150Logo', 'SmallTile', 'LargeTile', 'SplashScreen') { $bmp.Save("$Pkg\Assets\$n.png", [Drawing.Imaging.ImageFormat]::Png) }
$bmp.Dispose()
$m = [IO.File]::ReadAllText("$PfExtra\StoreManifest.xml")
$m = $m -replace '__IDENTITY_NAME__', 'DayuanJiang.PecoFence' -replace '__IDENTITY_PUBLISHER__', 'CN=94E0B5CF-FE67-4C83-862C-83AAB7BFABF1' -replace '__VERSION__', '0.5.5.0' -replace '__PUBLISHER_DISPLAY_NAME__', 'PecoFence test'
$m = [regex]::Replace($m, '(?s)<Extensions>.*</Extensions>', '')
[IO.File]::WriteAllText("$Pkg\AppxManifest.xml", $m)
$err = ''
try { Add-AppxPackage -Register "$Pkg\AppxManifest.xml" -ErrorAction Stop } catch { $err = "$_" }
$p = Get-AppxPackage DayuanJiang.PecoFence
Check 'the build is registered as a package with the Store''s identity' ($p -and $p.PackageFamilyName -eq $Pfn) "family name $($p.PackageFamilyName) $err"
Copy-Item "$PfExtra\pf_shellext_fault.dll" $ExtDir -Force
& reg.exe add "HKCU\Software\Classes\CLSID\$ExtClsid" /ve /d 'PecoFence fault test' /f | Out-Null
& reg.exe add "HKCU\Software\Classes\CLSID\$ExtClsid\InprocServer32" /ve /d "$ExtDir\pf_shellext_fault.dll" /f | Out-Null
& reg.exe add "HKCU\Software\Classes\CLSID\$ExtClsid\InprocServer32" /v ThreadingModel /d Apartment /f | Out-Null
& reg.exe add $ExtKey /ve /d $ExtClsid /f | Out-Null
foreach ($f in 'pk a.txt', 'pk b.txt', 'pk c.txt') { Set-Content -LiteralPath (Join-Path $Desk $f) 'x' }
# The packaged program takes its environment from the user's variables: the hang watch at 100 ms.
[Environment]::SetEnvironmentVariable('PECOFENCE_HANG_MS', '100', 'User')
[G]::Click(700, 450); Start-Sleep -Milliseconds 300
Start-Process explorer.exe "shell:AppsFolder\$Pfn!PecoFence"
$h = WaitWin 'PecoFence.Control' 30 -Hidden
Start-Sleep -Seconds 6
Cx settings set language en | Out-Null
Cx settings set featureTips false | Out-Null
Cx fence create --title Pk --rect '300,160,300,150' | Out-Null
Cx item move (Join-Path $Desk 'pk a.txt') (Join-Path $Desk 'pk b.txt') (Join-Path $Desk 'pk c.txt') --to Pk | Out-Null
Cx fence set Pk sort name | Out-Null
Start-Sleep -Seconds 6
$log = StoreLog
$id = @(Get-Content -LiteralPath $log -Encoding UTF8 | Where-Object { $_ -match 'install=' }) | Select-Object -First 1
$fence = ((Cx fence get Pk).Trim() | ConvertFrom-Json); if ($fence.fence) { $fence = $fence.fence }
$wr = $fence.windowRect; $pitch = $wr.w / [int]$fence.fit.columns
$a = @([int]($wr.x + $pitch / 2), [int]($wr.y + 76)); $b = @([int]($wr.x + $pitch + $pitch / 2), [int]($wr.y + 76))
Check 'PecoFence runs as the Store edition' ($h -ne [IntPtr]::Zero -and "$id" -match 'Microsoft Store') "control window $h; log $log; $("$id" -replace '^\S+\s+\S+\s+\S+\s+', '' | ForEach-Object { if ($_.Length -gt 200) { $_.Substring(0, 200) } else { $_ } }); icons a=$($a -join ',') b=$($b -join ',')"

Case 'the icon menu in the Store edition'
function One($label, $fault, [scriptblock]$do, $until) {
  CloseMenus
  if ($fault) { Set-Content "$ExtDir\fault.txt" $fault -Encoding ASCII } else { Remove-Item "$ExtDir\fault.txt" -ErrorAction SilentlyContinue }
  $n = LogLen
  $sw = [Diagnostics.Stopwatch]::StartNew()
  [G]::RClick($a[0], $a[1])
  $seen = @()
  if ($do) { $seen = @(Watch $sw 1000); & $do | Out-Null }
  $seen += @(Watch $sw $until)
  [G]::Shot("$PfShots\$label.png")
  CloseMenus; Start-Sleep -Milliseconds 700
  $l = @(LogSince $n)
  $gap = 0; foreach ($x in $l) { if ($x -match 'UI thread responding again ms=(\d+)') { $gap = [Math]::Max($gap, [int]$Matches[1]) } }
  $o = [pscustomobject]@{ seen = $seen; said = (Said $seen); gap = $gap
    built = (@($l | Where-Object { $_ -match ': item menu built' } | ForEach-Object { if ($_ -match ' ms=([\d.]+).* reason=(\S+)') { "ms=$($Matches[1]) reason=$($Matches[2])" } }) -join '; ')
    notShown = (@($l | Where-Object { $_ -match 'item menu not shown' } | ForEach-Object { $_ -replace '^.*item menu not shown', 'item menu not shown' }) -join '; ')
    helper = @($l | Where-Object { $_ -match 'shell helper' }).Count }
  Log "OBS $label | $($o.said) | built: $($o.built) | longest stretch without a message: $gap ms | $($o.notShown) | shell helper lines: $($o.helper)"
  return $o
}
$o = One 'K0-plain' '' $null 3000
Check 'K0 a right-click on an icon: the menu comes at the click''s point with Windows'' entries and the test extension''s' (@($o.seen).Count -eq 1 -and [Math]::Abs($o.seen[0].x - $a[0]) -le 4 -and $o.seen[0].texts -match 'PF fault test' -and $o.seen[0].texts -match 'Cut') "$($o.said); built: $($o.built)"
$o = One 'K1-slow' 'QueryContextMenu slow 3000' $null 6000
Check 'K1 a build of 3 s: the menu comes when it is built, and the UI thread takes its messages meanwhile' (@($o.seen).Count -eq 1 -and $o.seen[0].at -ge 2700 -and $o.seen[0].texts -match 'PF fault test' -and $o.gap -lt 150) "$($o.said); built: $($o.built); longest stretch without a message $($o.gap) ms"
$o = One 'K2-click' 'QueryContextMenu slow 3000' { [G]::Click($b[0], $b[1]) } 6000
Check 'K2 a click on another icon 1 s into the build: no menu comes, and the log says why' (@($o.seen).Count -eq 0 -and $o.notShown -match 'a mouse button') "$($o.said); $($o.notShown)"

Case 'cleanup'
QuitAll
[Environment]::SetEnvironmentVariable('PECOFENCE_HANG_MS', $null, 'User')
Get-AppxPackage DayuanJiang.PecoFence -ErrorAction SilentlyContinue | Remove-AppxPackage -ErrorAction SilentlyContinue
& reg.exe delete $ExtKey /f 2>$null | Out-Null
& reg.exe delete "HKCU\Software\Classes\CLSID\$ExtClsid" /f 2>$null | Out-Null
foreach ($f in 'pk a.txt', 'pk b.txt', 'pk c.txt') { Remove-Item -LiteralPath (Join-Path $Desk $f) -ErrorAction SilentlyContinue }
Remove-Item -Recurse -Force $Pkg, $PkgData, "$env:APPDATA\PecoFence", "$env:LOCALAPPDATA\PecoFence" -ErrorAction SilentlyContinue
Check 'the package is gone' (-not (Get-AppxPackage DayuanJiang.PecoFence -ErrorAction SilentlyContinue)) ''
