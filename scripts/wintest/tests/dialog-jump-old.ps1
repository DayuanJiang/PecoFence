# GitHub #263, feedback #227 对话框跳转 in old-style Open / Save dialogs: Explorer's file list and
# a file name box but no address bar (3ds Max's Open File / Save As; tools/old-dialog shows the
# same dialogs), beside Notepad's modern Open dialog. Every way a jump is asked for: back from
# Explorer, Ctrl+G, a press on a folder fence, a search result, the offer card. Each check reads
# where the dialog is (its "Look in" list, and at the end the file it returns) and what its
# file name box holds; a jump must never open or save anything, also when the folder is gone by
# then, the file name box does not take the path or the OK command does not come back (the
# test program's stand-ins). A dialog without the standard file name box or OK button is left alone.
# Needs --extra with pf_old_dialog.exe (build.sh puts it into target/wintest-shellext).
Add-Type @'
using System; using System.Text; using System.Runtime.InteropServices;
public static class OD {
  [DllImport("user32.dll")] static extern IntPtr GetDlgItem(IntPtr h, int id);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr SendMessageW(IntPtr h, uint m, IntPtr w, StringBuilder l);
  // The folder an old-style dialog shows: the text of its "Look in" list 1137 (the folder's name).
  public static string LookIn(IntPtr dlg) {
    var c = GetDlgItem(dlg, 1137); if (c == IntPtr.Zero) return null;
    var s = new StringBuilder(1024); SendMessageW(c, 0x0D, (IntPtr)1024, s); return s.ToString();
  }
}
'@
function WaitLookIn($dlg, $want) {
  for ($i = 0; $i -lt 30; $i++) { if ([OD]::LookIn($dlg) -eq $want) { break }; Start-Sleep -Milliseconds 100 }
  return [OD]::LookIn($dlg)
}
function OldDialog($mode, $dir, $name, $out, [string[]]$more = @()) {
  Remove-Item $out -ErrorAction SilentlyContinue
  # Windows opens a program's file dialog in the folder its last dialog ended in, whatever --dir
  # says, once the program has used one: what an earlier run left in the registry is cleared, so
  # that the dialog starts in --dir on every box.
  foreach ($k in 'LastVisitedPidlMRU', 'LastVisitedPidlMRULegacy') {
    Remove-Item "HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\ComDlg32\$k" -Recurse -ErrorAction SilentlyContinue
  }
  Start-Process "$PfExtra\pf_old_dialog.exe" -ArgumentList (@($mode, '--dir', "`"$dir`"", '--name', "`"$name`"", '--out', $out) + $more)
  $title = if ($mode -eq 'save') { 'Old Save' } else { 'Old Open' }
  for ($i = 0; $i -lt 50; $i++) { $h = [G]::FindWindowW('#32770', $title); if ($h -ne [IntPtr]::Zero) { break }; Start-Sleep -Milliseconds 100 }
  Start-Sleep -Seconds 3
  return $h
}
# Sends the dialog somewhere else by hand (a typed path and its OK button).
function OldAway($dlg) {
  [QS]::SetFileName($dlg, 'C:\Windows'); [L]::PostMessageW($dlg, 0x111, [IntPtr]1, [IntPtr]0) | Out-Null
  return (WaitLookIn $dlg 'Windows')
}
function Front($dlg, $dx = 120) { $r = Rect $dlg; [G]::Click($r.L + $dx, $r.T + 14); Start-Sleep -Milliseconds 300 }
function OldState($dlg) { "look in='$([OD]::LookIn($dlg))' file name='$([QS]::FileName($dlg))' visible=$([QS]::IsWindowVisible($dlg)) fg=$(Fg)" }
function AltD($path) { [G]::KeyDown(0x12); [G]::Press(0x44); [G]::KeyUp(0x12); Start-Sleep -Milliseconds 500; [G]::Type("$path`n"); Start-Sleep -Seconds 2 }
function OpenExplorer($path) {
  Start-Process explorer.exe "`"$path`""; Start-Sleep -Seconds 4
  $h = [G]::FindWindowW('CabinetWClass', [NullString]::Value)
  [L]::MoveWindow($h, 820, 0, 770, 430, $true) | Out-Null; Start-Sleep -Milliseconds 500
  return $h
}
function Opened($regex) { return (LogCount "a dialog opened; it keeps its own folder.*$regex") }
# A dialog of one of these titles, once it is on screen. Windows makes a dialog's window first and
# shows it when it is filled: a property sheet stays unseen while its pages load, some tenths of
# a second for the first one after Windows started, and a click on its place then lands on what
# is behind it (the desktop took the click and the foreground, and the sheet came up behind).
function ShownDialog([string[]]$Titles, $Sec = 8) {
  $there = $null; $sw = [Diagnostics.Stopwatch]::StartNew()
  while ($sw.Elapsed.TotalSeconds -lt $Sec) {
    foreach ($t in $Titles) {
      $h = [G]::FindWindowW('#32770', $t)
      if ($h -eq [IntPtr]::Zero) { continue }
      if ($null -eq $there) { $there = [int]$sw.ElapsedMilliseconds }
      if ([G]::IsWindowVisible($h)) { Log "dialog '$t' window $($h): there after $there ms, on screen after $([int]$sw.ElapsedMilliseconds) ms"; return $h }
    }
    Start-Sleep -Milliseconds 100
  }
  Log "dialog '$($Titles -join "' / '")' is not on screen after $Sec s (there after $there ms)"
  return [IntPtr]::Zero
}
function NoticeWin() {
  $n = [G]::FindWindowW('PecoFence.Notice', [NullString]::Value)
  if ($n -ne [IntPtr]::Zero -and [G]::IsWindowVisible($n)) { return $n }
  return [IntPtr]::Zero
}

Case 'setup'
CloseWindows
Get-Process pf_old_dialog -ErrorAction SilentlyContinue | Stop-Process -Force
$a = 'C:\pf\run\demo\A 项目'; $b = 'C:\pf\run\demo\B 其他'; $c = 'C:\pf\run\demo\C 自己的'
New-Item -ItemType Directory -Force $a, $b, $c | Out-Null
Set-Content -Path "$a\in-a.txt" -Value 'x'; Set-Content -Path "$b\in-b.txt" -Value 'x'; Set-Content -Path "$c\in-c.txt" -Value 'x'
Set-Content -Path "$PfDesk\pfold note.txt" -Value 'x'
New-Item -ItemType Directory -Force "$PfDesk\pfold dir" | Out-Null
$out = 'C:\pf\run\old-open.out'; $outSave = 'C:\pf\run\old-save.out'
Set-Culture en-US
PfStart
Pf settings set tools.dialogJump true | Out-Null
Pf settings set peek.doubleCtrl false | Out-Null
Check 'the test program is there' (Test-Path "$PfExtra\pf_old_dialog.exe") "$PfExtra\pf_old_dialog.exe"
$ex = OpenExplorer $a

Case 'an old Open dialog is a file dialog'
$od = OldDialog 'open' $c '' $out
Check 'the old Open dialog shows its own folder' ($od -ne [IntPtr]::Zero -and [OD]::LookIn($od) -eq 'C 自己的') (OldState $od)
Check 'it has no address bar' ([QS]::Address($od) -eq $null -and [QS]::AddressEdit($od) -eq [IntPtr]::Zero) "address=$([QS]::Address($od))"
$none = LogCount "no file dialog window=$od"
Check 'PecoFence takes it for a file dialog (kind Old)' ((Opened 'kind=Old') -eq 1 -and $none -eq 0) "opened lines=$(Opened 'kind=Old'), no file dialog lines=$none"
$listed = @(Get-Content (ShareLog) -Encoding UTF8 | Where-Object { $_ -match 'old-style dialog.*controls=.*SHELLDLL_DefView#1121.*ComboBoxEx32#1148' })
Check 'the shareable log lists the old dialog''s controls' ($listed.Count -eq 1) "lines=$($listed.Count) $($listed | Select-Object -First 1)"

Case 'the modern Open dialog beside it'
Start-Process notepad.exe -WorkingDirectory C:\pf; Start-Sleep -Seconds 2
$np = [G]::FindWindowW('Notepad', [NullString]::Value)
[L]::MoveWindow($np, 10, 440, 790, 400, $true) | Out-Null; Start-Sleep -Milliseconds 500
TitleClick $np
Chord 0x11 0x4F; Start-Sleep -Seconds 3
$md = [G]::FindWindowW('#32770', 'Open')
[L]::MoveWindow($md, 10, 440, 790, 410, $true) | Out-Null; Start-Sleep -Milliseconds 500
Check 'the modern Open dialog is open beside the old one' ($md -ne [IntPtr]::Zero -and [QS]::Address($md) -notlike '*其他' -and (Opened 'kind=Open') -eq 1) (DlgState 'modern' $md)
Shot 'o01-both-open'

Case 'back from Explorer'
TitleClick $ex; AltD $b
Front $od
$t0 = Get-Date
$got = WaitLookIn $od 'B 其他'
Check 'the old Open dialog jumps to Explorer''s folder' ($got -eq 'B 其他') "$(OldState $od) after $([int]((Get-Date) - $t0).TotalMilliseconds) ms"
Start-Sleep -Milliseconds 600
[G]::Type('abc'); Start-Sleep -Milliseconds 300
Check 'typing after the jump goes to the file name box' ([QS]::FileName($od) -eq 'abc') (OldState $od)
Shot 'o02-old-open-jumped'
[QS]::SetFileName($od, 'typed.txt')
TitleClick $ex; AltD $a
Front $md
$got = WaitAddr $md 'A 项目'
Check 'the modern dialog jumps as before' ($got -like '*A 项目') "address=$got"
Front $od; Start-Sleep -Seconds 2
Check 'one jump per visit to Explorer: the old dialog, second in front, stays' ([OD]::LookIn($od) -eq 'B 其他') (OldState $od)
TitleClick $ex
Front $od
$got = WaitLookIn $od 'A 项目'; Start-Sleep -Milliseconds 600
Check 'after Explorer again the old dialog jumps again' ($got -eq 'A 项目') (OldState $od)
Check 'the text typed into the file name box is back' ([QS]::FileName($od) -eq 'typed.txt') (OldState $od)
TitleClick $ex
Front $od; Start-Sleep -Milliseconds 1200
Check 'a jump to the folder it shows already leaves folder and text as they are' ([OD]::LookIn($od) -eq 'A 项目' -and [QS]::FileName($od) -eq 'typed.txt') (OldState $od)

Case 'Ctrl+G'
$away = OldAway $od
[QS]::SetFileName($od, 'typed2.txt')
Front $od
Chord 0x11 0x47
$got = WaitLookIn $od 'A 项目'; Start-Sleep -Milliseconds 600
Check 'Ctrl+G jumps the old dialog to Explorer''s folder' ($away -eq 'Windows' -and $got -eq 'A 项目') "away=$away $(OldState $od)"
Check 'Ctrl+G keeps the typed text' ([QS]::FileName($od) -eq 'typed2.txt') (OldState $od)

Case 'a press on a folder fence'
Pf fence create --portal $c --title 'Portal C' --rect '1000,480,300,150' | Out-Null
Start-Sleep -Seconds 2
Front $od
[G]::Click(1100, 494)
$got = WaitLookIn $od 'C 自己的'; Start-Sleep -Milliseconds 600
Check 'pressing a folder fence jumps the old dialog at once' ($got -eq 'C 自己的') (OldState $od)
Check 'the typed text is still there' ([QS]::FileName($od) -eq 'typed2.txt') (OldState $od)
Shot 'o03-fence-jumped'

Case 'a search result'
Front $od
PeekKey; Start-Sleep -Milliseconds 1200
[G]::Type('pfold dir'); Start-Sleep -Milliseconds 900; [G]::Press(0x0D)
$got = WaitLookIn $od 'pfold dir'; Start-Sleep -Milliseconds 600
Check 'a folder chosen in the search box opens in the old dialog' ($got -eq 'pfold dir') (OldState $od)
Front $od
PeekKey; Start-Sleep -Milliseconds 1200
[G]::Type('pfold note'); Start-Sleep -Milliseconds 900; [G]::Press(0x0D)
$got = WaitLookIn $od 'Desktop'; Start-Sleep -Milliseconds 800
Check 'a file chosen in the search box: its folder opens and its name waits in the box' ($got -eq 'Desktop' -and [QS]::FileName($od) -eq 'pfold note.txt') (OldState $od)
Check 'no jump opened anything: the dialog is still open' ([QS]::IsWindowVisible($od) -and -not (Test-Path $out)) "$(OldState $od) out=$(Get-Content $out -ErrorAction SilentlyContinue)"

Case 'the folder is the real one'
TitleClick $ex; AltD $b
Front $od
$got = WaitLookIn $od 'B 其他'; Start-Sleep -Milliseconds 600
[QS]::SetFileName($od, 'in-b.txt'); [L]::PostMessageW($od, 0x111, [IntPtr]1, [IntPtr]0) | Out-Null
Start-Sleep -Seconds 2
$res = "$(Get-Content $out -Encoding UTF8 -ErrorAction SilentlyContinue)"
Check 'Open then returns a file of the folder jumped to' ($res -eq "ok $b\in-b.txt") "look in=$got out=$res"

Case 'an old Save dialog'
$sd = OldDialog 'save' $c 'report.txt' $outSave
Check 'the old Save dialog shows its own folder' ($sd -ne [IntPtr]::Zero -and [OD]::LookIn($sd) -eq 'C 自己的') (OldState $sd)
[QS]::SetFileName($sd, '会议记录.txt')
TitleClick $ex; AltD $a
Front $sd
$got = WaitLookIn $sd 'A 项目'; Start-Sleep -Milliseconds 600
Check 'the old Save dialog jumps to Explorer''s folder' ($got -eq 'A 项目') (OldState $sd)
Check 'it keeps the typed name' ([QS]::FileName($sd) -eq '会议记录.txt') (OldState $sd)
Shot 'o04-old-save-jumped'
$away = OldAway $sd
[QS]::SetFileName($sd, '会议记录.txt')
Front $sd
Chord 0x11 0x47
$got = WaitLookIn $sd 'A 项目'; Start-Sleep -Milliseconds 600
Check 'Ctrl+G jumps the old Save dialog and keeps the name' ($away -eq 'Windows' -and $got -eq 'A 项目' -and [QS]::FileName($sd) -eq '会议记录.txt') "away=$away $(OldState $sd)"
$saved = @(Get-ChildItem $a, $b, $c, C:\Windows -Filter '会议记录*' -ErrorAction SilentlyContinue).Count
Check 'no jump saved anything: the dialog is still open' ([QS]::IsWindowVisible($sd) -and -not (Test-Path $outSave) -and $saved -eq 0) "$(OldState $sd) files=$saved out=$(Get-Content $outSave -ErrorAction SilentlyContinue)"
[L]::PostMessageW($sd, 0x111, [IntPtr]1, [IntPtr]0) | Out-Null; Start-Sleep -Seconds 2
$res = "$(Get-Content $outSave -Encoding UTF8 -ErrorAction SilentlyContinue)"
Check 'Save then returns the typed name in the folder jumped to' ($res -eq "ok $a\会议记录.txt") "out=$res"

Case 'other dialogs are not file dialogs'
$opened = LogCount 'a dialog opened; it keeps its own folder'
$none = LogCount 'a #32770 window in front is no file dialog'
(New-Object -ComObject Shell.Application).FileRun(); Start-Sleep -Seconds 3
$run = [G]::FindWindowW('#32770', 'Run')
Front $run 40; Start-Sleep -Seconds 2
$isRun = [L]::GetForegroundWindow() -eq $run
[L]::PostMessageW($run, 0x111, [IntPtr]2, [IntPtr]0) | Out-Null; Start-Sleep -Seconds 1
$boxProc = Start-Process powershell.exe -PassThru -ArgumentList '-NoProfile', '-WindowStyle', 'Hidden', '-Command', "(New-Object -ComObject WScript.Shell).Popup('not a file dialog', 30, 'PF old dialog box', 0)"
$box = ShownDialog 'PF old dialog box'
Front $box 40; Start-Sleep -Seconds 3
$isBox = [L]::GetForegroundWindow() -eq $box
Stop-Process -Id $boxProc.Id -Force -ErrorAction SilentlyContinue; Start-Sleep -Seconds 1
(New-Object -ComObject Shell.Application).NameSpace($a).ParseName('in-a.txt').InvokeVerb('properties')
$prop = ShownDialog 'in-a Properties', 'in-a.txt Properties'
Front $prop; Start-Sleep -Seconds 3
$isProp = [L]::GetForegroundWindow() -eq $prop
[L]::PostMessageW($prop, 0x111, [IntPtr]2, [IntPtr]0) | Out-Null; Start-Sleep -Seconds 1
$opened2 = LogCount 'a dialog opened; it keeps its own folder'
$none2 = LogCount 'a #32770 window in front is no file dialog'
Check 'the Run dialog, a message box and a property sheet were in front' ($isRun -and $isBox -and $isProp) "run=$isRun box=$isBox properties=$isProp"
Check 'none of them is taken for a file dialog' ($opened2 -eq $opened -and ($none2 - $none) -ge 3) "opened lines $opened -> $opened2, no file dialog lines $none -> $none2"

Case 'a folder that is gone when its path would be typed'
$gone = 'C:\pf\run\demo\G 临时'
New-Item -ItemType Directory -Force $gone | Out-Null
TitleClick $ex; AltD $gone
$sd = OldDialog 'save' $c 'report.txt' $outSave
$name = [QS]::FileName($sd)
TitleClick $ex
# The press that brings the dialog back is held: the jump waits for the button, and the folder
# goes meanwhile.
$r = Rect $sd; [G]::MoveTo($r.L + 120, $r.T + 14); Start-Sleep -Milliseconds 100
MDown; Start-Sleep -Milliseconds 900
Remove-Item $gone -Recurse -Force; Start-Sleep -Milliseconds 300
MUp; Start-Sleep -Seconds 3
Check 'the folder went while the jump waited for the mouse button' (-not (Test-Path $gone) -and (LogCount 'outcome=FolderGone') -ge 1) "folder there=$(Test-Path $gone) FolderGone lines=$(LogCount 'outcome=FolderGone')"
Check 'its path is not typed: the Save dialog stays as it was and saves nothing' ([QS]::IsWindowVisible($sd) -and -not (Test-Path $outSave) -and [OD]::LookIn($sd) -eq 'C 自己的' -and [QS]::FileName($sd) -eq $name) "$(OldState $sd) name before='$name' out=$(Get-Content $outSave -Encoding UTF8 -ErrorAction SilentlyContinue)"
[L]::PostMessageW($sd, 0x111, [IntPtr]2, [IntPtr]0) | Out-Null; Start-Sleep -Seconds 1
Get-Process pf_old_dialog -ErrorAction SilentlyContinue | Stop-Process -Force

Case 'a file name box that does not take the folder'
TitleClick $ex; AltD $b
$od = OldDialog 'open' $c 'in-c.txt' $out @('--refuse-path')
$name = [QS]::FileName($od)
TitleClick $ex
Front $od; Start-Sleep -Seconds 3
Check 'OK is not pressed: the Open dialog stays as it was and opens nothing' ($name -like 'in-c*' -and [QS]::IsWindowVisible($od) -and -not (Test-Path $out) -and [OD]::LookIn($od) -eq 'C 自己的' -and [QS]::FileName($od) -eq $name -and (LogCount 'outcome=BoxNotSet') -ge 1) "$(OldState $od) name before='$name' BoxNotSet lines=$(LogCount 'outcome=BoxNotSet') out=$(Get-Content $out -Encoding UTF8 -ErrorAction SilentlyContinue)"
[L]::PostMessageW($od, 0x111, [IntPtr]2, [IntPtr]0) | Out-Null; Start-Sleep -Seconds 1
Get-Process pf_old_dialog -ErrorAction SilentlyContinue | Stop-Process -Force

Case 'an OK command that does not come back in time'
$od = OldDialog 'open' $c 'in-c.txt' $out @('--slow-ok', '3500')
TitleClick $ex
Front $od; Start-Sleep -Seconds 6
Check 'the typed name is not put back for OK to find: no file is opened, the dialog goes to the folder' ([QS]::IsWindowVisible($od) -and -not (Test-Path $out) -and [OD]::LookIn($od) -eq 'B 其他' -and (LogCount 'outcome=OkPending') -ge 1) "$(OldState $od) OkPending lines=$(LogCount 'outcome=OkPending') out=$(Get-Content $out -Encoding UTF8 -ErrorAction SilentlyContinue)"
[L]::PostMessageW($od, 0x111, [IntPtr]2, [IntPtr]0) | Out-Null; Start-Sleep -Seconds 1
Get-Process pf_old_dialog -ErrorAction SilentlyContinue | Stop-Process -Force

Case 'a dialog without the standard file name box or OK button'
foreach ($kind in '--own-box', '--no-ok') {
  $opened = LogCount 'a dialog opened; it keeps its own folder'
  $od = OldDialog 'open' $c 'in-c.txt' $out @($kind)
  TitleClick $ex
  Front $od; Start-Sleep -Seconds 3
  Chord 0x11 0x47; Start-Sleep -Seconds 2
  $listed = @(Get-Content (ShareLog) -Encoding UTF8 | Where-Object { $_ -match "no file dialog window=$od controls=.*SHELLDLL_DefView" }).Count
  Check "$kind is no file dialog: it is not jumped, and the shareable log lists its controls" ($od -ne [IntPtr]::Zero -and (LogCount 'a dialog opened; it keeps its own folder') -eq $opened -and $listed -ge 1 -and [OD]::LookIn($od) -eq 'C 自己的' -and -not (Test-Path $out)) "opened lines $opened -> $(LogCount 'a dialog opened; it keeps its own folder'), control lines=$listed $(OldState $od)"
  [L]::PostMessageW($od, 0x111, [IntPtr]2, [IntPtr]0) | Out-Null; Start-Sleep -Seconds 1
  Get-Process pf_old_dialog -ErrorAction SilentlyContinue | Stop-Process -Force
}

Case 'switched off'
$od = OldDialog 'open' $c '' $out
Pf settings set tools.dialogJump false | Out-Null
TitleClick $ex
Front $od; Start-Sleep -Seconds 2
Chord 0x11 0x47; Start-Sleep -Seconds 2
Check 'switched off: neither coming back nor Ctrl+G jumps the old dialog' ([OD]::LookIn($od) -eq 'C 自己的') (OldState $od)
[L]::PostMessageW($od, 0x111, [IntPtr]2, [IntPtr]0) | Out-Null; Start-Sleep -Seconds 1

Case 'the offer card'
# A start without --test-script: the card may show. The switch is off and was never offered.
PfQuit
$env:PECOFENCE_INSTANCE = $PfInst; $env:RUST_LOG = 'pecofence=debug'
New-Item -ItemType Directory -Force "$PfRun\logs" | Out-Null
Copy-Item (PfLogPath) "$PfRun\logs\app-before-offer.log"
Start-Process "$PfApp\pecofence.exe" -ArgumentList '--portable' -WorkingDirectory $PfApp
WaitWin 'PecoFence.Control' 20 -Hidden | Out-Null
Start-Sleep -Seconds 4
TitleClick $ex; AltD $a
$od = OldDialog 'open' $c '' $out
for ($i = 0; $i -lt 40 -and (NoticeWin) -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 200 }
$card = NoticeWin
Check 'an old dialog gets the offer to jump to Explorer''s folder' ($card -ne [IntPtr]::Zero -and [L]::Text($card) -like 'Jump this dialog to*A 项目*') "card=$card title='$(if ($card -ne [IntPtr]::Zero) { [L]::Text($card) })'"
Shot 'o05-offer-card'
if ($card -ne [IntPtr]::Zero) { $r = Rect $card; [G]::Click($r.R - 46, $r.B - 32) }
$got = WaitLookIn $od 'A 项目'
Check 'taking the offer jumps the old dialog and switches the tool on' ($got -eq 'A 项目' -and (PfJson settings get tools.dialogJump) -eq $true) "$(OldState $od) dialogJump=$(Pf settings get tools.dialogJump)"
Shot 'o06-offer-taken'

Case 'cleanup'
[L]::PostMessageW($od, 0x111, [IntPtr]2, [IntPtr]0) | Out-Null
[L]::PostMessageW($md, 0x111, [IntPtr]2, [IntPtr]0) | Out-Null; Start-Sleep -Seconds 1
Get-Process pf_old_dialog -ErrorAction SilentlyContinue | Stop-Process -Force
PfQuit
CloseWindows
Remove-Item "$PfDesk\pfold note.txt", "$PfDesk\pfold dir" -Recurse -Force -ErrorAction SilentlyContinue
