# GitHub #301: PecoFence started without APPDATA in its environment kept its configuration in
# the temporary folder (%TEMP%\PecoFence), which disk clean-up empties. Without the variable it
# now asks Windows for the roaming application data folder, so the configuration is read from
# and saved to %APPDATA%\PecoFence as with the variable, and nothing goes to the temporary folder.
#   Part A  (release build) a start without APPDATA: the fences of %APPDATA%\PecoFence show, a
#           change is saved there, the log says how the folder was found, nothing in %TEMP%
#   Part L  (release build) a start without APPDATA and LOCALAPPDATA: the log is written, the
#           icon marker and the settings window's browser profile are in %LOCALAPPDATA%\PecoFence
#   Part N  (debug build) Windows names no folder either (PECOFENCE_TEST_NO_CONFIG_FOLDER):
#           default fences, a notice, an ERROR line, nothing saved, nothing in %TEMP%, and the
#           saved configuration is as it was at the next start
# The copies run without --portable, so they use pf's real folders; run.sh empties them before
# each job, and the steps empty them again at the end. A release build started that way puts
# itself into Windows' startup entries when its setting to start with Windows is on, which is
# the default, and an unsigned build must not start with Windows: the configuration these
# copies start from has the setting off (Seed), and every part ends with the check that no
# startup entry is there.
#   run.sh --var Part=AL scripts/wintest/tests/gh301-no-appdata.ps1
#   run.sh --bin target/wintest-bin-debug --var Part=N scripts/wintest/tests/gh301-no-appdata.ps1
if (-not $Part) { $Part = 'AL' }
$Roaming = "$env:APPDATA\PecoFence"
$Local = "$env:LOCALAPPDATA\PecoFence"
$Cfg = "$Roaming\config.json"
$Temp = [IO.Path]::GetTempPath().TrimEnd('\')
$env:PECOFENCE_INSTANCE = $PfInst

# The build under test as an installed copy would run (no --portable), as a test instance, with
# the variables in $Drop taken out of its environment and those in $Set added.
function StartPlain([string[]]$Drop = @(), [hashtable]$Set = @{}) {
  if (PfAlive) { PfQuit }
  $cur = PfLogPath
  if (Test-Path $cur) {
    New-Item -ItemType Directory -Force "$PfRun\logs" | Out-Null
    $n = @(Get-ChildItem "$PfRun\logs\app-*.log" -ErrorAction SilentlyContinue).Count + 1
    Copy-Item $cur "$PfRun\logs\app-$n.log"
    Remove-Item $cur -Force
  }
  if (-not (Test-Path "$PfApp\pecofence.exe")) { New-Item -ItemType Directory -Force $PfApp | Out-Null; Copy-Item "$PfBin\*" $PfApp -Force }
  [IO.File]::WriteAllLines("$PfRun\script.txt", @('sleep 3600000'), (New-Object Text.UTF8Encoding($false)))
  $psi = New-Object Diagnostics.ProcessStartInfo "$PfApp\pecofence.exe"
  $psi.Arguments = '--test-script "' + "$PfRun\script.txt" + '"'
  $psi.WorkingDirectory = $PfApp
  $psi.UseShellExecute = $false
  $psi.EnvironmentVariables['PECOFENCE_INSTANCE'] = $PfInst
  $psi.EnvironmentVariables['RUST_LOG'] = 'pecofence=debug'
  foreach ($d in $Drop) { $psi.EnvironmentVariables.Remove($d) }
  foreach ($k in $Set.Keys) { $psi.EnvironmentVariables[$k] = $Set[$k] }
  [Diagnostics.Process]::Start($psi) | Out-Null
  $h = WaitWin 'PecoFence.Control' 20 -Hidden
  Log "started without --portable; dropped: $($Drop -join ',') set: $($Set.Keys -join ',') control=$h"
  Start-Sleep -Seconds 3
  return $h
}
function Titles() { return @(@(PfJson fence list) | Where-Object { $_ -and $_.title } | ForEach-Object { $_.title }) }
function LoadedLine() { return "$(PfWaitLog 'config loaded' 15)" }
# What PecoFence left in the temporary folder: its own folder there (the old name too), with
# the files in it.
function TempLeft() {
  return @('PecoFence', 'OpenFence' | Where-Object { Test-Path "$Temp\$_" } | ForEach-Object { "$Temp\$_ ($(@(Get-ChildItem "$Temp\$_" -Recurse -File -ErrorAction SilentlyContinue | Select-Object -First 6 | ForEach-Object { $_.Name }) -join ' '))" })
}
function CleanAll() {
  if (PfAlive) { PfQuit }
  Start-Sleep -Milliseconds 500
  foreach ($d in "$Temp\PecoFence", "$Temp\OpenFence", $Roaming) { if (Test-Path $d) { Remove-Item $d -Recurse -Force -ErrorAction SilentlyContinue } }
}
function RunEntry() { return "$((Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -ErrorAction SilentlyContinue).PecoFence)" }
# A configuration with one fence of the user's, saved with APPDATA in the environment. Before
# the first start without --portable, that setting is switched off in a portable copy (which
# registers nothing itself, and whose switch takes an entry of an earlier job away), and that
# configuration is put where the copy without --portable reads it.
function Seed($title) {
  CleanAll
  PfStart
  Pf settings set language en | Out-Null
  Pf settings set autostart false | Out-Null
  Start-Sleep -Seconds 1
  PfQuit
  New-Item -ItemType Directory -Force $Roaming | Out-Null
  Copy-Item "$PfApp\config\config.json" $Cfg -Force
  StartPlain | Out-Null
  Pf settings set language en | Out-Null
  Pf fence create --title $title --rect '420,120,300,200' | Out-Null
  Start-Sleep -Seconds 2
  PfQuit
  return ((Test-Path $Cfg) -and ((Get-Content $Cfg -Raw -Encoding UTF8) -match [regex]::Escape($title)))
}

if ($Part -match 'A') {
  Case 'A setup: a configuration in %APPDATA%\PecoFence'
  $seeded = Seed 'Kept 301'
  Check 'a start with APPDATA saves the fence in %APPDATA%\PecoFence\config.json' $seeded "config=$Cfg exists=$(Test-Path $Cfg)"
  Check 'nothing of PecoFence is in the temporary folder' (@(TempLeft).Count -eq 0) "temp=$Temp left=$(@(TempLeft) -join ', ')"

  Case 'A a start without APPDATA'
  $h = StartPlain -Drop @('APPDATA')
  $line = LoadedLine
  $paths = Pf paths
  $titles = Titles
  Check 'it starts' ($h -ne [IntPtr]::Zero) "control=$h"
  Check 'the fence saved in %APPDATA%\PecoFence shows' ($titles -contains 'Kept 301') "fences: $($titles -join ', ')"
  Check 'the configuration file is the one in %APPDATA%\PecoFence' ($line -match [regex]::Escape("path=$Cfg") -and $paths -match [regex]::Escape(($Cfg -replace '\\', '\\'))) "$line"
  Check 'the log says Windows named the folder' ($line -match 'folder_from="known folder"' -and $line -match 'source="config\.json"') "$line"
  ParkMouse
  Shot 'A-without-appdata'
  Pf fence create --title 'Added 301' --rect '760,120,300,200' | Out-Null
  Start-Sleep -Seconds 2
  PfQuit
  $saved = (Test-Path $Cfg) -and ((Get-Content $Cfg -Raw -Encoding UTF8) -match 'Added 301')
  Check 'a fence made in that run is saved to %APPDATA%\PecoFence\config.json' $saved "config written $((Get-Item $Cfg -ErrorAction SilentlyContinue).LastWriteTime)"
  Check 'nothing of PecoFence is in the temporary folder' (@(TempLeft).Count -eq 0) "left=$(@(TempLeft) -join ', ')"

  Case 'A the next start with APPDATA'
  StartPlain | Out-Null
  $line = LoadedLine
  $titles = Titles
  Check 'both fences show' ($titles -contains 'Kept 301' -and $titles -contains 'Added 301') "fences: $($titles -join ', ')"
  Check 'the log says the variable named the folder' ($line -match 'folder_from="env"') "$line"
  Check 'no startup entry: the test copy does not start with Windows' (-not (RunEntry)) "Run value PecoFence='$(RunEntry)'"
  CleanAll
}

if ($Part -match 'L') {
  Case 'L a start without APPDATA and LOCALAPPDATA'
  $seeded = Seed 'Kept 301'
  $h = StartPlain -Drop @('APPDATA', 'LOCALAPPDATA')
  $line = LoadedLine
  $titles = Titles
  Check 'it starts and writes its log in %LOCALAPPDATA%\PecoFence' ($h -ne [IntPtr]::Zero -and (Test-Path (PfLogPath)) -and [bool]$line) "log=$(PfLogPath) exists=$(Test-Path (PfLogPath))"
  Check 'the fence saved in %APPDATA%\PecoFence shows' ($seeded -and $titles -contains 'Kept 301') "fences: $($titles -join ', ')"
  # Windows' icons are hidden while PecoFence runs: the marker says so for a start after a crash.
  Pf settings set hideRealIcons true | Out-Null
  Start-Sleep -Seconds 3
  $marker = @(Get-ChildItem "$Local\icons-hidden*.marker" -ErrorAction SilentlyContinue)
  Check 'the icon marker is in %LOCALAPPDATA%\PecoFence' ($marker.Count -ge 1) "markers: $($marker.Name -join ', '); in temp: $(@(Get-ChildItem "$Temp\PecoFence" -ErrorAction SilentlyContinue).Name -join ', ')"
  Pf settings open-ui | Out-Null
  $win = WaitWin 'PecoFence.Settings' 25
  Start-Sleep -Seconds 5
  $profile = @(Get-ChildItem "$Local\WebView2Profiles" -Directory -ErrorAction SilentlyContinue)
  Check 'the settings window opens with its browser profile in %LOCALAPPDATA%\PecoFence' ($win -ne [IntPtr]::Zero -and $profile.Count -ge 1) "window=$win profiles: $($profile.Name -join ', ')"
  Shot 'L-settings'
  PfQuit
  Check 'nothing of PecoFence is in the temporary folder' (@(TempLeft).Count -eq 0) "left=$(@(TempLeft) -join ', ')"
  Check 'no startup entry: the test copy does not start with Windows' (-not (RunEntry)) "Run value PecoFence='$(RunEntry)'"
  CleanAll
}

if ($Part -match 'N') {
  Case 'N Windows names no folder either'
  $PfAllowLogErrors = $true
  $seeded = Seed 'Kept 301'
  $before = (Get-FileHash $Cfg -ErrorAction SilentlyContinue).Hash
  Check 'setup: a debug build, and a saved configuration' ($PfDebugBuild -and $seeded) "debug=$PfDebugBuild seeded=$seeded"
  $h = StartPlain -Drop @('APPDATA') -Set @{ PECOFENCE_TEST_NO_CONFIG_FOLDER = '1' }
  $line = LoadedLine
  $notice = ToastOcr 'not saved' 12
  Shot 'N-notice'
  $err = @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -cmatch ' ERROR ' -and $_ -match 'no configuration folder: APPDATA is not in the environment and Windows named no roaming application data folder' })
  $titles = Titles
  Check 'it starts' ($h -ne [IntPtr]::Zero) "control=$h"
  Check 'one ERROR line names both failures, with the error of Windows' ($err.Count -eq 1 -and "$err" -match '0x80070002') "$err"
  Check 'the log says no folder was found' ($line -match 'folder_from="none"' -and $line -match 'source="new: no folder"' -and $line -match 'storage="none"' -and $line -match 'first_run=false') "$line"
  Check 'default fences show, the saved one does not' ($titles.Count -ge 1 -and $titles -notcontains 'Kept 301') "fences: $($titles -join ', ')"
  Check 'the notice says that changes are not saved' ($notice -match 'not saved' -and $notice -match 'AppData') "$notice"
  Pf fence create --title 'Lost 301' --rect '760,120,300,200' | Out-Null
  Start-Sleep -Seconds 2
  $e = Pf config export "$PfRun\gh301-export.json"
  Check 'export says it cannot run' ($e -match 'no configuration folder' -and -not (Test-Path "$PfRun\gh301-export.json")) ($e -replace '\s+', ' ')
  PfQuit
  $after = (Get-FileHash $Cfg -ErrorAction SilentlyContinue).Hash
  $made = @(Get-ChildItem $PfApp, $PfRun -Filter '<no*' -ErrorAction SilentlyContinue)
  Check 'the saved configuration is untouched' ($before -and $after -eq $before) "before=$before after=$after"
  Check 'nothing of PecoFence is in the temporary folder, and no stand-in folder was made' (@(TempLeft).Count -eq 0 -and $made.Count -eq 0) "left=$(@(TempLeft) -join ', ') made=$($made.Name -join ', ')"
  $panic = @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -cmatch 'panicked|CRASH' })
  $errs = @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -cmatch ' ERROR ' })
  Check 'the run has no other ERROR line and no panic' ($panic.Count -eq 0 -and $errs.Count -eq 1) "errors=$($errs.Count) panics=$($panic.Count): $(($errs | Select-Object -Skip 1 -First 2) -join ' | ')"

  Case 'N the next start'
  StartPlain | Out-Null
  $titles = Titles
  Check 'the saved fence is back, the one of the run without a folder is not' ($titles -contains 'Kept 301' -and $titles -notcontains 'Lost 301') "fences: $($titles -join ', ')"
  Check 'no startup entry: the test copy does not start with Windows' (-not (RunEntry)) "Run value PecoFence='$(RunEntry)'"
  CleanAll
}
