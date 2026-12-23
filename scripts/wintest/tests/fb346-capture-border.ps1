# Feedback #346 (0.5.6): with 动态壁纸实时渲染 on, a thin yellow line ran along the edges of the monitor. It is the
# border Windows draws round a window while it is captured, here the live wallpaper's, which covers the monitor.
# A program without a package may leave it out. For a packaged one (the Microsoft Store edition) Windows takes
# "no border" and draws it all the same, until the user has said yes to Windows' own question. PecoFence now asks
# for that question before its first stream and starts no stream without a yes.
#   U the portable exe: the stream runs, no yellow line
#   N the build as a loose package with the Store's identity, the question answered No: no stream, no yellow
#     line, and Settings says under 主题风格 why nothing streams and where Windows keeps the answer
#   P the package registered anew (Windows asks again): Windows' question comes and no stream runs behind
#     it; Yes: the stream runs, no yellow line; after a restart: no question, the stream, no yellow line
# Manual: a Hyper-V guest of build 26300 or later (Windows.Graphics.Capture hands a wallpaper player's window out
# only there), developer mode for the loose package, the manifest from packaging/msix:
#   hyperv/run-hyperv.sh --vm PF-Win11-4 --devmode --extra packaging/msix tests/fb346-capture-border.ps1
# A guest draws in software, where PecoFence opens no stream: PECOFENCE_LIVE_SOFTWARE=1 lets it. The question's
# buttons are clicked where they stand on a 1600x900 screen at 100 %.
trap { PfTrap $_; continue }
Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
Add-Type @'
using System; using System.Runtime.InteropServices;
[ComImport, Guid("2e941141-7f97-4756-ba1d-9decde894a3d"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface IAppActivationB { [PreserveSig] int ActivateApplication([MarshalAs(UnmanagedType.LPWStr)] string id, [MarshalAs(UnmanagedType.LPWStr)] string args, int options, out uint pid); }
[ComImport, Guid("45BA127D-10A8-46EA-8AB7-56EA9078943C")] public class AppActivationB {}
public static class ActB { public static uint Start(string id) { var m = (IAppActivationB)new AppActivationB(); uint pid; int hr = m.ActivateApplication(id, "", 0, out pid); if (hr != 0) throw new Exception("activation hr 0x" + hr.ToString("x8")); return pid; } }
'@
$Build = [Environment]::OSVersion.Version.Build
$Inst = 'border'
$script:Packed = $false
$script:Lc = ''
function PfLogPath() {
  if ($script:Packed) { foreach ($p in "$script:Lc\Local\PecoFence\pecofence.$Inst.log", "$env:LOCALAPPDATA\PecoFence\pecofence.$Inst.log") { if (Test-Path $p) { return $p } }; return "$script:Lc\Local\PecoFence\pecofence.$Inst.log" }
  return "$env:LOCALAPPDATA\PecoFence\pecofence.$PfInst.log"
}
function Lines() { return @(Get-Content (PfLogPath) -Encoding UTF8 -ErrorAction SilentlyContinue) }
function Said($re) { return @(Lines | Where-Object { $_ -match $re }) }
function WaitSaid($re, $sec) { for ($i = 0; $i -lt $sec * 4; $i++) { if ((Said $re).Count) { return $true }; Start-Sleep -Milliseconds 250 }; return $false }
# Yellow pixels in the outer three pixels of the screen, per side (every third pixel along the side). Yellow by
# its hue, so that the line counts behind the dimmed screen of Windows' question too.
function Ring($name) {
  Start-Sleep -Milliseconds 500
  $f = "$PfShots\$name.png"; [G]::Shot($f)
  $b = New-Object Drawing.Bitmap $f
  $w = $b.Width; $h = $b.Height; $n = @(0, 0, 0, 0)
  $yellow = { param($c) $c.R -ge 100 -and $c.R -ge $c.G -and $c.G * 10 -ge $c.R * 6 -and $c.B * 4 -le $c.G }
  for ($y = 0; $y -lt $h; $y += 3) { foreach ($x in 0, 1, 2) { if (& $yellow ($b.GetPixel($x, $y))) { $n[0]++ }; if (& $yellow ($b.GetPixel($w - 1 - $x, $y))) { $n[2]++ } } }
  for ($x = 0; $x -lt $w; $x += 3) { foreach ($y in 0, 1, 2) { if (& $yellow ($b.GetPixel($x, $y))) { $n[1]++ }; if (& $yellow ($b.GetPixel($x, $h - 1 - $y))) { $n[3]++ } } }
  $b.Dispose()
  return "left $($n[0]) top $($n[1]) right $($n[2]) bottom $($n[3])"
}
function Setup() {
  Pf settings set themeStyle liquidGlass | Out-Null
  ClearFences | Out-Null
  Pf fence create --title L --rect '500,250,500,300' | Out-Null
  Start-Sleep -Seconds 3
  ParkMouse
}
function StartPacked($pfn) {
  if (PfAlive) { PfQuit }
  if (-not (Test-Path "$PfApp\pecofence-cli.exe")) { New-Item -ItemType Directory -Force $PfApp | Out-Null; Copy-Item "$PfBin\*" $PfApp -Force }
  foreach ($v in @('PECOFENCE_INSTANCE', $Inst), @('PECOFENCE_LIVE_SOFTWARE', '1')) { [Environment]::SetEnvironmentVariable($v[0], $v[1], 'User'); Set-Item "Env:\$($v[0])" $v[1] }
  $id = [ActB]::Start("$pfn!PecoFence")
  $h = WaitWin 'PecoFence.Control' 30 -Hidden
  Log "packaged start pid=$id control=$h"
  Start-Sleep -Seconds 5
  Pf settings set language zh-CN | Out-Null
}
# The build's files as a loose package with the Store's identity and no startup task (nothing starts at sign-in),
# as in msix-plugins.ps1. Registered anew, Windows has no answer about the screenshot border for it.
function Register() {
  $PkgDir = 'C:\pf\run\pkg'
  Get-AppxPackage DayuanJiang.PecoFence | Remove-AppxPackage -ErrorAction SilentlyContinue
  New-Item -ItemType Directory -Force "$PkgDir\Assets" | Out-Null
  Copy-Item "$PfBin\*" $PkgDir -Recurse -Force
  $bmp = New-Object Drawing.Bitmap 150, 150; $g = [Drawing.Graphics]::FromImage($bmp); $g.DrawImage([Drawing.Icon]::ExtractAssociatedIcon("$PfBin\pecofence.exe").ToBitmap(), 0, 0, 150, 150); $g.Dispose()
  foreach ($n in 'StoreLogo', 'Square150x150Logo', 'Square44x44Logo', 'Wide310x150Logo', 'SmallTile', 'LargeTile', 'SplashScreen') { $bmp.Save("$PkgDir\Assets\$n.png", [Drawing.Imaging.ImageFormat]::Png) }
  $bmp.Dispose()
  $mf = [IO.File]::ReadAllText("$PfExtra\AppxManifest.xml")
  $mf = $mf -replace '__IDENTITY_NAME__', 'DayuanJiang.PecoFence' -replace '__IDENTITY_PUBLISHER__', 'CN=94E0B5CF-FE67-4C83-862C-83AAB7BFABF1' -replace '__VERSION__', '0.5.6.0' -replace '__PUBLISHER_DISPLAY_NAME__', 'PecoFence test'
  $mf = [regex]::Replace($mf, '(?s)<desktop:Extension Category="windows.startupTask".*?</desktop:Extension>', '')
  $mf = $mf -replace 'ms-resource:SettingsEntry', 'PecoFence Settings'
  [IO.File]::WriteAllText("$PkgDir\AppxManifest.xml", $mf)
  $add = try { Add-AppxPackage -Register "$PkgDir\AppxManifest.xml" -ErrorAction Stop; 'ok' } catch { "failed: $($_.Exception.Message)" }
  $pkg = Get-AppxPackage DayuanJiang.PecoFence
  $script:Lc = "$env:LOCALAPPDATA\Packages\$($pkg.PackageFamilyName)\LocalCache"
  Check 'the loose package registers, without a startup task' ($add -eq 'ok' -and $pkg -and $mf -notmatch 'startupTask') "add=$add; capability in the manifest: $($mf -match 'graphicsCaptureWithoutBorder')"
  return $pkg.PackageFamilyName
}

Case 'setup'
CloseWindows
$cp = New-Object CodeDom.Compiler.CompilerParameters
$cp.GenerateExecutable = $true; $cp.OutputAssembly = "$PfRun\standin.exe"
$cp.CompilerOptions = '/target:winexe /win32manifest:C:\pf\kit\assets\live-wallpaper-standin.manifest'
$cp.ReferencedAssemblies.Add('System.dll') | Out-Null
Add-Type -TypeDefinition (Get-Content 'C:\pf\kit\assets\live-wallpaper-standin.cs' -Raw) -CompilerParameters $cp
$player = Start-Process "$PfRun\standin.exe" -ArgumentList '--log', "$PfRun\standin.log", '--still' -PassThru
for ($i = 0; $i -lt 50 -and -not (Get-Content "$PfRun\standin.log" -ErrorAction SilentlyContinue | Where-Object { $_ -match ' ready ' }); $i++) { Start-Sleep -Milliseconds 200 }
Check 'Windows build 26300 or later, and the stand-in player runs' ($Build -ge 26300 -and -not $player.HasExited) "build $Build; $((Get-Content "$PfRun\standin.log" -ErrorAction SilentlyContinue) -join ' / ')"

Case 'U the portable exe'
$env:PECOFENCE_LIVE_SOFTWARE = '1'
PfStart -Lang ''
Setup
$off = Ring 'U-off'
Pf settings set liveWallpaper.realtime true | Out-Null
$started = WaitSaid 'live wallpaper stream started' 30
Start-Sleep -Seconds 3
$on = Ring 'U-on'
Check 'U the stream runs without a question of Windows' ($started -and (Said 'Windows is asked whether').Count -eq 0) "started $started; asked lines $((Said 'Windows is asked whether').Count)"
Check 'U no yellow line along the edges of the screen' ($on -eq 'left 0 top 0 right 0 bottom 0' -and $off -eq $on) "stream off: $off | on: $on"
PfQuit

Case 'N the build as a loose package: the question answered No'
Remove-Item -Recurse -Force "$env:APPDATA\PecoFence" -ErrorAction SilentlyContinue
$script:Packed = $true
$pfn = Register
StartPacked $pfn
Setup
Pf settings set liveWallpaper.realtime true | Out-Null
$asked = WaitSaid 'Windows is asked whether' 30
Start-Sleep -Seconds 4
# No, where the button stands on a 1600x900 screen.
[G]::Click(915, 489)
$answer = WaitSaid "Windows' answer about the screenshot border" 20
Start-Sleep -Seconds 4
ParkMouse
$ring = Ring 'N-no'
$line = "$((Said "Windows' answer about the screenshot border" | Select-Object -Last 1) -replace '^\S+\s+\S+\s+\S+\s+', '')"
Check 'N No: Windows says so, no stream starts and the window is not asked for again' ($asked -and $answer -and $line -match 'allowed=false' -and (Said 'live wallpaper stream started').Count -eq 0 -and (Said 'no real-time live wallpaper for this window; not asked again.*Windows does not let this program').Count -eq 1) "$line; stream lines $((Said 'live wallpaper stream started').Count)"
Check 'N no yellow line along the edges of the screen' ($ring -eq 'left 0 top 0 right 0 bottom 0') "ring: $ring"
Pf settings open-ui | Out-Null
$sw = WaitWin 'PecoFence.Settings' 40
WaitSaid 'settings: page drawn' 40 | Out-Null
Start-Sleep -Seconds 4
$note = $null
for ($i = 0; $i -lt 20 -and -not $note; $i++) {
  $root = [Windows.Automation.AutomationElement]::FromHandle($sw)
  $note = @($root.FindAll([Windows.Automation.TreeScope]::Descendants, [Windows.Automation.Condition]::TrueCondition) | ForEach-Object { $_.Current.Name } | Where-Object { $_ -match 'Windows 没有允许 PecoFence 去掉截图边框' }) | Select-Object -First 1
  if (-not $note) { Start-Sleep -Milliseconds 500 }
}
Shot 'N-settings'
Check 'N Settings says under 主题风格 that Windows did not allow it and where to change the answer' ("$note" -match '所以实时渲染没有开始。可以在 Windows 设置的“隐私和安全性”里，找到截图边框那一项来允许') "$note"
[G]::SetForegroundWindow($sw) | Out-Null; Start-Sleep -Milliseconds 300; Chord 0x12 0x73; Start-Sleep -Seconds 2
PfQuit

Case 'P the package registered anew: Windows asks once'
$pfn = Register
$pkg = Get-AppxPackage DayuanJiang.PecoFence
StartPacked $pkg.PackageFamilyName
$packed = [bool](Said 'process started.* packaged=true')
Setup
Pf settings set liveWallpaper.realtime true | Out-Null
$asked = WaitSaid 'Windows is asked whether' 30
Start-Sleep -Seconds 4
$wait = Ring 'P-question'
Check 'P the program runs with the package''s identity and Windows is asked about the border' ($packed -and $asked) "packaged $packed; asked $asked"
Check 'P while Windows'' question is open no stream runs and no yellow line shows' ((Said 'live wallpaper stream started').Count -eq 0 -and (Said "Windows' answer about the screenshot border").Count -eq 0 -and $wait -eq 'left 0 top 0 right 0 bottom 0') "stream lines $((Said 'live wallpaper stream started').Count); answer lines $((Said "Windows' answer about the screenshot border").Count); ring: $wait"
# Yes, where the button stands on a 1600x900 screen (No is at 915, 489).
[G]::Click(683, 489)
$answer = WaitSaid "Windows' answer about the screenshot border" 20
$started = WaitSaid 'live wallpaper stream started' 30
Start-Sleep -Seconds 3
ParkMouse
$on = Ring 'P-yes'
Check 'P Yes: Windows allows it and the stream runs' ($answer -and $started -and [bool](Said "Windows' answer about the screenshot border.* allowed=true status=4")) "$((Said "Windows' answer about the screenshot border" | ForEach-Object { $_ -replace '^\S+\s+\S+\s+\S+\s+', '' }) -join ' | '); started $started"
Check 'P no yellow line along the edges of the screen' ($on -eq 'left 0 top 0 right 0 bottom 0') "ring: $on"
PfQuit

Case 'P2 the package again: Windows remembers the answer'
StartPacked $pkg.PackageFamilyName
Start-Sleep -Seconds 3
$started = WaitSaid 'live wallpaper stream started' 40
Start-Sleep -Seconds 3
ParkMouse
$on = Ring 'P2-on'
$line = "$((Said "Windows' answer about the screenshot border" | Select-Object -Last 1) -replace '^\S+\s+\S+\s+\S+\s+', '')"
$ms = if ($line -match 'waited_ms=(\d+)') { [int]$Matches[1] } else { -1 }
Check 'P2 the stream runs and Windows answered at once, without its question' ($started -and $line -match 'allowed=true' -and $ms -ge 0 -and $ms -lt 2000) "started $started; $line"
Check 'P2 no yellow line along the edges of the screen' ($on -eq 'left 0 top 0 right 0 bottom 0') "ring: $on"
PfQuit

Case 'cleanup'
foreach ($n in 'PECOFENCE_INSTANCE', 'PECOFENCE_LIVE_SOFTWARE') { [Environment]::SetEnvironmentVariable($n, $null, 'User') }
Get-AppxPackage DayuanJiang.PecoFence | Remove-AppxPackage -ErrorAction SilentlyContinue
Stop-Process -Id $player.Id -Force -ErrorAction SilentlyContinue
Check 'the package and the player are gone' (-not (Get-AppxPackage DayuanJiang.PecoFence) -and -not (Get-Process standin -ErrorAction SilentlyContinue)) ''
