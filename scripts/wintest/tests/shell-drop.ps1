# A drop or a paste of data that is no plain list of files is played on the destination
# folder's own drop target, and that target lives in the shell helper (plan-rest.md, step 3):
# pecofence-shell.exe --verb drop binds it and hands it to PecoFence as a marshalled interface,
# PecoFence calls it. Windows loads the drag-and-drop handlers of other programs into the process
# the target lives in. PecoFence's log says "ran in helper" (what=drop) with the process for each one,
# and never "done in pecofence.exe"; on a box with real programs (tests/real-programs.sh) the
# module guard finds none of their modules in pecofence.exe. The source program of the files that
# are on no disk is assets\virtual-source.cs. What is measured goes to shots\shell-drop.tsv.
#   A  files that are on no disk dragged from a program onto a fence of the desktop and onto a
#      folder fence, whole by size and hash; a file of 300 MB whose bytes come 3 s late (the UI
#      thread answers all along); a right-button drag, its menu answered and left; a drag held
#      over a fence and given up with Esc (the effects the source is shown, no helper started)
#   F  a source that turns the calls of other programs away while it waits in its drop (a
#      message filter): its file is whole, and it saw only calls that belong to its drop
#   Z  files out of a zip in a File Explorer window: dragged, copied and pasted, cut and pasted
#   C  a program's clipboard of a file whose bytes come late, pasted; something else copied
#      right after Ctrl+V is not what gets pasted
#   G  a picture dragged out of Edge
#   H  (run.sh --extra target/wintest-shellext) the test extension as a drag-and-drop handler
#      that crashes, and one that never returns: PecoFence is the same process and answers
#      meanwhile, the source gets its answer at the 30 s limit, the next drop works; the other
#      two limits: the handler's entry in the menu never returns (10 s without work after the menu went),
#      and the helper held still right after its start (5 s from the request)
#   Q  (run.sh --extra target/wintest-shellext) PecoFence is told to quit while the drop's call
#      into the helper is out (the test handler never returns): by 退出 in the tray menu, and by
#      the end of the session. PecoFence ends, every helper process with it (the drop's, the
#      menus', the kept one), and the end records no stall. Before the loop inside the call
#      gave the call up at a quit, the quit was lost and PecoFence stayed with its fences gone.
#      --var Toast=1: a notification of Windows is up at the screen's bottom right during the
#      first case's drop.
#   run.sh --var Part=A ... (default: AFZCG; H and Q need --extra)
trap { PfTrap $_; continue }
if (-not $Part) { $Part = 'AFZCG' }
if ($Part -match 'H|Q') { $PfAllowLogErrors = $true }
$Sd = "$PfRun\sd"; $SrcLog = "$Sd\src.log"; $Folder = "$Sd\folder"
New-Item -ItemType Directory -Force $Sd, $Folder | Out-Null
Add-Type @'
using System; using System.Runtime.InteropServices; using System.Diagnostics;
public static class Sd {
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  public static string Proc(IntPtr h) { uint pid; GetWindowThreadProcessId(h, out pid); try { return Process.GetProcessById((int)pid).ProcessName; } catch { return "?"; } }
  [DllImport("ntdll.dll")] static extern int NtSuspendProcess(IntPtr h);
  // Every thread of the process stands still, as inside a module that hangs while the process starts.
  public static bool Suspend(int pid) { try { using (var p = Process.GetProcessById(pid)) { return NtSuspendProcess(p.Handle) == 0; } } catch { return false; } }
}
'@
function Note($what, $value) { "$Part" + [char]9 + $what + [char]9 + $value | Add-Content "$PfShots\shell-drop.tsv" -Encoding UTF8; Log "SD $($what): $value" }
function Running() { return $null -ne (Get-Process pecofence -ErrorAction SilentlyContinue) }
function Front() { $h = [L]::GetForegroundWindow(); $c = [L]::Cls($h); if (-not [G]::IsWindowVisible($h)) { $c = "$c(hidden)" }; return "$c/$([Sd]::Proc($h))" }
function LogN() { return @(Get-Content (PfLogPath) -Encoding UTF8).Count }
function OpLines($n) { return @(Get-Content (PfLogPath) -Encoding UTF8 | Select-Object -Skip $n | Where-Object { $_ -match 'drop: |drop handed|shell drop|single-shot|pasted through the shell|paste through the shell|done in pecofence.exe|not known|CRASH|shell extension loaded' } | ForEach-Object { ($_ -replace '^\S+\s+\S+\s+', '') -replace 'pecofence::helper: pecofence_\w+(::\w+)*: ', 'helper: ' }) }
function Helpers() { return @(Get-CimInstance Win32_Process -Filter "Name='pecofence-shell.exe'" | ForEach-Object { "$($_.ProcessId):$(($_.CommandLine -replace '^.*pecofence-shell.exe"?\s*', '') -replace '--dumps.*$', '')" }) }
# The hash of a file, waited for while the copy still has it open.
function Sha($path) {
  if (-not (Test-Path -LiteralPath $path)) { return 'no file' }
  for ($i = 0; $i -lt 60; $i++) { $h = Get-FileHash -LiteralPath $path -Algorithm SHA256 -ErrorAction SilentlyContinue; if ($h -and $h.Hash) { return $h.Hash.ToLowerInvariant() }; Start-Sleep -Milliseconds 500 }
  return 'not readable'
}
function SrcLines() { if (Test-Path $SrcLog) { return @(Get-Content $SrcLog) }; return @() }
function SrcStop() { Get-Process pf_virtual_source -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep -Milliseconds 300 }
# The source's window at 60,560 (220 x 120), started with the given arguments.
function SrcStart([string[]]$more) {
  SrcStop; Remove-Item $SrcLog -ErrorAction SilentlyContinue
  $quoted = @(@("$SrcLog", '60', '560') + $more | ForEach-Object { if ($_ -match '\s') { '"' + $_ + '"' } else { $_ } })
  Start-Process "$Sd\pf_virtual_source.exe" -ArgumentList $quoted
  for ($i = 0; $i -lt 200 -and -not (@(SrcLines) -match ' ready$'); $i++) { Start-Sleep -Milliseconds 100 }
  Start-Sleep -Milliseconds 400
}
function Drag($x1, $y1, $x2, $y2, [switch]$Right) {
  [G]::MoveTo($x1, $y1); Start-Sleep -Milliseconds 150
  if ($Right) { [G]::mouse_event(8, 0, 0, 0, [UIntPtr]::Zero) } else { MDown }; Nap 200
  Glide $x1 $y1 ($x1 + 14) ($y1 + 14) 3 30
  Glide ($x1 + 14) ($y1 + 14) $x2 $y2 14 30
  Nap 400
  [G]::MoveTo($x2 + 1, $y2 + 1); Nap 300
  if ($Right) { [G]::mouse_event(16, 0, 0, 0, [UIntPtr]::Zero) } else { MUp }
}
# The point of a drop in a fence: its empty bottom left. Not the bottom right: Windows shows its
# notifications at the screen's bottom right (1221,712 to 1583,838 at 1600x900), over that corner
# of the lower fence, and a drag that comes over one leaves the fence (shell-drop-Q, 2026-12-08:
# the drop of its first case did not land in 2 of 4 runs; the same with a notification made
# for it, --var Toast=1).
function FencePt($title) { $r = (FenceGet $title).windowRect; return @([int]($r.x + 150), [int]($r.y + $r.h - 50)) }
function Mods($what) {
  ModLook $what
  $new = @($script:ModSeen.Values | Where-Object { $_.path -notlike "$env:SystemRoot\*" -and $_.path -notlike "$PfApp\*" } | ForEach-Object { [IO.Path]::GetFileName($_.path) })
  Note "modules in pecofence.exe after $what" "$($new.Count): $($new -join ', ')"
}
# One drop of the source onto a fence: what landed (size and hash against the source's), the effect the source got, the log.
function SrcDrop($what, $title, $dir, [string[]]$srcArgs, $name, [int]$wait = 20, [switch]$Right, [scriptblock]$Menu = $null) {
  SrcStart $srcArgs
  $p = FencePt $title; $ln = LogN
  $sw = [Diagnostics.Stopwatch]::StartNew()
  Drag 170 620 $p[0] $p[1] -Right:$Right
  if ($Menu) { & $Menu }
  $file = Join-Path $dir "$name 0.bin"
  $want = (@(SrcLines) -match "file $name 0.bin" | Select-Object -First 1) -replace '^.*size (\d+) sha256 (\w+).*$', '$1 $2'
  for ($i = 0; $i -lt $wait * 10 -and -not (@(SrcLines) -match 'drag ended'); $i++) { Start-Sleep -Milliseconds 100 }
  $ended = $sw.ElapsedMilliseconds
  # The bytes may still be written when the drop has returned.
  $size = [long]($want -split ' ')[0]
  for ($i = 0; $i -lt $wait * 10 -and -not ((Test-Path -LiteralPath $file) -and (Get-Item -LiteralPath $file).Length -eq $size); $i++) { Start-Sleep -Milliseconds 100 }
  Start-Sleep -Milliseconds 1500
  $got = if (Test-Path -LiteralPath $file) { "$((Get-Item -LiteralPath $file).Length) $(Sha $file)" } else { 'no file' }
  $state = if ($got -eq $want) { 'whole, the hash is that of the source' } else { "DIFFERS: got $got, wanted $want" }
  $said = (@(SrcLines) -match 'drag ended' | Select-Object -Last 1) -join ' / '
  $calls = (@(SrcLines) -match 'message filter: |GetData FileGroup|ready on thread' | ForEach-Object { $_ -replace '^\S+ ', '' } | Group-Object | ForEach-Object { "$($_.Count) x $($_.Name)" }) -join '; '
  if ($calls) { Note "$($what): what the message filter of the source saw" $calls }
  Note "$($what): the file" "$state; the drag of the source ended after $ended ms: $said; in the fence: '$(ItemFence "$name 0.bin")'; in front: $(Front)"
  Note "$($what): the effects the source was shown on the way" ((@(SrcLines) -match ' feedback: ' | ForEach-Object { $_ -replace '^\S+ feedback: ', '' }) -join ' > ')
  Note "$($what): log" ((OpLines $ln) -join ' || ')
  Note "$($what): helper processes 1.5 s after the file was whole" ((Helpers) -join ' | ')
  Shot ("sd-" + ($what -replace '[^a-z0-9]+', '-'))
  Remove-Item -LiteralPath $file -Force -ErrorAction SilentlyContinue
  return ($got -eq $want)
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

Case 'setup'
CloseWindows
Set-Culture en-US
Add-Type -OutputAssembly "$Sd\pf_virtual_source.exe" -OutputType WindowsApplication -ReferencedAssemblies System.Windows.Forms, System.Drawing -TypeDefinition (Get-Content 'C:\pf\kit\assets\virtual-source.cs' -Raw)
PfStart
Pf settings set featureTips false | Out-Null
ClearFences | Out-Null
Pf fence create --title SD --rect '960,40,560,360' | Out-Null
Pf fence create --portal $Folder --rect '960,440,560,360' | Out-Null
Start-Sleep -Seconds 3
$null = PfWaitLog 'shell menu prewarmed|shell menu prewarm failed|shell menu not prewarmed' 60
Start-Sleep -Seconds 2
$script:ModSeen = @{}
Check 'the source program and the two fences are there' ((Test-Path "$Sd\pf_virtual_source.exe") -and [bool](FenceGet 'SD').windowRect -and [bool](FenceGet 'folder').windowRect) "fences: $((@(PfJson fence list) | ForEach-Object { $_.title }) -join ', ')"
$script:SdLog = LogN

if ($Part -match 'A') {
  Case 'A: files that are on no disk, dragged from a program'
  $ok = SrcDrop 'a small file onto a fence of the desktop' 'SD' $PfDesk @('--name', 'sd small') 'sd small'
  Check 'A1 a small file dropped on a fence of the desktop is whole' $ok ''
  $ok = SrcDrop 'a small file onto a folder fence' 'folder' $Folder @('--name', 'sd inf') 'sd inf'
  Check 'A2 a small file dropped on a folder fence is whole' $ok ''
  Mods 'two drops of files that are on no disk'
  $ok = SrcDrop 'a source that turns the calls of other programs away while it waits' 'SD' $PfDesk @('--name', 'sd filter', '--filter') 'sd filter'
  Check 'A3 the file of a source with a message filter is whole' $ok ''
  $ok = SrcDrop 'a file of 300 MB whose bytes come 3 s late' 'folder' $Folder @('--name', 'sd big', '--size', '314572800', '--delay', '3000') 'sd big' 90
  Check 'A4 the large late file is whole' $ok ''
  # The helper's program file is new after every update, and a virus scanner checks a new program
  # file at its first run: Windows makes the drop's process only when the check is over. Its
  # open is kept waiting 7 s (assets\hold-open.ps1). The 5 s to the drop target ran from the ask:
  # held 6 s nothing was dropped and the notice came; they run from the process's start.
  $out = "$PfRun\sd-hold.txt"; Remove-Item $out -ErrorAction SilentlyContinue
  Start-Process powershell -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', 'C:\pf\kit\assets\hold-open.ps1', '-Path', "$PfApp\pecofence-shell.exe", '-HoldMs', '7000', '-WaitSec', '60', '-Out', $out -WindowStyle Hidden
  for ($i = 0; $i -lt 150 -and -not (Test-Path $out); $i++) { Start-Sleep -Milliseconds 100 }
  $ln = LogN
  $ok = SrcDrop 'a small file, the start of the drop''s process held 7 s' 'SD' $PfDesk @('--name', 'sd held') 'sd held' 30
  $failed = @(Get-Content (PfLogPath) -Encoding UTF8 | Select-Object -Skip $ln | Where-Object { $_ -match 'shell drop failed|is ended before it started|came after its ask was given up' }).Count
  $start = "$(@(Get-Content (PfLogPath) -Encoding UTF8 | Select-Object -Skip $ln | Where-Object { $_ -match 'drop: its process is there' }) | Select-Object -Last 1)"
  $startMs = if ($start -match 'start_ms=([\d.]+)') { [double]$Matches[1] } else { -1 }
  Check 'A5 with the start of its process held 7 s the drop lands when the process is there, without a notice' ($ok -and $failed -eq 0 -and $startMs -ge 6500) "whole: $ok; lines of a failed drop: $failed; its process there after $startMs ms; hold: $((Get-Content $out -ErrorAction SilentlyContinue) -join ' / ')"
  Start-Sleep -Seconds 4
  Note 'helper processes 5 s later' ((Helpers) -join ' | ')
  # The right button: the folder's own menu of the drop, answered by keyboard, then by a click elsewhere.
  $ok = SrcDrop 'a right-button drag, the menu answered with Enter' 'folder' $Folder @('--name', 'sd right') 'sd right' 20 -Right -Menu { $m = MenuWin 5; Note 'a right-button drag: the menu' "$(if ($m -ne [IntPtr]::Zero) { "$(MenuTexts $m) of $([Sd]::Proc($m)); in front: $(Front)" } else { 'none' })"; Shot 'sd-right-menu'; Start-Sleep -Milliseconds 400; if ($m -ne [IntPtr]::Zero) { $null = MenuPick '^Copy here' $m } }
  Check 'A5 the right-button drag copied the file after Enter in its menu' $ok ''
  $ok = SrcDrop 'a right-button drag, the menu left by a click elsewhere' 'folder' $Folder @('--name', 'sd away') 'sd away' 6 -Right -Menu { $m = MenuWin 5; Start-Sleep -Milliseconds 400; [G]::Click(1500, 860); Start-Sleep -Milliseconds 800; Note 'a right-button drag: after a click elsewhere' "menus left: $(if ((MenuWin 1) -ne [IntPtr]::Zero) { 1 } else { 0 }); in front: $(Front)" }
  Check 'A6 the click elsewhere left the menu and nothing was copied' (-not $ok -and -not (Test-Path "$Folder\sd away 0.bin")) ''
  CloseMenus
  # The pointer rests over the fence with the button held, then Esc: the hover is PecoFence's
  # own (the folder's target is asked at the drop only), and a drag given up starts no helper.
  SrcStart @('--name', 'sd esc', '--delay', '3000')
  $p = FencePt 'SD'; $ln = LogN
  [G]::MoveTo(170, 620); Nap 150; MDown; Nap 200
  Glide 170 620 184 634 3 30
  Glide 184 634 $p[0] $p[1] 14 30
  Nap 1200
  [G]::Press(0x1B); Nap 400; MUp
  for ($i = 0; $i -lt 50 -and -not (@(SrcLines) -match 'drag ended'); $i++) { Start-Sleep -Milliseconds 100 }
  Start-Sleep -Milliseconds 1500
  $said = (@(SrcLines) -match 'drag ended' | Select-Object -Last 1) -join ' / '
  $fb = (@(SrcLines) -match ' feedback: ' | ForEach-Object { $_ -replace '^\S+ feedback: ', '' }) -join ' > '
  $started = @(OpLines $ln | Where-Object { $_ -match 'single-shot process started' }).Count
  Note 'a drag held over a fence for 1.2 s, then Esc' "$said; the effects the source was shown: $fb; drop processes started: $started; helpers: $((Helpers) -join ' | ')"
  Check 'A7 a drag given up with Esc over a fence copies nothing and starts no helper' ($said -match 'effect None' -and $started -eq 0 -and -not (Test-Path "$PfDesk\sd esc 0.bin")) "effects shown while it hovered: $fb"
  SrcStop
  Mods 'part A'
}

if ($Part -match 'F') {
  Case 'F: a source with a message filter'
  $ok = SrcDrop 'a source that turns the calls of other programs away while it waits' 'SD' $PfDesk @('--name', 'sd filter', '--filter') 'sd filter'
  $saw = (@(SrcLines) -match 'message filter: ' | ForEach-Object { $_ -replace '^\S+ ', '' } | Group-Object | ForEach-Object { "$($_.Count) x $($_.Name)" }) -join '; '
  Check 'F1 the file of a source with a message filter is whole, and every call it got belongs to its drop' ($ok -and $saw -match 'type 2 taken' -and $saw -notmatch 'turned away|type [1345]') $saw
  $ok = SrcDrop 'the same source, a late file of 50 MB onto a folder fence' 'folder' $Folder @('--name', 'sd fbig', '--filter', '--size', '52428800', '--delay', '1500') 'sd fbig' 60
  Check 'F2 the late file of a source with a message filter is whole' $ok ''
  SrcStop
}

function ExOpen($path, $x, $y, $w, $h) {
  Start-Process explorer.exe ('"' + $path + '"')
  for ($i = 0; $i -lt 60; $i++) {
    foreach ($win in @((New-Object -ComObject Shell.Application).Windows())) {
      $p = try { $win.Document.Folder.Self.Path } catch { '' }
      if ($p -eq $path) { $hw = [IntPtr]$win.HWND; [L]::MoveWindow($hw, $x, $y, $w, $h, $true) | Out-Null; Start-Sleep -Milliseconds 1200; return $hw }
    }
    Start-Sleep -Milliseconds 250
  }
  return [IntPtr]::Zero
}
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
function Landed($what, $file, $text, $fence, $ln, $sec = 10) {
  for ($i = 0; $i -lt $sec * 10 -and -not (Test-Path -LiteralPath $file); $i++) { Start-Sleep -Milliseconds 100 }
  Start-Sleep -Milliseconds 1500
  $got = if (Test-Path -LiteralPath $file) { "$(Get-Content -LiteralPath $file -Raw)".Trim() } else { 'no file' }
  $in = ItemFence (Split-Path -Leaf $file)
  Note "$($what): the file" "$(if ($got -eq $text) { 'there with its text' } else { "DIFFERS: '$got'" }); in the fence '$in' (wanted '$fence'); in front: $(Front)"
  Note "$($what): log" ((OpLines $ln) -join ' || ')
  return ($got -eq $text -and $in -eq $fence)
}

if ($Part -match 'Z') {
  Case 'Z: files out of a zip, dragged and pasted'
  New-Item -ItemType Directory -Force "$Sd\zsrc" | Out-Null
  foreach ($k in 'a', 'b', 'c', 'd', 'e') { Set-Content -LiteralPath "$Sd\zsrc\sd zipped $k.txt" "from a zip $k" -Encoding UTF8 }
  Compress-Archive -Path "$Sd\zsrc\*" -DestinationPath "$Sd\sd pack.zip" -Force
  $ex = ExOpen "$Sd\sd pack.zip" 20 40 900 480
  $a = ExPick $ex 'sd zipped a.txt'; $p = FencePt 'SD'; $ln = LogN
  if ($a) { Drag $a[0] $a[1] $p[0] $p[1] }
  $ok = Landed 'a file dragged out of a zip onto a fence of the desktop' "$PfDesk\sd zipped a.txt" 'from a zip a' 'SD' $ln
  Check 'Z1 the file dragged out of a zip is on the desktop, in the fence' $ok ''
  $a = ExPick $ex 'sd zipped b.txt'; $p = FencePt 'folder'; $ln = LogN
  if ($a) { Drag $a[0] $a[1] $p[0] $p[1] }
  $ok = Landed 'a file dragged out of a zip onto a folder fence' "$Folder\sd zipped b.txt" 'from a zip b' 'folder' $ln
  Check 'Z2 the file dragged out of a zip is in the folder fence' $ok ''
  Mods 'two drops out of a zip'
  # Copied inside the zip, pasted into the fences.
  $a = ExPick $ex 'sd zipped c.txt'; if ($a) { [G]::Click($a[0], $a[1]); Start-Sleep -Milliseconds 300; Chord 0x11 0x43; Start-Sleep -Milliseconds 500 }
  $p = FencePt 'SD'; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 400; $ln = LogN
  Chord 0x11 0x56
  $ok = Landed 'a file copied inside a zip, Ctrl+V in a fence of the desktop' "$PfDesk\sd zipped c.txt" 'from a zip c' 'SD' $ln
  Check 'Z3 the file copied inside a zip is pasted into the fence' $ok ''
  $a = ExPick $ex 'sd zipped e.txt'; if ($a) { [G]::Click($a[0], $a[1]); Start-Sleep -Milliseconds 300; Chord 0x11 0x43; Start-Sleep -Milliseconds 500 }
  $p = FencePt 'folder'; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 400; $ln = LogN
  Chord 0x11 0x56
  $ok = Landed 'a file copied inside a zip, Ctrl+V in a folder fence' "$Folder\sd zipped e.txt" 'from a zip e' 'folder' $ln
  Check 'Z4 the file copied inside a zip is pasted into the folder fence' $ok ''
  # Cut inside the zip, pasted: the zip loses the file.
  $a = ExPick $ex 'sd zipped d.txt'; if ($a) { [G]::Click($a[0], $a[1]); Start-Sleep -Milliseconds 300; Chord 0x11 0x58; Start-Sleep -Milliseconds 500 }
  $p = FencePt 'folder'; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 400; $ln = LogN
  Chord 0x11 0x56
  $ok = Landed 'a file cut inside a zip, Ctrl+V in a folder fence' "$Folder\sd zipped d.txt" 'from a zip d' 'folder' $ln
  Start-Sleep -Seconds 2
  Add-Type -AssemblyName System.IO.Compression.FileSystem
  $z = [IO.Compression.ZipFile]::OpenRead("$Sd\sd pack.zip"); $left = @($z.Entries | ForEach-Object { $_.Name }); $z.Dispose()
  Note 'a file cut inside a zip: what the zip still holds' ($left -join ', ')
  Check 'Z5 the file cut inside a zip is pasted, and the zip no longer holds it' ($ok -and $left -notcontains 'sd zipped d.txt') "the zip holds: $($left -join ', ')"
  Mods 'part Z'
  Start-Sleep -Seconds 3
  CloseWindows
  Start-Sleep -Seconds 2
  # A box the zip's own move may have left is closed.
  foreach ($w in @([W]::Tops('OperationStatusWindow'))) { if ([G]::IsWindowVisible($w)) { Log "a box left after the cut from the zip: '$([W]::Title($w))' of $([Sd]::Proc($w)), closed"; [W]::PostMessageW($w, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null } }
  Start-Sleep -Seconds 1
}

if ($Part -match 'C') {
  Case 'C: the clipboard of a program whose files are on no disk'
  # The source puts its data on the clipboard itself; the bytes come 2 s late.
  SrcStart @('--name', 'sd clip', '--size', '20000000', '--delay', '2000', '--clipboard')
  Note 'the source put its data on the clipboard' ((@(SrcLines) -match 'on the clipboard') -join ' / ')
  $want = (@(SrcLines) -match 'file sd clip 0.bin' | Select-Object -First 1) -replace '^.*size (\d+) sha256 (\w+).*$', '$1 $2'
  $p = FencePt 'folder'; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 400; $ln = LogN
  $sw = [Diagnostics.Stopwatch]::StartNew(); Chord 0x11 0x56
  for ($i = 0; $i -lt 300 -and -not ((Test-Path "$Folder\sd clip 0.bin") -and (Get-Item "$Folder\sd clip 0.bin").Length -eq 20000000); $i++) { Start-Sleep -Milliseconds 100 }
  $ms = $sw.ElapsedMilliseconds; Start-Sleep -Milliseconds 1500
  $got = if (Test-Path "$Folder\sd clip 0.bin") { "$((Get-Item "$Folder\sd clip 0.bin").Length) $(Sha "$Folder\sd clip 0.bin")" } else { 'no file' }
  $state = if ($got -eq $want) { 'whole, the hash is that of the source' } else { "DIFFERS: got $got, wanted $want" }
  $lines = (OpLines $ln) -join ' || '
  Note 'Ctrl+V of a late file of a program into a folder fence' "$state after $ms ms; in front: $(Front); log: $lines"
  Check 'C1 the pasted file is whole' ($got -eq $want) ''
  Remove-Item "$Folder\sd clip 0.bin" -Force -ErrorAction SilentlyContinue
  # B copied while A's paste starts: A or nothing lands, never B.
  foreach ($gap in 0, 15, 40, 80, 150) {
    SrcStart @('--name', "sd A$gap", '--clipboard')
    $p = FencePt 'folder'; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 400; $ln = LogN
    Chord 0x11 0x56
    if ($gap) { Start-Sleep -Milliseconds $gap }
    $d = New-Object Windows.Forms.DataObject
    $bytes = [Text.Encoding]::UTF8.GetBytes('contents B'); $fgd = New-Object byte[] (4 + 592)
    [BitConverter]::GetBytes([int]1).CopyTo($fgd, 0); [BitConverter]::GetBytes([uint32]0x40).CopyTo($fgd, 4); [BitConverter]::GetBytes([uint32]$bytes.Length).CopyTo($fgd, 4 + 68)
    [Text.Encoding]::Unicode.GetBytes("sd B$gap.txt").CopyTo($fgd, 4 + 72)
    $d.SetData('FileGroupDescriptorW', (New-Object IO.MemoryStream(, $fgd))); $d.SetData('FileContents', (New-Object IO.MemoryStream(, $bytes)))
    [Windows.Forms.Clipboard]::SetDataObject($d, $true)
    Start-Sleep -Seconds 3
    $a = Test-Path "$Folder\sd A$gap 0.bin"; $b = Test-Path "$Folder\sd B$gap.txt"
    $lines = (OpLines $ln) -join ' || '
    Note "B copied $gap ms after Ctrl+V of A" "A landed=$a B landed=$b; log: $lines"
    Check "C2 B copied $gap ms after the paste of A began: B is not pasted" (-not $b) "A=$a B=$b"
  }
  SrcStop
  Mods 'part C'
}

if ($Part -match 'G') {
  Case 'G: a picture dragged out of Edge'
  $pic = "$Sd\sd picture.png"
  $bmp = New-Object Drawing.Bitmap 360, 240; $g = [Drawing.Graphics]::FromImage($bmp); $g.Clear([Drawing.Color]::Tomato); $g.FillEllipse([Drawing.Brushes]::Navy, 60, 40, 240, 160); $g.Dispose(); $bmp.Save($pic, [Drawing.Imaging.ImageFormat]::Png); $bmp.Dispose()
  $server = Start-Process powershell.exe -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', 'C:\pf\kit\assets\serve-picture.ps1', '-Port', '18753', '-Picture', ('"' + $pic + '"') -WindowStyle Hidden -PassThru
  Start-Sleep -Seconds 2
  $edge = (Get-Item 'Env:ProgramFiles(x86)').Value + '\Microsoft\Edge\Application\msedge.exe'
  Start-Process $edge -ArgumentList '--no-first-run', '--no-default-browser-check', ('--user-data-dir="' + "$Sd\edge" + '"'), '--app=http://127.0.0.1:18753/', '--window-position=40,60', '--window-size=520,420'
  $win = [IntPtr]::Zero
  for ($i = 0; $i -lt 80 -and $win -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 250; $win = @([W]::Tops('Chrome_WidgetWin_1') | Where-Object { [W]::Title($_) -match 'sd page' }) | Select-Object -First 1; if (-not $win) { $win = [IntPtr]::Zero } }
  Start-Sleep -Seconds 2
  $r = Rect $win
  Note 'Edge: its window' "$(if ($win -ne [IntPtr]::Zero) { "$($r.L),$($r.T),$($r.R - $r.L)x$($r.B - $r.T) '$([W]::Title($win))'" } else { 'none' })"
  Shot 'sd-edge'
  # The picture is at the top left of the page, 360 x 240: its middle, under the title bar.
  $sx = $r.L + 190; $sy = $r.T + 160
  foreach ($to in @(@('SD', $PfDesk), @('folder', $Folder))) {
    $p = FencePt $to[0]; $ln = LogN
    Drag $sx $sy $p[0] $p[1]
    $file = Join-Path $to[1] 'sd picture.png'
    for ($i = 0; $i -lt 100 -and -not (Test-Path -LiteralPath $file); $i++) { Start-Sleep -Milliseconds 100 }
    Start-Sleep -Milliseconds 1500
    $landed = @(Get-ChildItem -LiteralPath $to[1] -Force | Where-Object { $_.Name -like 'sd*picture*' -or $_.Name -like '*.png' -or $_.Name -like '*.url' } | ForEach-Object { $_.Name })
    $same = (Test-Path -LiteralPath $file) -and ((Sha $file) -eq (Sha $pic))
    $lines = (OpLines $ln) -join ' || '
    Note "a picture dragged out of Edge onto the fence '$($to[0])'" "the bytes of the picture are those of the page=$same; in that folder now: $($landed -join ', '); in the fence '$(ItemFence 'sd picture.png')'; in front: $(Front); log: $lines"
    Check "G the picture dragged out of Edge is in the fence '$($to[0])'" $same ''
  }
  # The right button: what Edge does with it.
  $p = FencePt 'SD'; $ln = LogN
  Drag $sx $sy $p[0] $p[1] -Right
  Start-Sleep -Milliseconds 1200
  $m = MenuWin 2
  $lines = (OpLines $ln) -join ' || '
  Note 'the right button held on the picture in Edge and moved to a fence' "a menu=$($m -ne [IntPtr]::Zero); in front: $(Front); log: $lines"
  Shot 'sd-edge-right'
  [G]::Press(0x1B); Start-Sleep -Milliseconds 500; CloseMenus
  Mods 'part G'
  Get-CimInstance Win32_Process -Filter "Name='msedge.exe'" | Where-Object { $_.CommandLine -match 'sd\\edge' } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
  if ($server) { Stop-Process -Id $server.Id -Force -ErrorAction SilentlyContinue }
}

if ($Part -match 'H') {
  Case 'H: a drag-and-drop handler of another program that crashes or hangs'
  ExtRegister; ExtFault ''
  $pid0 = (Get-Process pecofence | Select-Object -First 1).Id
  $n = ExtN
  $ok = SrcDrop 'a left-button drop with the test handler registered' 'folder' $Folder @('--name', 'sd h0') 'sd h0'
  Note 'the test handler at a left-button drop: asked in' (ExtCalls $n)
  $n = ExtN
  $ok = SrcDrop 'a right-button drop with the test handler registered' 'folder' $Folder @('--name', 'sd h1') 'sd h1' 20 -Right -Menu { $m = MenuWin 5; Note 'the menu of the right-button drop' "$(if ($m -ne [IntPtr]::Zero) { MenuTexts $m } else { 'none' })"; Start-Sleep -Milliseconds 400; if ($m -ne [IntPtr]::Zero) { $null = MenuPick '^Copy here' $m } }
  Note 'the test handler at a right-button drop: asked in' (ExtCalls $n)
  Check 'H the right-button drop with the handler copies' $ok ''
  # The handler crashes when the menu of the drop is built.
  ExtFault 'Initialize'; $n = ExtN
  $ok = SrcDrop 'a right-button drop, the handler crashes' 'folder' $Folder @('--name', 'sd h2') 'sd h2' 12 -Right -Menu { $m = MenuWin 4; Note 'the menu of the right-button drop when the handler crashes' "$(if ($m -ne [IntPtr]::Zero) { MenuTexts $m } else { 'none' })"; if ($m -ne [IntPtr]::Zero) { [G]::Press(0x1B) } }
  $now = Get-Process pecofence -ErrorAction SilentlyContinue | Select-Object -First 1
  Note 'a handler that crashes at a right-button drop' "PecoFence is the same process=$($now -and $now.Id -eq $pid0); calls: $(ExtCalls $n); in front: $(Front)"
  Shot 'sd-handler-crash'
  Check 'H PecoFence is the same process after the handler crashed' ($now -and $now.Id -eq $pid0) ''
  ExtFault ''
  if (-not (Running)) { PfStart; Start-Sleep -Seconds 4 }
  $ok = SrcDrop 'the next right-button drop, the fault gone' 'folder' $Folder @('--name', 'sd h3') 'sd h3' 20 -Right -Menu { $m = MenuWin 5; Start-Sleep -Milliseconds 400; if ($m -ne [IntPtr]::Zero) { $null = MenuPick '^Copy here' $m } }
  Check 'H the next right-button drop works' $ok ''
  # The handler never returns.
  $pid0 = (Get-Process pecofence | Select-Object -First 1).Id
  ExtFault 'Initialize hang'; $n = ExtN
  $sw = [Diagnostics.Stopwatch]::StartNew()
  $ok = SrcDrop 'a right-button drop, the handler never returns' 'folder' $Folder @('--name', 'sd h4') 'sd h4' 50 -Right -Menu { Start-Sleep -Seconds 3; $cli = (Measure-Command { Pf fence list | Out-Null }).TotalMilliseconds; $p = FencePt 'SD'; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 500; Note 'while the handler hangs' "the command line is answered in $([int]$cli) ms; in front after a click on another fence: $(Front); helpers: $((Helpers) -join ' | ')" }
  $now = Get-Process pecofence -ErrorAction SilentlyContinue | Select-Object -First 1
  Note 'a handler that never returns at a right-button drop' "over $($sw.ElapsedMilliseconds) ms after the drag began; PecoFence is the same process=$($now -and $now.Id -eq $pid0); calls: $(ExtCalls $n); helpers: $((Helpers) -join ' | ')"
  Shot 'sd-handler-hang'
  Check 'H PecoFence is the same process after the handler hung' ($now -and $now.Id -eq $pid0) ''
  ExtFault ''
  $ok = SrcDrop 'the next left-button drop after the hang' 'folder' $Folder @('--name', 'sd h5') 'sd h5'
  Check 'H the next drop works after the hang' $ok ''
  # The other two limits. 10 s without a window and without work, once a window was there: the handler's own entry
  # in the menu of the drop never returns, and the menu is gone by then.
  function Ended($why) { return @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'drop: the helper process is ended' -and $_ -match $why }).Count }
  function Notices() { return @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'one notice, the folders are read again' }).Count }
  $pid0 = (Get-Process pecofence | Select-Object -First 1).Id
  ExtFault 'InvokeCommand hang'; $n = ExtN; $notices = Notices
  $ok = SrcDrop 'a right-button drop, the entry of the handler never returns' 'folder' $Folder @('--name', 'sd h6') 'sd h6' 30 -Right -Menu { $m = MenuWin 5; Start-Sleep -Milliseconds 400; if ($m -ne [IntPtr]::Zero) { $null = MenuPick '^PF fault test' $m } }
  $now = Get-Process pecofence -ErrorAction SilentlyContinue | Select-Object -First 1
  $said = (@(SrcLines) -match 'drag ended' | Select-Object -Last 1) -join ' / '
  Note 'the entry of the handler never returns after the menu went' "ended for 10 s without a window and without work: $(Ended 'no answer for 10 s') time(s); the source: $said; notices: $((Notices) - $notices); calls: $(ExtCalls $n); helpers: $((Helpers) -join ' | ')"
  Check 'H the helper is ended after 10 s without a window and without work, with one notice, and PecoFence is the same process' ((Ended 'no answer for 10 s') -eq 1 -and ((Notices) - $notices) -eq 1 -and $said -match 'effect None' -and $now -and $now.Id -eq $pid0) "the source: $said"
  ExtFault ''
  # 5 s from the request: the helper stands still right after its start (every thread of it
  # held, as inside a module that hangs while a process starts), before the target has the data.
  $known = @(Get-Process pecofence-shell -ErrorAction SilentlyContinue | ForEach-Object { $_.Id })
  $notices = Notices; $ln = LogN
  SrcStart @('--name', 'sd h7')
  $p = FencePt 'folder'
  Drag 170 620 $p[0] $p[1]
  $sw = [Diagnostics.Stopwatch]::StartNew(); $held = 0; $at = -1
  while ($sw.ElapsedMilliseconds -lt 3000 -and -not $held) {
    foreach ($q in [Diagnostics.Process]::GetProcessesByName('pecofence-shell')) { if ($known -notcontains $q.Id -and [Sd]::Suspend($q.Id)) { $held = $q.Id; $at = $sw.ElapsedMilliseconds } }
  }
  for ($i = 0; $i -lt 450 -and -not (@(SrcLines) -match 'drag ended'); $i++) { Start-Sleep -Milliseconds 100 }
  $ended = $sw.ElapsedMilliseconds
  Start-Sleep -Seconds 2
  $said = (@(SrcLines) -match 'drag ended' | Select-Object -Last 1) -join ' / '
  $cli = (Measure-Command { Pf fence list | Out-Null }).TotalMilliseconds
  $now = Get-Process pecofence -ErrorAction SilentlyContinue | Select-Object -First 1
  $left = @(Get-Process pecofence-shell -ErrorAction SilentlyContinue | Where-Object { $_.Id -eq $held }).Count
  Note 'the helper held still right after its start' "held pid $held $at ms after the button went up; the source: $said, $ended ms after the button went up; notices: $((Notices) - $notices); that process still there: $left; the command line is answered in $([int]$cli) ms; log: $((OpLines $ln) -join ' || ')"
  Check 'H a helper that stands still is ended at a limit, with one notice; the source has its answer and PecoFence is the same process' ($held -and $left -eq 0 -and ((Notices) - $notices) -eq 1 -and $said -match 'effect None' -and $now -and $now.Id -eq $pid0) "held pid $held; still there: $left; the source: $said after $ended ms"
  Remove-Item -LiteralPath "$Folder\sd h7 0.bin" -Force -ErrorAction SilentlyContinue
  # The notice lies over the fence's corner for some seconds.
  Start-Sleep -Seconds 10
  $ok = SrcDrop 'the next left-button drop after the limits' 'folder' $Folder @('--name', 'sd h8') 'sd h8'
  Check 'H the next drop works after the limits' $ok ''
  SrcStop
  ExtUnregister
}

if ($Part -match 'Q') {
  ExtRegister
  $q = 0
  foreach ($how in "退出 in the tray menu", 'the end of the session') {
    Case "Q: $how while the drop's call into the helper is out"
    $q++
    if (-not (Running)) { PfStart; Start-Sleep -Seconds 4; $null = PfWaitLog 'shell menu prewarmed|shell menu prewarm failed|shell menu not prewarmed' 60; Start-Sleep -Seconds 2 }
    # A kept process: a folder deleted through the helper.
    ExtFault ''
    New-Item -ItemType Directory -Force "$PfDesk\sd qdel$q" | Out-Null
    Start-Sleep -Seconds 2
    Pf item move "$PfDesk\sd qdel$q" --to SD | Out-Null
    Start-Sleep -Milliseconds 1500
    $d = ItemPt 'SD' "sd qdel$q"
    [G]::Click($d[0], $d[1]); Start-Sleep -Milliseconds 500
    [G]::Press(0x2E)
    for ($i = 0; $i -lt 40 -and (Test-Path "$PfDesk\sd qdel$q"); $i++) { if (@([W]::Tops('#32770')).Count) { [G]::Press(0x0D) }; Start-Sleep -Milliseconds 250 }
    Start-Sleep -Seconds 2
    # The drop whose handler never returns: the call into the helper is out.
    ExtFault 'Initialize hang'
    $p = FencePt 'folder'; $ln = LogN
    if ((Get-Variable Toast -ErrorAction SilentlyContinue) -and $q -eq 1) {
      # A notification of Windows at the screen's bottom right, as one may come at any time.
      Add-Type -AssemblyName System.Windows.Forms, System.Drawing
      $script:ni = New-Object System.Windows.Forms.NotifyIcon; $script:ni.Icon = [System.Drawing.SystemIcons]::Information; $script:ni.Visible = $true
      $script:ni.ShowBalloonTip(8000, 'A notification', 'of Windows, at the bottom right of the screen', 'Info')
      Start-Sleep -Milliseconds 1500
      Shot 'sd-q-notification'
    }
    # The drop must be with the helper before PecoFence is told to quit: its process is looked
    # for, and a drop that did not land is made once more (the log says what was at the point).
    for ($try = 1; $try -le 2; $try++) {
      SrcStart @('--name', "sd q$q")
      Drag 170 620 $p[0] $p[1] -Right
      for ($i = 0; $i -lt 30 -and -not (@(Helpers) -match '--verb drop'); $i++) { Start-Sleep -Milliseconds 100 }
      if (@(Helpers) -match '--verb drop') { break }
      Log "Q: the drop at $($p -join ',') did not reach the folder's drop target (try $try); the window at that point: $([W]::RootClassAt($p[0], $p[1])); the source: $((@(SrcLines) -match 'drag ended' | Select-Object -Last 1) -join ' / ')"
      Shot "sd-q$q-no-drop-$try"
      Start-Sleep -Seconds 6
    }
    Start-Sleep -Seconds 3
    $cli = [int](Measure-Command { Pf fence list | Out-Null }).TotalMilliseconds
    $before = (Helpers) -join ' | '
    $sw = [Diagnostics.Stopwatch]::StartNew()
    if ($q -eq 1) {
      $picked = TrayPick '^(退出|Quit|Exit)'
      $sw.Restart()
    } else {
      # What Windows sends a program when the session ends (a sign-out): WM_QUERYENDSESSION,
      # then WM_ENDSESSION with the session ending and ENDSESSION_LOGOFF.
      $h = [G]::FindWindowW('PecoFence.Control', [NullString]::Value); $r = [IntPtr]::Zero
      [G]::SendMessageTimeoutW($h, 0x11, [IntPtr]0, [IntPtr]2147483648, 2, 5000, [ref]$r) | Out-Null
      [G]::SendMessageTimeoutW($h, 0x16, [IntPtr]1, [IntPtr]2147483648, 2, 5000, [ref]$r) | Out-Null
      $picked = 'sent'
    }
    while ($sw.ElapsedMilliseconds -lt 20000 -and (Running)) { Nap 100 }
    $ms = $sw.ElapsedMilliseconds; $gone = -not (Running)
    for ($i = 0; $i -lt 30 -and @(Helpers).Count; $i++) { Start-Sleep -Milliseconds 100 }
    $left = (Helpers) -join ' | '
    $since = @(PfLogAll | Where-Object { $_ -match 'UI thread not responding|UI thread took no message|UI thread responding again' })
    $said = (@(SrcLines) -match 'drag ended' | Select-Object -Last 1) -join ' / '
    Note "$how while the call into the helper is out" "the command line answered in $cli ms before it; helpers before: $before; PecoFence gone: $gone, $ms ms after it; helpers left: $left; stall lines in the log: $($since.Count); the source: $said; log: $((OpLines $ln) -join ' || ')"
    Check "Q $($how): PecoFence ends, every helper with it, and the end records no stall" ("$picked" -ne '' -and $before -match '--menu' -and $before -match '--verb drop' -and $before -match '--verb (files|dialog)|--kept' -and $gone -and $ms -lt 5000 -and -not $left -and $since.Count -eq 0) "helpers before: $before; PecoFence gone: $gone, $ms ms after it; helpers left: $left; stall lines: $($since.Count)"
    Get-Process pecofence, pecofence-watchdog, pecofence-shell -ErrorAction SilentlyContinue | Stop-Process -Force
    SrcStop
    Start-Sleep -Seconds 1
  }
  ExtFault ''
  ExtUnregister
}

# (Part Q alone ends with a PecoFence that played no drop.)
if ($Part -ne 'Q') {
  Case 'where the drops ran'
  $ran = @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'ran in helper what="?drop' })
  $here = @(PfLogAll | Where-Object { $_ -match 'done in pecofence\.exe' })
  Check 'every drop and paste through the shell ran in the helper (the log names its process), none in pecofence.exe' ($ran.Count -ge 1 -and $here.Count -eq 0) "ran in helper: $($ran.Count) lines in the last run of PecoFence; done in pecofence.exe: $($here.Count)"
}

Case 'end'
SrcStop
PfQuit
Get-ChildItem -LiteralPath $PfDesk -Force | Where-Object { $_.Name -like 'sd *' } | Remove-Item -Recurse -Force -ErrorAction SilentlyContinue
[Windows.Forms.Clipboard]::Clear()
