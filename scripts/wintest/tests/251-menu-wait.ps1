# The wait for an icon's menu (feedback #251: 0.35 to 2.4 s on a PC with WPS Office, PowerToys,
# AutoCAD and others). Windows' part of that menu is built from the menu extensions of the
# installed programs, called one after another on the UI thread; the log only had the total.
#   T  the kit's test extension (tools/shellext-fault, `QueryContextMenu slow 400`) makes the
#      menu of every file 0.4 s slower: the log splits the build into its parts and says when
#      the menu was on screen; the log a user sends with a report keeps the lines. Nothing
#      looks at the UI thread meanwhile: 0.5.4 started a thread for every icon menu ("menu
#      time") that named the DLLs the wait was in, and its looks could end the program
#      (feedback #276); while the slow menu is built PecoFence has no such thread, and the
#      log has no `item menu wait by module` line
#   U  (`--var Part=U`) the test extension loads and unloads a helper DLL over and over while
#      the menu is built, in pecofence-shell.exe (`QueryContextMenu unload 400`; the helper
#      DLL is a copy of the DLL):
#      after 60 icon menus (`--var Menus=300` for more) PecoFence is the same process and its
#      log has no crash. 0.5.4 ended in two of eight runs, at the 8th and at the 173rd menu,
#      about once in 280,000 unloads: its "menu time" thread looked up return addresses of
#      the UI thread in the function table of a DLL that was unloaded meanwhile (feedback
#      #276). A run that passes is no proof for a build that has such a thread: the check of
#      part T is the one that tells
#   R  a box with real programs' menu extensions (`--var Part=R`, no checks of its own beyond
#      a table in job.log): the wait per kind of icon, measured from the click, with the
#      parts; `--var Rounds=4` right-clicks per icon, `--var Gap=6000`
#      ms between two right-clicks (the helper processes Windows starts for some entries end
#      a few seconds after a menu, so menus in quick succession are quicker than a user's)
#   M  (`--var Part=M`, about 4 minutes; made for a box with real programs' menu extensions,
#      runs on any box) 200 icon menus one after another over nine kinds of icons
#      (`--var Menus=50` for fewer): PecoFence is the same process at the end, the log has
#      no crash line, and at no menu does it have a thread named "menu time" (feedback #276)
#   K  File Explorer keeps Windows' menu object of the selected icon (PecoFence's helper
#      pecofence-shell.exe keeps it now), and the helper processes
#      Windows starts for some of its entries (在终端中打开) with it: a folder's menu 8 s after
#      its first one finds them running and does not wait for them again (fails on 0.5.3); the
#      file and the folder of the kept menu can still be renamed and deleted from outside
#   B  (`--var Part=B`, 8 minutes, no check beyond "the numbers are there") the numbers for an
#      A/B of two builds, as scripts/wintest/menu-ab.sh runs it: the wait for a menu asked
#      while PecoFence starts, for the first one after the start and for fifty more, and the
#      memory at rest of PecoFence and of the helper processes it started
#   L  (`--var Part=L`, 7 minutes) the kept object is released after five minutes without
#      another icon menu, and the helper processes end
#   run.sh --extra target/wintest-shellext scripts/wintest/tests/251-menu-wait.ps1
if (-not $Part) { $Part = 'TK' }
# T and U make every menu 0.4 s slower with the test extension: that wait is what they measure.
# Those menus lie between PfStallBegin and PfStallEnd (the UI thread guard); the start, the
# quick menus and the quit are judged as in every job.
trap { PfTrap $_; continue }

Add-Type @'
using System;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Threading;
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
  [DllImport("kernel32.dll")] static extern IntPtr OpenThread(uint access, bool inherit, uint id);
  [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
  [DllImport("kernel32.dll")] static extern int GetThreadDescription(IntPtr h, out IntPtr text);
  [DllImport("kernel32.dll")] static extern IntPtr LocalFree(IntPtr p);
  // The names of process pid's threads that have one (PecoFence names the threads it
  // starts), joined by '|'.
  public static string ThreadNames(int pid) {
    var names = new System.Collections.Generic.List<string>();
    try {
      foreach (ProcessThread t in Process.GetProcessById(pid).Threads) {
        IntPtr h = OpenThread(0x0800, false, (uint)t.Id);
        if (h == IntPtr.Zero) continue;
        IntPtr text;
        if (GetThreadDescription(h, out text) >= 0 && text != IntPtr.Zero) {
          string s = Marshal.PtrToStringUni(text); LocalFree(text);
          if (!string.IsNullOrEmpty(s)) names.Add(s);
        }
        CloseHandle(h);
      }
    } catch (Exception) { }
    return string.Join("|", names);
  }
  // Right-click at x,y, then the names of process pid's threads afterMs after the button's
  // release: while its menu is being built, when that takes longer.
  public static string RClickNames(int x, int y, int pid, int afterMs) {
    SetCursorPos(x, y); Thread.Sleep(300);
    mouse_event(8, 0, 0, 0, UIntPtr.Zero); Thread.Sleep(40);
    mouse_event(16, 0, 0, 0, UIntPtr.Zero);
    Thread.Sleep(afterMs);
    return ThreadNames(pid);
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
# $stall: this menu waits on purpose, and that is why (the UI thread guard's stretch: from right
# before the click to the menu's close).
function MenuWait($fence, $name, $stall = '') {
  $before = @(LogNow 'popup menu closed').Count
  $pt = ItemPt $fence $name
  if ($stall) { PfStallBegin $stall }
  $click = [MenuClock251]::RClickToMenu($pt[0], $pt[1], $script:PfPid, 20000)
  # The helper processes Windows runs for the menu's entries, while the menu is open.
  $script:MenuHosts = @(Get-Process dllhost -ErrorAction SilentlyContinue | ForEach-Object { $_.Id })
  Start-Sleep -Milliseconds 700
  [G]::Press(0x1B); Start-Sleep -Milliseconds 400; CloseMenus
  if ($stall) { PfStallEnd }
  # The lines of this menu follow its `popup menu closed` line at once.
  for ($i = 0; $i -lt 25 -and @(LogNow 'popup menu closed').Count -le $before; $i++) { Start-Sleep -Milliseconds 200 }
  Start-Sleep -Milliseconds 300
  $built = @(LogNow 'item menu built') | Select-Object -Last 1
  $shown = @(LogNow 'item menu on screen') | Select-Object -Last 1
  return [pscustomobject]@{ click = $click; built = "$built"; shown = "$shown" }
}
# One icon of each usual kind in the fence MW of a fresh start (parts R and M); the names the
# fence shows.
function RealFence() {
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
  Log "prewarm: $($pre -replace '^\S+\s+\S+\s+\S+\s+', '')"
  Start-Sleep -Seconds 2
  return @(@(PfJson item list --fence MW) | Where-Object { $_ -and $_.name } | ForEach-Object { $_.name })
}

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
  $slowMenu = 'the icon menu waits for the shell helper, in which the test extension takes 0.4 s whenever a menu is built'
  $null = MenuWait 'MW' 'mw 报告' $slowMenu

  Case 'T a slow menu extension'
  $w = MenuWait 'MW' 'mw 报告' $slowMenu
  Log "T slow: click=$($w.click) ms | $($w.built -replace '^\S+\s+\S+\s+\S+\s+', '') | $($w.shown -replace '^\S+\s+\S+\s+\S+\s+', '')"
  Check 'T the menu waits for the slow extension' ($w.click -ge 400) "from the click to the menu: $($w.click) ms"
  $query = Num $w.built 'query_ms'
  $parts = (Num $w.built 'paths_ms') + (Num $w.built 'bind_ms') + $query + (Num $w.built 'verbs_ms') + (Num $w.built 'own_ms')
  Check "T the log splits the build into its parts, and Windows' entries are the slow one" ($query -ge 400 -and [math]::Abs($parts - (Num $w.built 'ms')) -le 3) ($w.built -replace '^.*item menu built', 'item menu built')
  $ms = Num $w.shown 'ms'
  Check 'T the log says when the menu was on screen, as measured from the click' ($ms -ge 400 -and $ms -le $w.click + 40 -and $w.click - $ms -le 150) "log: $ms ms; from the click: $($w.click) ms; $($w.shown -replace '^.*item menu on screen', 'item menu on screen')"
  # 0.5.4 looked at the UI thread from a thread of its own while an icon menu was built, and
  # those looks could end the program (feedback #276). 150 ms after the click the menu is
  # still being built (the extension takes 400): the threads PecoFence has then.
  $pt = ItemPt 'MW' 'mw 报告'
  PfStallBegin $slowMenu
  $threads = [MenuClock251]::RClickNames($pt[0], $pt[1], $script:PfPid, 150)
  $null = MenuWin 8
  Start-Sleep -Milliseconds 300
  [G]::Press(0x1B); Start-Sleep -Milliseconds 400; CloseMenus
  PfStallEnd
  Start-Sleep -Milliseconds 500
  $byModule = @(LogNow 'item menu wait by module').Count
  Check 'T nothing looks at the UI thread while the menu is built: no "menu time" thread, no line by module' ($threads -ne '' -and $threads -notmatch 'menu time' -and $byModule -eq 0) "threads of PecoFence 150 ms after the click: $threads; log lines 'item menu wait by module': $byModule"

  Case 'T a quick menu'
  Remove-Item "$ExtDir\fault.txt" -ErrorAction SilentlyContinue
  $q = MenuWait 'MW' 'mw 预算'
  $q = MenuWait 'MW' 'mw 预算'
  Log "T quick: click=$($q.click) ms | $($q.built -replace '^\S+\s+\S+\s+\S+\s+', '') | $($q.shown -replace '^\S+\s+\S+\s+\S+\s+', '')"
  $qms = Num $q.shown 'ms'
  Check 'T without the slow extension the log gives the shorter wait' ($qms -ge 0 -and $qms -le $ms - 300) "log: $qms ms, with the slow extension $ms ms; from the click: $($q.click) ms"

  Case 'T the log a user sends'
  $share = @(Get-Content (ShareLog) -Encoding UTF8)
  $kept = @($share | Where-Object { $_ -match 'item menu wait by module' }).Count
  $builtKept = @($share | Where-Object { $_ -match 'item menu built .* query_ms=[0-9.]+ verbs_ms=[0-9.]+ own_ms=[0-9.]+' }).Count
  $shownKept = @($share | Where-Object { $_ -match 'item menu on screen ms=[0-9.]+ build_ms=[0-9.]+ show_ms=[0-9.]+' }).Count
  Check 'T the shareable log keeps the parts and the wait, and has no line by module' ($kept -eq 0 -and $builtKept -ge 1 -and $shownKept -ge 1) "by module: $kept; built with parts: $builtKept; on screen: $shownKept"
  PfQuit
  $left = ExtUnregister
  Check 'T the test extension is unregistered again' ($left -eq 0) "keys left: $left"
}

if ($Part -match 'U') {
  Case 'U a menu extension whose helper DLL is loaded and unloaded while the menu is built'
  $dll = Test-Path "$PfExtra\pf_shellext_fault.dll"
  Check 'the test extension is on the box' $dll 'run.sh --extra target/wintest-shellext brings it'
  $names = @('mw 报告.txt', 'mw 预算.txt')
  foreach ($n in $names) { DeskFile $n | Out-Null }
  if ($dll) {
    ExtRegister
    Copy-Item "$ExtDir\pf_shellext_fault.dll" "$ExtDir\pf_shellext_spin.dll" -Force
    Remove-Item "$ExtDir\calls.log" -ErrorAction SilentlyContinue
    Set-Content "$ExtDir\fault.txt" 'QueryContextMenu unload 400' -Encoding ASCII
  }
  PfStart
  Pf settings set featureTips false | Out-Null
  ClearFences | Out-Null
  Pf fence create --title MW --rect '200,200,300,200' | Out-Null
  Start-Sleep -Seconds 2
  Pf item move @($names | ForEach-Object { Join-Path $PfDesk $_ }) --to MW | Out-Null
  Pf fence set MW sort name | Out-Null
  $script:PfPid = (Get-Process pecofence | Select-Object -First 1).Id
  $null = PfWaitLog 'shell menu prewarmed|shell menu prewarm failed|shell menu not prewarmed' 60
  Start-Sleep -Seconds 1
  $menus = if ($Menus) { [int]$Menus } else { 60 }
  $points = @('mw 报告', 'mw 预算' | ForEach-Object { , (ItemPt 'MW' $_) })
  $seen = 0; $alive = $true
  $slowMenu = 'the icon menu waits for the shell helper, in which the test extension loads and unloads its helper DLL for 0.4 s whenever a menu is built'
  for ($k = 0; $k -lt $menus -and $alive; $k++) {
    $pt = $points[$k % $points.Count]
    PfStallBegin $slowMenu
    $click = [MenuClock251]::RClickToMenu($pt[0], $pt[1], $script:PfPid, 8000)
    if ($click -ge 0) { $seen++ }
    Start-Sleep -Milliseconds 120
    [G]::Press(0x1B); Start-Sleep -Milliseconds 150
    PfStallEnd
    $alive = [bool](Get-Process -Id $script:PfPid -ErrorAction SilentlyContinue)
  }
  CloseMenus
  Start-Sleep -Seconds 2
  $crash = @(PfLogAll | Where-Object { $_ -cmatch 'CRASH \(|panicked' }) | Select-Object -Last 1
  $rounds = @(Get-Content "$ExtDir\calls.log" -ErrorAction SilentlyContinue | ForEach-Object { if ($_ -match 'host=pecofence(-shell)?\.exe .* loaded and unloaded (\d+) times') { [int]$Matches[2] } })
  $unloads = [int](($rounds | Measure-Object -Sum).Sum)
  Log "U menus seen: $seen of $menus; the helper DLL was loaded and unloaded $unloads times in $($rounds.Count) menu builds; PecoFence runs=$alive"
  Check "U after $menus such menus PecoFence is the same process and its log has no crash" ($alive -and -not $crash -and $seen -ge $menus - 3 -and $unloads -ge $menus) "menus seen: $seen of $menus; helper DLL loaded and unloaded $unloads times; crash line: $(if ($crash -match '(code=.*?) dump=') { $Matches[1] } else { 'none' })"
  Remove-Item "$ExtDir\fault.txt" -ErrorAction SilentlyContinue
  if (PfAlive) { PfQuit }
  Get-Process pecofence, pecofence-watchdog -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  Start-Sleep -Seconds 1
  if (-not [W]::IconsVisible()) { [W]::ToggleIcons(); Start-Sleep -Seconds 1 }
  Remove-Item "$env:LOCALAPPDATA\PecoFence\crash-*.dmp" -ErrorAction SilentlyContinue
  $left = ExtUnregister
  Check 'U the test extension is unregistered again' ($left -eq 0) "keys left: $left"
}

if ($Part -match 'R') {
  Case 'R real menu extensions'
  # One icon of each usual kind, in one fence.
  $shownNames = @(RealFence)
  Log "R icons: $($shownNames -join ', ')"
  $rounds = if ($Rounds) { [int]$Rounds } else { 4 }
  $gap = if ($Gap) { [int]$Gap } else { 0 }
  foreach ($n in $shownNames) {
    for ($k = 1; $k -le $rounds; $k++) {
      Start-Sleep -Milliseconds $gap
      $w = MenuWait 'MW' $n
      Log "R WAIT name=[$n] round=$k click=$($w.click) | $($w.built -replace '^.*item menu built', 'built') | $($w.shown -replace '^.*item menu on screen', 'on screen')"
    }
  }
  $loaded = @(LogNow 'shell extension loaded' | ForEach-Object { if ($_ -match 'module=(\S+) by=(\S+)') { "$($Matches[1])/$($Matches[2])" } })
  Log "R extensions loaded: $($loaded -join ', ')"
  Check 'R every icon gave a menu' (@(LogNow 'item menu on screen').Count -ge $shownNames.Count * $rounds) "menus on screen: $(@(LogNow 'item menu on screen').Count) of $($shownNames.Count * $rounds)"
  PfQuit
}

if ($Part -match 'M') {
  # 0.5.4 ended at an icon menu on a PC with five other programs' menu extensions: a thread
  # it started for every icon menu read those extensions' function tables while the menu was
  # made ready (feedback #276). Many menus in a row, each closed as soon as it shows.
  Case 'M many icon menus one after another'
  $shownNames = @(RealFence)
  $menus = if ($Menus) { [int]$Menus } else { 200 }
  $points = @($shownNames | ForEach-Object { , (ItemPt 'MW' $_) })
  Log "M icons: $($shownNames -join ', ')"
  $seen = 0; $none = 0; $watched = 0; $alive = $true
  for ($k = 0; $k -lt $menus -and $alive; $k++) {
    $pt = $points[$k % $points.Count]
    $click = [MenuClock251]::RClickToMenu($pt[0], $pt[1], $script:PfPid, 10000)
    if ([MenuClock251]::ThreadNames($script:PfPid) -match 'menu time') { $watched++ }
    if ($click -ge 0) { $seen++ } else { $none++ }
    Start-Sleep -Milliseconds 120
    [G]::Press(0x1B); Start-Sleep -Milliseconds 150
    $alive = [bool](Get-Process -Id $script:PfPid -ErrorAction SilentlyContinue)
    if ($k % 50 -eq 49) { CloseMenus; Log "M $($k + 1) menus: seen $seen, none within 10 s $none, PecoFence runs=$alive" }
  }
  CloseMenus
  Start-Sleep -Seconds 1
  $p = Get-Process pecofence -ErrorAction SilentlyContinue | Select-Object -First 1
  $same = [bool]($p -and $p.Id -eq $script:PfPid)
  $crash = @(PfLogAll | Where-Object { $_ -cmatch 'CRASH \(|panicked' }) | Select-Object -Last 1
  $shown = @(LogNow 'item menu on screen').Count
  $loaded = @(LogNow 'shell extension loaded' | ForEach-Object { if ($_ -match 'module=(\S+) by=(\S+)') { "$($Matches[1])/$($Matches[2])" } })
  Log "M extensions loaded: $($loaded -join ', ')"
  if ($same) { Log "M at the end: threads $($p.Threads.Count) ($([MenuClock251]::ThreadNames($script:PfPid))), private $([int]($p.PrivateMemorySize64 / 1MB)) MB" }
  Check "M after $menus icon menus PecoFence is the same process and its log has no crash" ($same -and -not $crash -and $seen -ge $menus - 5) "menus seen: $seen of $menus (none within 10 s: $none); on screen by the log: $shown; same process=$same; crash line: $(if ($crash -match '(code=.*?) dump=') { $Matches[1] } else { 'none' })"
  $byModule = @(PfLogAll | Where-Object { $_ -match 'item menu wait by module' }).Count
  Check 'M at no menu did a thread look at the UI thread: no "menu time" thread, no line by module' ($watched -eq 0 -and $byModule -eq 0) "menus with a thread named menu time: $watched; log lines 'item menu wait by module': $byModule"
  if (PfAlive) { PfQuit }
}

if ($Part -match 'B') {
  # The numbers for an A/B of two builds (scripts/wintest/menu-ab.sh runs them in turns and
  # makes the table): the wait for an icon's menu at three moments and the memory at rest.
  Case 'B the wait for an icon menu and the memory at rest'
  $null = RealFence
  $pt = ItemPt 'MW' 'mw 笔记'
  $ab = [ordered]@{}
  # A menu asked while PecoFence starts (before the menu it builds unseen two seconds in), and
  # in another start the first one after that menu.
  foreach ($moment in 'during_start', 'first_after_start') {
    PfQuit
    Start-Sleep -Seconds 2
    $env:PECOFENCE_INSTANCE = $PfInst
    Start-Process "$PfApp\pecofence.exe" -ArgumentList '--portable' -WorkingDirectory $PfApp
    $t0 = Get-Date
    $null = WaitWin 'PecoFence.Fence' 30
    $script:PfPid = (Get-Process pecofence | Select-Object -First 1).Id
    if ($moment -eq 'first_after_start') { $null = PfWaitLog 'shell menu prewarmed|shell menu prewarm failed|shell menu not prewarmed' 30; Start-Sleep -Seconds 3 }
    $ab["${moment}_ms"] = [MenuClock251]::RClickToMenu($pt[0], $pt[1], $script:PfPid, 20000)
    Start-Sleep -Milliseconds 500; CloseMenus
    Log "B ${moment}: $($ab["${moment}_ms"]) ms from the click, $([int]((Get-Date) - $t0).TotalMilliseconds) ms after the start | $((@(LogNow 'item menu built') | Select-Object -Last 1) -replace '^.*item menu built', 'built')"
  }
  # Fifty more menus of the same icon: from the click, and what the log says of each.
  $clicks = @(); $logged = @()
  foreach ($k in 1..50) { $w = MenuWait 'MW' 'mw 笔记'; $clicks += $w.click; $logged += (Num $w.shown 'ms') }
  $ab['later_median_ms'] = (@($clicks | Sort-Object))[25]
  $ab['later_median_log_ms'] = (@($logged | Sort-Object))[25]
  # At rest, five minutes after the start: PecoFence, and the helper processes it started.
  $rest = 300 - ((Get-Date) - $t0).TotalSeconds
  if ($rest -gt 0) { Start-Sleep -Seconds ([int]$rest) }
  $kids = @(PfGroup $script:PfPid 'pecofence-watchdog.exe' | Where-Object { $_ -ne $script:PfPid })
  $ws = PrivateWs (@($script:PfPid) + $kids)
  $helper = 0; foreach ($k in $kids) { if ($ws[$k]) { $helper += $ws[$k] } }
  $ab['app_ws_mb'] = [math]::Round($ws[$script:PfPid] / 1MB, 1)
  $ab['helper_ws_mb'] = [math]::Round($helper / 1MB, 1)
  $ab['both_ws_mb'] = [math]::Round(($ws[$script:PfPid] + $helper) / 1MB, 1)
  $ab['app_commit_mb'] = [math]::Round((Get-Process -Id $script:PfPid).PrivateMemorySize64 / 1MB, 1)
  $ab['helper_processes'] = $kids.Count
  $ab['other_programs_modules_in_app'] = @((Get-Process -Id $script:PfPid).Modules | Where-Object { $_.FileName -notlike "$env:WINDIR\*" -and $_.FileName -notlike "$PfApp\*" }).Count
  $line = ($ab.Keys | ForEach-Object { "$_=$($ab[$_])" })
  $line | Set-Content "$PfShots\ab.txt" -Encoding ASCII
  Check 'B every number of the A/B is there' (@($ab.Values | Where-Object { $_ -lt 0 }).Count -eq 0 -and $ab.Count -eq 10) ($line -join ' ')
  PfQuit
}

if ($Part -match 'K' -or $Part -match 'L') {
  # File Explorer keeps Windows' menu object of the selected icon, and with it the helper
  # processes Windows starts for some entries (在终端中打开 of Windows Terminal runs in a
  # dllhost.exe); released, they end a few seconds later and the next menu waits for them
  # to start again.
  Case 'K the helper processes of an icon menu stay for the next one'
  New-Item -ItemType Directory -Force (Join-Path $PfDesk 'mw 文件夹') | Out-Null
  DeskFile 'mw 笔记.txt' | Out-Null
  PfStart
  Pf settings set featureTips false | Out-Null
  ClearFences | Out-Null
  Pf fence create --title MW --rect '200,200,300,200' | Out-Null
  Start-Sleep -Seconds 2
  Pf item move (Join-Path $PfDesk 'mw 文件夹') (Join-Path $PfDesk 'mw 笔记.txt') --to MW | Out-Null
  Pf fence set MW sort name | Out-Null
  $script:PfPid = (Get-Process pecofence | Select-Object -First 1).Id
  $null = PfWaitLog 'shell menu prewarmed|shell menu prewarm failed|shell menu not prewarmed' 60
  # No helper of an earlier menu is left: they end within some seconds.
  Start-Sleep -Seconds 12
  $hosts = @(Get-Process dllhost -ErrorAction SilentlyContinue | ForEach-Object { $_.Id })
  $w1 = MenuWait 'MW' 'mw 文件夹'
  $helpers = @($script:MenuHosts | Where-Object { $hosts -notcontains $_ })
  Start-Sleep -Seconds 8
  $alive = @($helpers | Where-Object { Get-Process -Id $_ -ErrorAction SilentlyContinue }).Count
  $w2 = MenuWait 'MW' 'mw 文件夹'
  # Right after it, for comparison: the helpers surely run.
  $w3 = MenuWait 'MW' 'mw 文件夹'
  Log "K folder menu: first $($w1.click) ms, 8 s later $($w2.click) ms, right after that $($w3.click) ms; helper processes started by the first: $($helpers.Count), still running before the second: $alive"
  if ($helpers.Count -eq 0) {
    Check 'K (Windows starts no helper process for a folder menu on this box: nothing to keep)' $true "first $($w1.click) ms, second $($w2.click) ms"
  } else {
    Check 'K the helper processes of the folder menu still run 8 s after it closed' ($alive -eq $helpers.Count) "started: $($helpers.Count), still running: $alive"
    Check 'K a right-click on the folder 8 s later is as quick as one right after it' ($w2.click -ge 0 -and $w3.click -ge 0 -and $w2.click -le $w3.click + 80) "8 s later: $($w2.click) ms; right after that: $($w3.click) ms; the first: $($w1.click) ms"
  }
  # The kept object holds no file: the icon's file and folder can be renamed and deleted by
  # another program while PecoFence keeps their menu.
  $null = MenuWait 'MW' 'mw 笔记'
  $f = Join-Path $PfDesk 'mw 笔记.txt'
  Rename-Item -LiteralPath $f 'mw 笔记 2.txt' -ErrorAction SilentlyContinue
  $fRenamed = Test-Path -LiteralPath (Join-Path $PfDesk 'mw 笔记 2.txt')
  Remove-Item -LiteralPath (Join-Path $PfDesk 'mw 笔记 2.txt') -Force -ErrorAction SilentlyContinue
  $fGone = -not (Test-Path -LiteralPath (Join-Path $PfDesk 'mw 笔记 2.txt')) -and -not (Test-Path -LiteralPath $f)
  $null = MenuWait 'MW' 'mw 文件夹'
  $d = Join-Path $PfDesk 'mw 文件夹'
  Rename-Item -LiteralPath $d 'mw 文件夹 2' -ErrorAction SilentlyContinue
  $dRenamed = Test-Path -LiteralPath (Join-Path $PfDesk 'mw 文件夹 2')
  Check 'K the file of a kept menu can be renamed and deleted from outside, its folder renamed' ($fRenamed -and $fGone -and $dRenamed) "file renamed=$fRenamed deleted=$fGone; folder renamed=$dRenamed"
  Start-Sleep -Seconds 2
  $mem = Get-Process -Id $script:PfPid
  Log "K memory with a kept menu: private $([int]($mem.PrivateMemorySize64 / 1MB)) MB, working set $([int]($mem.WorkingSet64 / 1MB)) MB, threads $($mem.Threads.Count)"

  if ($Part -match 'L') {
    # About six minutes: the object goes when no icon menu followed for five.
    Case 'L the kept menu object is released after five minutes'
    Start-Sleep -Seconds 3
    $hostsL = @(Get-Process dllhost -ErrorAction SilentlyContinue | ForEach-Object { $_.Id })
    $wl = MenuWait 'MW' 'mw 文件夹 2'
    # The helpers of this menu: those that were not there before the first folder menu.
    $helpersL = @($script:MenuHosts | Where-Object { $hosts -notcontains $_ })
    $line = PfWaitLog 'menu object of the last icon menu released' 400
    Check 'L the log says that the menu object was released' ([bool]$line) ("$line" -replace '^\S+\s+\S+\s+\S+\s+', '')
    $s = Num $line 's'
    Check 'L it was kept for five to six and a half minutes' ($s -ge 300 -and $s -le 390) "kept for $s s"
    Start-Sleep -Seconds 20
    $aliveL = @($helpersL | Where-Object { Get-Process -Id $_ -ErrorAction SilentlyContinue }).Count
    Check 'L the helper processes end after that' ($helpersL.Count -eq 0 -or $aliveL -eq 0) "helper processes of the kept menu: $($helpersL.Count), still running: $aliveL"
    Remove-Item -LiteralPath (Join-Path $PfDesk 'mw 文件夹 2') -Recurse -Force -ErrorAction SilentlyContinue
  } else {
    # PecoFence exits with a menu kept: the helper processes end with it.
    $null = MenuWait 'MW' 'mw 文件夹 2'
    $last = @($script:MenuHosts | Where-Object { $hosts -notcontains $_ })
    PfQuit
    Start-Sleep -Seconds 15
    $left = @($last | Where-Object { Get-Process -Id $_ -ErrorAction SilentlyContinue }).Count
    $shell = @(Get-Process pecofence-shell -ErrorAction SilentlyContinue).Count
    Check 'K after PecoFence has exited the helper processes end, and its own helper' ($left -eq 0 -and $shell -eq 0) "helper processes of the last menu: $($last.Count), still running 15 s after the exit: $left; pecofence-shell.exe left: $shell"
  }
  if (Get-Process pecofence -ErrorAction SilentlyContinue) { PfQuit }
  Remove-Item -LiteralPath (Join-Path $PfDesk 'mw 文件夹 2') -Recurse -Force -ErrorAction SilentlyContinue
}

Case 'cleanup'
Get-ChildItem -LiteralPath $PfDesk -Force -ErrorAction SilentlyContinue | Where-Object { $_.Name -like 'mw *' } | Remove-Item -Recurse -Force -ErrorAction SilentlyContinue
Check 'the test files are gone' (@(Get-ChildItem -LiteralPath $PfDesk -Force | Where-Object { $_.Name -like 'mw *' }).Count -eq 0) ''
