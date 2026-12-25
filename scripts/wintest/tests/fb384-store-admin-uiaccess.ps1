# Feedback #384: the Store edition and a program that asks for administrator rights together with uiAccess.
# Lenovo Legion Toolkit (its maintained fork, 2.36 and later) is such a program. Windows starts it for Explorer
# and for the ZIP edition and refuses it to a process that has a package identity, which the Store edition
# is: opened from a fence, its shortcut brought Windows' box "<shortcut>: The request is not supported", and
# the open ended as cancelled (0.5.6: "launch failed ... 0x800704C7" in the log). PecoFence now has Explorer's
# own process open such a program, as it has it run entries for a program the package cannot see (GitHub
# #244). With UAC asking, the prompt then comes to the front; the prompt of a rundll32 child, the other
# process outside the package at hand, waits in the taskbar (measured).
# What decides, measured on Windows Server 2025 (build 26100) with test programs opened by a process that
# has the Store edition's package identity: requireAdministrator or highestAvailable with uiAccess="true" is
# refused, with or without a package identity of the program's own; administrator rights without uiAccess
# start, and so does uiAccess without administrator rights (Windows' On-Screen Keyboard). The same rule
# meets 以管理员身份运行: the "runas" verb on a program with uiAccess is refused to the package's process
# whatever the manifest asks for besides, and Explorer's own process runs it for the Store edition.
# The steps make three stand-ins of one small program: UiAdmin (administrator rights and uiAccess, the kind
# that was refused), Admin (administrator rights only) and Ui (uiAccess only). Windows gives uiAccess only
# to a program that is signed by a trusted publisher and lies where only administrators write: the three are
# signed with the rig's test certificate, copied to a folder under Program Files, and the certificate is a
# trusted root for the run; the end takes the folder and the certificate away again. The build under test
# runs as a Store package (the layout of the rig, as in store-other-drive.ps1), and each program is opened
# from a fence, then started with 以管理员身份运行 of its icon's menu.
# Manual: the rig first, once, as Administrator (scripts/wintest/assets/store-drive-rig.ps1: makeappx and
# signtool, a Store package's layout without its startup task, the test certificate), and pf an administrator
# whom UAC does not ask (uac.sh admin-on <box> before the job, admin-off after it). Nothing of the test
# package starts at sign-in; the steps end with it removed.
#   --var Ask=1   pf an administrator whom UAC asks (uac.sh approval-on <box>), while "uac.sh answer <box>
#                 alt+y 900" runs on the dev box and gives every prompt the steps announce its Yes. A prompt
#                 that waits in the taskbar gets no key: the program that asks for both then starts only
#                 when its prompt came to the front, as after a double-click in Explorer.
# On 0.5.6 the checks marked (new) fail.
$PfAllowLogErrors = $true
trap { PfTrap $_; continue }
Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices;
[ComImport, Guid("2e941141-7f97-4756-ba1d-9decde894a3d"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface IAppActivation { [PreserveSig] int ActivateApplication([MarshalAs(UnmanagedType.LPWStr)] string id, [MarshalAs(UnmanagedType.LPWStr)] string args, int options, out uint pid); }
[ComImport, Guid("45BA127D-10A8-46EA-8AB7-56EA9078943C")] public class AppActivation {}
public static class Act { public static uint Start(string id) { var m = (IAppActivation)new AppActivation(); uint pid; int hr = m.ActivateApplication(id, "", 0, out pid); if (hr != 0) throw new Exception("activation hr 0x" + hr.ToString("x8")); return pid; } }
'@
$Pfn = 'DayuanJiang.PecoFence_0bme5nfnaj27p'
$Dir = "$env:ProgramFiles\PfUiAccessTest"
$Stage = "$PfRun\stage"
$Lines = "$PfRun\programs-started.txt"
$Q = [char]34
if (-not (Get-Variable Ask -ErrorAction SilentlyContinue)) { $Ask = '' }
$Wait = if ($Ask) { 40 } else { 10 }
# With --var Ask=1: a UAC prompt may come now; the dev box gives it its key.
function MayAsk([string]$what) { if ($Ask) { Set-Content "$PfRun\uac-wait-$what-$([guid]::NewGuid().ToString('N').Substring(0, 6)).txt" 'a prompt may be up' } }
# name, requestedExecutionLevel, uiAccess, whether it runs elevated
$Programs = @(@('UiAdmin', 'requireAdministrator', 'true', 'True'), @('Admin', 'requireAdministrator', 'false', 'True'), @('Ui', 'asInvoker', 'true', 'False'))
function UserEnv($name, $value) { [Environment]::SetEnvironmentVariable($name, $value, 'User'); if ($null -eq $value) { Remove-Item "Env:\$name" -ErrorAction SilentlyContinue } else { Set-Item "Env:\$name" $value } }
# The packaged program's log is in the package's own folder or, when another edition's log is there, in the real one.
function LogPlaces() { return @("$env:LOCALAPPDATA\Packages\$Pfn\LocalCache\Local\PecoFence\pecofence.$PfInst.log", "$env:LOCALAPPDATA\PecoFence\pecofence.$PfInst.log") }
function PfLogPath() { foreach ($p in LogPlaces) { if (Test-Path -LiteralPath $p) { return $p } }; return (LogPlaces)[0] }
function AppLog($regex) { $p = PfLogPath; if (-not (Test-Path -LiteralPath $p)) { return @() }; return @(Get-Content -LiteralPath $p -Encoding UTF8 | Where-Object { $_ -match $regex }) }
function Boxes() { return @([W]::Tops('#32770') | ForEach-Object { "'$([L]::Text($_))' of $([W]::ProcOf($_)): $([W]::Statics($_))" }) -join ' | ' }
# The lines the programs wrote when they started with that tag.
function TagLines([string]$tag) { return @(Get-Content -LiteralPath $Lines -ErrorAction SilentlyContinue | Where-Object { $_ -match " tag=$tag$" }) }
# The line a program wrote when it started with that tag (whether it runs elevated), beyond the $have
# lines of that tag there were before; or '' after $sec seconds or as soon as Windows shows a box.
function StartedLine([string]$tag, [int]$have = 0, $sec = $Wait) {
  for ($i = 0; $i -lt $sec * 4; $i++) {
    $found = @(TagLines $tag)
    if ($found.Count -gt $have) { return "$($found[-1])" }
    if (Boxes) { return '' }
    Start-Sleep -Milliseconds 250
  }
  return ''
}
# With --var Ask=1: a prompt that still waits (in the taskbar, where no key reaches it) is ended from the
# dev box, so that the next step starts from nothing.
function EndPrompt([string]$what) {
  if (-not $Ask -or -not (Get-CimInstance Win32_Process -Filter "Name = 'consent.exe'" -ErrorAction SilentlyContinue)) { return '' }
  Set-Content "$PfRun\uac-end-$what-$([guid]::NewGuid().ToString('N').Substring(0, 6)).txt" 'end it'
  for ($i = 0; $i -lt 40 -and (Get-CimInstance Win32_Process -Filter "Name = 'consent.exe'" -ErrorAction SilentlyContinue); $i++) { Start-Sleep -Milliseconds 500 }
  return ' | a UAC prompt waited and was ended'
}
function AsAdministrator([string]$name, [string]$script) {
  Set-Content "$PfRun\$name.ps1" $script
  MayAsk $name
  Start-Process powershell.exe -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', ($Q + "$PfRun\$name.ps1" + $Q) -Verb RunAs -WindowStyle Hidden -Wait
}

Case 'three programs: administrator rights with uiAccess, administrator rights, uiAccess'
$makeappx = (Get-ChildItem C:\pkg\bt -Recurse -Filter makeappx.exe -ErrorAction SilentlyContinue | Where-Object { $_.FullName -match '\\x64\\' } | Select-Object -First 1).FullName
$signtool = (Get-ChildItem C:\pkg\bt -Recurse -Filter signtool.exe -ErrorAction SilentlyContinue | Where-Object { $_.FullName -match '\\x64\\' } | Select-Object -First 1).FullName
Check 'the rig is there (assets/store-drive-rig.ps1)' ($makeappx -and $signtool -and (Test-Path C:\pkg\layout\AppxManifest.xml) -and (Test-Path C:\pkg\test-signing.pfx) -and (Test-Path C:\pkg\test-signing.cer)) "makeappx=$([bool]$makeappx) signtool=$([bool]$signtool)"
Remove-Item $Stage -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $Stage | Out-Null
# It writes one line (when, its file, whether it runs elevated, the tag it was started with) and ends by itself.
Set-Content "$PfRun\program.cs" @'
using System; using System.IO; using System.Threading; using System.Security.Principal;
static class P {
  static void Main(string[] a) {
    bool admin = new WindowsPrincipal(WindowsIdentity.GetCurrent()).IsInRole(WindowsBuiltInRole.Administrator);
    File.AppendAllText(a[0], DateTime.Now.ToString("HH:mm:ss.fff") + " " + System.Reflection.Assembly.GetExecutingAssembly().Location + " elevated=" + admin + " tag=" + (a.Length > 1 ? a[1] : "") + "\r\n");
    Thread.Sleep(2500);
  }
}
'@
$csc = "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\csc.exe"
$signed = @()
foreach ($p in $Programs) {
  Set-Content "$PfRun\$($p[0]).manifest" @"
<?xml version="1.0" encoding="utf-8"?>
<assembly manifestVersion="1.0" xmlns="urn:schemas-microsoft-com:asm.v1">
  <assemblyIdentity version="1.0.0.0" name="$($p[0]).app"/>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v2"><security><requestedPrivileges xmlns="urn:schemas-microsoft-com:asm.v3">
    <requestedExecutionLevel level="$($p[1])" uiAccess="$($p[2])"/>
  </requestedPrivileges></security></trustInfo>
</assembly>
"@
  & $csc /nologo /target:winexe "/win32manifest:$PfRun\$($p[0]).manifest" "/out:$Stage\$($p[0]).exe" "$PfRun\program.cs" | Out-Null
  $out = (& $signtool sign /fd SHA256 /f C:\pkg\test-signing.pfx /p pecofence-test "$Stage\$($p[0]).exe" 2>&1 | Out-String) -replace '\s+', ' '
  $signed += "$($p[0]): $(if ($out -match 'Successfully signed') { 'signed' } else { $out })"
}
$thumb = (New-Object Security.Cryptography.X509Certificates.X509Certificate2 'C:\pkg\test-signing.cer').Thumbprint
AsAdministrator 'admin-setup' @"
New-Item -ItemType Directory -Force '$Dir' | Out-Null
Copy-Item '$Stage\*.exe' '$Dir\' -Force
Import-Certificate -FilePath C:\pkg\test-signing.cer -CertStoreLocation Cert:\LocalMachine\Root | Out-Null
"@
$valid = @($Programs | Where-Object { (Get-AuthenticodeSignature "$Dir\$($_[0]).exe" -ErrorAction SilentlyContinue).Status -eq 'Valid' }).Count
Check 'the three are under Program Files, signed, and Windows trusts the signature for this run' ($valid -eq 3) "$($signed -join '; '); valid signatures: $valid of 3; certificate a trusted root: $(Test-Path "Cert:\LocalMachine\Root\$thumb")"
# Started by this job, which has no package identity, all three run.
Set-Content $Lines ''
$byJob = @()
foreach ($p in $Programs) {
  if ($p[3] -eq 'True') { MayAsk "job-$($p[0])" }
  Start-Process "$Dir\$($p[0]).exe" -ArgumentList ($Q + $Lines + $Q), "job-$($p[0])"
  $byJob += "$($p[0]): $((StartedLine "job-$($p[0])") -replace '^.* (elevated=)', '$1')"
  Start-Sleep -Seconds 3
}
Check 'started by a process without a package identity, all three run, the two that ask for it elevated' (($byJob -join ' | ') -match 'UiAdmin: elevated=True .*\| Admin: elevated=True .*\| Ui: elevated=False ') "$($byJob -join ' | ') | boxes: $(Boxes)"

Case 'the build under test as a Store package'
Get-AppxPackage DayuanJiang.PecoFence | Remove-AppxPackage -ErrorAction SilentlyContinue
Remove-Item "$PfRun\layout" -Recurse -Force -ErrorAction SilentlyContinue
Copy-Item C:\pkg\layout "$PfRun\layout" -Recurse
Copy-Item "$PfBin\*.exe" "$PfRun\layout\" -Force
$pack = (& $makeappx pack /d "$PfRun\layout" /p "$PfRun\pf.msix" /o 2>&1 | Out-String) -replace '\s+', ' '
$sign = (& $signtool sign /fd SHA256 /f C:\pkg\test-signing.pfx /p pecofence-test "$PfRun\pf.msix" 2>&1 | Out-String) -replace '\s+', ' '
$err = ''
try { Add-AppxPackage -Path "$PfRun\pf.msix" -ErrorAction Stop } catch { $err = "$_" -replace '\s+', ' ' }
$pkg = Get-AppxPackage DayuanJiang.PecoFence
Check 'the package holds the build under test, and nothing of it starts at sign-in' ([bool]$pkg -and (Get-FileHash "$PfBin\pecofence.exe").Hash -eq (Get-FileHash "$($pkg.InstallLocation)\pecofence.exe" -ErrorAction SilentlyContinue).Hash -and -not ((Get-AppxPackageManifest $pkg).OuterXml -match 'startupTask')) "$err pack: $(if ($pack -match 'succeeded') { 'succeeded' } else { $pack }) sign: $(if ($sign -match 'Successfully signed') { 'signed' } else { $sign })"
$ws = New-Object -ComObject WScript.Shell
foreach ($p in $Programs) { $l = $ws.CreateShortcut("$PfDesk\$($p[0]).lnk"); $l.TargetPath = "$Dir\$($p[0]).exe"; $l.Arguments = ($Q + $Lines + $Q + " fence-$($p[0])"); $l.WorkingDirectory = $Dir; $l.Save() }
UserEnv 'PECOFENCE_INSTANCE' $PfInst
UserEnv 'RUST_LOG' 'pecofence=debug'
if (-not (Test-Path "$PfApp\pecofence-cli.exe")) { New-Item -ItemType Directory -Force $PfApp | Out-Null; Copy-Item "$PfBin\*" $PfApp -Force }
$appPid = [Act]::Start("$Pfn!PecoFence")
$h = WaitWin 'PecoFence.Control' 30 -Hidden
Start-Sleep -Seconds 6
$proc = Get-Process pecofence -ErrorAction SilentlyContinue | Select-Object -First 1
Check 'PecoFence runs from the package' ($h -ne [IntPtr]::Zero -and "$($proc.Path)" -like '*\WindowsApps\DayuanJiang.PecoFence_*') "pid=$appPid path=$($proc.Path) log=$(PfLogPath)"
Pf settings set language en | Out-Null
Pf settings set featureTips false | Out-Null
ClearFences | Out-Null
Pf fence create --title 'Apps' --rect '300,180,520,320' | Out-Null
Start-Sleep -Seconds 2
Pf item move "$PfDesk\UiAdmin.lnk" "$PfDesk\Admin.lnk" "$PfDesk\Ui.lnk" --to Apps | Out-Null
Pf fence set Apps sort name | Out-Null
Start-Sleep -Seconds 5
ParkMouse

Case 'opened from a fence of the Store edition'
foreach ($p in $Programs) {
  if ($p[3] -eq 'True') { MayAsk "fence-$($p[0])" }
  $pt = ItemPt 'Apps' $p[0]; DoubleClick $pt[0] $pt[1]
  $line = StartedLine "fence-$($p[0])"
  Start-Sleep -Milliseconds 800
  $boxes = Boxes
  Shot "384-$($p[0])"
  Check "$(if ($p[0] -eq 'UiAdmin') { '(new) ' })$($p[0]) ($($p[1]), uiAccess $($p[2])) starts from the fence$(if ($p[3] -eq 'True') { ', elevated' }), and Windows shows no box" ($line -match "elevated=$($p[3]) " -and -not $boxes) "the program wrote: $($line -replace '^.* (elevated=)', '$1') | boxes: $boxes$(EndPrompt "fence-$($p[0])")"
  foreach ($b in @([W]::Tops('#32770'))) { [L]::PostMessageW($b, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null }
  ParkMouse
  Start-Sleep -Seconds 3
}
Case 'run as administrator from the icon''s menu, in the Store edition'
foreach ($p in $Programs) {
  $have = @(TagLines "fence-$($p[0])").Count
  $m = RClickItem 'Apps' $p[0]
  MayAsk "runas-$($p[0])"
  $picked = MenuPick '^Run as administrator' $m
  $line = StartedLine "fence-$($p[0])" $have
  Start-Sleep -Milliseconds 800
  $boxes = Boxes
  Shot "384-runas-$($p[0])"
  Check "$(if ($p[2] -eq 'true') { '(new) ' })以管理员身份运行 on $($p[0]) ($($p[1]), uiAccess $($p[2])) starts it elevated, and Windows shows no box" ($picked -and $line -match 'elevated=True ' -and -not $boxes) "menu row: $picked | the program wrote: $($line -replace '^.* (elevated=)', '$1') | boxes: $boxes$(EndPrompt "runas-$($p[0])")"
  foreach ($b in @([W]::Tops('#32770'))) { [L]::PostMessageW($b, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null }
  ParkMouse
  Start-Sleep -Seconds 3
}
$byExplorer = @(AppLog 'run as administrator: started.* what="?Explorer')
Check '(new) the log says that Explorer''s own process started the two with uiAccess' ($byExplorer.Count -eq 2) "lines: $($byExplorer.Count) $((($byExplorer | Select-Object -Last 1) -replace '^\S+\s+', '') -replace '\s+', ' ')"
$outside = @(AppLog 'so Explorer.s own process opens it .*by_explorer=true')
Check '(new) the log says once that Explorer''s own process opened the program that asks for both' ($outside.Count -eq 1) "lines: $($outside.Count) $((($outside | Select-Object -Last 1) -replace '^\S+\s+', '') -replace '\s+', ' ')"
$failed = @(AppLog 'launch failed|run as administrator failed')
Check 'no open and no run as administrator failed' ($failed.Count -eq 0) "$((($failed | Select-Object -Last 1) -replace '^\S+\s+', '') -replace '\s+', ' ')"
$asked = @(AppLog 'a program did not open; what its manifest asks')
Log "what the log says of a program that did not open: $($asked.Count) line(s) $((($asked | Select-Object -Last 1) -replace '^\S+\s+', '') -replace '\s+', ' ')"

Case 'cleanup'
PfQuit
New-Item -ItemType Directory -Force "$PfRun\logs" | Out-Null
Get-Content -LiteralPath (PfLogPath) -Encoding UTF8 -ErrorAction SilentlyContinue | Set-Content "$PfRun\logs\fb384-store-admin-uiaccess.log" -Encoding UTF8
Get-AppxPackage DayuanJiang.PecoFence | Remove-AppxPackage -ErrorAction SilentlyContinue
foreach ($n in 'PECOFENCE_INSTANCE', 'RUST_LOG') { UserEnv $n $null }
foreach ($p in $Programs) { Remove-Item "$PfDesk\$($p[0]).lnk" -Force -ErrorAction SilentlyContinue }
AsAdministrator 'admin-clean' @"
taskkill /F /IM UiAdmin.exe /IM Admin.exe /IM Ui.exe 2>&1 | Out-Null
Start-Sleep -Milliseconds 500
Remove-Item '$Dir' -Recurse -Force -ErrorAction SilentlyContinue
Remove-Item 'Cert:\LocalMachine\Root\$thumb' -Force -ErrorAction SilentlyContinue
"@
Check 'the package, the programs'' folder and the trusted root are gone again' (-not (Get-AppxPackage DayuanJiang.PecoFence) -and -not (Test-Path $Dir) -and -not (Test-Path "Cert:\LocalMachine\Root\$thumb")) "folder there=$(Test-Path $Dir); certificate a trusted root=$(Test-Path "Cert:\LocalMachine\Root\$thumb")"
