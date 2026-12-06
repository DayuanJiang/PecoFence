# scripts/wintest/assets/real-programs/setup.ps1: the real programs of installers.txt onto a
# test box and off again, as Administrator over ssh (tests/real-programs.sh runs it).
#   setup.ps1 -Do install [-Only 7zip,winrar]    downloads to C:\pf\real-programs\dl, installs
#   setup.ps1 -Do remove                         uninstalls all of them, says what is left
# Each line it prints starts with the time; the same lines go to C:\pf\real-programs\setup.log.
param([string]$Do = 'install', [string]$Only = '')
$ErrorActionPreference = 'Continue'
$ProgressPreference = 'SilentlyContinue'
$Home2 = 'C:\pf\real-programs'
$Dl = "$Home2\dl"; New-Item -ItemType Directory -Force $Dl | Out-Null
# Printed with Write-Host: a function's output would go to its caller with what it returns.
function Say($m) { $t = "$(Get-Date -Format HH:mm:ss) $m"; Write-Host $t; Add-Content "$Home2\setup.log" $t }
$Rows = @(Get-Content "$Home2\installers.txt" -Encoding UTF8 | Where-Object { $_ -and $_ -notmatch '^\s*#' } | ForEach-Object {
  $f = $_ -split "`t"
  [pscustomobject]@{ key = $f[0]; name = $f[1]; version = $f[2]; file = $f[3]; url = $f[4]; switches = $f[5]; uninstaller = $f[6]; unswitches = $f[7] }
})
function Want($key) { return (-not $Only -or (",$Only," -like "*,$key,*")) }
function RunAndWait($what, $file, $arguments, $sec = 420) {
  if ($file -ne 'msiexec.exe' -and -not (Test-Path -LiteralPath $file)) { Say "$($what): no $file"; return }
  $p = if ($arguments) { Start-Process $file -ArgumentList $arguments -PassThru } else { Start-Process $file -PassThru }
  $done = $p.WaitForExit($sec * 1000)
  if (-not $done) { & taskkill.exe /PID $p.Id /T /F | Out-Null }
  Say "$what ended=$done code=$($p.ExitCode)"
}
# The processes the programs leave running, in every session, by these names only.
$Theirs = '^(Dropbox.*|Nutstore.*|nutstore.*|BaiduNetdisk.*|YunDetectService|PowerToys.*|Microsoft\.CmdPal.*|Bandizip|Code|notepad\+\+|TSVNCache|TGitCache|TortoiseProc|TortoiseGitProc|WinRAR|7zG|7zFM|mintty|git-bash)$'
function EndTheirs() { Get-Process | Where-Object { $_.ProcessName -match $Theirs } | ForEach-Object { Say "ended $($_.ProcessName) of session $($_.SessionId)"; Stop-Process -Id $_.Id -Force -ErrorAction SilentlyContinue } }
$RarClass = '{B41DB860-64E4-11D2-9906-E49FADC173CA}'
$RarKeys = '*\shellex\ContextMenuHandlers\WinRAR', 'Folder\shellex\ContextMenuHandlers\WinRAR', 'Directory\shellex\DragDropHandlers\WinRAR', 'WinRAR\shellex\PropertySheetHandlers\WinRAR', 'WinRAR.ZIP\shellex\PropertySheetHandlers\WinRAR'
$Packages = 'BandizipShellext2', 'NotepadPlusPlus', 'WinRAR.ShellExtension', 'BaiduNetdisk.DesktopSyncClient', 'DropboxInc.Dropbox', 'Nutstore.Sync.DesktopClient', 'Microsoft.VisualStudioCode', 'Microsoft.PowerToys.SparseApp', 'Microsoft.PowerToys.FileLocksmithContextMenu', 'Microsoft.PowerToys.ImageResizerContextMenu', 'Microsoft.PowerToys.PowerRenameContextMenu'

if ($Do -eq 'install') {
  Say "---- install start (only='$Only')"
  foreach ($r in $Rows) {
    if (-not (Want $r.key)) { continue }
    $f = "$Dl\$($r.file)"
    if (-not (Test-Path $f) -or (Get-Item $f).Length -lt 100000) { & curl.exe -L -s -o $f --max-time 900 $r.url }
    $size = (Get-Item $f -ErrorAction SilentlyContinue).Length
    if (-not $size -or $size -lt 100000) { Say "install $($r.name): the download is $size bytes; tests/real-programs.sh fetches it on the dev box, copies it to $f and will run again with -Only $($r.key)"; continue }
    if ($r.file -like '*.msi') { RunAndWait "install $($r.name) $($r.version)" 'msiexec.exe' (@('/i', $f, '/qn', '/norestart') + @($r.switches -split ' ' | Where-Object { $_ })) }
    else { RunAndWait "install $($r.name) $($r.version)" $f $r.switches }
    if ($r.key -eq 'winrar') {
      # The installer's first program ends at once; a second one registers WinRAR: its
      # uninstall entry says when. WinRAR registers no classic menu extension on Windows 11
      # and Server 2025: the keys a Windows 10 installation has are added.
      for ($i = 0; $i -lt 30 -and -not (Test-Path 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\WinRAR archiver'); $i++) { Start-Sleep -Seconds 2 }
      Start-Sleep -Seconds 5
      Get-Process | Where-Object { $_.Path -like 'C:\Program Files\WinRAR\*' } | Stop-Process -Force -ErrorAction SilentlyContinue
      & reg.exe add "HKLM\SOFTWARE\Classes\CLSID\$RarClass\InprocServer32" /ve /d 'C:\Program Files\WinRAR\RarExt.dll' /f | Out-Null
      & reg.exe add "HKLM\SOFTWARE\Classes\CLSID\$RarClass\InprocServer32" /v ThreadingModel /d Apartment /f | Out-Null
      foreach ($k in $RarKeys) { & reg.exe add "HKLM\SOFTWARE\Classes\$k" /ve /d $RarClass /f | Out-Null }
      Say "WinRAR registered: $(Test-Path 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\WinRAR archiver')"
    }
    if ($r.key -eq 'baidu') {
      # Its menu extension lies in Administrator's AppData: pf may read it.
      $yun = 'C:\Users\Administrator\AppData\Roaming\baidu\BaiduNetdisk'
      if (Test-Path $yun) { & icacls.exe $yun /grant 'pf:(OI)(CI)RX' /T /Q | Out-Null; Say "pf may read $yun" }
    }
  }
  EndTheirs
  Say '---- install end'
}
elseif ($Do -eq 'remove') {
  Say '---- remove start'
  EndTheirs
  foreach ($r in $Rows) {
    if (-not (Want $r.key)) { continue }
    $exe = $r.uninstaller
    if ($exe -eq 'registry') {
      $e = @(Get-ChildItem 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall', 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall' | ForEach-Object { Get-ItemProperty -LiteralPath $_.PSPath } | Where-Object { "$($_.UninstallString)" -match [regex]::Escape(($r.name -replace ' ', '')) }) | Select-Object -First 1
      $exe = if ($e) { $e.UninstallString -replace '"', '' } else { '' }
      if (-not $exe) { Say "remove $($r.name): no uninstall entry"; continue }
    }
    RunAndWait "remove $($r.name)" $exe $r.unswitches
  }
  # Baidu's uninstaller goes on for about a minute after it has returned.
  Start-Sleep -Seconds 60
  Get-AppxPackage -AllUsers | Where-Object { $Packages -contains $_.Name } | ForEach-Object { Remove-AppxPackage -Package $_.PackageFullName -AllUsers -ErrorAction SilentlyContinue }
  & reg.exe delete "HKLM\SOFTWARE\Classes\CLSID\$RarClass" /f 2>$null | Out-Null
  foreach ($k in $RarKeys) { & reg.exe delete "HKLM\SOFTWARE\Classes\$k" /f 2>$null | Out-Null }
  Say '---- what is left'
  Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*', 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*' -ErrorAction SilentlyContinue |
    Where-Object { "$($_.DisplayName)" -match '^(7-Zip|WinRAR|Bandizip|TortoiseSVN|TortoiseGit|Git$|Notepad\+\+|Microsoft Visual Studio Code|PowerToys|Dropbox|Nutstore)' -or "$($_.UninstallString)" -match 'BaiduNetdisk' } |
    ForEach-Object { Say "  entry left: $($_.PSChildName)" }
  foreach ($d in 'C:\Program Files\7-Zip', 'C:\Program Files\WinRAR', 'C:\Program Files\Bandizip', 'C:\Program Files\TortoiseSVN', 'C:\Program Files\TortoiseGit', 'C:\Program Files\Git', 'C:\Program Files\Notepad++', 'C:\Program Files\Microsoft VS Code', 'C:\Program Files\PowerToys', 'C:\Program Files\Nutstore', 'C:\ProgramData\Nutstore', 'C:\Program Files (x86)\Dropbox', 'C:\Users\Administrator\AppData\Roaming\baidu', 'C:\Program Files\Common Files\TortoiseOverlays') {
    if (Test-Path -LiteralPath $d) { Say "  folder left: $d ($(@(Get-ChildItem -LiteralPath $d -Recurse -File -ErrorAction SilentlyContinue).Count) files)" }
  }
  # The uninstallers leave Windows' archive types without their handler (stress-menus' 新建 of
  # an archive fails on such a box with every build): say so.
  foreach ($x in '.zip', '.rar', '.7z') { Say "  $x is now '$((Get-ItemProperty -LiteralPath "HKLM:\SOFTWARE\Classes\$x" -ErrorAction SilentlyContinue).'(default)')' (a box that is kept: .zip is CompressedFolder on a clean one)" }
  Say '---- remove end'
}
else { Say "unknown -Do '$Do' (install or remove)" }
exit 0
