# The wait for an icon's menu (feedback #251: 0.35 to 2.4 s on a PC with WPS Office, PowerToys,
# AutoCAD and others). Windows' part of that menu is built from the menu extensions of the
# installed programs, called one after another on the UI thread; the log only had the total.
#   T  the kit's test extension (tools/shellext-fault, `QueryContextMenu slow 400`) makes the
#      menu of every file 0.4 s slower: the log splits the build into its parts, says when the
#      menu was on screen, and names the extension's DLL with its time; a menu under 0.1 s
#      names nobody; the log a user sends with a report keeps the lines
#   R  a box with real programs' menu extensions (`--var Part=R`, no checks of its own beyond
#      a table in job.log): the wait per kind of icon, measured from the click, with the parts
#      and the modules the log names, and Explorer's own classic menu for the same files
#   run.sh --extra target/wintest-shellext scripts/wintest/tests/251-menu-wait.ps1
if (-not $Part) { $Part = 'T' }
trap { PfTrap $_; continue }

Add-Type @'
using System;
using System.Diagnostics;
using System.Runtime.InteropServices;
public static class MenuClock251 {
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr FindWindowExW(IntPtr p, IntPtr a, string c, string t);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] static extern void mouse_event(uint f, int dx, int dy, uint d, UIntPtr e);
  [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
  // Right-click at x,y, then the ms from the button's release until a visible popup menu of
  // process pid is there (-1: none).
  public static int RClickToMenu(int x, int y, int pid, int timeoutMs) {
    SetCursorPos(x, y); System.Threading.Thread.Sleep(300);
    mouse_event(8, 0, 0, 0, UIntPtr.Zero); System.Threading.Thread.Sleep(40);
    mouse_event(16, 0, 0, 0, UIntPtr.Zero);
    var sw = Stopwatch.StartNew();
    while (sw.ElapsedMilliseconds < timeoutMs) {
      IntPtr h = IntPtr.Zero;
      while ((h = FindWindowExW(IntPtr.Zero, h, "#32768", null)) != IntPtr.Zero) {
        uint p; GetWindowThreadProcessId(h, out p);
        if (p == pid && IsWindowVisible(h)) return (int)sw.ElapsedMilliseconds;
      }
      System.Threading.Thread.Sleep(1);
    }
    return -1;
  }
}
'@

$ExtDir = "$PfRun\ext"
$ExtClsid = '{7C0F1E5A-51B6-4E0C-9C55-70F5C0F3A167}'
$ExtKey = 'HKCU\Software\Classes\*\shellex\ContextMenuHandlers\PfFaultTest'
function RegHas($key) { & reg.exe query $key 2>$null | Out-Null; return ($LASTEXITCODE -eq 0) }
# The test extension as a menu handler for every file, for pf only.
function ExtRegister() {
  New-Item -ItemType Directory -Force $ExtDir | Out-Null
  Copy-Item "$PfExtra\pf_shellext_fault.dll" $ExtDir -Force
  $script:ExtHadStar = RegHas 'HKCU\Software\Classes\*'
  & reg.exe add "HKCU\Software\Classes\CLSID\$ExtClsid\InprocServer32" /ve /d "$ExtDir\pf_shellext_fault.dll" /f | Out-Null
  & reg.exe add "HKCU\Software\Classes\CLSID\$ExtClsid\InprocServer32" /v ThreadingModel /d Apartment /f | Out-Null
  & reg.exe add $ExtKey /ve /d $ExtClsid /f | Out-Null
}
function ExtUnregister() {
  & reg.exe delete $ExtKey /f 2>$null | Out-Null
  & reg.exe delete "HKCU\Software\Classes\CLSID\$ExtClsid" /f 2>$null | Out-Null
  if (-not $script:ExtHadStar) { & reg.exe delete 'HKCU\Software\Classes\*' /f 2>$null | Out-Null }
  return @(@($ExtKey, "HKCU\Software\Classes\CLSID\$ExtClsid") | Where-Object { RegHas $_ }).Count
}
# This start's log lines that match, and a field of a line as a number (-1: none).
function LogNow($regex) { return @(Get-Content (PfLogPath) -Encoding UTF8 -ErrorAction SilentlyContinue | Where-Object { $_ -match $regex }) }
function Num($line, $field) { if ("$line" -match " $field=(-?[0-9.]+)") { return [double]$Matches[1] }; return -1 }
# One right-click on an icon: the wait measured from the click, and what the log says of it.
function MenuWait($fence, $name) {
  $before = @(LogNow 'item menu on screen|item menu closed before').Count
  $pt = ItemPt $fence $name
  $click = [MenuClock251]::RClickToMenu($pt[0], $pt[1], $script:PfPid, 20000)
  Start-Sleep -Milliseconds 700
  [G]::Press(0x1B); Start-Sleep -Milliseconds 400; CloseMenus
  for ($i = 0; $i -lt 25 -and @(LogNow 'item menu on screen|item menu closed before').Count -le $before; $i++) { Start-Sleep -Milliseconds 200 }
  $built = @(LogNow 'item menu built') | Select-Object -Last 1
  $shown = @(LogNow 'item menu on screen') | Select-Object -Last 1
  $all = @(LogNow '.')
  $at = if ($shown) { [array]::LastIndexOf($all, $shown) } else { -1 }
  $mods = @()
  if ($at -ge 0) { for ($i = $at + 1; $i -lt $all.Count -and $all[$i] -match 'item menu wait by module'; $i++) { $mods += $all[$i] } }
  return [pscustomobject]@{ click = $click; built = "$built"; shown = "$shown"; mods = $mods }
}
function ModText($mods) { return (@($mods | ForEach-Object { if ($_ -match 'module=(\S+) module_owner="?(\w+)"? ms=([0-9.]+)') { "$($Matches[1]) $($Matches[3]) ms ($($Matches[2]))" } }) -join ', ') }

Case 'setup'
CloseWindows
Get-ChildItem -LiteralPath $PfDesk -Force -ErrorAction SilentlyContinue | Where-Object { $_.Name -like 'mw *' } | Remove-Item -Recurse -Force -ErrorAction SilentlyContinue

if ($Part -match 'T') {
  $dll = Test-Path "$PfExtra\pf_shellext_fault.dll"
  Check 'the test extension is on the box' $dll 'run.sh --extra target/wintest-shellext brings it'
  $names = @('mw 报告.txt', 'mw 预算.txt')
  foreach ($n in $names) { DeskFile $n | Out-Null }
  if ($dll) { ExtRegister; Set-Content "$ExtDir\fault.txt" 'QueryContextMenu slow 400' -Encoding ASCII }
  PfStart
  Pf settings set featureTips false | Out-Null
  ClearFences | Out-Null
  Pf fence create --title MW --rect '200,200,300,200' | Out-Null
  Start-Sleep -Seconds 2
  Pf item move @($names | ForEach-Object { Join-Path $PfDesk $_ }) --to MW | Out-Null
  Pf fence set MW sort name | Out-Null
  $script:PfPid = (Get-Process pecofence | Select-Object -First 1).Id
  # The menu built in the background two seconds after the start has loaded the extensions.
  $null = PfWaitLog 'shell menu prewarmed|shell menu prewarm failed|shell menu not prewarmed' 60
  Start-Sleep -Seconds 1
  $null = MenuWait 'MW' 'mw 报告'

  Case 'T a slow menu extension'
  $w = MenuWait 'MW' 'mw 报告'
  Log "T slow: click=$($w.click) ms | $($w.built -replace '^\S+\s+\S+\s+\S+\s+', '') | $($w.shown -replace '^\S+\s+\S+\s+\S+\s+', '') | $(ModText $w.mods)"
  Check 'T the menu waits for the slow extension' ($w.click -ge 400) "from the click to the menu: $($w.click) ms"
  $query = Num $w.built 'query_ms'
  $parts = (Num $w.built 'paths_ms') + (Num $w.built 'bind_ms') + $query + (Num $w.built 'verbs_ms') + (Num $w.built 'own_ms')
  Check "T the log splits the build into its parts, and Windows' entries are the slow one" ($query -ge 400 -and [math]::Abs($parts - (Num $w.built 'ms')) -le 3) ($w.built -replace '^.*item menu built', 'item menu built')
  $ms = Num $w.shown 'ms'
  Check 'T the log says when the menu was on screen, as measured from the click' ($ms -ge 400 -and $ms -le $w.click + 40 -and $w.click - $ms -le 150 -and $w.shown -match 'slow=true') "log: $ms ms; from the click: $($w.click) ms; $($w.shown -replace '^.*item menu on screen', 'item menu on screen')"
  $ext = @($w.mods | Where-Object { $_ -match 'module=pf_shellext_fault\.dll module_owner="?other' }) | Select-Object -First 1
  $extMs = Num $ext 'ms'
  Check 'T the log names the slow extension with its time' ($extMs -ge 340 -and $extMs -le 460) "wanted 400 ms; $(ModText $w.mods)"
  $first = @($w.mods) | Select-Object -First 1
  Check 'T the slow extension comes first of the modules' ("$first" -match 'pf_shellext_fault\.dll') "$(ModText $w.mods)"

  Case 'T a quick menu'
  Remove-Item "$ExtDir\fault.txt" -ErrorAction SilentlyContinue
  $q = MenuWait 'MW' 'mw 预算'
  $q = MenuWait 'MW' 'mw 预算'
  Log "T quick: click=$($q.click) ms | $($q.built -replace '^\S+\s+\S+\s+\S+\s+', '') | $($q.shown -replace '^\S+\s+\S+\s+\S+\s+', '') | $(ModText $q.mods)"
  $qms = Num $q.shown 'ms'
  Check 'T a menu under 0.1 s names no module' ($qms -ge 0 -and $qms -lt 100 -and $q.shown -match 'slow=false' -and @($q.mods).Count -eq 0) "log: $qms ms; from the click: $($q.click) ms; modules named: $(@($q.mods).Count)"

  Case 'T the log a user sends'
  $share = @(Get-Content (ShareLog) -Encoding UTF8)
  $kept = @($share | Where-Object { $_ -match 'item menu wait by module module=pf_shellext_fault\.dll module_owner="?other"? ms=[0-9.]+ looks=\d+' }).Count
  $builtKept = @($share | Where-Object { $_ -match 'item menu built .* query_ms=[0-9.]+ verbs_ms=[0-9.]+ own_ms=[0-9.]+' }).Count
  $shownKept = @($share | Where-Object { $_ -match 'item menu on screen ms=[0-9.]+ build_ms=[0-9.]+ show_ms=[0-9.]+' }).Count
  Check 'T the shareable log keeps the parts, the wait and the module names' ($kept -ge 1 -and $builtKept -ge 1 -and $shownKept -ge 1) "by module: $kept; built with parts: $builtKept; on screen: $shownKept"
  PfQuit
  $left = ExtUnregister
  Check 'T the test extension is unregistered again' ($left -eq 0) "keys left: $left"
}

if ($Part -match 'R') {
  Case 'R real menu extensions'
  # One icon of each usual kind, in one fence.
  $dir = 'C:\pf\mw-real'
  if (Test-Path $dir) { Remove-Item -LiteralPath $dir -Recurse -Force -ErrorAction SilentlyContinue }
  $kinds = @('mw 文档.docx', 'mw 表格.xlsx', 'mw 演示.pptx', 'mw 图片.png', 'mw 压缩包.zip', 'mw 笔记.txt', 'mw 文档.pdf')
  foreach ($n in $kinds) { DeskFile $n | Out-Null }
  New-Item -ItemType Directory -Force (Join-Path $PfDesk 'mw 文件夹') | Out-Null
  $s = (New-Object -ComObject WScript.Shell).CreateShortcut((Join-Path $PfDesk 'mw notepad.lnk')); $s.TargetPath = "$env:WINDIR\notepad.exe"; $s.Save()
  $all = @($kinds) + @('mw 文件夹', 'mw notepad.lnk')
  PfStart
  Pf settings set featureTips false | Out-Null
  ClearFences | Out-Null
  Pf fence create --title MW --rect '200,200,520,330' | Out-Null
  Start-Sleep -Seconds 2
  Pf item move @($all | ForEach-Object { Join-Path $PfDesk $_ }) --to MW | Out-Null
  Pf fence set MW sort name | Out-Null
  $script:PfPid = (Get-Process pecofence | Select-Object -First 1).Id
  $pre = PfWaitLog 'shell menu prewarmed|shell menu prewarm failed|shell menu not prewarmed' 90
  Log "R prewarm: $($pre -replace '^\S+\s+\S+\s+\S+\s+', '')"
  Start-Sleep -Seconds 2
  $shownNames = @(@(PfJson item list --fence MW) | Where-Object { $_ -and $_.name } | ForEach-Object { $_.name })
  Log "R icons: $($shownNames -join ', ')"
  $rounds = if ($Rounds) { [int]$Rounds } else { 4 }
  foreach ($n in $shownNames) {
    for ($k = 1; $k -le $rounds; $k++) {
      $w = MenuWait 'MW' $n
      Log "R WAIT name=[$n] round=$k click=$($w.click) | $($w.built -replace '^.*item menu built', 'built') | $($w.shown -replace '^.*item menu on screen', 'on screen') | $(ModText $w.mods)"
    }
  }
  $loaded = @(LogNow 'shell extension loaded' | ForEach-Object { if ($_ -match 'module=(\S+) by=(\S+)') { "$($Matches[1])/$($Matches[2])" } })
  Log "R extensions loaded: $($loaded -join ', ')"
  Check 'R every icon gave a menu' (@(LogNow 'item menu on screen').Count -ge $shownNames.Count * $rounds) "menus on screen: $(@(LogNow 'item menu on screen').Count) of $($shownNames.Count * $rounds)"
  PfQuit
}

Case 'cleanup'
Get-ChildItem -LiteralPath $PfDesk -Force -ErrorAction SilentlyContinue | Where-Object { $_.Name -like 'mw *' } | Remove-Item -Recurse -Force -ErrorAction SilentlyContinue
Check 'the test files are gone' (@(Get-ChildItem -LiteralPath $PfDesk -Force | Where-Object { $_.Name -like 'mw *' }).Count -eq 0) ''
