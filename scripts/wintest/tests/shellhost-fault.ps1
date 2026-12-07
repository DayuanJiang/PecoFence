# "PecoFence never closes": another program's shell extension that crashes, hangs, is slow or
# shows a window runs in the helper pecofence-shell.exe, and PecoFence stays. The test extension
# (tools/shellext-fault, built by build.sh into target/wintest-shellext) is registered for pf as
# a menu handler for files and folders and as a property sheet handler for files, and faults
# where the files beside its DLL say (fault.txt, popup.txt, drawn.txt, print.txt, msgbox.txt).
# calls.log beside the DLL names the process of every call: none may come from pecofence.exe.
#   run.sh --extra target/wintest-shellext scripts/wintest/tests/shellhost-fault.ps1
# Every cell starts PecoFence anew with files and a fence of its own.
#   E  a crash in each entry point: DllMain, DllGetClassObject, Initialize, QueryContextMenu,
#      GetCommandString, HandleMenuMsg (a submenu opens), InvokeCommand (an entry chosen by click
#      and by Enter). Each cell: PecoFence is the same process and answers, the menu comes with
#      its own entries (the submenu with one grey row; the entry runs once and nothing follows),
#      the log has the helper's CRASH line with the DLL's name, the menu does not wait for the
#      crash's dump (the helper says "crashing" first: 60 ms at most from the fault to the end
#      of PecoFence's wait) and the dump is written whole, and the next right-click has
#      Windows' entries again from a new helper
#   H  the same entry points never return: the menu comes with own entries 5 s after the click
#      (the submenu's grey row after 2 s), the hang watch ends nothing
#   W  a crash in QueryContextMenu by every way to a menu: a folder, a shortcut, two files, with
#      Shift, the Menu key, Shift+F10, a Peek search result, and the menu built at the start
#   T  three crashes in a row: one notice with the module's name, own entries from then on and
#      after a restart, 属性 by Alt+Enter still opens and loads nothing into pecofence.exe, the
#      tray entry brings Windows' entries back
#   C  commands: a program a Windows entry started outlives PecoFence (quit, and ended as Task
#      Manager ends it) and no helper is left; a command without a window leaves the arrow keys
#      with the fence; the helper ended while the menu is open: the chosen entry does not run and
#      a notice says so, and the same entry of the next menu runs once, in the new helper; a
#      message box of the extension, also during a Peek: the arrow keys are the fence's after
#      it; the menu's Cut is PecoFence's own: the file still pastes after the helper is gone
#   L  late and slow: a print to standard output; slow once (own entries after 5 s, Windows'
#      entries at the second right-click, no helper died); an answer after its limit does not
#      touch the next menu; a submenu whose rows come after it opened; an entry its handler
#      draws, with and without text
#   P  属性 in a process of its own: 300 files, the Recycle Bin, This PC (Settings opens), a
#      property sheet handler that crashes, and the keyboard back with the fence after a sheet
#   S  a big 发送到 › Compressed (zipped) folder job, then a crash in the next menu: the zip is
#      whole (needs 3 GB free)
#   V  PecoFence run elevated (a Hyper-V guest: run-hyperv.sh --elevated --var Part=V): the
#      helper is elevated, a menu and 属性 work
#   R  a right-click 0.3 s after a command of the menu helper (written by the app builder): after
#      创建快捷方式, three times, and after 属性 of two files the same helper builds the next menu
#      without a wait; after a command that left a window open (window.txt) the helper says
#      busy, is retired and a new one builds the menu, and it ends by itself when the window
#      is closed; while a command has not returned (msgbox.txt) the helper is not asked at all
# A UAC prompt from a Windows entry: tests/284-uac-prompt.ps1 (its way "a Windows entry of the
# menu"). A second monitor at another scale: by hand, with mon2.ps1.
# Parts: run.sh --var Part=E ... (default: EHWTCLPR). About 16 minutes in all.
$PfAllowLogErrors = $true
if (-not $Part) { $Part = 'EHWTCLPR' }
# Every part but P and V has menus that wait on purpose: for a helper an extension hangs or holds,
# up to the 5 s of a menu, or for the helper that takes the place of one that crashed (it starts
# and builds its first menu without a prewarm: 140 to 320 ms measured). The menu of the crash
# itself must not wait: the crash cells have their own check for that, at 60 ms.
# For the UI thread guard each of these menus is a marked stretch (PfStallBegin, PfStallEnd), from
# its right-click or key to its close: ShOpen takes the reason as its second argument and begins
# the stretch right before the click (part R, which clicks with RClickAt, begins it in front of
# that; a fault in a submenu begins it at the submenu), and the steps end it when the menu is
# closed: PecoFence writes the time the menu's command took then. Everything else is judged as
# in any job: the starts, the menus of a helper that is running and free (the one the tray entry
# starts among them), the chosen entries, the quits.
trap { PfTrap $_; continue }

$ExtDir = "$PfRun\ext"
$ExtClsid = '{7C0F1E5A-51B6-4E0C-9C55-70F5C0F3A167}'
# An elevated process does not read the user's COM classes (Windows leaves HKCU\Software\Classes\CLSID
# out above medium integrity): in an elevated job (part V, run-hyperv.sh --elevated) the class is
# registered for the machine, or the elevated helper never loads the extension.
$ExtCls = if (([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { 'HKLM' } else { 'HKCU' }
$ExtParents = @('HKCU\Software\Classes\*', 'HKCU\Software\Classes\Directory')
$ExtKeys = @(
  'HKCU\Software\Classes\*\shellex\ContextMenuHandlers\PfFaultTest',
  'HKCU\Software\Classes\Directory\shellex\ContextMenuHandlers\PfFaultTest',
  'HKCU\Software\Classes\*\shellex\PropertySheetHandlers\PfFaultTest')
$ShMarker = "$PfApp\config\windows-menu-off.marker"
$ShStamp = "$env:LOCALAPPDATA\PecoFence\icons-hidden.$PfInst.restarted"
$ShDir = 'C:\pf\sh-folder'
$script:ShN = 0
$script:ShInApp = 0
$Own = 'Cut ~ Ctrl\+X \| Copy ~ Ctrl\+C'

function RegHas($key) { & reg.exe query $key 2>$null | Out-Null; return ($LASTEXITCODE -eq 0) }
function ExtRegister() {
  New-Item -ItemType Directory -Force $ExtDir | Out-Null
  Copy-Item "$PfExtra\pf_shellext_fault.dll" $ExtDir -Force
  $script:ExtHad = @{}
  foreach ($k in $ExtParents) { $script:ExtHad[$k] = (RegHas $k) }
  & reg.exe add "$ExtCls\Software\Classes\CLSID\$ExtClsid" /ve /d 'PecoFence fault test' /f | Out-Null
  & reg.exe add "$ExtCls\Software\Classes\CLSID\$ExtClsid\InprocServer32" /ve /d "$ExtDir\pf_shellext_fault.dll" /f | Out-Null
  & reg.exe add "$ExtCls\Software\Classes\CLSID\$ExtClsid\InprocServer32" /v ThreadingModel /d Apartment /f | Out-Null
  foreach ($k in $ExtKeys) { & reg.exe add $k /ve /d $ExtClsid /f | Out-Null }
}
function ExtUnregister() {
  foreach ($k in $ExtKeys) { & reg.exe delete $k /f 2>$null | Out-Null }
  & reg.exe delete "$ExtCls\Software\Classes\CLSID\$ExtClsid" /f 2>$null | Out-Null
  foreach ($k in $ExtParents) { if ($script:ExtHad -and -not $script:ExtHad[$k]) { & reg.exe delete $k /f 2>$null | Out-Null } }
  return @(@($ExtKeys) + @("$ExtCls\Software\Classes\CLSID\$ExtClsid") | Where-Object { RegHas $_ }).Count
}
# A switch file beside the DLL; no text: the switch is off.
function ExtSet($file, $text = '') { if ($text) { Set-Content "$ExtDir\$file" $text -Encoding ASCII } else { Remove-Item "$ExtDir\$file" -ErrorAction SilentlyContinue } }
function ExtLines($regex) { if (Test-Path "$ExtDir\calls.log") { return @(Get-Content "$ExtDir\calls.log" | Where-Object { $_ -match $regex }) }; return @() }
# The calls so far are forgotten; those that came from pecofence.exe itself are counted first.
function ExtForget() {
  $script:ShInApp += @(ExtLines 'host=pecofence\.exe').Count
  if (Test-Path "$ExtDir\calls.log") { New-Item -ItemType Directory -Force "$PfRun\logs" | Out-Null; Get-Content "$ExtDir\calls.log" | Add-Content "$PfRun\logs\ext-calls.log" }
  Remove-Item "$ExtDir\calls.log" -ErrorAction SilentlyContinue
}
# The helper processes that called the extension since ExtForget (process ids, in order).
function ExtPids($regex = 'QueryContextMenu') { return @(ExtLines $regex | ForEach-Object { if ($_ -match 'host=(\S+) pid=(\d+)') { "$($Matches[1]):$($Matches[2])" } } | Select-Object -Unique) }
function ShLog($regex) { return (@(Get-Content (PfLogPath) -Encoding UTF8 -ErrorAction SilentlyContinue | Where-Object { $_ -match $regex }) | Select-Object -Last 1) }
function ShSame() { $p = Get-Process pecofence -ErrorAction SilentlyContinue | Select-Object -First 1; return [bool]($p -and $p.Id -eq $script:ShPid) }
# PecoFence's entries alone (an icon's menu and Peek's): its own Cut, Copy and Properties, and none of Windows'.
function ShOwn($texts) { return ($texts -match $Own -and $texts -match 'Properties' -and $texts -notmatch 'PF fault test|PF popup test|Send to') }
# Windows' part is there: the extension's row, Send to, and a Cut and a Copy (Windows' rows, which choose PecoFence's own commands).
function ShWhole($texts) { return ($texts -match 'PF (fault|popup|drawn) test' -and $texts -match 'Send to' -and $texts -match '\bCut\b' -and $texts -match '\bCopy\b') }
# Fresh data: PecoFence and its helpers gone, the marker and the files of the cell before gone,
# a new fence "Sh" with two files, a folder and a shortcut; then the menu built unseen after
# the start is waited for (the extension is called for it; never on a build without the helper).
function ShStart([string]$Arm = '', [string[]]$More = @()) {
  if (PfAlive) { PfQuit }
  Get-Process pecofence, pecofence-watchdog, pecofence-shell -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  Start-Sleep -Milliseconds 500
  if (-not [W]::IconsVisible()) { [W]::ToggleIcons(); Start-Sleep -Seconds 1 }
  Remove-Item $ShMarker, $ShStamp, "$env:LOCALAPPDATA\PecoFence\crash-*.dmp" -ErrorAction SilentlyContinue
  Get-ChildItem -LiteralPath $PfDesk -Force -ErrorAction SilentlyContinue | Where-Object { $_.Name -like 'sh *' } | Remove-Item -Recurse -Force -ErrorAction SilentlyContinue
  ExtForget
  foreach ($f in 'fault.txt', 'popup.txt', 'drawn.txt', 'print.txt', 'msgbox.txt', 'window.txt') { ExtSet $f }
  ExtSet 'fault.txt' $Arm
  $script:ShN++
  $n = $script:ShN
  $script:ShNames = @("sh $n a 报告.txt", "sh $n b 预算.txt", "sh $n c 资料夹", "sh $n d notepad.lnk") + $More
  foreach ($f in @($script:ShNames[0], $script:ShNames[1]) + $More) { DeskFile $f | Out-Null }
  New-Item -ItemType Directory -Force (Join-Path $PfDesk $script:ShNames[2]) | Out-Null
  DeskLink $script:ShNames[3] | Out-Null
  PfStart
  # A build without the helper starts with Windows' entries off after a crash in a menu: on again.
  if (Test-Path $ShMarker) { PfQuit; Remove-Item $ShMarker; PfStart }
  Pf settings set featureTips false | Out-Null
  ClearFences | Out-Null
  Pf fence create --title 'Sh' --rect '300,200,560,170' | Out-Null
  Pf item move @($script:ShNames | ForEach-Object { Join-Path $PfDesk $_ }) --to 'Sh' | Out-Null
  Pf fence set 'Sh' sort name | Out-Null
  for ($i = 0; $i -lt 25 -and @(ExtLines 'QueryContextMenu|faulting now|hanging now').Count -eq 0; $i++) { Start-Sleep -Milliseconds 200 }
  Start-Sleep -Milliseconds 800
  $script:ShPid = (Get-Process pecofence -ErrorAction SilentlyContinue | Select-Object -First 1).Id
  Log "cell ${n}: pecofence $($script:ShPid); helpers $((Get-Process pecofence-shell -ErrorAction SilentlyContinue | ForEach-Object Id) -join ','); calls at the start: $((ExtPids '.') -join ' ')"
}
# Opens the icon menu the $way way; $script:ShMs: milliseconds from the click or key to the menu.
# $stall: this menu waits on purpose, and that is why: the UI thread guard's stretch begins right
# before the click or key (what comes before it, a click that selects, Peek and its search, is
# judged), and the caller ends it with PfStallEnd when the menu is closed.
function ShOpen($way = 'file', $stall = '') {
  CloseMenus
  $name = switch ($way) { 'folder' { $script:ShNames[2] } 'shortcut' { $script:ShNames[3] } 'second' { $script:ShNames[1] } default { $script:ShNames[0] } }
  $p = ShPt $name
  if ($way -in 'two', 'menukey', 'shiftf10') { [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 400 }
  if ($way -eq 'two') { $q = ShPt $script:ShNames[1]; [G]::KeyDown(0x11); [G]::Click($q[0], $q[1]); [G]::KeyUp(0x11); Start-Sleep -Milliseconds 300; $p = $q }
  if ($way -eq 'peek') {
    PeekKey; Start-Sleep -Milliseconds 800
    [G]::Type("sh $($script:ShN) a"); Start-Sleep -Milliseconds 1600
    $b = Rect ([G]::FindWindowW('PecoFence.PeekSearch', [NullString]::Value))
    # The first result row: under the box, the type tabs and the group heading.
    $p = @(($b.L + 200), ($b.T + 144))
  }
  if ($stall) { PfStallBegin $stall }
  $sw = [Diagnostics.Stopwatch]::StartNew()
  switch ($way) {
    'shift' { [G]::KeyDown(0x10); [G]::RClick($p[0], $p[1]); [G]::KeyUp(0x10) }
    'menukey' { [G]::Press(0x5D) }
    'shiftf10' { Chord 0x10 0x79 }
    default { [G]::RClick($p[0], $p[1]) }
  }
  $m = MenuWin 9
  $script:ShMs = [int]$sw.ElapsedMilliseconds
  if ($m -ne [IntPtr]::Zero) { Start-Sleep -Milliseconds 400 }
  return $m
}
# Where an item of "Sh" is (the fence shows names without their extension).
function ShPt($file) { $p = ItemPt 'Sh' ($file -replace '\.(txt|lnk|cmd)$', ''); if (-not $p) { $p = ItemPt 'Sh' $file }; return $p }
function ShTexts($m) { $t = if ($m -ne [IntPtr]::Zero) { MenuTexts $m } else { 'no menu' }; Log "menu: $t"; return $t }
# Closes the menu and a Peek with its search.
function ShClose() {
  CloseMenus
  for ($i = 0; $i -lt 3 -and [G]::IsWindowVisible([G]::FindWindowW('PecoFence.PeekDimmer', [NullString]::Value)); $i++) { [G]::Press(0x1B); Start-Sleep -Milliseconds 400 }
}
# Clicks a row of the open menu and returns the submenu it opens (zero: none within 4 s).
function ShSub($m, $regex) {
  $p = MenuPoint $m $regex
  if (-not $p) { return [IntPtr]::Zero }
  $sw = [Diagnostics.Stopwatch]::StartNew()
  [G]::Click($p[0], $p[1])
  for ($i = 0; $i -lt 40; $i++) {
    $s = @([W]::Tops('#32768') | Where-Object { $_ -ne $m }) | Select-Object -First 1
    if ($s) { $script:ShMs = [int]$sw.ElapsedMilliseconds; Start-Sleep -Milliseconds 300; return $s }
    Start-Sleep -Milliseconds 100
  }
  return [IntPtr]::Zero
}
# Right arrow and Delete after a command: the fence has the keyboard when the second file goes.
function ShKeys() {
  [G]::Press(0x27); Start-Sleep -Milliseconds 400; [G]::Press(0x2E)
  $a = Join-Path $PfDesk $script:ShNames[0]; $b = Join-Path $PfDesk $script:ShNames[1]
  for ($i = 0; $i -lt 25 -and (Test-Path -LiteralPath $b); $i++) { Start-Sleep -Milliseconds 200 }
  return ((Test-Path -LiteralPath $a) -and -not (Test-Path -LiteralPath $b))
}

# One cell: the extension faults in $entry ($kind: crash or hang) while a menu comes the $way way.
function Cell($entry, $kind, $way = 'file') {
  trap { PfTrap $_; continue }
  $label = "$entry $kind, $way"
  $arm = if ($kind -eq 'hang') { "$entry hang" } else { $entry }
  # DllMain runs when the DLL is loaded, which the menu built at the start does first.
  $early = $entry -eq 'DllMain' -or $way -eq 'start'
  ShStart $(if ($early) { $arm } else { '' })
  if (-not $early) { ExtForget; if ($entry -eq 'HandleMenuMsg') { ExtSet 'popup.txt' '3' }; ExtSet 'fault.txt' $arm }
  $texts = 'no menu asked'; $sub = ''; $ms = 0; $subMs = 0
  # The menu of the fault waits for the helper on purpose: until the helper says that it crashes
  # (a new helper has to start first when the one of the start crashed in DllMain), or the 5 s of
  # a menu when it hangs. HandleMenuMsg faults when the submenu opens: its menu is built as any
  # other, and the stretch begins at the submenu (2 s when it hangs). InvokeCommand faults in the
  # chosen entry, after a menu that the helper built as any other: nothing waits for that, and no
  # stretch is marked.
  $stall = if ($entry -in 'InvokeCommand', 'HandleMenuMsg') { '' } else { "$($label): the menu waits for the shell helper in which the test extension $(if ($kind -eq 'hang') { 'hangs: the 5 s of a menu' } else { 'crashes' })" }
  $subStall = "$($label): the submenu waits for the shell helper in which the test extension $(if ($kind -eq 'hang') { 'hangs: the 2 s of a submenu' } else { 'crashes' })"
  if ($way -ne 'start') {
    $m = ShOpen $way $stall; $texts = ShTexts $m; $ms = $script:ShMs
    if ($entry -eq 'HandleMenuMsg' -and $texts -match 'PF popup test') { PfStallBegin $subStall; $s = ShSub $m '^PF popup test'; $subMs = $script:ShMs; $sub = if ($s -ne [IntPtr]::Zero) { MenuTexts $s } else { 'no submenu' } }
    if ($entry -eq 'InvokeCommand' -and $texts -match 'PF fault test') {
      $p = MenuPoint $m '^PF fault test'
      if ($way -eq 'enter') { [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 400; [G]::Press(0x0D) } else { [G]::Click($p[0], $p[1]) }
      Start-Sleep -Seconds 2
    }
    ShClose
    PfStallEnd
  }
  $fence = @(ProcTops 'PecoFence.Fence' 'pecofence') | Select-Object -First 1
  $ping = if ($fence) { [Th]::MaxPing($fence, 300) } else { -1 }
  $fault = @(ExtLines 'faulting now|hanging now') | Select-Object -Last 1
  $where = if ($fault -match 'host=(\S+) pid=(\d+)') { $Matches[1] } else { 'never called' }
  $helper = if ($where -ne 'never called') { [int]$Matches[2] } else { 0 }
  # A helper that crashes says so at once and ends when its dump is written: that end is waited for.
  if ($kind -eq 'crash' -and $entry -ne 'DllMain') { for ($i = 0; $i -lt 40 -and $helper -and (Get-Process -Id $helper -ErrorAction SilentlyContinue); $i++) { Start-Sleep -Milliseconds 200 } }
  $died = [bool]($helper -and -not (Get-Process -Id $helper -ErrorAction SilentlyContinue))
  $crash = ShLog 'CRASH \('
  $ran = @(ExtLines ' InvokeCommand command').Count
  $hangs = @(PfLogAll | Where-Object { $_ -match 'HANG: ending' }).Count
  # What the menu must be: Windows' entries when the fault comes later than the build (a
  # choice, a submenu) or when Windows itself caught the fault and left the extension out.
  $caught = $kind -eq 'crash' -and -not $died -and $texts -match 'Send to' -and $texts -notmatch 'PF fault test'
  $shown = switch ($entry) {
    'InvokeCommand' { $texts -match 'PF fault test' -and $ran -eq 1 }
    'HandleMenuMsg' { (ShOwn $texts) -or ($sub -match '^[^|]*\(off\)$' -and ($kind -eq 'crash' -or ($subMs -ge 1500 -and $subMs -le 2900))) }
    default { $way -eq 'start' -or (ShOwn $texts) -or $caught }
  }
  $timed = if ($kind -eq 'hang' -and $entry -notin 'InvokeCommand', 'HandleMenuMsg') { $ms -ge 4500 -and $ms -le 5800 } else { $ms -le 5500 }
  $logged = if ($kind -eq 'hang') { -not $died -and $hangs -eq 0 } else { -not $died -or ($crash -match 'pf_shellext_fault') }
  Check "$($label): PecoFence stays, the fault is the helper's, the menu comes with what is left" ((ShSame) -and $ping -ge 0 -and $ping -lt 500 -and $where -eq 'pecofence-shell.exe' -and $shown -and $timed -and $logged) "same process=$(ShSame); fence answers in $ping ms; the fault was in $where (process $helper, ended=$died); crash line: $(if ($crash -match '(code=.*?) dump=') { $Matches[1] } else { 'none' }); hang watch endings: $hangs; command ran $ran times; submenu after $subMs ms: $sub; menu after $ms ms: $texts"
  if ($kind -eq 'crash' -and $died) {
    # The helper says "crashing" on the pipe before it writes its dump, and PecoFence shows the menu
    # at once: from the extension's fault to the end of PecoFence's wait (its log line) it is a few
    # milliseconds. A build that waits for the helper's end took 0.1 to 1.7 s, the dump's time.
    $gone = ShLog 'item menu: without the Windows part'
    $wait = if ($gone -and $fault -match '^ms=(\d+)') { [int](((LogTime $gone) - [DateTime]::new(1970, 1, 1, 0, 0, 0, [DateTimeKind]::Utc)).TotalMilliseconds - [double]$Matches[1]) } else { -1 }
    $menuWaits = $entry -notin 'InvokeCommand', 'HandleMenuMsg' -and $way -ne 'start'
    $dumps = @(Get-ChildItem "$env:LOCALAPPDATA\PecoFence\crash-shell-*.dmp" -ErrorAction SilentlyContinue)
    $whole = @($dumps | Where-Object { $_.Length -gt 0 -and [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($_.FullName), 0, 4) -eq 'MDMP' }).Count
    Check "$($label): no menu waits for the crash's dump, and the dump is written whole" ((-not $menuWaits -or ($wait -ge 0 -and $wait -le 60)) -and $dumps.Count -ge 1 -and $whole -eq $dumps.Count) "from the fault to the end of the menu's wait: $(if ($menuWaits) { "$wait ms (60 at most)" } else { 'no menu waits in this cell' }); dumps: $(($dumps | ForEach-Object { "$($_.Name) $($_.Length) bytes" }) -join ', '), with a minidump's first bytes: $whole; log: $(if ($gone -match '(item menu: without.*)$') { $Matches[1] })"
  }
  ExtSet 'fault.txt'; ExtSet 'popup.txt'; ExtForget
  # The helper of the fault has ended, hangs or is inside its entry: a new one starts for this
  # click and builds its first menu without a prewarm, and the menu waits for that.
  $m = ShOpen 'file' "$($label): the next menu waits for a new shell helper, which starts for this click and builds its first menu without a prewarm (140 to 320 ms measured)"; $next = ShTexts $m; ShClose
  PfStallEnd
  $now = @(ExtPids) | Select-Object -Last 1
  $new = [bool]($now -and $now -ne "pecofence-shell.exe:$helper") -or ($kind -eq 'crash' -and -not $died)
  Check "$($label): the next right-click has Windows' entries again, from a new helper" ((ShSame) -and (ShWhole $next) -and $now -like 'pecofence-shell.exe:*' -and $new -and $ran -le 1) "same process=$(ShSame); built by $now (the fault was in helper $helper); menu: $next"
}

Case 'setup'
CloseWindows
$dll = Test-Path "$PfExtra\pf_shellext_fault.dll"
Check 'the test extension and the helper are on the box' ($dll -and (Test-Path "$PfBin\pecofence-shell.exe")) 'C:\pf\extra\pf_shellext_fault.dll: run.sh --extra target/wintest-shellext; C:\pf\bin\pecofence-shell.exe: build.sh'
if ($dll) { ExtRegister }

if ($dll -and $Part -match 'E') {
  Case 'E a crash in every entry point'
  foreach ($e in 'DllMain', 'DllGetClassObject', 'Initialize', 'QueryContextMenu', 'GetCommandString') { Cell $e 'crash' }
  Cell 'HandleMenuMsg' 'crash' 'submenu'
  Cell 'InvokeCommand' 'crash' 'click'
  Cell 'InvokeCommand' 'crash' 'enter'
}

if ($dll -and $Part -match 'H') {
  Case 'H every entry point never returns'
  foreach ($e in 'DllMain', 'DllGetClassObject', 'Initialize', 'QueryContextMenu', 'GetCommandString') { Cell $e 'hang' }
  Cell 'HandleMenuMsg' 'hang' 'submenu'
  Cell 'InvokeCommand' 'hang' 'click'
  # A limit is its length, by the program's own lines: the 5 s of a menu whose helper hangs and
  # the 2 s of a submenu. (Every time-out of the wait was followed by a second wait of the same
  # length, a step of 0.1 s: the 5 s took 5.06 to 5.12 s and the 2 s 2.05 to 2.1 s; they take
  # 5.01 to 5.02 s and 2.01 s.)
  # Read from the program's own log alone: the shareable log has every line once more, and two
  # menus that took the same milliseconds are two menus (2026-12-07: 5003, 5006, 5006, 5010 were
  # counted as three when the values were made unique).
  $all = @(PfLogFiles | Where-Object { $_.Name -notlike '*.share*' } | ForEach-Object { Get-Content $_.FullName -Encoding UTF8 })
  $menus = @($all | ForEach-Object { if ($_ -match ': item menu built .* ms=(\d+) .*reason=Some\(Late\)') { [int]$Matches[1] } } | Sort-Object)
  $subs = @($all | ForEach-Object { if ($_ -match ': item menu: a submenu of Windows'' part opens sub=\d+ answered=false rows=\d+ ms=([\d.]+)') { [double]$Matches[1] } } | Sort-Object)
  Check 'H a limit is its length: the menus that waited for a hung helper took 5.00 to 5.04 s, the submenu 2.00 to 2.04 s' ($menus.Count -ge 4 -and $menus[0] -ge 5000 -and $menus[-1] -le 5040 -and $subs.Count -ge 1 -and $subs[0] -ge 2000 -and $subs[-1] -le 2040) "menus without Windows' part for a late helper, ms: $($menus -join ', '); submenus without an answer, ms: $($subs -join ', ')"
}

if ($dll -and $Part -match 'W') {
  Case 'W a crash by every way to a menu'
  foreach ($w in 'folder', 'shortcut', 'two', 'shift', 'menukey', 'shiftf10', 'peek', 'start') { Cell 'QueryContextMenu' 'crash' $w }
}

if ($dll -and $Part -match 'T') {
  Case 'T three crashes in a row'
  ShStart
  ExtForget; ExtSet 'fault.txt' 'QueryContextMenu'
  # Each of the three menus waits for the helper that crashes in it; the second and the third are
  # built by a new helper, which starts for the click and has no prewarm.
  $stall = 'three crashes in a row: the menu waits for the shell helper in which the test extension crashes, the second and third time a new helper that starts for the click'
  $seen = @(); foreach ($k in 1..3) { $seen += ShTexts (ShOpen 'file' $stall); ShClose; PfStallEnd; Start-Sleep -Milliseconds 800 }
  $toast = ToastOcr 'pf_shellext_fault' 8
  $marker = if (Test-Path $ShMarker) { "$(Get-Content $ShMarker -Raw)" } else { 'no marker' }
  Check 'T three crashes: PecoFence stays, every menu has its own entries, the notice and the marker name the module' ((ShSame) -and @($seen | Where-Object { ShOwn $_ }).Count -eq 3 -and $toast -match 'pf_shellext_fault' -and $marker -match 'pf_shellext_fault') "same process=$(ShSame); helpers that faulted: $((ExtPids 'faulting now') -join ' '); marker: $marker; notice: $toast; menus: $($seen -join ' || ')"
  ExtForget
  $texts = ShTexts (ShOpen 'file'); ShClose
  Check 'T from then on the menu has its own entries and no helper is asked' ((ShOwn $texts) -and @(ExtLines '.').Count -eq 0) "calls: $((ExtPids '.') -join ' '); menu: $texts"
  # 属性 does not depend on the menu helper: Alt+Enter, the extension still set to fault.
  $p = ShPt $script:ShNames[0]; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 400
  Chord 0x12 0x0D
  $sheet = $null; for ($i = 0; $i -lt 40 -and -not $sheet; $i++) { Start-Sleep -Milliseconds 200; $sheet = @(ProcTops '#32770' 'pecofence-shell' | Where-Object { [W]::Title($_) -match 'Properties' }) | Select-Object -First 1 }
  $mods = @((Get-Process -Id $script:ShPid).Modules | ForEach-Object { $_.FileName } | Where-Object { $_ -notlike "$env:WINDIR\*" -and $_ -notlike "$PfApp\*" })
  Check 'T after three deaths Alt+Enter opens 属性 in a process of its own, and no other program''s module is in pecofence.exe' ((ShSame) -and $sheet -and $mods.Count -eq 0) "sheet: $(if ($sheet) { [W]::Info($sheet) } else { 'none' }); modules of pecofence.exe outside Windows and its own folder: $($mods -join ', ')"
  if ($sheet) { [W]::PostMessageW($sheet, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null }
  PfQuit; PfStart; Start-Sleep -Seconds 4
  ExtForget
  $texts = ShTexts (ShOpen 'file'); ShClose
  Check 'T after a restart the menu still has its own entries only' ((ShOwn $texts) -and @(ExtLines '.').Count -eq 0 -and (Test-Path $ShMarker)) "marker there=$(Test-Path $ShMarker); calls: $((ExtPids '.') -join ' '); menu: $texts"
  ExtSet 'fault.txt'
  ClearPfNotices; Start-Sleep -Milliseconds 1500; $picked = TrayPick 'Turn Windows entries'   # first the notice goes: it stands over the tray's hidden icons
  Start-Sleep -Milliseconds 800
  $texts = ShTexts (ShOpen 'file'); ShClose
  Check 'T the tray entry brings Windows'' entries back' ($picked -and -not (Test-Path $ShMarker) -and (ShWhole $texts)) "picked: $picked; marker there=$(Test-Path $ShMarker); built by $((ExtPids) -join ' '); menu: $texts"
}

if ($dll -and $Part -match 'C') {
  Case 'C commands that run in the helper'
  # A Windows entry that starts a program: Edit of a batch file opens Notepad.
  foreach ($how in 'quit', 'ended as Task Manager ends it') {
    ShStart '' @("sh $($script:ShN + 1) e 脚本.cmd")
    $p = ShPt $script:ShNames[4]; [G]::RClick($p[0], $p[1]); $m = MenuWin 9; $texts = ShTexts $m
    $picked = MenuPick '^Edit$' $m
    $np = $null; for ($i = 0; $i -lt 40 -and -not $np; $i++) { Start-Sleep -Milliseconds 200; $np = Get-Process notepad -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowTitle -like 'sh *' } | Select-Object -First 1 }
    if ($how -eq 'quit') { PfQuit } else { [Th]::Terminate($script:ShPid, 1) | Out-Null }
    Start-Sleep -Seconds 3
    $alive = [bool]($np -and -not $np.HasExited)
    $left = @(Get-Process pecofence-shell -ErrorAction SilentlyContinue).Count
    Check "C a program started from a Windows entry is still running after PecoFence $how, and no helper is left" ($picked -and $alive -and $left -eq 0 -and -not (PfAlive)) "picked: $picked; Notepad '$(if ($np) { $np.MainWindowTitle })' running=$alive; pecofence-shell processes left: $left; menu: $texts"
    Get-Process notepad -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowTitle -like 'sh *' } | Stop-Process -Force -ErrorAction SilentlyContinue
  }
  ShStart
  ExtForget
  $m = ShOpen 'file'; $picked = MenuPick '^PF fault test' $m; Start-Sleep -Milliseconds 1200
  $keys = ShKeys
  Check 'C a command that opens no window leaves the arrow keys with the fence' ($picked -and $keys -and @(ExtLines ' InvokeCommand command').Count -eq 1) "picked: $picked; Right and Delete took the second file=$keys; command ran $(@(ExtLines ' InvokeCommand command').Count) times in $((ExtPids ' InvokeCommand command') -join ' '); foreground $(Fg)"
  # The helper is ended while its menu is open.
  ShStart
  ExtForget
  $m = ShOpen 'file'; $texts = ShTexts $m; $first = @(ExtPids) | Select-Object -Last 1
  Get-Process pecofence-shell -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  Start-Sleep -Milliseconds 600
  $picked = MenuPick '^PF fault test' $m
  $toast = ToastOcr 'again' 6
  $said = ShLog 'did not run|not run|nothing runs'
  Check 'C the helper ended while the menu is open: the chosen entry does not run, and a notice and the log say so' ((ShSame) -and $picked -and @(ExtLines ' InvokeCommand').Count -eq 0 -and $toast -match 'again' -and $said) "same process=$(ShSame); menu was built by $first; command ran $(@(ExtLines ' InvokeCommand').Count) times; notice: $toast; log: $(if ($said -match '\s(\S+: .*)$') { $Matches[1] })"
  ExtForget
  # No helper is left: a new one starts for this click and builds its first menu without a prewarm.
  $m = ShOpen 'second' 'the menu waits for a new shell helper, which starts for this click and builds its first menu without a prewarm: the steps ended the one before'; $picked = MenuPick '^PF fault test' $m
  PfStallEnd
  Start-Sleep -Milliseconds 1500
  $ran = @(ExtPids ' InvokeCommand command')
  Check 'C the same entry of the next menu runs once, in the new helper' ($picked -and @(ExtLines ' InvokeCommand command').Count -eq 1 -and $ran.Count -eq 1 -and $ran[0] -ne $first -and $ran[0] -like 'pecofence-shell.exe:*') "first menu by $first; command ran $(@(ExtLines ' InvokeCommand command').Count) times in $($ran -join ' ')"
  # A message box the extension shows in InvokeCommand, on the desktop and during a Peek.
  foreach ($peek in $false, $true) {
    ShStart
    ExtSet 'msgbox.txt' '1'
    if ($peek) { PeekKey; Start-Sleep -Milliseconds 900 }
    $m = ShOpen 'file'; $picked = MenuPick '^PF fault test' $m
    $box = $null; for ($i = 0; $i -lt 30 -and -not $box; $i++) { Start-Sleep -Milliseconds 200; $box = @([W]::Tops('#32770') | Where-Object { [W]::Title($_) -eq 'PF fault test' }) | Select-Object -First 1 }
    $front = [bool]($box -and [L]::GetForegroundWindow() -eq $box)
    $owner = if ($box) { [W]::ProcOf($box) } else { 'no box' }
    if ($front) { [G]::Press(0x0D) } elseif ($box) { [W]::PostMessageW($box, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null }
    Start-Sleep -Milliseconds 1000
    $peeking = [G]::IsWindowVisible([G]::FindWindowW('PecoFence.PeekDimmer', [NullString]::Value))
    $keys = ShKeys
    Check "C a message box of the extension$(if ($peek) { ' during a Peek' }): it is in front, and after it the arrow keys are the fence's" ($picked -and $front -and $owner -eq 'pecofence-shell' -and $keys -and (-not $peek -or $peeking)) "box of $owner, in front=$front; Right and Delete took the second file=$keys; Peek still on=$peeking; foreground $(Fg)"
    ShClose
  }
  # Cut is PecoFence's own entry: the clipboard does not live in the helper.
  ShStart
  [Windows.Forms.Clipboard]::Clear()
  $m = ShOpen 'file'; $picked = MenuPick '^Cut' $m; Start-Sleep -Milliseconds 800
  Get-Process pecofence-shell -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  Start-Sleep -Milliseconds 500
  $clip = "$((ClipFiles | ForEach-Object { Split-Path $_ -Leaf }) -join ' | ') effect=$(ClipEffect)"
  New-Item -ItemType Directory -Force $ShDir | Out-Null
  $had = @([W]::Tops('CabinetWClass'))
  Start-Process explorer.exe $ShDir
  $fw = $null; for ($k = 0; $k -lt 30 -and -not $fw; $k++) { Start-Sleep -Milliseconds 300; $fw = @([W]::Tops('CabinetWClass') | Where-Object { $had -notcontains $_ }) | Select-Object -First 1 }
  # The window stands clear of the corner where Windows shows its notices. Half a minute after the
  # notice of the case above ("This entry did not run") a click at 1320,700, in the window as it
  # stood there, made Windows' notice window the foreground window and the notice was on screen
  # again, so the paste went nowhere (2026-12-08: 9 of 13 runs, on builds that had passed before).
  # Away from the corner: 4 of 4, with no notice window to be seen at the paste.
  if ($fw) { [L]::MoveWindow($fw, 140, 430, 640, 400, $true) | Out-Null }
  Start-Sleep -Seconds 2
  $toast = @([W]::Tops('Windows.UI.Core.CoreWindow') | Where-Object { [G]::IsWindowVisible($_) -and [W]::Title($_) -eq 'New notification' }).Count
  [G]::Click(580, 710); Start-Sleep -Milliseconds 500
  Log "Cut: a notice of Windows on screen at the paste: $toast; foreground before the paste: $(Fg)"
  Chord 0x11 0x56
  $moved = $false
  for ($i = 0; $i -lt 40 -and -not $moved; $i++) { Start-Sleep -Milliseconds 200; $moved = (Test-Path -LiteralPath (Join-Path $ShDir $script:ShNames[0])) -and -not (Test-Path -LiteralPath (Join-Path $PfDesk $script:ShNames[0])) }
  Check 'C the menu''s Cut is PecoFence''s own: with the helper ended, a paste in Explorer moves the file' ($picked -and $clip -eq "$($script:ShNames[0]) effect=2" -and $moved -and (ShSame)) "picked: $picked; clipboard: $clip; moved=$moved"
  CloseWindows
  Remove-Item -LiteralPath $ShDir -Recurse -Force -ErrorAction SilentlyContinue
}

if ($dll -and $Part -match 'L') {
  Case 'L late and slow extensions'
  ShStart
  ExtForget; ExtSet 'print.txt' '1'
  $texts = ShTexts (ShOpen 'file'); ShClose
  $printed = @(ExtLines 'printed to standard output') | Select-Object -Last 1
  $skipped = ShLog 'PF print test|no line of the helper|skipped'
  ExtSet 'print.txt'
  $next = ShTexts (ShOpen 'second'); ShClose
  Check 'L an extension that prints to standard output: the menu is whole, and the next one too' ((ShSame) -and (ShWhole $texts) -and (ShWhole $next) -and $printed -match 'pecofence-shell\.exe') "the print: $(if ($printed -match '(host=.*)$') { $Matches[1] }); log: $(if ($skipped -match '\s(\S+: .*)$') { $Matches[1] } else { 'no line about skipped bytes' }); menu: $texts"
  # Slow once: the first menu comes without Windows' entries after its 5 s, the helper is kept.
  ShStart
  ExtForget; ExtSet 'fault.txt' 'QueryContextMenu slow-once 6000'
  $texts = ShTexts (ShOpen 'file' 'slow once: the menu waits its 5 s for the shell helper, in which the test extension takes 6 s'); $ms = $script:ShMs; ShClose
  PfStallEnd
  Start-Sleep -Milliseconds 2500
  $next = ShTexts (ShOpen 'file'); $ms2 = $script:ShMs; ShClose
  $by = @(ExtPids)
  $alive = [bool]($by.Count -eq 1 -and (Get-Process -Id ([int]($by[0] -split ':')[1]) -ErrorAction SilentlyContinue))
  Check 'L slow once: own entries after 5 s, Windows'' entries at the second right-click, and no helper died' ((ShSame) -and (ShOwn $texts) -and $ms -ge 4500 -and $ms -le 5800 -and (ShWhole $next) -and $alive -and -not (ShLog 'CRASH \(')) "first menu after $ms ms: $texts; second after $ms2 ms: $next; built by $($by -join ' '), still running=$alive"
  # An answer that comes after its limit: the menu of another item is up by then.
  ShStart
  ExtForget; ExtSet 'fault.txt' 'QueryContextMenu slow 7000'
  $texts = ShTexts (ShOpen 'file' 'an answer after its limit: the menu waits its 5 s for the shell helper, in which the test extension takes 7 s'); ExtSet 'fault.txt'; ShClose
  PfStallEnd
  # The helper is still at its late answer and is retired at this click: a new one starts and
  # builds the folder's menu without a prewarm. The stretch lasts while the menu stays open:
  # PecoFence writes the time the menu's command took when the menu is closed.
  $m = ShOpen 'folder' 'the folder''s menu waits for a new shell helper, which starts for this click and builds its first menu without a prewarm: the one before is still at its late answer'; $t1 = ShTexts $m
  Start-Sleep -Seconds 3
  $t2 = ShTexts $m; ShClose
  PfStallEnd
  $by = @(ExtPids)
  Check 'L an answer after its limit does not touch the next menu' ((ShSame) -and (ShOwn $texts) -and (ShWhole $t1) -and $t1 -eq $t2 -and $by.Count -eq 2) "late menu: $texts; built by $($by -join ' '); the folder's menu: $t1; 3 s later: $t2; log: $(if ((ShLog 'dropped|late') -match '\s(\S+: .*)$') { $Matches[1] })"
  # A submenu that has no row when it opens and gets five in the next half second.
  ShStart
  ExtForget; ExtSet 'popup.txt' '5 late'
  $m = ShOpen 'file'; $texts = ShTexts $m
  $s = ShSub $m '^PF popup test'
  Start-Sleep -Milliseconds 1200
  $rows = if ($s -ne [IntPtr]::Zero) { MenuTexts $s } else { 'no submenu' }
  $picked = MenuPick '^PF popup entry 3$' $s; Start-Sleep -Milliseconds 1200
  $ran = @(ExtLines ' InvokeCommand command 2$').Count
  Check 'L a submenu whose rows come after it opened shows the five, and its third entry runs' ((ShSame) -and $rows -match '^PF popup entry 1 \| .* \| PF popup entry 5$' -and $picked -and $ran -eq 1) "rows: $rows; picked: $picked; command 2 ran $ran times; timer rows: $(@(ExtLines 'LateEntry').Count) in $((ExtPids 'LateEntry') -join ' ')"
  ShClose
  # An entry its handler draws: with a text it is a plain row, without one it is left out.
  foreach ($kind in 'text', 'none') {
    ShStart
    ExtForget; ExtSet 'drawn.txt' $kind
    $texts = ShTexts (ShOpen 'file'); ShClose
    $ok = if ($kind -eq 'text') { $texts -match 'PF drawn test' } else { $texts -notmatch 'PF drawn test' -and $texts -notmatch '\| +\|' }
    Check "L an entry its handler draws, $(if ($kind -eq 'text') { 'with a text: the text is the row' } else { 'without a text: no row' })" ((ShSame) -and $ok -and $texts -match 'Send to' -and @(ExtLines 'an entry drawn here').Count -ge 1) "$((ExtLines 'an entry drawn here' | Select-Object -Last 1) -replace '^.*tid=\d+ ', ''); menu: $texts"
  }
}

if ($dll -and $Part -match 'P') {
  Case 'P 属性 in a process of its own'
  # What Alt+Enter opened: a sheet of pecofence-shell.exe whose title matches.
  function ShSheet($title, $sec = 12) {
    for ($i = 0; $i -lt $sec * 5; $i++) { $h = @(ProcTops '#32770' 'pecofence-shell' | Where-Object { [W]::Title($_) -match $title }) | Select-Object -First 1; if ($h) { return $h }; Start-Sleep -Milliseconds 200 }
    return $null
  }
  # Every property sheet on screen is closed, whichever process has it.
  function ShShut() { foreach ($w in @([W]::Tops('#32770') | Where-Object { [W]::Title($_) -match 'Properties' })) { [W]::PostMessageW($w, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null }; Start-Sleep -Milliseconds 800 }
  $hdi = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\HideDesktopIcons\NewStartPanel'
  if (-not (Test-Path $hdi)) { New-Item $hdi -Force | Out-Null }
  Set-ItemProperty $hdi -Name '{20D04FE0-3AEA-1069-A2D8-08002B30309D}' -Value 0 -Type DWord
  ShStart
  New-Item -ItemType Directory -Force $ShDir | Out-Null
  foreach ($k in 1..300) { Set-Content -LiteralPath "$ShDir\p$k.txt" -Value 'x' -Encoding ASCII }
  Pf fence create --portal $ShDir --title 'ShP' --rect '300,400,560,300' | Out-Null
  Start-Sleep -Seconds 4
  ExtForget
  $p = CellPt 'ShP' 0; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 400
  Chord 0x11 0x41; Start-Sleep -Milliseconds 600
  Chord 0x12 0x0D
  $sheet = ShSheet 'Properties'
  $says = if ($sheet) { ([W]::Statics($sheet) -replace '\s+', ' ') } else { '' }
  Check 'P 属性 of 300 files: one sheet for all of them, in the helper' ((ShSame) -and $sheet -and $says -match '300 Files') "sheet: $(if ($sheet) { [W]::Info($sheet) } else { 'none' }); it says: $(if ($says.Length -gt 120) { $says.Substring(0, 120) } else { $says })"
  ShShut
  $p = ItemPt 'inbox' 'Recycle Bin'; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 400
  Chord 0x12 0x0D
  $sheet = ShSheet 'Recycle Bin Properties'
  Check 'P 属性 of the Recycle Bin' ((ShSame) -and $sheet) "sheet: $(if ($sheet) { [W]::Info($sheet) } else { 'none' })"
  ShShut
  # This PC's 属性 is a page of Settings, another process: the single-shot process ends by itself.
  $p = ItemPt 'inbox' 'This PC'; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 400
  Chord 0x12 0x0D
  $settings = $null; for ($i = 0; $i -lt 50 -and -not $settings; $i++) { Start-Sleep -Milliseconds 200; $settings = Get-Process SystemSettings -ErrorAction SilentlyContinue | Select-Object -First 1 }
  Start-Sleep -Seconds 4
  $left = @(Get-CimInstance Win32_Process -Filter "Name='pecofence-shell.exe'" | Where-Object { $_.CommandLine -match '--verb' }).Count
  Check 'P 属性 of This PC opens Settings, and its process ends by itself' ((ShSame) -and $settings -and $left -eq 0) "Settings running=$([bool]$settings); single-shot processes left: $left; foreground $(Fg)"
  Get-Process SystemSettings -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  # A property sheet handler that crashes (the extension is one for every file; Windows asks its
  # class for the pages, which it has none of, so the fault is set where the class is asked for).
  ExtForget; ExtSet 'fault.txt' 'DllGetClassObject'
  $p = ShPt $script:ShNames[0]; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 400
  Chord 0x12 0x0D
  Start-Sleep -Seconds 4
  $fault = @(ExtLines 'faulting now') | Select-Object -Last 1; $crash = ShLog 'CRASH \('
  Check 'P a property sheet handler that crashes: the fault is the helper''s, PecoFence stays' ((ShSame) -and $fault -match 'host=pecofence-shell\.exe') "same process=$(ShSame); the fault: $(if ($fault -match '(host=.*)$') { $Matches[1] } else { 'the handler was never called' }); crash line: $(if ($crash -match '(code=.*?) dump=') { $Matches[1] } else { 'none' }); sheets open: $(@(ProcTops '#32770' 'pecofence-shell').Count)"
  ShShut
  ExtSet 'fault.txt'; ExtForget
  $p = ShPt $script:ShNames[0]; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 400
  Chord 0x12 0x0D
  $sheet = ShSheet 'Properties'
  Check 'P 属性 after that opens, with the handler asked in the helper' ((ShSame) -and $sheet -and @(ExtPids 'DllGetClassObject') -like 'pecofence-shell.exe:*') "sheet: $(if ($sheet) { [W]::Info($sheet) } else { 'none' }); the handler ran in $((ExtPids 'DllGetClassObject') -join ' ')"
  # The sheet is closed: the fence it came from has the keyboard, Alt+Enter opens it again.
  ShShut
  Start-Sleep -Seconds 2
  $front = Fg
  Chord 0x12 0x0D
  $sheet = ShSheet 'Properties' 6
  Check 'P after the sheet is closed the fence has the keyboard: Alt+Enter opens it again' ([bool]$sheet) "in front after the sheet closed: $front; sheet: $(if ($sheet) { [W]::Info($sheet) } else { 'none' })"
  ShShut
  PfQuit
  Remove-Item -LiteralPath $ShDir -Recurse -Force -ErrorAction SilentlyContinue
  Remove-ItemProperty $hdi -Name '{20D04FE0-3AEA-1069-A2D8-08002B30309D}' -ErrorAction SilentlyContinue
}

if ($dll -and $Part -match 'S') {
  Case 'S a big 发送到 job and a crash in the next menu'
  $big = "sh $($script:ShN + 1) z 大文件.bin"
  ShStart '' @($big)
  # 1.5 GB that do not compress: the zip takes about half a minute.
  $src = Join-Path $PfDesk $big; $zip = $src -replace '\.bin$', '.zip'
  $rng = New-Object Random 7; $buf = New-Object byte[] (64MB); $fs = [IO.File]::Create($src)
  foreach ($k in 1..24) { $rng.NextBytes($buf); $fs.Write($buf, 0, $buf.Length) }; $fs.Close()
  ExtForget
  $p = ShPt $big; [G]::RClick($p[0], $p[1]); $m = MenuWin 9
  $s = ShSub $m '^Send to'; Start-Sleep -Milliseconds 1200
  $rows = if ($s -ne [IntPtr]::Zero) { MenuTexts $s } else { 'no submenu' }
  $picked = MenuPick '^Compressed' $s; Start-Sleep -Seconds 3
  $job = @(ExtPids) | Select-Object -Last 1
  ExtForget; ExtSet 'fault.txt' 'QueryContextMenu'
  # The first helper is busy with the zip: a new one starts for this click, and the test
  # extension crashes in its first menu.
  $texts = ShTexts (ShOpen 'file' 'the menu waits for a new shell helper, which starts for this click (the first one is busy with the zip) and in which the test extension crashes'); ShClose
  PfStallEnd
  $crashed = @(ExtPids 'faulting now') | Select-Object -Last 1
  ExtSet 'fault.txt'
  $size = -1; for ($i = 0; $i -lt 150; $i++) { Start-Sleep -Seconds 2; $now = if (Test-Path -LiteralPath $zip) { (Get-Item -LiteralPath $zip).Length } else { 0 }; if ($now -gt 0 -and $now -eq $size -and -not (ProcTops '#32770' 'pecofence-shell')) { break }; $size = $now }
  Add-Type -AssemblyName System.IO.Compression.FileSystem
  $inside = -1; try { $z = [IO.Compression.ZipFile]::OpenRead($zip); $inside = ($z.Entries | Measure-Object Length -Sum).Sum; $z.Dispose() } catch { Log "zip: $_" }
  Check 'S the 发送到 job that ran in the first helper completes while the next menu''s helper crashes: the zip is whole' ((ShSame) -and $picked -and (ShOwn $texts) -and $crashed -and $crashed -ne $job -and $inside -eq 24 * 64MB) "Send to rows: $rows; picked: $picked; the job's helper $job, the crash in $crashed; the zip holds $inside of $(24 * 64MB) bytes; menu during the job: $texts"
  PfQuit
  Remove-Item -LiteralPath $src, $zip -Force -ErrorAction SilentlyContinue
}

if ($dll -and $Part -match 'V') {
  Case 'V PecoFence run elevated'
  $admin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
  ShStart
  ExtForget
  $texts = ShTexts (ShOpen 'file'); ShClose
  $ready = ShLog 'elevated'
  Check 'V the job and PecoFence are elevated, and so is the helper; the menu has Windows'' entries' ($admin -and $ready -match 'elevated[=:] ?true' -and (ShWhole $texts)) "job elevated=$admin (run-hyperv.sh --elevated); log: $(if ($ready -match '\s(\S+: .*)$') { $Matches[1] }); menu: $texts"
  $p = ShPt $script:ShNames[0]; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 400
  Chord 0x12 0x0D
  $sheet = $null; for ($i = 0; $i -lt 40 -and -not $sheet; $i++) { Start-Sleep -Milliseconds 200; $sheet = @(ProcTops '#32770' 'pecofence-shell' | Where-Object { [W]::Title($_) -match 'Properties' }) | Select-Object -First 1 }
  Check 'V 属性 opens' ([bool]$sheet) "sheet: $(if ($sheet) { [W]::Info($sheet) } else { 'none' })"
  if ($sheet) { [W]::PostMessageW($sheet, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null }
}

if ($dll -and $Part -match 'R') {
  Case 'R a right-click right after a command of the menu helper'
  function RAll($regex) { return @(Get-Content (PfLogPath) -Encoding UTF8 -ErrorAction SilentlyContinue | Where-Object { $_ -match $regex }) }
  function RTail($line, $from) { if ("$line" -match "($from.*)$") { return $Matches[1] }; return "$line" }
  # A right-click at a point found before, so that it comes 0.3 s after the choice and no later.
  function RClickAt($p) { $sw = [Diagnostics.Stopwatch]::StartNew(); [G]::RClick($p[0], $p[1]); $m = MenuWin 9; $script:ShMs = [int]$sw.ElapsedMilliseconds; if ($m -ne [IntPtr]::Zero) { Start-Sleep -Milliseconds 400 }; return $m }
  # The window the test extension's command leaves open: a visible window of that title, zero when none.
  function RWin($sec = 6) { for ($i = 0; $i -lt $sec * 5; $i++) { $h = [G]::FindWindowW([NullString]::Value, 'PF stays'); if ($h -ne [IntPtr]::Zero -and [G]::IsWindowVisible($h)) { return $h }; Start-Sleep -Milliseconds 200 }; return [IntPtr]::Zero }

  # 1. A command that opens no window: the helper that ran it builds the next menu, warm.
  ShStart
  ExtForget
  $second = ShPt $script:ShNames[1]
  # The ms from the last "a menu is asked for" to the helper's begin of that build, or to the
  # start of another helper (9999: one of the lines is missing).
  function RHeld() {
    $ls = @(Get-Content (PfLogPath) -Encoding UTF8 -ErrorAction SilentlyContinue)
    for ($n = $ls.Count - 1; $n -ge 0 -and $ls[$n] -notmatch ': shell helper: a menu is asked for'; $n--) { }
    if ($n -lt 0) { return 9999 }
    $asked = LogTime $ls[$n]
    for ($k = $n + 1; $k -lt $ls.Count; $k++) {
      if ($ls[$k] -match 'build: begun|: shell helper: starting one ') { return [int]((LogTime $ls[$k]) - $asked).TotalMilliseconds }
    }
    return 9999
  }
  $times = @(); $own = @(); $idle = @(); $over = @(); $bound = @()
  foreach ($round in 1..3) {
    $m = ShOpen 'file'
    $line = ShLog 'item menu built'; if ($line -match ' ms=(\d+)') { $idle += [int]$Matches[1] }
    $picked = MenuPick '^Create shortcut$' $m
    Start-Sleep -Milliseconds 300
    $m = RClickAt $second; $times += $script:ShMs; $texts = ShTexts $m; ShClose
    $line = ShLog 'item menu built'; if ($line -match ' ms=(\d+)') { $own += [int]$Matches[1] }
    # What this check is about: a build right after a command that is held back by the helper's
    # busy state (once 700 to 800 ms, where a new helper took 170 to 190). Measured as itself:
    # from PecoFence's line "shell helper: a menu is asked for" to the helper's line "build:
    # begun" (or to "shell helper: starting one", when PecoFence turns to a new helper), whatever
    # Windows' build takes after that (100 to 470 ms on a box just started).
    $over += RHeld
    $bound += if ($line -match ' bind_ms=([\d.]+)') { [int][double]$Matches[1] } else { -1 }
    Start-Sleep -Seconds 3
  }
  $asked = RAll 'shell helper: asked again right after its command'
  $free = @($asked | Where-Object { $_ -match 'busy=false' }).Count
  $by = @(ExtPids)
  Check 'R 0.3 s after 创建快捷方式 returned the same helper builds the next menu, three times' ((ShSame) -and $picked -and $asked.Count -eq 3 -and $free -eq 3 -and $by.Count -eq 1 -and @(RAll 'shell helper started').Count -eq 1 -and @(RAll 'shell helper retired').Count -eq 0 -and (ShWhole $texts)) "asked again: $($asked.Count), not busy: $free; menus built by $($by -join ' '); helpers started: $(@(RAll 'shell helper started').Count), retired: $(@(RAll 'shell helper retired').Count); last menu: $texts"
  Check 'R those menus are not held back by the helper''s busy state: the build begins within 100 ms of the right-click''s ask' ($over.Count -eq 3 -and @($over | Where-Object { $_ -le 100 }).Count -eq 3) "from PecoFence's ask to the helper's begin of the build (or to the start of another helper): $($over -join ', ') ms (100 at most); logged only: built in $($own -join ', ') ms 0.3 s after the entry returned, in $($idle -join ', ') ms with the helper idle; PecoFence's wait on top of the helper's own time (bind_ms): $($bound -join ', ') ms; from the click to the menu window: $($times -join ', ') ms (the steps look every 100 ms)"

  # 2. 属性 of two files from the menu runs in a process of its own: the menu helper is not held.
  ShStart
  ExtForget
  # The sheet opens at the point of the menu, the second file's, and reaches right and down from
  # there: the next right-click goes to the first file, left of it.
  $left = ShPt $script:ShNames[0]
  $m = ShOpen 'two'; $picked = MenuPick '^Properties' $m
  Start-Sleep -Milliseconds 300
  $m = RClickAt $left; $ms = $script:ShMs; $texts = ShTexts $m; ShClose
  $sheet = $null; for ($i = 0; $i -lt 40 -and -not $sheet; $i++) { $sheet = @(ProcTops '#32770' 'pecofence-shell' | Where-Object { [W]::Title($_) -match 'Properties' }) | Select-Object -First 1; if (-not $sheet) { Start-Sleep -Milliseconds 200 } }
  $by = @(ExtPids)
  Check 'R 0.3 s after 属性 of two files was chosen the same helper builds the next menu, and the sheet stays' ((ShSame) -and $picked -and (ShWhole $texts) -and $by.Count -eq 1 -and @(RAll 'shell helper started').Count -eq 1 -and @(RAll 'shell helper retired').Count -eq 0 -and $sheet) "menu after $ms ms, built by $($by -join ' '); helpers started: $(@(RAll 'shell helper started').Count), retired: $(@(RAll 'shell helper retired').Count); sheet: $(if ($sheet) { [W]::Info($sheet) } else { 'none' }); menu: $texts"
  foreach ($w in @([W]::Tops('#32770') | Where-Object { [W]::Title($_) -match 'Properties' })) { [W]::PostMessageW($w, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null }

  # 3. A command that leaves a window of the helper open and returns: the helper says busy.
  ShStart
  ExtForget; ExtSet 'window.txt' '1'
  $second = ShPt $script:ShNames[1]
  $m = ShOpen 'file'; $picked = MenuPick '^PF fault test' $m
  $win = RWin
  Start-Sleep -Milliseconds 300
  $first = @(ExtPids) | Select-Object -Last 1
  # The helper is asked, says busy and is retired; a new one starts and builds its first menu
  # without a prewarm, all of it inside this click.
  PfStallBegin 'the menu waits for a new shell helper, which starts for this click and builds its first menu without a prewarm: the first one said that the window its command left open keeps it busy'
  $m = RClickAt $second; $ms = $script:ShMs; $texts = ShTexts $m; ShClose
  PfStallEnd
  $asked = RAll 'shell helper: asked again right after its command' | Select-Object -Last 1
  $retired = RAll 'shell helper retired' | Select-Object -Last 1
  $now = @(ExtPids) | Select-Object -Last 1
  $still = ((RWin 1) -ne [IntPtr]::Zero)
  Check 'R a window the command left open: the helper says busy, a new one builds the menu inside the click, the window stays' ((ShSame) -and $picked -and $win -ne [IntPtr]::Zero -and $asked -match 'busy=true' -and $retired -match 'busy with what its command started' -and $now -and $now -ne $first -and (ShWhole $texts) -and $ms -le 5500 -and $still) "window: $(if ($win -ne [IntPtr]::Zero) { "$([W]::ProcOf($win)) '$([L]::Text($win))'" } else { 'none' }), still there=$still; log: $(RTail $asked 'shell helper: asked'); $(RTail $retired 'shell helper retired'); first menu by $first, the next by $now after $ms ms: $texts"
  $w = RWin 1; if ($w -ne [IntPtr]::Zero) { [W]::PostMessageW($w, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null }
  Start-Sleep -Seconds 3
  $ended = RAll 'shell helper ended' | Select-Object -Last 1
  Check 'R when that window is closed the retired helper ends itself, and that is no death' ($ended -match 'retired=true' -and $ended -match 'death=false' -and @(RAll 'shell helper ended.*death=true').Count -eq 0) (RTail $ended 'shell helper ended')
  ExtSet 'window.txt'

  # 4. A command that has not returned (its message box is open): the helper is not asked at all.
  ShStart
  ExtForget; ExtSet 'msgbox.txt' '1'
  $second = ShPt $script:ShNames[1]
  $m = ShOpen 'file'; $picked = MenuPick '^PF fault test' $m
  $box = $null; for ($i = 0; $i -lt 30 -and -not $box; $i++) { Start-Sleep -Milliseconds 200; $box = @([W]::Tops('#32770') | Where-Object { [W]::Title($_) -eq 'PF fault test' }) | Select-Object -First 1 }
  Start-Sleep -Milliseconds 300
  $first = @(ExtPids) | Select-Object -Last 1
  # The helper is inside its command and is retired; a new one starts for this click and builds
  # its first menu without a prewarm.
  PfStallBegin 'the menu waits for a new shell helper, which starts for this click and builds its first menu without a prewarm: the first one is inside a command that has not returned (its message box is open)'
  $m = RClickAt $second; $ms = $script:ShMs; $texts = ShTexts $m; ShClose
  PfStallEnd
  $retired = RAll 'shell helper retired' | Select-Object -Last 1
  $now = @(ExtPids) | Select-Object -Last 1
  $still = [bool](@([W]::Tops('#32770') | Where-Object { [W]::Title($_) -eq 'PF fault test' }).Count)
  Check 'R a command that has not returned: the helper is retired without being asked, a new one builds the menu, the box stays' ((ShSame) -and $picked -and $box -and $retired -match 'busy at the next menu' -and @(RAll 'asked again right after its command').Count -eq 0 -and $now -and $now -ne $first -and (ShWhole $texts) -and $still) "box still there=$still; log: $(RTail $retired 'shell helper retired'); first menu by $first, the next by $now after $ms ms: $texts"
  foreach ($w in @([W]::Tops('#32770') | Where-Object { [W]::Title($_) -eq 'PF fault test' })) { [W]::PostMessageW($w, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null }
  ExtSet 'msgbox.txt'
  Start-Sleep -Seconds 2
}

Case 'cleanup'
if (PfAlive) { PfQuit }
Get-Process pecofence, pecofence-watchdog, pecofence-shell -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Seconds 2
if (-not [W]::IconsVisible()) { [W]::ToggleIcons(); Start-Sleep -Seconds 1 }
Remove-Item $ShMarker, $ShStamp, "$env:LOCALAPPDATA\PecoFence\crash-*.dmp" -ErrorAction SilentlyContinue
Get-ChildItem -LiteralPath $PfDesk -Force -ErrorAction SilentlyContinue | Where-Object { $_.Name -like 'sh *' } | Remove-Item -Recurse -Force -ErrorAction SilentlyContinue
Clear-RecycleBin -Force -ErrorAction SilentlyContinue
if ($dll) {
  ExtForget
  Check 'in the whole job no call of the extension came from pecofence.exe' ($script:ShInApp -eq 0) "calls from pecofence.exe: $($script:ShInApp)"
  $left = ExtUnregister
  Check 'the test extension is unregistered again' ($left -eq 0) "keys left: $left"
}
