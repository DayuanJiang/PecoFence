# Feedback #372 (0.5.6): 「檔案右鍵清單沒有全部出現」, the right-click menu of a file does not show
# all its entries; no log, no contact. Two things came out of it.
#   V  The shell helper tells the menu extensions the real Windows. Without a manifest entry for
#      Windows 10, Windows tells whoever asks in pecofence-shell.exe that it is version 6.2
#      (Windows 8), and an extension that asks takes its choices for an old Windows: WinRAR put
#      four rows into the icon menu where File Explorer's menu has one submenu (with twelve
#      programs installed the menu of a text file was 54 rows, 11 of them below the edge of a
#      1600 x 900 screen; 51 and 6 with the submenu). The kit's test extension writes the
#      version it is told into calls.log (QueryContextMenu's line, `windows=`): it is the
#      box's own. The released 0.5.6: 6.2.9200.
#   L  The log says how big the menu was. `item menu built` has `shell_rows` (the rows of
#      Windows' part that are in the menu) and `rows` (all rows), `popup menu closed` has
#      `rows`, `rows_outside` (rows the menu has to scroll to: it was taller than the screen),
#      `height` and `screen_height`, as the menu was at its last idle moment: each is what the
#      menu on screen measures. The released 0.5.6 writes none of them. On the box with the
#      twelve real programs (tests/real-programs.sh <box> install) the same steps see a menu
#      that scrolls.
#   run.sh --extra target/wintest-shellext scripts/wintest/tests/fb372-menu-said.ps1
trap { PfTrap $_; continue }

Add-Type @'
using System; using System.Runtime.InteropServices;
public static class MsMenu {
  [StructLayout(LayoutKind.Sequential)] struct RC { public int L, T, R, B; }
  [DllImport("user32.dll")] static extern IntPtr SendMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] static extern int GetMenuItemCount(IntPtr m);
  [DllImport("user32.dll")] static extern bool GetMenuItemRect(IntPtr h, IntPtr m, uint i, out RC r);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RC r);
  // rows, rows that are not inside the menu's window, the window's height
  public static int[] Size(IntPtr menuWnd) {
    IntPtr m = SendMessageW(menuWnd, 0x01E1, IntPtr.Zero, IntPtr.Zero);
    if (m == IntPtr.Zero) return new[] { 0, 0, 0 };
    int n = GetMenuItemCount(m), outside = 0; RC win; GetWindowRect(menuWnd, out win);
    for (int i = 0; i < n; i++) { RC r; GetMenuItemRect(IntPtr.Zero, m, (uint)i, out r); if (r.T < win.T || r.B > win.B) outside++; }
    return new[] { n, outside, win.B - win.T };
  }
}
'@
$ExtDir = "$PfRun\ext"
$ExtClsid = '{7C0F1E5A-51B6-4E0C-9C55-70F5C0F3A167}'
$ExtKey = 'HKCU\Software\Classes\*\shellex\ContextMenuHandlers\PfFaultTest'
function RegHas($key) { & reg.exe query $key 2>$null | Out-Null; return ($LASTEXITCODE -eq 0) }
function MsNum($line, $name) { if ("$line" -match " $name=(-?\d+)") { return [int]$Matches[1] }; return -1 }
function MsLast($regex) { return (@(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match $regex }) | Select-Object -Last 1) }

Case 'setup'
CloseWindows
$dll = Test-Path "$PfExtra\pf_shellext_fault.dll"
Check 'the test extension is on the box' $dll 'C:\pf\extra\pf_shellext_fault.dll: build.sh makes it, run.sh brings it with --extra target/wintest-shellext'
$hadStar = RegHas 'HKCU\Software\Classes\*'
if ($dll) {
  New-Item -ItemType Directory -Force $ExtDir | Out-Null
  Copy-Item "$PfExtra\pf_shellext_fault.dll" $ExtDir -Force
  & reg.exe add "HKCU\Software\Classes\CLSID\$ExtClsid" /ve /d 'PecoFence fault test' /f | Out-Null
  & reg.exe add "HKCU\Software\Classes\CLSID\$ExtClsid\InprocServer32" /ve /d "$ExtDir\pf_shellext_fault.dll" /f | Out-Null
  & reg.exe add "HKCU\Software\Classes\CLSID\$ExtClsid\InprocServer32" /v ThreadingModel /d Apartment /f | Out-Null
  & reg.exe add $ExtKey /ve /d $ExtClsid /f | Out-Null
}
$file = DeskFile 'ms a text.txt'
PfStart
Pf settings set featureTips false | Out-Null
ClearFences | Out-Null
Pf fence create --title MS --rect '300,120,400,200' | Out-Null
Start-Sleep -Seconds 2
Pf item move $file --to MS | Out-Null
Pf fence set MS sort name | Out-Null
$null = PfWaitLog 'shell menu prewarmed|shell menu prewarm failed|shell menu not prewarmed' 60
Start-Sleep -Seconds 2

Case 'the icon menu'
$it = @(@(PfJson item list --fence MS) | Where-Object { $_ -and "$($_.name)" -like 'ms a*' }) | Select-Object -First 1
$p = ItemPt 'MS' $it.name
[G]::RClick($p[0], $p[1])
$m = MenuWin 15
Start-Sleep -Milliseconds 1200
$size = [MsMenu]::Size($m)
$screen = [G]::GetSystemMetrics(1)
Check 'the icon menu opens' ($m -ne [IntPtr]::Zero -and $size[0] -gt 5) "rows $($size[0]), outside its window $($size[1]), height $($size[2]) on a screen of $screen"
CloseMenus
Start-Sleep -Milliseconds 1500

Case 'V the helper tells the extensions the real Windows'
$real = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'
$want = "$($real.CurrentMajorVersionNumber).$($real.CurrentMinorVersionNumber).$($real.CurrentBuildNumber)"
$told = @(Get-Content "$ExtDir\calls.log" -ErrorAction SilentlyContinue | Where-Object { $_ -match 'host=pecofence-shell\.exe .* QueryContextMenu .*windows=' } | ForEach-Object { if ($_ -match 'windows=(\S+)') { $Matches[1] } } | Sort-Object -Unique)
Check 'V an extension in the shell helper is told the Windows the box runs' ($told.Count -eq 1 -and $told[0] -eq $want) "told: $($told -join ', '); the box runs $want"

Case 'L the log says how big the menu was'
$built = MsLast 'item menu built'
$closed = MsLast 'popup menu closed'
$ids = MsNum $built 'shell_ids'; $shellRows = MsNum $built 'shell_rows'; $rows = MsNum $built 'rows'
# A text file in a fence of its own: 9 rows are PecoFence's (four commands, 移动到栅栏 and its two
# neighbours, two separators; 7 to 11 pass). In Windows 11's look the five buttons are its own too (14; 12 to 16 pass). A packaged program's command that answers after the menu is on
# screen can take its row out again, so the menu read a second later may have a row or two less.
$least = if (Menus11) { 12 } else { 7 }
Check 'L item menu built: the rows of the menu and of Windows'' part' ($shellRows -gt 5 -and $shellRows -le $ids -and $rows - $shellRows -ge $least -and $rows - $shellRows -le $least + 4 -and $rows -ge $size[0] -and $rows -le $size[0] + 3) "log: shell_ids=$ids shell_rows=$shellRows rows=$rows; the menu on screen a second later had $($size[0]) rows"
Check 'L popup menu closed: rows, rows outside the window, height, the screen''s height' ((MsNum $closed 'rows') -eq $size[0] -and (MsNum $closed 'rows_outside') -eq $size[1] -and (MsNum $closed 'height') -eq $size[2] -and (MsNum $closed 'screen_height') -eq $screen) "log: $($closed -replace '^.*popup menu closed', ''); on screen: rows $($size[0]), outside $($size[1]), height $($size[2]), screen $screen"

Case 'cleanup'
CloseMenus
PfQuit
Get-Process pecofence-shell -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
& reg.exe delete $ExtKey /f 2>$null | Out-Null
& reg.exe delete "HKCU\Software\Classes\CLSID\$ExtClsid" /f 2>$null | Out-Null
if (-not $hadStar) { & reg.exe delete 'HKCU\Software\Classes\*' /f 2>$null | Out-Null }
Remove-Item -LiteralPath $file -Force -ErrorAction SilentlyContinue
Check 'the test extension is no longer registered and the file is gone' (-not (RegHas $ExtKey) -and -not (RegHas "HKCU\Software\Classes\CLSID\$ExtClsid") -and -not (Test-Path -LiteralPath $file))
