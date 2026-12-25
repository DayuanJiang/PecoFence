# The ZIP edition updates itself (crates/core/src/zip_update.rs, crates/app/src/app/updates.rs):
# a click on Update (the card, the tray item, Settings > About) downloads the release's portable
# zip from a local feed (assets/serve-update.ps1 -ZipList), puts its files in place of the
# program's and starts the new exe. The zip is made here from the build under test plus a
# README.md that says "next"; with --var NextDir=next and a second build in C:\pf\extra\next
# (run.sh --extra, a build whose version is one patch above) the zip holds that build and the
# version is checked too.
# Cases: the three ways to click; what stays (the --portable configuration with plugins and
# themes, a file the user added) and what is replaced (the exe, the watchdog, the shell helper,
# the CLI), also with a 属性 window open, whose process runs the old helper file; a folder
# with Chinese characters in its name; a winget copy (the release page, as before); downloads
# that fail (404, a transfer that breaks, fewer bytes than the release lists, the listed bytes
# that are no zip, a zip without pecofence.exe); a program folder that cannot be written; a file
# another program holds; a start after a swap that stopped half-way; a file that cannot be put
# back (its backup stays, no new update, the next start puts it back); a zip with a file named
# Config or named like a folder of the user's; a junction on a file's way; a new version that
# does not get through its first minute (the second start puts the old one back). In every
# failing case the program's files are the same bytes as before, the same process runs, the
# release page opens and, except for a folder that does not update itself, a card says so.
# With --var FatDir=C:\pf\fatvol also a folder on a FAT32 volume (no hard links: the download
# page, as before). The volume is a VHD mounted in that folder, made and removed as
# Administrator around the run (box.sh ssh):
#   diskpart: create vdisk file=C:\pf\fat.vhd maximum=300 type=expandable / attach vdisk /
#   create partition primary / format fs=fat32 quick / assign mount=C:\pf\fatvol;
#   afterwards: select vdisk file=C:\pf\fat.vhd / detach vdisk, then delete the file and folder.
# English UI (the cards are read by OCR). Debug build (test delays, the settings page over CDP).
function NoticeWin() { $n = [G]::FindWindowW('PecoFence.Notice', [NullString]::Value); if ($n -ne [IntPtr]::Zero -and [G]::IsWindowVisible($n)) { return $n }; return [IntPtr]::Zero }
function Lines($re) { return @(PfLogAll | Where-Object { $_ -match $re -and $_ -notmatch 'omitted' } | Sort-Object -Unique) }
function Since($re) { return @(Lines $re | Where-Object { $_.Length -gt 27 -and $_.Substring(0, 27) -ge $script:Since }) }
function WaitLine($re, $sec = 20) { for ($i = 0; $i -lt $sec * 4; $i++) { $l = @(Since $re); if ($l.Count) { return $l[-1] }; Start-Sleep -Milliseconds 250 }; return $null }
# The card's text, read from the card's own picture: on screen a notification of Windows can lie
# over the card (part Q ends PecoFence by force, and the next start sends Windows' notice that
# the desktop icons were not restored: the whole-suite round of 2026-12-08 read that text twice
# in four runs). The screen is read only when the window's picture has no text.
function CardText($name) {
  $n = NoticeWin; if ($n -eq [IntPtr]::Zero) { return '' }
  $t = OcrWindow $n $name
  if ($t) { return $t }
  Log "card: the window's own picture has no text; the screen is read"
  $r = Rect $n; return (OcrText $r.L $r.T ($r.R - $r.L) ($r.B - $r.T) "$name-screen")
}
function ZipHits() { return @(Get-Content "$PfRun\feed.log" -ErrorAction SilentlyContinue | Where-Object { $_ -match 'portable\.zip' }).Count }
function AppPid() { $p = @(Get-Process pecofence -ErrorAction SilentlyContinue); if ($p.Count -eq 1) { return $p[0].Id }; return "$($p.Count) processes" }
# The program's files with their hashes (the configuration and the update's own folders left out).
function Hashes() {
  return ((Get-ChildItem -LiteralPath $PfApp -File | Where-Object { $_.Name -notlike '.update-*' } | Sort-Object Name | ForEach-Object { "$($_.Name)=$("$((Get-FileHash -LiteralPath $_.FullName -Algorithm SHA1 -ErrorAction SilentlyContinue).Hash)0000000000".Substring(0, 10))" }) -join ' ')
}
function UpdateFolders() { return ((Get-ChildItem -LiteralPath $PfApp -Force | Where-Object { $_.Name -like '.update-*' } | ForEach-Object { $_.Name }) -join ' ') }
# A zip of every file under $from (names with /) plus the entries of $more (name = text), which
# may be names a folder could not hold beside the others.
function NewZip([string]$zip, [string]$from, [hashtable]$more = @{}) {
  Remove-Item -LiteralPath $zip -ErrorAction SilentlyContinue
  $z = [IO.Compression.ZipFile]::Open($zip, 'Create')
  if ($from) { foreach ($f in Get-ChildItem -LiteralPath $from -Recurse -File) { [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($z, $f.FullName, $f.FullName.Substring($from.Length + 1).Replace('\', '/')) | Out-Null } }
  foreach ($name in $more.Keys) { $w = New-Object IO.StreamWriter($z.CreateEntry($name).Open()); $w.Write($more[$name]); $w.Dispose() }
  $z.Dispose()
}
# A fresh program folder with the build under test, the feed's zip and its mode, a clean notice
# record, and PecoFence started; the first check comes 4 s after the start.
function Again([string]$Mode = 'ok', [string]$Zip = '', [int]$Confirm = 12000) {
  PfQuit
  Get-Process msedge -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  New-Item -ItemType Directory -Force $PfApp | Out-Null
  Get-ChildItem -LiteralPath $PfApp -Force | Where-Object { $_.Name -ne 'config' } | Remove-Item -Recurse -Force
  Copy-Item "$PfBin\*" $PfApp -Force
  Set-Content -LiteralPath "$PfApp\README.md" 'this version'
  Set-Content -LiteralPath "$PfApp\LICENSE" 'this version'
  Remove-Item -LiteralPath "$PfApp\config\notices.json" -ErrorAction SilentlyContinue
  if (-not $Zip) { $Zip = $script:NextZip }
  Set-Content "$PfRun\feed-zip.txt" "$Mode $Zip"
  $env:PECOFENCE_UPDATE_URL = 'http://127.0.0.1:8721/repos/DayuanJiang/PecoFence/releases/latest'
  # The first check 4 s after the start; the new version is confirmed after $Confirm ms.
  $env:PECOFENCE_TEST_UPDATE_MS = "4000,600000,600000,600000,$Confirm"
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
# The new version has run its (shortened) minute: the old version's files and the lock are gone.
function Confirmed() { $l = WaitLine 'update: this version is confirmed' 25; Start-Sleep -Milliseconds 300; return ($l -and -not (UpdateFolders)) }
# A failed update: the same process, the same files, no update folders, the release page, the card.
function CheckUntouched([string]$what, [string]$reason, [switch]$NoCard) {
  $failed = if ($reason) { WaitLine "(update failed|does not update itself).*$reason" 40 } else { WaitLine 'update failed|does not update itself' 40 }
  $page = WaitLine 'update: release page opened' 10
  Start-Sleep -Milliseconds 1200
  $t = CardText "failed-$($script:PfCase.Substring(0, 1))"
  Shot "failed-$($script:PfCase.Substring(0, 1))"
  Check "$($what): the log says why" ([bool]$failed) "$(Since 'update failed|does not update itself')"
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
New-Item -ItemType Directory -Force "$PfRun\zip\next\docs", "$PfRun\zip\next\config" | Out-Null
Copy-Item "$from\*" "$PfRun\zip\next" -Force
Set-Content "$PfRun\zip\next\README.md" 'next'
Set-Content "$PfRun\zip\next\LICENSE" 'next'
Set-Content "$PfRun\zip\next\docs\new.md" 'a file in a folder'
Set-Content "$PfRun\zip\next\config\config.json" 'a configuration a zip must never bring'
$script:NextZip = "$PfRun\next.zip"; $script:NoExeZip = "$PfRun\noexe.zip"
# The program with a FILE named Config, and with a file named like a folder of the user's.
$script:ConfigFileZip = "$PfRun\configfile.zip"; $script:KindZip = "$PfRun\kind.zip"
Add-Type -AssemblyName System.IO.Compression, System.IO.Compression.FileSystem
NewZip $script:NextZip "$PfRun\zip\next"
NewZip $script:NoExeZip '' @{ 'README.md' = 'next' }
Remove-Item -Recurse -Force "$PfRun\zip\next\config"
NewZip $script:ConfigFileZip "$PfRun\zip\next" @{ 'Config' = 'a file where the configuration folder is' }
NewZip $script:KindZip "$PfRun\zip\next" @{ 'keep' = 'a file where the user has a folder' }
New-Item -ItemType Directory -Force "$PfRun\zip\next\config" | Out-Null
Set-Content "$PfRun\zip\next\config\config.json" 'a configuration a zip must never bring'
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
# Two scripts that keep running (assets/quit-scripts): the old version ends them, one after it
# removed its file, and only then the new version starts them.
$qs = "$PfRun\qs"; New-Item -ItemType Directory -Force $qs | Out-Null
foreach ($n in 'tidy', 'deaf') { Pf fence create --script "C:\pf\kit\assets\quit-scripts\$n.ps1" --title $n --rect "$(if ($n -eq 'tidy') { 40 } else { 360 }),40,300,160" | Out-Null }
for ($i = 0; $i -lt 60 -and @(Get-ChildItem "$qs\*.pid" -ErrorAction SilentlyContinue).Count -lt 2; $i++) { Start-Sleep -Milliseconds 250 }
$oldDeaf = "$(Get-Content "$qs\deaf.pid" -ErrorAction SilentlyContinue)"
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
# The old version stays in .update-old until the new one has run for a minute (12 s here).
$kept = "$(Get-Content -LiteralPath "$PfApp\.update-old\README.md" -ErrorAction SilentlyContinue)"
$keptExe = Test-Path -LiteralPath "$PfApp\.update-old\pecofence.exe"
Shot 'a2-new-version-runs'
CloseToast
Check 'a click on Update: the new version runs a few seconds later' ($new -and $sec -lt 40) "after $sec s: pid $($script:OldPid) -> $(AppPid)"
Check 'a notification says that the new version downloads' ($toast -match 'Downloading the new version') "toast: $toast"
# Every file of the zip but its config\config.json took its place: the same bytes as the zip's,
# and with a second build other bytes than before.
$placed = "$(Since 'update: the new files are in place')"
$files = @(Get-ChildItem "$PfRun\zip\next" -Recurse -File).Count - 1
$same = @('pecofence.exe', 'pecofence-watchdog.exe', 'pecofence-shell.exe', 'pecofence-cli.exe', 'WebView2Loader.dll' | Where-Object { (Get-FileHash "$PfApp\$_").Hash -eq (Get-FileHash "$PfRun\zip\next\$_").Hash })
$changed = (Hashes) -ne $script:Before -and (-not $script:NextBuild -or (Get-FileHash "$PfApp\pecofence.exe").Hash -ne (Get-FileHash "$PfBin\pecofence.exe").Hash)
Check 'the exe, the watchdog, the shell helper, the CLI and the loader are the zip''s files, and its other files are there' ($placed -match "files=$files$" -and $same.Count -eq 5 -and $changed -and (IsNext) -and "$(Get-Content "$PfApp\docs\new.md")" -eq 'a file in a folder') "$placed | the zip's bytes: $($same -join ', ') | README: $(Get-Content "$PfApp\README.md")"
# The old process lets go of the command line's pipe and of its hotkeys before it starts the new version: a new
# version that found the pipe taken ran without the command line (once in a run of this file, 2026-12-07).
$taken = @(Since 'pipe name unavailable|peek hotkey taken|no peek hotkey combination')
$bare = "$(Since 'exit: the pipe, the hooks and the windows of this PecoFence are gone')"
Check '(new) the old process gave up its pipe, hooks and windows before the new version started, which found the pipe and the Peek shortcut free' ($bare -match 'new_version=true' -and $taken.Count -eq 0 -and @(Since 'pecofence::ipc: listening').Count -ge 1) "$(if ($bare -match '(exit: the pipe.*)$') { $Matches[1] } else { 'no line of the old process' }) | lines of a taken pipe or shortcut: $($taken.Count)"
$st = PfJson status
$cfg = Get-Content "$PfApp\config\config.json" -Raw
Check 'the portable configuration, its plugin and theme and the user''s file are as they were' ($st.configPath -like "$PfApp\config\*" -and $cfg -match 'featureTips' -and $cfg -notmatch 'never bring' -and "$(Get-Content "$PfApp\config\plugins\mine\main.js")" -eq 'my plugin' -and "$(Get-Content "$PfApp\config\themes\mine.json")" -eq '{ "my": "theme" }' -and "$(Get-Content "$PfApp\my notes.txt")" -eq 'mine') "config at $($st.configPath), $($cfg.Length) chars"
$dog = @(Get-Process pecofence-watchdog -ErrorAction SilentlyContinue)
Check 'the new version runs with the new watchdog, the old one is gone' ($dog.Count -ge 1 -and @($dog | Where-Object { $oldDog -contains $_.Id }).Count -eq 0 -and @($dog | Where-Object { $_.Path -and $_.Path -ne "$PfApp\pecofence-watchdog.exe" }).Count -eq 0) "old: $($oldDog -join ',') now: $(($dog | ForEach-Object { "$($_.Id) $($_.Path)" }) -join ' | ')"
for ($i = 0; $i -lt 40 -and "$(Get-Content "$qs\deaf.pid")" -eq $oldDeaf; $i++) { Start-Sleep -Milliseconds 250 }
$steps = (Get-Content "$qs\tidy.log" -ErrorAction SilentlyContinue) -join ' '; $newDeaf = "$(Get-Content "$qs\deaf.pid")"
Check '(new) the old version''s scripts ended, the one with a file after it removed it, before the new version started them again' ($steps -match '^start \d+ asked removed start \d+$' -and $newDeaf -ne $oldDeaf -and -not (Get-Process -Id $oldDeaf -ErrorAction SilentlyContinue)) "tidy: $steps | deaf: $oldDeaf -> $newDeaf"
foreach ($n in 'tidy', 'deaf') { Pf fence delete $n | Out-Null }
$stay = WaitLine 'update: the old version.s files stay until this one is confirmed' 10
Check 'the old version''s files stay while the new version has not run for its minute' ($stay -and $kept -eq 'this version' -and $keptExe) "$stay | .update-old\README.md: $kept"
Check 'after that minute they are removed, with the lock file' (Confirmed) "left: $(UpdateFolders) | $(Since 'this version is confirmed')"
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
# A 属性 window is open meanwhile: its process (pecofence-shell.exe --verb properties) and the
# menu helper run the old helper file, which gets another name before the new one takes its place.
$p = ItemPt 'inbox' 'Recycle Bin'; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 400
Chord 0x12 0x0D
$sheet = $null; for ($i = 0; $i -lt 40 -and -not $sheet; $i++) { Start-Sleep -Milliseconds 200; $sheet = @(ProcTops '#32770' 'pecofence-shell' | Where-Object { [W]::Title($_) -match 'Properties' }) | Select-Object -First 1 }
$oldShell = @(Get-Process pecofence-shell -ErrorAction SilentlyContinue | ForEach-Object { $_.Id })
TrayPick "^Update to $script:NextRe" | Out-Null
$new = WaitNew
Check 'Update to ... in the tray menu: the new version runs with the zip''s files' ($new -and (IsNext) -and (Since 'update: update now by=.?tray menu').Count -ge 1) "pid $($script:OldPid) -> $(AppPid) | $(Since 'update: update now')"
Start-Sleep -Seconds 4
$m = RClickItem 'inbox' 'Recycle Bin'; $texts = if ($m -ne [IntPtr]::Zero) { MenuTexts $m } else { '' }; CloseMenus
$shell = @(Get-Process pecofence-shell -ErrorAction SilentlyContinue)
$stale = @($shell | Where-Object { $oldShell -contains $_.Id -or $_.Path -ne "$PfApp\pecofence-shell.exe" }).Count
Check 'with a 属性 window open the update goes through: the old helper processes are gone, and a menu comes from the new helper' ($sheet -and $new -and $shell.Count -ge 1 -and $stale -eq 0 -and $texts -match 'Create shortcut' -and (Get-FileHash "$PfApp\pecofence-shell.exe").Hash -eq (Get-FileHash "$PfRun\zip\next\pecofence-shell.exe").Hash) "sheet before the update: $(if ($sheet) { 'open' } else { 'none' }); helper processes before: $($oldShell -join ','), now: $(($shell | ForEach-Object { "$($_.Id) $($_.Path)" }) -join ' | '); menu: $texts"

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
# "Portable edition" in Chinese and a letter outside the box's code page, in a folder that is
# only called WinGet (winget's own folders are under %LOCALAPPDATA%\Microsoft\WinGet).
$PfApp = "$PfRun\WinGet\" + [char]0x4FBF + [char]0x643A + [char]0x7248 + ' ' + [char]0x0100 + 'pp'
Again
$card = WaitLine 'update card shown' 25
Start-Sleep -Milliseconds 800
CardButton | Out-Null
$new = WaitNew
Check 'the update works in a folder whose name Windows'' tar could not be given, under a folder called WinGet' ($new -and (IsNext) -and (Confirmed)) "pid $($script:OldPid) -> $(AppPid) | left: $(UpdateFolders) | $(Since 'update failed')"
PfQuit
$PfApp = $keep

Case 'E: a winget copy is left to winget'
$PfApp = "$env:LOCALAPPDATA\Microsoft\WinGet\Packages\PecoFence.Test_wintest"
Again
$card = WaitLine 'update card shown' 25
Start-Sleep -Milliseconds 800
$t = CardText 'card-winget'
$hits = ZipHits
CardButton | Out-Null
$page = WaitLine 'update: release page opened' 10
Check 'in winget''s folder the card has Download, which opens the release page, and nothing is downloaded' ($card -match 'installs=false' -and $t -match 'Download' -and $page -and (ZipHits) -eq $hits -and (AppPid) -eq $script:OldPid -and (Hashes) -eq $script:Before) "ocr: $t | $card | zip requests $hits -> $(ZipHits)"
PfQuit
Remove-Item -LiteralPath $PfApp -Recurse -Force -ErrorAction SilentlyContinue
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
$why = WaitLine 'update: this folder does not update itself' 10
CheckUntouched 'a folder that cannot be written' '' -NoCard
Check 'the log says that the folder cannot be written, and nothing was downloaded' ($why -and (ZipHits) -eq $hits) "$why | zip requests $hits -> $(ZipHits)"
icacls $PfApp /remove:d "$me" | Out-Null

Case 'L: a file another program holds'
Again
WaitLine 'update card shown' 25 | Out-Null; Start-Sleep -Milliseconds 800
# Opened without sharing, as a viewer or a scanner may hold it.
$held = [IO.File]::Open("$PfApp\pecofence-cli.exe", 'Open', 'Read', 'None')
CardButton | Out-Null
WaitLine 'update failed' 40 | Out-Null
$held.Close()
CheckUntouched 'a file held by another program' 'pecofence-cli\.exe.*put back, 0 not'
Check 'the file in a new folder that the zip brought is gone again' (-not (Test-Path -LiteralPath "$PfApp\docs")) "docs: $((Get-ChildItem -LiteralPath "$PfApp\docs" -Recurse -ErrorAction SilentlyContinue | ForEach-Object { $_.Name }) -join ' ')"
Check 'the files swapped before it went back (the log says how many)' ("$(Since 'update failed')" -match '[1-9]\d* files put back, 0 not') "$(Since 'update failed')"

Case 'M: a start after a swap that stopped half-way'
Again
PfQuit
# As a power cut leaves it after two files were swapped: the new README.md and loader in place,
# the old ones in .update-old, the new exe still waiting in .update-new.
# The lock file holds the list of the swap.
New-Item -ItemType Directory -Force "$PfApp\.update-old", "$PfApp\.update-new" | Out-Null
[IO.File]::WriteAllText("$PfApp\.update-lock", "=README.md`n=WebView2Loader.dll`n=pecofence.exe`n")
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
$left = "$((Get-ChildItem -LiteralPath $PfApp -Recurse -Force -File | Where-Object { $_.FullName -like '*\.update-*' } | ForEach-Object { $_.FullName.Substring($PfApp.Length + 1) } | Sort-Object) -join ' ')"
Check 'the loader in use waits in .update-new beside the lock file, everything else of the update is removed' ($later -and $left -eq '.update-lock .update-new\WebView2Loader.dll') "left: $left | $later"
$script:Since = [DateTime]::UtcNow.ToString('yyyy-MM-ddTHH:mm:ss.ffffff') + 'Z'
PfStart
$gone = WaitLine 'update: the last update.s folders are removed' 20
Check 'the following start removes it and puts nothing back' ($gone -and -not (UpdateFolders) -and (Since 'stopped half-way').Count -eq 0 -and "$(Get-Content -LiteralPath "$PfApp\README.md")" -eq 'this version') "folders: $(UpdateFolders) | $gone"

Case 'N: a file that cannot be put back keeps its backup'
Again
WaitLine 'update card shown' 25 | Out-Null; Start-Sleep -Milliseconds 800
# The CLI cannot be swapped (held), so the files before it go back; LICENSE, the first of them,
# is held from the moment it was swapped and cannot.
$held = [IO.File]::Open("$PfApp\pecofence-cli.exe", 'Open', 'Read', 'None')
CardButton | Out-Null
for ($i = 0; $i -lt 3000 -and -not ((Test-Path -LiteralPath "$PfApp\.update-old\LICENSE") -and -not (Test-Path -LiteralPath "$PfApp\.update-new\LICENSE")); $i++) { Start-Sleep -Milliseconds 10 }
$held2 = [IO.File]::Open("$PfApp\LICENSE", 'Open', 'Read', 'None')
$failed = WaitLine 'update failed.*files put back, 1 not' 40
$kept = WaitLine 'update: files of the old version could not be put back' 5
$held.Close(); $held2.Close()
Start-Sleep -Milliseconds 1200
$t = CardText 'card-not-back'
$backup = "$(Get-Content -LiteralPath "$PfApp\.update-old\LICENSE" -ErrorAction SilentlyContinue)"
Check 'the log says that one file was not put back and that its backup stays' ($failed -and $kept -match 'not_back=1') "$failed | $kept"
Check 'the backup and the update''s folders are still there, and the card shows' ($backup -eq 'this version' -and "$(Get-Content -LiteralPath "$PfApp\LICENSE")" -eq 'next' -and (UpdateFolders) -match '\.update-lock' -and (UpdateFolders) -match '\.update-new' -and $t -match 'installed automatically') "backup: '$backup' in place: '$(Get-Content -LiteralPath "$PfApp\LICENSE")' left: $(UpdateFolders) | ocr: $t"
CloseNotice | Out-Null
Get-Process msedge -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
$hits = ZipHits
TrayPick "^Update to $script:NextRe" | Out-Null
$no = WaitLine 'update: this folder does not update itself.*not undone yet' 10
Check 'no new update starts while that is open: the release page, and the backup is untouched' ($no -and (ZipHits) -eq $hits -and "$(Get-Content -LiteralPath "$PfApp\.update-old\LICENSE" -ErrorAction SilentlyContinue)" -eq 'this version') "$no | zip requests $hits -> $(ZipHits)"
$script:Since = [DateTime]::UtcNow.ToString('yyyy-MM-ddTHH:mm:ss.ffffff') + 'Z'
PfStart
$back = WaitLine 'update: the last update stopped half-way; the old files are back' 15
$gone = WaitLine 'update: the last update.s folders are removed' 20
Check 'the next start puts the file back, and the program is the old version whole' ($back -match 'back=1 failed=0' -and (Hashes) -eq $script:Before) "$back | $(if ((Hashes) -ne $script:Before) { "before: $($script:Before) | now: $(Hashes)" })"
Check 'and then removes the update''s folders and the lock file' ($gone -and -not (UpdateFolders)) "left: $(UpdateFolders) | $gone"

Case 'O: a zip with a file named Config, and one with a file named like a folder of the user''s'
Again 'ok' $script:ConfigFileZip
WaitLine 'update card shown' 25 | Out-Null; Start-Sleep -Milliseconds 800
CardButton | Out-Null
$new = WaitNew
$st = PfJson status
Check 'a file named Config in the zip is left out: the update goes through and the configuration folder is as it was' ($new -and (IsNext) -and (Test-Path -LiteralPath "$PfApp\config" -PathType Container) -and (Test-Path -LiteralPath "$PfApp\config\config.json") -and $st.configPath -like "$PfApp\config\*" -and -not (Test-Path -LiteralPath "$PfApp\.update-old\config")) "pid $($script:OldPid) -> $(AppPid) | config is a folder: $(Test-Path -LiteralPath "$PfApp\config" -PathType Container) | $(Since 'update failed')"
Again 'ok' $script:KindZip
New-Item -ItemType Directory -Force "$PfApp\keep" | Out-Null
Set-Content -LiteralPath "$PfApp\keep\mine.txt" 'mine'
WaitLine 'update card shown' 25 | Out-Null; Start-Sleep -Milliseconds 800
CardButton | Out-Null
CheckUntouched 'a file of the zip where the user has a folder' 'keep: a folder or a link stands in its place'
Check 'the user''s folder and its file are as they were' ("$(Get-Content -LiteralPath "$PfApp\keep\mine.txt" -ErrorAction SilentlyContinue)" -eq 'mine') "keep: $((Get-ChildItem -LiteralPath "$PfApp\keep" -ErrorAction SilentlyContinue | ForEach-Object { $_.Name }) -join ' ')"

Case 'P: a junction on a file''s way'
Again
New-Item -ItemType Directory -Force "$PfRun\outside" | Out-Null
cmd /c mklink /J "$PfApp\docs" "$PfRun\outside" | Out-Null
WaitLine 'update card shown' 25 | Out-Null; Start-Sleep -Milliseconds 800
CardButton | Out-Null
CheckUntouched 'a junction where the zip has a folder' 'a folder on its way is a file or a link'
Check 'nothing was written through the junction' (-not (Test-Path -LiteralPath "$PfRun\outside\new.md")) "outside: $((Get-ChildItem -LiteralPath "$PfRun\outside" | ForEach-Object { $_.Name }) -join ' ')"
PfQuit
[IO.Directory]::Delete("$PfApp\docs")

Case 'Q: a new version that does not get through its first minute'
Again -Confirm 600000
WaitLine 'update card shown' 25 | Out-Null; Start-Sleep -Milliseconds 800
CardButton | Out-Null
$new = WaitNew
# The new version ends without a word before its minute is over (its watchdog too, which would
# start it again), and is started again.
Get-Process pecofence, pecofence-watchdog -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep -Seconds 1
Get-Process msedge -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
$script:Since = [DateTime]::UtcNow.ToString('yyyy-MM-ddTHH:mm:ss.ffffff') + 'Z'
PfStart
$back = WaitLine 'update: the new version did not get through its first minute twice; the old version is back' 15
$page = WaitLine 'update: release page opened' 15
Start-Sleep -Milliseconds 1500
$t = CardText 'card-stepped-back'
Shot 'q1-stepped-back'
Check 'the second start before the minute puts the old version back' ($new -and $back -match 'failed=0' -and (Hashes) -eq $script:Before -and -not (Test-Path -LiteralPath "$PfApp\docs")) "$back | $(if ((Hashes) -ne $script:Before) { "before: $($script:Before) | now: $(Hashes)" })"
Check 'the download page opens and the card says that the update was not installed' ($page -and $t -match 'installed automatically') "$page | ocr: $t"
CloseNotice | Out-Null
$script:Since = [DateTime]::UtcNow.ToString('yyyy-MM-ddTHH:mm:ss.ffffff') + 'Z'
PfStart
$gone = WaitLine 'update: the last update.s folders are removed' 20
Check 'the start after that is the old version and removes the update''s folders' ($gone -and -not (UpdateFolders) -and (Hashes) -eq $script:Before) "left: $(UpdateFolders) | $gone"

if ($FatDir) {
  Case 'R: a drive without hard links'
  PfQuit
  $PfApp = "$FatDir\app"
  Again
  $fs = "$((Get-Volume -FilePath "$FatDir\" -ErrorAction SilentlyContinue).FileSystem)"
  WaitLine 'update card shown' 25 | Out-Null; Start-Sleep -Milliseconds 800
  $hits = ZipHits
  CardButton | Out-Null
  $why = WaitLine 'update: this folder does not update itself.*no second name' 10
  CheckUntouched "a folder on a $fs volume" 'no second name' -NoCard
  Check 'the log says that files get no second name there, and nothing was downloaded' ($fs -match 'FAT' -and $why -and (ZipHits) -eq $hits) "file system: $fs | $why | zip requests $hits -> $(ZipHits)"
  PfQuit
  Remove-Item -LiteralPath $PfApp -Recurse -Force -ErrorAction SilentlyContinue
  $PfApp = $keep
} else { Log 'case R (a drive without hard links) needs --var FatDir: see the header' }

Case 'cleanup'
PfQuit
Get-Process msedge -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Stop-Process -Id $feed.Id -Force -ErrorAction SilentlyContinue
Remove-Item Env:\PECOFENCE_UPDATE_URL, Env:\PECOFENCE_TEST_UPDATE_MS, Env:\PECOFENCE_WEBVIEW_ARGS -ErrorAction SilentlyContinue
Log ("feed: " + ((Get-Content "$PfRun\feed.log" -ErrorAction SilentlyContinue) -join ' | '))
