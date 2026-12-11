# GitHub #263 对话框跳转 in the file dialog Autodesk's programs draw themselves ("Select File" of
# AutoCAD, AutoCAD LT and DWG TrueView): Explorer's file list between controls of their own (ids
# from 13000), no address bar and none of Windows' file name boxes. Its "File name" is the edit of
# combo box 13006 and its "Look in" list is combo box 13001; a folder in that box and OK send
# the dialog there and, unlike Windows' old dialog, leave the path in the box. Each check reads
# where the dialog is (the "Look in" list and how many files it lists) and what its file name box
# holds: back from Explorer, a typed name that must stay, Ctrl+G, a press on a folder fence;
# nothing is opened. Then the save kind of the same dialog (plot to a file, "Browse for Plot File"),
# which stands in for AutoCAD's Save Drawing As. In that kind a folder in the file name box and OK do not
# open the folder: the dialog closes and the file is written (measured). So it must be left alone: back from
# Explorer and a press on the folder fence change nothing, the name in its box stays, nothing is saved.
# On the first fix for #263 (4c5f051f) the save kind's checks marked (new) fail: the plot was written.
# Manual: DWG TrueView (free) must be installed on the box first, as Administrator:
#   DWGTrueView_2022_English_64bit_dlm.sfx.exe -suppresslaunch -d C:\pf\dl\tv, then Setup.exe -q
# (2022 was used; the 2023 version ended at its start on the test boxes, with and without
# PecoFence). The first start's "Privacy Settings" question is answered by the steps.
# On 0.5.6 the checks marked (new) fail: the dialog is "no file dialog".
trap { PfTrap $_; continue }
Add-Type @'
using System; using System.Text; using System.Collections.Generic; using System.Runtime.InteropServices;
public static class AD {
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumChildWindows(IntPtr p, EnumProc cb, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr l);
  [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr h, int id);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int how);
  [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr h, int x, int y, int w, int height, bool paint);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessageW(IntPtr h, uint m, IntPtr w, string l);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessageW(IntPtr h, uint m, IntPtr w, StringBuilder l);
  [DllImport("user32.dll")] public static extern IntPtr SendMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [StructLayout(LayoutKind.Sequential)] public struct R { public int L, T, Rt, B; }
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
  public static string Cls(IntPtr h) { var s = new StringBuilder(256); GetClassNameW(h, s, 256); return s.ToString(); }
  public static string Text(IntPtr h) { var s = new StringBuilder(1024); SendMessageW(h, 0x0D, (IntPtr)1024, s); return s.ToString(); }
  public static List<IntPtr> Kids(IntPtr p) { var l = new List<IntPtr>(); EnumChildWindows(p, (h, x) => { l.Add(h); return true; }, IntPtr.Zero); return l; }
  public static IntPtr Kid(IntPtr p, string cls) { foreach (var h in Kids(p)) if (Cls(h) == cls) return h; return IntPtr.Zero; }
  public static List<IntPtr> TopsOf(uint pid) { var l = new List<IntPtr>(); EnumWindows((h, x) => { uint p; GetWindowThreadProcessId(h, out p); if (p == pid && IsWindowVisible(h)) l.Add(h); return true; }, IntPtr.Zero); return l; }
}
'@
function TvTops() { $o = @(); foreach ($p in @(Get-Process dwgviewr -ErrorAction SilentlyContinue)) { foreach ($h in [AD]::TopsOf([uint32]$p.Id)) { $o += $h } }; return $o }
function SelectFile() { foreach ($h in @(TvTops)) { if ([AD]::Cls($h) -eq '#32770' -and [AD]::Kid($h, 'SHELLDLL_DefView') -ne [IntPtr]::Zero) { return $h } }; return [IntPtr]::Zero }
function NameBox($dlg) { return [AD]::Kid([AD]::GetDlgItem($dlg, 13006), 'Edit') }
function LookIn($dlg) { return [AD]::Text([AD]::GetDlgItem($dlg, 13001)) }
function Listed($dlg) { $lv = [AD]::Kid($dlg, 'SysListView32'); if ($lv -eq [IntPtr]::Zero) { return -1 }; return [int][AD]::SendMessageW($lv, 0x1004, [IntPtr]::Zero, [IntPtr]::Zero) }
function State($dlg) { return "look in='$(LookIn $dlg)' files listed=$(Listed $dlg) file name='$([AD]::Text((NameBox $dlg)))' open=$((SelectFile) -eq $dlg) fg=$(Fg)" }
function WaitLookIn($dlg, $want, $sec = 4) { for ($i = 0; $i -lt $sec * 10; $i++) { if ((LookIn $dlg) -eq $want) { break }; Start-Sleep -Milliseconds 100 }; Start-Sleep -Milliseconds 400; return (LookIn $dlg) }
function Front($dlg) { $r = Rect $dlg; [G]::Click($r.L + 120, $r.T + 12); Start-Sleep -Milliseconds 300 }
function AltD($path) { [G]::KeyDown(0x12); [G]::Press(0x44); [G]::KeyUp(0x12); Start-Sleep -Milliseconds 500; [G]::Type("$path`n"); Start-Sleep -Seconds 2 }
function OpenExplorer($path) {
  Start-Process explorer.exe ('"' + $path + '"'); Start-Sleep -Seconds 4
  $h = [G]::FindWindowW('CabinetWClass', [NullString]::Value)
  [L]::MoveWindow($h, 820, 0, 770, 160, $true) | Out-Null; Start-Sleep -Milliseconds 500
  return $h
}
function Typed() { return (LogCount 'dialog: folder typed into the file name box of an old-style dialog.*went=true') }

Case 'setup'
CloseWindows
Get-Process dwgviewr -ErrorAction SilentlyContinue | Stop-Process -Force
$lnk = @(Get-ChildItem 'C:\Users\Public\Desktop', $PfDesk -Filter 'DWG TrueView*.lnk' -ErrorAction SilentlyContinue | Select-Object -First 1)
Check 'DWG TrueView is installed' ($lnk.Count -eq 1) "$($lnk.FullName)"
$a = 'C:\pf\run\demo\Acad A'; $b = 'C:\pf\run\demo\Acad B'
New-Item -ItemType Directory -Force $a, $b | Out-Null
foreach ($n in 1..3) { Set-Content -Path (Join-Path $a "a$n.dwg") -Value 'x' }
foreach ($n in 1..5) { Set-Content -Path (Join-Path $b "b$n.dwg") -Value 'x' }
Set-Culture en-US
PfStart
Pf settings set featureTips false | Out-Null
Pf settings set tools.dialogJump true | Out-Null
Pf settings set peek.doubleCtrl false | Out-Null
Start-Process $lnk.FullName
for ($i = 0; $i -lt 90; $i++) { Start-Sleep -Seconds 1; if (@(TvTops).Count -gt 0 -and $i -gt 25) { break } }
foreach ($h in @(TvTops)) {
  if ([AD]::Cls($h) -eq '#32770' -and [AD]::Text($h) -eq 'Privacy Settings') {
    # The first start's question: the optional box off, then OK (real clicks: its controls are drawn, not windows).
    $pr = New-Object AD+R; [AD]::GetWindowRect($h, [ref]$pr) | Out-Null
    [G]::Click($pr.L + 22, $pr.T + 367); Start-Sleep -Milliseconds 500
    [G]::Click($pr.L + 618, $pr.T + 504); Start-Sleep -Seconds 4
  }
}
$main = @(TvTops | Where-Object { [AD]::Cls($_) -like 'Afx*' }) | Select-Object -First 1
Check 'DWG TrueView runs' ([bool]$main) "window=$main '$([AD]::Text($main))'"

Case 'Autodesk''s Select File is a file dialog'
$opened = LogCount 'a dialog opened; it keeps its own folder.*kind=Old'
[G]::SetForegroundWindow($main) | Out-Null; Start-Sleep -Milliseconds 800
Chord 0x11 0x4F
$dlg = [IntPtr]::Zero
for ($i = 0; $i -lt 40 -and $dlg -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 250; $dlg = SelectFile }
Start-Sleep -Seconds 3
$own = LookIn $dlg
Check 'the Select File dialog is open, with Autodesk''s own controls and no address bar' ($dlg -ne [IntPtr]::Zero -and (NameBox $dlg) -ne [IntPtr]::Zero -and [AD]::Kid($dlg, 'Address Band Root') -eq [IntPtr]::Zero) "dialog=$dlg title='$([AD]::Text($dlg))' $(State $dlg)"
$none = LogCount "no file dialog window=$dlg"
Check '(new) PecoFence takes it for a file dialog (kind Old), and it opens in its own folder' ((LogCount 'a dialog opened; it keeps its own folder.*kind=Old') - $opened -eq 1 -and $none -eq 0 -and $own -ne 'Acad A') "opened lines=$((LogCount 'a dialog opened; it keeps its own folder.*kind=Old') - $opened), 'no file dialog' lines=$none, look in='$own'"
Shot 'ad01-select-file'
# DWG TrueView's window fills the screen and comes to the front with its dialog: made small, with the dialog
# on it, so that the Explorer window beside them can be clicked.
[AD]::ShowWindow($main, 9) | Out-Null; Start-Sleep -Milliseconds 500
[AD]::MoveWindow($main, 0, 300, 800, 550, $true) | Out-Null
$dr = Rect $dlg
[AD]::MoveWindow($dlg, 20, 320, $dr.R - $dr.L, $dr.B - $dr.T, $true) | Out-Null; Start-Sleep -Milliseconds 500
$ex = OpenExplorer $a
Log "placed: DWG TrueView $((Rect $main).L),$((Rect $main).T),$((Rect $main).R),$((Rect $main).B); dialog $((Rect $dlg).L),$((Rect $dlg).T); Explorer $((Rect $ex).L),$((Rect $ex).T),$((Rect $ex).R),$((Rect $ex).B)"

Case 'back from Explorer'
$typed = Typed
TitleClick $ex
Front $dlg
$got = WaitLookIn $dlg 'Acad A'
Check '(new) coming back from Explorer sends the dialog to its folder' ($got -eq 'Acad A' -and (Listed $dlg) -eq 3 -and (SelectFile) -eq $dlg) (State $dlg)
Check '(new) the file name box is empty again, and the log says the dialog went' ([AD]::Text((NameBox $dlg)) -eq '' -and (Typed) - $typed -ge 1) "$(State $dlg); log lines: $((Typed) - $typed)"
Shot 'ad02-back-from-explorer'

Case 'a typed file name stays'
[AD]::SendMessageW((NameBox $dlg), 0x0C, [IntPtr]::Zero, 'keep.dwg') | Out-Null
TitleClick $ex; AltD $b
Front $dlg
$got = WaitLookIn $dlg 'Acad B'
Check '(new) the dialog follows Explorer to the next folder' ($got -eq 'Acad B' -and (Listed $dlg) -eq 5) (State $dlg)
Check 'and the name that was typed is in the box as before' ([AD]::Text((NameBox $dlg)) -eq 'keep.dwg' -and (SelectFile) -eq $dlg) (State $dlg)
[AD]::SendMessageW((NameBox $dlg), 0x0C, [IntPtr]::Zero, '') | Out-Null

Case 'Ctrl+G'
# Somewhere else by hand: a typed folder and the dialog's own OK.
[AD]::SendMessageW((NameBox $dlg), 0x0C, [IntPtr]::Zero, 'C:\Windows\') | Out-Null
[AD]::SendMessageW($dlg, 0x111, [IntPtr]1, [IntPtr]::Zero) | Out-Null
$away = WaitLookIn $dlg 'Windows'
[AD]::SendMessageW((NameBox $dlg), 0x0C, [IntPtr]::Zero, '') | Out-Null
Front $dlg; Start-Sleep -Seconds 2
$stay = LookIn $dlg
Chord 0x11 0x47
$got = WaitLookIn $dlg 'Acad B'
Check '(new) Ctrl+G in the dialog sends it to Explorer''s folder' ($away -eq 'Windows' -and $got -eq 'Acad B' -and (Listed $dlg) -eq 5) "away='$away', after a click on the dialog alone='$stay', after Ctrl+G: $(State $dlg)"

Case 'a press on a folder fence'
$c = 'C:\pf\run\demo\Acad C'; New-Item -ItemType Directory -Force $c | Out-Null
foreach ($n in 1..7) { Set-Content -Path (Join-Path $c "c$n.dwg") -Value 'x' }
Pf fence create --portal $c --title 'Portal C' --rect '1000,480,300,150' | Out-Null
Start-Sleep -Seconds 2
Front $dlg
[G]::Click(1100, 494)
$got = WaitLookIn $dlg 'Acad C'
Check '(new) a press on a folder fence sends the dialog to the fence''s folder' ($got -eq 'Acad C' -and (Listed $dlg) -eq 7 -and [AD]::Text((NameBox $dlg)) -eq '' -and (SelectFile) -eq $dlg) (State $dlg)
Shot 'ad03-fence-pressed'

[AD]::SendMessageW($dlg, 0x111, [IntPtr]2, [IntPtr]::Zero) | Out-Null; Start-Sleep -Seconds 1
Check 'nothing was opened: the dialog was closed with Cancel and DWG TrueView shows its start page' ((SelectFile) -eq [IntPtr]::Zero -and [AD]::Text($main) -match 'Start') "main window '$([AD]::Text($main))'"

Case 'the save kind of the dialog: plot to a file'
# The same dialog with a Save button and a name in its box ("Browse for Plot File"; AutoCAD's Save Drawing As is
# of this kind). A plot left by an earlier run is removed first. DWG TrueView is started again with a drawing (a DXF of one line, written here), Ctrl+P, the
# plotter "DWG To PDF.pc3", OK.
[AD]::SendMessageW($dlg, 0x111, [IntPtr]2, [IntPtr]::Zero) | Out-Null; Start-Sleep -Seconds 1
Get-Process dwgviewr -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep -Seconds 2
$dxf = 'C:\pf\run\demo\line.dxf'
Get-ChildItem $a, $b, ([Environment]::GetFolderPath('MyDocuments')) -Filter 'line-Model*.pdf' -ErrorAction SilentlyContinue | Remove-Item -Force
Set-Content -Path $dxf -Encoding ASCII -Value @('0', 'SECTION', '2', 'ENTITIES', '0', 'LINE', '8', '0', '10', '0.0', '20', '0.0', '30', '0.0', '11', '100.0', '21', '100.0', '31', '0.0', '0', 'ENDSEC', '0', 'EOF')
$sc = (New-Object -ComObject WScript.Shell).CreateShortcut($lnk.FullName)
Start-Process $sc.TargetPath -ArgumentList ($sc.Arguments + ' "' + $dxf + '"') -WorkingDirectory $sc.WorkingDirectory
for ($i = 0; $i -lt 90; $i++) { Start-Sleep -Seconds 1; if (@(TvTops).Count -gt 0 -and $i -gt 30) { break } }
$main = @(TvTops | Where-Object { [AD]::Cls($_) -like 'Afx*' }) | Select-Object -First 1
[G]::SetForegroundWindow($main) | Out-Null; Start-Sleep -Milliseconds 800
Chord 0x11 0x50
$plot = [IntPtr]::Zero
for ($i = 0; $i -lt 40 -and $plot -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 250; $plot = @(TvTops | Where-Object { [AD]::Text($_) -like 'Plot*' }) | Select-Object -First 1; if (-not $plot) { $plot = [IntPtr]::Zero } }
Start-Sleep -Seconds 3
$combo = [AD]::GetDlgItem($plot, 1020)
[AD]::SendMessageW($combo, 0x14D, [IntPtr](-1), 'DWG To PDF.pc3') | Out-Null
[AD]::SendMessageW($plot, 0x111, [IntPtr]((1 -shl 16) -bor 1020), $combo) | Out-Null
Start-Sleep -Seconds 3
$opened = LogCount 'a dialog opened; it keeps its own folder.*kind=Old'
[L]::PostMessageW($plot, 0x111, [IntPtr]1, [IntPtr]::Zero) | Out-Null
$dlg = [IntPtr]::Zero
for ($i = 0; $i -lt 40 -and $dlg -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 250; $dlg = SelectFile }
Start-Sleep -Seconds 3
$name = [AD]::Text((NameBox $dlg)); $own2 = LookIn $dlg
Check 'the plot-to-file dialog is open: the save kind, with a name in its box' ($dlg -ne [IntPtr]::Zero -and [AD]::Text([AD]::GetDlgItem($dlg, 1)) -match 'Save' -and $name -match '\.pdf$' -and [AD]::Kid($dlg, 'Address Band Root') -eq [IntPtr]::Zero) "dialog=$dlg title='$([AD]::Text($dlg))' button='$([AD]::Text([AD]::GetDlgItem($dlg, 1)))' $(State $dlg)"
Check '(new) PecoFence leaves the save kind alone: it is no file dialog here' ((LogCount 'a dialog opened; it keeps its own folder.*kind=Old') - $opened -eq 0 -and (LogCount "no file dialog window=$dlg") -ge 1) "opened lines: $((LogCount 'a dialog opened; it keeps its own folder.*kind=Old') - $opened), 'no file dialog' lines: $(LogCount "no file dialog window=$dlg")"
[AD]::ShowWindow($main, 9) | Out-Null; Start-Sleep -Milliseconds 500
[AD]::MoveWindow($main, 0, 300, 800, 550, $true) | Out-Null
$pr = Rect $plot; [AD]::MoveWindow($plot, 10, 310, $pr.R - $pr.L, $pr.B - $pr.T, $true) | Out-Null
$dr = Rect $dlg; [AD]::MoveWindow($dlg, 20, 320, $dr.R - $dr.L, $dr.B - $dr.T, $true) | Out-Null; Start-Sleep -Milliseconds 500
TitleClick $ex; AltD $a
Front $dlg
$got = WaitLookIn $dlg 'Acad A'
Check '(new) back from Explorer the save dialog is still open, in its own folder, with its name' ((SelectFile) -eq $dlg -and $got -eq $own2 -and [AD]::Text((NameBox $dlg)) -eq $name) "$(State $dlg); before: look in='$own2' name='$name'"
Front $dlg
[G]::Click(1100, 494)
$got = WaitLookIn $dlg 'Acad C'
Check '(new) and after a press on the folder fence' ((SelectFile) -eq $dlg -and $got -eq $own2 -and [AD]::Text((NameBox $dlg)) -eq $name) (State $dlg)
Shot 'ad04-save-kind'
[AD]::SendMessageW($dlg, 0x111, [IntPtr]2, [IntPtr]::Zero) | Out-Null; Start-Sleep -Seconds 1
foreach ($h in @(TvTops | Where-Object { [AD]::Text($_) -like 'Plot*' })) { [L]::PostMessageW($h, 0x111, [IntPtr]2, [IntPtr]::Zero) | Out-Null }
Start-Sleep -Seconds 1
$pdfs = @(Get-ChildItem $a, $b, $c, ([Environment]::GetFolderPath('MyDocuments')) -Filter '*.pdf' -ErrorAction SilentlyContinue | ForEach-Object Name)
Check '(new) nothing was plotted or saved' ($pdfs.Count -eq 0 -and (SelectFile) -eq [IntPtr]::Zero) "pdf files: $($pdfs -join ', ')"
Get-Process msedge -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowTitle -match 'line-Model' } | Stop-Process -Force
Get-ChildItem $a, $b, $c, ([Environment]::GetFolderPath('MyDocuments')) -Filter 'line-Model*.pdf' -ErrorAction SilentlyContinue | Remove-Item -Force

Case 'cleanup'
PfQuit
Get-Process dwgviewr -ErrorAction SilentlyContinue | Stop-Process -Force
CloseWindows
