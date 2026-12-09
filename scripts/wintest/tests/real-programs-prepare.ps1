# pf's part of the box for tests/real-programs.ps1 (tests/real-programs.sh runs it after the
# installs): Explorer's shell is there again (Baidu Netdisk's installer ends Explorer, and run
# over ssh it cannot start it in pf's session; without the shell PecoFence's start waits 1.5 s
# for the desktop and nothing of the desktop works), and PowerToys, Bandizip and Notepad++ are
# started once, which registers what a user's first run registers (PowerToys' and Bandizip's
# menu entries of pf).
trap { PfTrap $_; continue }
Case 'the shell'
CloseWindows
$tray = [G]::FindWindowW('Shell_TrayWnd', [NullString]::Value)
if ($tray -eq [IntPtr]::Zero) {
  Get-Process explorer -ErrorAction SilentlyContinue | Stop-Process -Force
  Start-Sleep -Seconds 2
  if ([G]::FindWindowW('Shell_TrayWnd', [NullString]::Value) -eq [IntPtr]::Zero) { Start-Process explorer.exe }
  Start-Sleep -Seconds 15
}
$tray2 = [G]::FindWindowW('Shell_TrayWnd', [NullString]::Value)
Check 'Explorer''s shell runs in pf''s session' ($tray2 -ne [IntPtr]::Zero) "taskbar window before $tray, now $tray2"

Case 'a first run of the programs'
if (Test-Path 'C:\Program Files\PowerToys\PowerToys.exe') { Start-Process 'C:\Program Files\PowerToys\PowerToys.exe'; Start-Sleep -Seconds 45 }
Get-Process | Where-Object { $_.ProcessName -like 'PowerToys*' -or $_.ProcessName -like 'Microsoft.CmdPal*' } | Stop-Process -Force -ErrorAction SilentlyContinue
if (Test-Path 'C:\Program Files\Bandizip\Bandizip.exe') { Start-Process 'C:\Program Files\Bandizip\Bandizip.exe'; Start-Sleep -Seconds 12 }
Get-Process Bandizip -ErrorAction SilentlyContinue | Stop-Process -Force
if (Test-Path 'C:\Program Files\Notepad++\notepad++.exe') { Start-Process 'C:\Program Files\Notepad++\notepad++.exe'; Start-Sleep -Seconds 8 }
Get-Process 'notepad++' -ErrorAction SilentlyContinue | Stop-Process -Force
Get-Process | Where-Object { $_.SessionId -eq (Get-Process -Id $PID).SessionId -and $_.ProcessName -match '^(Nutstore.*|nutstore.*|Dropbox.*|BaiduNetdisk.*|YunDetectService)$' } | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Seconds 3
$there = @('7-Zip\7-zip.dll', 'WinRAR\RarExt.dll', 'Bandizip\bdzshl.x64.dll', 'TortoiseSVN\bin\TortoiseStub.dll', 'TortoiseGit\bin\TortoiseGitStub.dll', 'Git\git-bash.exe', 'Notepad++\notepad++.exe', 'Microsoft VS Code\Code.exe', 'PowerToys\PowerToys.exe', 'Nutstore') | Where-Object { Test-Path "C:\Program Files\$_" }
$more = @('C:\Program Files (x86)\Dropbox\Client', 'C:\Users\Administrator\AppData\Roaming\baidu\BaiduNetdisk\YunShellExtV164.dll') | Where-Object { Test-Path $_ }
$pk = @(Get-AppxPackage | Where-Object { $_.Name -match 'PowerToys\.PowerRenameContextMenu|BandizipShellext2' } | ForEach-Object { $_.Name })
Check 'the twelve programs are on the box and pf has PowerToys'' and Bandizip''s packages' ($there.Count -eq 10 -and $more.Count -eq 2 -and $pk.Count -eq 2) "under Program Files: $($there.Count) of 10; Dropbox and Baidu Netdisk: $($more.Count) of 2; pf's packages: $($pk -join ', ')"
CloseWindows
Shot 'real-programs-prepared'
