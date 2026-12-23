# Windows' file and folder dialogs are shown by a process of the shell helper (pecofence-shell.exe
# --verb dialog), not inside pecofence.exe: a dialog's folder view loads other programs' icon
# overlay handlers, and a right-click in it their menu extensions. No window of the helper is
# owned by a window of PecoFence, so PecoFence does by hand what Windows did for a dialog and
# its owner; these steps hold it to that, for each kind of window that asks:
#   F  a dialog for a fence: 选择脚本… of a script fence's menu
#   P  the folder picker at a point: 添加到桌面 > 在桌面显示文件夹 > 选择其他文件夹…
#   N  a dialog for no window: 添加到桌面 > 新建小工具 > 用自己的脚本… with Settings closed
#   S  a dialog for the Settings window: 小工具 > 用自己的脚本 > 选择脚本 (the page of a release
#      build is clicked by its labels, OCR)
# For each: where the dialog stands (its corner at the corner of the window that asked, or at
# the point), that it is in front, whether it has a taskbar button, how long the ask took, that
# the window that asked takes no click while the dialog stands and a click on it brings the
# dialog to the front, that a second ask opens no second dialog, who has the keyboard after
# Cancel, Esc and a choice, and that the choice arrives. The log must say for every dialog that
# it ran in the helper ("ran in helper what=dialog pid=N") and never that PecoFence showed it
# itself ("done in pecofence.exe").
# What is measured is written to shots\dialogs.tsv (what, value): two builds are compared by it.
#   J  对话框跳转 leaves the dialog alone: it is PecoFence's own, as it was inside PecoFence (with an
#      Explorer window gone to and come back from, the dialog keeps its folder)
#   K  the process of a dialog is kept for the next request, a dialog or an operation on a
#      folder: the second dialog comes from the process of the first (and as fast as a second
#      dialog came inside PecoFence), a folder's delete runs in it, and what it holds at rest
#   L  a helper process whose threads all stand still (held by the steps) shows no dialog: after
#      5 s the ask is given up as cancelled with one notice, Windows ends that process, the
#      fence takes clicks again and the next dialog opens from a new process
#   X  another program's menu extension faults inside the dialog (the kit's test extension, at a
#      right-click on a file there): one that never returns leaves the other fences answering,
#      and when the helper's process is ended the fence that asked takes clicks again; one that
#      crashes ends the dialog as cancelled, PecoFence is the same process and the fence takes
#      clicks again (needs --extra target/wintest-shellext)
#   Q  no process of the helper outlives PecoFence: with every thread of the helper's processes
#      held (none can end itself when its input closes) and PecoFence ended from outside, and
#      again with PecoFence crashing (the test script's crash line), no pecofence-shell.exe is
#      left (the job they are in; runs last: PecoFence is not running after it)
#   W  the start of the dialog's process is held, as a virus scanner holds the first run of a
#      new program file: held 7 s the dialog comes when the process is there, without a notice;
#      held 33 s the ask is given up at 30 s with one notice, and the process that comes after
#      it is ended without its request: no dialog comes with nobody waiting for it
#   run.sh [--var Part=FPNSJXLKWQ] [--var Old=1] [--extra target/wintest-shellext] tests/dialogs-helper.ps1
# Old=1: a build from before the helper showed the dialogs (0.5.6's candidate); the checks that
# are about the helper are left out, the notes are written.
trap { PfTrap $_; continue }
if (-not $Part) { $Part = 'FPNSJXLKWQ' }
# Part X crashes the test extension inside the helper on purpose, part Q PecoFence itself: the
# CRASH lines are wanted.
if ($Part -match 'X|Q') { $PfAllowLogErrors = $true }
$DgOld = [bool](Get-Variable Old -ErrorAction SilentlyContinue)
Add-Type @'
using System; using System.Text; using System.Runtime.InteropServices;
public static class Dw {
  [DllImport("user32.dll")] public static extern IntPtr GetWindow(IntPtr h, uint cmd);
  [DllImport("user32.dll")] public static extern bool IsWindowEnabled(IntPtr h);
  [DllImport("user32.dll")] public static extern void SwitchToThisWindow(IntPtr h, bool altTab);
  [DllImport("ntdll.dll")] static extern int NtSuspendProcess(IntPtr h);
  // Holds every thread of a process: it reads nothing and answers nothing, as with a module that hangs while it loads.
  public static bool Suspend(int pid) { try { using (var p = System.Diagnostics.Process.GetProcessById(pid)) { return NtSuspendProcess(p.Handle) == 0; } } catch { return false; } }
  [DllImport("user32.dll", EntryPoint="GetWindowLongPtrW")] public static extern IntPtr GetWindowLongPtr(IntPtr h, int i);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [StructLayout(LayoutKind.Sequential)] struct GTI { public int cb; public int flags; public IntPtr active, focus, capture, menuOwner, moveSize, caret; public int l, t, r, b; }
  [DllImport("user32.dll")] static extern bool GetGUIThreadInfo(uint tid, ref GTI g);
  [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
  public static int Pid(IntPtr h) { uint pid; GetWindowThreadProcessId(h, out pid); return (int)pid; }
  // The class of the window that has the keyboard in the thread of the window in front.
  public static string Focus() {
    IntPtr f = GetForegroundWindow(); uint pid; uint tid = GetWindowThreadProcessId(f, out pid);
    var g = new GTI(); g.cb = Marshal.SizeOf(typeof(GTI));
    if (!GetGUIThreadInfo(tid, ref g) || g.focus == IntPtr.Zero) return "none";
    var s = new StringBuilder(128); GetClassNameW(g.focus, s, 128); return s.ToString();
  }
  // Whether Windows gives the window a taskbar button: an app window, or not owned and no tool window.
  delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr p, EnumProc f, IntPtr l);
  // The first child window of that class (the file list of a dialog: SHELLDLL_DefView).
  public static IntPtr Child(IntPtr top, string cls) {
    IntPtr found = IntPtr.Zero;
    EnumChildWindows(top, (h, l) => { var s = new StringBuilder(128); GetClassNameW(h, s, 128); if (s.ToString() == cls) { found = h; return false; } return true; }, IntPtr.Zero);
    return found;
  }
  public static bool Button(IntPtr h) {
    long ex = (long)GetWindowLongPtr(h, -20);
    bool owned = GetWindow(h, 4) != IntPtr.Zero;
    return (ex & 0x40000) != 0 || (!owned && (ex & 0x80) == 0);
  }
}
'@
$script:DgTsv = "$PfShots\dialogs.tsv"
$script:DgT0 = [Diagnostics.Stopwatch]::StartNew()
$script:DgMs = -1
function Note($what, $value) { "$what`t$value" | Add-Content $script:DgTsv -Encoding UTF8; Log "NOTE $what = $value" }
# The dialogs on screen of PecoFence and of its helper.
function Dlgs() { return @(@([W]::Tops('#32770')) | Where-Object { @('pecofence', 'pecofence-shell') -contains [W]::ProcOf($_) -and [G]::IsWindowVisible($_) }) }
function Asked() { $script:DgT0 = [Diagnostics.Stopwatch]::StartNew() }
# Waits for a dialog; $script:DgMs: the milliseconds since Asked.
function WaitDlg($sec = 10) {
  while ($script:DgT0.ElapsedMilliseconds -lt $sec * 1000) {
    $d = @(Dlgs)
    if ($d.Count) { $script:DgMs = $script:DgT0.ElapsedMilliseconds; return $d[0] }
    [Threading.Thread]::Sleep(5)
  }
  $script:DgMs = -1
  return [IntPtr]::Zero
}
function WaitNoDlg($sec = 6) { for ($i = 0; $i -lt $sec * 10; $i++) { if (@(Dlgs).Count -eq 0) { return $true }; Start-Sleep -Milliseconds 100 }; return $false }
# The dialog $dlg asked for with its corner at ($cx, $cy): the notes and the checks every kind shares.
function DlgLook($tag, $dlg, $cx, $cy) {
  Start-Sleep -Milliseconds 700
  $r = Rect $dlg
  $proc = [W]::ProcOf($dlg)
  Note "$tag on screen after ms" $script:DgMs
  Note "$tag place" "corner $($r.L),$($r.T) size $($r.R - $r.L)x$($r.B - $r.T); from the asking corner $($r.L - $cx),$($r.T - $cy)"
  Note "$tag process" $proc
  Note "$tag taskbar button" ([Dw]::Button($dlg))
  Note "$tag in front" (Fg)
  Note "$tag folder at its open" "$([QS]::Address($dlg))"
  Check "$($tag): the dialog is on screen within 5 s and in front" ($dlg -ne [IntPtr]::Zero -and [L]::GetForegroundWindow() -eq $dlg) "after $($script:DgMs) ms; in front: $(Fg)"
  if (-not $DgOld) { Check "$($tag): the dialog is a window of the helper's process" ($proc -eq 'pecofence-shell') $proc }
}
function EndLook($tag, $owner) {
  $gone = WaitNoDlg
  Start-Sleep -Milliseconds 900
  Note "$tag then in front" (Fg)
  Note "$tag then keyboard" ([Dw]::Focus())
  if ($owner -and $owner -ne [IntPtr]::Zero) {
    Note "$tag then the asking window takes clicks" ([Dw]::IsWindowEnabled($owner))
    Check "$($tag): the dialog is gone and the window that asked takes clicks again" ($gone -and [Dw]::IsWindowEnabled($owner)) "gone=$gone"
  } else {
    Check "$($tag): the dialog is gone" $gone ''
  }
}
# The window of a fence, by its id or title: the one that stands where `fence get` says.
function FenceHwnd($fence) {
  $r = (FenceGet $fence).windowRect
  return (@([W]::Tops('PecoFence.Fence') | Where-Object { $q = Rect $_; $q.L -eq [int]$r.x -and $q.T -eq [int]$r.y }) | Select-Object -First 1)
}
function MenuLine($h) { return ((@(MenuRows $h) | ForEach-Object { if (-not $_.text) { '-' } else { $_.text } }) -join ' | ') }
function MenuWith($regex, $sec = 4) {
  for ($i = 0; $i -lt $sec * 10; $i++) {
    foreach ($m in @([W]::Tops('#32768'))) { if ((MenuLine $m) -match $regex) { return $m } }
    Start-Sleep -Milliseconds 100
  }
  return [IntPtr]::Zero
}
function HoverRow($h, $regex) {
  $p = MenuPoint $h $regex
  if (-not $p) { Log "HoverRow '$regex' not in: $(MenuLine $h)"; return $false }
  [G]::MoveTo($p[0] - 20, $p[1]); Start-Sleep -Milliseconds 150; [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 900
  return $true
}
function TitleMenu($title) { $r = (FenceGet $title).windowRect; [G]::RClick([int]($r.x + 50), [int]($r.y + 14)); return (MenuWin 6) }
# The same by the window: the command line gets no answer while a dialog stands.
function WinMenu($h) { $r = Rect $h; [G]::RClick($r.L + 50, $r.T + 14); return (MenuWin 6) }
function RanLines() { return @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'ran in helper what="dialog" pid=\d+' }).Count }

Case 'setup'
CloseWindows
Set-Culture en-US
New-Item -ItemType Directory -Force C:\pf\run\dg, C:\pf\run\dg\folder | Out-Null
Set-Content C:\pf\run\dg\one.ps1 -Value 'Write-Output "one"' -Encoding UTF8
foreach ($n in 'two', 'three', 'four') { Set-Content "C:\pf\run\dg\$n.ps1" -Value "Write-Output '$n'" -Encoding UTF8 }
foreach ($n in 'dg a.txt', 'dg b.txt') { DeskFile $n | Out-Null }
# The script fence is made 25 s after the start, when the first fences are cleared (a start that
# took 9 s had it made before ClearFences, which deleted it).
PfStart -Script @('sleep 25000', 'new-script 1100 140 C:\pf\run\dg\one.ps1', 'sleep 3600000') -Lang en
Pf settings set featureTips false | Out-Null
ClearFences | Out-Null
Pf fence create --title Plain --rect '120,120,320,240' | Out-Null
Pf item move "$PfDesk\dg a.txt" "$PfDesk\dg b.txt" --to Plain | Out-Null
$script:DgScript = $null
for ($i = 0; $i -lt 80 -and -not $script:DgScript; $i++) {
  Start-Sleep -Milliseconds 500
  $script:DgScript = @(@(PfJson fence list) | Where-Object { $_ -and $_.script -and "$($_.script.path)" -like '*one.ps1' }) | Select-Object -First 1
}
Start-Sleep -Seconds 2
Log "fences: $((@(PfJson fence list) | ForEach-Object { "$($_.title) [$($_.kind)]" }) -join '; ')"
Check 'a script fence and a plain fence are there' ($script:DgScript -and (FenceGet 'Plain')) "script fence: $($script:DgScript.title)"

function DgPartF {
trap { PfTrap $_; continue }
Case 'F a dialog for a fence'
$title = $script:DgScript.id
$fence = FenceHwnd $title
$fr = Rect $fence
$ran0 = RanLines
$m = TitleMenu $title
Log "the script fence's menu: $(MenuLine $m)"
Asked
$picked = MenuPick 'Choose script' $m
$dlg = WaitDlg
Shot 'f-dialog'
DlgLook 'F' $dlg $fr.L $fr.T
Note 'F the asking window takes clicks while the dialog stands' ([Dw]::IsWindowEnabled($fence))
Check 'F: the fence that asked takes no click while the dialog stands' (-not [Dw]::IsWindowEnabled($fence)) ''
# The desktop comes to the front, then a click on the fence: the dialog is in front again.
DeskClick | Out-Null; Start-Sleep -Milliseconds 500
$fgDesk = Fg
[G]::Click($fr.L + 60, $fr.T + 60); Start-Sleep -Milliseconds 700
Note 'F in front after a click on the desktop, then on the asking window' "$fgDesk -> $(Fg)"
Check 'F: a click on the fence behind the dialog brings the dialog to the front' ([L]::GetForegroundWindow() -eq $dlg) "after the desktop: $fgDesk; after the click: $(Fg)"
ClickButton $dlg '^Cancel$' | Out-Null
EndLook 'F Cancel' $fence
$m = TitleMenu $title; Asked; $picked = MenuPick 'Choose script' $m; $dlg = WaitDlg
Note 'F second open on screen after ms' $script:DgMs
Start-Sleep -Milliseconds 700
[G]::Press(0x1B)
EndLook 'F Esc' $fence
$m = TitleMenu $title; Asked; $picked = MenuPick 'Choose script' $m; $dlg = WaitDlg
Start-Sleep -Milliseconds 900
[QS]::ViaFileName($dlg, 'C:\pf\run\dg\two.ps1') | Out-Null
EndLook 'F choice' $fence
$path = "$((FenceGet $script:DgScript.id).script.path)"
Check 'F: the script chosen in the dialog is the fence''s script' ($path -like '*two.ps1') $path
if (-not $DgOld) { Check 'F: the log says for each of the three dialogs that it ran in the helper' ((RanLines) - $ran0 -eq 3) "lines: $((RanLines) - $ran0)" }
# The helper's steps before a dialog shows are in the line that says it is on screen (feedback #343: a dialog that
# never came left nothing to tell which step the helper did not get past).
if (-not $DgOld) {
  $on = @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'file dialog: on screen in the helper' }) | Select-Object -Last 1
  Check 'F: the line of a dialog on screen has when the helper had made it and when it called Show' ("$on" -match 'made_ms=Some\(\d+\) prepared_ms=Some\(\d+\)') ("$on" -replace '^\S+\s+\S+\s+\S+\s+', '')
}
}

function DgPartP {
trap { PfTrap $_; continue }
Case 'P the folder picker at a point'
$ran0 = RanLines
$c0 = @(PfJson fence list).Count
$m = TitleMenu 'Plain'
HoverRow $m 'Add to desktop' | Out-Null
$sub = MenuWith 'Show a folder on the desktop'
HoverRow $sub 'Show a folder on the desktop' | Out-Null
$folders = MenuWith 'Choose another folder'
$pt = MenuPoint $folders 'Choose another folder'
Asked
$picked = MenuPick 'Choose another folder' $folders
$dlg = WaitDlg
$asked = PfWaitLog 'folder picker opens' 5
$ax = 0; $ay = 0
if ("$asked" -match 'x=(-?\d+) y=(-?\d+)') { $ax = [int]$Matches[1]; $ay = [int]$Matches[2] }
Shot 'p-dialog'
DlgLook 'P' $dlg $ax $ay
# A second ask while the picker stands: no second picker, the one that stands is in front.
DeskClick | Out-Null; Start-Sleep -Milliseconds 400
$m = TitleMenu 'Plain'
HoverRow $m 'Add to desktop' | Out-Null
$sub = MenuWith 'Show a folder on the desktop'
HoverRow $sub 'Show a folder on the desktop' | Out-Null
$folders = MenuWith 'Choose another folder'
$picked = MenuPick 'Choose another folder' $folders
Start-Sleep -Milliseconds 1500
Note 'P dialogs after a second ask' "$(@(Dlgs).Count), in front: $(Fg)"
Check 'P: a second ask opens no second picker and brings the first to the front' (@(Dlgs).Count -eq 1 -and [L]::GetForegroundWindow() -eq $dlg) "dialogs=$(@(Dlgs).Count) in front: $(Fg)"
[G]::Press(0x1B)
EndLook 'P Esc' $null
# Again, and a folder is picked: typed into the Folder: box, then Select Folder.
$m = TitleMenu 'Plain'
HoverRow $m 'Add to desktop' | Out-Null
$sub = MenuWith 'Show a folder on the desktop'
HoverRow $sub 'Show a folder on the desktop' | Out-Null
$folders = MenuWith 'Choose another folder'
Asked
$picked = MenuPick 'Choose another folder' $folders
$dlg = WaitDlg
Start-Sleep -Milliseconds 1500
$fe = [QS]::FileNameEdit($dlg, $true)
$er = Rect $fe
[G]::Click([int](($er.L + $er.R) / 2), [int](($er.T + $er.B) / 2)); Start-Sleep -Milliseconds 300
Chord 0x11 0x41; Start-Sleep -Milliseconds 200
[G]::Type('C:\pf\run\dg\folder'); Start-Sleep -Milliseconds 300
[G]::Press(0x0D); Start-Sleep -Milliseconds 1500
if ([G]::IsWindowVisible($dlg)) { ClickButton $dlg 'Select Folder' | Out-Null }
EndLook 'P choice' $null
Start-Sleep -Seconds 2
$nf = @(@(PfJson fence list) | Where-Object { $_ -and $_.title -eq 'folder' }) | Select-Object -First 1
Check 'P: a folder fence shows the picked folder' ([bool]$nf -and @(PfJson fence list).Count -eq $c0 + 1) "fences $c0 -> $(@(PfJson fence list).Count)"
if ($nf) { Pf fence delete $nf.id | Out-Null }
if (-not $DgOld) { Check 'P: the log says for both pickers that they ran in the helper' ((RanLines) - $ran0 -eq 2) "lines: $((RanLines) - $ran0)" }
}

function DgPartN {
trap { PfTrap $_; continue }
Case 'N a dialog for no window'
$ran0 = RanLines
$tools0 = @(@(PfJson fence list) | Where-Object { $_ -and $_.script }).Count
$m = TitleMenu 'Plain'
HoverRow $m 'Add to desktop' | Out-Null
$sub = MenuWith 'New tool'
HoverRow $sub 'New tool' | Out-Null
$tools = MenuWith 'Your own script'
Asked
$picked = MenuPick 'Your own script' $tools
$dlg = WaitDlg
Shot 'n-dialog'
DlgLook 'N' $dlg 0 0
[G]::Press(0x1B)
EndLook 'N Esc' $null
$m = TitleMenu 'Plain'
HoverRow $m 'Add to desktop' | Out-Null
$sub = MenuWith 'New tool'
HoverRow $sub 'New tool' | Out-Null
$tools = MenuWith 'Your own script'
Asked
$picked = MenuPick 'Your own script' $tools
$dlg = WaitDlg
Start-Sleep -Milliseconds 900
[QS]::ViaFileName($dlg, 'C:\pf\run\dg\three.ps1') | Out-Null
EndLook 'N choice' $null
Start-Sleep -Seconds 2
$tools1 = @(@(PfJson fence list) | Where-Object { $_ -and $_.script }).Count
Check 'N: the script chosen in the dialog has its fence' ($tools1 -eq $tools0 + 1) "script fences $tools0 -> $tools1"
if (-not $DgOld) { Check 'N: the log says for both dialogs that they ran in the helper' ((RanLines) - $ran0 -eq 2) "lines: $((RanLines) - $ran0)" }
}

function DgPartS {
trap { PfTrap $_; continue }
Case 'S a dialog for the Settings window'
$ran0 = RanLines
$tools0 = @(@(PfJson fence list) | Where-Object { $_ -and $_.script }).Count
Pf settings open-ui | Out-Null
$s = WaitWin 'PecoFence.Settings' 30
Start-Sleep -Seconds 6
$sr = Rect $s
$nav = OcrFind '^Tools$' $sr.L $sr.T 260 ($sr.B - $sr.T)
[G]::Click($nav[0], $nav[1]); Start-Sleep -Seconds 3
Wheel ($sr.L + 600) ($sr.T + 400) 10; Start-Sleep -Milliseconds 600
$b = $null
for ($k = 0; $k -lt 26 -and -not $b; $k++) {
  $t = OcrFind '^Your own script' ($sr.L + 260) $sr.T 520 ($sr.B - $sr.T)
  if ($t) { $b = OcrFind 'Choose script' ($sr.R - 280) ($t[1] - 24) 280 90 }
  if (-not $b) { Wheel ($sr.L + 600) ($sr.T + 400) -2; Start-Sleep -Milliseconds 700 }
}
Check 'S: the page has the button Choose script' ([bool]$b) ''
# Two clicks at once, as a double-click: one dialog.
Asked
[G]::Click($b[0], $b[1]); [Threading.Thread]::Sleep(120); [G]::Click($b[0], $b[1])
$dlg = WaitDlg
Shot 's-dialog'
DlgLook 'S' $dlg $sr.L $sr.T
Start-Sleep -Milliseconds 1500
Note 'S dialogs after a double-click on the button' @(Dlgs).Count
Check 'S: a double-click on the button opens one dialog' (@(Dlgs).Count -eq 1) "dialogs=$(@(Dlgs).Count)"
Check 'S: the Settings window takes no click while the dialog stands' (-not [Dw]::IsWindowEnabled($s)) ''
# Another window comes to the front, then a click on the Settings window: the dialog is in front.
DeskClick | Out-Null; Start-Sleep -Milliseconds 500
$fgDesk = Fg
[G]::Click($sr.L + 300, $sr.T + 14); Start-Sleep -Milliseconds 700
Note 'S in front after a click on the desktop, then on the asking window' "$fgDesk -> $(Fg)"
Check 'S: a click on the Settings window behind the dialog brings the dialog to the front' ([L]::GetForegroundWindow() -eq $dlg) "after the desktop: $fgDesk; after the click: $(Fg)"
Shot 's-dialog-after-click'
# The same when the Settings window is chosen as Alt+Tab or its taskbar button chooses it.
DeskClick | Out-Null; Start-Sleep -Milliseconds 500
[Dw]::SwitchToThisWindow($s, $true); Start-Sleep -Milliseconds 900
Note 'S in front after the desktop, then the asking window chosen as by Alt+Tab' (Fg)
Check 'S: the Settings window chosen as by Alt+Tab brings the dialog to the front' ([L]::GetForegroundWindow() -eq $dlg) (Fg)
ClickButton $dlg '^Cancel$' | Out-Null
EndLook 'S Cancel' $s
Check 'S: after Cancel the Settings window is in front' ([L]::GetForegroundWindow() -eq $s) (Fg)
Asked; [G]::Click($b[0], $b[1]); $dlg = WaitDlg
Start-Sleep -Milliseconds 700
[G]::Press(0x1B)
EndLook 'S Esc' $s
Check 'S: after Esc the Settings window is in front' ([L]::GetForegroundWindow() -eq $s) (Fg)
Asked; [G]::Click($b[0], $b[1]); $dlg = WaitDlg
Start-Sleep -Milliseconds 900
[QS]::ViaFileName($dlg, 'C:\pf\run\dg\four.ps1') | Out-Null
EndLook 'S choice' $s
Start-Sleep -Seconds 2
$tools1 = @(@(PfJson fence list) | Where-Object { $_ -and $_.script }).Count
Check 'S: the script chosen in the dialog has its fence' ($tools1 -eq $tools0 + 1) "script fences $tools0 -> $tools1"
if (-not $DgOld) { Check 'S: the log says for each of the three dialogs that it ran in the helper' ((RanLines) - $ran0 -eq 3) "lines: $((RanLines) - $ran0)" }
[L]::PostMessageW($s, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
Start-Sleep -Seconds 1
}

function DgPartJ {
trap { PfTrap $_; continue }
Case 'J dialog jump leaves the dialog alone'
Pf settings set tools.dialogJump true | Out-Null
Start-Sleep -Milliseconds 800
Start-Process explorer.exe 'C:\Windows\Web'; Start-Sleep -Seconds 4
$ex = [G]::FindWindowW('CabinetWClass', [NullString]::Value)
[L]::MoveWindow($ex, 820, 420, 760, 420, $true) | Out-Null; Start-Sleep -Milliseconds 500
$seen0 = LogCount 'dialog jump: a dialog opened'
$jumps0 = LogCount 'dialog jump: jump'
$m = TitleMenu $script:DgScript.id; Asked; $null = MenuPick 'Choose script' $m; $dlg = WaitDlg
Start-Sleep -Milliseconds 1200
$addr0 = "$([QS]::Address($dlg))"
# To Explorer and back to the dialog: another program's dialog would go to Explorer's folder now.
TitleClick $ex
$dr = Rect $dlg; [G]::Click($dr.L + 300, $dr.T + 14); Start-Sleep -Milliseconds 2500
$addr1 = "$([QS]::Address($dlg))"
Shot 'j-dialog'
Note 'J the dialog''s folder before and after Explorer was in front' "$addr0 -> $addr1"
Check 'J: the dialog keeps its folder and dialog jump takes no notice of it' ($dlg -ne [IntPtr]::Zero -and $addr0 -and $addr1 -eq $addr0 -and (LogCount 'dialog jump: a dialog opened') -eq $seen0 -and (LogCount 'dialog jump: jump') -eq $jumps0) "$addr0 -> $addr1; dialogs seen by dialog jump $seen0 -> $(LogCount 'dialog jump: a dialog opened'); jumps $jumps0 -> $(LogCount 'dialog jump: jump')"
[G]::Press(0x1B)
EndLook 'J Esc' (FenceHwnd $script:DgScript.id)
[L]::PostMessageW($ex, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
Pf settings set tools.dialogJump false | Out-Null
}

function DgPartK {
trap { PfTrap $_; continue }
Case 'K the process of a dialog is kept for the next request'
# A dialog, Esc, a dialog again: the second is shown by the process of the first, which has
# Windows' dialog code loaded. Then a folder goes to the Recycle Bin: the same process does it.
$m = TitleMenu $script:DgScript.id; Asked; $null = MenuPick 'Choose script' $m; $d1 = WaitDlg; $ms1 = $script:DgMs
$pid1 = [Dw]::Pid($d1)
Start-Sleep -Milliseconds 900; [G]::Press(0x1B); $null = WaitNoDlg; Start-Sleep -Milliseconds 1500
$m = TitleMenu $script:DgScript.id; Asked; $null = MenuPick 'Choose script' $m; $d2 = WaitDlg; $ms2 = $script:DgMs
$pid2 = [Dw]::Pid($d2)
Start-Sleep -Milliseconds 900; [G]::Press(0x1B); $null = WaitNoDlg; Start-Sleep -Milliseconds 1500
$m = TitleMenu $script:DgScript.id; Asked; $null = MenuPick 'Choose script' $m; $d3 = WaitDlg; $ms3 = $script:DgMs
$pid3 = [Dw]::Pid($d3)
Start-Sleep -Milliseconds 900; [G]::Press(0x1B); $null = WaitNoDlg
Note 'K click to dialog, three in a row, ms' "$ms1, $ms2, $ms3 (processes $pid1, $pid2, $pid3)"
Check 'K: the second and third dialog are shown by the process of the first' ($pid1 -and $pid2 -eq $pid1 -and $pid3 -eq $pid1) "processes $pid1, $pid2, $pid3"
Start-Sleep -Seconds 3
$kept = Get-Process -Id $pid1 -ErrorAction SilentlyContinue
Note 'K the kept process at rest' "working set $([math]::Round($kept.WorkingSet64 / 1MB, 1)) MB, private $([math]::Round($kept.PrivateMemorySize64 / 1MB, 1)) MB"
Check 'K: the process is still there after its dialog, idle' ([bool]$kept) ''
# A folder of the plain fence is deleted: Windows' operation on a folder runs in the helper too.
New-Item -ItemType Directory -Force (Join-Path $PfDesk 'dg dir') | Out-Null
Set-Content (Join-Path $PfDesk 'dg dir\inside.txt') 'x'
Start-Sleep -Seconds 2
Pf item move (Join-Path $PfDesk 'dg dir') --to Plain | Out-Null
Start-Sleep -Seconds 2
$p = ItemPt 'Plain' 'dg dir'
[G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 400; [G]::Press(0x2E); Start-Sleep -Seconds 3
$files = @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'ran in helper what="files" pid=(\d+)' } | ForEach-Object { if ($_ -match 'pid=(\d+)') { [int]$Matches[1] } }) | Select-Object -Last 1
Note 'K the folder''s delete ran in process' "$files (the dialogs: $pid1)"
Check 'K: the folder is gone and its delete ran in the process the dialogs left' (-not (Test-Path (Join-Path $PfDesk 'dg dir')) -and $files -eq $pid1) "folder there: $(Test-Path (Join-Path $PfDesk 'dg dir')); process $files, the dialogs' $pid1"
# Three starts of PecoFence: what the kept process holds at rest after one dialog.
$rest = @()
for ($i = 0; $i -lt 3; $i++) {
  PfQuit; PfStart -Lang en; Start-Sleep -Seconds 4
  $m = TitleMenu 'Plain'
  HoverRow $m 'Add to desktop' | Out-Null
  $sub = MenuWith 'Show a folder on the desktop'
  HoverRow $sub 'Show a folder on the desktop' | Out-Null
  $folders = MenuWith 'Choose another folder'
  Asked; $null = MenuPick 'Choose another folder' $folders; $d = WaitDlg
  $hp = [Dw]::Pid($d)
  Start-Sleep -Milliseconds 900; [G]::Press(0x1B); $null = WaitNoDlg; Start-Sleep -Seconds 5
  $k = Get-Process -Id $hp -ErrorAction SilentlyContinue
  if ($k) { $rest += "working set $([math]::Round($k.WorkingSet64 / 1MB, 1)) MB, private $([math]::Round($k.PrivateMemorySize64 / 1MB, 1)) MB" } else { $rest += 'gone' }
}
Note 'K the kept process at rest after one dialog, three starts' ($rest -join '; ')
Check 'K: after each of three starts the dialog''s process is kept' (@($rest | Where-Object { $_ -ne 'gone' }).Count -eq 3) ($rest -join '; ')
# At rest the helper's processes hand their working set back to Windows, 30 s after their last
# request, as pecofence.exe does: Task Manager's figure for them went on counting what the last
# menu and dialog had touched (working sets of 37 and 50 MB on a test box before this).
ParkMouse
Start-Sleep -Seconds 36
$sets = @(Get-Process pecofence-shell -ErrorAction SilentlyContinue | ForEach-Object { $_.Refresh(); [math]::Round($_.WorkingSet64 / 1MB, 1) })
$handed = LogCount 'working set handed back what="?(menus|dialogs and files)'
# With less than 2,048 MB of physical memory available the working set is kept (78eaff3c: handed back
# then, its pages would not stay in memory, and the next touch would wait for the page file). The log
# says so with the available memory, and the check follows the rule: kept for short memory is right
# (a guest with 764 MB available, 2026-12-09); else the hand-back is expected as before.
$keptMb = @(PfLogAll | Where-Object { $_ -match 'working set kept: memory is short' -and $_ -match 'what="?(menus|dialogs and files)' } | ForEach-Object { if ($_ -match 'available_mb=(\d+)') { [int]$Matches[1] } else { -1 } })
Note 'K the helper''s processes 40 s after the last dialog: working set MB' ($sets -join ', ')
if ($keptMb.Count -and $handed -lt 2) {
  Check 'K: 40 s after the last dialog the helper''s processes have handed their working set back' ($sets.Count -ge 2 -and ($keptMb.Count + $handed) -ge 2 -and @($keptMb | Where-Object { $_ -lt 0 -or $_ -ge 2048 }).Count -eq 0) "kept, as the rule is with memory short: available $($keptMb -join ', ') MB where 2048 are needed; working sets: $($sets -join ', ') MB; lines 'working set kept' of the helper: $($keptMb.Count), 'handed back': $handed"
} else {
  Check 'K: 40 s after the last dialog the helper''s processes have handed their working set back' ($sets.Count -ge 2 -and @($sets | Where-Object { $_ -gt 10 }).Count -eq 0 -and $handed -ge 2) "working sets: $($sets -join ', ') MB; lines 'working set handed back' of the helper: $handed"
}
}

# The test extension (tools/shellext-fault): a menu handler for every file, for pf only.
$ExtDir = "$PfRun\ext"
$ExtClsid = '{7C0F1E5A-51B6-4E0C-9C55-70F5C0F3A167}'
# An elevated process does not read the user's COM classes: in an elevated job (run-hyperv.sh --elevated)
# the class is registered for the machine, or the elevated helper never loads the extension.
$ExtCls = if (([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { 'HKLM' } else { 'HKCU' }
$ExtKey = 'HKCU\Software\Classes\*\shellex\ContextMenuHandlers\PfFaultTest'
function ExtRegister() {
  New-Item -ItemType Directory -Force $ExtDir | Out-Null
  Copy-Item "$PfExtra\pf_shellext_fault.dll" $ExtDir -Force
  & reg.exe add "$ExtCls\Software\Classes\CLSID\$ExtClsid" /ve /d 'PecoFence fault test' /f | Out-Null
  & reg.exe add "$ExtCls\Software\Classes\CLSID\$ExtClsid\InprocServer32" /ve /d "$ExtDir\pf_shellext_fault.dll" /f | Out-Null
  & reg.exe add "$ExtCls\Software\Classes\CLSID\$ExtClsid\InprocServer32" /v ThreadingModel /d Apartment /f | Out-Null
  & reg.exe add $ExtKey /ve /d $ExtClsid /f | Out-Null
}
function ExtUnregister() {
  & reg.exe delete $ExtKey /f 2>$null | Out-Null
  & reg.exe delete "$ExtCls\Software\Classes\CLSID\$ExtClsid" /f 2>$null | Out-Null
}
# The script fence's dialog, gone into C:\pf\run\dg, and a right-click on its first file.
function FaultDialog($arm) {
  $m = TitleMenu $script:DgScript.id; Asked; $null = MenuPick 'Choose script' $m; $dlg = WaitDlg
  Start-Sleep -Milliseconds 1200
  [QS]::ViaFileName($dlg, 'C:\pf\run\dg') | Out-Null
  Start-Sleep -Milliseconds 2000
  $view = [Dw]::Child($dlg, 'SHELLDLL_DefView')
  $vr = Rect $view
  Set-Content "$ExtDir\fault.txt" $arm -Encoding ASCII
  Log "dialog $dlg in $([QS]::Address($dlg)); file list $($vr.L),$($vr.T),$($vr.R),$($vr.B); the extension is set to: $arm"
  # The rows of the list start under its column heads; the folder comes first, then the files.
  [G]::RClick($vr.L + 60, $vr.T + 62)
  return $dlg
}
function DgPartL {
trap { PfTrap $_; continue }
Case 'L a helper that stands still shows no dialog: the ask is given up after 5 s'
$fence = FenceHwnd $script:DgScript.id
# A dialog first: its process is the one kept. Then every thread of that process is held.
$m = TitleMenu $script:DgScript.id; Asked; $null = MenuPick 'Choose script' $m; $d = WaitDlg
$hp = [Dw]::Pid($d)
Start-Sleep -Milliseconds 900; [G]::Press(0x1B); $null = WaitNoDlg; Start-Sleep -Milliseconds 1500
$held = [Dw]::Suspend($hp)
$m = TitleMenu $script:DgScript.id; $null = MenuPick 'Choose script' $m
$sw = [Diagnostics.Stopwatch]::StartNew()
Start-Sleep -Milliseconds 600
$offMeanwhile = -not [Dw]::IsWindowEnabled($fence)
while ($sw.ElapsedMilliseconds -lt 12000 -and -not [Dw]::IsWindowEnabled($fence)) { Start-Sleep -Milliseconds 100 }
$ms = $sw.ElapsedMilliseconds
Start-Sleep -Milliseconds 500
$gone = -not (Get-Process -Id $hp -ErrorAction SilentlyContinue)
$line = @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match "single-shot process is ended .*pid=$hp .*ended=true" }).Count
Note 'L held process: the fence takes clicks again after ms' "$ms (held=$held, process $hp gone=$gone, dialogs on screen $(@(Dlgs).Count))"
Check 'L: the ask of a held process is given up after its 5 s and the fence takes clicks again' ($held -and $offMeanwhile -and $ms -ge 3500 -and $ms -le 7500 -and [Dw]::IsWindowEnabled($fence) -and @(Dlgs).Count -eq 0) "after $ms ms; switched off meanwhile=$offMeanwhile"
Check 'L: Windows ended the held process, and the log says so' ($gone -and $line -ge 1) "gone=$gone lines=$line"
if (-not $DgOld) {
  $far = @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'file dialog: none on screen within the limit' }) | Select-Object -Last 1
  Check 'L: the log says how far the held helper came: no dialog made' ("$far" -match 'process_started=true made_ms=None prepared_ms=None') ("$far" -replace '^\S+\s+\S+\s+\S+\s+', '')
}
LostNotice 'limit'
$m = TitleMenu $script:DgScript.id; Asked; $null = MenuPick 'Choose script' $m; $d2 = WaitDlg
Check 'L: the next dialog opens, from a new process' ($d2 -ne [IntPtr]::Zero -and [Dw]::Pid($d2) -ne $hp) "after $($script:DgMs) ms; process $([Dw]::Pid($d2)), the held one was $hp"
Start-Sleep -Milliseconds 900; [G]::Press(0x1B)
EndLook 'L Esc' $fence
}

# Windows' banner with PecoFence's notice, read: the dialog's process ended before the person answered.
function LostNotice($tag) {
  $text = (ToastOcr 'file dialog' 8) -replace '\s+', ' '
  Note "X $tag notice" $text
  Check "X $($tag): one notice says that the file dialog closed" ($text -match 'file dialog closed') $text
  ClearPfNotices
  Start-Sleep -Milliseconds 600
}
function DgPartX {
trap { PfTrap $_; continue }
Case 'X an extension that never returns inside the dialog'
if (-not (Test-Path "$PfExtra\pf_shellext_fault.dll")) { Check 'X: the test extension is there (--extra target/wintest-shellext)' $false $PfExtra; return }
$fence = FenceHwnd $script:DgScript.id
$plainItem = ItemPt 'Plain' 'dg a'
$pf = (Get-Process pecofence | Select-Object -First 1).Id
ExtRegister
$dlg = FaultDialog 'QueryContextMenu hang'
Start-Sleep -Seconds 3
$hung = @(Get-Content "$ExtDir\calls.log" -ErrorAction SilentlyContinue | Where-Object { $_ -match 'host=pecofence-shell\.exe.*(QueryContextMenu|hanging now)' }).Count
$shows = [G]::IsWindowVisible($dlg)
# Another fence answers a click: it takes the front from the hung dialog. (Its menus and what else goes through PecoFence's commands wait while
# any dialog stands, as they did inside Windows' own loop. And no check is made while the hung
# window is there: what a failed check writes down asks every window for its title, and a window
# that does not answer keeps the steps waiting.)
$frontBefore = Fg
[G]::Click($plainItem[0], $plainItem[1]); Start-Sleep -Milliseconds 1200
$frontMeanwhile = Fg
$enabledMeanwhile = [Dw]::IsWindowEnabled($fence)
# The person ends the hung dialog (Windows offers that for a window that does not answer): here its process is ended.
$hp = [Dw]::Pid($dlg)
Remove-Item "$ExtDir\fault.txt" -ErrorAction SilentlyContinue
if ($hp) { Stop-Process -Id $hp -Force }
EndLook 'X hang ended' $fence
LostNotice 'hang ended'
Note 'X hang: in front before and after a click on another fence' "$frontBefore -> $frontMeanwhile"
Check 'X: the extension hung the dialog in the helper''s process' ($shows -and -not $enabledMeanwhile) "dialog on screen=$shows; the fence that asked took clicks=$enabledMeanwhile; the extension's calls in the helper: $hung"
Check 'X: with the dialog hung, a click on another fence is answered: that fence comes to the front' ($frontBefore -match '^#32770' -and $frontMeanwhile -match "^PecoFence\.Fence 'Plain'") "$frontBefore -> $frontMeanwhile"
$same = [bool](Get-Process pecofence | Where-Object { $_.Id -eq $pf })
Check 'X: PecoFence is the same process and wrote that the dialog''s process ended' ($same -and (LogCount 'the helper''s process ended before its answer') -ge 1) "same=$same helper pid $hp"

Case 'X an extension that crashes inside the dialog'
$n0 = LogCount 'the helper''s process ended before its answer'
$dlg = FaultDialog 'QueryContextMenu'
EndLook 'X crash' $fence
LostNotice 'crash'
Remove-Item "$ExtDir\fault.txt" -ErrorAction SilentlyContinue
$same = [bool](Get-Process pecofence | Where-Object { $_.Id -eq $pf })
$crash = @(PfLogAll | Where-Object { $_ -cmatch 'CRASH \(' -and $_ -match 'pf_shellext_fault' }).Count
Check 'X: PecoFence is the same process, the dialog counts as cancelled and the log names the module' ($same -and (LogCount 'the helper''s process ended before its answer') -gt $n0 -and $crash -ge 1) "same=$same crash lines that name the extension: $crash"
# The fence that asked works: its menu opens, and the next dialog too.
Start-Sleep -Seconds 1
$m = TitleMenu $script:DgScript.id; Asked; $null = MenuPick 'Choose script' $m; $dlg = WaitDlg
Check 'X: the next dialog opens' ($dlg -ne [IntPtr]::Zero) "after $($script:DgMs) ms"
[G]::Press(0x1B)
EndLook 'X after the crash, Esc' $fence
ExtUnregister
}

# The helper's program file is new after every update, and a virus scanner checks a new program
# file at its first run: Windows makes the process only when the check is over (Microsoft
# Defender's cloud check: up to 10 s). The steps keep the open of pecofence-shell.exe waiting
# (assets\hold-open.ps1) while a dialog is asked for.
function DgHeldAsk($holdMs) {
  # No process is kept: the ask has to start one.
  Get-CimInstance Win32_Process -Filter "Name='pecofence-shell.exe'" | Where-Object { $_.CommandLine -match '--verb' } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
  Start-Sleep -Milliseconds 800
  $out = "$PfRun\dg-hold-$holdMs.txt"; Remove-Item $out -ErrorAction SilentlyContinue
  Start-Process powershell -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', 'C:\pf\kit\assets\hold-open.ps1', '-Path', "$PfApp\pecofence-shell.exe", '-HoldMs', "$holdMs", '-WaitSec', '60', '-Out', $out, '-Probe' -WindowStyle Hidden
  for ($i = 0; $i -lt 150 -and -not (Test-Path $out); $i++) { Start-Sleep -Milliseconds 100 }
  $m = TitleMenu $script:DgScript.id; Asked; $null = MenuPick 'Choose script' $m
  return $out
}
function DgPartW {
trap { PfTrap $_; continue }
Case 'W the dialog''s process starts 7 s late: the dialog comes then, without a notice'
$fence = FenceHwnd $script:DgScript.id
$n0 = @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'what="notice"' }).Count
$out = DgHeldAsk 7000
$d = WaitDlg 20
$ms = $script:DgMs
Start-Sleep -Milliseconds 800
$line = "$(@(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'file dialog: its process is there' }) | Select-Object -Last 1)"
$startMs = if ($line -match 'start_ms=([\d.]+)') { [double]$Matches[1] } else { -1 }
$early = @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'single-shot process is ended before it started|came after its ask was given up' }).Count
$n1 = @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'what="notice"' }).Count
Note 'W start held 7 s: the dialog after ms' "$ms (its process there after $startMs ms; hold: $((Get-Content $out -ErrorAction SilentlyContinue) -join ' / '))"
Check 'W: with its process''s start held 7 s the dialog comes when the process is there' ($d -ne [IntPtr]::Zero -and $ms -ge 6500 -and $ms -le 9500 -and $startMs -ge 6500) "dialog after $ms ms, process after $startMs ms"
Check 'W: no notice and no process ended on the way' ($n1 -eq $n0 -and $early -eq 0) "notices $n0 -> $n1; lines of an end before the start: $early"
[G]::Press(0x1B); $null = WaitNoDlg; Start-Sleep -Milliseconds 1500

Case 'W the dialog''s process starts 33 s late: the ask is given up at 30 s and nothing comes after'
# The hold has to last: once in four elevated runs in the Windows 11 guest (2026-12-08) the dialog's process was
# there 21.8 s into the 33 s, the rig still holding (cause not found; the rig writes down since how the oplock
# broke and when a second open of the file came through). A hold that did not last is said and done once more.
$lasted = $false; $ms = 0; $offMeanwhile = $false
foreach ($try in 1, 2) {
  $n0 = @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'file dialog: its process is there' }).Count
  $out = DgHeldAsk 33000
  $sw = [Diagnostics.Stopwatch]::StartNew()
  Start-Sleep -Milliseconds 800
  $offMeanwhile = -not [Dw]::IsWindowEnabled($fence)
  while ($sw.ElapsedMilliseconds -lt 40000 -and -not [Dw]::IsWindowEnabled($fence)) { Start-Sleep -Milliseconds 100 }
  $ms = $sw.ElapsedMilliseconds
  $there = @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'file dialog: its process is there' })
  $early = if ($there.Count -gt $n0 -and "$($there[-1])" -match 'start_ms=([\d.]+)' -and [double]$Matches[1] -lt 29000) { [int][double]$Matches[1] } else { -1 }
  if ($early -lt 0) { $lasted = $true; break }
  for ($i = 0; $i -lt 400 -and "$(Get-Content $out -ErrorAction SilentlyContinue)" -notmatch 'released'; $i++) { Start-Sleep -Milliseconds 100 }
  Note "W start held 33 s, try $($try): the hold did not last" "the dialog's process was there after $early ms; the rig: $((Get-Content $out -ErrorAction SilentlyContinue) -join ' / ')"
  if (@(Dlgs).Count) { [G]::Press(0x1B); $null = WaitNoDlg }
  Start-Sleep -Milliseconds 1500
}
Check 'W: the rig kept the start of the dialog''s process waiting for the 33 s (in one of two tries)' $lasted "the rig: $((Get-Content $out -ErrorAction SilentlyContinue) -join ' / ')"
Check 'W: the ask is given up 30 s after it and the fence takes clicks again' ($offMeanwhile -and $ms -ge 28000 -and $ms -le 33000 -and @(Dlgs).Count -eq 0) "after $ms ms; the fence was off meanwhile: $offMeanwhile; dialogs $(@(Dlgs).Count)"
LostNotice 'start'
while ($sw.ElapsedMilliseconds -lt 39000) { Start-Sleep -Milliseconds 200 }
$late = @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'came after its ask was given up: ended, nothing was sent' }).Count
$left = @(Get-CimInstance Win32_Process -Filter "Name='pecofence-shell.exe'" | Where-Object { $_.CommandLine -match '--verb' }).Count
Note 'W start held 33 s' "given up after $ms ms; 6 s after the hold: dialogs $(@(Dlgs).Count), single-shot processes $left, lines of the late process's end $late; hold: $((Get-Content $out -ErrorAction SilentlyContinue) -join ' / ')"
Check 'W: the process that came after the notice was ended without its request: no dialog comes' (@(Dlgs).Count -eq 0 -and $late -eq 1 -and $left -eq 0) "dialogs $(@(Dlgs).Count), lines $late, processes $left"
$m = TitleMenu $script:DgScript.id; Asked; $null = MenuPick 'Choose script' $m; $d2 = WaitDlg
Check 'W: the next dialog opens' ($d2 -ne [IntPtr]::Zero) "after $($script:DgMs) ms"
Start-Sleep -Milliseconds 900; [G]::Press(0x1B)
EndLook 'W Esc' $fence
}

function DgPartQ {
trap { PfTrap $_; continue }
Case 'Q no process of the helper outlives PecoFence, whatever its threads do'
# A dialog stands. Every thread of the helper's processes (the menus' and the dialog's) is held,
# so neither can end itself when its input closes; then PecoFence is ended from outside, as a
# crash or Task Manager ends it. The job the helpers are in ends them: before it they stayed.
# A program started before that by a command of Windows' part of an icon's menu (a file kind of
# the steps with the command 'PF stay': the helper runs such commands; the program has no window)
# is not in the job: it runs on.
& reg.exe add 'HKCU\Software\Classes\.pfstay\shell\pfstay' /ve /d 'PF stay' /f | Out-Null
& reg.exe add 'HKCU\Software\Classes\.pfstay\shell\pfstay\command' /ve /d 'conhost.exe --headless cmd.exe /c ping -n 90 127.0.0.1' /f | Out-Null
Set-Content "$PfDesk\dg stay.pfstay" -Value 'stay' -Encoding ASCII
Start-Sleep -Milliseconds 1500
Pf item move "$PfDesk\dg stay.pfstay" --to Plain | Out-Null
Start-Sleep -Milliseconds 800
$stayName = "$((@(PfJson item list --fence Plain) | Where-Object { $_.name -like 'dg stay*' } | Select-Object -First 1).name)"
$m = RClickItem 'Plain' $stayName; $null = MenuWith 'PF stay' 6; $stayRow = MenuPick '^PF stay$' $m
if (-not $stayRow) { CloseMenus }
Start-Sleep -Seconds 2
$stay = @(Get-CimInstance Win32_Process -Filter "Name='conhost.exe'" | Where-Object { $_.CommandLine -match '--headless cmd\.exe /c ping -n 90' }) | Select-Object -First 1
$m = TitleMenu $script:DgScript.id; Asked; $null = MenuPick 'Choose script' $m; $d = WaitDlg
Start-Sleep -Milliseconds 900
$helpers = @(Get-Process pecofence-shell -ErrorAction SilentlyContinue | ForEach-Object { $_.Id })
$held = @($helpers | Where-Object { [Dw]::Suspend($_) }).Count
$pf = (Get-Process pecofence | Select-Object -First 1).Id
Stop-Process -Id $pf -Force
$sw = [Diagnostics.Stopwatch]::StartNew()
while ($sw.ElapsedMilliseconds -lt 5000 -and @($helpers | Where-Object { Get-Process -Id $_ -ErrorAction SilentlyContinue }).Count) { Start-Sleep -Milliseconds 50 }
$ms = $sw.ElapsedMilliseconds
$left = @($helpers | Where-Object { Get-Process -Id $_ -ErrorAction SilentlyContinue })
Note 'Q held helpers after PecoFence was ended: gone after ms' "$ms (helpers $($helpers -join ', '), held $held, left: $($left -join ', '))"
foreach ($id in $left) { Stop-Process -Id $id -Force -ErrorAction SilentlyContinue }
Check 'Q: with every thread of the helper''s processes held, they are gone when PecoFence is ended' ($helpers.Count -ge 2 -and $held -eq $helpers.Count -and $left.Count -eq 0) "helpers $($helpers.Count), held $held, left $($left.Count) after $ms ms"
$stayRuns = [bool]($stay -and (Get-Process -Id $stay.ProcessId -ErrorAction SilentlyContinue))
Check 'Q: a program started by a command of the helper''s menu is started by the helper, is not in the job and runs on when PecoFence is gone' ($stay -and ($helpers -contains [int]$stay.ParentProcessId) -and $stayRuns) "menu row picked: $stayRow; conhost.exe $($stay.ProcessId) started by process $($stay.ParentProcessId) (the helper's: $($helpers -join ', ')); running afterwards: $stayRuns"
Get-CimInstance Win32_Process | Where-Object { $_.CommandLine -match 'ping(\.exe)?"?\s+-n 90 127\.0\.0\.1' } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
Remove-Item "$PfDesk\dg stay.pfstay" -ErrorAction SilentlyContinue
& reg.exe delete 'HKCU\Software\Classes\.pfstay' /f 2>$null | Out-Null
$in = LogCount 'shell helper: in the job that ends it with PecoFence'
$out = LogCount 'shell helper: (not taken into the job|Windows gave no job object)'
Check 'Q: the log says for every process of the helper that it is in the job' ($in -ge 2 -and $out -eq 0) "in the job: $in lines; not in it: $out lines"

Case 'Q no process of the helper is left after a crash of PecoFence'
# The same when PecoFence itself crashes (the test script's crash line, 30 s after a new start;
# the script does not go on while a dialog stands, so the dialog is closed first and its process
# is the kept one): every thread of the helper's processes is held, PecoFence's dump is written
# and the process ends.
PfStart -Script @('sleep 30000', 'crash', 'sleep 3600000') -Lang en
$sw = [Diagnostics.Stopwatch]::StartNew()
$pf2 = (Get-Process pecofence | Select-Object -First 1).Id
$m = TitleMenu $script:DgScript.id; Asked; $null = MenuPick 'Choose script' $m; $d = WaitDlg
Start-Sleep -Milliseconds 900; [G]::Press(0x1B); $null = WaitNoDlg; Start-Sleep -Milliseconds 800
$helpers2 = @(Get-Process pecofence-shell -ErrorAction SilentlyContinue | ForEach-Object { $_.Id })
$held2 = @($helpers2 | Where-Object { [Dw]::Suspend($_) }).Count
PfStallBegin 'the crash line of the test script crashes PecoFence on the UI thread'
while ($sw.ElapsedMilliseconds -lt 90000 -and (Get-Process -Id $pf2 -ErrorAction SilentlyContinue)) { Start-Sleep -Milliseconds 100 }
PfStallEnd
$pfGone = -not (Get-Process -Id $pf2 -ErrorAction SilentlyContinue)
$goneAt = $sw.ElapsedMilliseconds
$t = [Diagnostics.Stopwatch]::StartNew()
while ($t.ElapsedMilliseconds -lt 5000 -and (Get-Process pecofence-shell -ErrorAction SilentlyContinue)) { Start-Sleep -Milliseconds 50 }
$ms2 = $t.ElapsedMilliseconds
$left2 = @(Get-Process pecofence-shell -ErrorAction SilentlyContinue | ForEach-Object { $_.Id })
$crashLines = LogCount 'CRASH \(unhandled exception\)'
Note 'Q held helpers after PecoFence crashed: gone after ms' "$ms2 (PecoFence gone=$pfGone $goneAt ms after its start; helpers $($helpers2 -join ', '), held $held2, left: $($left2 -join ', '))"
foreach ($id in $left2) { Stop-Process -Id $id -Force -ErrorAction SilentlyContinue }
Check 'Q: PecoFence crashed with every thread of the helper''s processes held (the menus'' and a dialog''s kept one): no pecofence-shell.exe is left' ($pfGone -and $crashLines -ge 1 -and $helpers2.Count -ge 2 -and $held2 -eq $helpers2.Count -and $left2.Count -eq 0) "PecoFence gone=$pfGone, CRASH lines $crashLines; helpers $($helpers2.Count), held $held2, left $($left2.Count) after $ms2 ms"
Get-Process pecofence-watchdog -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Seconds 2
if (-not [W]::IconsVisible()) { [W]::ToggleIcons(); Start-Sleep -Seconds 1 }
Remove-Item "$env:LOCALAPPDATA\PecoFence\crash-*.dmp" -ErrorAction SilentlyContinue
}
if ($Part -match 'F') { DgPartF }
if ($Part -match 'P') { DgPartP }
if ($Part -match 'N') { DgPartN }
if ($Part -match 'S') { DgPartS }
if ($Part -match 'J') { DgPartJ }
if ($Part -match 'X') { DgPartX }
if ($Part -match 'L') { DgPartL }
if ($Part -match 'K') { DgPartK }
if ($Part -match 'W' -and -not $DgOld) { DgPartW }
if ($Part -match 'Q' -and -not $DgOld) { DgPartQ }

Case 'the end'
foreach ($d in @(Dlgs)) { Log "a dialog left open is closed: $([W]::Info($d))"; [L]::PostMessageW($d, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null }
if (-not $DgOld) {
  $here = @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'done in pecofence\.exe' }).Count
  Check 'no dialog was shown inside pecofence.exe' ($here -eq 0) "lines 'done in pecofence.exe': $here"
}
PfQuit
Remove-Item -Recurse -Force C:\pf\run\dg -ErrorAction SilentlyContinue
