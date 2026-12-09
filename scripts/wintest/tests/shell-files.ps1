# Windows' file operations on a folder run in the shell helper (plan-rest.md, step 4): a copy,
# move, delete, recycle or rename of a folder, and the Recycle Bin emptied, are done by
# pecofence-shell.exe --verb files, because Windows asks the copy hooks of other programs about
# a folder inside the process that runs the operation. PecoFence's log says "ran in helper"
# (what=files) with the process for each one, and never "done in pecofence.exe"; on a box with real
# programs (tests/real-programs.sh) the module guard finds none of their modules in pecofence.exe.
# What is measured goes to shots\shell-files.tsv.
#   W  Delete (the foreground stays with the fence), Shift+Delete and the asked delete (Windows'
#      question is the helper's, at its place, in front; a click on the fence brings it to the
#      front again), Ctrl+C / Ctrl+V of a folder and Ctrl+Z, a folder pasted and a cut one, a
#      folder dragged onto a folder and Ctrl+Z, a folder pasted where its name exists
#   L  a folder of 20,000 files pasted: the progress window comes to the front although a key
#      was pressed meanwhile, Esc stops the copy; a whole copy stands longer than the 30 s limit
#   U  Ctrl+Z in the fence after the helper has ended brings a deleted folder back
#   K  the helper ended after its first item: PecoFence runs, the log says that the outcome is
#      not known, and the Ctrl+Z that waited undoes nothing (not the step before either)
#   P  a rename that Windows refuses (a folder pf may not rename): the helper asks, the box
#      stands 40 s without being ended; the Recycle Bin emptied in the helper
#   F  (run.sh --extra target/wintest-shellext) the test extension as a copy hook that crashes,
#      and one that never returns: PecoFence is the same process, the next Delete works; the
#      helper held still right after its start is ended at the 30 s limit
#   T  times: ten Deletes on folders in a row find the process of the one before
#   run.sh --var Part=W ... (default: WLUKPT; F needs --extra)
trap { PfTrap $_; continue }
if (-not $Part) { $Part = 'WLUKPT' }
$Src = "$PfRun\sfsrc"
if ($Part -match '[KF]') { $PfAllowLogErrors = $true }
Add-Type -AssemblyName Microsoft.VisualBasic
Add-Type @'
using System; using System.Runtime.InteropServices; using System.Diagnostics;
public static class Sf {
  [DllImport("shell32.dll")] static extern void SHGetSetSettings(IntPtr ss, uint mask, bool set);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern bool IsWindowEnabled(IntPtr h);
  [DllImport("ntdll.dll")] static extern int NtSuspendProcess(IntPtr h);
  // Every thread of the process stands still, as inside a module that hangs while the process starts.
  public static bool Suspend(int pid) { try { using (var p = Process.GetProcessById(pid)) { return NtSuspendProcess(p.Handle) == 0; } } catch { return false; } }
  [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(long p);
  [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr h, uint flags);
  public static IntPtr RootAt(int x, int y) { return GetAncestor(WindowFromPoint(((long)y << 32) | (uint)x), 2); }
  public static bool ConfirmRecycle(bool on) {
    IntPtr p = Marshal.AllocHGlobal(64);
    for (int i = 0; i < 64; i++) Marshal.WriteByte(p, i, 0);
    SHGetSetSettings(p, 0x8000, false);
    int bits = Marshal.ReadInt32(p); bool was = (bits & 4) == 0;
    Marshal.WriteInt32(p, on ? (bits & ~4) : (bits | 4));
    SHGetSetSettings(p, 0x8000, true);
    Marshal.FreeHGlobal(p);
    return was;
  }
  public static string Proc(IntPtr h) {
    uint pid; GetWindowThreadProcessId(h, out pid);
    try { return Process.GetProcessById((int)pid).ProcessName; } catch { return "?"; }
  }
}
'@
function Note($what, $value) { "$Part" + [char]9 + $what + [char]9 + $value | Add-Content "$PfShots\shell-files.tsv" -Encoding UTF8; Log "SF $($what): $value" }
function Running() { return $null -ne (Get-Process pecofence -ErrorAction SilentlyContinue) }
# The foreground window: class, shows, process.
function Front() { $h = [L]::GetForegroundWindow(); $c = [L]::Cls($h); if (-not [G]::IsWindowVisible($h)) { $c = "$c(hidden)" }; return "$c/$([Sf]::Proc($h))" }
function FrontTrail($ms) {
  $trail = @(); $sw = [Diagnostics.Stopwatch]::StartNew()
  while ($sw.ElapsedMilliseconds -lt $ms) {
    $f = Front
    if (-not $trail.Count -or ($trail[-1] -replace '^\d+:', '') -ne $f) { $trail += "$($sw.ElapsedMilliseconds):$f" }
    Start-Sleep -Milliseconds 15
  }
  return $trail
}
# The visible top-level windows of pecofence.exe and pecofence-shell.exe that Windows made: class, process, rect.
function OpWins() {
  $out = @()
  foreach ($cls in '#32770', 'OperationStatusWindow') {
    foreach ($h in @([W]::Tops($cls))) {
      $p = [Sf]::Proc($h)
      if ($p -like 'pecofence*' -and [G]::IsWindowVisible($h)) { $r = Rect $h; $out += [pscustomobject]@{ h = $h; cls = $cls; proc = $p; rect = "$($r.L),$($r.T),$($r.R - $r.L)x$($r.B - $r.T)"; text = [W]::Title($h) } }
    }
  }
  return $out
}
function WaitOpWin($sec = 6) { for ($i = 0; $i -lt $sec * 20; $i++) { $w = @(OpWins); if ($w.Count) { return $w[0] }; Start-Sleep -Milliseconds 50 }; return $null }
function FenceRect() { return (FenceGet 'SF').windowRect }
function BlankPt() { $r = FenceRect; return @([int]($r.x + $r.w - 40), [int]($r.y + $r.h - 40)) }
function FenceHwnd() { $r = FenceRect; return [Sf]::RootAt([int]($r.x + $r.w - 40), [int]($r.y + $r.h - 40)) }
function ToFence([string[]]$paths) { Pf item move $paths --to SF | Out-Null; Start-Sleep -Milliseconds 1500 }
function MakeDir($dir, $count = 1) { New-Item -ItemType Directory -Force $dir | Out-Null; $b = [byte[]](1..1024 | ForEach-Object { 65 }); for ($i = 0; $i -lt $count; $i++) { [IO.File]::WriteAllBytes("$dir\f$i.bin", $b) }; return $dir }
function ClipSet([string[]]$paths, [bool]$cut) {
  $d = New-Object Windows.Forms.DataObject
  $list = New-Object Collections.Specialized.StringCollection; foreach ($p in $paths) { $list.Add($p) | Out-Null }
  $d.SetFileDropList($list)
  $fx = if ($cut) { 2 } else { 5 }
  $d.SetData('Preferred DropEffect', (New-Object IO.MemoryStream (, [byte[]]@($fx, 0, 0, 0))))
  [Windows.Forms.Clipboard]::SetDataObject($d, $true)
}
function Sel($name) { $p = ItemPt 'SF' $name; if ($p) { [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 500 } else { Log "Sel: no '$name' in SF" }; return $p }
# Milliseconds until $test is true (at most $sec seconds; -1: never).
function Until([scriptblock]$test, $sec = 10) { $sw = [Diagnostics.Stopwatch]::StartNew(); while ($sw.ElapsedMilliseconds -lt $sec * 1000) { if (& $test) { return $sw.ElapsedMilliseconds }; Start-Sleep -Milliseconds 5 }; return -1 }
# The log lines since line $n that tell where an operation ran.
function OpLines($n) { return @(Get-Content (PfLogPath) -Encoding UTF8 | Select-Object -Skip $n | Where-Object { $_ -match 'ran in helper|done in pecofence.exe|single-shot|files: |progress window came|shell delete|placed into folder|files transferred|pasted duplicates|undo|helper ended|not known' }) }
function LogN() { return @(Get-Content (PfLogPath) -Encoding UTF8).Count }
function Helpers() { return @(Get-CimInstance Win32_Process -Filter "Name='pecofence-shell.exe'" | ForEach-Object { "$($_.ProcessId):$(($_.CommandLine -replace '^.*pecofence-shell.exe"?\s*', '') -replace '--dumps.*$', '')" }) }
function Setup([string[]]$dirs) {
  CloseWindows
  New-Item -ItemType Directory -Force $Src | Out-Null
  Set-Culture en-US
  PfStart
  Pf settings set featureTips false | Out-Null
  ClearFences | Out-Null
  Pf fence create --title SF --rect '620,40,900,440' | Out-Null
  Start-Sleep -Seconds 2
  $made = @(); foreach ($d in $dirs) { $made += (MakeDir "$PfDesk\$d" 3) }
  if ($made) { Start-Sleep -Seconds 2; ToFence $made }
  $null = PfWaitLog 'shell menu prewarmed|shell menu prewarm failed|shell menu not prewarmed' 60
  Start-Sleep -Seconds 2
  $script:ModSeen = @{}
}
function Mods($what) {
  ModLook $what
  $new = @($script:ModSeen.Values | Where-Object { $_.path -notlike "$env:SystemRoot\*" -and $_.path -notlike "$PfApp\*" } | ForEach-Object { [IO.Path]::GetFileName($_.path) })
  Note "modules in pecofence.exe after $what" "$($new.Count): $($new -join ', ')"
}

# The test extension (tools/shellext-fault) for pf: a copy hook for folders and, under
# DragDropHandlers, a handler of the menu of a right-button drop.
$ExtDir = "$PfRun\ext"
$ExtClsid = '{7C0F1E5A-51B6-4E0C-9C55-70F5C0F3A167}'
# An elevated process does not read the user's COM classes: in an elevated job (run-hyperv.sh --elevated)
# the class is registered for the machine, or the elevated helper never loads the extension.
$ExtCls = if (([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { 'HKLM' } else { 'HKCU' }
$ExtKeys = @(
  'HKCU\Software\Classes\Directory\shellex\CopyHookHandlers\PfFaultTest',
  'HKCU\Software\Classes\Directory\shellex\DragDropHandlers\PfFaultTest',
  'HKCU\Software\Classes\Folder\shellex\DragDropHandlers\PfFaultTest')
function ExtRegister() {
  New-Item -ItemType Directory -Force $ExtDir | Out-Null
  Copy-Item "$PfExtra\pf_shellext_fault.dll" $ExtDir -Force
  & reg.exe add "$ExtCls\Software\Classes\CLSID\$ExtClsid" /ve /d 'PecoFence fault test' /f | Out-Null
  & reg.exe add "$ExtCls\Software\Classes\CLSID\$ExtClsid\InprocServer32" /ve /d "$ExtDir\pf_shellext_fault.dll" /f | Out-Null
  & reg.exe add "$ExtCls\Software\Classes\CLSID\$ExtClsid\InprocServer32" /v ThreadingModel /d Apartment /f | Out-Null
  foreach ($k in $ExtKeys) { & reg.exe add $k /ve /d $ExtClsid /f | Out-Null }
}
function ExtUnregister() {
  foreach ($k in $ExtKeys) { & reg.exe delete $k /f 2>$null | Out-Null }
  & reg.exe delete "$ExtCls\Software\Classes\CLSID\$ExtClsid" /f 2>$null | Out-Null
}
function ExtFault($text) { if ($text) { Set-Content "$ExtDir\fault.txt" $text -Encoding ASCII } else { Remove-Item "$ExtDir\fault.txt" -ErrorAction SilentlyContinue } }
# The calls the extension wrote down since line $n, as "host entry" with their count.
function ExtCalls($n = 0) {
  if (-not (Test-Path "$ExtDir\calls.log")) { return '' }
  return (@(Get-Content "$ExtDir\calls.log" | Select-Object -Skip $n | ForEach-Object { if ($_ -match 'host=(\S+) pid=\d+ tid=\d+ (\S+)') { "$($Matches[1]) $($Matches[2])" } } | Group-Object | ForEach-Object { "$($_.Count) x $($_.Name)" }) -join '; ')
}
function ExtN() { if (Test-Path "$ExtDir\calls.log") { return @(Get-Content "$ExtDir\calls.log").Count }; return 0 }

if ($Part -match 'W') {
  Case 'W: Delete, Shift+Delete, the asked delete, copies and moves of a folder'
  Setup @('sf del1', 'sf del2', 'sf del3', 'sf del4', 'sf del5', 'sf sdel', 'sf ask', 'sf copy', 'sf into', 'sf target', 'sf same')
  $lnW = LogN; $trails = @()
  $was = [Sf]::ConfirmRecycle($false)
  Note 'helper processes at rest' ((Helpers) -join ' | ')
  # Delete on a folder: the time until it is gone, what is in front meanwhile.
  foreach ($n in 1..3) {
    $null = Sel "sf del$n"; $ln = LogN
    [G]::Press(0x2E)
    $trail = @(FrontTrail 700); $trails += $trail
    $gone = Until { -not (Test-Path "$PfDesk\sf del$n") } 8
    Start-Sleep -Milliseconds 1200
    Note "Delete on a folder ($n): in front for 700 ms" ($trail -join ' > ')
    Note "Delete on a folder ($n): gone after the trail (ms, 0 = within it)" $gone
    Note "Delete on a folder ($n): log" ((OpLines $ln | ForEach-Object { ($_ -replace '^\S+\s+\S+\s+', '') }) -join ' || ')
  }
  # The time alone, without the watching: key to the folder gone.
  foreach ($n in 4..5) {
    $null = Sel "sf del$n"
    [G]::Press(0x2E)
    $gone = Until { -not (Test-Path "$PfDesk\sf del$n") } 8
    Note "Delete on a folder ($n): ms from the key to the folder gone" $gone
    Start-Sleep -Milliseconds 1500
  }
  Mods 'Delete on folders'
  Check 'W the five folders are deleted and PecoFence runs' ((Running) -and -not (Test-Path "$PfDesk\sf del1") -and -not (Test-Path "$PfDesk\sf del5")) "running=$(Running)"
  $away = @($trails | Where-Object { ($_ -replace '^\d+:', '') -ne 'PecoFence.Fence/pecofence' })
  Check 'W the fence keeps the foreground while Windows deletes a folder (its hidden progress window never has the keys)' ($away.Count -eq 0) "in front meanwhile: $($away -join ' > ')"

  # Shift+Delete: Windows' question, where it stands, whether the fence takes input meanwhile.
  $null = Sel 'sf sdel'; $ln = LogN
  Chord 0x10 0x2E
  $w = WaitOpWin 6
  Start-Sleep -Milliseconds 600
  $fh = FenceHwnd; $asked = Front; $enabled = [Sf]::IsWindowEnabled($fh)
  Note 'Shift+Delete on a folder: the question' "$(if ($w) { "$($w.cls) of $($w.proc) at $($w.rect)" } else { 'none' }); in front: $asked; fence rect $((FenceRect | ForEach-Object { "$($_.x),$($_.y),$($_.w)x$($_.h)" })); fence enabled=$enabled"
  Shot 'sf-shift-delete-question'
  # A click on the fence while the question stands, then what is in front.
  $p = BlankPt; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 600
  $clicked = Front
  Note 'Shift+Delete on a folder: in front after a click on the fence' $clicked
  Shot 'sf-shift-delete-after-click'
  if ($w) { [G]::SetForegroundWindow($w.h) | Out-Null; Start-Sleep -Milliseconds 300; [G]::Press(0x59) }
  $gone = Until { -not (Test-Path "$PfDesk\sf sdel") } 8
  Start-Sleep -Milliseconds 1000
  Note 'Shift+Delete on a folder: gone after Yes (ms)' "$gone; in front then: $(Front); log: $((OpLines $ln | ForEach-Object { ($_ -replace '^\S+\s+\S+\s+', '') }) -join ' || ')"
  Check 'W Shift+Delete asked and deleted the folder' ($w -and $gone -ge 0) "question=$([bool]$w) gone=$gone"
  Check 'W the question of Shift+Delete is the helper''s, in front, and the fence takes input meanwhile' ($w -and $w.proc -eq 'pecofence-shell' -and $asked -eq '#32770/pecofence-shell' -and $enabled) "question of '$($w.proc)'; in front $asked; fence enabled=$enabled"
  Check 'W a click on the fence brings the question to the front again' ($clicked -eq '#32770/pecofence-shell') "in front after the click: $clicked"

  # Delete with Windows' confirmation on.
  [Sf]::ConfirmRecycle($true) | Out-Null
  $null = Sel 'sf ask'; $ln = LogN
  [G]::Press(0x2E)
  $w = WaitOpWin 6
  Start-Sleep -Milliseconds 600
  Note 'Delete with the confirmation on: the question' "$(if ($w) { "$($w.cls) of $($w.proc) at $($w.rect)" } else { 'none' }); in front: $(Front); fence enabled=$([Sf]::IsWindowEnabled((FenceHwnd)))"
  Shot 'sf-ask-question'
  [G]::Press(0x59)
  $gone = Until { -not (Test-Path "$PfDesk\sf ask") } 8
  Start-Sleep -Milliseconds 1000
  Note 'Delete with the confirmation on: gone after Yes (ms)' "$gone; in front then: $(Front)"
  [Sf]::ConfirmRecycle($false) | Out-Null
  Check 'W the asked delete deleted the folder, its question the helper''s' ($w -and $w.proc -eq 'pecofence-shell' -and $gone -ge 0) "question of '$(if ($w) { $w.proc })' gone=$gone"

  # Ctrl+C and Ctrl+V of a folder within the fence: the copy beside it.
  $null = Sel 'sf copy'; Chord 0x11 0x43; Start-Sleep -Milliseconds 400
  $p = BlankPt; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 400; $ln = LogN
  Chord 0x11 0x56
  $trail = @(FrontTrail 700)
  $there = Until { Test-Path "$PfDesk\sf copy - Copy" } 8
  Start-Sleep -Milliseconds 1500
  Note 'Ctrl+V of a folder in its own folder: in front for 700 ms' ($trail -join ' > ')
  Note 'Ctrl+V of a folder in its own folder: copy there after the trail (ms)' "$there; in the fence: $(ItemFence 'sf copy - Copy'); log: $((OpLines $ln | ForEach-Object { ($_ -replace '^\S+\s+\S+\s+', '') }) -join ' || ')"
  Check 'W the folder was copied beside itself' ($there -ge 0) "$there"
  # Ctrl+Z takes the copy back.
  $ln = LogN; Chord 0x11 0x5A
  $gone = Until { -not (Test-Path "$PfDesk\sf copy - Copy") } 8
  Start-Sleep -Milliseconds 1000
  Note 'Ctrl+Z after that paste: the copy gone (ms)' "$gone; log: $((OpLines $ln | ForEach-Object { ($_ -replace '^\S+\s+\S+\s+', '') }) -join ' || ')"
  Check 'W Ctrl+Z took the copy back' ($gone -ge 0) "$gone"

  # A folder from another place pasted (copy), then one cut and pasted (move).
  $null = MakeDir "$Src\sf far" 3; $null = MakeDir "$Src\sf cut" 3
  ClipSet @("$Src\sf far") $false
  $p = BlankPt; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 400; $ln = LogN
  $sw = [Diagnostics.Stopwatch]::StartNew(); Chord 0x11 0x56
  $there = Until { Test-Path "$PfDesk\sf far\f2.bin" } 8
  Start-Sleep -Milliseconds 1500
  Note 'Ctrl+V of a folder from another folder: ms from the key to the folder there' "$there; in the fence: $(ItemFence 'sf far'); log: $((OpLines $ln | ForEach-Object { ($_ -replace '^\S+\s+\S+\s+', '') }) -join ' || ')"
  ClipSet @("$Src\sf cut") $true
  $p = BlankPt; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 400; $ln = LogN
  Chord 0x11 0x56
  $there = Until { (Test-Path "$PfDesk\sf cut\f2.bin") -and -not (Test-Path "$Src\sf cut") } 8
  Start-Sleep -Milliseconds 1500
  Note 'Ctrl+V of a cut folder: ms from the key to the folder moved' "$there; in the fence: $(ItemFence 'sf cut'); log: $((OpLines $ln | ForEach-Object { ($_ -replace '^\S+\s+\S+\s+', '') }) -join ' || ')"
  Check 'W the two folders from elsewhere are in the fence' ((ItemFence 'sf far') -eq 'SF' -and (ItemFence 'sf cut') -eq 'SF') "far in '$(ItemFence 'sf far')', cut in '$(ItemFence 'sf cut')'"

  # A folder dragged onto a folder.
  $a = ItemPt 'SF' 'sf into'; $b = ItemPt 'SF' 'sf target'; $ln = LogN
  DragTo $a[0] $a[1] $b[0] $b[1]
  $there = Until { Test-Path "$PfDesk\sf target\sf into" } 8
  Start-Sleep -Milliseconds 1500
  Note 'a folder dragged onto a folder: moved after the drop (ms)' "$there; in front: $(Front); log: $((OpLines $ln | ForEach-Object { ($_ -replace '^\S+\s+\S+\s+', '') }) -join ' || ')"
  Check 'W the folder went into the folder' ($there -ge 0) "$there"
  $ln = LogN; Chord 0x11 0x5A
  $back = Until { Test-Path "$PfDesk\sf into" } 10
  Start-Sleep -Milliseconds 1500
  Note 'Ctrl+Z after the move into the folder: back (ms)' "$back; log: $((OpLines $ln | ForEach-Object { ($_ -replace '^\S+\s+\S+\s+', '') }) -join ' || ')"
  Check 'W Ctrl+Z brought the folder back out' ($back -ge 0) "$back"

  # A name that exists: a folder of the same name, with a file of the same name inside, pasted.
  $null = MakeDir "$Src\sf same" 3
  ClipSet @("$Src\sf same") $false
  $p = BlankPt; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 400; $ln = LogN
  Chord 0x11 0x56
  $w = WaitOpWin 8
  Start-Sleep -Milliseconds 800
  $sameFront = Front
  Note 'a folder pasted where its name exists: the question' "$(if ($w) { "$($w.cls) of $($w.proc) at $($w.rect) '$($w.text)'" } else { 'none' }); in front: $sameFront; fence enabled=$([Sf]::IsWindowEnabled((FenceHwnd)))"
  Shot 'sf-name-exists'
  [G]::Press(0x1B)
  Start-Sleep -Milliseconds 2000
  Note 'a folder pasted where its name exists: after Esc' "windows left: $(@(OpWins).Count); in front: $(Front); log: $((OpLines $ln | ForEach-Object { ($_ -replace '^\S+\s+\S+\s+', '') }) -join ' || ')"
  for ($i = 0; $i -lt 3 -and @(OpWins).Count; $i++) { [G]::Press(0x1B); Start-Sleep -Milliseconds 800 }
  Check 'W the paste over an existing name asked, in the helper, in front' ($w -and $w.proc -eq 'pecofence-shell' -and $sameFront -eq 'OperationStatusWindow/pecofence-shell') "question of '$(if ($w) { $w.proc })'; in front $sameFront"
  $ran = @(Get-Content (PfLogPath) -Encoding UTF8 | Select-Object -Skip $lnW | Where-Object { $_ -match 'ran in helper what="?files' })
  $here = @(Get-Content (PfLogPath) -Encoding UTF8 | Select-Object -Skip $lnW | Where-Object { $_ -match 'done in pecofence\.exe' })
  Check 'W every operation on a folder ran in the helper (the log names its process), none in pecofence.exe' ($ran.Count -ge 13 -and $here.Count -eq 0) "ran in helper: $($ran.Count) lines; done in pecofence.exe: $($here.Count)"
  Mods 'part W'
  Note 'helper processes at the end' ((Helpers) -join ' | ')
  [Sf]::ConfirmRecycle($was) | Out-Null
}

if ($Part -match 'L') {
  Case 'L: a folder of 20,000 files pasted'
  Setup @()
  $many = 20000
  $null = MakeDir "$Src\sf many" $many
  foreach ($how in 'esc', 'whole') {
    ClipSet @("$Src\sf many") $false
    $p = BlankPt; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 500; $ln = LogN
    $sw = [Diagnostics.Stopwatch]::StartNew(); Chord 0x11 0x56
    $trail = @(FrontTrail 400)
    [G]::Press(0x20)
    $w = $null
    for ($i = 0; $i -lt 300 -and -not $w; $i++) { Start-Sleep -Milliseconds 50; $w = @(OpWins | Where-Object { $_.cls -eq 'OperationStatusWindow' }) | Select-Object -First 1 }
    $shownAt = $sw.ElapsedMilliseconds
    Start-Sleep -Milliseconds 1200
    Note "long copy ($how): in front for the first 400 ms" ($trail -join ' > ')
    $shown = Front
    Note "long copy ($how): the progress window" "$(if ($w) { "$($w.proc) at $($w.rect), on screen $shownAt ms after the key" } else { 'none' }); in front 1.2 s later: $shown; fence enabled=$([Sf]::IsWindowEnabled((FenceHwnd)))"
    Check "L ($how) the progress window is the helper's and comes to the front, a key pressed meanwhile or not" ($w -and $w.proc -eq 'pecofence-shell' -and $shown -eq 'OperationStatusWindow/pecofence-shell') "window of '$(if ($w) { $w.proc })'; in front $shown"
    Shot "sf-long-$how"
    if ($how -eq 'esc') {
      $at = if (Test-Path "$PfDesk\sf many") { @([IO.Directory]::GetFiles("$PfDesk\sf many")).Count } else { 0 }
      [G]::Press(0x1B)
      $goneMs = Until { @(OpWins).Count -eq 0 } 20
      Start-Sleep -Seconds 3
      $n1 = if (Test-Path "$PfDesk\sf many") { @([IO.Directory]::GetFiles("$PfDesk\sf many")).Count } else { 0 }
      Note 'long copy (esc): after Esc' "window gone after $goneMs ms; files at the key $at, 3 s later $n1 of $many; in front: $(Front); helpers: $((Helpers) -join ' | ')"
      Note 'long copy (esc): log' ((OpLines $ln | ForEach-Object { ($_ -replace '^\S+\s+\S+\s+', '') }) -join ' || ')
      Check 'L Esc stopped the copy and PecoFence runs' ($w -and $goneMs -ge 0 -and $n1 -lt $many -and (Running)) "window=$([bool]$w) gone=$goneMs files=$n1"
    } else {
      $goneMs = Until { @(OpWins).Count -eq 0 } 240
      $whole = $sw.ElapsedMilliseconds
      Start-Sleep -Seconds 3
      $n1 = if (Test-Path "$PfDesk\sf many") { @([IO.Directory]::GetFiles("$PfDesk\sf many")).Count } else { 0 }
      Note 'long copy (whole): the copy' "took $whole ms; files $n1 of $many; in the fence: $(ItemFence 'sf many'); in front: $(Front); helpers: $((Helpers) -join ' | ')"
      Note 'long copy (whole): log' ((OpLines $ln | ForEach-Object { ($_ -replace '^\S+\s+\S+\s+', '') }) -join ' || ')
      Check 'L the whole folder was copied into the fence, the helper not ended at its 30 s limit' ($n1 -eq $many -and (ItemFence 'sf many') -eq 'SF' -and $whole -gt 30000) "files=$n1 fence='$(ItemFence 'sf many')' took $whole ms"
    }
    for ($i = 0; $i -lt 3 -and @(OpWins).Count; $i++) { [G]::Press(0x1B); Start-Sleep -Milliseconds 800 }
    if (Test-Path "$PfDesk\sf many") { [IO.Directory]::Delete("$PfDesk\sf many", $true) }
    Start-Sleep -Seconds 2
  }
  Mods 'part L'
  [IO.Directory]::Delete("$Src\sf many", $true)
}

if ($Part -match 'U') {
  Case 'U: Ctrl+Z after the process that ran the operation has ended'
  Setup @('sf u1', 'sf u2')
  [Sf]::ConfirmRecycle($false) | Out-Null
  # PecoFence's own Ctrl+Z after a delete: it asks Windows to undo.
  $null = Sel 'sf u1'; [G]::Press(0x2E)
  $gone = Until { -not (Test-Path "$PfDesk\sf u1") } 8
  Start-Sleep -Seconds 4
  Note 'after Delete on a folder: helper processes 4 s later' ((Helpers) -join ' | ')
  $ln = LogN; Chord 0x11 0x5A
  $back = Until { Test-Path "$PfDesk\sf u1\f2.bin" } 15
  Start-Sleep -Seconds 2
  Note 'Ctrl+Z in the fence after the delete of a folder: back (ms)' "$back; in the fence: $(ItemFence 'sf u1'); log: $((OpLines $ln | ForEach-Object { ($_ -replace '^\S+\s+\S+\s+', '') }) -join ' || ')"
  Check 'U Ctrl+Z in the fence brought the deleted folder back' ($gone -ge 0 -and $back -ge 0) "gone=$gone back=$back"
  Mods 'part U'
}

if ($Part -match 'K') {
  Case 'K: the process ended after its first item'
  Setup @('sf old')
  # An older step of Ctrl+Z: a folder renamed in the fence.
  $null = Sel 'sf old'; [G]::Press(0x71); Start-Sleep -Milliseconds 700; [G]::Type('sf new'); [G]::Press(0x0D); Start-Sleep -Seconds 2
  Note 'the older step: the folder renamed' "sf new there=$(Test-Path "$PfDesk\sf new")"
  $null = MakeDir "$Src\sf k1" 4000; $null = MakeDir "$Src\sf k2" 12000
  ClipSet @("$Src\sf k1", "$Src\sf k2") $false
  $p = BlankPt; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 500; $ln = LogN
  Chord 0x11 0x56
  # The first folder whole and the second begun: the first item is done.
  $first = Until { (Test-Path "$PfDesk\sf k2") -and @([IO.Directory]::GetFiles("$PfDesk\sf k1")).Count -eq 4000 } 120
  $p = BlankPt; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 300
  Chord 0x11 0x5A
  Start-Sleep -Milliseconds 500
  $files = @(Get-CimInstance Win32_Process -Filter "Name='pecofence-shell.exe'" | Where-Object { $_.CommandLine -match '--verb files' })
  foreach ($f in $files) { Stop-Process -Id $f.ProcessId -Force }
  Note 'the copy of two folders: first item done after (ms); processes ended by the steps' "$first; $($files.Count)"
  if (-not $files.Count) { $null = Until { @(OpWins).Count -eq 0 } 120 }
  Start-Sleep -Seconds 5
  $k2 = if (Test-Path "$PfDesk\sf k2") { @([IO.Directory]::GetFiles("$PfDesk\sf k2")).Count } else { 0 }
  Note 'after that: the older step' "sf new there=$(Test-Path "$PfDesk\sf new") sf old there=$(Test-Path "$PfDesk\sf old"); k1 there=$(Test-Path "$PfDesk\sf k1") in '$(ItemFence 'sf k1')'; k2 files $k2; PecoFence runs=$(Running); windows left: $(@(OpWins).Count)"
  $said = (OpLines $ln | ForEach-Object { ($_ -replace '^\S+\s+\S+\s+', '') }) -join ' || '
  $kept = (Test-Path "$PfDesk\sf new") -and -not (Test-Path "$PfDesk\sf old")
  Note 'after that: log' $said
  Shot 'sf-killed'
  # Ctrl+Z now: what it undoes.
  $ln = LogN; Chord 0x11 0x5A; Start-Sleep -Seconds 4
  Note 'Ctrl+Z after that' "sf new there=$(Test-Path "$PfDesk\sf new") sf old there=$(Test-Path "$PfDesk\sf old"); k1 there=$(Test-Path "$PfDesk\sf k1"); log: $((OpLines $ln | ForEach-Object { ($_ -replace '^\S+\s+\S+\s+', '') }) -join ' || ')"
  Check 'K PecoFence runs after the process ended' (Running) ''
  Check 'K the log says that the outcome is not known, and the Ctrl+Z that waited undid nothing' ($said -match 'not known' -and $said -match 'undoes nothing' -and $kept) "the older step kept=$kept; log: $said"
  foreach ($d in "$PfDesk\sf k1", "$PfDesk\sf k2", "$Src\sf k1", "$Src\sf k2") { if (Test-Path $d) { [IO.Directory]::Delete($d, $true) } }
}

if ($Part -match 'P') {
  Case 'P: a rename Windows refuses, and the Recycle Bin emptied'
  Setup @()
  $inbox = "$((@(PfJson fence list) | Where-Object { $_ -and $_.kind -eq 'inbox' } | Select-Object -First 1).title)"
  # A folder pf may not rename: the folder above it denies pf the removal of what it holds, and
  # the folder itself denies its own.
  $locked = "$PfRun\sf locked"
  New-Item -ItemType Directory -Force "$locked\sf inner" | Out-Null
  & icacls.exe "$locked\sf inner" /deny ($env:USERNAME + ':(DE)') | Out-Null
  & icacls.exe $locked /deny ($env:USERNAME + ':(DC)') | Out-Null
  Pf fence create --portal $locked --rect '620,500,560,300' | Out-Null
  Start-Sleep -Seconds 3
  $p = ItemPt 'sf locked' 'sf inner'; $ln = LogN
  if ($p) { [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 500 }
  [G]::Press(0x71); Start-Sleep -Milliseconds 700; [G]::Type('sf renamed'); [G]::Press(0x0D)
  $w = WaitOpWin 10
  Start-Sleep -Milliseconds 800
  $front = Front
  Note 'a folder that pf may not rename: the box of Windows' "$(if ($w) { "$($w.cls) of $($w.proc) at $($w.rect) '$($w.text)'" } else { 'none' }); in front: $front"
  Shot 'sf-rename-box'
  Check 'P the refused rename is asked about by Windows, in the helper, in front' ($w -and $w.proc -eq 'pecofence-shell' -and $front -like '*/pecofence-shell') "box of '$(if ($w) { $w.proc })'; in front $front"
  Start-Sleep -Seconds 40
  $still = @(OpWins | ForEach-Object { "$($_.cls)/$($_.proc)" }) -join ', '
  Note 'the box 40 s later' "windows: $still; helpers: $((Helpers) -join ' | ')"
  Check 'P the box stands for 40 s: the helper is not ended while a window of Windows waits for the person' ($still -match 'pecofence-shell') $still
  $w = @(OpWins) | Select-Object -First 1
  if ($w) { [G]::SetForegroundWindow($w.h) | Out-Null; Start-Sleep -Milliseconds 300 }
  [G]::Press(0x1B); Start-Sleep -Seconds 3
  for ($i = 0; $i -lt 3 -and @(OpWins).Count; $i++) { [G]::Press(0x1B); Start-Sleep -Milliseconds 800 }
  $said = (OpLines $ln | ForEach-Object { ($_ -replace '^\S+\s+\S+\s+', '') }) -join ' || '
  Note 'after Esc' "windows: $(@(OpWins).Count); in front: $(Front); log: $said"
  Check 'P the rename ran in the helper and was given up at Esc' ($said -match 'files: the helper''s answer verb="?rename' -and (Test-Path "$locked\sf inner")) $said
  & icacls.exe $locked /remove:d $env:USERNAME | Out-Null
  & icacls.exe "$locked\sf inner" /remove:d $env:USERNAME | Out-Null
  Pf fence delete 'sf locked' | Out-Null
  # The Recycle Bin emptied with a folder in it.
  $null = MakeDir "$Src\sf bin" 5
  [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteDirectory("$Src\sf bin", 'OnlyErrorDialogs', 'SendToRecycleBin')
  Start-Sleep -Seconds 1
  $ln = LogN
  $m = RClickItem $inbox 'Recycle Bin'
  $picked = ($m -ne [IntPtr]::Zero) -and (MenuPick '^Empty Recycle Bin' $m)
  $w = WaitOpWin 8
  Start-Sleep -Milliseconds 600
  $front = Front
  Note 'Empty Recycle Bin: the question' "$(if ($w) { "$($w.cls) of $($w.proc) at $($w.rect)" } else { 'none' }); picked=$picked; in front: $front"
  [G]::Press(0x59); Start-Sleep -Seconds 4
  $said = (OpLines $ln | ForEach-Object { ($_ -replace '^\S+\s+\S+\s+', '') }) -join ' || '
  Note 'Empty Recycle Bin: log' $said
  Check 'P the Recycle Bin is emptied in the helper, its question in front' ($picked -and $w -and $w.proc -eq 'pecofence-shell' -and $front -eq '#32770/pecofence-shell' -and $said -match 'files: the helper''s answer verb="?empty') "picked=$picked question of '$(if ($w) { $w.proc })' in front $front; log: $said"
}

if ($Part -match 'F') {
  Case 'F: a copy hook of another program that crashes or hangs'
  ExtRegister; ExtFault ''
  Setup @('sf f1', 'sf f2', 'sf f3', 'sf f4')
  [Sf]::ConfirmRecycle($false) | Out-Null
  $pid0 = (Get-Process pecofence | Select-Object -First 1).Id
  # No fault: the program the hook is asked in.
  $n = ExtN; $null = Sel 'sf f1'; [G]::Press(0x2E)
  $gone = Until { -not (Test-Path "$PfDesk\sf f1") } 8
  Start-Sleep -Seconds 2
  Note 'the test copy hook at Delete on a folder: asked in' "$(ExtCalls $n); gone after $gone ms"
  # It crashes.
  ExtFault 'CopyCallback'; $n = ExtN; $ln = LogN
  $null = Sel 'sf f2'; [G]::Press(0x2E)
  Start-Sleep -Seconds 7
  $now = Get-Process pecofence -ErrorAction SilentlyContinue | Select-Object -First 1
  Note 'a copy hook that crashes at Delete on a folder' "PecoFence is the same process=$($now -and $now.Id -eq $pid0); the folder is there=$(Test-Path "$PfDesk\sf f2"); calls: $(ExtCalls $n); in front: $(Front)"
  Note 'a copy hook that crashes: log' ((OpLines $ln | ForEach-Object { ($_ -replace '^\S+\s+\S+\s+', '') } | Where-Object { $_ -notmatch 'shell extension loaded' }) -join ' || ')
  Shot 'sf-hook-crash'
  Check 'F PecoFence is the same process after the copy hook crashed' ($now -and $now.Id -eq $pid0) ''
  # The next operation, with the fault gone.
  ExtFault ''; $ln = LogN
  if (-not (Running)) { PfStart; Start-Sleep -Seconds 3 }
  $null = Sel 'sf f2'; [G]::Press(0x2E)
  $gone = Until { -not (Test-Path "$PfDesk\sf f2") } 8
  Start-Sleep -Seconds 2
  Note 'the next Delete on that folder, the fault gone' "gone after $gone ms"
  Check 'F the next Delete works' ($gone -ge 0) "$gone"
  # It never returns.
  $pid0 = (Get-Process pecofence | Select-Object -First 1).Id
  ExtFault 'CopyCallback hang'; $n = ExtN; $ln = LogN
  $sw = [Diagnostics.Stopwatch]::StartNew()
  $null = Sel 'sf f3'; [G]::Press(0x2E)
  Start-Sleep -Seconds 3
  $cli = (Measure-Command { Pf fence list | Out-Null }).TotalMilliseconds
  $p = BlankPt; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 500
  Note 'while the copy hook hangs' "the command line is answered in $([int]$cli) ms; in front after a click on the fence: $(Front); helpers: $((Helpers) -join ' | ')"
  # Windows shows its progress after a second, and a window that stands has no limit: Esc on it, as a person would.
  $w = @(OpWins | Where-Object { $_.cls -eq 'OperationStatusWindow' }) | Select-Object -First 1
  Note 'while the copy hook hangs: the window of Windows' "$(if ($w) { "$($w.proc) '$($w.text)' at $($w.rect)" } else { 'none' })"
  Shot 'sf-hook-hang-window'
  if ($w) { [G]::SetForegroundWindow($w.h) | Out-Null; Start-Sleep -Milliseconds 400; [G]::Press(0x1B) }
  $wgone = Until { @(OpWins).Count -eq 0 } 20
  Note 'after Esc on that window' "the window went after $wgone ms"
  # The hook never returns, so Windows' window stays (a window that stands has no limit: it could be a
  # long copy). PecoFence goes on: a Delete on another folder runs in another process of the helper.
  $now = Get-Process pecofence -ErrorAction SilentlyContinue | Select-Object -First 1
  Note 'a copy hook that never returns at Delete on a folder' "$($sw.ElapsedMilliseconds) ms after the key: PecoFence is the same process=$($now -and $now.Id -eq $pid0); the folder is there=$(Test-Path "$PfDesk\sf f3"); helpers: $((Helpers) -join ' | ')"
  Shot 'sf-hook-hang'
  Check 'F PecoFence is the same process and answers while the copy hook hangs' ($now -and $now.Id -eq $pid0 -and $cli -lt 1000) "the command line answered in $([int]$cli) ms"
  ExtFault ''
  $ln = LogN
  $null = Sel 'sf f4'; [G]::Press(0x2E)
  $gone = Until { -not (Test-Path "$PfDesk\sf f4") } 8
  Start-Sleep -Seconds 1
  $said = (OpLines $ln | ForEach-Object { ($_ -replace '^\S+\s+\S+\s+', '') } | Where-Object { $_ -notmatch 'shell extension loaded' }) -join ' || '
  Note 'a Delete on another folder while the first hangs' "gone after $gone ms; log: $said"
  Check 'F a Delete on another folder works meanwhile, in another process of the helper' ($gone -ge 0 -and $said -match 'reused=false') "gone=$gone"
  # The process that hangs ends with PecoFence.
  PfQuit; Start-Sleep -Seconds 3
  $left = @(Helpers)
  Check 'F the helper process that hung is gone when PecoFence has quit' ($left.Count -eq 0) "left: $($left -join ' | ')"
  ExtUnregister
  # The 30 s limit of an operation that shows no window: the helper stands still right after
  # its start (every thread of it held, as inside a module that hangs while a process starts).
  Setup @('sf f5', 'sf f6')
  [Sf]::ConfirmRecycle($false) | Out-Null
  $pid0 = (Get-Process pecofence | Select-Object -First 1).Id
  $known = @(Get-Process pecofence-shell -ErrorAction SilentlyContinue | ForEach-Object { $_.Id })
  $ln = LogN
  $null = Sel 'sf f5'; [G]::Press(0x2E)
  $sw = [Diagnostics.Stopwatch]::StartNew(); $held = 0; $at = -1
  while ($sw.ElapsedMilliseconds -lt 3000 -and -not $held) {
    foreach ($q in [Diagnostics.Process]::GetProcessesByName('pecofence-shell')) { if ($known -notcontains $q.Id -and [Sf]::Suspend($q.Id)) { $held = $q.Id; $at = $sw.ElapsedMilliseconds } }
  }
  $endedMs = Until { @(Get-Content (PfLogPath) -Encoding UTF8 | Select-Object -Skip $ln | Where-Object { $_ -match 'single-shot process is ended what="?files' }).Count -ge 1 } 45
  Start-Sleep -Seconds 2
  $cli = (Measure-Command { Pf fence list | Out-Null }).TotalMilliseconds
  $now = Get-Process pecofence -ErrorAction SilentlyContinue | Select-Object -First 1
  $left = @(Get-Process pecofence-shell -ErrorAction SilentlyContinue | Where-Object { $_.Id -eq $held }).Count
  $said = @(Get-Content (PfLogPath) -Encoding UTF8 | Select-Object -Skip $ln | Where-Object { $_ -match 'its helper process ended without the answer: one notice' }).Count
  Note 'the helper held still right after its start' "held pid $held $at ms after the key; ended at a limit $endedMs ms after that; that process still there: $left; notices: $said; the folder is there=$(Test-Path "$PfDesk\sf f5"); the command line is answered in $([int]$cli) ms; log: $((OpLines $ln | ForEach-Object { ($_ -replace '^\S+\s+\S+\s+', '') }) -join ' || ')"
  Check 'F a helper that stands still is ended at the 30 s limit, with one notice, and PecoFence is the same process' ($held -and $endedMs -ge 25000 -and $left -eq 0 -and $said -eq 1 -and $now -and $now.Id -eq $pid0) "held pid $held; ended after $endedMs ms; still there: $left; notices: $said"
  Start-Sleep -Seconds 8
  $null = Sel 'sf f6'; [G]::Press(0x2E)
  $gone = Until { -not (Test-Path "$PfDesk\sf f6") } 8
  Check 'F the next Delete on a folder works after the limit' ($gone -ge 0) "$gone"
  PfQuit; Start-Sleep -Seconds 2
}

if ($Part -match 'T') {
  Case 'T: the time from the key to the folder gone or there'
  $names = @(1..10 | ForEach-Object { "sf t$_" })
  Setup $names
  [Sf]::ConfirmRecycle($false) | Out-Null
  # Looks without a pause: the time is exact to a millisecond.
  function Spin([scriptblock]$test, $sec = 8) { $sw = [Diagnostics.Stopwatch]::StartNew(); while ($sw.ElapsedMilliseconds -lt $sec * 1000) { if (& $test) { return $sw.ElapsedMilliseconds } }; return -1 }
  $times = @()
  foreach ($n in 1..10) {
    $null = Sel "sf t$n"
    [G]::Press(0x2E)
    $path = "$PfDesk\sf t$n"
    $gone = Spin { -not [IO.Directory]::Exists($path) }
    $times += $gone
    Start-Sleep -Milliseconds 2000
  }
  Note 'Delete on a folder, ten in a row 2 s apart: ms from the key to the folder gone' ($times -join ', ')
  $times = @()
  foreach ($n in 1..6) {
    $null = MakeDir "$Src\sf p$n" 3
    ClipSet @("$Src\sf p$n") $false
    $p = BlankPt; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 500
    Chord 0x11 0x56
    $path = "$PfDesk\sf p$n\f2.bin"
    $there = Spin { [IO.File]::Exists($path) }
    $times += $there
    Start-Sleep -Milliseconds 2000
  }
  Note 'Ctrl+V of a folder from another folder, six in a row: ms from the key to the folder there' ($times -join ', ')
  # After a rest of 40 s, and after PecoFence started anew.
  Start-Sleep -Seconds 40
  $null = MakeDir "$PfDesk\sf rest" 3; Start-Sleep -Seconds 2; ToFence @("$PfDesk\sf rest")
  $null = Sel 'sf rest'; [G]::Press(0x2E)
  $path = "$PfDesk\sf rest"
  Note 'Delete on a folder after 40 s without one' (Spin { -not [IO.Directory]::Exists($path) })
  PfQuit; Start-Sleep -Seconds 2
  $null = MakeDir "$PfDesk\sf first" 3
  PfStart; Start-Sleep -Seconds 6
  ToFence @("$PfDesk\sf first")
  $null = PfWaitLog 'shell menu prewarmed|shell menu prewarm failed|shell menu not prewarmed' 60
  Start-Sleep -Seconds 2
  $null = Sel 'sf first'; [G]::Press(0x2E)
  $path = "$PfDesk\sf first"
  Note 'the first Delete on a folder after a start of PecoFence' (Spin { -not [IO.Directory]::Exists($path) })
  Start-Sleep -Seconds 2
  Note 'helper processes at the end' ((Helpers) -join ' | ')
  Check 'T the folders are deleted' (-not (Test-Path "$PfDesk\sf t10") -and -not (Test-Path "$PfDesk\sf first")) ''
  $kept = @(PfLogAll | Where-Object { $_ -match 'files: the helper is asked, once' -and $_ -match 'reused=true' }).Count
  Check 'T after the first one, an operation on a folder finds the process of the one before' ($kept -ge 9) "asked of a kept process: $kept times"
}

Case 'end'
PfQuit
Get-ChildItem -LiteralPath $PfDesk -Force | Where-Object { $_.Name -like 'sf *' } | Remove-Item -Recurse -Force -ErrorAction SilentlyContinue
[Windows.Forms.Clipboard]::Clear()
