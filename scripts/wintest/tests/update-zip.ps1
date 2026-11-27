# The ZIP edition updates itself (crates/core/src/zip_update.rs, crates/app/src/app/updates.rs):
# a click on Update (the card, the tray item, Settings > About) downloads the release's portable
# zip from a local feed (assets/serve-update.ps1 -ZipList), puts its files in place of the
# program's and starts the new exe. The zip is made here from the build under test plus a
# README.md that says "next"; with --var NextDir=next and a second build in C:\pf\extra\next
# (run.sh --extra, a build whose version is one patch above) the zip holds that build and the
# version is checked too.
# Cases: the three ways to click; what stays (the --portable configuration with plugins and
# themes, a file the user added) and what is replaced (the exe, the watchdog, the CLI); a folder
# with Chinese characters in its name; a winget copy (the release page, as before); downloads
# that fail (404, a transfer that breaks, fewer bytes than the release lists, the listed bytes
# that are no zip, a zip without pecofence.exe); a program folder that cannot be written; a file
# another program holds; a start after a swap that stopped half-way. In every failing case the
# program's files are the same bytes as before, the same process runs, the release page opens
# and, except for the folder that cannot be written, a card says so.
# English UI (the cards are read by OCR). Debug build (test delays, the settings page over CDP).
function NoticeWin() { $n = [G]::FindWindowW('PecoFence.Notice', [NullString]::Value); if ($n -ne [IntPtr]::Zero -and [G]::IsWindowVisible($n)) { return $n }; return [IntPtr]::Zero }
function Lines($re) { return @(PfLogAll | Where-Object { $_ -match $re -and $_ -notmatch 'omitted' } | Sort-Object -Unique) }
function Since($re) { return @(Lines $re | Where-Object { $_.Length -gt 27 -and $_.Substring(0, 27) -ge $script:Since }) }
function WaitLine($re, $sec = 20) { for ($i = 0; $i -lt $sec * 4; $i++) { $l = Since $re; if ($l.Count) { return $l[-1] }; Start-Sleep -Milliseconds 250 }; return $null }
function CardText($name) { $n = NoticeWin; if ($n -eq [IntPtr]::Zero) { return '' }; $r = Rect $n; return (OcrText $r.L $r.T ($r.R - $r.L) ($r.B - $r.T) $name) }
function ZipHits() { return @(Get-Content "$PfRun\feed.log" -ErrorAction SilentlyContinue | Where-Object { $_ -match 'portable\.zip' }).Count }
function AppPid() { $p = @(Get-Process pecofence -ErrorAction SilentlyContinue); if ($p.Count -eq 1) { return $p[0].Id }; return "$($p.Count) processes" }
# The program's files with their hashes (the configuration and the update's own folders left out).
function Hashes() {
  return ((Get-ChildItem -LiteralPath $PfApp -File | Sort-Object Name | ForEach-Object { "$($_.Name)=$("$((Get-FileHash -LiteralPath $_.FullName -Algorithm SHA1 -ErrorAction SilentlyContinue).Hash)0000000000".Substring(0, 10))" }) -join ' ')
}
function UpdateFolders() { return ((Get-ChildItem -LiteralPath $PfApp -Directory -Force | Where-Object { $_.Name -like '.update-*' } | ForEach-Object { $_.Name }) -join ' ') }
# A fresh program folder with the build under test, the feed's zip and its mode, a clean notice
# record, and PecoFence started; the first check comes 4 s after the start.
function Again([string]$Mode = 'ok', [string]$Zip = '') {
  PfQuit
  Get-Process msedge -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  New-Item -ItemType Directory -Force $PfApp | Out-Null
  Get-ChildItem -LiteralPath $PfApp -Force | Where-Object { $_.Name -ne 'config' } | Remove-Item -Recurse -Force
  Copy-Item "$PfBin\*" $PfApp -Force
  Set-Content -LiteralPath "$PfApp\README.md" 'this version'
  Remove-Item -LiteralPath "$PfApp\config\notices.json" -ErrorAction SilentlyContinue
  if (-not $Zip) { $Zip = $script:NextZip }
  Set-Content "$PfRun\feed-zip.txt" "$Mode $Zip"
  $env:PECOFENCE_UPDATE_URL = 'http://127.0.0.1:8721/repos/DayuanJiang/PecoFence/releases/latest'
  $env:PECOFENCE_TEST_UPDATE_MS = '4000,600000,600000,600000'
  $env:PECOFENCE_WEBVIEW_ARGS = '--remote-debugging-port=9352'
  $script:Since = [DateTime]::UtcNow.ToString('yyyy-MM-ddTHH:mm:ss.ffffff') + 'Z'
  PfStart
  Pf settings set featureTips false | Out-Null
  [G]::MoveTo(700, 450)
  $script:Before = Hashes
  $script:OldPid = AppPid
}
# The card's button (the right one).
function CardButton() { $n = NoticeWin; if ($n -eq [IntPtr]::Zero) { return $false }; $r = Rect $n; [G]::Click($r.R - 70, $r.B - 34); [G]::MoveTo(700, 450); return $true }
# After a click on Update: the new version runs (another process, its control window there).
function WaitNew($sec = 60) {
  for ($i = 0; $i -lt $sec * 2; $i++) {
    $p = AppPid
    if ($p -is [int] -and $p -ne $script:OldPid -and [G]::FindWindowW('PecoFence.Control', [NullString]::Value) -ne [IntPtr]::Zero) { Start-Sleep -Seconds 2; return $true }
    Start-Sleep -Milliseconds 500
  }
  return $false
}
function IsNext() { return ("$(Get-Content -LiteralPath "$PfApp\README.md" -ErrorAction SilentlyContinue)" -eq 'next') }
# A failed update: the same process, the same files, no update folders, the release page, the card.
function CheckUntouched([string]$what, [string]$reason, [switch]$NoCard) {
  $failed = if ($reason) { WaitLine "update failed.*$reason" 40 } else { WaitLine 'update failed|cannot be written' 40 }
  $page = WaitLine 'update: release page opened' 10
  Start-Sleep -Milliseconds 1200
  $t = CardText "failed-$($script:PfCase.Substring(0, 1))"
  Shot "failed-$($script:PfCase.Substring(0, 1))"
  Check "$($what): the log says why" ([bool]$failed) "$(Since 'update failed|cannot be written')"
  $now = Hashes
  Check "$($what): the old version keeps running with the same files and no update folders" ((AppPid) -eq $script:OldPid -and $now -eq $script:Before -and -not (UpdateFolders)) "pid $($script:OldPid) -> $(AppPid) | folders: $(UpdateFolders) | $(if ($now -ne $script:Before) { "before: $($script:Before) | now: $now" })"
  Check "$($what): the release page opens" ([bool]$page) "$page"
  if ($NoCard) { Check "$($what): no card (as before this edition updated itself)" (-not $t) "ocr: $t" }
  else { Check "$($what): a card says that the update was not installed and where to get it" ($t -match 'installed automatically' -and $t -match 'page that just opened') "ocr: $t" }
  CloseNotice | Out-Null
  $m = TrayMenu; Start-Sleep -Milliseconds 500
  $menu = if ($m -ne [IntPtr]::Zero) { MenuTexts $m } else { '' }
  [G]::Press(0x1B); Start-Sleep -Milliseconds 400; [G]::Press(0x1B); [G]::MoveTo(700, 450)
  Check "$($what): the tray menu still offers the update" ($menu -match "^Update to $script:NextRe") "menu: $menu"
}

Case 'setup'
CloseWindows
$v = [version]((& "$PfBin\pecofence-cli.exe" describe 2>$null | Out-String) | ConvertFrom-Json).cli
$script:Next = "$($v.Major).$($v.Minor).$($v.Build + 1)"
$script:NextRe = [regex]::Escape($script:Next)
# The next version's zip: a second build when the run brought one, else this build again.
$script:NextBuild = [bool]$NextDir -and (Test-Path "$PfExtra\$NextDir\pecofence.exe")
$from = if ($script:NextBuild) { "$PfExtra\$NextDir" } else { $PfBin }
New-Item -ItemType Directory -Force "$PfRun\zip\next\docs", "$PfRun\zip\noexe", "$PfRun\zip\next\config" | Out-Null
Copy-Item "$from\*" "$PfRun\zip\next" -Force
Set-Content "$PfRun\zip\next\README.md" 'next'
Set-Content "$PfRun\zip\next\docs\new.md" 'a file in a folder'
Set-Content "$PfRun\zip\next\config\config.json" 'a configuration a zip must never bring'
Set-Content "$PfRun\zip\noexe\README.md" 'next'
$script:NextZip = "$PfRun\next.zip"; $script:NoExeZip = "$PfRun\noexe.zip"
Add-Type -AssemblyName System.IO.Compression.FileSystem
[IO.Compression.ZipFile]::CreateFromDirectory("$PfRun\zip\next", $script:NextZip)
[IO.Compression.ZipFile]::CreateFromDirectory("$PfRun\zip\noexe", $script:NoExeZip)
Set-Content "$PfRun\feed-zip.txt" "ok $script:NextZip"
$feed = Start-Process powershell.exe -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', 'C:\pf\kit\assets\serve-update.ps1', '-Port', '8721', '-Tag', "v$script:Next", '-ZipList', "$PfRun\feed-zip.txt" -WindowStyle Hidden -PassThru
Start-Sleep -Seconds 2
Log "build $v, the feed offers $script:Next with a zip of $((Get-Item $script:NextZip).Length) bytes (a second build: $script:NextBuild)"
Check 'the feed runs' ($feed -and -not $feed.HasExited) ''

Case 'A: Update on the card'
Again
# What must stay: the portable configuration with a plugin and a theme, and a file of the user's.
New-Item -ItemType Directory -Force "$PfApp\config\plugins\mine", "$PfApp\config\themes" | Out-Null
Set-Content "$PfApp\config\plugins\mine\main.js" 'my plugin'
Set-Content "$PfApp\config\themes\mine.json" '{ "my": "theme" }'
Set-Content "$PfApp\my notes.txt" 'mine'
Pf settings set autoCheckUpdates true | Out-Null
$oldDog = @(Get-Process pecofence-watchdog -ErrorAction SilentlyContinue | ForEach-Object { $_.Id })
$card = WaitLine 'update card shown' 25
Start-Sleep -Milliseconds 800
$t = CardText 'card-a'
Shot 'a1-card'
Check 'the ZIP card offers Update and What''s new, as the installer edition''s' ($card -match 'installs=true' -and $t -match 'Update' -and $t -match "What.s new" -and $t -notmatch 'Download') "ocr: $t | $card"
$cfgBefore = Get-FileHash -LiteralPath "$PfApp\config\config.json"
$t0 = Get-Date
CardButton | Out-Null
$toast = ToastOcr 'Downloading' 4
$new = WaitNew
$sec = [Math]::Round(((Get-Date) - $t0).TotalSeconds, 1)
Shot 'a2-new-version-runs'
CloseToast
Check 'a click on Update: the new version runs a few seconds later' ($new -and $sec -lt 40) "after $sec s: pid $($script:OldPid) -> $(AppPid)"
Check 'a notification says that the new version downloads' ($toast -match 'Downloading the new version') "toast: $toast"
# Every file of the zip but its config\config.json took its place: the same bytes as the zip's,
# and with a second build other bytes than before.
$placed = "$(Since 'update: the new files are in place')"
$files = @(Get-ChildItem "$PfRun\zip\next" -Recurse -File).Count - 1
$same = @('pecofence.exe', 'pecofence-watchdog.exe', 'pecofence-cli.exe', 'WebView2Loader.dll' | Where-Object { (Get-FileHash "$PfApp\$_").Hash -eq (Get-FileHash "$PfRun\zip\next\$_").Hash })
$changed = (Hashes) -ne $script:Before -and (-not $script:NextBuild -or (Get-FileHash "$PfApp\pecofence.exe").Hash -ne (Get-FileHash "$PfBin\pecofence.exe").Hash)
Check 'the exe, the watchdog, the CLI and the loader are the zip''s files, and its other files are there' ($placed -match "files=$files$" -and $same.Count -eq 4 -and $changed -and (IsNext) -and "$(Get-Content "$PfApp\docs\new.md")" -eq 'a file in a folder') "$placed | the zip's bytes: $($same -join ', ') | README: $(Get-Content "$PfApp\README.md")"
$st = PfJson status
$cfg = Get-Content "$PfApp\config\config.json" -Raw
Check 'the portable configuration, its plugin and theme and the user''s file are as they were' ($st.configPath -like "$PfApp\config\*" -and $cfg -match 'featureTips' -and $cfg -notmatch 'never bring' -and "$(Get-Content "$PfApp\config\plugins\mine\main.js")" -eq 'my plugin' -and "$(Get-Content "$PfApp\config\themes\mine.json")" -eq '{ "my": "theme" }' -and "$(Get-Content "$PfApp\my notes.txt")" -eq 'mine') "config at $($st.configPath), $($cfg.Length) chars"
$dog = @(Get-Process pecofence-watchdog -ErrorAction SilentlyContinue)
Check 'the new version runs with the new watchdog, the old one is gone' ($dog.Count -ge 1 -and @($dog | Where-Object { $oldDog -contains $_.Id }).Count -eq 0 -and @($dog | Where-Object { $_.Path -and $_.Path -ne "$PfApp\pecofence-watchdog.exe" }).Count -eq 0) "old: $($oldDog -join ',') now: $(($dog | ForEach-Object { "$($_.Id) $($_.Path)" }) -join ' | ')"
$gone = WaitLine 'update: the last update.s folders are removed' 20
Check 'the old files are removed at the new version''s start' ($gone -and -not (UpdateFolders) -and (Since 'update: removing what the last update left replaced=true').Count -ge 1) "folders: $(UpdateFolders) | $gone"
Check 'no browser opened and nothing failed' ((Since 'release page opened|update failed').Count -eq 0 -and -not (Get-Process msedge -ErrorAction SilentlyContinue)) ((Since 'release page opened|update failed') -join ' | ')
if ($script:NextBuild) {
  $up = WaitLine 'update: up to date' 25
  $started = "$(Since ('process started version=.?' + $script:NextRe) | Select-Object -Last 1)"
  Check 'the running version is the next one, and its own check finds nothing newer' ($started -and $up) "$($started.Substring(0, [Math]::Min(90, $started.Length))) | $up"
}

Case 'B: the tray item'
Again
WaitLine 'update available' 25 | Out-Null
Start-Sleep -Seconds 1
CloseNotice | Out-Null
TrayPick "^Update to $script:NextRe" | Out-Null
$new = WaitNew
Check 'Update to ... in the tray menu: the new version runs with the zip''s files' ($new -and (IsNext) -and (Since 'update: update now by=.?tray menu').Count -ge 1) "pid $($script:OldPid) -> $(AppPid) | $(Since 'update: update now')"

Case 'C: Settings > About'
Again
WaitLine 'update available' 25 | Out-Null
Start-Sleep -Seconds 1
CloseNotice | Out-Null
$open = PfSettings
if ($open) { PageClick 'nav a[data-page=about]'; Start-Sleep -Milliseconds 800 }
$status = "$(Js "document.getElementById('updateStatus').textContent")"
$button = "$(Js "document.getElementById('updateAction').textContent")"
Shot 'c1-about-before'
Check 'the About page offers Download and install and says that PecoFence opens again' ($open -and $button -eq 'Download and install' -and $status -match $script:NextRe -and $status -match 'opens again') "button '$button' status '$status'"
PageClick '#updateAction'
$new = WaitNew
Check 'the button there: the new version runs with the zip''s files' ($new -and (IsNext)) "pid $($script:OldPid) -> $(AppPid)"

Case 'D: a folder with Chinese characters in its name'
PfQuit
$keep = $PfApp
# "Portable edition" in Chinese and a letter outside the box's code page.
$PfApp = "$PfRun\" + [char]0x4FBF + [char]0x643A + [char]0x7248 + ' ' + [char]0x0100 + 'pp'
Again
$card = WaitLine 'update card shown' 25
Start-Sleep -Milliseconds 800
CardButton | Out-Null
$new = WaitNew
Check 'the update works in a folder whose name Windows'' tar could not be given' ($new -and (IsNext) -and -not (UpdateFolders)) "pid $($script:OldPid) -> $(AppPid) | $(Since 'update failed')"
PfQuit
$PfApp = $keep

Case 'E: a winget copy is left to winget'
$PfApp = "$PfRun\WinGet\Packages\PecoFence"
Again
$card = WaitLine 'update card shown' 25
Start-Sleep -Milliseconds 800
$t = CardText 'card-winget'
$hits = ZipHits
CardButton | Out-Null
$page = WaitLine 'update: release page opened' 10
Check 'in a winget folder the card has Download, which opens the release page, and nothing is downloaded' ($card -match 'installs=false' -and $t -match 'Download' -and $page -and (ZipHits) -eq $hits -and (AppPid) -eq $script:OldPid -and (Hashes) -eq $script:Before) "ocr: $t | $card | zip requests $hits -> $(ZipHits)"
PfQuit
$PfApp = $keep

Case 'F: the zip answers 404'
Again 'missing'
WaitLine 'update card shown' 25 | Out-Null; Start-Sleep -Milliseconds 800
CardButton | Out-Null
CheckUntouched 'no zip at its address' '404'

Case 'G: the transfer breaks half-way'
Again 'cut'
WaitLine 'update card shown' 25 | Out-Null; Start-Sleep -Milliseconds 800
CardButton | Out-Null
CheckUntouched 'a transfer that breaks' ''

Case 'H: fewer bytes than the release lists'
Again 'short'
WaitLine 'update card shown' 25 | Out-Null; Start-Sleep -Milliseconds 800
CardButton | Out-Null
CheckUntouched 'a download of another size' 'the release lists'

Case 'I: the listed bytes are no zip'
Again 'garbage'
WaitLine 'update card shown' 25 | Out-Null; Start-Sleep -Milliseconds 800
CardButton | Out-Null
CheckUntouched 'a file that is no zip' 'tar:'

Case 'J: a zip without pecofence.exe'
Again 'ok' $script:NoExeZip
WaitLine 'update card shown' 25 | Out-Null; Start-Sleep -Milliseconds 800
CardButton | Out-Null
CheckUntouched 'a zip without the program' 'holds no pecofence.exe'

Case 'K: the program folder cannot be written'
Again
WaitLine 'update card shown' 25 | Out-Null; Start-Sleep -Milliseconds 800
# No new file or folder in the program folder for this user (as under Program Files).
$me = [Security.Principal.WindowsIdentity]::GetCurrent().Name
icacls $PfApp /deny "$($me):(WD,AD)" | Out-Null
$hits = ZipHits
CardButton | Out-Null
$why = WaitLine 'update: the program folder cannot be written' 10
CheckUntouched 'a folder that cannot be written' '' -NoCard
Check 'the log says that the folder cannot be written, and nothing was downloaded' ($why -and (ZipHits) -eq $hits) "$why | zip requests $hits -> $(ZipHits)"
icacls $PfApp /remove:d "$me" | Out-Null

Case 'L: a file another program holds'
Again
WaitLine 'update card shown' 25 | Out-Null; Start-Sleep -Milliseconds 800
# Opened without sharing, as a viewer or a scanner may hold it.
$held = [IO.File]::Open("$PfApp\README.md", 'Open', 'Read', 'None')
CardButton | Out-Null
WaitLine 'update failed' 40 | Out-Null
$held.Close()
CheckUntouched 'a file held by another program' 'README\.md.*put back, 0 not'
Check 'the files swapped before it went back (the log says how many)' ("$(Since 'update failed')" -match '[1-9]\d* files put back, 0 not') "$(Since 'update failed')"

Case 'M: a start after a swap that stopped half-way'
Again
PfQuit
# As a power cut leaves it after two files were swapped: the new README.md and loader in place,
# the old ones in .update-old, the new exe still waiting in .update-new.
New-Item -ItemType Directory -Force "$PfApp\.update-old", "$PfApp\.update-new" | Out-Null
Move-Item -LiteralPath "$PfApp\README.md" "$PfApp\.update-old\README.md"
Set-Content -LiteralPath "$PfApp\README.md" 'next'
Copy-Item -LiteralPath "$PfApp\WebView2Loader.dll" "$PfApp\.update-old\WebView2Loader.dll"
Copy-Item -LiteralPath "$PfApp\pecofence.exe" "$PfApp\.update-new\pecofence.exe"
$script:Since = [DateTime]::UtcNow.ToString('yyyy-MM-ddTHH:mm:ss.ffffff') + 'Z'
PfStart
$back = WaitLine 'update: the last update stopped half-way; the old files are back' 15
Check 'the start puts the old files back (also the loader it has loaded) and runs' ($back -match 'back=2 failed=0' -and "$(Get-Content -LiteralPath "$PfApp\README.md")" -eq 'this version' -and (AppPid) -is [int] -and (PfJson status).configPath) "$back | README: $(Get-Content -LiteralPath "$PfApp\README.md")"
# The new loader went back to .update-new while this process has it loaded: that folder goes at
# the following start.
$later = WaitLine 'update: the last update.s folders are still in use; next start' 20
$left = "$((Get-ChildItem -LiteralPath $PfApp -Recurse -Force -File | Where-Object { $_.FullName -like '*\.update-*' } | ForEach-Object { $_.FullName.Substring($PfApp.Length + 1) }) -join ' ')"
Check 'the loader in use waits in .update-new, everything else of the update is removed' ($later -and $left -eq '.update-new\WebView2Loader.dll') "left: $left | $later"
$script:Since = [DateTime]::UtcNow.ToString('yyyy-MM-ddTHH:mm:ss.ffffff') + 'Z'
PfStart
$gone = WaitLine 'update: the last update.s folders are removed' 20
Check 'the following start removes it and puts nothing back' ($gone -and -not (UpdateFolders) -and (Since 'stopped half-way').Count -eq 0 -and "$(Get-Content -LiteralPath "$PfApp\README.md")" -eq 'this version') "folders: $(UpdateFolders) | $gone"

Case 'cleanup'
PfQuit
Get-Process msedge -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Stop-Process -Id $feed.Id -Force -ErrorAction SilentlyContinue
Remove-Item Env:\PECOFENCE_UPDATE_URL, Env:\PECOFENCE_TEST_UPDATE_MS, Env:\PECOFENCE_WEBVIEW_ARGS -ErrorAction SilentlyContinue
Log ("feed: " + ((Get-Content "$PfRun\feed.log" -ErrorAction SilentlyContinue) -join ' | '))
