# Feedback #394: a file dragged out of FileZilla's server list into a fence failed with 0x80070002,
# and so did every file dragged out of a 7-Zip window. Such a program takes the dragged file or
# folder away as soon as the drop returns, and PecoFence copied it later.
# The source is assets\temp-source.cs, which drags as these programs do; its copy hook is the test
# extension with refuse.txt (run.sh --extra @shellext). With the real programs (FileZilla 3.72.1,
# WinSCP 6.7.2, 7-Zip 26.06) the same places were checked by hand on 2026-12-23.
trap { PfTrap $_; continue }
$T = "$PfRun\td"; $SrcLog = "$T\src.log"; $Dir = "$T\资料"; $Sub = "$Dir\子文件夹"; $Ext = "$T\ext"
New-Item -ItemType Directory -Force $Sub, $Ext | Out-Null
Add-Type -OutputAssembly "$T\pf_temp_source.exe" -OutputType WindowsApplication -ReferencedAssemblies System.Windows.Forms, System.Drawing -TypeDefinition (Get-Content 'C:\pf\kit\assets\temp-source.cs' -Raw)
Copy-Item "$PfExtra\pf_shellext_fault.dll" $Ext -Force
$Clsid = '{7C0F1E5A-51B6-4E0C-9C55-70F5C0F3A167}'
$HookKey = 'HKCU\Software\Classes\Directory\shellex\CopyHookHandlers\PfFaultTest'
$ClsKey = "HKCU\Software\Classes\CLSID\$Clsid"
& reg.exe add "$ClsKey\InprocServer32" /ve /d "$Ext\pf_shellext_fault.dll" /f | Out-Null
& reg.exe add "$ClsKey\InprocServer32" /v ThreadingModel /d Apartment /f | Out-Null
& reg.exe add $HookKey /ve /d $Clsid /f | Out-Null
function Clean() { foreach ($d in $PfDesk, $Dir, $Sub) { foreach ($n in 'unpacked.txt', 'download 1.txt', 'download 2.txt', 'later.txt') { Remove-Item -LiteralPath (Join-Path $d $n) -Force -ErrorAction SilentlyContinue } } }
function SrcLines() { if (Test-Path $SrcLog) { return @(Get-Content $SrcLog) }; return @() }
function WaitSrc($re, $sec) { for ($i = 0; $i -lt $sec * 10 -and -not (@(SrcLines) -match $re); $i++) { Start-Sleep -Milliseconds 100 } }
# One drag of the source to a point: how it ended.
function Drag($mode, $x, $y, [switch]$Right) {
  Get-Process pf_temp_source -ErrorAction SilentlyContinue | Stop-Process -Force
  Clean; Remove-Item $SrcLog, "$Ext\refuse.txt" -ErrorAction SilentlyContinue; Start-Sleep -Milliseconds 800
  Start-Process "$T\pf_temp_source.exe" -ArgumentList "`"$SrcLog`"", $mode, "`"$Ext`""
  WaitSrc 'ready' 20; Start-Sleep -Milliseconds 400
  [G]::MoveTo(170, 620); Start-Sleep -Milliseconds 150
  if ($Right) { [G]::mouse_event(8, 0, 0, 0, [UIntPtr]::Zero) } else { MDown }; Nap 200
  Glide 170 620 184 634 3 30; Glide 184 634 $x $y 14 30; Nap 400
  if ($Right) { [G]::mouse_event(16, 0, 0, 0, [UIntPtr]::Zero); $m = MenuWin 5; Start-Sleep -Milliseconds 400; if ($m -ne [IntPtr]::Zero) { $null = MenuPick '^Move here' $m } } else { MUp }
  WaitSrc 'drag ended' 15
  if ($mode -eq 'hook') { WaitSrc 'downloaded' 10 }
  Start-Sleep -Milliseconds 1500
  return ((@(SrcLines) -match 'drag ended') -join '')
}
function InFence($name) { return "$(ItemFence $name)" }

PfStart -Lang 'zh-CN'
Pf settings set featureTips false | Out-Null
ClearFences | Out-Null
Pf fence create --title 工作 --rect '1150,30,420,230' | Out-Null
Pf fence create --portal $Dir --title 资料 --rect '1150,290,420,230' | Out-Null
Start-Sleep -Seconds 2

Case 'a file unpacked for the drag, as 7-Zip does'
$end = Drag 'unpack' 1300 180
Check 'dropped on a fence it is on the desktop and in that fence' ((Test-Path "$PfDesk\unpacked.txt") -and (InFence 'unpacked.txt') -eq '工作') "$end; in '$(InFence 'unpacked.txt')'"
$end = Drag 'unpack' 1450 480
Check 'dropped on a folder fence it is in the folder' (Test-Path "$Dir\unpacked.txt") $end
Clean; Start-Sleep -Seconds 1; $Pt = ItemPt '资料' '子文件夹'
$end = Drag 'unpack' $Pt[0] $Pt[1]
Check 'dropped on a folder in a fence it is in that folder' (Test-Path "$Sub\unpacked.txt") $end
$end = Drag 'unpack' 1300 180 -Right
Check 'dragged with the right button, after Move here in the menu it is in the fence' ((Test-Path "$PfDesk\unpacked.txt") -and (InFence 'unpacked.txt') -eq '工作') "$end; in '$(InFence 'unpacked.txt')'"

Case 'a program that downloads the files after the drop, as FileZilla does'
$end = Drag 'hook' 1300 180
$at = @(foreach ($n in 1, 2) { InFence "download $n.txt" })
Check 'dropped on a fence, the program learns the desktop and both files are in that fence' ($end -match 'Desktop' -and ($at -join ',') -eq '工作,工作') "$end; in '$($at -join "', '")'"
Shot 'downloads'
$end = Drag 'hook' 1450 480
Check 'dropped on a folder fence, both files are in the folder' ((Test-Path "$Dir\download 1.txt") -and (Test-Path "$Dir\download 2.txt")) $end
# The claim of the desktop's new files ends with the next drop: a file dropped elsewhere stays there.
$end = Drag 'unpack' 1300 180
Set-Content "$PfDesk\later.txt" 'x'; Start-Sleep -Seconds 2
Check 'a new file on the desktop after a finished drop goes where the rules put it' ((InFence 'later.txt') -eq '桌面') "in '$(InFence 'later.txt')'"

Get-Process pf_temp_source -ErrorAction SilentlyContinue | Stop-Process -Force
& reg.exe delete $HookKey /f 2>$null | Out-Null; & reg.exe delete $ClsKey /f 2>$null | Out-Null
Clean
PfQuit