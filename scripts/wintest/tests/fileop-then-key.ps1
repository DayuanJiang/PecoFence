# A key pressed right after a file operation starts. Windows makes the operation's progress
# window (OperationStatusWindow) as the operation starts, hidden, and gives it the foreground:
# for a few hundred milliseconds a key went to that window. Esc there ended PecoFence (an
# access violation inside Windows' DUI70.dll), other keys were lost (found in round 2026-11-27;
# delete-then-key.ps1 is the Recycle Bin delete). Every operation of PecoFence that lets
# Windows show its progress window x Esc, Enter, Space x 100, 200, 300 ms after it starts:
#   paste-copy   Ctrl+V of a copied file          paste-move  Ctrl+V of a cut file
#   peek-paste   Ctrl+V in a fence during a Peek over Notepad (Esc then ends the Peek)
#   drop-in      a file dragged from File Explorer into a fence
#   into-folder  an icon dragged onto a folder in the fence
#   drag-out     an icon dragged into a File Explorer window (Explorer moves it)
#   shift-del    Shift+Delete, 是 in Windows' question, then the key
#   recycle-ask  Delete with Windows' 「显示删除确认对话框」 on, 是, then the key
#   empty-bin    清空回收站 in the bin's menu, 是, then the key
#   long         a folder of 20,000 small files pasted: the progress window shows and is in
#                front, Esc stops the copy; again, and the window's own ✕ stops it
#   long-delete  3,000 files of a folder fence selected and deleted to the Recycle Bin: the
#                progress window shows and is in front, Esc stops the delete; again with its ✕
#   away         the hidden progress window does not keep the foreground: after a drop from File
#                Explorer the fence the file was dropped on is in front (as the target of a drop
#                is in Windows), never the hidden window; a paste and a click on Notepad at once,
#                short and long, leave Notepad in front
# run.sh --var Op=paste-copy,paste-move ... picks some (default: the nine operations with keys);
# --var Keys=esc and --var Delays=100 pick keys and delays.
if (-not $Op) { $Op = 'paste-copy,paste-move,peek-paste,drop-in,into-folder,drag-out,shift-del,recycle-ask,empty-bin' }
if (-not $Keys) { $Keys = 'esc,enter,space' }
if (-not $Delays) { $Delays = '100,200,300' }
$ops = @($Op -split '[ ,]+' | Where-Object { $_ })
$Vk = @{ esc = 0x1B; enter = 0x0D; space = 0x20 }
$Src = "$PfRun\src"
Add-Type -AssemblyName Microsoft.VisualBasic
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Fk {
  [DllImport("shell32.dll")] static extern void SHGetSetSettings(IntPtr ss, uint mask, bool set);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  // Windows' 「显示删除确认对话框」 (SSF_NOCONFIRMRECYCLE, the third bit of SHELLSTATE); what it was.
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
  public static uint Pid(IntPtr h) { uint pid; GetWindowThreadProcessId(h, out pid); return pid; }
}
'@
function Peeking() { $h = [G]::FindWindowW('PecoFence.PeekDimmer', [NullString]::Value); return ($h -ne [IntPtr]::Zero -and [G]::IsWindowVisible($h)) }
function Running() { return $null -ne (Get-Process pecofence -ErrorAction SilentlyContinue) }
function Crashes() { return @(PfLogAll | Where-Object { $_ -match 'CRASH \(unhandled' }).Count }
# PecoFence's processes: pecofence.exe, and its helper pecofence-shell.exe, which runs Windows' file
# operations on folders (the progress window and the question of such a one are the helper's).
function PfPids() { return @(Get-Process pecofence, pecofence-shell -ErrorAction SilentlyContinue | ForEach-Object { [uint32]$_.Id }) }
# The foreground window: its class, whether it shows, whether it is PecoFence's.
function Front() { $h = [L]::GetForegroundWindow(); return "$([L]::Cls($h)) visible=$([G]::IsWindowVisible($h)) ours=$((PfPids) -contains [Fk]::Pid($h))" }
# PecoFence's progress windows that show.
function StatusWins() { $pids = PfPids; return @(@([W]::Tops('OperationStatusWindow')) | Where-Object { $pids -contains [Fk]::Pid($_) }) }
function KeysFence() { return (FenceGet 'Keys').windowRect }
function BlankPt() { $r = KeysFence; return @([int]($r.x + $r.w - 40), [int]($r.y + $r.h - 40)) }
function ToKeys([string[]]$paths) { Pf item move $paths --to Keys | Out-Null; Start-Sleep -Milliseconds 1500 }
function Recycle($path) { [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteFile($path, 'OnlyErrorDialogs', 'SendToRecycleBin') }
# PecoFence running, with the fence the steps use (a run that ended starts again).
function EnsurePf() {
  if (Running) { return }
  Log 'PecoFence is not running: started again'
  PfStart; Start-Sleep -Seconds 2
  if (-not (FenceGet 'Keys').windowRect) { Pf fence create --title Keys --rect '660,30,900,420' | Out-Null; Start-Sleep -Seconds 2 }
}
function Drag($x1, $y1, $x2, $y2) {
  [G]::MoveTo($x1, $y1); Start-Sleep -Milliseconds 150
  MDown; Nap 200
  Glide $x1 $y1 ($x1 + 14) ($y1 + 14) 3 30
  Glide ($x1 + 14) ($y1 + 14) $x2 $y2 14 30
  Nap 400
  [G]::MoveTo($x2 + 1, $y2 + 1); Nap 300
  MUp
}
function ExOpen($path, $x, $y, $w, $h) {
  Start-Process explorer.exe "`"$path`""
  for ($i = 0; $i -lt 60; $i++) {
    foreach ($win in @((New-Object -ComObject Shell.Application).Windows())) {
      $p = try { $win.Document.Folder.Self.Path } catch { '' }
      if ($p -eq $path) { $hw = [IntPtr]$win.HWND; [L]::MoveWindow($hw, $x, $y, $w, $h, $true) | Out-Null; Start-Sleep -Milliseconds 1200; return $hw }
    }
    Start-Sleep -Milliseconds 250
  }
  return [IntPtr]::Zero
}
# The point of an item of an Explorer window, selected (by its name with or without the extension).
function ExPick($hw, $leaf) {
  $root = [Windows.Automation.AutomationElement]::FromHandle($hw)
  $isItem = New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::ControlTypeProperty, [Windows.Automation.ControlType]::ListItem)
  $el = $null
  for ($k = 0; $k -lt 20 -and -not $el; $k++) {
    foreach ($n in @($leaf, [IO.Path]::GetFileNameWithoutExtension($leaf))) {
      $by = New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::NameProperty, $n)
      if (-not $el) { $el = $root.FindFirst([Windows.Automation.TreeScope]::Descendants, (New-Object Windows.Automation.AndCondition($isItem, $by))) }
    }
    if (-not $el) { Start-Sleep -Milliseconds 250 }
  }
  if (-not $el) { Log "ExPick: '$leaf' not in the window"; return $null }
  $el.GetCurrentPattern([Windows.Automation.SelectionItemPattern]::Pattern).Select(); Start-Sleep -Milliseconds 150
  $r = $el.Current.BoundingRectangle
  return @([int]($r.Left + 40), [int](($r.Top + $r.Bottom) / 2))
}
function ClipFilesSet($path, [bool]$cut) {
  $d = New-Object Windows.Forms.DataObject
  $list = New-Object Collections.Specialized.StringCollection; $list.Add($path) | Out-Null
  $d.SetFileDropList($list)
  $fx = if ($cut) { 2 } else { 5 }
  $d.SetData('Preferred DropEffect', (New-Object IO.MemoryStream (, [byte[]]@($fx, 0, 0, 0))))
  [Windows.Forms.Clipboard]::SetDataObject($d, $true)
}
# Windows' question (a dialog of PecoFence in front): answered with 是 / Yes. False when none came.
function AnswerYes($sec = 4) {
  for ($i = 0; $i -lt $sec * 20; $i++) {
    $h = [L]::GetForegroundWindow()
    if ([L]::Cls($h) -eq '#32770' -and (PfPids) -contains [Fk]::Pid($h)) { Start-Sleep -Milliseconds 250; [G]::Press(0x59); return $true }
    Start-Sleep -Milliseconds 50
  }
  Log "no question came; in front: $(Front)"; return $false
}
# Whatever the key left open (a question, a progress window, a Notepad) is closed.
function Tidy() {
  for ($i = 0; $i -lt 3; $i++) {
    $h = [L]::GetForegroundWindow(); $cls = [L]::Cls($h)
    if (($cls -eq '#32770' -or $cls -eq 'OperationStatusWindow') -and [G]::IsWindowVisible($h)) { Start-Sleep -Milliseconds 600; [G]::Press(0x1B); Start-Sleep -Milliseconds 500 } else { break }
  }
  Get-Process notepad -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowTitle -notlike 'Untitled*' } | Stop-Process -Force
  # Enter opens the icon the operation left selected (the Recycle Bin after 清空回收站, as on Windows'
  # desktop): its window would cover the icon for the next round.
  $opened = @(@((New-Object -ComObject Shell.Application).Windows()) | Where-Object { [IntPtr]$_.HWND -ne $script:Ex })
  if ($opened.Count) { Log "Tidy: $($opened.Count) File Explorer window(s) the key opened are closed"; $opened | ForEach-Object { $_.Quit() }; Start-Sleep -Milliseconds 600 }
}
# A folder of $count files of 1 KB.
function MakeMany($dir, $count) {
  New-Item -ItemType Directory -Force $dir | Out-Null
  $bytes = [byte[]](1..1024 | ForEach-Object { 65 })
  for ($i = 0; $i -lt $count; $i++) { [IO.File]::WriteAllBytes("$dir\f$i.bin", $bytes) }
}
# The foreground window's class every 50 ms for $ms: the classes in the order they came, each once in a row.
function FrontTrail($ms) {
  $trail = @(); $end = (Get-Date).AddMilliseconds($ms)
  while ((Get-Date) -lt $end) {
    $h = [L]::GetForegroundWindow(); $c = [L]::Cls($h)
    if ($c -eq 'OperationStatusWindow' -and -not [G]::IsWindowVisible($h)) { $c = 'OperationStatusWindow(hidden)' }
    if (-not $trail.Count -or $trail[-1] -ne $c) { $trail += $c }
    Start-Sleep -Milliseconds 50
  }
  return $trail
}
# Starts operation $op with the file numbered $n; true when it was started.
function StartOp($op, $n) {
  switch ($op) {
    'paste-copy' { ClipFilesSet "$Src\pc-$n.txt" $false; $p = BlankPt; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 500; Chord 0x11 0x56; return $true }
    'paste-move' { ClipFilesSet "$Src\pm-$n.txt" $true; $p = BlankPt; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 500; Chord 0x11 0x56; return $true }
    'peek-paste' {
      ClipFilesSet "$Src\pp-$n.txt" $false
      $np = [G]::FindWindowW('Notepad', [NullString]::Value)
      if ($np -eq [IntPtr]::Zero) { Start-Process notepad.exe -WorkingDirectory C:\pf; Start-Sleep -Seconds 2; $np = [G]::FindWindowW('Notepad', [NullString]::Value); [L]::MoveWindow($np, 120, 560, 500, 280, $true) | Out-Null; Start-Sleep -Milliseconds 500 }
      TitleClick $np; PeekKey; Start-Sleep -Milliseconds 1200
      if (-not (Peeking)) { return $false }
      $p = BlankPt; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 500; Chord 0x11 0x56; return $true
    }
    'drop-in' { $a = ExPick $script:Ex "di-$n.txt"; if (-not $a) { return $false }; $p = BlankPt; Drag $a[0] $a[1] $p[0] $p[1]; return $true }
    'into-folder' { $a = ItemPt 'Keys' "if-$n"; $b = ItemPt 'Keys' 'kfolder'; if (-not $a -or -not $b) { return $false }; Drag $a[0] $a[1] $b[0] $b[1]; return $true }
    'drag-out' { $a = ItemPt 'Keys' "do-$n"; if (-not $a) { return $false }; $r = Rect $script:Ex; Drag $a[0] $a[1] ($r.R - 120) ($r.B - 90); return $true }
    'shift-del' { $a = ItemPt 'Keys' "sd-$n"; if (-not $a) { return $false }; [G]::Click($a[0], $a[1]); Start-Sleep -Milliseconds 500; Chord 0x10 0x2E; return (AnswerYes) }
    'recycle-ask' { $a = ItemPt 'Keys' "ra-$n"; if (-not $a) { return $false }; [G]::Click($a[0], $a[1]); Start-Sleep -Milliseconds 500; [G]::Press(0x2E); return (AnswerYes) }
    'empty-bin' {
      Set-Content "$Src\bin-$n.txt" 'x'; Recycle "$Src\bin-$n.txt"; Start-Sleep -Milliseconds 800
      $m = RClickItem $script:Inbox 'Recycle Bin'
      if ($m -eq [IntPtr]::Zero -or -not (MenuPick '^Empty Recycle Bin' $m)) { CloseMenus; return $false }
      return (AnswerYes)
    }
  }
  return $false
}

Case 'setup'
CloseWindows
New-Item -ItemType Directory -Force $Src | Out-Null
$script:WasConfirm = $null
if ($ops -contains 'recycle-ask') { $script:WasConfirm = [Fk]::ConfirmRecycle($true) }
Set-Culture en-US
PfStart
ClearFences | Out-Null
Pf fence create --title Keys --rect '660,30,900,420' | Out-Null
Start-Sleep -Seconds 2
$script:Inbox = "$((@(PfJson fence list) | Where-Object { $_ -and $_.kind -eq 'inbox' } | Select-Object -First 1).title)"
$desk = @()
foreach ($o in $ops) {
  foreach ($n in 1..9) {
    switch ($o) {
      'paste-copy' { Set-Content "$Src\pc-$n.txt" 'x' }
      'paste-move' { Set-Content "$Src\pm-$n.txt" 'x' }
      'peek-paste' { Set-Content "$Src\pp-$n.txt" 'x' }
      'drop-in' { Set-Content "$Src\di-$n.txt" 'x' }
      'into-folder' { $desk += "$PfDesk\if-$n.txt" }
      'drag-out' { $desk += "$PfDesk\do-$n.txt" }
      'shift-del' { $desk += "$PfDesk\sd-$n.txt" }
      'recycle-ask' { $desk += "$PfDesk\ra-$n.txt" }
    }
  }
}
if ($ops -contains 'into-folder') { New-Item -ItemType Directory -Force "$PfDesk\kfolder" | Out-Null; $desk += "$PfDesk\kfolder" }
foreach ($f in $desk) { if ($f -notlike '*kfolder') { Set-Content $f 'x' } }
if ($desk) { Start-Sleep -Seconds 2; ToKeys $desk }
$script:Ex = [IntPtr]::Zero
if ($ops -contains 'drop-in' -or $ops -contains 'drag-out' -or $ops -contains 'away') { $script:Ex = ExOpen $Src 110 60 540 520 }
Check 'the fence and its files are there' ([bool](KeysFence) -and @(PfJson item list --fence Keys | Where-Object { $_ }).Count -eq $desk.Count) "items=$(@(PfJson item list --fence Keys | Where-Object { $_ }).Count) of $($desk.Count) inbox='$script:Inbox' explorer=$($script:Ex -ne [IntPtr]::Zero)"

foreach ($o in $ops) {
  if ($o -in 'long', 'long-delete', 'away') { continue }
  Case "$o, then a key"
  $n = 0
  foreach ($k in @($Keys -split '[ ,]+' | Where-Object { $_ })) {
    foreach ($ms in @($Delays -split '[ ,]+' | Where-Object { $_ })) {
      $n++
      EnsurePf
      $before = Crashes
      $started = StartOp $o $n
      Start-Sleep -Milliseconds ([int]$ms)
      $front = Front
      [G]::Press($Vk[$k])
      Start-Sleep -Milliseconds 2500
      $run = Running; $crash = (Crashes) - $before
      Check "$o, $k $ms ms after it starts: PecoFence still runs" ($started -and $run -and $crash -eq 0) "started=$started running=$run new crash lines=$crash; in front at the key: $front"
      if ($o -eq 'peek-paste' -and $k -eq 'esc') { Check "peek-paste, esc $ms ms after it starts: the Esc ends the Peek and the file is pasted" ($run -and -not (Peeking) -and (Test-Path "$PfDesk\pp-$n.txt")) "peeking=$(Peeking) pasted=$(Test-Path "$PfDesk\pp-$n.txt")" }
      if (Peeking) { [G]::Press(0x1B); Start-Sleep -Milliseconds 700 }
      Tidy
    }
  }
}

if ($ops -contains 'long') {
  Case 'a long copy: the progress window shows, Esc and Cancel work'
  EnsurePf
  # A folder of 20,000 small files: the copy takes half a minute or more (one big file that
  # was just written is copied from memory in a second or two).
  $many = 20000
  MakeMany "$Src\many" $many
  foreach ($how in 'esc', 'cancel') {
    ClipFilesSet "$Src\many" $false
    $p = BlankPt; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 500; Chord 0x11 0x56
    # A key in the first moment goes to the fence (Space), the copy goes on.
    Start-Sleep -Milliseconds 150; $early = Front; [G]::Press(0x20)
    $win = [IntPtr]::Zero
    for ($i = 0; $i -lt 150 -and $win -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 100; $w = @(StatusWins); if ($w.Count) { $win = $w[0] } }
    Start-Sleep -Milliseconds 1200
    $shown = Front
    Shot "long-copy-$how"
    Check "long copy ($how): Windows' progress window shows and is in front" ($win -ne [IntPtr]::Zero -and $shown -match '^OperationStatusWindow visible=True ours=True') "window=$($win -ne [IntPtr]::Zero); in front $shown; 150 ms after Ctrl+V: $early"
    $at = if (Test-Path "$PfDesk\many") { @([IO.Directory]::GetFiles("$PfDesk\many")).Count } else { 0 }
    # Esc, or the window's own ✕ beside the bar (35 px from its right edge, 72 px down, at 100 %).
    if ($how -eq 'esc') { [G]::Press(0x1B) } elseif ($win -ne [IntPtr]::Zero) { $r = Rect $win; [G]::Click($r.R - 35, $r.T + 72) }
    $gone = $false
    for ($i = 0; $i -lt 60 -and -not $gone; $i++) { Start-Sleep -Milliseconds 250; $gone = @(StatusWins).Count -eq 0 }
    Start-Sleep -Seconds 2
    $n1 = if (Test-Path "$PfDesk\many") { @([IO.Directory]::GetFiles("$PfDesk\many")).Count } else { 0 }
    Start-Sleep -Seconds 2
    $n2 = if (Test-Path "$PfDesk\many") { @([IO.Directory]::GetFiles("$PfDesk\many")).Count } else { 0 }
    Check "long copy ($how): the copy stops, the window goes and PecoFence still runs" ($gone -and $at -lt $many -and $n2 -lt $many -and $n2 -eq $n1 -and (Running)) "window gone within 15 s=$gone; files copied at the key $at, after it $n1, 2 s later $n2 of $many; running=$(Running)"
    Tidy
    if (Test-Path "$PfDesk\many") { [IO.Directory]::Delete("$PfDesk\many", $true) }
    Start-Sleep -Seconds 2
  }
  [IO.Directory]::Delete("$Src\many", $true)
}

if ($ops -contains 'long-delete') {
  Case 'a long delete to the Recycle Bin: the progress window shows, Esc and ✕ work'
  EnsurePf
  $del = 3000
  MakeMany "$PfRun\manydel" $del
  Pf fence create --title Many --portal "$PfRun\manydel" --rect '660,470,900,360' | Out-Null
  for ($i = 0; $i -lt 40 -and @(PfJson item list --fence Many | Where-Object { $_ }).Count -lt $del; $i++) { Start-Sleep -Milliseconds 500 }
  $r = (FenceGet 'Many').windowRect
  foreach ($how in 'esc', 'cancel') {
    $had = @([IO.Directory]::GetFiles("$PfRun\manydel")).Count
    [G]::Click([int]($r.x + $r.w / 2), [int]($r.y + 120)); Start-Sleep -Milliseconds 500
    Chord 0x11 0x41; Start-Sleep -Milliseconds 500; [G]::Press(0x2E)
    Start-Sleep -Milliseconds 150; $early = Front
    $win = [IntPtr]::Zero
    for ($i = 0; $i -lt 150 -and $win -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 100; $w = @(StatusWins); if ($w.Count) { $win = $w[0] } }
    Start-Sleep -Milliseconds 800
    $shown = Front
    Shot "long-delete-$how"
    Check "long delete ($how): Windows' progress window shows and is in front" ($win -ne [IntPtr]::Zero -and $shown -match '^OperationStatusWindow visible=True ours=True') "window=$($win -ne [IntPtr]::Zero); in front $shown; 150 ms after Delete: $early"
    if ($how -eq 'esc') { [G]::Press(0x1B) } elseif ($win -ne [IntPtr]::Zero) { $wr = Rect $win; [G]::Click($wr.R - 35, $wr.T + 72) }
    $gone = $false
    for ($i = 0; $i -lt 60 -and -not $gone; $i++) { Start-Sleep -Milliseconds 250; $gone = @(StatusWins).Count -eq 0 }
    Start-Sleep -Seconds 2
    $n1 = @([IO.Directory]::GetFiles("$PfRun\manydel")).Count
    Start-Sleep -Seconds 2
    $n2 = @([IO.Directory]::GetFiles("$PfRun\manydel")).Count
    Check "long delete ($how): the delete stops, the window goes and PecoFence still runs" ($gone -and $n2 -gt 0 -and $n2 -lt $had -and $n2 -eq $n1 -and (Running)) "window gone within 15 s=$gone; files before $had, after the key $n1, 2 s later $n2; running=$(Running)"
    Tidy
    Start-Sleep -Seconds 2
  }
  Pf fence delete Many | Out-Null
  Start-Sleep -Seconds 1
  [IO.Directory]::Delete("$PfRun\manydel", $true)
}

if ($ops -contains 'away') {
  Case 'the foreground goes back to the window that had it, another program''s too'
  EnsurePf
  # A drop from File Explorer: the fence the file was dropped on comes to the front, as the
  # target of a drop does in Windows, and the keys then act on the dropped file. Measured on
  # Server 2025 without PecoFence, three drags each (2026-11-28): a file dragged out of a File
  # Explorer window onto the bare desktop: the desktop (Progman) is in front 0.3 s and 2 s
  # after the drop, 3 of 3; into another File Explorer window: that window is, 3 of 3. Up to
  # 0.5.1 File Explorer stayed in front; the stress round of 2026-11-27 changed it (dndout-02).
  # What must not end up in front is the hidden progress window of the move.
  foreach ($n in 1..3) {
    Set-Content "$Src\aw-$n.txt" 'x'; Start-Sleep -Milliseconds 800
    $a = ExPick $script:Ex "aw-$n.txt"; $p = BlankPt
    if ($a) { Drag $a[0] $a[1] $p[0] $p[1] }
    $trail = @(FrontTrail 1500)
    $ok = [bool]$a -and $trail[-1] -eq 'PecoFence.Fence' -and -not ($trail | Where-Object { $_ -notin 'CabinetWClass', 'PecoFence.Fence', 'OperationStatusWindow(hidden)' })
    Check "a file dropped from File Explorer ($n): the fence it was dropped on comes to the front, the file is in the fence" ($ok -and (Test-Path "$PfDesk\aw-$n.txt")) "in front after the drop: $($trail -join ' > '); file there=$(Test-Path "$PfDesk\aw-$n.txt")"
  }
  # A paste, and a click on another program at once.
  Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force
  Start-Process notepad.exe -WorkingDirectory C:\pf; Start-Sleep -Seconds 2
  $np = [G]::FindWindowW('Notepad', [NullString]::Value)
  [L]::MoveWindow($np, 120, 600, 500, 240, $true) | Out-Null; Start-Sleep -Milliseconds 500
  $nr = Rect $np
  Set-Content "$Src\aw-short.txt" 'x'; ClipFilesSet "$Src\aw-short.txt" $false
  $p = BlankPt; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 500; Chord 0x11 0x56
  [G]::Click($nr.L + 260, $nr.T + 14)
  $trail = @(FrontTrail 2000)
  Check 'a short paste, then Notepad clicked at once: Notepad stays in front' ($trail[-1] -eq 'Notepad' -and -not ($trail | Where-Object { $_ -like 'PecoFence.*' -or $_ -eq 'Progman' })) "in front: $($trail -join ' > ')"
  $many = 20000
  MakeMany "$Src\many" $many
  ClipFilesSet "$Src\many" $false
  $p = BlankPt; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 500; Chord 0x11 0x56
  [G]::Click($nr.L + 260, $nr.T + 14)
  $trail = @(FrontTrail 5000)
  $w = @(StatusWins)
  Shot 'away-long-paste'
  # Notepad, or the progress window once it shows (as Windows decides); never a fence or the desktop.
  Check 'a long paste, then Notepad clicked at once: no fence and no desktop comes in front' ($w.Count -gt 0 -and ($trail -contains 'Notepad') -and -not ($trail | Where-Object { $_ -like 'PecoFence.*' -or $_ -eq 'Progman' -or $_ -eq 'OperationStatusWindow(hidden)' })) "progress window shows=$($w.Count -gt 0); in front: $($trail -join ' > ')"
  if ($w.Count) { $wr = Rect $w[0]; [G]::Click($wr.R - 35, $wr.T + 72) }
  for ($i = 0; $i -lt 60 -and @(StatusWins).Count; $i++) { Start-Sleep -Milliseconds 250 }
  Start-Sleep -Seconds 2
  if (Test-Path "$PfDesk\many") { [IO.Directory]::Delete("$PfDesk\many", $true) }
  [IO.Directory]::Delete("$Src\many", $true)
  Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force
}

Case 'end'
# A 0.5.1 run ends with crash lines in its logs: they are the failures the checks name.
$PfAllowLogErrors = $true
if ($null -ne $script:WasConfirm) { [Fk]::ConfirmRecycle($script:WasConfirm) | Out-Null }
if ($script:Ex -ne [IntPtr]::Zero) { CloseWindows }
Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force
[Windows.Forms.Clipboard]::Clear()
