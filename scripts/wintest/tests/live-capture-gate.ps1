# Windows.Graphics.Capture is asked only where it is known to answer (feedback #265).
# 0.5.2 asked Windows "would a real-time stream of the live wallpaper work here" once per player
# window under Liquid Glass, also with the switch off; on Windows 10 20H2 that question threw
# inside GraphicsCapture.dll and ended PecoFence 0.8 s after it found the player, at every start.
# A build before Windows 11 26H2 (26300) is no longer asked at all, and with the switch off the
# question is asked only for the settings page's line. The steps read what the process loaded:
# GraphicsCapture.dll comes into PecoFence with the first question.
#   run.sh scripts/wintest/tests/live-capture-gate.ps1        about 2 minutes, release build
# The player is assets/live-wallpaper-standin.cs, as in owner6-livewall.ps1.
trap { PfTrap $_; continue }
$Build = [Environment]::OSVersion.Version.Build
$Asked = $Build -ge 26300

Get-Process standin -ErrorAction SilentlyContinue | Stop-Process -Force
$cp = New-Object CodeDom.Compiler.CompilerParameters
$cp.GenerateExecutable = $true; $cp.OutputAssembly = "$PfRun\standin.exe"
$cp.CompilerOptions = '/target:winexe /win32manifest:C:\pf\kit\assets\live-wallpaper-standin.manifest'
$cp.ReferencedAssemblies.Add('System.dll') | Out-Null
Add-Type -TypeDefinition (Get-Content 'C:\pf\kit\assets\live-wallpaper-standin.cs' -Raw) -CompilerParameters $cp
Check 'the stand-in player compiled' (Test-Path "$PfRun\standin.exe") "Windows build $Build"

$script:Player = $null
function PlayerLog() { return @(Get-Content "$PfRun\standin.log" -ErrorAction SilentlyContinue) }
function PlayerStart([string[]]$Opts = @()) {
  Remove-Item "$PfRun\standin.log" -ErrorAction SilentlyContinue
  $script:Player = Start-Process "$PfRun\standin.exe" -ArgumentList (@('--log', "$PfRun\standin.log") + $Opts) -PassThru
  for ($i = 0; $i -lt 50 -and -not (PlayerLog | Where-Object { $_ -match ' ready ' }); $i++) { Start-Sleep -Milliseconds 200 }
  PlayerLog | ForEach-Object { Log "player: $_" }
}
function PlayerSignal($name) { $e = New-Object Threading.EventWaitHandle($false, 'AutoReset', "Local\$name"); $e.Set() | Out-Null; $e.Dispose() }
function PlayerStop() {
  if (-not $script:Player -or $script:Player.HasExited) { return }
  PlayerSignal 'PfLiveQuit'
  for ($i = 0; $i -lt 25 -and -not $script:Player.HasExited; $i++) { Start-Sleep -Milliseconds 200 }
  if (-not $script:Player.HasExited) { Stop-Process -Id $script:Player.Id -Force }
}
function LiveState() { return "$(@((PfJson status).liveWallpapers)[0].state)" }
function WaitState($want, $sec = 30) {
  for ($i = 0; $i -lt $sec * 2; $i++) { $s = LiveState; if ($s -match $want) { return $s }; Start-Sleep -Milliseconds 500 }
  return (LiveState)
}
# The modules of Windows.Graphics.Capture in the PecoFence process ('' when none is loaded).
function CaptureModules() {
  $p = Get-Process pecofence -ErrorAction SilentlyContinue | Select-Object -First 1
  if (-not $p) { return 'PecoFence is not running' }
  return (@($p.Modules | Where-Object { $_.ModuleName -match '^(GraphicsCapture|Windows\.Graphics\.Capture)' } | ForEach-Object { $_.ModuleName }) -join ', ')
}
# The running instance's log lines that match, without time, level and module.
function GateLines($regex) { return @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match $regex } | ForEach-Object { $_ -replace '^\S+\s+\S+\s+\S+\s+', '' }) }

Case 'setup'
CloseWindows
$names = @('gate report.txt', 'gate budget.txt')
$made = @(); foreach ($n in $names) { $made += (DeskFile $n) }
PfStart
Pf settings set featureTips false | Out-Null
Pf settings set themeStyle liquidGlass | Out-Null
ClearFences | Out-Null
Pf fence create --title Glass --rect '430,150,300,260' | Out-Null
foreach ($n in $names) { Pf item move "$PfDesk\$n" --to Glass | Out-Null }
ParkMouse
Start-Sleep -Seconds 3
Check 'a Liquid Glass fence is up, the real-time switch is off, nothing of the capture is loaded' ((Pf settings get themeStyle) -match 'liquidGlass' -and (Pf settings get liveWallpaper.realtime) -match 'false' -and (CaptureModules) -eq '') "themeStyle=$(Pf settings get themeStyle) realtime=$(Pf settings get liveWallpaper.realtime) modules=[$(CaptureModules)]"

Case 'a player whose picture cannot be read, the switch off'
PlayerStart @('--still')
$s = WaitState 'notCapturable|captured' 40
Start-Sleep -Seconds 4
$mods = CaptureModules
Check 'the switch off: PecoFence runs on and asks Windows.Graphics.Capture nothing' ($s -match 'notCapturable|captured' -and $mods -eq '') "live wallpaper state=$s; capture modules in PecoFence=[$mods]; Windows build $Build"
$told = @(GateLines 'whether Windows\.Graphics\.Capture is asked on this Windows build')
Check 'the log says once whether this Windows build is asked, and why' ($told.Count -eq 1 -and $told[0] -match "build=$Build\b" -and $told[0] -match "asked=$("$Asked".ToLower())") "$($told.Count) line(s): $($told -join ' || ')"

Case 'a player whose picture can be read, the switch off'
PlayerStop
Start-Sleep -Seconds 1
PlayerStart @('--gdi')
$s = WaitState 'captured' 75
Start-Sleep -Seconds 2
$mods = CaptureModules
Check 'a frosted still picture, and Windows.Graphics.Capture is asked nothing' ($s -match 'captured' -and $mods -eq '') "live wallpaper state=$s; capture modules in PecoFence=[$mods]"

Case 'the settings page open, the switch off'
Pf settings open-ui | Out-Null
$sw = WaitWin 'PecoFence.Settings' 25
Start-Sleep -Seconds 6
$mods = CaptureModules
$line = "$(GateLines 'whether Windows hands the player''s window out' | Select-Object -Last 1)"
# The page's line points to the switch only where a graphics card draws the fences: on a box
# without one the question is not even considered and the log has no line about it.
if ($Asked) {
  Check 'from Windows 11 26H2 on the page asks at most once whether the window is handed out' ($sw -ne [IntPtr]::Zero -and @(GateLines 'whether Windows hands the player''s window out').Count -le 1) "log: $line; capture modules=[$mods]"
} else {
  Check 'before Windows 11 26H2 the page asks Windows.Graphics.Capture nothing either' ($sw -ne [IntPtr]::Zero -and $mods -eq '' -and $line -notmatch 'asked=true') "settings window=$sw; log: $(if ($line) { $line } else { 'no question considered (no graphics card draws the fences)' }); capture modules=[$mods]"
}

Case 'the switch on'
Pf settings set liveWallpaper.realtime true | Out-Null
Start-Sleep -Seconds 6
$mods = CaptureModules
$card = "$(PfJson status | ForEach-Object { $_.liveWallpapers } | ForEach-Object { $_.state })"
if (-not $Asked) {
  Check 'before Windows 11 26H2 the switch asks nothing: the fences look as with it off' ((PfAlive) -and $mods -eq '' -and $card -match 'captured') "live wallpaper state=$card; capture modules=[$mods]; $((GateLines 'no real-time live wallpaper for this window|live wallpaper stream') -join ' || ')"
}
Pf settings set liveWallpaper.realtime false | Out-Null

Case 'cleanup'
PlayerStop
Get-Process standin -ErrorAction SilentlyContinue | Stop-Process -Force
PfQuit
foreach ($p in $made) { Remove-Item -LiteralPath $p -Force -ErrorAction SilentlyContinue }
Check 'the player ended and the test files are gone' (-not (Get-Process standin -ErrorAction SilentlyContinue) -and -not (Test-Path -LiteralPath $made[0])) ''
