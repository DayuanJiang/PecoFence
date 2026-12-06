# The card 「找到了你之前的布局」 (crates/app/src/app/found_layout.rs; feedback #264, GitHub #301)
# with stand-ins for the earlier copies, on a DEBUG build: a first start takes its language from
# PECOFENCE_TEST_UI_LANGUAGE there, the only way to see the card in another language than
# Windows' (it shows before any setting can be changed). The copy under test runs from a folder
# of its own without --portable and without an instance name, so it reads %APPDATA%\PecoFence;
# a debug build leaves the startup entry alone. The earlier copies are folders with a
# configuration the build itself saved: one named by a line in the log of the run before (a
# portable copy), one where the Store edition keeps its own.
#   L  the card in each of the eleven languages (crops for a look at the texts)
#   B  the Store folder alone; both there: the one saved last is offered
#   M  PecoFence in the temporary folder (where 0.5.5 and before kept the configuration of a
#      copy started without APPDATA): the card says so, in 简体中文, Deutsch and English
#   T  不用 and 接着用 (at 100 % only: the buttons are clicked by their place)
# The same steps with released builds as the earlier copies: found-layout.ps1 (manual).
$Inst = "$PfRun\installed"
$script:CliExe = "$Inst\pecofence-cli.exe"
$AppData = "$env:APPDATA\PecoFence"
$LocalData = "$env:LOCALAPPDATA\PecoFence"
$Old = "$env:USERPROFILE\Downloads\pecofence-v0.5.4-x64-portable"
$TempPf = [IO.Path]::GetTempPath().TrimEnd('\') + '\PecoFence'
$StoreRoam = "$env:LOCALAPPDATA\Packages\DayuanJiang.PecoFence_0bme5nfnaj27p\LocalCache\Roaming\PecoFence"
$Titles = [ordered]@{
  'zh-CN' = '找到了你之前的布局'; 'en' = 'Found your earlier layout'; 'de' = 'Dein früheres Layout wurde gefunden'
  'ru' = 'Найдено прежнее расположение'; 'ja' = '以前のレイアウトが見つかりました'; 'zh-TW' = '找到了你之前的配置'
  'ko' = '이전 배치를 찾았습니다'; 'fr' = 'Votre ancienne disposition a été retrouvée'; 'es' = 'Encontramos tu distribución anterior'
  'pt-BR' = 'Encontramos seu layout anterior'; 'it' = 'Disposizione precedente trovata'
}
function QuitUser() {
  $r = [IntPtr]::Zero
  $h = [G]::FindWindowW('PecoFence.Control', [NullString]::Value)
  if ($h -ne [IntPtr]::Zero) {
    [G]::SendMessageTimeoutW($h, 0x11, [IntPtr]0, [IntPtr]1, 2, 5000, [ref]$r) | Out-Null
    [G]::SendMessageTimeoutW($h, 0x16, [IntPtr]1, [IntPtr]1, 2, 5000, [ref]$r) | Out-Null
  }
  for ($i = 0; $i -lt 40 -and (Get-Process pecofence -ErrorAction SilentlyContinue); $i++) { Start-Sleep -Milliseconds 250 }
  Get-Process pecofence, pecofence-watchdog -ErrorAction SilentlyContinue | Stop-Process -Force
  New-Item -ItemType Directory -Force "$PfRun\logs" | Out-Null
  $n = @(Get-ChildItem "$PfRun\logs\user-*.log" -ErrorAction SilentlyContinue).Count + 1
  if (Test-Path (UserLog)) { Copy-Item (UserLog) "$PfRun\logs\user-$n.log" }
}
function Cards() { return @([W]::Tops('PecoFence.Notice') | Where-Object { [G]::IsWindowVisible($_) }) }
function CardTitles() { return ((Cards | ForEach-Object { [L]::Text($_) }) -join ' | ') }
function WaitAnyCard($sec = 12) {
  for ($i = 0; $i -lt $sec * 5; $i++) { $c = @(Cards); if ($c.Count) { Start-Sleep -Milliseconds 700; return $c[0] }; Start-Sleep -Milliseconds 200 }
  return [IntPtr]::Zero
}
function WaitNoCard($title, $sec = 6) {
  for ($i = 0; $i -lt $sec * 5; $i++) { if (@(Cards | Where-Object { [L]::Text($_).StartsWith($title) }).Count -eq 0) { return $true }; Start-Sleep -Milliseconds 200 }
  return $false
}
function Found() { return @(Get-Content -LiteralPath (UserLog) -Encoding UTF8 -ErrorAction SilentlyContinue | Where-Object { $_ -match 'found layout' } | ForEach-Object { ($_ -replace '"', '') -replace '^.*found layout: ', '' }) }
function TreeList($dir) {
  if (-not (Test-Path -LiteralPath $dir)) { return @() }
  return @(Get-ChildItem -LiteralPath $dir -Recurse -File -Force | Sort-Object FullName | ForEach-Object { "$($_.FullName.Substring($dir.Length + 1)) | $($_.Length) | $((Get-FileHash -LiteralPath $_.FullName).Hash.Substring(0, 12).ToLower())" })
}
function FenceTitles() { return ((@(IpfJson fence list) | Where-Object { $_ -and $_.id } | ForEach-Object { $_.title } | Sort-Object) -join ', ') }
# A first start of the copy under test in $lang. $Log: the log of the run before names $Old.
function FirstStartIn($lang, [switch]$Log) {
  QuitUser
  Remove-Item -Recurse -Force $AppData -ErrorAction SilentlyContinue
  Remove-Item -Force "$LocalData\pecofence.log", "$LocalData\pecofence.prev.log" -ErrorAction SilentlyContinue
  New-Item -ItemType Directory -Force $LocalData | Out-Null
  if ($Log) {
    $line = '2026-12-04T03:21:11.512345Z  INFO pecofence::app: config loaded path=' + $Old + '\config\config.json storage="portable" source="config.json" schema=1 first_run=false fences=6'
    [IO.File]::WriteAllLines("$LocalData\pecofence.log", [string[]]@('2026-12-04T03:21:11.4Z  INFO pecofence::app: process started version="0.5.4"', $line))
  }
  Remove-Item Env:\PECOFENCE_INSTANCE, Env:\RUST_LOG -ErrorAction SilentlyContinue
  # The desktop is the window in front, whatever an earlier job left there.
  [G]::Click(700, 450); Start-Sleep -Milliseconds 300
  $env:PECOFENCE_TEST_UI_LANGUAGE = $lang
  $env:PECOFENCE_USAGE_URL = 'http://127.0.0.1:9'
  Start-Process "$Inst\pecofence.exe" -WorkingDirectory $Inst
  $h = WaitWin 'PecoFence.Control' 30 -Hidden
  return (WaitAnyCard 15)
}
# After a card went: which window is in front and what stands over the taskbar's Start button
# (1600x900 at 100 %). A card that was clicked is the window in front; hidden as that, Windows
# gave the front to the taskbar, whose Start button then showed the keyboard focus and its
# tooltip (0.1.5 to 0.5.5).
function FrontLine() { Start-Sleep -Milliseconds 1800; $w = (OcrText 540 790 200 62 'front-ocr') -replace '\s+', ' '; return "in front: $(Fg); words over the Start button: '$w'" }
function FrontOk($line) { return ($line -notmatch 'in front: Shell_TrayWnd' -and $line -notmatch "words over the Start button: '.*Start") }
function CardCrop($c, $name) { $r = Rect $c; Crop $name ([Math]::Max(0, $r.L - 12)) ([Math]::Max(0, $r.T - 12)) ($r.R - $r.L + 24) ($r.B - $r.T + 24) | Out-Null }

Case 'setup: a debug build, and two folders with a configuration that has fences of the user''s'
QuitUser
Remove-Item -Recurse -Force $AppData, $Old, $StoreRoam, $Inst, $TempPf -ErrorAction SilentlyContinue
PfStart
Pf fence create --title Work --rect '400,120,360,260' | Out-Null
Pf fence create --title Games --rect '800,120,360,260' | Out-Null
Start-Sleep -Seconds 2
PfQuit
foreach ($d in "$Old\config", $StoreRoam) {
  New-Item -ItemType Directory -Force "$d\backups", "$d\themes" | Out-Null
  Copy-Item "$PfApp\config\config.json" "$d\config.json" -Force
  Copy-Item "$PfApp\config\config.json" "$d\backups\2026-12-03.json" -Force
  Copy-Item "$PfApp\config\config.json" "$d\backups\2026-12-04.json" -Force
  Set-Content "$d\themes\mine.json" '{ "base": "fluent" }' -Encoding ASCII
}
Move-Item $StoreRoam "$PfRun\store-kept"
New-Item -ItemType Directory -Force $Inst | Out-Null
Copy-Item "$PfBin\*" $Inst -Force
Check 'a debug build (the language of a first start can be named), the two folders are made' ($PfDebugBuild -and (Test-Path "$Old\config\config.json") -and (Test-Path "$PfRun\store-kept\config.json")) "debug=$PfDebugBuild"

Case 'L the card in every language'
$script:Scale = 1.0
foreach ($lang in $Titles.Keys) {
  $c = FirstStartIn $lang -Log
  $t = if ($c -ne [IntPtr]::Zero) { [L]::Text($c) } else { '' }
  $r = if ($c -ne [IntPtr]::Zero) { Rect $c } else { $null }
  if ($r) { $script:Scale = ($r.R - $r.L) / 360.0; ParkMouse; CardCrop $c "card-$lang" }
  $h = if ($r) { [int](($r.B - $r.T) / $script:Scale) } else { 0 }
  $f = Found
  Check "$($lang): the card shows with its title in that language, no taller than 260 at 100 %, inside the screen" ($t -eq $Titles[$lang] -and $h -gt 120 -and $h -le 260 -and $r.L -ge 0 -and $r.T -ge 0 -and @($f -match '^search done usable=1 store=false fences=5').Count -eq 1) "title='$t' height=$h at scale $($script:Scale); $($f -join ' | ')"
}
ParkMouse
Shot 'card-on-screen'

Case 'B the Store folder; both: the one saved last'
Move-Item "$PfRun\store-kept" $StoreRoam
$c = FirstStartIn 'zh-CN'
if ($c -ne [IntPtr]::Zero) { ParkMouse; CardCrop $c 'card-store-zh-CN' }
$f = Found
Check 'the Store edition''s folder alone: the card, and the log says where it is from' ($c -ne [IntPtr]::Zero -and [L]::Text($c) -eq $Titles['zh-CN'] -and @($f -match '^looked for an earlier configuration source=store package .* outcome=usable fences=5').Count -eq 1 -and @($f -match '^search done usable=1 store=true').Count -eq 1) "cards: $(CardTitles); $($f -join ' | ')"
$c = FirstStartIn 'en'
if ($c -ne [IntPtr]::Zero) { ParkMouse; CardCrop $c 'card-store-en' }
(Get-Item "$StoreRoam\config.json").LastWriteTimeUtc = [DateTime]::UtcNow.AddDays(-2)
(Get-Item "$Old\config\config.json").LastWriteTimeUtc = [DateTime]::UtcNow.AddDays(-1)
$c = FirstStartIn 'en' -Log
$f = Found
Check 'both there, the portable copy saved last: it is the one offered' ($c -ne [IntPtr]::Zero -and @($f -match '^search done usable=2 store=false').Count -eq 1) ($f -join ' | ')
(Get-Item "$StoreRoam\config.json").LastWriteTimeUtc = [DateTime]::UtcNow.AddHours(-1)
$c = FirstStartIn 'en' -Log
$f = Found
Check 'the Store edition saved last: it is the one offered' ($c -ne [IntPtr]::Zero -and @($f -match '^search done usable=2 store=true').Count -eq 1) ($f -join ' | ')
Remove-Item -Recurse -Force (Split-Path (Split-Path (Split-Path $StoreRoam))) -ErrorAction SilentlyContinue

Case 'M the temporary folder of 0.5.5 and before'
Copy-Item "$Old\config" $TempPf -Recurse
$kept = @(TreeList $TempPf)
$c = FirstStartIn 'zh-CN'
if ($c -ne [IntPtr]::Zero) { ParkMouse; CardCrop $c 'card-temp-zh-CN' }
$f = Found
Check 'PecoFence in the temporary folder alone: the card, and the log says where the layout is from' ($c -ne [IntPtr]::Zero -and [L]::Text($c) -eq $Titles['zh-CN'] -and @($f -match '^looked for an earlier configuration source=temporary folder .* outcome=usable fences=5').Count -eq 1 -and @($f -match '^search done usable=1 store=false').Count -eq 1) "cards: $(CardTitles); $($f -join ' | ')"
$c = FirstStartIn 'de'
$r = if ($c -ne [IntPtr]::Zero) { Rect $c } else { $null }
if ($r) { ParkMouse; CardCrop $c 'card-temp-de' }
$h = if ($r) { [int](($r.B - $r.T) / $script:Scale) } else { 0 }
Check 'the card in Deutsch, its longest text, is no taller than 260 at 100 %' ($h -gt 120 -and $h -le 260 -and [L]::Text($c) -eq $Titles['de']) "height=$h"
$c = FirstStartIn 'en'
$r = if ($c -ne [IntPtr]::Zero) { Rect $c } else { $null }
$text = if ($r) { ParkMouse; CardCrop $c 'card-temp-en'; (OcrText $r.L $r.T ($r.R - $r.L) ($r.B - $r.T) 'card-temp-en-ocr') -replace '\s+', ' ' } else { '' }
Check 'in English it says that an earlier version kept the layout in the temporary folder; the folder is as it was' ($text -match 'earlier version kept a layout in the temporary folder' -and $text -match 'Fences: 5' -and @(Compare-Object $kept @(TreeList $TempPf)).Count -eq 0) $text
QuitUser
Remove-Item -Recurse -Force $TempPf -ErrorAction SilentlyContinue

Case 'T 不用, then 接着用'
if ($script:Scale -ne 1.0) {
  Log "the buttons are clicked by their place at 100 %: not at scale $($script:Scale)"
} else {
  $before = @(TreeList "$Old\config")
  $c = FirstStartIn 'en' -Log
  $r = Rect $c
  [G]::Click($r.R - 204, $r.B - 32); Start-Sleep -Milliseconds 900; ParkMouse 700 450
  $gone = WaitNoCard $Titles['en'] 5
  $tip = WaitAnyCard 8
  $rec = Get-Content "$AppData\notices.json" -Raw -Encoding UTF8 | ConvertFrom-Json
  Check '不用: the card goes, the first tip follows, nothing was copied, the card is on record' ($gone -and (CardTitles) -match '^Tip 1/' -and (FenceTitles) -eq 'Desktop, Files and documents, Folders, Programs' -and -not (Test-Path "$AppData\themes") -and $rec.foundLayoutOffered -eq $true) "gone=$gone cards: $(CardTitles); fences: $(FenceTitles); themes here: $(Test-Path "$AppData\themes")"
  $fl = FrontLine
  Check '不用: the taskbar is not the window in front afterwards, no tooltip over its Start button' (FrontOk $fl) $fl
  $tipc = @(Cards)[0]
  $r = Rect $tipc
  [G]::Click($r.R - 24, $r.T + 24); Start-Sleep -Milliseconds 400; ParkMouse 700 450
  $gone = WaitNoCard 'Tip' 5
  $fl = FrontLine
  Check 'the tip closed with ×: the same' ($gone -and (FrontOk $fl)) "gone=$gone; $fl"
  $c = FirstStartIn 'en' -Log
  $r = Rect $c
  [G]::Click($r.R - 76, $r.B - 32); Start-Sleep -Milliseconds 900; ParkMouse 700 450
  $gone = WaitNoCard $Titles['en'] 8
  Start-Sleep -Seconds 3
  $f = Found
  $names = @(Get-ChildItem "$AppData\backups" -File -ErrorAction SilentlyContinue | ForEach-Object { $_.Name } | Sort-Object)
  Check '接着用: the fences of the earlier copy show, no tip follows, its backups and its theme file are here, its folder is as before' ($gone -and (Cards).Count -eq 0 -and (FenceTitles) -eq 'Desktop, Files and documents, Folders, Games, Programs, Work' -and ($names -join ',') -match '^2026-12-03\.json,2026-12-04\.json' -and (Test-Path "$AppData\themes\mine.json") -and @(Compare-Object $before @(TreeList "$Old\config")).Count -eq 0 -and @($f -match '^taken over store=false').Count -eq 1) "gone=$gone cards: $(CardTitles); fences: $(FenceTitles); backups: $($names -join ','); $(($f | Select-Object -Last 3) -join ' | ')"
  $fl = FrontLine
  Check '接着用: the taskbar is not the window in front afterwards, no tooltip over its Start button' (FrontOk $fl) $fl
  ParkMouse 700 450
  Shot 'after-take-over'
  QuitUser
  Remove-Item Env:\PECOFENCE_TEST_UI_LANGUAGE -ErrorAction SilentlyContinue
  Start-Process "$Inst\pecofence.exe" -WorkingDirectory $Inst
  $h = WaitWin 'PecoFence.Control' 30 -Hidden
  Start-Sleep -Seconds 4
  Check 'the next start shows them from %APPDATA% and no card about a layout' ((FenceTitles) -eq 'Desktop, Files and documents, Folders, Games, Programs, Work' -and (CardTitles) -notmatch 'layout' -and (Found).Count -eq 0) "cards: $(CardTitles); fences: $(FenceTitles)"
}

# 接着用 waits for the configuration's save on a thread of its own, which also copies the files.
# Clicked twice while this first start's save is being written (a debug build keeps every save
# 5 s with PECOFENCE_TEST_SLOW_SAVE_MS, as a busy disk does), and with a save that fails (this
# process holds config.json open).
Case 'W 接着用 twice while the save is being written; 接着用 when the save fails'
if ($script:Scale -ne 1.0) {
  Log "the buttons are clicked by their place at 100 %: not at scale $($script:Scale)"
} else {
  $PfAllowLogErrors = $true
  $env:PECOFENCE_TEST_SLOW_SAVE_MS = '5000'
  $c = FirstStartIn 'en' -Log
  $r = Rect $c
  [G]::Click($r.R - 76, $r.B - 32); Start-Sleep -Milliseconds 150; [G]::Click($r.R - 76, $r.B - 32); Start-Sleep -Milliseconds 900; ParkMouse 700 450
  $mid = FenceTitles
  Start-Sleep -Seconds 14
  $taken = @(Found | Where-Object { $_ -match 'taken over store=' }).Count
  Check 'twice: the layout waits for the save, then shows once, and no card follows' ($mid -eq 'Desktop, Files and documents, Folders, Programs' -and (FenceTitles) -eq 'Desktop, Files and documents, Folders, Games, Programs, Work' -and (Cards).Count -eq 0 -and $taken -eq 1) "a second after the clicks: $mid; then: $(FenceTitles); cards: $(CardTitles); taken over: $taken"
  QuitUser
  Remove-Item Env:\PECOFENCE_TEST_SLOW_SAVE_MS -ErrorAction SilentlyContinue
  $c = FirstStartIn 'en' -Log
  $r = Rect $c
  Start-Sleep -Seconds 2
  ClearPfNotices
  $held = [IO.File]::Open("$AppData\config.json", 'Open', 'ReadWrite', 'None')
  [G]::Click($r.R - 76, $r.B - 32); Start-Sleep -Milliseconds 900; ParkMouse 700 450
  Start-Sleep -Seconds 4
  $notes = @(PfNotices) -join ' | '
  # Windows' own notice of the failed save lies over the place of the card's buttons for some
  # seconds: it goes now, or the click on the card that comes again below would go to it.
  ClearPfNotices
  $shown = FenceTitles
  QuitUser
  $held.Close()
  $ended = @(Get-Content -LiteralPath (UserLog) -Encoding UTF8 | Where-Object { $_ -match 'process exiting code=0' }).Count
  Check 'the save fails: the layout shows, the tray says that changes cannot be saved, and PecoFence quits by itself' ($shown -match 'Games' -and $notes -match "can't be saved" -and $ended -eq 1) "fences: $shown; notices: $notes; ended by itself: $ended"
  # The take-over was not saved: the next start loads the first start's configuration, and the
  # card comes again (it never did: the person had no way back to the layout).
  Start-Process "$Inst\pecofence.exe" -WorkingDirectory $Inst
  $h = WaitWin 'PecoFence.Control' 30 -Hidden
  $c = WaitAnyCard 15
  $again = if ($c -ne [IntPtr]::Zero) { [L]::Text($c) } else { '' }
  $first = FenceTitles
  Check 'not saved: the next start has the first start''s fences and offers the layout again' ($again.StartsWith($Titles['en']) -and $first -eq 'Desktop, Files and documents, Folders, Programs') "card: $again; fences: $first"
  if ($c -ne [IntPtr]::Zero) { $r = Rect $c; [G]::Click($r.R - 76, $r.B - 32); Start-Sleep -Milliseconds 900; ParkMouse 700 450 }
  Start-Sleep -Seconds 4
  Check 'not saved: 接着用 then takes the layout over, and no card follows' ((FenceTitles) -eq 'Desktop, Files and documents, Folders, Games, Programs, Work' -and (Cards).Count -eq 0) "fences: $(FenceTitles); cards: $(CardTitles)"
  QuitUser
  Start-Process "$Inst\pecofence.exe" -WorkingDirectory $Inst
  $h = WaitWin 'PecoFence.Control' 30 -Hidden
  Start-Sleep -Seconds 4
  Check 'not saved: the start after that shows the layout and no card about one' ((FenceTitles) -eq 'Desktop, Files and documents, Folders, Games, Programs, Work' -and (CardTitles) -notmatch 'layout') "cards: $(CardTitles); fences: $(FenceTitles)"
}

# The take-over's own save fails, a later change is saved, and then PecoFence is ended by force
# (a crash or a power cut is that too). The layout is in the file by then: the next start shows
# it and offers nothing. The record of a take-over that is not in the file yet used to go only
# with the take-over's own save or at a quit: after such an end the card came once more, and
# 接着用 put the earlier copy's layout over the newer one that was saved.
Case 'X the take-over''s save fails, a later change is saved, PecoFence is ended by force'
if ($script:Scale -ne 1.0) {
  Log "the buttons are clicked by their place at 100 %: not at scale $($script:Scale)"
} else {
  $PfAllowLogErrors = $true
  $c = FirstStartIn 'en' -Log
  $r = Rect $c
  Start-Sleep -Seconds 2
  ClearPfNotices
  $held = [IO.File]::Open("$AppData\config.json", 'Open', 'ReadWrite', 'None')
  [G]::Click($r.R - 76, $r.B - 32); Start-Sleep -Milliseconds 900; ParkMouse 700 450
  Start-Sleep -Seconds 4
  $failed = @(Get-Content -LiteralPath (UserLog) -Encoding UTF8 | Where-Object { $_ -match 'config save failed' }).Count
  $rec1 = Get-Content "$AppData\notices.json" -Raw -Encoding UTF8 | ConvertFrom-Json
  ClearPfNotices
  $held.Close()
  # The later change: a fence made from the command line, which is saved at once.
  Ipf fence create --title Later --rect '700,300,340,250' | Out-Null
  $saved = $false
  for ($i = 0; $i -lt 40 -and -not $saved; $i++) { Start-Sleep -Milliseconds 250; $saved = "$(Get-Content "$AppData\config.json" -Raw -Encoding UTF8 -ErrorAction SilentlyContinue)" -match '"Later"' }
  Start-Sleep -Seconds 1
  $rec2 = Get-Content "$AppData\notices.json" -Raw -Encoding UTF8 | ConvertFrom-Json
  Check 'the take-over is on record as not saved while its save fails, and the record goes with the later save' ($failed -ge 1 -and [bool]$rec1.foundLayoutUnsaved -and $saved -and -not $rec2.foundLayoutUnsaved) "failed saves: $failed; on record after the failed save: $([bool]$rec1.foundLayoutUnsaved); the later change is in config.json: $saved; on record after it: $([bool]$rec2.foundLayoutUnsaved)"
  Get-Process pecofence-watchdog -ErrorAction SilentlyContinue | Stop-Process -Force
  Get-Process pecofence, pecofence-shell -ErrorAction SilentlyContinue | Stop-Process -Force
  for ($i = 0; $i -lt 20 -and (Get-Process pecofence -ErrorAction SilentlyContinue); $i++) { Start-Sleep -Milliseconds 250 }
  $clean = @(Get-Content -LiteralPath (UserLog) -Encoding UTF8 | Where-Object { $_ -match 'process exiting' }).Count
  QuitUser
  Start-Process "$Inst\pecofence.exe" -WorkingDirectory $Inst
  $h = WaitWin 'PecoFence.Control' 30 -Hidden
  Start-Sleep -Seconds 5
  Check 'ended by force after that: the next start shows the saved layout and no card about one' ($clean -eq 0 -and (FenceTitles) -eq 'Desktop, Files and documents, Folders, Games, Later, Programs, Work' -and (CardTitles) -notmatch 'layout') "ended by itself: $clean; cards: $(CardTitles); fences: $(FenceTitles)"
}

Case 'cleanup'
QuitUser
Remove-Item Env:\PECOFENCE_TEST_UI_LANGUAGE, Env:\PECOFENCE_USAGE_URL -ErrorAction SilentlyContinue
Remove-Item -Recurse -Force $AppData, $Old, $Inst, $TempPf -ErrorAction SilentlyContinue
Remove-Item -Recurse -Force "$env:LOCALAPPDATA\Packages\DayuanJiang.PecoFence_0bme5nfnaj27p" -ErrorAction SilentlyContinue
Check 'nothing of the stand-ins is left' (-not (Test-Path $AppData) -and -not (Test-Path $Old) -and -not (Test-Path "$env:LOCALAPPDATA\Packages\DayuanJiang.PecoFence_0bme5nfnaj27p")) ''
