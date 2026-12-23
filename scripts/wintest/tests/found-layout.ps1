# 找到了你之前的布局 (crates/app/src/app/found_layout.rs; feedback #264, GitHub #301): a first start
# in %APPDATA% beside an earlier copy that keeps its layout elsewhere offers that layout once.
# The earlier copies are RELEASED builds, the copy under test stands where Setup installs it:
#   Part P  a released ZIP started with --portable (found by the log of the run before): 不用,
#           not a second time, not with a configuration in %APPDATA%, not for a copy with only
#           the fences of its first start, 接着用 (everything there, seven backups, the old
#           folder byte for byte).
#   Part S  the released files as the Store edition (a loose package with the Store identity,
#           found in its package folder): ×, the 30 seconds, 接着用.
#   Part T  a used layout in %TEMP%\PecoFence, where 0.5.5 and before kept the configuration
#           of a copy started without APPDATA (GitHub #301): the copy under test, started
#           without APPDATA too, reads %APPDATA% and offers that layout: 不用, not with a
#           configuration in %APPDATA%, 接着用. The seeded layout comes from a --portable run
#           of the released ZIP, so its setting to start with Windows is off.
#   Part R  a recording for a before / after clip (rec.ps1, composed with mkanim.py): the same
#           first start with the released files of new-setup.exe and with the build under test.
# English interface, 1600x900 at 100 %. Without --var: P, S and T.
# Manual (not in the suite's own runs), because the box needs an administrator first:
#   - the copy under test turns autostart on at its first start, which unsigned builds must
#     not do: pf may not write HKCU\...\Run (a Deny SetValue rule on the key);
#   - no usage report may leave the box: pf's user variable PECOFENCE_USAGE_URL=http://127.0.0.1:9
#     and "127.0.0.1 usage.pecofence.jiang.jp" in the hosts file;
#   - Part S: developer mode on (HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\AppModelUnlock,
#     AllowDevelopmentWithoutDevLicense=1).
#   run.sh --extra <dir> [--var Part=P] scripts/wintest/tests/found-layout.ps1
# <dir> holds old-portable.zip (a released ZIP, 0.5.4 when this was written), new-setup.exe (a
# released setup: its installation takes the files of the build under test) and
# packaging/msix/AppxManifest.xml.
if (-not $Part) { $Part = 'PST' }
$Prog = "$env:LOCALAPPDATA\Programs\PecoFence"
$ProgExe = "$Prog\pecofence.exe"
$script:CliExe = "$Prog\pecofence-cli.exe"
$RunKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$AppData = "$env:APPDATA\PecoFence"
$LocalData = "$env:LOCALAPPDATA\PecoFence"
$Docs = [Environment]::GetFolderPath('MyDocuments')
$ZipDir = "$env:USERPROFILE\Downloads\pecofence-old-portable"
$FreshDir = "$env:USERPROFILE\Downloads\pecofence-old-untouched"
$PkgDir = "$env:USERPROFILE\pf-store-old"
$Pfn = 'DayuanJiang.PecoFence_0bme5nfnaj27p'
$PkgRoam = "$env:LOCALAPPDATA\Packages\$Pfn\LocalCache\Roaming\PecoFence"
$NewHash = (Get-FileHash "$PfBin\pecofence.exe").Hash
$TFound = 'Found your earlier layout'
$TFirst = 'Desktop, Files and documents, Folders, Programs'
$UsageTestUrl = 'http://127.0.0.1:9'
$Differ = '^settings\.(autostart|menuStyle)='

function RunVal() { $v = (Get-ItemProperty $RunKey -ErrorAction SilentlyContinue).PecoFence; if ($v) { return "$v" }; return '' }
function RunWritable() { try { New-ItemProperty $RunKey -Name 'PfProbe' -Value 'x' -ErrorAction Stop | Out-Null; Remove-ItemProperty $RunKey -Name 'PfProbe' -ErrorAction SilentlyContinue; return $true } catch { return $false } }
# The app keeps its log and the one of the start before: every quit copies what is there.
$script:KeptLogs = 0
function KeepLogs() {
  New-Item -ItemType Directory -Force "$PfRun\logs" | Out-Null
  $script:KeptLogs++
  Get-ChildItem "$LocalData\*.log" -ErrorAction SilentlyContinue | Where-Object { $_.LastWriteTime -ge $PfJobStart } | ForEach-Object { Copy-Item $_.FullName ("$PfRun\logs\{0:d2}-{1}" -f $script:KeptLogs, $_.Name) -Force }
}
# Ends any PecoFence the way a sign-out does (it saves and restores the icons).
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
  if ($left) { Get-Process pecofence, pecofence-watchdog -ErrorAction SilentlyContinue | Stop-Process -Force }
  KeepLogs
  return (-not $left)
}
$TempPf = [IO.Path]::GetTempPath().TrimEnd('\') + '\PecoFence'
function WipeData() { Remove-Item -Recurse -Force $AppData, "$env:APPDATA\OpenFence" -ErrorAction SilentlyContinue }
function CleanAll() {
  QuitAny | Out-Null
  Get-AppxPackage DayuanJiang.PecoFence -ErrorAction SilentlyContinue | Remove-AppxPackage -ErrorAction SilentlyContinue
  if (Test-Path "$Prog\unins000.exe") { SilentUninstall "$Prog\unins000.exe" }
  Remove-Item -Recurse -Force $Prog, $LocalData, $ZipDir, $FreshDir, $PkgDir -ErrorAction SilentlyContinue
  WipeData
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
function LogLines($re, [string]$file = '') { if (-not $file) { $file = UserLog }; return @(Get-Content -LiteralPath $file -Encoding UTF8 -ErrorAction SilentlyContinue | Where-Object { $_ -match $re } | ForEach-Object { $_ -replace '"', '' }) }
function Loaded() { return "$(LogLines 'config loaded' | Select-Object -Last 1)" -replace '^.*config loaded path=\S+ ', '' }
function Found() { return @(LogLines 'found layout' | ForEach-Object { $_ -replace '^.*found layout: ', '' }) }
function Notices() { if (Test-Path "$AppData\notices.json") { return (Get-Content "$AppData\notices.json" -Raw -Encoding UTF8 | ConvertFrom-Json) }; return $null }
function Today() { return [DateTime]::UtcNow.Date.ToString('yyyy-MM-dd') + '.json' }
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
# The card's buttons at 100 % in English: 「接着用」 at the right, 「不用」 left of it (each 120 px
# wide, 8 px apart, 16 px from the card's edge), × in the corner.
function CardAction($h) { $r = Rect $h; [G]::Click($r.R - 76, $r.B - 32); Start-Sleep -Milliseconds 900; ParkMouse 700 450 }
function CardPlain($h) { $r = Rect $h; [G]::Click($r.R - 204, $r.B - 32); Start-Sleep -Milliseconds 900; ParkMouse 700 450 }
function CardCross($h) { $r = Rect $h; [G]::Click($r.R - 24, $r.T + 24); Start-Sleep -Milliseconds 300; ParkMouse 700 450 }
function CardText($h, $name) { $r = Rect $h; Crop $name ([Math]::Max(0, $r.L - 12)) ([Math]::Max(0, $r.T - 12)) ($r.R - $r.L + 24) ($r.B - $r.T + 24) | Out-Null; return ((OcrText $r.L $r.T ($r.R - $r.L) ($r.B - $r.T) "$name-ocr") -replace '\s+', ' ') }
# After a card went: which window is in front and what stands over the taskbar's Start button.
# A card that was clicked is the window in front; hidden as that, Windows gave the front to the
# taskbar, whose Start button then showed the keyboard focus and its tooltip (0.1.5 to 0.5.5).
function FrontLine() { Start-Sleep -Milliseconds 1800; $w = (OcrText 540 790 200 62 'front-ocr') -replace '\s+', ' '; return "in front: $(Fg); words over the Start button: '$w'" }
function FrontOk($line) { return ($line -notmatch 'in front: Shell_TrayWnd' -and $line -notmatch "words over the Start button: '.*Start") }
function FenceTitles() { return ((@(IpfJson fence list) | Where-Object { $_ -and $_.id } | ForEach-Object { $_.title } | Sort-Object) -join ', ') }
function StartZip($dir) {
  Start-Process "$dir\pecofence.exe" -ArgumentList '--portable' -WorkingDirectory $dir
  $h = WaitWin 'PecoFence.Control' 30 -Hidden
  Start-Sleep -Seconds 4
  return $h
}
function StartStore() {
  Start-Process explorer.exe "shell:AppsFolder\$Pfn!PecoFence"
  $h = WaitWin 'PecoFence.Control' 30 -Hidden
  Start-Sleep -Seconds 4
  return $h
}
# The first start of the copy under test, once the configuration it made is on disk.
function FirstStart() {
  # The desktop is the window in front: the released copies' cards, closed by a click above,
  # left the taskbar there.
  [G]::Click(700, 450); Start-Sleep -Milliseconds 300
  $t = [DateTime]::UtcNow.AddSeconds(-2)
  $h = StartUser $ProgExe
  WaitSaved $AppData $t 10 | Out-Null
  return $h
}
# The copy under test started as a program does that hands it no APPDATA: straight from this
# job, with the variable taken out (and this job's %TEMP%, which the seeded folder is in).
function FirstStartBare() {
  [G]::Click(700, 450); Start-Sleep -Milliseconds 300
  $t = [DateTime]::UtcNow.AddSeconds(-2)
  $psi = New-Object Diagnostics.ProcessStartInfo $ProgExe
  $psi.WorkingDirectory = $Prog
  $psi.UseShellExecute = $false
  foreach ($d in 'APPDATA', 'PECOFENCE_INSTANCE', 'RUST_LOG') { $psi.EnvironmentVariables.Remove($d) }
  [Diagnostics.Process]::Start($psi) | Out-Null
  $h = WaitWin 'PecoFence.Control' 30 -Hidden
  Start-Sleep -Seconds 4
  WaitSaved $AppData $t 10 | Out-Null
  return $h
}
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
# 接着用 was pressed: what the copy under test shows and holds now, against the earlier copy.
function TakenOver($old, $dir, $before, $backups, $tag) {
  trap { PfTrap $_; continue }
  $gone = WaitNoCard $TFound 10
  Start-Sleep -Seconds 5
  ParkMouse
  Shot "$tag-taken-over"
  $fl = FrontLine
  Check '接着用: the taskbar is not the window in front afterwards, no tooltip over its Start button' (FrontOk $fl) $fl
  $now = StateLines $script:CliExe "$tag-new"
  # Two settings may differ by design: 随 Windows 启动 stays this copy's own, and 菜单样式
  # 「Windows 11」 saved by 0.5.4 as its default is read as 「紧凑」 once by 0.5.5 and later.
  $m = @(Missing $old.lines $now | Where-Object { $_ -notmatch $Differ })
  Check '接着用: every fence, tab, folder fence, plugin fence, rolled fence, rule, item, snapshot and setting of the earlier copy shows in this one' ($gone -and $m.Count -eq 0) ("card gone=$gone; missing: " + ($m -join ' ; ') + " || new: " + ((Missing $now $old.lines) -join ' ; '))
  $plug = @(PluginFences $script:CliExe)
  $ids = @(Get-ChildItem "$dir\plugins" -Directory -ErrorAction SilentlyContinue | ForEach-Object { $_.Name })
  $here = @($ids | Where-Object { Test-Path "$AppData\plugins\$_\current.txt" })
  $data = @(Missing (TreeList "$dir\plugins-data" | ForEach-Object { ($_ -split ' \| ')[0] }) (TreeList "$AppData\plugins-data" | ForEach-Object { ($_ -split ' \| ')[0] }))
  Check 'the plugins, their data and the theme file came along, and the plugin fences run' ($plug.Count -ge 2 -and $ids.Count -ge 2 -and $here.Count -eq $ids.Count -and $data.Count -eq 0 -and (Test-Path "$AppData\themes\pf-test.json")) "plugin fences: $($plug -join ', '); plugins there: $($ids -join ', '); here: $($here -join ', '); data files missing here: $($data -join ', '); theme file: $(Test-Path "$AppData\themes\pf-test.json")"
  $b = @(TreeList "$AppData\backups")
  Check 'seven daily backups here, byte for byte the earlier copy''s' (SameLines $backups $b) "here: $(BackupNames $AppData); differ: $((Missing $backups $b) -join ' ; ')"
  $after = @(TreeList $dir)
  Check 'the folder it came from is byte for byte as before' (SameLines $before $after) "$($after.Count) files; differ: $((Missing $after $before) -join ' ; ') $((Missing $before $after) -join ' ; ')"
  $snaps = @($now -match '^snapshot ')
  $auto = "$(Ipf settings get autostart)".Trim()
  Check 'no tip follows; the fences of the first start stay as the snapshot Before import; this copy still starts with Windows' ((Cards).Count -eq 0 -and @($snaps -match 'Before import').Count -eq 1 -and $auto -match 'true' -and (Notices).foundLayoutOffered -eq $true) "cards: $(CardTitles); snapshots: $($snaps -join ', '); autostart=$auto; notices.json: $((Notices | ConvertTo-Json -Compress))"
  $f = Found
  Check 'the log tells what was copied and that the layout was taken over' (@($f -match '^copied what=backups files=7').Count -eq 1 -and @($f -match '^copied what=').Count -eq 7 -and @($f -match '^taken over').Count -eq 1 -and @(LogLines ' WARN .*found layout').Count -eq 0) (($f | Select-Object -Last 9) -join ' | ')
  Check 'this copy quits like at a sign-out' (QuitAny) ''
  $h = StartUser $ProgExe
  Start-Sleep -Seconds 4
  $again = StateLines $script:CliExe "$tag-next-start"
  $m = @(Missing $old.lines $again | Where-Object { $_ -notmatch $Differ })
  Check 'the next start reads it from %APPDATA% (source=config.json) with everything still there, and no card about a layout' ($h -ne [IntPtr]::Zero -and (Loaded) -match 'storage=appdata .*source=config\.json .*first_run=false' -and $m.Count -eq 0 -and (CardTitles) -notmatch $TFound -and (Found).Count -eq 0) "$(Loaded); cards: $(CardTitles); missing: $($m -join ' ; ')"
  Check 'and its backups are still those seven' (SameLines $backups (TreeList "$AppData\backups")) (BackupNames $AppData)
  CloseNotice | Out-Null
}

Case 'setup: a released installation with the files of the build under test, nothing of PecoFence in the profile'
CloseWindows
Get-Process | Where-Object { $_.ProcessName -match 'setup|^_iu|^unins' } | Stop-Process -Force -ErrorAction SilentlyContinue
CleanAll
Remove-Item -Recurse -Force $TempPf -ErrorAction SilentlyContinue
RemoveTestFiles
MakeTestFiles
Remove-Item Env:\PECOFENCE_INSTANCE, Env:\PECOFENCE_UPDATE_URL, Env:\PECOFENCE_PLUGINS_URL, Env:\RUST_LOG -ErrorAction SilentlyContinue
$env:PECOFENCE_USAGE_URL = $UsageTestUrl
$user = [Environment]::GetEnvironmentVariable('PECOFENCE_USAGE_URL', 'User')
$ip = "$((Resolve-DnsName usage.pecofence.jiang.jp -ErrorAction SilentlyContinue | Select-Object -First 1).IPAddress)"
$writable = RunWritable
Check 'the box is prepared: pf cannot write the Run key, usage reports cannot reach the service' (-not $writable -and -not (RunVal) -and $user -eq $UsageTestUrl -and $ip -eq '127.0.0.1') "Run key writable=$writable value='$(RunVal)'; user variable=$user; usage.pecofence.jiang.jp resolves to $ip"
if (-not [W]::IconsVisible()) { [W]::ToggleIcons(); Start-Sleep -Seconds 1 }
$w = Wizard "$PfExtra\new-setup.exe" 'setup.log' { }
$h = WaitWin 'PecoFence.Control' 30 -Hidden
Start-Sleep -Seconds 4
$rel = (IpfJson status).appVersion
QuitAny | Out-Null
$ProgFiles = 'pecofence.exe', 'pecofence-cli.exe', 'pecofence-watchdog.exe', 'WebView2Loader.dll'
New-Item -ItemType Directory -Force "$PfRun\released" | Out-Null
foreach ($f in $ProgFiles) { Copy-Item "$Prog\$f" "$PfRun\released\$f" -Force; Copy-Item "$PfBin\$f" "$Prog\$f" -Force }
WipeData
Remove-Item -Recurse -Force $LocalData -ErrorAction SilentlyContinue
Check 'Setup of the release ran to its end; its installation now holds the build under test, and the profile has no PecoFence data' ($w.exited -and $w.code -eq 0 -and (Test-Path "$Prog\unins000.exe") -and (Get-FileHash $ProgExe).Hash -eq $NewHash -and -not (Test-Path $AppData) -and -not (Test-Path $LocalData)) "setup exit=$($w.code) pages: $($w.seen); released version $rel; pecofence.exe $($NewHash.Substring(0, 12))"

function PartP() {
  trap { PfTrap $_; continue }
  Case 'P1 the released ZIP started with --portable and used'
  Expand-Archive "$PfExtra\old-portable.zip" -DestinationPath $ZipDir -Force
  $zcli = "$ZipDir\pecofence-cli.exe"; $pc = "$ZipDir\config"
  $h = StartZip $ZipDir
  CloseNotice | Out-Null
  $st = CxJson $zcli status
  Check 'the released ZIP copy runs with --portable: its configuration is beside its program, %APPDATA%\PecoFence does not exist' ($h -ne [IntPtr]::Zero -and $st.configPath -like "$pc*" -and -not (Test-Path $AppData)) "version=$($st.appVersion) config=$($st.configPath)"
  $old = UseOld $zcli $pc { StartZip $ZipDir } 'p1-old'
  Check 'the portable copy quits (Setup asks for that before it installs)' (QuitAny) ''
  $before = @(TreeList $pc); $backups = @(TreeList "$pc\backups")

  Case 'P2 the first start of the installed copy: the card, then 不用'
  $h = FirstStart
  $c = WaitCard $TFound 15
  $text = if ($c -ne [IntPtr]::Zero) { CardText $c 'p2-card' } else { '' }
  ParkMouse
  Shot 'p2-first-start'
  $f = Found
  Check 'the card comes up at the first start, alone, where the first tip would be' ($c -ne [IntPtr]::Zero -and (Cards).Count -eq 1 -and (Loaded) -match 'storage=appdata .*source=new .*first_run=true') "cards: $(CardTitles); $(Loaded)"
  Check 'it names the portable edition, how many fences and the folder' ($text -match 'portable edition' -and $text -match "Fences: $($old.own)\b" -and $text -match 'Last saved: \d{4}-\d\d-\d\d \d\d:\d\d' -and $text -match 'config') $text
  Check 'the log tells where it looked: no Store folder, the log of the run before names the portable folder, no startup entry' (@($f -match '^looked for an earlier configuration source=store package .* outcome=no config\.json there').Count -eq 1 -and @($f -match "^looked for an earlier configuration source=log of the run before path=.*pecofence-old-portable\\config outcome=usable fences=$($old.own) saved=\d+").Count -eq 1 -and @($f -match '^this place names no folder source=startup entry').Count -eq 1 -and @($f -match "^search done usable=1 store=false fences=$($old.own)").Count -eq 1) ($f -join ' | ')
  CardPlain $c
  $gone = WaitNoCard $TFound 5
  $tip = WaitCard '^Tip 1/' 8
  Check '不用: the card goes, the first tip follows, the fences are those of a first start' ($gone -and $tip -ne [IntPtr]::Zero -and (FenceTitles) -eq $TFirst) "card gone=$gone; cards: $(CardTitles); fences: $(FenceTitles)"
  $fl = FrontLine
  Check '不用: the taskbar is not the window in front afterwards, no tooltip over its Start button' (FrontOk $fl) $fl
  Check 'nothing was copied: %APPDATA%\PecoFence holds its own backup of today, the portable folder is byte for byte as before' ((BackupNames $AppData) -eq (Today) -and -not (Test-Path "$AppData\plugins\notes") -and (SameLines $before (TreeList $pc))) "backups here: $(BackupNames $AppData); differ there: $((Missing (TreeList $pc) $before) -join ' ; ')"
  Check 'notices.json keeps that the card was shown, the log has the answer' ((Notices).foundLayoutOffered -eq $true -and @(LogLines 'welcome notice answered notice=FoundLayout\(Portable\) event=Declined').Count -eq 1) "notices.json: $((Notices | ConvertTo-Json -Compress)); $((LogLines 'welcome notice answered') -join ' | ')"
  CloseNotice | Out-Null

  Case 'P3 not a second time'
  Check 'the installed copy quits like at a sign-out' (QuitAny) ''
  $h = StartUser $ProgExe
  Check 'the next start: no card about a layout, nothing looked for' ($h -ne [IntPtr]::Zero -and (Loaded) -match 'source=config\.json .*first_run=false' -and (CardTitles) -notmatch $TFound -and (Found).Count -eq 0) "$(Loaded); cards: $(CardTitles); $((Found) -join ' | ')"
  QuitAny | Out-Null
  StartZip $ZipDir | Out-Null; CloseNotice | Out-Null; QuitAny | Out-Null
  Remove-Item -Recurse -Force "$AppData\config.json", "$AppData\config.bak", "$AppData\backups" -ErrorAction SilentlyContinue
  $h = FirstStart
  $tip = WaitCard '^Tip 1/' 12
  $f = Found
  Check 'a new configuration once more, after the portable copy ran again: the card is on record, so the tips come' ((Loaded) -match 'source=new .*first_run=true' -and $tip -ne [IntPtr]::Zero -and (CardTitles) -notmatch $TFound -and @($f -match '^not looked for reason=offered before').Count -eq 1 -and $f.Count -eq 1) "$(Loaded); cards: $(CardTitles); $($f -join ' | ')"
  CloseNotice | Out-Null

  Case 'P4 not with a configuration in %APPDATA%'
  QuitAny | Out-Null
  StartZip $ZipDir | Out-Null; CloseNotice | Out-Null; QuitAny | Out-Null
  Remove-Item -Force "$AppData\notices.json" -ErrorAction SilentlyContinue
  $h = StartUser $ProgExe
  Start-Sleep -Seconds 3
  Check 'with its own configuration there (and no record of the card) nothing is looked for and no such card shows' ($h -ne [IntPtr]::Zero -and (Loaded) -match 'source=config\.json .*first_run=false' -and (CardTitles) -notmatch $TFound -and (Found).Count -eq 0 -and (FenceTitles) -eq $TFirst) "$(Loaded); cards: $(CardTitles); fences: $(FenceTitles)"
  CloseNotice | Out-Null

  Case 'P5 a portable copy with only the fences of its first start'
  QuitAny | Out-Null
  WipeData
  Expand-Archive "$PfExtra\old-portable.zip" -DestinationPath $FreshDir -Force
  $t = [DateTime]::UtcNow.AddSeconds(-2)
  StartZip $FreshDir | Out-Null
  WaitSaved "$FreshDir\config" $t 10 | Out-Null
  CloseNotice | Out-Null
  $its = ((@(CxJson "$FreshDir\pecofence-cli.exe" fence list) | Where-Object { $_ -and $_.id } | ForEach-Object { $_.title } | Sort-Object) -join ', ')
  QuitAny | Out-Null
  $h = FirstStart
  $tip = WaitCard '^Tip 1/' 12
  $f = Found
  Check 'its untouched first-start fences are not offered: the tips come, the log says why' ((Test-Path "$FreshDir\config\config.json") -and $tip -ne [IntPtr]::Zero -and (CardTitles) -notmatch $TFound -and @($f -match '^looked for an earlier configuration source=log of the run before path=.*pecofence-old-untouched\\config outcome=no fence the user made or changed').Count -eq 1 -and @($f -match '^search done usable=0').Count -eq 1) "its fences: $its; cards: $(CardTitles); $($f -join ' | ')"
  CloseNotice | Out-Null

  Case 'P6 接着用'
  QuitAny | Out-Null
  WipeData
  StartZip $ZipDir | Out-Null; CloseNotice | Out-Null
  Check 'the used portable copy ran and quit again' (QuitAny) ''
  $before = @(TreeList $pc); $backups = @(TreeList "$pc\backups")
  $h = FirstStart
  $c = WaitCard $TFound 15
  Shot 'p6-card'
  Check 'the card comes up again in a profile without a record of it' ($c -ne [IntPtr]::Zero) "cards: $(CardTitles); $((Found) -join ' | ')"
  CardAction $c
  TakenOver $old $pc $before $backups 'p6'
}

function PartS() {
  trap { PfTrap $_; continue }
  Case 'S1 the released files as the Store edition, used'
  QuitAny | Out-Null
  WipeData
  Remove-Item -Recurse -Force $LocalData -ErrorAction SilentlyContinue
  $dev = (Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\AppModelUnlock' -ErrorAction SilentlyContinue).AllowDevelopmentWithoutDevLicense
  Expand-Archive "$PfExtra\old-portable.zip" -DestinationPath $PkgDir -Force
  New-Item -ItemType Directory -Force "$PkgDir\Assets" | Out-Null
  Add-Type -AssemblyName System.Drawing
  $bmp = New-Object Drawing.Bitmap 150, 150; $g = [Drawing.Graphics]::FromImage($bmp); $g.DrawImage([Drawing.Icon]::ExtractAssociatedIcon("$PfBin\pecofence.exe").ToBitmap(), 0, 0, 150, 150); $g.Dispose()
  foreach ($n in 'StoreLogo', 'Square150x150Logo', 'Square44x44Logo', 'Wide310x150Logo', 'SmallTile', 'LargeTile', 'SplashScreen') { $bmp.Save("$PkgDir\Assets\$n.png", [Drawing.Imaging.ImageFormat]::Png) }
  $bmp.Dispose()
  # The Store's identity (packaging/msix/identity.json), without the startup task and the alias.
  $m = [IO.File]::ReadAllText("$PfExtra\AppxManifest.xml")
  $m = $m -replace '__IDENTITY_NAME__', 'DayuanJiang.PecoFence' -replace '__IDENTITY_PUBLISHER__', 'CN=94E0B5CF-FE67-4C83-862C-83AAB7BFABF1' -replace '__VERSION__', '0.5.4.0' -replace '__PUBLISHER_DISPLAY_NAME__', 'PecoFence test'
  $m = [regex]::Replace($m, '(?s)<Extensions>.*</Extensions>', '')
  [IO.File]::WriteAllText("$PkgDir\AppxManifest.xml", $m)
  $err = $null
  try { Add-AppxPackage -Register "$PkgDir\AppxManifest.xml" -ErrorAction Stop } catch { $err = "$_" }
  $pkg = Get-AppxPackage DayuanJiang.PecoFence
  Check 'developer mode is on and the package has the Store edition''s family name' ($dev -eq 1 -and $pkg -and "$($pkg.PackageFamilyName)" -eq $Pfn -and -not $err) "developer mode=$dev family name=$($pkg.PackageFamilyName) $err"
  $scli = "$PkgDir\pecofence-cli.exe"
  $h = StartStore
  CloseNotice | Out-Null
  $plog = "$env:LOCALAPPDATA\Packages\$Pfn\LocalCache\Local\PecoFence\pecofence.log"
  $ps = "$(LogLines 'process started' $plog | Select-Object -Last 1)" -replace '^.*process started ', ''
  Check 'it runs as the Store edition and keeps its configuration in the package folder; %APPDATA%\PecoFence does not exist' ($h -ne [IntPtr]::Zero -and $ps -match 'install=Microsoft Store packaged=true' -and (Test-Path "$PkgRoam\config.json") -and -not (Test-Path $AppData)) "$ps; config in the package folder: $(Test-Path "$PkgRoam\config.json")"
  $old = UseOld $scli $PkgRoam { StartStore } 's1-old'
  Check 'the Store edition quits' (QuitAny) ''
  $before = @(TreeList $PkgRoam); $backups = @(TreeList "$PkgRoam\backups")

  Case 'S2 the first start of the installed copy: the card names the Microsoft Store edition; ×'
  $h = FirstStart
  $c = WaitCard $TFound 15
  $text = if ($c -ne [IntPtr]::Zero) { CardText $c 's2-card' } else { '' }
  ParkMouse
  Shot 's2-first-start'
  $f = Found
  Check 'the card names the Microsoft Store edition, how many fences and the package folder' ($c -ne [IntPtr]::Zero -and $text -match 'Microsoft Store edition' -and $text -match "Fences: $($old.own)\b" -and $text -match 'LocalCache') $text
  Check 'the log: the Store folder is usable, the log of the run before names no folder' (@($f -match "^looked for an earlier configuration source=store package path=.*$Pfn\\LocalCache\\Roaming\\PecoFence outcome=usable fences=$($old.own)").Count -eq 1 -and @($f -match '^this place names no folder source=log of the run before').Count -eq 1 -and @($f -match "^search done usable=1 store=true fences=$($old.own)").Count -eq 1) ($f -join ' | ')
  CardCross $c
  $gone = WaitNoCard $TFound 5
  $tip = WaitCard '^Tip 1/' 8
  Check '×: the card goes, the first tip follows, nothing was copied, the card is on record' ($gone -and $tip -ne [IntPtr]::Zero -and (BackupNames $AppData) -eq (Today) -and (FenceTitles) -eq $TFirst -and (Notices).foundLayoutOffered -eq $true -and @(LogLines 'welcome notice answered notice=FoundLayout\(Store\) event=Dismissed').Count -eq 1) "cards: $(CardTitles); backups here: $(BackupNames $AppData); fences: $(FenceTitles); $((LogLines 'welcome notice answered') -join ' | ')"
  $fl = FrontLine
  Check '×: the taskbar is not the window in front afterwards, no tooltip over its Start button' (FrontOk $fl) $fl
  CloseNotice | Out-Null

  Case 'S3 the card left alone for its 30 seconds'
  QuitAny | Out-Null
  WipeData
  $h = FirstStart
  $c = WaitCard $TFound 15
  ParkMouse
  $t0 = Get-Date
  $gone = WaitNoCard $TFound 40
  $s = [int]((Get-Date) - $t0).TotalSeconds
  $tip = WaitCard '^Tip 1/' 8
  Check 'it leaves by itself after about 30 seconds: the first tip follows, nothing was copied, the card is on record' ($c -ne [IntPtr]::Zero -and $gone -and $s -ge 20 -and $s -le 36 -and $tip -ne [IntPtr]::Zero -and (BackupNames $AppData) -eq (Today) -and (Notices).foundLayoutOffered -eq $true -and (SameLines $before (TreeList $PkgRoam))) "gone after $s s more; cards: $(CardTitles); backups here: $(BackupNames $AppData); $((LogLines 'welcome notice answered') -join ' | ')"
  $fl = FrontLine
  Check 'left alone: the window in front is as before' (FrontOk $fl) $fl
  CloseNotice | Out-Null

  Case 'S4 接着用'
  QuitAny | Out-Null
  WipeData
  $h = FirstStart
  $c = WaitCard $TFound 15
  Shot 's4-card'
  Check 'the card comes up again in a profile without a record of it' ($c -ne [IntPtr]::Zero) "cards: $(CardTitles); $((Found) -join ' | ')"
  CardAction $c
  TakenOver $old $PkgRoam $before $backups 's4'
  QuitAny | Out-Null
  $h = StartStore
  CloseNotice | Out-Null
  Start-Sleep -Seconds 3
  $again = StateLines $scli 's4-store-again'
  $m = @(Missing $old.lines $again)
  Check 'the Store edition, started again, still shows its own layout' ($h -ne [IntPtr]::Zero -and $m.Count -eq 0) "missing: $($m -join ' ; ')"
  QuitAny | Out-Null
  Get-AppxPackage DayuanJiang.PecoFence -ErrorAction SilentlyContinue | Remove-AppxPackage -ErrorAction SilentlyContinue
  Start-Sleep -Seconds 2
  Check 'the test package is removed again' (@(Get-AppxPackage DayuanJiang.PecoFence -ErrorAction SilentlyContinue).Count -eq 0) "package folder left: $(Test-Path "$env:LOCALAPPDATA\Packages\$Pfn")"
}

function PartR() {
  trap { PfTrap $_; continue }
  . C:\pf\kit\rec.ps1
  Case 'R1 the released ZIP started with --portable and used'
  Expand-Archive "$PfExtra\old-portable.zip" -DestinationPath $ZipDir -Force
  $zcli = "$ZipDir\pecofence-cli.exe"; $pc = "$ZipDir\config"
  StartZip $ZipDir | Out-Null
  CloseNotice | Out-Null
  $old = UseOld $zcli $pc { StartZip $ZipDir } 'r1-old'
  ParkMouse 700 450
  Shot 'r1-portable-copy'
  QuitAny | Out-Null
  foreach ($side in 'before', 'after') {
    Case "R2 $($side): the first start of the installed copy"
    $from = if ($side -eq 'before') { "$PfRun\released" } else { $PfBin }
    foreach ($f in $ProgFiles) { Copy-Item "$from\$f" "$Prog\$f" -Force }
    WipeData
    StartZip $ZipDir | Out-Null; CloseNotice | Out-Null; QuitAny | Out-Null
    # The keyboard focus leaves the taskbar: its Start button shows a tooltip when a card that
    # was clicked goes and the focus comes back to it.
    [G]::Click(700, 450)
    RecStart "found-$side" -X 0 -Y 0 -W 1600 -H 900 -Fps 10
    Start-Sleep -Milliseconds 1500
    RecMark 'first start of the installed copy'
    Start-Process explorer.exe "`"$ProgExe`""
    $h = WaitWin 'PecoFence.Control' 30 -Hidden
    $c = WaitCard '.' 15
    Start-Sleep -Seconds 3
    RecMark 'the card in the corner'
    $title = if ($c -ne [IntPtr]::Zero) { [L]::Text($c) } else { '' }
    $r = Rect $c
    if ($title -eq $TFound) {
      Glide 700 450 ($r.R - 76) ($r.B - 32) 20 30
      Start-Sleep -Milliseconds 900
      [G]::Click($r.R - 76, $r.B - 32)
    } else {
      Start-Sleep -Seconds 2
    }
    RecMark 'the fences afterwards'
    Start-Sleep -Milliseconds 2500
    # A click on the empty desktop: with no other window open, the keyboard focus went to the
    # taskbar when the clicked card left, and its Start button shows a tooltip.
    Glide ($r.R - 76) ($r.B - 32) 1150 300 20 30
    [G]::Click(1150, 300)
    Start-Sleep -Seconds 5
    RecStop
    Check "$($side): recorded; the card was '$title'" ($c -ne [IntPtr]::Zero) "fences: $(FenceTitles)"
    CloseNotice | Out-Null
    QuitAny | Out-Null
  }
}

function PartT() {
  trap { PfTrap $_; continue }
  $tp = [IO.Path]::GetTempPath().TrimEnd('\') + '\PecoFence'
  Case 'T1 a used layout in %TEMP%\PecoFence'
  QuitAny | Out-Null
  WipeData
  Remove-Item -Recurse -Force $LocalData, $tp, $ZipDir -ErrorAction SilentlyContinue
  Expand-Archive "$PfExtra\old-portable.zip" -DestinationPath $ZipDir -Force
  $zcli = "$ZipDir\pecofence-cli.exe"
  StartZip $ZipDir | Out-Null
  CloseNotice | Out-Null
  $old = UseOld $zcli "$ZipDir\config" { StartZip $ZipDir } 't1-old'
  QuitAny | Out-Null
  # The folder as 0.5.5 left it; the ZIP folder goes, so that only this place has a layout.
  Copy-Item "$ZipDir\config" $tp -Recurse
  Remove-Item -Recurse -Force $ZipDir, $LocalData -ErrorAction SilentlyContinue
  $auto = (Get-Content "$tp\config.json" -Raw -Encoding UTF8 | ConvertFrom-Json).settings.autostart
  $before = @(TreeList $tp); $backups = @(TreeList "$tp\backups")
  Check 'the folder in %TEMP% holds the used layout with seven backups; its setting to start with Windows is off; %APPDATA%\PecoFence does not exist' ((Test-Path "$tp\config.json") -and $backups.Count -eq 7 -and $auto -eq $false -and -not (Test-Path $AppData)) "$($tp): $($before.Count) files, backups: $(BackupNames $tp); autostart=$auto"

  Case 'T2 the first start without APPDATA: the card says where the layout is from; 不用'
  $h = FirstStartBare
  $c = WaitCard $TFound 15
  $text = if ($c -ne [IntPtr]::Zero) { CardText $c 't2-card' } else { '' }
  ParkMouse
  Shot 't2-first-start'
  $f = Found
  Check 'started without APPDATA it reads %APPDATA%\PecoFence (the folder Windows names), a new configuration, and the card comes up' ($c -ne [IntPtr]::Zero -and (Cards).Count -eq 1 -and (Loaded) -match 'storage=appdata folder_from=known folder source=new .*first_run=true' -and (Test-Path "$AppData\config.json")) "cards: $(CardTitles); $(Loaded)"
  Check 'it says that an earlier version kept the layout in the temporary folder, and how many fences' ($text -match 'earlier version kept a layout in the temporary folder' -and $text -match "Fences: $($old.own)\b") $text
  Check 'the log: the temporary folder is usable, the other places have nothing' (@($f -match "^looked for an earlier configuration source=temporary folder path=.*\\PecoFence outcome=usable fences=$($old.own) saved=\d+").Count -eq 1 -and @($f -match '^looked for an earlier configuration source=store package .* outcome=no config\.json there').Count -eq 1 -and @($f -match "^search done usable=1 store=false fences=$($old.own)").Count -eq 1) ($f -join ' | ')
  CardPlain $c
  $gone = WaitNoCard $TFound 5
  $tip = WaitCard '^Tip 1/' 8
  Check '不用: the card goes, the first tip follows, the fences are those of a first start' ($gone -and $tip -ne [IntPtr]::Zero -and (FenceTitles) -eq $TFirst) "card gone=$gone; cards: $(CardTitles); fences: $(FenceTitles)"
  $fl = FrontLine
  Check '不用: the taskbar is not the window in front afterwards, no tooltip over its Start button' (FrontOk $fl) $fl
  Check 'nothing was copied, the folder in %TEMP% is byte for byte as before, the card is on record, the log has the answer' ((BackupNames $AppData) -eq (Today) -and -not (Test-Path "$AppData\themes") -and (SameLines $before (TreeList $tp)) -and (Notices).foundLayoutOffered -eq $true -and @(LogLines 'welcome notice answered notice=FoundLayout\(Temp\) event=Declined').Count -eq 1) "backups here: $(BackupNames $AppData); differ there: $((Missing (TreeList $tp) $before) -join ' ; '); $((LogLines 'welcome notice answered') -join ' | ')"
  CloseNotice | Out-Null

  Case 'T3 not with a configuration in %APPDATA%'
  QuitAny | Out-Null
  Remove-Item -Force "$AppData\notices.json" -ErrorAction SilentlyContinue
  $h = FirstStartBare
  Check 'with its own configuration there (and no record of the card) nothing is looked for and no such card shows' ($h -ne [IntPtr]::Zero -and (Loaded) -match 'folder_from=known folder source=config\.json .*first_run=false' -and (CardTitles) -notmatch $TFound -and (Found).Count -eq 0 -and (FenceTitles) -eq $TFirst) "$(Loaded); cards: $(CardTitles); fences: $(FenceTitles)"
  CloseNotice | Out-Null

  Case 'T4 接着用'
  QuitAny | Out-Null
  WipeData
  $h = FirstStartBare
  $c = WaitCard $TFound 15
  Shot 't4-card'
  Check 'the card comes up again in a profile without a record of it' ($c -ne [IntPtr]::Zero) "cards: $(CardTitles); $((Found) -join ' | ')"
  CardAction $c
  TakenOver $old $tp $before $backups 't4'
  QuitAny | Out-Null
  Remove-Item -Recurse -Force $tp -ErrorAction SilentlyContinue
}

if ($Part -match 'R') { PartR }
if ($Part -match 'P') { PartP }
if ($Part -match 'S') { PartS }
if ($Part -match 'T') { PartT }

Case 'cleanup'
QuitAny | Out-Null
$files = @(Get-ChildItem "$LocalData\*.log" -ErrorAction SilentlyContinue) + @(Get-ChildItem "$PfRun\logs\*.log" -ErrorAction SilentlyContinue)
$up = @($files | ForEach-Object { Get-Content $_.FullName -Encoding UTF8 } | Where-Object { $_ -match 'usage report upload' -and $_ -match 'Ok\(2' })
Check 'no usage report reached a service in this job' ($up.Count -eq 0) (($up | Select-Object -First 2) -join ' | ')
$errs = @($files | ForEach-Object { Get-Content $_.FullName -Encoding UTF8 } | Where-Object { $_ -cmatch ' ERROR |panicked' })
Check 'no ERROR or panic line in any PecoFence log of this job (the released copies and the build under test)' ($errs.Count -eq 0) (($errs | Select-Object -First 3) -join ' | ')
$PfAllowLogErrors = $true
RemoveTestFiles
CleanAll
