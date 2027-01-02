# Feedback #161 (0.2.5, Store edition: "…\OneDrive\桌面\六级词汇.docx 找不到应用程序") and feedback
# #363 (0.5.6, Store edition: Windows' box that the Internet security settings do not allow a
# file to be opened): an open from a fence that ends in a box of Windows instead of a program.
#   - A kind whose registered program file is gone (uninstalled, or updated into another folder,
#     the registration left): a double-click in File Explorer brings Windows' "Open with" window,
#     where another program is picked. A fence handed the file to ShellExecute, which ends in
#     Windows' box "<path> / Application not found" with one OK button and nothing to pick: with
#     「隐藏桌面图标」 on, the file could not be opened at all. A fence now brings the same
#     "Open with" window as File Explorer, and the log says program_gone=true.
#   - Such an open left only "launch failed ... error=0x800704C7" in the log (a box was closed;
#     not which). After an open that did not end in a program the log now says what Windows
#     makes of the file: a shortcut marked as downloaded (Zone.Identifier, zone 3) is asked
#     about in "Open File - Security Warning"; closed, the log has zone=3 launch=1 marked=true.
#   - A plain file that opens writes no such line.
#   - Feedback #450 (0.5.7): This PC and the Recycle Bin are no files and have no kind. Asked for
#     theirs, Windows answered for the files without an extension; on a PC where the program of
#     those is gone, a double-click on either from a fence ended in Windows' box that no app is
#     associated with it. File Explorer opens both there, and so does a fence.
#   - GitHub #394 (0.5.7): the same box for the Recycle Bin alone, This PC opened. It comes where the
#     bin's own registration names a default verb without a command; File Explorer is asked for
#     the bin's folder then, and no box comes.
# The boxes and the window are Windows' own. The kind is a test extension registered for pf
# alone; all of it is removed at the end.
trap { PfTrap $_; continue }
$Class = 'HKCU:\Software\Classes'
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Fb161 { [DllImport("shell32.dll")] public static extern void SHChangeNotify(int e, uint f, IntPtr a, IntPtr b); }
'@
# What a double-click led to within 10 s: 'Open with' (Windows' window, closed again), 'box
# <title>' (a box of Windows that pecofence.exe or explorer.exe owns, closed with Esc), 'folder
# <title>' (a new folder window), 'nothing'.
function Outcome([scriptblock]$act) {
  trap { PfTrap $_; continue }
  Get-Process OpenWith -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  $before = @([W]::Tops('#32770')); $folders = @([W]::Tops('CabinetWClass'))
  & $act
  $what = 'nothing'
  for ($i = 0; $i -lt 40 -and $what -eq 'nothing'; $i++) {
    Start-Sleep -Milliseconds 250
    $box = @([W]::Tops('#32770') | Where-Object { $before -notcontains $_ -and @('pecofence', 'explorer') -contains [W]::ProcOf($_) }) | Select-Object -First 1
    $dir = @([W]::Tops('CabinetWClass') | Where-Object { $folders -notcontains $_ }) | Select-Object -First 1
    if ($dir) {
      Start-Sleep -Milliseconds 900; $what = "folder '$([L]::Text($dir))'"
    } elseif ($box) {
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
function FactLines() { return @(PfLogAll | Where-Object { $_ -match 'open: it did not end in a program' }) }

Case 'setup'
CloseWindows
New-Item "$Class\PfFb161.Gone\shell\open\command" -Force | Out-Null
Set-Item "$Class\PfFb161.Gone\shell\open\command" ('"' + "$PfRun\fb161-gone-program.exe" + '" "%1"')
New-Item "$Class\.pffb161" -Force | Out-Null
Set-Item "$Class\.pffb161" 'PfFb161.Gone'
[Fb161]::SHChangeNotify(0x08000000, 0, [IntPtr]::Zero, [IntPtr]::Zero)
$PcId = '{20D04FE0-3AEA-1069-A2D8-08002B30309D}'
$Hdi = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\HideDesktopIcons\NewStartPanel'
if (-not (Test-Path $Hdi)) { New-Item $Hdi -Force | Out-Null }
$PcWas = (Get-ItemProperty $Hdi -ErrorAction SilentlyContinue).$PcId
Set-ItemProperty $Hdi -Name $PcId -Value 0 -Type DWord
$marked = DeskLink 'fb161 marked.lnk'
Set-Content -LiteralPath $marked -Stream Zone.Identifier -Value "[ZoneTransfer]`r`nZoneId=3"
$gone = DeskFile 'fb161 gone.pffb161'
$plain = DeskFile 'fb161 plain.txt'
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
Check 'the fence holds the three files' (@(@(PfJson item list --fence FB) | Where-Object { $_ -and $_.fileName }).Count -eq 3) ''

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

Case 'This PC and the Recycle Bin, with the program of files without an extension gone'
# (the provider's path cannot name the key ".")
$classes = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Software\Classes', $true)
$dot = $classes.CreateSubKey('.'); $dot.SetValue('', 'PfFb161.Gone'); $dot.Close()
[Fb161]::SHChangeNotify(0x08000000, 0, [IntPtr]::Zero, [IntPtr]::Zero)
Pf fence create --title NS --rect '1000,330,300,200' | Out-Null
foreach ($n in 'This PC', 'Recycle Bin') { Pf item move --glob $n --to NS | Out-Null }
Pf fence set NS sort name | Out-Null
Start-Sleep -Milliseconds 2500
foreach ($n in 'This PC', 'Recycle Bin') {
  $p = ItemPt 'NS' $n
  $fe = if ($p) { Outcome { DoubleClick $p[0] $p[1] } } else { 'no icon' }
  Check "$n opens its folder window from a fence" ($fe -like 'folder *') "fence: $fe"
  CloseWindows
}
$classes.DeleteSubKeyTree('.', $false); $classes.Close()
[Fb161]::SHChangeNotify(0x08000000, 0, [IntPtr]::Zero, [IntPtr]::Zero)

Case 'the Recycle Bin, with a default verb of its own that has no command'
$BinKey = 'HKCU:\Software\Classes\CLSID\{645FF040-5081-101B-9F08-00AA002F954E}'
New-Item "$BinKey\shell\pffb161" -Force | Out-Null; Set-Item "$BinKey\shell" 'pffb161'
$p = ItemPt 'NS' 'Recycle Bin'
$fe = if ($p) { Outcome { DoubleClick $p[0] $p[1] } } else { 'no icon' }
Check 'Recycle Bin opens its folder window all the same, without a box' ($fe -like 'folder *') "fence: $fe"
$line = PfWaitLog 'the Recycle Bin does not open by its default verb here' 5
Check 'the log says that File Explorer was asked for it' ("$line" -match 'started=true') "$($line -replace '^.*?error', 'error')"
CloseWindows
Remove-Item $BinKey -Recurse -Force

Case 'a shortcut marked as downloaded'
$n0 = @(FactLines).Count
$p = ItemPt 'FB' 'fb161 marked'
$fe = Outcome { DoubleClick $p[0] $p[1] }
Check 'Windows asks in a box of its own' ($fe -like 'box *') "fence: $fe"
PfWaitLog 'launch failed' 10 | Out-Null
$line = @(FactLines) | Select-Object -Skip $n0 | Select-Object -Last 1
Check 'the log says the zone, the launch setting and the mark' ("$line" -match 'zone=3 ' -and "$line" -match 'launch=1 ' -and "$line" -match 'marked=true') "$($line -replace '^.*?file_ext', 'file_ext' -replace ' "?open:.*$', '')"
Check 'the shareable log keeps the line with its numbers' (@(Get-Content (ShareLog) -Encoding UTF8 | Where-Object { $_ -match 'open: it did not end in a program' -and $_ -match 'zone=3' -and $_ -match 'marked=true' }).Count -ge 1) ''

Case 'a plain file that opens'
$n0 = @(FactLines).Count
$p = ItemPt 'FB' 'fb161 plain'
DoubleClick $p[0] $p[1]
$np = WaitWin 'Notepad' 15
Check 'Notepad opens it' ($np -ne [IntPtr]::Zero) ''
Start-Sleep -Seconds 1
Check 'no such line for an open that ended in a program' (@(FactLines).Count -eq $n0) "lines: $(@(FactLines).Count)"

Case 'cleanup'
CloseWindows
PfQuit
foreach ($f in $marked, $gone, $plain) { Remove-Item -LiteralPath $f -Force -ErrorAction SilentlyContinue }
foreach ($k in 'PfFb161.Gone', '.pffb161') { Remove-Item "$Class\$k" -Recurse -Force -ErrorAction SilentlyContinue }
if ($null -eq $PcWas) { Remove-ItemProperty $Hdi -Name $PcId -ErrorAction SilentlyContinue } else { Set-ItemProperty $Hdi -Name $PcId -Value $PcWas -Type DWord }
Remove-Item 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.pffb161' -Recurse -Force -ErrorAction SilentlyContinue
[Fb161]::SHChangeNotify(0x08000000, 0, [IntPtr]::Zero, [IntPtr]::Zero)
Check 'the test kind is gone' (-not (Test-Path "$Class\PfFb161.Gone") -and -not (Test-Path "$Class\.pffb161")) ''
