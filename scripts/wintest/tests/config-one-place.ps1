# One configuration folder for the Microsoft Store edition and the setup edition
# (crates/app/src/app/shared_folder.rs): the Store edition reads and writes the real
# %APPDATA%\PecoFence. Its own folder of before, in the package folder, is brought over at the
# first start and kept there under the name PecoFence.before-shared.
# The Store edition is a loose package with the Store's identity (developer mode); the setup
# edition is the build's files where Setup puts them, started without arguments; the portable
# edition is the same files started with --portable.
#   Part M  every change of edition, and both side by side: what the first start of the second
#           edition shows. --var Era=before gives the expectations of a build from before this
#           change (run with it: bin-056).
#   Part N  a new Store installation.
#   Part E  an existing Store user: the released files first (used: tabs, a folder fence, a
#           rule, plugin fences, a snapshot, a theme file, seven backups), then the build under
#           test; a save; the setup edition; back to 0.5.6; the package removed.
#   Part B  both folders hold a used layout: the one saved last shows, the card asks about the
#           other one. B1, B2: the real folder's saved last (接着用, 不用; x, 30 seconds);
#           B3, B4: the Store edition's own saved last (the same four answers).
#   Part F  the copy made to fail: a file of the own folder held open, the real folder not
#           writable, a file of the real folder held open.
#   Part G  the probe sent to the package folder (a DEBUG build in extra\bin-debug, started
#           with pf's user variable PECOFENCE_TEST_PROBE_PRIVATE).
#   Part L  the card of Part B in each of the eleven languages (crops): L1 the real folder's
#           layout saved last, L2 the Store edition's own.
# English interface, 1600x900 at 100 %. Manual: the box needs an administrator first (pf may not
# write HKCU\...\Run, usage reports cannot leave the box, developer mode on), as found-layout.ps1.
#   run.sh --extra <dir> --var Part=M [--var Era=before] scripts/wintest/tests/config-one-place.ps1
# <dir> holds old-portable.zip (the released 0.5.5 ZIP), AppxManifest.xml (packaging/msix),
# bin-056\ (a build from before this change that has the card 'Found your earlier layout'; the
# steps call it 0.5.6) and bin-debug\ (a debug build of this one).
if (-not $Part) { $Part = 'M' }
if (-not $Era) { $Era = 'after' }
$Prog = "$env:LOCALAPPDATA\Programs\PecoFence"
$Zip = "$env:USERPROFILE\Downloads\pf-portable-copy"
$Pkg = "$env:USERPROFILE\pf-store-pkg"
$Old = "$PfRun\released"
$Pfn = 'DayuanJiang.PecoFence_0bme5nfnaj27p'
$PkgData = "$env:LOCALAPPDATA\Packages\$Pfn"
$Own = "$PkgData\LocalCache\Roaming\PecoFence"
$Kept = "$PkgData\LocalCache\Roaming\PecoFence.before-shared"
$StoreLog = "$PkgData\LocalCache\Local\PecoFence\pecofence.log"
$Real = "$env:APPDATA\PecoFence"
$RealLocal = "$env:LOCALAPPDATA\PecoFence"
$RunKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$Docs = [Environment]::GetFolderPath('MyDocuments')
$TFound = 'Found your earlier layout'
$TFirst = 'Desktop, Files and documents, Folders, Programs'
$TStoreSnap = 'Earlier layout of the Microsoft Store edition'
$UsageTestUrl = 'http://127.0.0.1:9'
$Differ = '^settings\.(autostart|menuStyle)='
$env:PECOFENCE_USAGE_URL = $UsageTestUrl
Remove-Item Env:\PECOFENCE_INSTANCE, Env:\PECOFENCE_UPDATE_URL, Env:\PECOFENCE_PLUGINS_URL, Env:\RUST_LOG -ErrorAction SilentlyContinue

function RunWritable() { try { New-ItemProperty $RunKey -Name 'PfProbe' -Value 'x' -ErrorAction Stop | Out-Null; Remove-ItemProperty $RunKey -Name 'PfProbe' -ErrorAction SilentlyContinue; return $true } catch { return $false } }
# Every quit copies the logs that are there: the guard and the checks at the end read them.
$script:KeptLogs = 0
function KeepLogs() {
  New-Item -ItemType Directory -Force "$PfRun\logs" | Out-Null
  $script:KeptLogs++
  $all = @(Get-ChildItem "$RealLocal\*.log" -ErrorAction SilentlyContinue) + @(Get-ChildItem "$PkgData\LocalCache\Local\PecoFence\*.log" -ErrorAction SilentlyContinue)
  foreach ($f in $all) {
    if ($f.LastWriteTime -lt $PfJobStart) { continue }
    $where = if ($f.FullName -like "$PkgData*") { 'store' } else { 'real' }
    Copy-Item $f.FullName ("$PfRun\logs\app-{0:d2}-{1}-{2}" -f $script:KeptLogs, $where, $f.Name) -Force
  }
}
function QuitAny() {
  $r = [IntPtr]::Zero
  for ($k = 0; $k -lt 3; $k++) {
    $h = [G]::FindWindowW('PecoFence.Control', [NullString]::Value)
    if ($h -eq [IntPtr]::Zero) { break }
    [G]::SendMessageTimeoutW($h, 0x11, [IntPtr]0, [IntPtr]1, 2, 5000, [ref]$r) | Out-Null
    [G]::SendMessageTimeoutW($h, 0x16, [IntPtr]1, [IntPtr]1, 2, 5000, [ref]$r) | Out-Null
    for ($i = 0; $i -lt 40 -and ([G]::FindWindowW('PecoFence.Control', [NullString]::Value) -eq $h); $i++) { Start-Sleep -Milliseconds 250 }
  }
  for ($i = 0; $i -lt 40 -and (Get-Process pecofence -ErrorAction SilentlyContinue); $i++) { Start-Sleep -Milliseconds 250 }
  $left = [bool](Get-Process pecofence -ErrorAction SilentlyContinue)
  Log "QuitAny; still running: $left"
  if ($left) { Get-Process pecofence, pecofence-watchdog, pecofence-shell -ErrorAction SilentlyContinue | Stop-Process -Force }
  Start-Sleep -Milliseconds 500
  KeepLogs
  return (-not $left)
}
function Unregister() {
  Get-AppxPackage DayuanJiang.PecoFence -ErrorAction SilentlyContinue | Remove-AppxPackage -ErrorAction SilentlyContinue
  Start-Sleep -Seconds 1
}
function CleanAll() {
  QuitAny | Out-Null
  Unregister
  if (Test-Path $Real) { & icacls.exe $Real /remove:d $env:USERNAME /T /C /Q 2>&1 | Out-Null }
  Remove-Item -Recurse -Force $Prog, $Zip, $Pkg, $Real, "$env:APPDATA\OpenFence", $RealLocal, $PkgData -ErrorAction SilentlyContinue
}
function Cx($exe) {
  $a = @($args | ForEach-Object { $_ })
  $r = & $exe @a 2>&1 | Out-String
  $t = $r.Trim(); if ($t.Length -gt 300) { $t = $t.Substring(0, 300) + "... ($($t.Length) chars)" }
  Log ("cli $(Split-Path -Leaf (Split-Path $exe)) " + ($a -join ' ') + " -> " + $t)
  return $r
}
function CxJson($exe) { $r = (Cx $exe @args).Trim(); if ($r -match '^[\[\{]') { return ($r | ConvertFrom-Json) }; return $null }
function MakeTestFiles() {
  foreach ($n in 'Report A.pdf', 'Notes B.txt', 'Photo C.png') { Set-Content -LiteralPath "$PfDesk\$n" -Value "found-layout $n" -Encoding ASCII }
  New-Item -ItemType Directory -Force "$Docs\PF Folder" | Out-Null
  foreach ($n in 'one.txt', 'two.txt') { Set-Content "$Docs\PF Folder\$n" $n }
}
function RemoveTestFiles() {
  foreach ($n in 'Report A.pdf', 'Notes B.txt', 'Photo C.png') { Remove-Item -LiteralPath "$PfDesk\$n" -Force -ErrorAction SilentlyContinue }
  Remove-Item -Recurse -Force "$Docs\PF Folder" -ErrorAction SilentlyContinue
}
# A used configuration through a copy's CLI: a tab group, a folder fence, a rule, a moved icon,
# a note and a clock (0.5.x makes both plugin fences at its next start), a rolled fence,
# changed settings and a snapshot.
function BuildUsed($exe) {
  Cx $exe settings set tools.enabled true | Out-Null
  Cx $exe fence create --title Work --rect '400,120,360,260' | Out-Null
  Cx $exe fence create --title Games --rect '800,120,360,260' | Out-Null
  Cx $exe fence merge Games --into Work | Out-Null
  Cx $exe fence create --portal "$Docs\PF Folder" --rect '400,420,360,220' | Out-Null
  Cx $exe rule add --name 'PDF to Work' --ext pdf --to Work --index 0 | Out-Null
  Cx $exe rule apply | Out-Null
  Cx $exe item move "$PfDesk\Notes B.txt" --to Games | Out-Null
  Cx $exe fence create --tool note --text 'Upgrade note line 1' --rect '400,660,300,180' | Out-Null
  Cx $exe fence create --tool clock --rect '720,680,260,140' | Out-Null
  Cx $exe fence create --title 'Rolled one' --rect '800,420,240,200' | Out-Null
  Cx $exe item move "$PfDesk\Photo C.png" --to 'Rolled one' | Out-Null
  Cx $exe fence roll 'Rolled one' | Out-Null
  Cx $exe settings set theme dark | Out-Null
  Cx $exe settings set iconSize 40 | Out-Null
  Start-Sleep -Seconds 2
  Cx $exe snapshot save 'before upgrade A' | Out-Null
  Cx $exe fence rename Work 'Work main' | Out-Null
  Start-Sleep -Seconds 3
}
function PluginFences($exe) {
  return @(@(CxJson $exe fence list) | Where-Object { $_ -and $_.script -and "$($_.script.path)" -match '^plugin:' } | ForEach-Object { "$($_.title)=$($_.script.path)" })
}
function WaitPlugins($exe, $want = 2, $sec = 90) {
  $p = @()
  for ($i = 0; $i -lt $sec / 3; $i++) { $p = @(PluginFences $exe); if ($p.Count -ge $want) { break }; Start-Sleep -Seconds 3 }
  return $p
}
function Flat($o, $p) {
  if ($null -eq $o) { return @("$p=null") }
  if ($o -is [System.Management.Automation.PSCustomObject]) {
    $out = @(); foreach ($pr in $o.PSObject.Properties) { $out += Flat $pr.Value "$p.$($pr.Name)" }; return $out
  }
  if ($o -is [array]) { return @("$p=[" + (($o | ForEach-Object { if ($_ -is [System.Management.Automation.PSCustomObject]) { ($_ | ConvertTo-Json -Compress -Depth 6) } else { "$_" } }) -join ',') + "]") }
  return @("$p=$o")
}
# Everything that should come along, as lines (one per fence, rule, item, snapshot, setting).
function StateLines($exe, $tag) {
  $fl = Cx $exe fence list; $rl = Cx $exe rule list; $il = Cx $exe item list; $sl = Cx $exe snapshot list; $st = Cx $exe settings get
  $lines = @()
  $fences = @(($fl | ConvertFrom-Json) | ForEach-Object { $_ } | Where-Object { $_ -and $_.id })
  $byId = @{}; foreach ($f in $fences) { $byId["$($f.id)"] = $f.title }
  foreach ($f in $fences | Sort-Object title) {
    $r = $f.rect; $rs = if ($r) { "$($r.x),$($r.y),$($r.w),$($r.h)" } else { 'none' }
    $host_ = if ($f.tabHost) { $byId["$($f.tabHost)"] } else { '' }
    $scr = if ($f.script) { $f.script.path } else { '' }
    $por = if ($f.portal) { $f.portal.path } else { '' }
    $lines += "fence $($f.title) | kind=$($f.kind) tool=$($f.tool) | rect=$rs | host=$host_ | layout=$($f.layout) icon=$($f.iconSize) rolled=$($f.rolledUp) | script=$scr | portal=$por | items=$($f.itemCount)"
  }
  foreach ($r in @(($rl | ConvertFrom-Json).list)) { if ($r) { $lines += "rule $($r.name) -> $($r.targetTitle) enabled=$($r.enabled)" } }
  foreach ($it in @(($il | ConvertFrom-Json) | ForEach-Object { $_ } | Where-Object { $_ -and $_.name }) | Sort-Object name) { $lines += "item $($it.name) in $($it.fenceTitle)" }
  foreach ($s in @(($sl | ConvertFrom-Json) | ForEach-Object { $_ } | Where-Object { $_ -and $_.id }) | Sort-Object name) { $lines += "snapshot $($s.name)" }
  foreach ($l in (Flat ($st | ConvertFrom-Json) 'settings')) { $lines += $l }
  [IO.File]::WriteAllLines("$PfRun\state-$tag.txt", [string[]]$lines, (New-Object Text.UTF8Encoding($false)))
  return $lines
}
function Missing($a, $b) { $h = @{}; foreach ($l in $b) { if ($l) { $h[$l] = 1 } }; return @($a | Where-Object { $_ -and -not $h.ContainsKey($_) }) }
function SameLines($a, $b) { return (@($a).Count -eq @($b).Count -and @(Missing $a $b).Count -eq 0 -and @(Missing $b $a).Count -eq 0) }
# Every file under a folder as "relative path | bytes | first 12 of its sha256".
function TreeList($dir) {
  if (-not (Test-Path -LiteralPath $dir)) { return @() }
  return @(Get-ChildItem -LiteralPath $dir -Recurse -File -Force | Sort-Object FullName | ForEach-Object { "$($_.FullName.Substring($dir.Length + 1)) | $($_.Length) | $((Get-FileHash -LiteralPath $_.FullName).Hash.Substring(0, 12).ToLower())" })
}
function BackupNames($dir) { return ((@(Get-ChildItem -LiteralPath "$dir\backups" -File -ErrorAction SilentlyContinue | Sort-Object Name | ForEach-Object { $_.Name }) -join ', ')) }
function WaitSaved($dir, $since, $sec = 8) {
  for ($i = 0; $i -lt $sec * 5; $i++) {
    $f = Get-Item -LiteralPath "$dir\config.json" -ErrorAction SilentlyContinue
    if ($f -and $f.LastWriteTimeUtc -gt $since) { Start-Sleep -Milliseconds 400; return $true }
    Start-Sleep -Milliseconds 200
  }
  return $false
}
# $n earlier days of daily backups: for each day a change saved by the running copy becomes
# backups\<day>.json, dated that day.
function FakeDays($cli, $dir, $n) {
  New-Item -ItemType Directory -Force "$dir\backups" | Out-Null
  $name = 'Rolled one'
  for ($i = $n; $i -ge 1; $i--) {
    $t = [DateTime]::UtcNow
    $new = "Rolled one day $i"
    Cx $cli fence rename $name $new | Out-Null
    $name = $new
    WaitSaved $dir $t | Out-Null
    $day = [DateTime]::UtcNow.Date.AddDays(-$i)
    $file = $day.ToString('yyyy-MM-dd') + '.json'
    Copy-Item -LiteralPath "$dir\config.json" "$dir\backups\$file" -Force
    (Get-Item -LiteralPath "$dir\backups\$file").LastWriteTimeUtc = $day.AddHours(9)
  }
  $t = [DateTime]::UtcNow
  Cx $cli fence rename $name 'Rolled one' | Out-Null
  WaitSaved $dir $t | Out-Null
}
function Today() { return [DateTime]::UtcNow.Date.ToString('yyyy-MM-dd') + '.json' }
# The card's buttons at 100 % in English: 「接着用」 at the right, 「不用」 left of it (each 120 px
# wide, 8 px apart, 16 px from the card's edge), × in the corner.
function CardAction($h) { $r = Rect $h; [G]::Click($r.R - 76, $r.B - 32); Start-Sleep -Milliseconds 900; ParkMouse 700 450 }
function CardPlain($h) { $r = Rect $h; [G]::Click($r.R - 204, $r.B - 32); Start-Sleep -Milliseconds 900; ParkMouse 700 450 }
function CardCross($h) { $r = Rect $h; [G]::Click($r.R - 24, $r.T + 24); Start-Sleep -Milliseconds 300; ParkMouse 700 450 }
function CardText($h, $name) { $r = Rect $h; Crop $name ([Math]::Max(0, $r.L - 12)) ([Math]::Max(0, $r.T - 12)) ($r.R - $r.L + 24) ($r.B - $r.T + 24) | Out-Null; return ((OcrText $r.L $r.T ($r.R - $r.L) ($r.B - $r.T) "$name-ocr") -replace '\s+', ' ') }
# The earlier copy is used: its fences, a theme file, seven daily backups. Returns its state.
function UseOld($cli, $dir, [scriptblock]$Start, $tag) {
  trap { PfTrap $_; continue }
  BuildUsed $cli
  QuitAny | Out-Null
  & $Start | Out-Null
  CloseNotice | Out-Null
  $plug = @(WaitPlugins $cli 2 100)
  Start-Sleep -Seconds 3
  CloseNotice | Out-Null
  New-Item -ItemType Directory -Force "$dir\themes" | Out-Null
  Set-Content "$dir\themes\pf-test.json" '{ "base": "fluent" }' -Encoding ASCII
  FakeDays $cli $dir 6
  $lines = StateLines $cli $tag
  $own = @(@(CxJson $cli fence list) | Where-Object { $_ -and $_.id -and $_.kind -ne 'inbox' }).Count
  Check 'the earlier copy is used: a tab group, a folder fence, a rule, two plugin fences, a rolled fence, a snapshot' ($plug.Count -ge 2 -and @($lines -match 'host=Work main').Count -eq 1 -and @($lines -match 'portal=.*PF Folder').Count -eq 1 -and @($lines -match 'rolled=True').Count -ge 1 -and @($lines -match '^rule PDF to Work').Count -eq 1 -and @($lines -match '^snapshot before upgrade A$').Count -eq 1) "$own fences besides the desktop one; plugin fences: $($plug -join ', ')"
  Check 'it has seven daily backups: six earlier days and today' (@(TreeList "$dir\backups").Count -eq 7) (BackupNames $dir)
  return [pscustomobject]@{ lines = $lines; own = $own }
}

function LogLines($re, [string]$file) { return @(Get-Content -LiteralPath $file -Encoding UTF8 -ErrorAction SilentlyContinue | Where-Object { $_ -match $re } | ForEach-Object { $_ -replace '"', '' }) }
# The Store edition's log of this start. It is in the package folder; when the real %LOCALAPPDATA%\PecoFence
# holds a log of another edition and the package's folder has none of that name at the moment
# (it was just put aside as the previous one), Windows hands the Store edition the real file.
function StoreLogNow() {
  $two = @(Get-Item $StoreLog, "$RealLocal\pecofence.log" -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending)
  if ($two.Count) { return $two[0].FullName }; return $StoreLog
}
function Shared([string]$file = (StoreLogNow)) { return @(LogLines 'shared folder: ' $file | ForEach-Object { $_ -replace '^.*shared folder: ', '' }) }
function Loaded([string]$file) { return "$(LogLines 'config loaded' $file | Select-Object -Last 1)" -replace '^.*config loaded path=\S+ ', '' }
function Cards() { return @([W]::Tops('PecoFence.Notice') | Where-Object { [G]::IsWindowVisible($_) }) }
function CardTitles() { return ((Cards | ForEach-Object { [L]::Text($_) }) -join ' | ') }
function WaitCard($title, $sec = 6) {
  for ($i = 0; $i -lt $sec * 5; $i++) { foreach ($h in Cards) { if ([L]::Text($h) -match $title) { Start-Sleep -Milliseconds 600; return $h } }; Start-Sleep -Milliseconds 200 }
  return [IntPtr]::Zero
}
function WaitNoCard($title, $sec = 6) {
  for ($i = 0; $i -lt $sec * 5; $i++) { if (@(Cards | Where-Object { [L]::Text($_) -match $title }).Count -eq 0) { return $true }; Start-Sleep -Milliseconds 200 }
  return $false
}
function Titles($cli) { return ((@(CxJson $cli fence list) | Where-Object { $_ -and $_.id } | ForEach-Object { $_.title } | Sort-Object) -join ', ') }
function Snapshots($cli) { return ((@(CxJson $cli snapshot list) | Where-Object { $_ -and $_.id } | ForEach-Object { $_.name } | Sort-Object) -join ', ') }
function Rules($cli) { return ((@((CxJson $cli rule list).list) | Where-Object { $_ } | ForEach-Object { $_.name } | Sort-Object) -join ', ') }
function Put($bin, $dir) { New-Item -ItemType Directory -Force $dir | Out-Null; Copy-Item "$bin\*.exe", "$bin\*.dll" $dir -Force }
function Released() {
  if (-not (Test-Path "$Old\pecofence.exe")) { Expand-Archive "$PfExtra\old-portable.zip" -DestinationPath $Old -Force }
  return [Diagnostics.FileVersionInfo]::GetVersionInfo("$Old\pecofence.exe").FileVersion
}
# The files of $bin as the Store edition: a loose package with the Store's identity
# (packaging/msix/identity.json), without the startup task and the alias.
function Register($bin) {
  Put $bin $Pkg
  New-Item -ItemType Directory -Force "$Pkg\Assets" | Out-Null
  Add-Type -AssemblyName System.Drawing
  $bmp = New-Object Drawing.Bitmap 150, 150; $g = [Drawing.Graphics]::FromImage($bmp); $g.DrawImage([Drawing.Icon]::ExtractAssociatedIcon("$PfBin\pecofence.exe").ToBitmap(), 0, 0, 150, 150); $g.Dispose()
  foreach ($n in 'StoreLogo', 'Square150x150Logo', 'Square44x44Logo', 'Wide310x150Logo', 'SmallTile', 'LargeTile', 'SplashScreen') { $bmp.Save("$Pkg\Assets\$n.png", [Drawing.Imaging.ImageFormat]::Png) }
  $bmp.Dispose()
  $m = [IO.File]::ReadAllText("$PfExtra\AppxManifest.xml")
  $m = $m -replace '__IDENTITY_NAME__', 'DayuanJiang.PecoFence' -replace '__IDENTITY_PUBLISHER__', 'CN=94E0B5CF-FE67-4C83-862C-83AAB7BFABF1' -replace '__VERSION__', '0.5.5.0' -replace '__PUBLISHER_DISPLAY_NAME__', 'PecoFence test'
  $m = [regex]::Replace($m, '(?s)<Extensions>.*</Extensions>', '')
  [IO.File]::WriteAllText("$Pkg\AppxManifest.xml", $m)
  $err = ''
  try { Add-AppxPackage -Register "$Pkg\AppxManifest.xml" -ErrorAction Stop } catch { $err = "$_" }
  $p = Get-AppxPackage DayuanJiang.PecoFence
  return "family name=$($p.PackageFamilyName) $err"
}
function CliOf($ed) { if ($ed -eq 'setup') { return "$Prog\pecofence-cli.exe" }; if ($ed -eq 'store') { return "$Pkg\pecofence-cli.exe" }; return "$Zip\pecofence-cli.exe" }
function LogOf($ed) { if ($ed -eq 'store') { return (StoreLogNow) }; return "$RealLocal\pecofence.log" }
function Install($ed, $bin = $PfBin) {
  if ($ed -eq 'setup') { Put $bin $Prog } elseif ($ed -eq 'store') { if (Get-AppxPackage DayuanJiang.PecoFence) { Put $bin $Pkg } else { Register $bin | Out-Null } } else { Put $bin $Zip }
}
function StartEd($ed) {
  # The desktop is the window in front, as when a user starts a program from it.
  [G]::Click(700, 450); Start-Sleep -Milliseconds 300
  if ($ed -eq 'setup') { Start-Process explorer.exe "`"$Prog\pecofence.exe`"" }
  elseif ($ed -eq 'store') { Start-Process explorer.exe "shell:AppsFolder\$Pfn!PecoFence" }
  else { Start-Process "$Zip\pecofence.exe" -ArgumentList '--portable' -WorkingDirectory $Zip }
  $h = WaitWin 'PecoFence.Control' 30 -Hidden
  Start-Sleep -Seconds 4
  return $h
}
function CloseCards() { for ($i = 0; $i -lt 4 -and (Cards).Count -gt 0; $i++) { CloseNotice | Out-Null; Start-Sleep -Milliseconds 400 } }
# A small used layout: two fences, a rule, an icon moved by hand, a snapshot, a theme file.
function UseLite($cli, $name, $dir) {
  Cx $cli fence create --title "$name A" --rect '400,120,360,260' | Out-Null
  Cx $cli fence create --title "$name B" --rect '800,120,360,260' | Out-Null
  Cx $cli rule add --name "PDF to $name A" --ext pdf --to "$name A" --index 0 | Out-Null
  Cx $cli rule apply | Out-Null
  Cx $cli item move "$PfDesk\Notes B.txt" --to "$name B" | Out-Null
  Cx $cli snapshot save "snap of $name" | Out-Null
  $t = [DateTime]::UtcNow
  Cx $cli fence create --title "$name C" --rect '400,420,300,200' | Out-Null
  WaitSaved $dir $t | Out-Null
  New-Item -ItemType Directory -Force "$dir\themes" | Out-Null
  Set-Content "$dir\themes\pf-test.json" '{ "base": "fluent" }' -Encoding ASCII
}
function PlaceOf($path) { if (Test-Path -LiteralPath $path) { return "$(@(Get-ChildItem -LiteralPath $path -Recurse -File -Force).Count) files" }; return 'no folder' }
function Places() { return "real folder: $(PlaceOf $Real); own folder in the package: $(PlaceOf $Own); kept folder: $(PlaceOf $Kept)" }

Case 'the box and the builds'
CloseWindows
CleanAll
RemoveTestFiles
MakeTestFiles
$user = [Environment]::GetEnvironmentVariable('PECOFENCE_USAGE_URL', 'User')
$ip = "$((Resolve-DnsName usage.pecofence.jiang.jp -ErrorAction SilentlyContinue | Select-Object -First 1).IPAddress)"
$writable = RunWritable
$dev = (Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\AppModelUnlock' -ErrorAction SilentlyContinue).AllowDevelopmentWithoutDevLicense
$winBuild = (Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion').CurrentBuild
Check 'the box is prepared: pf cannot write the Run key, usage reports cannot reach the service, developer mode is on' (-not $writable -and $user -eq $UsageTestUrl -and $ip -eq '127.0.0.1' -and $dev -eq 1) "Windows build $winBuild; Run key writable=$writable; user variable=$user; usage.pecofence.jiang.jp resolves to $ip; developer mode=$dev; mode=$Era; build under test $((Get-FileHash "$PfBin\pecofence.exe").Hash.Substring(0, 12))"
if (-not [W]::IconsVisible()) { [W]::ToggleIcons(); Start-Sleep -Seconds 1 }

# ---- Part M: every change of edition
function Cell($from, $to, $want) {
  trap { PfTrap $_; continue }
  Case "M $from to $to"
  CleanAll
  Install $from
  $h = StartEd $from
  CloseCards
  $t = [DateTime]::UtcNow
  Cx (CliOf $from) fence create --title "Made by $from" --rect '400,120,360,260' | Out-Null
  Cx (CliOf $from) fence create --title "Second of $from" --rect '800,120,360,260' | Out-Null
  Start-Sleep -Seconds 3
  $t0 = Titles (CliOf $from)
  Shot "m-$Era-$from-to-$to-1-$from"
  QuitAny | Out-Null
  Install $to
  $h = StartEd $to
  $c = WaitCard '.' 10
  $card = CardTitles
  $t1 = Titles (CliOf $to)
  ParkMouse
  Shot "m-$Era-$from-to-$to-2-$to"
  $sees = 'other'
  if ($t1 -match "Made by $from") { $sees = 'same layout' } elseif ($card -match $TFound) { $sees = 'card' } elseif ($t1 -eq $TFirst) { $sees = 'three new fences' }
  $t2 = ''
  if ($sees -eq 'card') {
    CardAction (WaitCard $TFound 3)
    WaitNoCard $TFound 10 | Out-Null
    Start-Sleep -Seconds 5
    $t2 = Titles (CliOf $to)
    if ($t2 -match "Made by $from") { $sees = 'card, then same layout' }
    Shot "m-$Era-$from-to-$to-3-taken"
  }
  Check "$from to $($to): $want" ($h -ne [IntPtr]::Zero -and $sees -eq $want) "sees: $sees; fences of $($from): $t0; fences of $to at its first start: $t1; cards: $card; after the card's button: $t2; $(Loaded (LogOf $to)); $(Places)"
  CloseCards
  QuitAny | Out-Null
}
function SideBySide($want) {
  trap { PfTrap $_; continue }
  Case 'M setup and Store side by side, the Store edition first'
  CleanAll
  Install 'store'
  StartEd 'store' | Out-Null
  CloseCards
  Cx (CliOf 'store') fence create --title 'Made by store' --rect '400,120,360,260' | Out-Null
  Start-Sleep -Seconds 3
  QuitAny | Out-Null
  Install 'setup'
  StartEd 'setup' | Out-Null
  $c = WaitCard '.' 10
  $card = CardTitles
  if ($card -match $TFound) { CardPlain (WaitCard $TFound 3); Start-Sleep -Seconds 1 }
  CloseCards
  Cx (CliOf 'setup') fence create --title 'Made by setup' --rect '800,120,360,260' | Out-Null
  Start-Sleep -Seconds 3
  $ts = Titles (CliOf 'setup')
  Shot "m-$Era-side-1-setup"
  QuitAny | Out-Null
  StartEd 'store' | Out-Null
  CloseCards
  $tm = Titles (CliOf 'store')
  Cx (CliOf 'store') fence create --title 'Later in store' --rect '400,420,300,200' | Out-Null
  Start-Sleep -Seconds 3
  Shot "m-$Era-side-2-store"
  QuitAny | Out-Null
  StartEd 'setup' | Out-Null
  CloseCards
  $ts2 = Titles (CliOf 'setup')
  QuitAny | Out-Null
  $sees = 'other'
  if ($ts -match 'Made by store' -and $tm -match 'Made by setup' -and $ts2 -match 'Later in store') { $sees = 'one layout' }
  elseif ($ts -notmatch 'Made by store' -and $tm -notmatch 'Made by setup' -and $ts2 -notmatch 'Later in store') { $sees = 'two layouts' }
  Check "setup and Store side by side: $want" ($sees -eq $want) "sees: $sees; setup at its first start (card: $card): $ts; Store afterwards: $tm; setup after a change in the Store edition: $ts2; $(Places)"
}
function PartM() {
  $w = @{
    'setup-store' = @('same layout', 'same layout'); 'store-setup' = @('card, then same layout', 'same layout')
    'setup-portable' = @('three new fences', 'three new fences'); 'portable-setup' = @('card, then same layout', 'card, then same layout')
    'store-portable' = @('three new fences', 'three new fences'); 'portable-store' = @('three new fences', 'card, then same layout')
    'side' = @('two layouts', 'one layout')
  }
  $i = if ($Era -eq 'before') { 0 } else { 1 }
  foreach ($pair in 'setup-store', 'store-setup', 'setup-portable', 'portable-setup', 'store-portable', 'portable-store') {
    $p = $pair -split '-'
    Cell $p[0] $p[1] $w[$pair][$i]
  }
  SideBySide $w['side'][$i]
}

# ---- Part N: a new Store installation
function PartN() {
  trap { PfTrap $_; continue }
  Case 'N a new Store installation, nothing of PecoFence in the profile'
  CleanAll
  $reg = Register $PfBin
  $h = StartEd 'store'
  $tip = WaitCard '^Tip 1/' 12
  $s = @(Shared)
  $ps = "$(LogLines 'process started' (StoreLogNow) | Select-Object -Last 1)" -replace '^.*process started ', ''
  Check 'N1 it runs as the Store edition' ($h -ne [IntPtr]::Zero -and $ps -match 'install=Microsoft Store packaged=true') "$reg; $ps"
  Check 'N2 the real %APPDATA%\PecoFence was made by a child process before the first save, the probe file landed in it and is gone again' (@($s -match '^made by a child process made=Ok\(Some\(0\)\)').Count -eq 1 -and @($s -match '^probe file written had_own=false had_kept=false had_shared=false outcome=shared folder').Count -eq 1 -and -not (Test-Path "$Real\shared-folder.probe")) ($s -join ' | ')
  Shot 'n-first-start'
  CloseCards
  $t = [DateTime]::UtcNow
  Cx (CliOf 'store') fence create --title 'Made by store' --rect '400,120,360,260' | Out-Null
  WaitSaved $Real $t | Out-Null
  $txt = if (Test-Path "$Real\config.json") { [IO.File]::ReadAllText("$Real\config.json") } else { '' }
  Check 'N3 a first start as for any new user (three fences, the first tip), and its configuration is in the real folder; the package has no folder of its own' ($tip -ne [IntPtr]::Zero -and (Loaded (StoreLogNow)) -match 'storage=appdata .*source=new .*first_run=true' -and $txt -match 'Made by store' -and -not (Test-Path $Own) -and -not (Test-Path $Kept)) "$(Loaded (StoreLogNow)); $(Places); real folder: $((TreeList $Real | ForEach-Object { ($_ -split ' \| ')[0] }) -join ', ')"
  QuitAny | Out-Null
  $h = StartEd 'store'
  CloseCards
  $s2 = @(Shared)
  Check 'N4 the next start: the folder is there, the probe lands in it, the fence is there' (@($s2 -match '^probe file written had_own=false had_kept=false had_shared=true outcome=shared folder').Count -eq 1 -and @($s2 -match 'child process').Count -eq 0 -and (Titles (CliOf 'store')) -match 'Made by store') "$($s2 -join ' | '); fences: $(Titles (CliOf 'store'))"
  QuitAny | Out-Null
  Install 'setup'
  $h = StartEd 'setup'
  $card = CardTitles
  Check 'N5 the setup edition, started for the first time, shows the same fences and no card about a layout' ((Titles (CliOf 'setup')) -match 'Made by store' -and $card -notmatch $TFound) "fences: $(Titles (CliOf 'setup')); cards: $card"
  QuitAny | Out-Null
}

# ---- Part E: an existing Store user
function PartE() {
  trap { PfTrap $_; continue }
  Case 'E1 the released files as the Store edition, used'
  CleanAll
  $rel = Released
  $reg = Register $Old
  $scli = CliOf 'store'
  $h = StartEd 'store'
  CloseCards
  Check 'the released Store edition keeps its configuration in the package folder; no real %APPDATA%\PecoFence' ($h -ne [IntPtr]::Zero -and (Test-Path "$Own\config.json") -and -not (Test-Path $Real)) "released version $rel; $reg; $(Places)"
  $old = UseOld $scli $Own { StartEd 'store' } 'e1-old'
  ParkMouse
  Shot 'e1-released-store'
  Check 'the released Store edition quits' (QuitAny) ''
  $before = @(TreeList $Own); $backups = @(TreeList "$Own\backups")

  Case 'E2 the update: the first start of the build under test'
  Put $PfBin $Pkg
  $h = StartEd 'store'
  $card = CardTitles
  Start-Sleep -Seconds 4
  ParkMouse
  Shot 'e2-after-update'
  $s = @(Shared)
  $now = StateLines $scli 'e2-new'
  $m = @(Missing $old.lines $now | Where-Object { $_ -notmatch $Differ })
  Check 'every fence, tab, folder fence, plugin fence, rolled fence, rule, item, snapshot and setting is as before the update; no card about a layout' ($h -ne [IntPtr]::Zero -and $m.Count -eq 0 -and $card -notmatch $TFound) ("cards: $card; missing: " + ($m -join ' ; ') + " || new: " + ((Missing $now $old.lines) -join ' ; '))
  Check 'it reads the real folder (storage=appdata, source=config.json, no first run)' ((Loaded (StoreLogNow)) -match 'storage=appdata .*source=config\.json .*first_run=false') (Loaded (StoreLogNow))
  $plug = @(PluginFences $scli)
  $ids = @(Get-ChildItem "$Kept\plugins" -Directory -ErrorAction SilentlyContinue | ForEach-Object { $_.Name })
  $here = @($ids | Where-Object { Test-Path "$Real\plugins\$_\current.txt" })
  $data = @(Missing (TreeList "$Kept\plugins-data" | ForEach-Object { ($_ -split ' \| ')[0] }) (TreeList "$Real\plugins-data" | ForEach-Object { ($_ -split ' \| ')[0] }))
  Check 'the plugins, their data and the theme file are in the real folder, and the plugin fences run' ($plug.Count -ge 2 -and $ids.Count -ge 2 -and $here.Count -eq $ids.Count -and $data.Count -eq 0 -and (Test-Path "$Real\themes\pf-test.json")) "plugin fences: $($plug -join ', '); plugins before: $($ids -join ', '); in the real folder: $($here -join ', '); data files missing: $($data -join ', ')"
  $b = @(TreeList "$Real\backups")
  $earlier = @($backups | Where-Object { $_ -notmatch [regex]::Escape((Today)) })
  Check 'the seven daily backups are in the real folder, the six of earlier days byte for byte' ($b.Count -eq 7 -and @(Missing $earlier $b).Count -eq 0) "real folder: $(BackupNames $Real); differ: $((Missing $backups $b) -join ' ; ')"
  $after = @(TreeList $Kept)
  Check 'the own folder of before is kept under its other name, byte for byte, and its old name is gone' ((SameLines $before $after) -and -not (Test-Path $Own)) "$($after.Count) files in $Kept; differ: $((Missing $after $before) -join ' ; ') $((Missing $before $after) -join ' ; '); own folder: $(PlaceOf $Own)"
  Check 'the log tells every step: the probe, the choice with the kept folder''s name, the copy and its check' (@($s -match '^probe file written had_own=true had_kept=false had_shared=false outcome=shared folder').Count -eq 1 -and @($s -match '^the Store edition.s own folder of before keeps this name outcome=Copy kept=.*PecoFence\.before-shared').Count -eq 1 -and @($s -match "^files copied, and whether each is the same as its copy copied=Ok\(\($($before.Count), true\)\)").Count -eq 1 -and @(LogLines ' WARN .*shared folder' (StoreLogNow)).Count -eq 0) ($s -join ' | ')

  Case 'E3 a change is saved into the real folder; the next start'
  $t = [DateTime]::UtcNow
  Cx $scli fence create --title 'After the update' --rect '1100,420,300,200' | Out-Null
  WaitSaved $Real $t | Out-Null
  $txt = [IO.File]::ReadAllText("$Real\config.json")
  Check 'the new fence is in the real config.json; the package has no own folder again' ($txt -match 'After the update' -and -not (Test-Path $Own)) (Places)
  Check 'the Store edition quits' (QuitAny) ''
  $h = StartEd 'store'
  CloseCards
  $s = @(Shared)
  $again = StateLines $scli 'e3-next'
  $m = @(Missing $old.lines $again | Where-Object { $_ -notmatch $Differ })
  Check 'the next start copies nothing (the kept folder is there), and everything is still there with the new fence' (@($s -match '^probe file written had_own=false had_kept=true had_shared=true outcome=shared folder').Count -eq 1 -and $s.Count -eq 1 -and $m.Count -eq 0 -and @($again -match '^fence After the update').Count -eq 1 -and (SameLines $before (TreeList $Kept))) "$($s -join ' | '); missing: $($m -join ' ; ')"
  QuitAny | Out-Null

  Case 'E4 the setup edition beside it'
  Install 'setup'
  $h = StartEd 'setup'
  $card = CardTitles
  $pl = StateLines (CliOf 'setup') 'e4-setup'
  $m = @(Missing $again $pl | Where-Object { $_ -notmatch $Differ })
  Check 'the setup edition, started for the first time, shows the same layout and no card about a layout' ($h -ne [IntPtr]::Zero -and $m.Count -eq 0 -and $card -notmatch $TFound) "cards: $card; missing: $($m -join ' ; ')"
  ParkMouse
  Shot 'e4-setup-edition'
  QuitAny | Out-Null

  Case 'E5 back to 0.5.6 of the Store edition'
  Put "$PfExtra\bin-056" $Pkg
  $h = StartEd 'store'
  CloseCards
  $v = (CxJson $scli status).appVersion
  $back = StateLines $scli 'e5-056'
  $m = @(Missing $again $back | Where-Object { $_ -notmatch $Differ })
  $t = [DateTime]::UtcNow
  Cx $scli fence create --title 'Made by 0.5.6' --rect '1100,120,300,200' | Out-Null
  WaitSaved $Real $t | Out-Null
  $txt = [IO.File]::ReadAllText("$Real\config.json")
  Check '0.5.6 as the Store edition shows the same layout, saves into the real folder and makes no folder of its own' ($h -ne [IntPtr]::Zero -and $m.Count -eq 0 -and $txt -match 'Made by 0\.5\.6' -and -not (Test-Path $Own) -and (SameLines $before (TreeList $Kept))) "version $v; missing: $($m -join ' ; '); $(Loaded (StoreLogNow)); $(Places)"
  QuitAny | Out-Null
  Put $PfBin $Pkg
  $h = StartEd 'store'
  CloseCards
  Check 'and the build under test again: the fence 0.5.6 made is there' ((Titles $scli) -match 'Made by 0\.5\.6') (Titles $scli)
  QuitAny | Out-Null

  Case 'E6 the Store edition uninstalled'
  $realFiles = @(TreeList $Real)
  Unregister
  Start-Sleep -Seconds 2
  Check 'the package is removed; Windows removed the package folder with the kept folder; the real folder is as it was' (@(Get-AppxPackage DayuanJiang.PecoFence -ErrorAction SilentlyContinue).Count -eq 0 -and (SameLines $realFiles (TreeList $Real))) "package folder left: $(Test-Path $PkgData); kept folder: $(PlaceOf $Kept); real folder: $($realFiles.Count) files"
  $h = StartEd 'setup'
  CloseCards
  Check 'the setup edition still shows the layout' ((Titles (CliOf 'setup')) -match 'Made by 0\.5\.6') (Titles (CliOf 'setup'))
  QuitAny | Out-Null
}

# ---- Parts B, L: both folders hold a used layout. $newer: 'setup' (the real folder's layout
# was saved last) or 'store' (the Store edition's own was: it made one more fence afterwards).
function BuildBoth($newer = 'setup') {
  CleanAll
  Released | Out-Null
  Register $Old | Out-Null
  StartEd 'store' | Out-Null
  CloseCards
  UseLite (CliOf 'store') 'Store' $Own
  QuitAny | Out-Null
  Put $Old $Prog
  StartEd 'setup' | Out-Null
  CloseCards
  UseLite (CliOf 'setup') 'Setup' $Real
  QuitAny | Out-Null
  if ($newer -eq 'store') {
    Start-Sleep -Seconds 2
    StartEd 'store' | Out-Null
    CloseCards
    $t = [DateTime]::UtcNow
    Cx (CliOf 'store') fence create --title 'Store D' --rect '800,420,300,200' | Out-Null
    WaitSaved $Own $t | Out-Null
    QuitAny | Out-Null
  }
  Remove-Item -Recurse -Force "$PfRun\saved" -ErrorAction SilentlyContinue
  New-Item -ItemType Directory -Force "$PfRun\saved" | Out-Null
  Copy-Item $Own "$PfRun\saved\own" -Recurse
  Copy-Item $Real "$PfRun\saved\real" -Recurse
  Put $PfBin $Pkg
  Put $PfBin $Prog
}
function RestoreBoth([switch]$OwnOnly) {
  QuitAny | Out-Null
  if (Test-Path $Real) { & icacls.exe $Real /remove:d $env:USERNAME /T /C /Q 2>&1 | Out-Null }
  Remove-Item -Recurse -Force $Own, $Kept, $Real -ErrorAction SilentlyContinue
  Copy-Item "$PfRun\saved\own" $Own -Recurse
  if (-not $OwnOnly) { Copy-Item "$PfRun\saved\real" $Real -Recurse }
}
function SavedAt($file) { return (Get-Item -LiteralPath $file).LastWriteTimeUtc.ToString('HH:mm:ss') }
# Restores the snapshot of that name (the one taken last when two have it) and says what shows.
function Back($scli, $name) {
  $id = (@(CxJson $scli snapshot list) | Where-Object { $_.name -eq $name } | Sort-Object ts | Select-Object -Last 1).id
  Cx $scli snapshot restore $id | Out-Null
  Start-Sleep -Seconds 3
  $items = ((@(CxJson $scli item list) | Where-Object { $_ -and $_.name -match 'Notes B|Report A' } | ForEach-Object { "$($_.name) in $($_.fenceTitle)" } | Sort-Object) -join ', ')
  return "fences: $(Titles $scli); items: $items"
}
function Answer($newer, $tag, $how) {
  trap { PfTrap $_; continue }
  $on = if ($newer -eq 'store') { 'Store' } else { 'Setup' }
  $other = if ($newer -eq 'store') { 'Setup' } else { 'Store' }
  $t = "$newer newer, $tag"
  Case "B $t"
  RestoreBoth
  $ownFiles = @(TreeList $Own)
  $realHash = (Get-FileHash "$Real\config.json").Hash
  $times = "own config.json saved $(SavedAt "$Own\config.json"), real config.json saved $(SavedAt "$Real\config.json")"
  $scli = CliOf 'store'
  $h = StartEd 'store'
  $c = WaitCard $TFound 15
  $text = if ($c -ne [IntPtr]::Zero) { CardText $c "b-$newer-$tag-card" } else { '' }
  $t1 = Titles $scli
  ParkMouse
  Shot "b-$newer-$tag-1-card"
  $s = @(Shared)
  $want = if ($newer -eq 'store') { 'AskAboutShared' } else { 'AskAboutOwn' }
  Check "$($t): the layout saved last is on screen ($on A, B, C), the card asks about the other one" ($c -ne [IntPtr]::Zero -and (Cards).Count -eq 1 -and $t1 -match "$on A" -and $t1 -notmatch "$other A" -and @($s -match "^the Store edition.s own folder of before keeps this name outcome=$want").Count -eq 1) "$times; cards: $(CardTitles); fences: $t1; $($s -join ' | ')"
  $says = if ($newer -eq 'store') { $text -match 'On screen: the Store edition' -and $text -match 'installed edition.s layout: fences: 6' -and $text -match 'Keep using the installed edition' } else { $text -match 'On screen: the installed edition' -and $text -match 'Store edition.s earlier layout: fences: 6' -and $text -match 'Keep using the Store edition' }
  Check "$($t): the card says which layout is on screen and which one it offers, with its fences and when it was saved" ($says -and $text -match 'last saved: \d{4}-\d\d-\d\d \d\d:\d\d' -and $text -match 'snapshot') $text
  Check "$($t): the own folder of before is kept under its other name, byte for byte" ((SameLines $ownFiles (TreeList $Kept)) -and -not (Test-Path $Own)) (Places)
  if ($newer -eq 'store') {
    $aside = "$Real\before-shared\config.json"
    $same = (Test-Path $aside) -and (Get-FileHash $aside).Hash -eq $realHash
    $snaps = Snapshots $scli
    $bk = BackupNames $Real
    Check "$($t): before the Store edition's layout came in, the real folder's config.json was copied aside byte for byte, its layout is the snapshot Before import, and its backups are still there" ($same -and $snaps -match 'Before import' -and $snaps -match 'snap of Setup' -and $bk -eq (BackupNames "$PfRun\saved\real") -and @($s -match '^the config\.json that was there kept aside .*copied=Ok').Count -eq 1) "aside copy same=$same; snapshots: $snaps; backups: $bk"
  } else {
    Check "$($t): nothing was copied into the real folder" ([IO.File]::ReadAllText("$Real\config.json") -notmatch 'Store A' -and (BackupNames $Real) -eq (BackupNames "$PfRun\saved\real") -and -not (Test-Path "$Real\before-shared")) "backups: $(BackupNames $Real)"
  }
  $t0 = Get-Date
  & $how $c
  $gone = WaitNoCard $TFound 45
  $secs = [int]((Get-Date) - $t0).TotalSeconds
  Start-Sleep -Seconds 5
  ParkMouse
  Shot "b-$newer-$tag-2-answered"
  $t2 = Titles $scli; $snaps = Snapshots $scli; $rules = Rules $scli
  $ans = "$((LogLines 'welcome notice answered' (StoreLogNow) | Select-Object -Last 1) -replace '^.*welcome notice answered ', '')"
  if ($tag -eq 'keep') {
    # 接着用: the offered layout comes on screen with its rule; the one that was on screen is
    # the snapshot Before import (taken last).
    Check "$($t): the offered layout ($other A, B, C) is on screen with its rule, no tip follows" ($gone -and $t2 -match "$other A" -and $t2 -notmatch "$on A" -and $rules -match "PDF to $other A" -and $rules -notmatch "PDF to $on A" -and $snaps -match 'Before import' -and $snaps -match 'snap of Store' -and $snaps -match 'snap of Setup' -and (Cards).Count -eq 0) "fences: $t2; rules: $rules; snapshots: $snaps; $ans; cards: $(CardTitles)"
    Check "$($t): the backups of the real folder stay, the theme file is there" ((BackupNames $Real) -match (Today) -and (Test-Path "$Real\themes\pf-test.json")) "backups: $(BackupNames $Real)"
    $b = Back $scli 'Before import'
    Check "$($t): the layout that was on screen comes back from the snapshot Before import, with the icon put into a fence by hand" ($b -match "$on A" -and $b -match "Notes B in $on B") $b
  } else {
    # 不用, x, 30 s: what is on screen stays; the other layout is a snapshot.
    $name = if ($newer -eq 'store') { 'Before import' } else { $TStoreSnap }
    Check "$($t): the layout on screen stays with its rule, the other one is the snapshot '$name', no tip follows" ($gone -and $t2 -eq $t1 -and $rules -match "PDF to $on A" -and $rules -notmatch "PDF to $other A" -and $snaps -match $name -and (Cards).Count -eq 0) "card gone after $secs s; fences: $t2; rules: $rules; snapshots: $snaps; $ans"
    $b = Back $scli $name
    Check "$($t): the other layout comes back from that snapshot, with the icon put into a fence by hand" ($b -match "$other A" -and $b -match "Notes B in $other B") $b
  }
  Check "$($t): the kept folder is still byte for byte the own folder of before" (SameLines $ownFiles (TreeList $Kept)) (Places)
  Check "$($t): the Store edition quits" (QuitAny) ''
  $h = StartEd 'store'
  Start-Sleep -Seconds 2
  Check "$($t): the next start asks nothing" ((CardTitles) -notmatch $TFound -and @(Shared | Where-Object { $_ -match 'keeps this name' }).Count -eq 0) "cards: $(CardTitles); $((Shared) -join ' | ')"
  CloseCards
  QuitAny | Out-Null
}
# B1, B2: the real folder's layout saved last; B3, B4: the Store edition's own saved last.
function PartB() {
  trap { PfTrap $_; continue }
  $newer = if ($Part -match 'B3|B4') { 'store' } else { 'setup' }
  Case "B the Store edition and the setup edition both used (released files), the layout of $newer saved last; then the build under test"
  BuildBoth $newer
  $o = Get-Item "$PfRun\saved\own\config.json"; $r = Get-Item "$PfRun\saved\real\config.json"
  Check 'both folders hold a used layout, saved at different times' ($o -and $r -and (($newer -eq 'store') -eq ($o.LastWriteTimeUtc -gt $r.LastWriteTimeUtc))) "own saved $(SavedAt $o.FullName); real saved $(SavedAt $r.FullName)"
  if ($Part -match 'B1|B3') { Answer $newer 'keep' { param($c) CardAction $c } ; Answer $newer 'no' { param($c) CardPlain $c } }
  if ($Part -match 'B2|B4') { Answer $newer 'cross' { param($c) CardCross $c } ; Answer $newer 'left alone' { param($c) ParkMouse } }
}
# The card in every language. L1: the real folder's layout saved last (the language is set
# through the setup edition). L2: the Store edition's own saved last (the language is set
# through the released Store edition, which still uses its own folder).
function PartL() {
  trap { PfTrap $_; continue }
  $newer = if ($Part -match 'L2') { 'store' } else { 'setup' }
  Case "L the card in every language, the layout of $newer saved last"
  BuildBoth $newer
  $sizes = @()
  foreach ($lang in 'zh-CN', 'en', 'zh-TW', 'ja', 'ko', 'de', 'fr', 'es', 'pt-BR', 'ru', 'it') {
    RestoreBoth
    if ($newer -eq 'store') { Put $Old $Pkg; StartEd 'store' | Out-Null } else { StartEd 'setup' | Out-Null }
    CloseCards
    $t = [DateTime]::UtcNow
    Cx (CliOf $(if ($newer -eq 'store') { 'store' } else { 'setup' })) settings set language $lang | Out-Null
    Start-Sleep -Seconds 2
    QuitAny | Out-Null
    Put $PfBin $Pkg
    $h = StartEd 'store'
    $c = [IntPtr]::Zero
    for ($i = 0; $i -lt 60 -and $c -eq [IntPtr]::Zero; $i++) { $c = @(Cards | Select-Object -First 1)[0]; if (-not $c) { $c = [IntPtr]::Zero; Start-Sleep -Milliseconds 250 } }
    Start-Sleep -Milliseconds 900
    $r = if ($c -ne [IntPtr]::Zero) { Rect $c } else { $null }
    if ($r) { Crop "card-$newer-newer-$lang" ([Math]::Max(0, $r.L - 12)) ([Math]::Max(0, $r.T - 12)) ($r.R - $r.L + 24) ($r.B - $r.T + 24) | Out-Null; $sizes += "$lang $($r.R - $r.L)x$($r.B - $r.T)" }
    $want = if ($newer -eq 'store') { 'AskAboutShared' } else { 'AskAboutOwn' }
    Check "the card shows in $lang" ($c -ne [IntPtr]::Zero -and @(Shared | Where-Object { $_ -match "outcome=$want" }).Count -eq 1) "title: $(if ($c -ne [IntPtr]::Zero) { [L]::Text($c) }); size: $(if ($r) { "$($r.R - $r.L)x$($r.B - $r.T)" }); fences: $(Titles (CliOf 'store'))"
    CloseCards
  }
  Log ("card sizes: " + ($sizes -join ', '))
  Check 'eleven cards' ($sizes.Count -eq 11) ($sizes -join ', ')
  QuitAny | Out-Null
}

# ---- Part F: the copy made to fail
function StoreOnly() {
  CleanAll
  Released | Out-Null
  Register $Old | Out-Null
  StartEd 'store' | Out-Null
  CloseCards
  UseLite (CliOf 'store') 'Store' $Own
  QuitAny | Out-Null
  New-Item -ItemType Directory -Force "$PfRun\saved" | Out-Null
  Copy-Item $Own "$PfRun\saved\own" -Recurse
  Put $PfBin $Pkg
}
# What the app itself rewrites in a run.
$Rewritten = '^(config\.json|config\.bak|notices\.json|rating\.json|backups\\)'
function AsToday($tag, $files, $titles, $why) {
  $s = @(Shared)
  $now = @(TreeList $Own)
  $m = @(Missing ($files | Where-Object { $_ -notmatch $Rewritten }) $now)
  $t = Titles (CliOf 'store')
  Check "$($tag): the Store edition goes on as before: the same fences, read from its own folder in the package" ($t -eq $titles -and (Loaded (StoreLogNow)) -match 'storage=store package .*source=config\.json .*first_run=false' -and (CardTitles) -notmatch $TFound) "fences: $t; $(Loaded (StoreLogNow)); cards: $(CardTitles)"
  Check "$($tag): its own folder has its name and every file, no kept folder was left" ((Test-Path $Own) -and -not (Test-Path $Kept) -and $m.Count -eq 0) "$(Places); missing or changed: $($m -join ' ; ')"
  Check "$($tag): the log says why" (@($s -match $why).Count -ge 1) ($s -join ' | ')
}
function Moved($tag, $titles) {
  QuitAny | Out-Null
  $h = StartEd 'store'
  CloseCards
  $s = @(Shared)
  $t = Titles (CliOf 'store')
  Check "$($tag): without the obstacle the next start brings the folder over" ($t -eq $titles -and (Test-Path "$Real\config.json") -and (Test-Path "$Kept\config.json") -and -not (Test-Path $Own) -and @($s -match '^files copied, and whether each is the same as its copy copied=Ok\(\(\d+, true\)\)').Count -eq 1 -and (CardTitles) -notmatch $TFound) "fences: $t; $(Places); cards: $(CardTitles); $($s -join ' | ')"
  QuitAny | Out-Null
}
function PartF() {
  trap { PfTrap $_; continue }
  Case 'F an existing Store user (released files), then the build under test'
  StoreOnly
  $ownFiles = @(TreeList "$PfRun\saved\own")
  RestoreBoth -OwnOnly
  StartEd 'store' | Out-Null
  CloseCards
  $titles = Titles (CliOf 'store')
  QuitAny | Out-Null
  Check 'the layout to keep' ($titles -match 'Store A' -and $ownFiles.Count -gt 3) "fences: $titles; $($ownFiles.Count) files"

  Case 'F1 a file of the own folder is held open by another program'
  RestoreBoth -OwnOnly
  $fs = [IO.File]::Open("$Own\themes\pf-test.json", 'Open', 'Read', 'Read')
  StartEd 'store' | Out-Null
  CloseCards
  AsToday 'F1' $ownFiles $titles '^the Store edition.s own folder cannot get its other name'
  Check 'F1: no real folder was made' (-not (Test-Path $Real)) (Places)
  $fs.Close()
  Moved 'F1' $titles

  Case 'F2 the real folder is there and cannot be written'
  RestoreBoth -OwnOnly
  New-Item -ItemType Directory -Force $Real | Out-Null
  $deny = & icacls.exe $Real /deny ($env:USERNAME + ':(OI)(CI)(WD,AD,WEA,WA)') 2>&1 | Out-String
  StartEd 'store' | Out-Null
  CloseCards
  AsToday 'F2' $ownFiles $titles '^this run goes on as before reason=not written moving=true renamed=true'
  & icacls.exe $Real /remove:d $env:USERNAME /T /C /Q 2>&1 | Out-Null
  Check 'F2: nothing is in the real folder' (@(TreeList $Real).Count -eq 0) "$($deny.Trim() -replace '\s+', ' '); $(Places)"
  Moved 'F2' $titles

  Case 'F3 a file of the real folder is held open, so the copy stops halfway'
  RestoreBoth -OwnOnly
  New-Item -ItemType Directory -Force "$Real\themes" | Out-Null
  Set-Content "$Real\themes\pf-test.json" 'held' -Encoding ASCII
  $fs = [IO.File]::Open("$Real\themes\pf-test.json", 'Open', 'ReadWrite', 'None')
  StartEd 'store' | Out-Null
  CloseCards
  AsToday 'F3' $ownFiles $titles '^this run goes on as before reason=copy failed moving=true renamed=true'
  Check 'F3: the real folder holds no config.json: the next start has nothing to ask about' (-not (Test-Path "$Real\config.json")) "real folder: $((@(Get-ChildItem -LiteralPath $Real -Recurse -File -Force | ForEach-Object { $_.FullName.Substring($Real.Length + 1) }) -join ', '))"
  $fs.Close()
  Moved 'F3' $titles
}

# ---- Part G: the probe sent to the package folder
function PartG() {
  trap { PfTrap $_; continue }
  Case 'G Windows sends the probe file to the package folder (a debug build, PECOFENCE_TEST_PROBE_PRIVATE)'
  StoreOnly
  $ownFiles = @(TreeList "$PfRun\saved\own")
  RestoreBoth -OwnOnly
  StartEd 'store' | Out-Null
  CloseCards
  $titles = Titles (CliOf 'store')
  QuitAny | Out-Null
  RestoreBoth -OwnOnly
  Put "$PfExtra\bin-debug" $Pkg
  [Environment]::SetEnvironmentVariable('PECOFENCE_TEST_PROBE_PRIVATE', '1', 'User')
  StartEd 'store' | Out-Null
  CloseCards
  AsToday 'G1' $ownFiles $titles '^this run goes on as before reason=package folder moving=true renamed=true'
  Check 'G1: the probe file is gone, and nothing is in the real folder' (-not (Test-Path "$Own\shared-folder.probe") -and @(TreeList $Real).Count -eq 0) "$((Shared | Where-Object { $_ -match 'probe' }) -join ' | '); $(Places)"
  [Environment]::SetEnvironmentVariable('PECOFENCE_TEST_PROBE_PRIVATE', $null, 'User')
  Moved 'G2 (the variable taken off)' $titles
  Case 'G3 a new Store installation with the probe sent to the package folder'
  QuitAny | Out-Null
  Remove-Item -Recurse -Force $Own, $Kept, $Real -ErrorAction SilentlyContinue
  [Environment]::SetEnvironmentVariable('PECOFENCE_TEST_PROBE_PRIVATE', '1', 'User')
  $h = StartEd 'store'
  CloseCards
  $s = @(Shared)
  [Environment]::SetEnvironmentVariable('PECOFENCE_TEST_PROBE_PRIVATE', $null, 'User')
  Check 'G3: it starts as a new user and says in the log that the probe landed in the package folder' ($h -ne [IntPtr]::Zero -and (Titles (CliOf 'store')) -eq $TFirst -and @($s -match '^this run goes on as before reason=package folder moving=false').Count -eq 1) "fences: $(Titles (CliOf 'store')); $($s -join ' | '); $(Places)"
  QuitAny | Out-Null
}

if ($Part -match 'M') { PartM }
if ($Part -match 'N') { PartN }
if ($Part -match 'E') { PartE }
if ($Part -match 'B') { PartB }
if ($Part -match 'F') { PartF }
if ($Part -match 'G') { PartG }
if ($Part -match 'L') { PartL }

Case 'cleanup'
QuitAny | Out-Null
[Environment]::SetEnvironmentVariable('PECOFENCE_TEST_PROBE_PRIVATE', $null, 'User')
$files = @(Get-ChildItem "$PfRun\logs\*.log" -ErrorAction SilentlyContinue)
$up = @($files | ForEach-Object { Get-Content $_.FullName -Encoding UTF8 } | Where-Object { $_ -match 'usage report upload' -and $_ -match 'Ok\(2' })
Check 'no usage report reached a service in this job' ($up.Count -eq 0) (($up | Select-Object -First 2) -join ' | ')
$errs = @($files | ForEach-Object { Get-Content $_.FullName -Encoding UTF8 } | Where-Object { $_ -cmatch ' ERROR |panicked' } | Select-Object -Unique)
Check 'no ERROR or panic line in any PecoFence log of this job' ($errs.Count -eq 0) (($errs | Select-Object -First 3) -join ' | ')
$PfAllowLogErrors = $true
RemoveTestFiles
CleanAll
