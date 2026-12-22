# #198 point 2: files dragged onto a program in a fence open with it, as on the Windows desktop.
# Every source x every target x every item mix, with new files for every drop.
#   run.sh --var Part=X tests/fb-file-drop-program.ps1   what File Explorer itself does (no PecoFence)
#   --var Part=A   from another fence            --var Part=B   from 「桌面」 arranged like the desktop
#   --var Part=C   from a File Explorer window    --var Part=D   Ctrl / Shift / Alt / right-button drags
#   --var Part=N   Notepad opens a .txt dropped on its shortcut, from every source
#   --var Part=R   the before/after recording
#   --var Part=H   a file onto a program and onto a shortcut to one while the next open of the program's
#                  file is kept waiting 3 s, as an antivirus does with a program it has not seen
#                  (assets\hold-open.ps1), from the drag over the icon on and from the drop on: the
#                  program gets the file, and PecoFence answers meanwhile
#   --var Part=W   a file onto a program that Windows asks about first (a program with the mark of a
#                  download: SmartScreen's "Windows protected your PC" inside the drop), from a File Explorer
#                  window and from a fence: while the question is open the fences answer, a click on a
#                  fence is taken at once when the files come from another program, and a quit
#                  (退出 in the tray menu, the end of the session) ends PecoFence
#   --var Build=old  the build before #198: files onto a program go into the fence (one folder opens)
# A copy of this file named fb-file-drop-program-<Part>.ps1 runs that part, so one run.sh call
# can run several parts.
# The test program records what it got: an .exe compiled here (its shortcut keeps a saved argument
# and a start folder) and a .bat; the dragged items must stay where they were.
if ($PfSteps -cmatch '-([A-Z])\.ps1$') { $Part = $Matches[1] }
if (-not (Get-Variable Part -ErrorAction SilentlyContinue)) { $Part = 'A' }
if (-not (Get-Variable Build -ErrorAction SilentlyContinue)) { $Build = 'new' }
$New = $Build -ne 'old'
$Fd = "$PfRun\fdp"
$Recv = "$Fd\recv.txt"
$BatRecv = "$Fd\bat.txt"
$Into = "$Fd\into"
$SrcDir = "$Fd\src"
$Wd = "$Fd\wd"
$Cap = "$Fd\bin\cap.exe"
$made = New-Object System.Collections.ArrayList
function Made($p) { [void]$made.Add($p); return $p }
$script:Tag = 0

Add-Type @'
using System; using System.Text; using System.Runtime.InteropServices;
public static class LP {
  [DllImport("kernel32.dll", CharSet = CharSet.Unicode)] static extern uint GetLongPathNameW(string s, StringBuilder l, uint n);
  public static string Long(string p) { var sb = new StringBuilder(1024); return GetLongPathNameW(p, sb, 1024) > 0 ? sb.ToString() : p; }
}
'@
function LongP($p) { return ([LP]::Long("$p")).TrimEnd('\').ToLowerInvariant() }

# ---- the test programs and targets

function MakeCap($path) {
  $cs = @"
using System; using System.IO; using System.Text;
public static class FdpCap {
  public static void Main(string[] args) {
    var sb = new StringBuilder();
    sb.Append("exe=" + System.Reflection.Assembly.GetExecutingAssembly().Location + "\n");
    sb.Append("cwd=" + Environment.CurrentDirectory + "\n");
    foreach (var a in args) sb.Append("arg=" + a + "\n");
    File.AppendAllText(@"$Recv", sb.ToString() + "--\n", new UTF8Encoding(false));
  }
}
"@
  Add-Type -TypeDefinition $cs -OutputAssembly $path -OutputType WindowsApplication
}
function MakeBat($path) {
  $q = '"'
  $text = "@echo off`r`n>>$q$BatRecv$q echo exe=%~f0`r`n>>$q$BatRecv$q echo cwd=%CD%`r`n>>$q$BatRecv$q echo args=%*`r`n>>$q$BatRecv$q echo --`r`n"
  [IO.File]::WriteAllText($path, $text, [Text.Encoding]::ASCII)
}
function NewLink($path, $target, $arguments = '', $wdir = '') {
  $s = (New-Object -ComObject WScript.Shell).CreateShortcut($path)
  $s.TargetPath = $target
  if ($arguments) { $s.Arguments = $arguments }
  if ($wdir) { $s.WorkingDirectory = $wdir }
  $s.Save()
}
function ClearRecv() { Remove-Item -LiteralPath $Recv, $BatRecv -Force -ErrorAction SilentlyContinue }

# What the test program got in its last runs: @{ exe; cwd; args; runs } or $null when nothing
# ran within $sec (exe and its shortcut: one arg= line each; .bat: %* on one line).
function Received($which, $sec = 8) {
  $f = if ($which -eq 'bat') { $BatRecv } else { $Recv }
  for ($i = 0; $i -lt $sec * 5; $i++) {
    if (Test-Path -LiteralPath $f) {
      Start-Sleep -Milliseconds 500
      $lines = @(Get-Content -LiteralPath $f -Encoding UTF8)
      $r = @{ exe = ''; cwd = ''; args = @(); runs = @($lines | Where-Object { $_ -eq '--' }).Count }
      foreach ($l in $lines) {
        if ($l -like 'exe=*') { $r.exe = $l.Substring(4) }
        elseif ($l -like 'cwd=*') { $r.cwd = $l.Substring(4) }
        elseif ($l -like 'arg=*') { $r.args += $l.Substring(4) }
        elseif ($l -like 'args=*') {
          foreach ($m in [regex]::Matches($l.Substring(5), '"([^"]*)"|(\S+)')) { if ($m.Groups[1].Success) { $r.args += $m.Groups[1].Value } else { $r.args += $m.Groups[2].Value } }
        }
      }
      return $r
    }
    Start-Sleep -Milliseconds 200
  }
  return $null
}
function RecvText($r) { if (-not $r) { return 'nothing ran' }; return "runs $($r.runs), exe '$(Split-Path -Leaf $r.exe)', cwd '$($r.cwd)', args [$($r.args -join ' | ')]" }

# ---- fences and items

function ClearFences() {
  foreach ($f in @(PfJson fence list)) { if ($f -and $f.title -and $f.kind -ne 'inbox') { Pf fence delete "$($f.id)" | Out-Null } }
  foreach ($r in @(Rules)) { if ($r -and $r.id) { Pf rule remove "$($r.id)" | Out-Null } }
  Start-Sleep -Seconds 1
}
# The name a fence shows for a desktop file, and where its icon is.
function NameOf($file) { foreach ($it in @(PfJson item list)) { if ($it -and $it.fileName -eq $file) { return $it.name } }; return $null }
function FencePt($fence, $file) { return (ItemPt $fence (NameOf $file)) }
# 「桌面」 arranged like the desktop with 自由摆放: its icons stand in 80 x 96 cells from the top left.
function InboxPt($file) {
  $id = ''; foreach ($it in @(PfJson item list --fence inbox)) { if ($it -and $it.fileName -eq $file) { $id = "$($it.id)" } }
  $g = FenceGet inbox
  $c = if ($id -and $g.desktopCells) { $g.desktopCells.PSObject.Properties | Where-Object { $_.Name -eq $id } | Select-Object -First 1 }
  # Without 自由摆放 the icons stand by name, as ItemPt counts them.
  if (-not $c) { Log "InboxPt: no cell for '$file' ($id)"; return (ItemPt inbox (NameOf $file)) }
  return @([int](4 + $c.Value[0] * 80 + 40), [int](4 + $c.Value[1] * 96 + 30))
}

# ---- File Explorer windows

function ExOpen($path, $x, $y, $w, $h) {
  Start-Process explorer.exe "`"$path`""
  for ($i = 0; $i -lt 60; $i++) {
    foreach ($win in @((New-Object -ComObject Shell.Application).Windows())) {
      $p = try { $win.Document.Folder.Self.Path } catch { '' }
      if ($p -eq $path) {
        $hw = [IntPtr]$win.HWND
        [L]::MoveWindow($hw, $x, $y, $w, $h, $true) | Out-Null
        Start-Sleep -Milliseconds 1200
        return $hw
      }
    }
    Start-Sleep -Milliseconds 250
  }
  Log "ExOpen: no window for $path"
  return [IntPtr]::Zero
}
# An item of an Explorer window by file name (with or without its extension shown).
function ExItem($hw, $leaf) {
  $root = [Windows.Automation.AutomationElement]::FromHandle($hw)
  $isItem = New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::ControlTypeProperty, [Windows.Automation.ControlType]::ListItem)
  for ($k = 0; $k -lt 20; $k++) {
    foreach ($n in @($leaf, [IO.Path]::GetFileNameWithoutExtension($leaf))) {
      $byName = New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::NameProperty, $n)
      $el = $root.FindFirst([Windows.Automation.TreeScope]::Descendants, (New-Object Windows.Automation.AndCondition($isItem, $byName)))
      if ($el) { return $el }
    }
    Start-Sleep -Milliseconds 250
  }
  Log "ExItem: '$leaf' not in the window"
  return $null
}
# The point to press on an Explorer item (its icon and name, at the left of the row).
function ExPt($el) { $r = $el.Current.BoundingRectangle; return @([int]($r.Left + 40), [int](($r.Top + $r.Bottom) / 2)) }
# Selects the items in an Explorer window; returns the point of the first one.
function ExSelect($hw, $leaves) {
  $first = $null
  foreach ($leaf in $leaves) {
    $el = ExItem $hw $leaf
    if (-not $el) { return $null }
    $sel = $el.GetCurrentPattern([Windows.Automation.SelectionItemPattern]::Pattern)
    if (-not $first) { $sel.Select(); $first = $el } else { $sel.AddToSelection() }
    Start-Sleep -Milliseconds 150
  }
  return (ExPt $first)
}

# ---- input

# Selects the icons at the points: a click on the first, Ctrl+click on the others.
function SelectPts($pts) {
  [G]::Click($pts[0][0], $pts[0][1]); Start-Sleep -Milliseconds 350
  for ($i = 1; $i -lt $pts.Count; $i++) {
    [G]::KeyDown(0x11); Start-Sleep -Milliseconds 60
    [G]::Click($pts[$i][0], $pts[$i][1]); Start-Sleep -Milliseconds 60
    [G]::KeyUp(0x11); Start-Sleep -Milliseconds 350
  }
  Start-Sleep -Milliseconds 600
}
# A drag from one point to another with the left (or right) button. $keys: keys held from the
# first move to the release. $ocr names a crop of the badge beside the pointer before the
# release; its text is returned.
function DragDrop($x1, $y1, $x2, $y2, $keys = @(), [switch]$Right, $ocr = '') {
  $down = 2; $up = 4
  if ($Right) { $down = 8; $up = 0x10 }
  [G]::MoveTo($x1, $y1); Start-Sleep -Milliseconds 150
  [G]::mouse_event($down, 0, 0, 0, [UIntPtr]::Zero); Nap 200
  Glide $x1 $y1 ($x1 + 14) ($y1 + 14) 3 30
  foreach ($k in $keys) { [G]::KeyDown($k); Nap 40 }
  Glide ($x1 + 14) ($y1 + 14) $x2 $y2 16 35
  Nap 500
  [G]::MoveTo($x2 + 1, $y2 + 1); Nap 400
  $badge = ''
  if ($ocr) { $badge = ((OcrText ($x2 - 30) ($y2 - 10) 420 150 $ocr) -replace '\s+', ' ').Trim() }
  [G]::mouse_event($up, 0, 0, 0, [UIntPtr]::Zero); Nap 300
  foreach ($k in $keys) { [G]::KeyUp($k); Nap 30 }
  Nap 700
  return $badge
}
$Mods = [ordered]@{ 'plain' = @(); 'Ctrl' = @(0x11); 'Shift' = @(0x10); 'Alt' = @(0x12); 'Ctrl+Shift' = @(0x11, 0x10) }
# What File Explorer does on a program, its shortcut or a .bat (Part X, 2026-11-08): every key
# gives the badge "Open with <name>" and opens all items with it, none moves; a right-button
# drag shows the menu "Open with" (default) | "Cancel".
$script:ModWant = @{ 'plain' = 'open'; 'Ctrl' = 'open'; 'Shift' = 'open'; 'Alt' = 'open'; 'Ctrl+Shift' = 'open'; 'right' = 'open'; 'right, Cancel' = 'none' }
$script:RightMenu = '[Open with] | Cancel'

# ---- the dragged items: new ones for every drop

$Mixes = @('one file', 'several files', 'files and folders', 'one folder')
# Makes the items of a mix in $dir: `zNN a.txt`, `zNN b.txt`, folder `zNN dir` (with a file in it).
function NewItems($dir, $mix) {
  $script:Tag++
  $t = 'z{0:D2}' -f $script:Tag
  $files = switch ($mix) {
    'one file' { @("$t a.txt") }
    'several files' { @("$t a.txt", "$t b.txt") }
    'files and folders' { @("$t a.txt", "$t b.txt", "$t dir") }
    'one folder' { @("$t dir") }
  }
  foreach ($leaf in $files) {
    $p = Join-Path $dir $leaf
    if ($leaf -like '* dir') { New-Item -ItemType Directory -Force $p | Out-Null; Set-Content -LiteralPath "$p\keep.txt" 'keep' }
    else { Set-Content -LiteralPath $p "drop test $leaf" }
  }
  return $files
}
function RemoveItems($leaves) {
  foreach ($leaf in $leaves) {
    foreach ($d in @($PfDesk, $Into, $SrcDir)) { Remove-Item -LiteralPath (Join-Path $d $leaf) -Recurse -Force -ErrorAction SilentlyContinue }
  }
}

# ---- the targets in fence Apps (desktop files, sorted by name)

$Targets = @(
  @{ file = 't1 app.lnk'; kind = 'program'; recv = 'exe'; what = 'a shortcut to a program' },
  @{ file = 't2 exe.exe'; kind = 'program'; recv = 'exe'; what = 'the program file' },
  @{ file = 't3 bat.bat'; kind = 'program'; recv = 'bat'; what = 'a .bat file' },
  @{ file = 't4 doc.lnk'; kind = 'fence'; recv = 'exe'; what = 'a shortcut to a document' },
  @{ file = 't5 folder.lnk'; kind = 'folder'; recv = 'exe'; what = 'a shortcut to a folder' },
  @{ file = 't6 broken.lnk'; kind = 'fence'; recv = 'exe'; what = 'a broken shortcut' }
)
function MakeTargets() {
  New-Item -ItemType Directory -Force "$Fd\bin", $Into, $SrcDir, $Wd | Out-Null
  if (-not (Test-Path $Cap)) { MakeCap $Cap }
  Set-Content -LiteralPath "$Fd\doc.txt" 'a document'
  NewLink (Made "$PfDesk\t1 app.lnk") $Cap '"saved arg"' $Wd
  Copy-Item $Cap (Made "$PfDesk\t2 exe.exe")
  MakeBat (Made "$PfDesk\t3 bat.bat")
  NewLink (Made "$PfDesk\t4 doc.lnk") "$Fd\doc.txt"
  NewLink (Made "$PfDesk\t5 folder.lnk") $Into
  NewLink (Made "$PfDesk\t6 broken.lnk") "$Fd\gone\missing.exe"
  NewLink (Made "$PfDesk\t7 notepad.lnk") "$env:WINDIR\notepad.exe"
}

# What should happen: 'open' (the program gets every item, nothing moves), 'folder' (into the
# folder the shortcut points to), 'fence' (into fence Apps).
function Expect($t, $mix) {
  if ($t.kind -eq 'program') { if ($New -or $mix -eq 'one folder') { return 'open' }; return 'fence' }
  return $t.kind
}

# One drop of a mix onto a target, from a source ('fence', 'inbox', 'explorer'), and its check.
function OneDrop($src, $t, $mix) {
  ClearRecv
  $dir = if ($src -eq 'explorer') { $SrcDir } else { $PfDesk }
  $leaves = NewItems $dir $mix
  foreach ($leaf in $leaves) { [void]$made.Add((Join-Path $dir $leaf)) }
  $home0 = ''
  if ($src -eq 'explorer') {
    Start-Sleep -Milliseconds 800
    $p0 = ExSelect $script:ExSrc $leaves
    if (-not $p0) { Check "$mix onto $($t.what)" $false 'the items did not show in Explorer'; RemoveItems $leaves; return }
  } else {
    Start-Sleep -Seconds 2
    $fenceRef = if ($src -eq 'fence') { 'Src' } else { 'inbox' }
    Pf item move @($leaves | ForEach-Object { Join-Path $PfDesk $_ }) --to $fenceRef | Out-Null
    Start-Sleep -Milliseconds 1200
    $home0 = if ($src -eq 'fence') { 'Src' } else { $script:InboxTitle }
    $pts = @(foreach ($leaf in $leaves) { if ($src -eq 'fence') { , (FencePt 'Src' $leaf) } else { , (InboxPt $leaf) } })
    if (@($pts | Where-Object { -not $_ }).Count) { Check "$mix onto $($t.what)" $false 'no icon point for the items'; RemoveItems $leaves; return }
    SelectPts $pts
    $p0 = $pts[0]
  }
  $cells0 = if ($src -eq 'inbox') { (@($leaves | ForEach-Object { (InboxPt $_) -join ',' })) -join ' ' } else { '' }
  $q = FencePt 'Apps' $t.file
  DragDrop $p0[0] $p0[1] $q[0] $q[1] | Out-Null
  $want = Expect $t $mix
  $r = Received $t.recv $(if ($want -eq 'open') { 8 } else { 3 })
  # Where every item is now.
  $rows = @(); $stayed = 0; $intoFolder = 0; $inApps = 0
  foreach ($leaf in $leaves) {
    $at = Join-Path $dir $leaf
    $there = Test-Path -LiteralPath $at
    $inF = Test-Path -LiteralPath (Join-Path $Into $leaf)
    $onDesk = Test-Path -LiteralPath (Join-Path $PfDesk $leaf)
    $fence = if ($onDesk) { ItemFence $leaf } else { '' }
    if ($there -and ($src -eq 'explorer' -or $fence -eq $home0)) { $stayed++ }
    if ($inF -and -not $there) { $intoFolder++ }
    if ($onDesk -and $fence -eq 'Apps') { $inApps++ }
    $rows += "$leaf (where it was $there, in the folder $inF, fence '$fence')"
  }
  $n = $leaves.Count
  $ok = switch ($want) {
    'open' {
      $got = @($r.args | Where-Object { $_ -ne 'saved arg' } | ForEach-Object { LongP $_ }) | Sort-Object
      $exp = @($leaves | ForEach-Object { LongP (Join-Path $dir $_) }) | Sort-Object
      $saved = ($t.file -ne 't1 app.lnk') -or ($r.args.Count -gt 0 -and $r.args[0] -eq 'saved arg' -and (LongP $r.cwd) -eq (LongP $Wd))
      # 「桌面」 with 自由摆放: the icons also keep their cells.
      $cells = if ($src -eq 'inbox') { (@($leaves | ForEach-Object { (InboxPt $_) -join ',' })) -join ' ' } else { '' }
      ($r -and $r.runs -eq 1 -and (($got -join '|') -eq ($exp -join '|')) -and $saved -and $stayed -eq $n -and $cells -eq $cells0)
    }
    'folder' { (-not $r) -and $intoFolder -eq $n }
    'fence' { (-not $r) -and $inApps -eq $n }
  }
  $say = @{ open = 'opens with it, the items stay'; folder = 'go into its folder'; fence = 'go into the fence' }[$want]
  $cellText = if ($src -eq 'inbox') { "; cells before [$cells0] after [$cells]" } else { '' }
  Check "$mix onto $($t.what): $say" $ok "$(RecvText $r); $($rows -join '; ')$cellText"
  RemoveItems $leaves
  ClearRecv
  Start-Sleep -Milliseconds 800
}

function Setup() {
  CloseWindows
  Remove-Item -Recurse -Force $Fd -ErrorAction SilentlyContinue
  New-Item -ItemType Directory -Force $Fd | Out-Null
  foreach ($t in $Targets) { Remove-Item -LiteralPath (Join-Path $PfDesk $t.file) -Force -ErrorAction SilentlyContinue }
  MakeTargets
  PfStart
  ClearFences
  Pf fence create --title Apps --rect '900,90,660,300' | Out-Null
  Pf fence create --title Src --rect '900,470,660,330' | Out-Null
  Start-Sleep -Seconds 1
  Pf item move @(foreach ($t in $Targets) { Join-Path $PfDesk $t.file }) "$PfDesk\t7 notepad.lnk" --to Apps | Out-Null
  Pf fence set Apps sort name | Out-Null
  Pf fence set Src sort name | Out-Null
  $script:InboxTitle = (FenceGet inbox).title
  Start-Sleep -Seconds 2
  Log "Apps: $((@(PfJson item list --fence Apps) | ForEach-Object { $_.name }) -join ', '); inbox '$script:InboxTitle' layout $((FenceGet inbox).desktopLayout) free $((FenceGet inbox).freePlacement)"
  [G]::MoveTo(1580, 870)
}

function Matrix($src) {
  trap { PfTrap $_; continue }
  foreach ($t in $Targets) {
    Case "$src | onto $($t.what)"
    foreach ($mix in $Mixes) { OneDrop $src $t $mix }
  }
}

# ---- File Explorer's own drops (Part X)

function ExplorerOwn() {
  trap { PfTrap $_; continue }
  Case 'X setup'
  CloseWindows
  Remove-Item -Recurse -Force $Fd -ErrorAction SilentlyContinue
  $apps = "$Fd\apps"
  New-Item -ItemType Directory -Force "$Fd\bin", $SrcDir, $apps, $Wd | Out-Null
  MakeCap $Cap
  NewLink "$apps\x1 app.lnk" $Cap '"saved arg"' $Wd
  Copy-Item $Cap "$apps\x2 exe.exe"
  MakeBat "$apps\x3 bat.bat"
  $script:ExSrc = ExOpen $SrcDir 10 60 760 520
  $exApps = ExOpen $apps 800 60 780 520
  Check 'two Explorer windows' ($script:ExSrc -ne [IntPtr]::Zero -and $exApps -ne [IntPtr]::Zero) (Explorers)
  $xt = @(@{ file = 'x1 app.lnk'; recv = 'exe' }, @{ file = 'x2 exe.exe'; recv = 'exe' }, @{ file = 'x3 bat.bat'; recv = 'bat' })
  foreach ($t in $xt) {
    Case "X Explorer onto $($t.file)"
    $cases = @($Mods.Keys) + @('right', 'files and folders')
    foreach ($how in $cases) {
      ClearRecv
      $mix = if ($how -eq 'files and folders') { 'files and folders' } else { 'several files' }
      $leaves = NewItems $SrcDir $mix
      Start-Sleep -Milliseconds 900
      $p = ExSelect $script:ExSrc $leaves
      $tg = ExItem $exApps $t.file
      if (-not $p -or -not $tg) { Check "$how" $false 'items not found'; continue }
      $q = ExPt $tg
      $before = @(Get-ChildItem -LiteralPath $apps -Name)
      $shot = "x-$([IO.Path]::GetFileNameWithoutExtension($t.file))-$($how -replace '\W', '')"
      $menu = ''
      if ($how -eq 'right') {
        $badge = DragDrop $p[0] $p[1] $q[0] $q[1] -Right -ocr $shot
        $m = MenuWin 3
        if ($m -ne [IntPtr]::Zero) {
          $menu = (@(MenuRows $m) | Where-Object { $_.text } | ForEach-Object { if ($_.state -band 0x1000) { "[$($_.text)]" } else { $_.text } }) -join ' | '
          Shot "$shot-menu"
          $def = @(MenuRows $m) | Where-Object { $_.text -and ($_.state -band 0x1000) } | Select-Object -First 1
          if ($def) { [G]::Click([int](($def.L + $def.R) / 2), [int](($def.T + $def.B) / 2)) } else { [G]::Press(0x1B) }
          Start-Sleep -Milliseconds 800
        } else { $menu = 'no menu' }
      } else {
        # (PowerShell names ignore case: a local $mods would hide $Mods.)
        $held = if ($Mods.Contains($how)) { $Mods[$how] } else { @() }
        $badge = DragDrop $p[0] $p[1] $q[0] $q[1] $held -ocr $shot
      }
      $r = Received $t.recv 6
      $left = @($leaves | Where-Object { Test-Path -LiteralPath (Join-Path $SrcDir $_) }).Count
      $newIn = @(Get-ChildItem -LiteralPath $apps -Name | Where-Object { $before -notcontains $_ })
      $menuText = if ($menu) { "; menu: $menu" } else { '' }
      Check "$how ($mix)" $true "badge '$badge'$menuText; $(RecvText $r); left in the source $left of $($leaves.Count); new in the target folder [$($newIn -join ', ')]"
      foreach ($x in $newIn) { Remove-Item -LiteralPath (Join-Path $apps $x) -Recurse -Force -ErrorAction SilentlyContinue }
      RemoveItems $leaves
    }
  }
  CloseWindows
}

# ---- modifiers and the right button on the program targets (Part D)

function ModDrops($src) {
  trap { PfTrap $_; continue }
  foreach ($file in @('t1 app.lnk', 't2 exe.exe')) {
    $t = $Targets | Where-Object { $_.file -eq $file } | Select-Object -First 1
    Case "D $src | keys onto $($t.what)"
    # A fence starts no drag with the right button (its icons get their menu), so the right
    # button is tried from File Explorer only.
    $hows = @($Mods.Keys)
    if ($src -eq 'explorer') { $hows += @('right', 'right, Cancel') }
    foreach ($how in $hows) {
      ClearRecv
      $dir = if ($src -eq 'explorer') { $SrcDir } else { $PfDesk }
      $leaves = NewItems $dir 'several files'
      foreach ($leaf in $leaves) { [void]$made.Add((Join-Path $dir $leaf)) }
      $home0 = ''
      if ($src -eq 'explorer') {
        Start-Sleep -Milliseconds 800
        $p0 = ExSelect $script:ExSrc $leaves
      } else {
        Start-Sleep -Seconds 2
        $fenceRef = if ($src -eq 'fence') { 'Src' } else { 'inbox' }
        Pf item move @($leaves | ForEach-Object { Join-Path $PfDesk $_ }) --to $fenceRef | Out-Null
        Start-Sleep -Milliseconds 1200
        $home0 = if ($src -eq 'fence') { 'Src' } else { $script:InboxTitle }
        $pts = @(foreach ($leaf in $leaves) { if ($src -eq 'fence') { , (FencePt 'Src' $leaf) } else { , (InboxPt $leaf) } })
        SelectPts $pts
        $p0 = $pts[0]
      }
      $q = FencePt 'Apps' $t.file
      $shot = "d-$src-$([IO.Path]::GetFileNameWithoutExtension($file))-$($how -replace '\W', '')"
      $menu = ''
      if ($how -like 'right*') {
        $badge = DragDrop $p0[0] $p0[1] $q[0] $q[1] -Right -ocr $shot
        $m = MenuWin 3
        if ($m -ne [IntPtr]::Zero) {
          $menu = (@(MenuRows $m) | Where-Object { $_.text } | ForEach-Object { if ($_.state -band 0x1000) { "[$($_.text)]" } else { $_.text } }) -join ' | '
          Shot "$shot-menu"
          $def = @(MenuRows $m) | Where-Object { $_.text -and ($_.state -band 0x1000) } | Select-Object -First 1
          if ($def -and $how -eq 'right') { [G]::Click([int](($def.L + $def.R) / 2), [int](($def.T + $def.B) / 2)) } else { [G]::Press(0x1B) }
          Start-Sleep -Milliseconds 800
        } else { $menu = 'no menu' }
      } else {
        $badge = DragDrop $p0[0] $p0[1] $q[0] $q[1] $Mods[$how] -ocr $shot
      }
      $r = Received $t.recv 8
      $stayed = 0
      foreach ($leaf in $leaves) {
        $there = Test-Path -LiteralPath (Join-Path $dir $leaf)
        if ($there -and ($src -eq 'explorer' -or (ItemFence $leaf) -eq $home0)) { $stayed++ }
      }
      $got = @($r.args | Where-Object { $_ -ne 'saved arg' } | ForEach-Object { LongP $_ }) | Sort-Object
      $exp = @($leaves | ForEach-Object { LongP (Join-Path $dir $_) }) | Sort-Object
      $opened = $r -and $r.runs -eq 1 -and (($got -join '|') -eq ($exp -join '|'))
      $want = $script:ModWant[$how]
      $ok = if ($want -eq 'open') { $opened -and $stayed -eq $leaves.Count } else { -not $r -and $stayed -eq $leaves.Count }
      # The badge names the shortcut, as 「使用 %1 打开」 says in English (a drag that starts in a
      # fence shows no badge text at all, on any target); the right button gets File Explorer's
      # own menu.
      $ok = $ok -and ($src -ne 'explorer' -or $badge -match 'Open with') -and ($how -notlike 'right*' -or $menu -eq $script:RightMenu)
      $menuText = if ($menu) { "; menu: $menu" } else { '' }
      Check "$how : $want" $ok "badge '$badge'$menuText; $(RecvText $r); stayed $stayed of $($leaves.Count)"
      RemoveItems $leaves
      ClearRecv
      Start-Sleep -Milliseconds 800
    }
  }
}

# ---- Notepad opens a .txt dropped on its shortcut (Part N)

function NotepadDrops() {
  trap { PfTrap $_; continue }
  foreach ($src in @('fence', 'inbox', 'explorer')) {
    Case "N $src | a .txt onto a shortcut to Notepad"
    Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force
    $dir = if ($src -eq 'explorer') { $SrcDir } else { $PfDesk }
    $script:Tag++
    $leaf = 'z{0:D2} note.txt' -f $script:Tag
    Set-Content -LiteralPath (Made (Join-Path $dir $leaf)) 'notepad drop test'
    if ($src -eq 'explorer') {
      Start-Sleep -Milliseconds 900
      $p0 = ExSelect $script:ExSrc @($leaf)
      $home0 = ''
    } else {
      Start-Sleep -Seconds 2
      $fenceRef = if ($src -eq 'fence') { 'Src' } else { 'inbox' }
      Pf item move (Join-Path $PfDesk $leaf) --to $fenceRef | Out-Null
      Start-Sleep -Milliseconds 1200
      $home0 = if ($src -eq 'fence') { 'Src' } else { $script:InboxTitle }
      $p0 = if ($src -eq 'fence') { FencePt 'Src' $leaf } else { InboxPt $leaf }
    }
    $q = FencePt 'Apps' 't7 notepad.lnk'
    DragDrop $p0[0] $p0[1] $q[0] $q[1] | Out-Null
    $title = ''
    for ($i = 0; $i -lt 30; $i++) { $title = NotepadTitles; if ($title -match [regex]::Escape([IO.Path]::GetFileNameWithoutExtension($leaf))) { break }; Start-Sleep -Milliseconds 300 }
    Shot "n-$src-notepad"
    $there = Test-Path -LiteralPath (Join-Path $dir $leaf)
    $fence = if ($src -eq 'explorer') { '' } else { ItemFence $leaf }
    $want = $New
    $ok = if ($want) { ($title -match [regex]::Escape([IO.Path]::GetFileNameWithoutExtension($leaf))) -and $there -and ($src -eq 'explorer' -or $fence -eq $home0) } else { -not $title -and ((ItemFence $leaf) -eq 'Apps') }
    $say = if ($want) { 'Notepad opens it, the file stays' } else { 'it goes into the fence' }
    Check $say $ok "notepad '$title'; where it was $there; fence '$fence'"
    Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force
    RemoveItems @($leaf)
    Start-Sleep -Milliseconds 800
  }
}

# ---- the recording (Part R): a .txt from one fence onto the Notepad shortcut in another

function Recording() {
  trap { PfTrap $_; continue }
  . C:\pf\kit\rec.ps1
  Case 'R setup'
  CloseWindows
  $leaf = '会议记录.txt'
  Set-Content -LiteralPath (Made (Join-Path $PfDesk $leaf)) "周五 10 点开会`r`n带上上周的数据" -Encoding UTF8
  # WScript.Shell cannot save a shortcut with a Chinese name: save it, then rename it.
  NewLink "$PfDesk\fdp-notepad.lnk" "$env:WINDIR\notepad.exe"
  Rename-Item -LiteralPath "$PfDesk\fdp-notepad.lnk" '记事本.lnk'
  [void]$made.Add("$PfDesk\记事本.lnk")
  PfStart -Lang 'zh-CN'
  ClearFences
  # Low on the screen: Notepad opens over the top part (where it was last), the fences stay in view.
  Pf fence create --title '文档' --rect '160,672,420,170' | Out-Null
  Pf fence create --title '常用软件' --rect '700,672,420,170' | Out-Null
  Start-Sleep -Seconds 1
  Pf item move (Join-Path $PfDesk $leaf) --to '文档' | Out-Null
  Pf item move "$PfDesk\记事本.lnk" --to '常用软件' | Out-Null
  Start-Sleep -Seconds 2
  $p = FencePt '文档' $leaf
  $q = FencePt '常用软件' '记事本.lnk'
  [G]::MoveTo(640, 560); Start-Sleep -Milliseconds 600
  $name = if ($New) { 'R-after' } else { 'R-before' }
  RecStart $name -X 0 -Y 0 -W 1600 -H 900 -Fps 12
  Start-Sleep -Milliseconds 800
  RecMark '把「会议记录.txt」拖到「记事本」的快捷方式上'
  Glide 640 560 $p[0] $p[1] 14 40
  Start-Sleep -Milliseconds 300
  MDown; Start-Sleep -Milliseconds 250
  Glide $p[0] $p[1] $q[0] $q[1] 30 45
  Start-Sleep -Milliseconds 900
  RecMark '松开鼠标'
  MUp
  Start-Sleep -Milliseconds 300
  Glide $q[0] $q[1] ($q[0] + 260) ($q[1] - 40) 10 40
  Start-Sleep -Seconds 4
  RecMark '结果'
  Start-Sleep -Seconds 3
  RecStop
  $title = NotepadTitles
  $fence = ItemFence $leaf
  Log "R: notepad '$title', the file's fence '$fence'"
  Check 'recorded' $true "notepad '$title'; fence '$fence'"
  Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force
}

# ---- run the part

# The drop onto a program while Windows keeps the program file's open waiting. Windows opens the
# file when the drag comes over the program's icon and starts the program inside the drop: the
# open is held either from before the drag ('over') or from the moment the pointer rests on the
# icon with the button still down ('drop'), so that the start is what waits.
function HoldArm($file, $holdMs, $out) {
  for ($try = 0; $try -lt 4; $try++) {
    Remove-Item -LiteralPath $out -Force -ErrorAction SilentlyContinue
    Start-Process powershell -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', 'C:\pf\kit\assets\hold-open.ps1', '-Path', "`"$file`"", '-HoldMs', "$holdMs", '-Out', "`"$out`"" -WindowStyle Hidden
    for ($i = 0; $i -lt 40 -and -not (Test-Path $out); $i++) { Start-Sleep -Milliseconds 250 }
    Start-Sleep -Milliseconds 300
    if (@(Get-Content $out -ErrorAction SilentlyContinue) -match ' armed ') { return $true }
    Log "hold-open: $((Get-Content $out -ErrorAction SilentlyContinue) -join ' / ')"; Start-Sleep -Seconds 1
  }
  return $false
}
function HeldDrops() {
  trap { PfTrap $_; continue }
  $holdMs = 3000
  foreach ($t in @(@{ what = 'a program'; file = 't2 exe.exe'; held = "$PfDesk\t2 exe.exe" }, @{ what = 'a shortcut to a program'; file = 't1 app.lnk'; held = $Cap })) {
    foreach ($at in 'over', 'drop') {
      $tag = "H onto $($t.what), the open held from the $(if ($at -eq 'over') { 'drag over' } else { 'drop' })"
      Case "$tag ($holdMs ms)"
      ClearRecv
      $leaves = @(NewItems $PfDesk 'one file')
      foreach ($leaf in $leaves) { [void]$made.Add((Join-Path $PfDesk $leaf)) }
      Start-Sleep -Seconds 2
      Pf item move @($leaves | ForEach-Object { Join-Path $PfDesk $_ }) --to Src | Out-Null
      Start-Sleep -Milliseconds 1200
      $p0 = FencePt 'Src' $leaves[0]; $q = FencePt 'Apps' $t.file
      $out = "$Fd\hold.txt"
      SelectPts @(, $p0)
      $ln = @(Get-Content (PfLogPath) -Encoding UTF8).Count
      if ($at -eq 'over') {
        $armed = HoldArm $t.held $holdMs $out
        DragDrop $p0[0] $p0[1] $q[0] $q[1] | Out-Null
      } else {
        [G]::MoveTo($p0[0], $p0[1]); Start-Sleep -Milliseconds 150
        [G]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); Nap 200
        Glide $p0[0] $p0[1] ($p0[0] + 14) ($p0[1] + 14) 3 30
        Glide ($p0[0] + 14) ($p0[1] + 14) $q[0] $q[1] 16 35
        Nap 500
        [G]::MoveTo($q[0] + 1, $q[1] + 1); Nap 600
        $armed = HoldArm $t.held $holdMs $out
        [G]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero); Nap 1000
      }
      # While the open is held: how long PecoFence takes to answer.
      $answers = @()
      for ($i = 0; $i -lt 3; $i++) { $answers += [int](Measure-Command { Pf fence list | Out-Null }).TotalMilliseconds; Start-Sleep -Milliseconds 300 }
      for ($i = 0; $i -lt 60 -and -not (@(Get-Content $out -ErrorAction SilentlyContinue) -match ' released'); $i++) { Start-Sleep -Milliseconds 250 }
      $r = Received 'exe' 10
      $hold = (@(Get-Content $out -ErrorAction SilentlyContinue) | ForEach-Object { ($_ -replace '^\S+ ', '') -replace ' [A-Z]:\\.*$', '' }) -join ' / '
      $since = @(Get-Content (PfLogPath) -Encoding UTF8 | Select-Object -Skip $ln)
      $stalls = @($since | Where-Object { $_ -match 'UI thread responding again' } | ForEach-Object { if ($_ -match 'ms=(\d+)') { [int]$Matches[1] } })
      $worst = if ($stalls.Count) { ($stalls | Measure-Object -Maximum).Maximum } else { 0 }
      $took = (@($since | Where-Object { $_ -match "the shell's Drop ran on the target's own thread" } | ForEach-Object { if ($_ -match ' ms=(\d+)') { $Matches[1] } }) -join ', ')
      $got = @($r.args | Where-Object { $_ -ne 'saved arg' } | ForEach-Object { LongP $_ })
      Check "$($tag): the open was held and let go" ($armed -and $hold -match 'broke' -and $hold -match 'released after') "hold: $hold"
      Check "$($tag): the program got the file once, the file stays" ($r -and $r.runs -eq 1 -and $got.Count -eq 1 -and $got[0] -eq (LongP (Join-Path $PfDesk $leaves[0])) -and (ItemFence $leaves[0]) -eq 'Src') "$(RecvText $r); the file is in '$(ItemFence $leaves[0])'"
      Check "$($tag): PecoFence answered while the open was held" ((($answers | Measure-Object -Maximum).Maximum -lt 1000) -and $worst -lt 300) "the command line was answered in $($answers -join ', ') ms; the UI thread's longest wait in the log: $worst ms; Windows' Drop took (ms): $took"
      RemoveItems $leaves
      ClearRecv
      Start-Sleep -Seconds 1
    }
  }
}

# The drop onto a program that Windows asks about first. A program with the mark of a download
# (Zone.Identifier, zone 3) that Windows has not seen brings SmartScreen's "Windows protected
# your PC" inside the drop (a window of its own program), and Windows' call is back when a
# person has answered: a call that waits as long as it likes. From a File Explorer window no
# drag loop of PecoFence's runs, so a click on a fence is taken at once; from a fence the
# clicks wait for the call (that drag's loop is on the thread of the windows).
function WarnWin($had, $sec = 12) {
  for ($i = 0; $i -lt $sec * 10; $i++) {
    foreach ($h in @([W]::Tops('ApplicationFrameWindow'))) { if ($had -notcontains $h) { Start-Sleep -Milliseconds 700; return $h } }
    Start-Sleep -Milliseconds 100
  }
  Log "no question of Windows; in front: $([W]::Info([G]::GetForegroundWindow()))"
  return [IntPtr]::Zero
}
function WarnShows($h) { return ($h -ne [IntPtr]::Zero -and [G]::IsWindowVisible($h)) }
# Presses the question's link or button whose name matches (the apostrophe of '^Don.t run$' is a
# typographic one).
function WarnPress($h, $regex) {
  $root = [Windows.Automation.AutomationElement]::FromHandle($h)
  $any = [Windows.Automation.Condition]::TrueCondition
  for ($k = 0; $k -lt 20; $k++) {
    $el = @($root.FindAll([Windows.Automation.TreeScope]::Descendants, $any)) | Where-Object { $_.Current.Name -match $regex } | Select-Object -First 1
    if ($el) { $el.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke(); Start-Sleep -Milliseconds 400; return $true }
    Start-Sleep -Milliseconds 250
  }
  Log "the question has no '$regex': $((@($root.FindAll([Windows.Automation.TreeScope]::Descendants, $any)) | ForEach-Object { $_.Current.Name } | Where-Object { $_ }) -join ' | ')"
  return $false
}
function WarnRun($h) { return ((WarnPress $h '^More info$') -and (WarnPress $h '^Run anyway$')) }
function CallLines($since) {
  $began = @($since | Where-Object { $_ -match "Windows' Drop is called on the target's own thread" })
  $ended = @($since | Where-Object { $_ -match "the shell's Drop ran on the target's own thread" })
  $stalls = @($since | Where-Object { $_ -match 'UI thread responding again' } | ForEach-Object { if ($_ -match 'ms=(\d+)') { [int]$Matches[1] } })
  return @{
    began = $began.Count; ended = $ended.Count
    own = ((@($began | ForEach-Object { if ($_ -match 'own_loop=(\w+)') { $Matches[1] } })) -join ',')
    took = ((@($ended | ForEach-Object { if ($_ -match ' ms=(\d+)') { $Matches[1] } })) -join ',')
    worst = $(if ($stalls.Count) { ($stalls | Measure-Object -Maximum).Maximum } else { 0 })
  }
}
function AskedDrops() {
  trap { PfTrap $_; continue }
  # A program of its own for every drop, each with other bytes: after "Run anyway" Windows
  # asks no more about that file.
  $webs = @('t8 web.exe', 't8 web2.exe', 't8 web3.exe', 't8 web4.exe', 't8 web5.exe')
  foreach ($web in $webs) {
    Copy-Item $Cap (Made "$PfDesk\$web")
    [IO.File]::AppendAllText("$PfDesk\$web", "$web $(Get-Date -Format o) $(Get-Random)")
    Set-Content -LiteralPath "$PfDesk\$web" -Stream Zone.Identifier -Value "[ZoneTransfer]`r`nZoneId=3"
  }
  # Windows' question stands in the middle of the screen (526,160 to 1074,667): what is clicked
  # and dragged while it is open stands beside it.
  Pf fence resize Src --w 470 --h 330 | Out-Null
  Pf fence move Src --x 1090 --y 470 | Out-Null
  $stay = @(NewItems $PfDesk 'several files')
  foreach ($leaf in $stay) { [void]$made.Add((Join-Path $PfDesk $leaf)) }
  Start-Sleep -Seconds 2
  Pf item move @($webs | ForEach-Object { "$PfDesk\$_" }) --to Apps | Out-Null
  Pf item move @($stay | ForEach-Object { Join-Path $PfDesk $_ }) --to Src | Out-Null
  Start-Sleep -Seconds 2
  $n = 0
  foreach ($src in 'a File Explorer window', 'a fence', 'a File Explorer window, then 退出 and Run anyway', 'a File Explorer window, then 退出 with the question left', 'a File Explorer window, then the session ends') {
    $tag = "W from $src"
    Case $tag
    $web = $webs[$n]; $n++; $two = $null
    ClearRecv
    # A question left by a run before.
    foreach ($old in @([W]::Tops('ApplicationFrameWindow'))) { Log "a window left: $([W]::Info($old))"; WarnPress $old '^Don.t run$' | Out-Null; Start-Sleep -Seconds 1 }
    $fromEx = $src -like 'a File Explorer*'
    $dir = if ($fromEx) { $SrcDir } else { $PfDesk }
    $leaves = @(NewItems $dir 'one file')
    foreach ($leaf in $leaves) { [void]$made.Add((Join-Path $dir $leaf)) }
    if ($fromEx) {
      [G]::SetForegroundWindow($script:ExSrc) | Out-Null
      Start-Sleep -Milliseconds 800
      $p0 = ExSelect $script:ExSrc $leaves
    } else {
      Start-Sleep -Seconds 2
      Pf item move @($leaves | ForEach-Object { Join-Path $PfDesk $_ }) --to Src | Out-Null
      Start-Sleep -Milliseconds 1200
      $p0 = FencePt 'Src' $leaves[0]
      SelectPts @(, $p0)
    }
    $q = FencePt 'Apps' $web
    if (-not $p0 -or -not $q) { Check "$($tag): the icons are there" $false "from $p0 to $q"; continue }
    $ln = @(Get-Content (PfLogPath) -Encoding UTF8).Count
    DragDrop $p0[0] $p0[1] $q[0] $q[1] | Out-Null
    $w = WarnWin @()
    Shot "W$n-question"
    Check "$($tag): Windows asks before it starts the program" ($w -ne [IntPtr]::Zero) "$(if ($w -ne [IntPtr]::Zero) { [W]::Info($w) })"
    if ($w -eq [IntPtr]::Zero) { RemoveItems $leaves; continue }
    $answers = @()
    for ($i = 0; $i -lt 3; $i++) { $answers += [int](Measure-Command { Pf fence list | Out-Null }).TotalMilliseconds; Start-Sleep -Milliseconds 200 }
    if ($src -eq 'a File Explorer window') {
      # A right-click on a fence's icon while the question is open.
      $r0 = FencePt 'Src' $stay[0]
      $sw = [Diagnostics.Stopwatch]::StartNew()
      [G]::RClick($r0[0], $r0[1])
      $menu = [IntPtr]::Zero
      while ($sw.ElapsedMilliseconds -lt 4000 -and $menu -eq [IntPtr]::Zero) { $m = @([W]::Tops('#32768')); if ($m.Count) { $menu = $m[0] } else { Nap 20 } }
      $menuMs = $sw.ElapsedMilliseconds
      $rows = if ($menu -ne [IntPtr]::Zero) { @(MenuRows $menu).Count } else { 0 }
      Check "$($tag): a right-click on a fence's icon opens its menu while the question is open" ($menu -ne [IntPtr]::Zero -and (WarnShows $w)) "the menu came after $menuMs ms with $rows rows; the question still shows: $(WarnShows $w)"
      CloseMenus
      if ($menu -ne [IntPtr]::Zero) {
        # A second drag meanwhile. Windows runs one drag at a time: until the first drop's call
        # is back no drag begins, from a second File Explorer window (onto Notepad as well,
        # with no PecoFence in it: tried 2026-12-08) or from a fence. The files stay.
        $two = @(NewItems $Into 'one file')
        foreach ($leaf in $two) { [void]$made.Add((Join-Path $Into $leaf)); [void]$made.Add((Join-Path $PfDesk $leaf)) }
        Start-Sleep -Milliseconds 1000
        # The point in fence Src is its bottom left: Windows' notifications come up over its
        # bottom right (tests/shell-drop.ps1, FencePt).
        $s = (FenceGet Src).windowRect; $a = (FenceGet Apps).windowRect
        $e = ExItem $script:ExTwo $two[0]
        if ($e) { $p = ExPt $e; DragDrop $p[0] $p[1] ([int]($s.x + 60)) ([int]($s.y + $s.h - 60)) | Out-Null }
        Start-Sleep -Milliseconds 1200
        $s1 = FencePt 'Src' $stay[1]
        DragDrop $s1[0] $s1[1] ([int]($a.x + $a.w - 60)) ([int]($a.y + $a.h - 50)) | Out-Null
        Start-Sleep -Milliseconds 1200
        $stays = Test-Path -LiteralPath (Join-Path $Into $two[0])
        Check "$($tag): no second drag begins while the drop is with Windows, the files stay" ($e -and $stays -and -not (ItemFence $two[0]) -and (ItemFence $stay[1]) -eq 'Src' -and (WarnShows $w)) "'$($two[0])' is still in its folder: $stays, in fence '$(ItemFence $two[0])'; '$($stay[1])' is in '$(ItemFence $stay[1])'; the question still shows: $(WarnShows $w)"
      }
    }
    $mid = CallLines @(Get-Content (PfLogPath) -Encoding UTF8 | Select-Object -Skip $ln)
    Check "$($tag): PecoFence answers while the question is open, and the log has the call without its end" ((($answers | Measure-Object -Maximum).Maximum -lt 1000) -and $mid.began -eq 1 -and $mid.ended -eq 0 -and $mid.worst -lt 300 -and $mid.own -eq "$(-not $fromEx)") "the command line was answered in $($answers -join ', ') ms; calls begun $($mid.began) (own_loop $($mid.own)), ended $($mid.ended); the UI thread's longest wait: $($mid.worst) ms"
    if ($src -like '*the session ends') {
      # What Windows sends a program when the session ends (a sign-out): WM_QUERYENDSESSION,
      # then WM_ENDSESSION with the session ending and ENDSESSION_LOGOFF. PecoFence waits
      # for no open then: Windows ends the session's programs.
      $h = [G]::FindWindowW('PecoFence.Control', [NullString]::Value); $r0 = [IntPtr]::Zero
      $sw = [Diagnostics.Stopwatch]::StartNew()
      [G]::SendMessageTimeoutW($h, 0x11, [IntPtr]0, [IntPtr]2147483648, 2, 5000, [ref]$r0) | Out-Null
      [G]::SendMessageTimeoutW($h, 0x16, [IntPtr]1, [IntPtr]2147483648, 2, 5000, [ref]$r0) | Out-Null
      while ($sw.ElapsedMilliseconds -lt 16000 -and (PfAlive)) { Nap 100 }
      $ms = $sw.ElapsedMilliseconds
      for ($i = 0; $i -lt 30 -and (Get-Process pecofence-shell -ErrorAction SilentlyContinue); $i++) { Start-Sleep -Milliseconds 100 }
      $helpers = @(Get-Process pecofence-shell -ErrorAction SilentlyContinue).Count
      $stalls = @(PfLogAll | Where-Object { $_ -match 'UI thread not responding|UI thread took no message' }).Count
      Check "$($tag): PecoFence ends at once, its helpers with it, and the end records no stall" (-not (PfAlive) -and $ms -lt 5000 -and $helpers -eq 0 -and $stalls -eq 0) "PecoFence runs: $(PfAlive) ($ms ms after the messages); helper processes left: $helpers; stall lines in the log: $stalls; the question still shows: $(WarnShows $w)"
      if (WarnShows $w) { WarnPress $w '^Don.t run$' | Out-Null }
      Get-Process pecofence, pecofence-watchdog, pecofence-shell -ErrorAction SilentlyContinue | Stop-Process -Force
      RemoveItems $leaves
      ClearRecv
      continue
    }
    if ($src -like '*退出*') {
      # 退出 in the tray menu while Windows' call is out: the fences and the tray icon go at
      # once; the process stays for the drop as for an open that is still with Windows, 10 s
      # at most, so the program still gets the file when the question is answered in time.
      $picked = TrayPick '^(退出|Quit|Exit)'
      $sw = [Diagnostics.Stopwatch]::StartNew()
      if ($src -like '*Run anyway') {
        Start-Sleep -Seconds 2
        $fences = @([W]::Tops('PecoFence.Fence')).Count
        $alive = PfAlive
        $pressed = WarnRun $w
        $sw.Restart()
        $r = Received 'exe' 8
        while ($sw.ElapsedMilliseconds -lt 12000 -and (PfAlive)) { Nap 100 }
        $ms = $sw.ElapsedMilliseconds
        Start-Sleep -Milliseconds 500
        $helpers = @(Get-Process pecofence-shell -ErrorAction SilentlyContinue).Count
        $stalls = @(PfLogAll | Where-Object { $_ -match 'UI thread not responding|UI thread took no message' }).Count
        $got = @($r.args | ForEach-Object { LongP $_ })
        Check "$($tag): the fences go at once, the program still gets the file, then PecoFence ends" ("$picked" -ne '' -and $fences -eq 0 -and $pressed -and $r -and $r.runs -eq 1 -and $got.Count -eq 1 -and -not (PfAlive) -and $helpers -eq 0 -and $stalls -eq 0) "picked '$picked'; 2 s later: fence windows $fences, the process runs: $alive; after 'Run anyway': $(RecvText $r); PecoFence runs: $(PfAlive) ($ms ms after the answer); helper processes left: $helpers; stall lines in the log: $stalls"
      } else {
        while ($sw.ElapsedMilliseconds -lt 16000 -and (PfAlive)) { Nap 100 }
        $ms = $sw.ElapsedMilliseconds
        $r = Received 'exe' 2
        $helpers = @(Get-Process pecofence-shell -ErrorAction SilentlyContinue).Count
        $stalls = @(PfLogAll | Where-Object { $_ -match 'UI thread not responding|UI thread took no message' }).Count
        Check "$($tag): PecoFence ends when it has waited 10 s for the drop" ("$picked" -ne '' -and -not (PfAlive) -and $ms -gt 8000 -and $ms -lt 14000 -and -not $r -and $helpers -eq 0 -and $stalls -eq 0) "picked '$picked'; PecoFence runs: $(PfAlive) ($ms ms after the pick); the question still shows: $(WarnShows $w); $(RecvText $r); helper processes left: $helpers; stall lines in the log: $stalls"
      }
      if (WarnShows $w) { WarnPress $w '^Don.t run$' | Out-Null }
      Get-Process pecofence, pecofence-watchdog, pecofence-shell -ErrorAction SilentlyContinue | Stop-Process -Force
      RemoveItems $leaves
      ClearRecv
      if ($n -lt $webs.Count) { PfStart; Start-Sleep -Seconds 3 }
      continue
    }
    $pressed = WarnRun $w
    $r = Received 'exe' 10
    Start-Sleep -Milliseconds 800
    # A click that waited for Windows' call (the build before) opens its menu now.
    CloseMenus
    if (WarnShows $w) { WarnPress $w '^Don.t run$' | Out-Null }
    $end = CallLines @(Get-Content (PfLogPath) -Encoding UTF8 | Select-Object -Skip $ln)
    $got = @($r.args | ForEach-Object { LongP $_ })
    $there = Test-Path -LiteralPath (Join-Path $dir $leaves[0])
    if ($src -eq 'a File Explorer window' -and $two) {
      # The call is back: the file of the second window can be dragged into a fence.
      $e = ExItem $script:ExTwo $two[0]
      if ($e) { $p = ExPt $e; DragDrop $p[0] $p[1] ([int]($s.x + 60)) ([int]($s.y + $s.h - 60)) | Out-Null }
      Start-Sleep -Milliseconds 1500
      Check "$($tag): with the call back a file dragged from the second window goes into the fence" ((ItemFence $two[0]) -eq 'Src') "'$($two[0])' is in '$(ItemFence $two[0])'"
    }
    Check "$($tag): after 'Run anyway' the program got the file once, the file stays" ($pressed -and $r -and $r.runs -eq 1 -and $got.Count -eq 1 -and $got[0] -eq (LongP (Join-Path $dir $leaves[0])) -and $there -and $end.ended -eq 1 -and $end.worst -lt 300) "$(RecvText $r); the file is there: $there; Windows' Drop took $($end.took) ms; the UI thread's longest wait: $($end.worst) ms"
    RemoveItems $leaves
    ClearRecv
    Start-Sleep -Seconds 1
  }
}

if ($Part -eq 'X') { ExplorerOwn }
if ($Part -in @('A', 'B', 'C', 'D', 'N', 'H', 'W')) { Case 'setup'; Setup }
# Right of the first four columns of 「桌面」, where its new icons go.
# Part W: a second window left of it, whose rows stay in view beside the first window.
if ($Part -eq 'W') { $script:ExTwo = ExOpen $Into 0 430 336 420 }
if ($Part -in @('C', 'D', 'N', 'W')) { $script:ExSrc = ExOpen $SrcDir 340 420 540 450 }
if ($Part -eq 'A') { Matrix 'fence' }
if ($Part -eq 'B') { Matrix 'inbox' }
if ($Part -eq 'C') { Matrix 'explorer' }
if ($Part -eq 'D') { foreach ($s in @('fence', 'inbox', 'explorer')) { ModDrops $s } }
if ($Part -eq 'N') { NotepadDrops }
if ($Part -eq 'H') { HeldDrops }
if ($Part -eq 'W') { AskedDrops }
if ($Part -eq 'R') { Recording }

Case 'cleanup'
CloseWindows
if (PfAlive) { PfQuit }
foreach ($p in $made) { Remove-Item -LiteralPath $p -Recurse -Force -ErrorAction SilentlyContinue }
foreach ($t in $Targets) { Remove-Item -LiteralPath (Join-Path $PfDesk $t.file) -Force -ErrorAction SilentlyContinue }
Remove-Item -LiteralPath "$PfDesk\t7 notepad.lnk" -Force -ErrorAction SilentlyContinue
