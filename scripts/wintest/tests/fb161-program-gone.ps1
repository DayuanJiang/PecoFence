# Feedback #161 (0.2.5, Store edition: "…\OneDrive\桌面\六级词汇.docx 找不到应用程序"): an open
# from a fence that ends in a box of Windows instead of a program.
#   - A kind whose registered program file is gone (uninstalled, or updated into another folder,
#     the registration left): a double-click in File Explorer brings Windows' "Open with" window,
#     where another program is picked. A fence handed the file to ShellExecute, which ends in
#     Windows' box "<path> / Application not found" with one OK button and nothing to pick: with
#     「隐藏桌面图标」 on, the file could not be opened at all. A fence now brings the same
#     "Open with" window as File Explorer, and the log says program_gone=true.
# The boxes and the window are Windows' own. The kind is a test extension registered for pf
# alone; all of it is removed at the end.
trap { PfTrap $_; continue }
$Class = 'HKCU:\Software\Classes'
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Fb161 { [DllImport("shell32.dll")] public static extern void SHChangeNotify(int e, uint f, IntPtr a, IntPtr b); }
'@
# What a double-click led to within 10 s: 'Open with' (Windows' window, closed again), 'box
# <title>' (a box of Windows that pecofence.exe or explorer.exe owns, closed with Esc), 'nothing'.
function Outcome([scriptblock]$act) {
  trap { PfTrap $_; continue }
  Get-Process OpenWith -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  $before = @([W]::Tops('#32770'))
  & $act
  $what = 'nothing'
  for ($i = 0; $i -lt 40 -and $what -eq 'nothing'; $i++) {
    Start-Sleep -Milliseconds 250
    $box = @([W]::Tops('#32770') | Where-Object { $before -notcontains $_ -and @('pecofence', 'explorer') -contains [W]::ProcOf($_) }) | Select-Object -First 1
    if ($box) {
      $what = "box '$([L]::Text($box))'"
      [G]::SetForegroundWindow($box) | Out-Null; Start-Sleep -Milliseconds 300; [G]::Press(0x1B); Start-Sleep -Milliseconds 700
    } elseif (Get-Process OpenWith -ErrorAction SilentlyContinue) {
      Start-Sleep -Milliseconds 1200
      $what = 'Open with'
      [G]::Press(0x1B); Start-Sleep -Milliseconds 600
      Get-Process OpenWith -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    }
  }
  Start-Sleep -Milliseconds 500
  return $what
}
# The file's icon in File Explorer's folder window of the Desktop folder.
function ExplorerPt($top, $name) {
  $root = [Windows.Automation.AutomationElement]::FromHandle($top)
  $cond = New-Object Windows.Automation.AndCondition((New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::NameProperty, $name)), (New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::ControlTypeProperty, [Windows.Automation.ControlType]::ListItem)))
  $el = $root.FindFirst([Windows.Automation.TreeScope]::Descendants, $cond)
  if (-not $el) { return $null }
  $r = $el.Current.BoundingRectangle
  return @([int]($r.X + [Math]::Min(40, $r.Width / 2)), [int]($r.Y + $r.Height / 2))
}

Case 'setup'
CloseWindows
New-Item "$Class\PfFb161.Gone\shell\open\command" -Force | Out-Null
Set-Item "$Class\PfFb161.Gone\shell\open\command" ('"' + "$PfRun\fb161-gone-program.exe" + '" "%1"')
New-Item "$Class\.pffb161" -Force | Out-Null
Set-Item "$Class\.pffb161" 'PfFb161.Gone'
[Fb161]::SHChangeNotify(0x08000000, 0, [IntPtr]::Zero, [IntPtr]::Zero)
$gone = DeskFile 'fb161 gone.pffb161'
PfStart
Pf settings set featureTips false | Out-Null
Start-Sleep -Seconds 3
CloseNotice | Out-Null
ClearFences
Pf fence create --title FB --rect '1000,60,460,230' | Out-Null
Start-Sleep -Milliseconds 800
Pf item move --glob 'fb161*' --to FB | Out-Null
Pf fence set --all sort name | Out-Null
Start-Sleep -Milliseconds 2500
CloseNotice | Out-Null
Check 'the fence holds the file' (@(@(PfJson item list --fence FB) | Where-Object { $_ -and $_.fileName }).Count -eq 1) ''

Case 'a kind whose program file is gone'
(New-Object -ComObject Shell.Application).Open($PfDesk)
$top = WaitWin 'CabinetWClass' 15
Start-Sleep -Seconds 3
[L]::MoveWindow($top, 20, 20, 900, 600, $true) | Out-Null
Start-Sleep -Seconds 2
$p = ExplorerPt $top 'fb161 gone.pffb161'
if (-not $p) { $p = ExplorerPt $top 'fb161 gone' }
$ex = if ($p) { Outcome { DoubleClick $p[0] $p[1] } } else { 'icon not found in the folder window' }
Check 'File Explorer''s double-click brings Windows'' Open with window' ($ex -eq 'Open with') "File Explorer: $ex"
CloseWindows
$p = ItemPt 'FB' 'fb161 gone'
$fe = Outcome { DoubleClick $p[0] $p[1] }
Shot 'gone-from-fence'
Check 'the fence''s double-click brings the same window, not the box that no application was found' ($fe -eq 'Open with') "fence: $fe"
$line = PfWaitLog 'open: the item goes to Windows.*file_ext="?pffb161' 10
Check 'the log says that the kind''s program is gone' ("$line" -match 'program_gone=true') "$($line -replace '^.*?file_ext', 'file_ext')"

Case 'cleanup'
CloseWindows
PfQuit
foreach ($f in @($gone)) { Remove-Item -LiteralPath $f -Force -ErrorAction SilentlyContinue }
foreach ($k in 'PfFb161.Gone', '.pffb161') { Remove-Item "$Class\$k" -Recurse -Force -ErrorAction SilentlyContinue }
Remove-Item 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.pffb161' -Recurse -Force -ErrorAction SilentlyContinue
[Fb161]::SHChangeNotify(0x08000000, 0, [IntPtr]::Zero, [IntPtr]::Zero)
Check 'the test kind is gone' (-not (Test-Path "$Class\PfFb161.Gone") -and -not (Test-Path "$Class\.pffb161")) ''
