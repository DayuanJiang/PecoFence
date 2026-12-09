# PR #265 (GitHub #264, feedback #231): 以管理员身份运行 in the item menu and Ctrl+Shift+Enter, for
# the files Explorer's own menu has "Run as administrator" for.
#   M  the entry per kind of file, with Windows' part of the item menu and without it (as on the
#      reporter's PC, where it was off since a crash in a menu extension): a program, a batch
#      file, a .cmd, a management console, a shortcut to a program or a batch file and a
#      packaged app's shortcut have it once, second in the menu, with its shortcut (the
#      packaged app's only with Windows' part: its verbs say whether it can be elevated, and
#      its run is a process of its own, pecofence-shell.exe --verb runas); a document,
#      an installer package, a folder, a shortcut to a document and two selected programs have
#      none; Ctrl+Shift+Enter on a document asks nothing
#   E  (manual) elevated runs. pf must be an administrator whom UAC does not ask:
#      scripts/wintest/uac.sh admin-on <box> before, uac.sh admin-off <box> afterwards. Every kind
#      by the menu entry and by Ctrl+Shift+Enter, during a Peek and with Windows' part of the
#      menu off: the program runs elevated, a shortcut's arguments arrive as written, PecoFence
#      stays unelevated, and no menu extension is called (the test extension of
#      shellext-fault.ps1: run.sh --extra target/wintest-shellext); a shortcut whose program
#      was renamed starts it from its new place, one whose program is gone gets Windows' box
#   C  (manual) the prompt refused. The prompt is on the secure desktop, where no program in
#      pf's session can press a key: run "scripts/wintest/uac.sh answer <box> Escape" on the
#      dev box while the steps run. A refused prompt is logged as a cancel, without the warning
#      that comes with the notice, and starts nothing; while a prompt waits (43 s) the fences
#      answer and the hang watch stays quiet
# Parts: run.sh --var Part=E ... (default: M).
if (-not $Part) { $Part = 'M' }
trap { PfTrap $_; continue }

Add-Type @'
using System; using System.Runtime.InteropServices;
public static class RaTok {
  [DllImport("kernel32.dll", SetLastError=true)] static extern IntPtr OpenProcess(uint a, bool i, int pid);
  [DllImport("advapi32.dll", SetLastError=true)] static extern bool OpenProcessToken(IntPtr p, uint a, out IntPtr t);
  [DllImport("advapi32.dll", SetLastError=true)] static extern bool GetTokenInformation(IntPtr t, int cls, out int v, int len, out int ret);
  [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
  // 1 elevated, 0 not, below zero: the process or its token could not be opened.
  public static int Elevated(int pid) {
    IntPtr p = OpenProcess(0x1000, false, pid); if (p == IntPtr.Zero) return -1;
    IntPtr t; if (!OpenProcessToken(p, 8, out t)) { CloseHandle(p); return -2; }
    int v, r; bool ok = GetTokenInformation(t, 20, out v, 4, out r); CloseHandle(t); CloseHandle(p);
    return ok ? v : -3;
  }
}
// A shortcut to a packaged app: its target is an item of shell:AppsFolder, no file.
public static class RaAppLink {
  [DllImport("shell32.dll", CharSet=CharSet.Unicode)] static extern int SHParseDisplayName(string name, IntPtr bc, out IntPtr pidl, uint sfgaoIn, out uint sfgaoOut);
  [DllImport("shell32.dll")] static extern void ILFree(IntPtr pidl);
  [ComImport, Guid("00021401-0000-0000-C000-000000000046")] class ShellLink {}
  [ComImport, InterfaceType(ComInterfaceType.InterfaceIsIUnknown), Guid("000214F9-0000-0000-C000-000000000046")]
  interface IShellLinkW { void GetPath(IntPtr a, int b, IntPtr c, uint d); void GetIDList(out IntPtr ppidl); void SetIDList(IntPtr pidl); }
  public static int Make(string aumid, string lnk) {
    IntPtr pidl; uint o; int hr = SHParseDisplayName("shell:AppsFolder\\" + aumid, IntPtr.Zero, out pidl, 0, out o);
    if (hr != 0) return hr;
    var link = (IShellLinkW)new ShellLink(); link.SetIDList(pidl);
    ((System.Runtime.InteropServices.ComTypes.IPersistFile)link).Save(lnk, true); ILFree(pidl); return 0;
  }
}
'@

$RaProbe = "$PfRun\probe dir"
$RaMarker = "$PfApp\config\windows-menu-off.marker"
$RaEntry = '^Run as administrator'
# The text rows of a menu, and the 以管理员身份运行 rows among them.
function RaRows($m) { return @(MenuRows $m | Where-Object { $_.text }) }
function RaMenu($name) {
  $m = RClickItem 'Work' $name
  $rows = RaRows $m
  $entry = @($rows | Where-Object { $_.text -match $RaEntry })
  # Windows' part is there when its Send to is (Properties is PecoFence's own entry now).
  $r = [pscustomobject]@{ texts = (MenuTexts $m); count = $entry.Count; second = ($rows.Count -gt 1 -and $rows[1].text -match "$RaEntry.*Ctrl\+Shift\+Enter$"); dupes = (MenuDupes $m); windows = [bool](@($rows | Where-Object { $_.text -match '^Send to$' }).Count -eq 1) }
  CloseMenus
  return $r
}
function RaSelect($name) { $p = ItemPt 'Work' $name; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 500 }
function RaKeys() { [G]::KeyDown(0x11); [G]::KeyDown(0x10); [G]::Press(0x0D); [G]::KeyUp(0x10); [G]::KeyUp(0x11) }
function RaLog($regex) { return @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match $regex }) }
function RaOut($tag) { $f = "$RaProbe\out-$tag.txt"; if (Test-Path $f) { return ((Get-Content $f) -join ' ; ') }; return '' }
# What runs elevated is ended by an elevated taskkill: pf's own programs may not end it.
function RaKill() {
  Start-Process taskkill -Verb RunAs -WindowStyle Hidden -ArgumentList '/f', '/im', '"Exe probe.exe"', '/im', 'WindowsTerminal.exe', '/im', 'mmc.exe'
  Start-Sleep -Seconds 2
}
# Waits for the program a run starts: the probe's out-<tag>.txt, or a process of that name.
function RaStarted($what, $sec = 10) {
  for ($i = 0; $i -lt $sec * 4; $i++) {
    if ($what -like 'out-*') { $o = RaOut ($what -replace '^out-', ''); if ($o) { return $o } }
    else { $p = @(Get-Process $what -ErrorAction SilentlyContinue) | Select-Object -First 1; if ($p) { return "$what elevated $([RaTok]::Elevated($p.Id))" } }
    Start-Sleep -Milliseconds 250
  }
  return ''
}

Case 'setup'
CloseWindows
Set-Culture en-US
New-Item -ItemType Directory -Force $RaProbe | Out-Null
# A probe run leaves out-<tag>.txt beside it: elevated or not, the working folder, the arguments.
Set-Content "$RaProbe\probe.cmd" @('@echo off', 'set EL=not-high', 'whoami /groups | find "S-1-16-12288" >nul && set EL=high', '>"%~dp0out-%~1.txt" (echo el=%EL%& echo cd=%CD%& echo args=%*)') -Encoding ASCII
$RaNames = 'Bat probe.bat', 'Cmd probe.cmd', 'Doc notes.txt', 'Exe probe.exe', 'Folder one', 'Link bat.lnk', 'Link doc.lnk', 'Link exe.lnk', 'Link moved.lnk', 'Msc tool.msc', 'Msi setup.msi', 'Term app.lnk'
foreach ($n in $RaNames) { Remove-Item -LiteralPath "$PfDesk\$n" -Recurse -Force -ErrorAction SilentlyContinue }
Set-Content "$PfDesk\Bat probe.bat" ('@call "' + $RaProbe + '\probe.cmd" bat %*') -Encoding ASCII
Set-Content "$PfDesk\Cmd probe.cmd" ('@call "' + $RaProbe + '\probe.cmd" cmd %*') -Encoding ASCII
Set-Content "$PfDesk\Doc notes.txt" 'notes'
Copy-Item "$env:WINDIR\System32\cmd.exe" "$PfDesk\Exe probe.exe"
New-Item -ItemType Directory -Force "$PfDesk\Folder one" | Out-Null
$ws = New-Object -ComObject WScript.Shell
# Windows' own command for an elevated batch file (cmd.exe /C "%1" %*) loses a path with a
# space once the arguments hold quotes too, from Explorer as well: these have none.
$sc = $ws.CreateShortcut("$PfDesk\Link bat.lnk"); $sc.TargetPath = "$PfDesk\Bat probe.bat"; $sc.Arguments = 'viaLink two'; $sc.WorkingDirectory = $RaProbe; $sc.Save()
$sc = $ws.CreateShortcut("$PfDesk\Link doc.lnk"); $sc.TargetPath = "$PfDesk\Doc notes.txt"; $sc.Save()
$sc = $ws.CreateShortcut("$PfDesk\Link exe.lnk"); $sc.TargetPath = "$env:WINDIR\System32\cmd.exe"; $sc.Arguments = '/c ""' + $RaProbe + '\probe.cmd" lnk "two words" third"'; $sc.WorkingDirectory = $RaProbe; $sc.Save()
# A shortcut whose program was renamed after the shortcut was made.
Remove-Item "$RaProbe\tool one.exe", "$RaProbe\tool two.exe" -ErrorAction SilentlyContinue
Copy-Item "$env:WINDIR\System32\cmd.exe" "$RaProbe\tool one.exe"
$sc = $ws.CreateShortcut("$PfDesk\Link moved.lnk"); $sc.TargetPath = "$RaProbe\tool one.exe"; $sc.Arguments = '/c ""' + $RaProbe + '\probe.cmd" moved"'; $sc.Save()
Rename-Item "$RaProbe\tool one.exe" 'tool two.exe'
Copy-Item "$env:WINDIR\System32\services.msc" "$PfDesk\Msc tool.msc"
Set-Content "$PfDesk\Msi setup.msi" 'not an installer'
# Windows Terminal, where the box has it (Server 2025, Windows 11).
$term = @(Get-StartApps | Where-Object { $_.Name -match 'Terminal' }) | Select-Object -First 1
$RaTerm = [bool]($term -and [RaAppLink]::Make($term.AppID, "$PfDesk\Term app.lnk") -eq 0)
Log "packaged app shortcut: $RaTerm ($($term.AppID))"
PfStart
Pf settings set featureTips false | Out-Null
Pf fence create --title Work --rect '330,545,900,300' | Out-Null
$paths = @($RaNames | ForEach-Object { "$PfDesk\$_" } | Where-Object { Test-Path -LiteralPath $_ })
Pf item move @paths --to Work | Out-Null
Pf fence set --all sort name | Out-Null
Pf fence set inbox desktopLayout false | Out-Null
Pf fence move inbox --rect '20,290,300,240' | Out-Null
Start-Sleep -Seconds 2
$work = @(PfJson item list --fence Work | ForEach-Object { $_.name })
Check 'Work holds the probes' ($work.Count -eq $paths.Count) "Work: $($work -join ', ')"
$RaOffered = @('Bat probe', 'Cmd probe', 'Exe probe', 'Link bat', 'Link exe', 'Link moved', 'Msc tool') + @(if ($RaTerm) { 'Term app' })
$RaNone = 'Doc notes', 'Folder one', 'Link doc', 'Msi setup'
Shot 'ra-00-setup'

function RaMenus($state, $windowsPart) {
  trap { PfTrap $_; continue }
  foreach ($n in $RaOffered) {
    $r = RaMenu $n
    # Whether a packaged app can be elevated is read from the verbs of Windows' part: without
    # that part its shortcut has no entry (and Ctrl+Shift+Enter still asks its own process).
    if ($n -eq 'Term app' -and -not $windowsPart) { Check "$state, ${n}: no entry" ($r.count -eq 0 -and -not $r.windows) "entries $($r.count) Windows' part $($r.windows) | $($r.texts)"; continue }
    Check "$state, ${n}: the entry once, second, with its shortcut" ($r.count -eq 1 -and $r.second -and -not $r.dupes -and $r.windows -eq $windowsPart) "entries $($r.count) second $($r.second) twice [$($r.dupes)] Windows' part $($r.windows) | $($r.texts)"
  }
  foreach ($n in $RaNone) {
    $r = RaMenu $n
    Check "$state, ${n}: no entry" ($r.count -eq 0 -and $r.windows -eq $windowsPart) "entries $($r.count) Windows' part $($r.windows) | $($r.texts)"
  }
  RaSelect 'Exe probe'
  [G]::KeyDown(0x11); $p = ItemPt 'Work' 'Link exe'; [G]::Click($p[0], $p[1]); [G]::KeyUp(0x11); Start-Sleep -Milliseconds 400
  [G]::RClick($p[0], $p[1]); $m = MenuWin 8
  $ours = @(RaRows $m | Where-Object { $_.text -match "$RaEntry.*Ctrl\+Shift\+Enter" })
  $texts = MenuTexts $m
  CloseMenus
  Check "$state, two programs selected: no entry of ours" ($m -ne [IntPtr]::Zero -and $ours.Count -eq 0) $texts
}

if ($Part -match 'M') {
  Case 'M the entry per kind of file'
  RaMenus 'with Windows'' part' $true
  RaSelect 'Exe probe'
  $m = RClickItem 'Work' 'Exe probe'; Start-Sleep -Milliseconds 300
  Shot 'ra-m1-program-menu'
  CloseMenus
  RaSelect 'Doc notes'
  RaKeys
  $l = PfWaitLog 'run as administrator: Windows has no such entry' 8
  Check 'Ctrl+Shift+Enter on a document asks nothing and says so in the log' ($l -match 'file_ext="?txt') "$l"
  # 0.5.1 took the keys for Enter and opened the document.
  CloseWindows
  # The state of the reporter's PC: the Windows part of the item menus is off (the marker holds
  # the module's name; an empty one is 0.5.5's and is removed at the start).
  PfQuit
  Set-Content $RaMarker 'pf_shellext_fault.dll' -Encoding ASCII
  PfStart
  $off = PfWaitLog 'item menus are built without the Windows part' 15
  Check 'the Windows part of the item menus is off' ([bool]$off) "$off"
  RaMenus 'without Windows'' part' $false
  RaSelect 'Exe probe'
  $m = RClickItem 'Work' 'Exe probe'; Start-Sleep -Milliseconds 300
  Shot 'ra-m2-program-menu-windows-part-off'
  CloseMenus
  PfQuit
  Remove-Item $RaMarker -ErrorAction SilentlyContinue
}

# One elevated run: by the menu entry or by the keys; what it started.
function RaRun($name, $what, [switch]$Keys) {
  trap { PfTrap $_; continue }
  Remove-Item "$RaProbe\out-*.txt" -ErrorAction SilentlyContinue
  if ($Keys) { RaSelect $name; RaKeys } else { $m = RClickItem 'Work' $name; MenuPick $RaEntry $m | Out-Null }
  $got = RaStarted $what
  Start-Sleep -Milliseconds 500
  CloseMenus
  RaKill
  return $got
}
function RaRuns($state) {
  trap { PfTrap $_; continue }
  foreach ($keys in $false, $true) {
    $by = if ($keys) { 'Ctrl+Shift+Enter' } else { 'the menu entry' }
    $g = RaRun 'Exe probe' 'Exe probe' -Keys:$keys
    Check "$state, a program by ${by}: runs elevated" ($g -match 'elevated 1') "$g"
    $g = RaRun 'Link exe' 'out-lnk' -Keys:$keys
    Check "$state, a shortcut by ${by}: elevated, its arguments as written" ($g -match 'el=high' -and $g -match 'args=lnk "two words" third$') "$g"
    $g = RaRun 'Bat probe' 'out-bat' -Keys:$keys
    Check "$state, a batch file by ${by}: runs elevated" ($g -match 'el=high') "$g"
    $g = RaRun 'Cmd probe' 'out-cmd' -Keys:$keys
    Check "$state, a .cmd by ${by}: runs elevated" ($g -match 'el=high') "$g"
    $g = RaRun 'Link bat' 'out-bat' -Keys:$keys
    Check "$state, a shortcut to a batch file by ${by}: elevated, its arguments" ($g -match 'el=high' -and $g -match 'args=bat viaLink two$') "$g"
    $g = RaRun 'Msc tool' 'mmc' -Keys:$keys
    Check "$state, a management console by ${by}: runs elevated" ($g -match 'elevated 1') "$g"
    if ($RaTerm) {
      $g = RaRun 'Term app' 'WindowsTerminal' -Keys:$keys
      Check "$state, a packaged app by ${by}: runs elevated" ($g -match 'elevated 1') "$g"
    }
  }
}

if ($Part -match 'E') {
  Case 'E elevated runs'
  if (-not (Get-Process pecofence -ErrorAction SilentlyContinue)) { PfStart }
  $pf = Get-Process pecofence | Select-Object -First 1
  $admin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole('Administrators') -or ((whoami /groups) -match 'S-1-5-32-544')
  $consent = (Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System').ConsentPromptBehaviorAdmin
  Check 'pf is an administrator whom UAC does not ask (uac.sh admin-on)' ($admin -and $consent -eq 0) "administrator $admin ConsentPromptBehaviorAdmin $consent"
  Check 'PecoFence itself is not elevated' ([RaTok]::Elevated($pf.Id) -eq 0) "elevated $([RaTok]::Elevated($pf.Id))"
  RaRuns 'with Windows'' part'
  $ways = @(RaLog 'run as administrator: started' | ForEach-Object { if ($_ -match 'what=("?)([a-z ]+)\1') { $Matches[2] } } | Sort-Object -Unique) -join ', '
  # A packaged app's shortcut is run by the shell helper in a process of its own: the log says so in a line of its own.
  $own = @(RaLog 'run as administrator: a shortcut to a Store app, in a process of its own').Count
  Check 'the log names the way each start took' ($ways -match 'file' -and $ways -match 'shortcut target' -and (-not $RaTerm -or $ways -match 'packaged app' -or $own -gt 0)) "ways: $ways; a Store app's shortcut in a process of its own: $own"
  # A packaged app's run is a process of its own (pecofence-shell.exe --verb runas) that ends by itself.
  Start-Sleep -Seconds 3
  $shots = @(Get-CimInstance Win32_Process -Filter "Name='pecofence-shell.exe'" | Where-Object { $_.CommandLine -match '--verb' })
  Check 'the processes of the packaged app''s runs have ended' ($shots.Count -eq 0) "pecofence-shell.exe --verb processes left: $($shots.Count)"

  Case 'E during a Peek'
  Start-Process notepad; Start-Sleep -Seconds 2
  PeekKey; Start-Sleep -Seconds 1
  $g = RaRun 'Link exe' 'out-lnk' -Keys
  $dim = [G]::FindWindowW('PecoFence.PeekDimmer', [NullString]::Value)
  Check 'Ctrl+Shift+Enter during a Peek: elevated' ($g -match 'el=high') "$g"
  Log "Peek after the run: dimmer visible $([G]::IsWindowVisible($dim))"
  [G]::Press(0x1B); Start-Sleep -Milliseconds 500
  CloseWindows

  Case 'E a shortcut whose program was renamed or is gone'
  # Explorer's own entry finds the renamed program and corrects the shortcut (measured on 0.5.1).
  $g = RaRun 'Link moved' 'out-moved'
  foreach ($h in [W]::Tops('#32770')) { [G]::Press(0x1B); Start-Sleep -Milliseconds 700 }
  $now = $ws.CreateShortcut("$PfDesk\Link moved.lnk").TargetPath
  Check 'the renamed program starts elevated with the shortcut''s arguments' ($g -match 'el=high' -and $g -match 'args=moved$') "$g"
  Check 'the shortcut is corrected, as Explorer''s own entry leaves it' ($now -eq "$RaProbe\tool two.exe") "target now: $now"
  # Gone for good: Windows' "Problem with Shortcut" box, as from Explorer; its answer is a cancel.
  Remove-Item "$RaProbe\tool two.exe" -Force
  $warn0 = @(RaLog ' WARN .*administrator').Count; $cancel0 = @(RaLog 'run as administrator: cancelled').Count
  $m = RClickItem 'Work' 'Link moved'; MenuPick $RaEntry $m | Out-Null
  $box = $null
  for ($i = 0; $i -lt 40 -and -not $box; $i++) { Start-Sleep -Milliseconds 250; $box = @([W]::Tops('#32770') | Where-Object { [L]::Text($_) -eq 'Problem with Shortcut' }) | Select-Object -First 1 }
  $list = "$(Pf fence list)"
  Shot 'ra-e-program-gone'
  $titles = @([W]::Tops('#32770') | ForEach-Object { [L]::Text($_) }) -join ' | '
  for ($i = 0; $i -lt 4 -and @([W]::Tops('#32770')).Count; $i++) { [G]::Press(0x1B); Start-Sleep -Milliseconds 700 }
  Start-Sleep -Seconds 1
  Check 'a program that is gone: Windows'' "Problem with Shortcut" box, and the fences answer while it is up' ([bool]$box -and $list -match 'Work') "boxes: $titles; fence list: $($list.Substring(0, [Math]::Min(70, $list.Length)))"
  Check 'the box closed: a cancel in the log, no warning' (@(RaLog 'run as administrator: cancelled').Count -eq $cancel0 + 1 -and @(RaLog ' WARN .*administrator').Count -eq $warn0) "cancels $(@(RaLog 'run as administrator: cancelled').Count - $cancel0), warnings $(@(RaLog ' WARN .*administrator').Count - $warn0)"

  Case 'E no menu extension is called'
  $dll = "$PfExtra\pf_shellext_fault.dll"
  if (Test-Path $dll) {
    $ExtDir = "$PfRun\ext"; $ExtClsid = '{7C0F1E5A-51B6-4E0C-9C55-70F5C0F3A167}'
    $ExtKey = 'HKCU\Software\Classes\*\shellex\ContextMenuHandlers\PfFaultTest'
    New-Item -ItemType Directory -Force $ExtDir | Out-Null
    Copy-Item $dll $ExtDir -Force
    & reg.exe query 'HKCU\Software\Classes\*' 2>$null | Out-Null; $hadStar = ($LASTEXITCODE -eq 0)
    & reg.exe add "HKCU\Software\Classes\CLSID\$ExtClsid" /ve /d 'PecoFence fault test' /f | Out-Null
    & reg.exe add "HKCU\Software\Classes\CLSID\$ExtClsid\InprocServer32" /ve /d "$ExtDir\pf_shellext_fault.dll" /f | Out-Null
    & reg.exe add "HKCU\Software\Classes\CLSID\$ExtClsid\InprocServer32" /v ThreadingModel /d Apartment /f | Out-Null
    & reg.exe add $ExtKey /ve /d $ExtClsid /f | Out-Null
    function RaCalls() { if (-not (Test-Path "$ExtDir\calls.log")) { return '' }; return (@(Get-Content "$ExtDir\calls.log" | Where-Object { $_ -match 'host=pecofence(-shell)?\.exe' } | ForEach-Object { if ($_ -match 'tid=\d+ (\S+)') { $Matches[1] } } | Sort-Object -Unique) -join ',') }
    $m = RClickItem 'Work' 'Doc notes'; Start-Sleep -Seconds 1; CloseMenus
    Check 'the test extension is called for an item menu' ((RaCalls) -match 'QueryContextMenu') "calls: $(RaCalls)"
    foreach ($t in @(@('Exe probe', 'Exe probe'), @('Bat probe', 'out-bat'), @('Link exe', 'out-lnk'))) {
      RaSelect $t[0]
      Remove-Item "$ExtDir\calls.log" -ErrorAction SilentlyContinue
      RaKeys
      $g = RaStarted $t[1]
      $calls = RaCalls
      RaKill
      Check "$($t[0]) starts elevated without a call into the extension" ($g -and -not $calls) "started [$g] calls [$calls]"
    }
    & reg.exe delete $ExtKey /f 2>$null | Out-Null
    & reg.exe delete "HKCU\Software\Classes\CLSID\$ExtClsid" /f 2>$null | Out-Null
    if (-not $hadStar) { & reg.exe delete 'HKCU\Software\Classes\*' /f 2>$null | Out-Null }
  } else { Log 'no test extension (run.sh --extra target/wintest-shellext): the check is left out' }

  Case 'E with Windows'' part of the menu off'
  PfQuit
  Set-Content $RaMarker 'pf_shellext_fault.dll' -Encoding ASCII
  PfStart
  $g = RaRun 'Exe probe' 'Exe probe'
  Check 'without Windows'' part, a program by the menu entry: runs elevated' ($g -match 'elevated 1') "$g"
  $g = RaRun 'Link bat' 'out-bat'
  Check 'without Windows'' part, a shortcut to a batch file by the menu entry: elevated' ($g -match 'el=high') "$g"
  $pf = Get-Process pecofence | Select-Object -First 1
  Check 'PecoFence is still not elevated' ([RaTok]::Elevated($pf.Id) -eq 0) "elevated $([RaTok]::Elevated($pf.Id))"
  PfQuit
  Remove-Item $RaMarker -ErrorAction SilentlyContinue
}

# A run whose prompt uac.sh answers: the marker file tells it that a prompt is coming.
function RaRefused($tag, $name, [switch]$Keys) {
  trap { PfTrap $_; continue }
  $before = @(RaLog 'run as administrator: ').Count
  Remove-Item "$RaProbe\out-*.txt" -ErrorAction SilentlyContinue
  if ($Keys) { RaSelect $name; Set-Content "$PfRun\uac-wait-$tag.txt" 'x'; RaKeys }
  else { $m = RClickItem 'Work' $name; Set-Content "$PfRun\uac-wait-$tag.txt" 'x'; MenuPick $RaEntry $m | Out-Null }
  $line = ''
  for ($i = 0; $i -lt 140 -and -not $line; $i++) { Start-Sleep -Seconds 1; $new = @(RaLog 'run as administrator: '); if ($new.Count -gt $before) { $line = $new[-1] } }
  Remove-Item "$PfRun\uac-wait-$tag.txt" -ErrorAction SilentlyContinue
  Start-Sleep -Seconds 1
  return $line
}

if ($Part -match 'C') {
  Case 'C the prompt refused'
  if (-not (Get-Process pecofence -ErrorAction SilentlyContinue)) { PfStart }
  $l = RaRefused 'menu' 'Exe probe'
  Shot 'ra-c1-after-refusing'
  Check 'the menu entry, refused: logged as a cancel' ($l -match 'run as administrator: cancelled' -and $l -match 'file_ext="?exe') "$l"
  $l = RaRefused 'keys' 'Link exe' -Keys
  Check 'Ctrl+Shift+Enter, refused: logged as a cancel' ($l -match 'run as administrator: cancelled' -and $l -match 'file_ext="?lnk') "$l"
  $l = RaRefused 'bat' 'Bat probe' -Keys
  Check 'a batch file, refused: logged as a cancel' ($l -match 'run as administrator: cancelled' -and $l -match 'file_ext="?bat') "$l"
  $warn = @(RaLog ' WARN .*administrator')
  Check 'a refused prompt logs no warning (the notice 无法以管理员身份运行 comes only with one)' ($warn.Count -eq 0) "warnings: $($warn -join ' / ')"
  $started = @(Get-Process 'Exe probe' -ErrorAction SilentlyContinue).Count + @(Get-ChildItem "$RaProbe\out-*.txt" -ErrorAction SilentlyContinue).Count
  Check 'nothing was started' ($started -eq 0) "processes and probe outputs: $started"
  $list = @(PfJson fence list)
  Check 'PecoFence goes on answering' ($list.Count -gt 0) "fences $($list.Count)"
}

if ($Part -match 'C') {
  Case 'C the fences answer while the prompt waits'
  $pid0 = (Get-Process pecofence | Select-Object -First 1).Id
  $before = @(RaLog 'run as administrator: ').Count
  RaSelect 'Exe probe'; RaKeys
  Start-Sleep -Seconds 3
  $sw = [Diagnostics.Stopwatch]::StartNew(); $txt = "$(Pf fence list)"; $ms = $sw.ElapsedMilliseconds
  Start-Sleep -Seconds 40
  $pids = @(Get-Process pecofence -ErrorAction SilentlyContinue | ForEach-Object Id) -join ','
  Set-Content "$PfRun\uac-wait-long.txt" 'x'
  $line = ''
  for ($i = 0; $i -lt 60 -and -not $line; $i++) { Start-Sleep -Seconds 1; $new = @(RaLog 'run as administrator: '); if ($new.Count -gt $before) { $line = $new[-1] } }
  Remove-Item "$PfRun\uac-wait-long.txt" -ErrorAction SilentlyContinue
  Start-Sleep -Seconds 1
  # The checks come after the prompt: a failed one takes a picture, which the secure desktop refuses.
  Check 'fence list answers with the prompt up' ($txt -match 'Work' -and $ms -lt 5000) "$ms ms: $($txt.Substring(0, [Math]::Min(90, $txt.Length)))"
  # The hang watch's own lines: other lines of the log name the UI thread too ("listed off the UI thread").
  $hang = @(RaLog 'UI thread (still )?not responding')
  Check 'after 43 s at the prompt PecoFence is the same process and the hang watch wrote nothing' ($pids -eq "$pid0" -and $hang.Count -eq 0) "process $pids (was $pid0); hang watch lines: $($hang.Count)"
  Check 'refused after the wait: logged as a cancel' ($line -match 'run as administrator: cancelled') "$line"
}
