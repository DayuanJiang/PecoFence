# Feedback #380 and #345 (0.5.6, the Store edition): an icon that only administrators may change (a program's
# shortcut on the Public Desktop is one) could be neither deleted nor renamed from a fence. Windows asks there:
# "You'll need to provide administrator permission". In a process with a Store package's identity its step after
# Continue and the UAC prompt ends with 0x80040154 (Class not registered): the icon stayed, and a delete said nothing.
# The Store edition now has File Explorer make such an operation: Explorer is outside the package, asks as it does
# on its own desktop, and completes. A delete that fails says so in a notice, as a rename does.
#   D  Delete on an administrators-only file of the Public Desktop: Windows' question, Continue, the file goes;
#      a delete that failed was said in a notice
#   R  F2 and a new name on another one: Windows' question, Continue, the file has the new name
#   O  the user's own file is deleted by PecoFence itself as before, with no question and no hand-over
#   L  as a package: the log has a line "file operation handed to File Explorer" for D and for R, and no
#      "file operation refused"
# --var Pack=1 runs the build as a loose package with the Store's identity (run.sh --devmode --extra packaging/msix);
# without it the portable edition runs, which completes by itself after Windows' question and a UAC prompt.
# A manual line. Before the job: pf an administrator whom UAC asks (uac.sh approval-on <box>), and as Administrator
# (box.sh ssh <box>) the files pf380-del.txt and pf380-ren.txt in C:\Users\Public\Desktop with rights for
# administrators only: icacls <file> /inheritance:r /grant:r Administrators:F SYSTEM:F Users:RX
# Beside the job: uac.sh answer <box> alt+y (a UAC prompt gets Yes). Afterwards: uac.sh admin-off <box>.
# As a package (15 checks) 0.5.6 fails 6: the file stays, no notice, the old name stays, PecoFence's own question, and
# the two checks of the log. The portable edition (12 checks) passes on 0.5.6 too.
# Windows makes the administrator step in an elevated host (DllHost.exe /Processid:{3AD05575-8857-4850-9277-11B85BDB8E09})
# that stays alive afterwards, and while it lives the package's own step works, 0.5.6's too. So the steps have it ended
# before D and before R: they write uac-host-*.txt, and uac.sh answer ends the host as Administrator.
trap { PfTrap $_; continue }
$PfAllowLogErrors = $true
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices;
[ComImport, Guid("2e941141-7f97-4756-ba1d-9decde894a3d"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface IAppActivation380 { [PreserveSig] int ActivateApplication([MarshalAs(UnmanagedType.LPWStr)] string id, [MarshalAs(UnmanagedType.LPWStr)] string args, int options, out uint pid); }
[ComImport, Guid("45BA127D-10A8-46EA-8AB7-56EA9078943C")] public class AppActivation380 {}
public static class Act380 { public static uint Start(string id) { var m = (IAppActivation380)new AppActivation380(); uint pid; int hr = m.ActivateApplication(id, "", 0, out pid); if (hr != 0) throw new Exception("activation hr 0x" + hr.ToString("x8")); return pid; } }
'@

$Inst = 'fb380'
$script:Packed = ($Pack -eq '1')
$script:Lc = ''
$Desk = [Environment]::GetFolderPath('Desktop'); $Pub = 'C:\Users\Public\Desktop'
# The Store edition's log is in the package's own folder, or in the real one when that has a log already.
function PfLogPath() {
  if ($script:Packed) { foreach ($p in "$script:Lc\Local\PecoFence\pecofence.$Inst.log", "$env:LOCALAPPDATA\PecoFence\pecofence.$Inst.log") { if (Test-Path $p) { return $p } }; return "$script:Lc\Local\PecoFence\pecofence.$Inst.log" }
  return "$env:LOCALAPPDATA\PecoFence\pecofence.$PfInst.log"
}
# The build as a loose package under the Store's name, without its startup task (no sign-in entry is made).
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
  Check 'the loose package registers, without a startup task' ($add -eq 'ok' -and $pkg -and $mf -notmatch 'startupTask') "add=$add"
  return $pkg.PackageFamilyName
}
function StartPacked($pfn) {
  if (PfAlive) { PfQuit }
  if (-not (Test-Path "$PfApp\pecofence-cli.exe")) { New-Item -ItemType Directory -Force $PfApp | Out-Null; Copy-Item "$PfBin\*" $PfApp -Force }
  foreach ($v in @('PECOFENCE_INSTANCE', $Inst), @('PECOFENCE_LIVE_SOFTWARE', '1')) { [Environment]::SetEnvironmentVariable($v[0], $v[1], 'User'); Set-Item "Env:\$($v[0])" $v[1] }
  $id = [Act380]::Start("$pfn!PecoFence")
  $h = WaitWin 'PecoFence.Control' 30 -Hidden
  Log "packaged start pid=$id control=$h"
  Start-Sleep -Seconds 5
  Pf settings set language en | Out-Null
}
function Lines() { return @(Get-Content (PfLogPath) -Encoding UTF8 -ErrorAction SilentlyContinue) }
function Since($n, $regex) { return @(Lines | Select-Object -Skip $n | Where-Object { $_ -match $regex }) }
function Short($l) { $t = "$l" -replace '^\S+\s+', ''; return $t.Substring(0, [Math]::Min(300, $t.Length)) }
# Windows' question "File Access Denied" (a window of PecoFence, of its helper or of File Explorer): Continue.
function Denied() { return @(@([W]::Tops('#32770')) + @([W]::Tops('OperationStatusWindow')) | Where-Object { [G]::IsWindowVisible($_) -and [L]::Text($_) -match 'Access Denied' }) }
function Question($tag, $sec = 12) {
  for ($i = 0; $i -lt $sec * 4; $i++) {
    $w = @(Denied) | Select-Object -First 1
    if ($w) {
      $r = Rect $w
      $script:Asker = [W]::ProcOf($w)
      Log "  Windows' question: '$([L]::Text($w))' of $script:Asker at $($r.L),$($r.T); in front: $(Fg)"
      Start-Sleep -Milliseconds 600
      Shot "question-$tag"
      [G]::Click($r.L + 120, $r.T + 14); Start-Sleep -Milliseconds 300
      Chord 0x12 0x43
      return $true
    }
    Start-Sleep -Milliseconds 250
  }
  return $false
}
# After Continue: a UAC prompt (it gets Yes from the dev box) or none; then the operation's end.
function AfterContinue($tag) {
  $uac = $false
  for ($i = 0; $i -lt 24 -and -not $uac; $i++) { Start-Sleep -Milliseconds 250; $uac = [bool](Get-Process consent -ErrorAction SilentlyContinue) }
  # The prompt takes keys a moment after its process is there.
  if ($uac) { Start-Sleep -Seconds 2; Set-Content "$PfRun\uac-now-$tag.txt" 'x'; for ($i = 0; $i -lt 60 -and (Get-Process consent -ErrorAction SilentlyContinue); $i++) { Start-Sleep -Milliseconds 500 } }
  Start-Sleep -Seconds 4
  return $uac
}
# The elevated host of an earlier administrator step is ended from the dev box; false when nobody took the file away.
function EndHost($tag) {
  Set-Content "$PfRun\uac-host-$tag.txt" 'x'
  for ($i = 0; $i -lt 40 -and (Test-Path "$PfRun\uac-host-$tag.txt"); $i++) { Start-Sleep -Milliseconds 500 }
  return -not (Test-Path "$PfRun\uac-host-$tag.txt")
}
function Press($name) { $p = ItemAt 'Box' ([IO.Path]::GetFileNameWithoutExtension($name)); if ($p) { [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 400 }; return [bool]$p }
function PubNames() { return ((Get-ChildItem $Pub -Force | ForEach-Object { $_.Name }) -join ', ') }

Case 'setup'
CloseWindows
foreach ($w in @(Denied)) { [L]::PostMessageW($w, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null }
Set-Content "$Desk\pf380-own.txt" 'x'
# A rename to its own name is the try: one that goes through changes nothing.
$mayNot = @('pf380-del.txt', 'pf380-ren.txt' | Where-Object { (Test-Path "$Pub\$_") -and $(try { [IO.File]::Move("$Pub\$_", "$Pub\$($_.ToUpper())"); [IO.File]::Move("$Pub\$($_.ToUpper())", "$Pub\$_"); $false } catch { $true }) })
Check 'the two files are on the Public Desktop and pf may not delete them' ($mayNot.Count -eq 2) "Public Desktop: $(PubNames); refused: $($mayNot -join ', ')"
if ($script:Packed) { $pfn = Register; StartPacked $pfn } else { PfStart -Lang en }
Start-Sleep -Seconds 3
ClearFences | Out-Null
Pf fence create --title 'Box' --rect '500,200,420,260' | Out-Null
Start-Sleep -Seconds 1
Pf item move --glob 'pf380-*' --to Box | Out-Null
Start-Sleep -Seconds 2
$ready = Since 0 'shell helper ready' | Select-Object -Last 1
Log "packaged: $($script:Packed); $(Short $ready); in the fence: $((@(@(PfJson item list --fence Box) | ForEach-Object { $_.name })) -join ', ')"

Case 'D delete of an administrators-only file'
Check 'D an elevated host of an earlier administrator step was ended from the dev box' (EndHost 'del') 'uac.sh answer runs beside the job'
$n0 = (Lines).Count
$ok = Press 'pf380-del.txt'; [G]::Press(0x2E)
$asked = Question 'del'
$uac = AfterContinue 'del'
$gone = -not (Test-Path "$Pub\pf380-del.txt")
$notice = @(Since $n0 'tray: the taskbar answered what="?notice').Count
foreach ($l in (Since $n0 'shell delete|file operation|ran in helper')) { Log "  log: $(Short $l)" }
Shot 'd-after'
Log "RESULT delete | asked by: $script:Asker | UAC prompt: $uac | the file is gone: $gone | notices: $notice"
Check 'D the icon was found and Windows asked for an administrator''s permission' ($ok -and $asked) "asked by $script:Asker"
Check 'D after Continue the file is gone' $gone "Public Desktop: $(PubNames)"
Check 'D a delete that failed was said in a notice' ($gone -or $notice -gt 0) "gone=$gone notices=$notice"
if ($script:Packed) { Check 'D the question is File Explorer''s' ($script:Asker -eq 'explorer') "asked by $script:Asker" }
foreach ($w in @(Denied)) { [L]::PostMessageW($w, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null }

Case 'R rename of an administrators-only file'
Check 'R an elevated host of an earlier administrator step was ended from the dev box' (EndHost 'ren') 'uac.sh answer runs beside the job'
$n1 = (Lines).Count
$script:Asker = ''
$ok = Press 'pf380-ren.txt'; [G]::Press(0x71); Start-Sleep -Milliseconds 800
[G]::Type('pf380-new'); Start-Sleep -Milliseconds 300; [G]::Press(0x0D)
$asked = Question 'ren'
$uac = AfterContinue 'ren'
$renamed = (Test-Path "$Pub\pf380-new.txt") -and -not (Test-Path "$Pub\pf380-ren.txt")
foreach ($l in (Since $n1 'rename|file operation|ran in helper')) { Log "  log: $(Short $l)" }
Shot 'r-after'
$shown = (@(@(PfJson item list --fence Box) | ForEach-Object { $_.name })) -join ', '
Log "RESULT rename | asked by: $script:Asker | UAC prompt: $uac | Public Desktop: $(PubNames) | in the fence: $shown"
Check 'R the icon was found and Windows asked for an administrator''s permission' ($ok -and $asked) "asked by $script:Asker"
Check 'R after Continue the file has its new name, and so has the icon in the fence' ($renamed -and $shown -match 'pf380-new') "Public Desktop: $(PubNames); fence: $shown"
foreach ($w in @(Denied)) { [L]::PostMessageW($w, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null }

Case 'O the user''s own file'
$n2 = (Lines).Count
$ok = Press 'pf380-own.txt'; [G]::Press(0x2E); Start-Sleep -Seconds 4
$handed = @(Since $n2 'file operation handed to File Explorer').Count
Check 'O the own file is deleted without a question, by PecoFence itself' ($ok -and -not (Test-Path "$Desk\pf380-own.txt") -and @(Denied).Count -eq 0 -and $handed -eq 0) "there: $(Test-Path "$Desk\pf380-own.txt"); questions: $(@(Denied).Count); handed over: $handed"

if ($script:Packed) {
  Case 'L the log'
  $handed = @(Since $n0 'file operation handed to File Explorer')
  foreach ($l in $handed) { Log "  log: $(Short $l)" }
  Check 'L one line for the delete and one for the rename say that File Explorer made them' (@($handed | Where-Object { $_ -match 'verb="?delete' }).Count -eq 1 -and @($handed | Where-Object { $_ -match 'verb="?rename' }).Count -eq 1) "lines: $($handed.Count)"
  Check 'L no operation was refused' (@(Since $n0 'file operation refused|delete failed|rename through the shell failed').Count -eq 0) "$(@(Since $n0 'file operation refused|delete failed|rename through the shell failed').Count) lines"
  PfQuit
  Get-AppxPackage DayuanJiang.PecoFence | Remove-AppxPackage -ErrorAction SilentlyContinue
  [Environment]::SetEnvironmentVariable('PECOFENCE_INSTANCE', $null, 'User'); [Environment]::SetEnvironmentVariable('PECOFENCE_LIVE_SOFTWARE', $null, 'User')
}
CloseWindows
