# 速览 › 搜索: a file is dragged straight out of the list (feedback #306 point 1). A row opens
# at the release of the button now, past the drag threshold its file goes along, and the box
# fades away meanwhile so that the window under it takes the drop. Needs Everything on the box.
#   A  a click opens at the release, not at the press; a double-click opens once
#   B  a fence's row into a folder window that stands under the box: the box is away during the
#      drag, the file is moved, the Peek ends
#   C  a folder fence's row into the folder window
#   D  a fence's row onto another fence: it moves there, the Peek and the box stay, typing goes on
#   E  a result of the whole computer, a file and a folder, onto a fence and onto the bare desktop
#      a program of the Start menu: its shortcut is copied, the entry stays there
#   F  a fence's row onto the bare desktop: back into 「桌面」; with Ctrl held a copy
#   G  Esc during the drag, a drop on the taskbar, a press let go off the row: nothing moves
#   H  the right-click menu, Enter, Ctrl+digit as before; 「把这次搜索放到桌面」 by a click
#   I  a drag of an icon out of a fence with the box open: the box is away meanwhile
#   J  with 打开速览时显示搜索框 on (only where the build has it): an icon out of a fence onto the
#      window behind the empty box
#   --var Open=ctrl  the Peek by double Ctrl instead of its shortcut
# On a build before it A1 on fail (the press opens). Works at 100 % and 150 %.
trap { PfTrap $_; continue }
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class SdScr {
  [StructLayout(LayoutKind.Sequential)] public struct PT { public int X, Y; }
  [DllImport("user32.dll")] static extern IntPtr MonitorFromPoint(PT p, uint f);
  [DllImport("shcore.dll")] static extern int GetDpiForMonitor(IntPtr m, int t, out uint x, out uint y);
  // The primary monitor's scale now, as a factor (1.5 at 150 %).
  public static double K() { uint x, y; GetDpiForMonitor(MonitorFromPoint(new PT(), 1), 0, out x, out y); return x / 96.0; }
}
'@
# Under tests/free-placement.sh, --var Scale=150 asks for a session of 2400x1350 at 150 % first
# (SdScaleBack at the end asks for 1600x900 at 100 % again). Every length below is in DIPs times the
# scale the monitor has.
if (-not (Get-Variable Scale -ErrorAction SilentlyContinue)) { $Scale = 100 }
if ([int]$Scale -ne 100) {
  Set-Content C:\pf\resize-want.txt "$([int](1600 * [int]$Scale / 100))x$([int](900 * [int]$Scale / 100))@$Scale" -Encoding ASCII
  for ($k = 0; $k -lt 150 -and (Test-Path C:\pf\resize-want.txt); $k++) { Start-Sleep -Seconds 1 }
  Start-Sleep -Seconds 6
}
function SdScaleBack() {
  if ([int]$Scale -eq 100) { return }
  Set-Content C:\pf\resize-want.txt '1600x900' -Encoding ASCII
  for ($k = 0; $k -lt 150 -and (Test-Path C:\pf\resize-want.txt); $k++) { Start-Sleep -Seconds 1 }
}
$K = [SdScr]::K()
function D($v) { return [int][math]::Round($v * $K) }

if (-not (Get-Variable Open -ErrorAction SilentlyContinue)) { $Open = 'key' }
$Dest = 'C:\pf\sd-dest'; $Ff = 'C:\pf\sd-folder'; $Ev = 'C:\pf\sd-ev'
$Tag = 'x' + (Get-Date -Format 'HHmmss')
function PeekOn() { return (@([W]::Tops('PecoFence.PeekDimmer')).Count -gt 0) }
function BoxWin() { return @([W]::Tops('PecoFence.PeekSearch')) | Select-Object -First 1 }
# The window at the middle of the box's first row: the box itself, or what is under it (the
# Peek's dimmer, which lets a drag through to the window below).
function UnderBox() { return [W]::RootClassAt($script:row[0], $script:row[1]) }
function EndSearch() { CloseMenus; for ($i = 0; $i -lt 3 -and (PeekOn); $i++) { [G]::Press(0x1B); Start-Sleep -Milliseconds 400 } }
# Opens the Peek, types $q; $script:row is the middle of the first row of the list.
function Search($q) {
  EndSearch
  if ($Open -eq 'ctrl') { DoubleCtrl; Start-Sleep -Milliseconds 1000 } else { PeekKey; Start-Sleep -Milliseconds 900 }
  [G]::Type($q); Start-Sleep -Milliseconds 1600
  $b = BoxWin
  if (-not $b) { $script:row = @(0, 0); return $false }
  $r = Rect $b
  $script:row = @([int]($r.L + (D 200)), [int]($r.T + (D 144)))
  return ([M]::BoxText() -eq $q)
}
# Presses on the first row and glides to $x, $y; the button stays down.
function HoldRow($x, $y) {
  [G]::MoveTo($row[0], $row[1]); Start-Sleep -Milliseconds 200
  MDown; Nap 250
  Glide $row[0] $row[1] $x $y 22 40; Nap 700
}
function DropRow($x, $y) { HoldRow $x $y; MUp; Start-Sleep -Milliseconds 1500 }
function Opened() { return @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'search row opened' }).Count }
function Title($t) { $r = (FenceGet $t).windowRect; return @([int]($r.x + $r.w / 2), [int]($r.y + $r.h - (D 40))) }

Case 'setup'
CloseWindows
Set-Culture zh-CN
foreach ($d in $Dest, $Ff, $Ev) { Remove-Item -Recurse -Force $d -ErrorAction SilentlyContinue; New-Item -ItemType Directory -Force $d | Out-Null }
$evStarted = $null
if ([G]::FindWindowW('EVERYTHING_TASKBAR_NOTIFICATION', [NullString]::Value) -eq [IntPtr]::Zero) {
  $evStarted = Start-Process 'C:\Program Files\Everything\Everything.exe' -ArgumentList '-startup' -PassThru
  for ($i = 0; $i -lt 60 -and [G]::FindWindowW('EVERYTHING_TASKBAR_NOTIFICATION', [NullString]::Value) -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 250 }
}
Check 'Everything answers' ([G]::FindWindowW('EVERYTHING_TASKBAR_NOTIFICATION', [NullString]::Value) -ne [IntPtr]::Zero) ''
foreach ($n in 'sdclick', 'sddouble', 'sdmove', 'sdother', 'sddesk', 'sdcopy', 'sdesc', 'sdmenu', 'sdenter', 'sdicon') { DeskFile "$n$Tag.txt" | Out-Null }
Set-Content "$Ff\sdfolder$Tag.txt" 'f'
New-Item -ItemType Directory -Force "$Ev\sddir$Tag" | Out-Null; Set-Content "$Ev\sddir$Tag\in.txt" 'i'
$Prog = "$env:APPDATA\Microsoft\Windows\Start Menu\Programs"
$ws = New-Object -ComObject WScript.Shell
foreach ($n in 'sdprog', 'sdprogb') { $l = $ws.CreateShortcut("$Prog\$n$Tag.lnk"); $l.TargetPath = "$env:WINDIR\notepad.exe"; $l.Save() }
foreach ($n in 'sdevfence', 'sdevdesk') { Set-Content "$Ev\$n$Tag.txt" 'e' }
PfStart -Lang zh-CN
Pf settings set featureTips false | Out-Null
Pf settings set tools.everything true | Out-Null
if ($Open -eq 'ctrl') { Pf settings set peek.doubleCtrl true | Out-Null }
ClearFences | Out-Null
Pf fence create --title 收件 --rect "$(D 20),$(D 40),$(D 300),$(D 300)" | Out-Null
Pf fence create --title 归档 --rect "$(D 20),$(D 380),$(D 300),$(D 220)" | Out-Null
Pf fence create --title 图标 --rect "$(D 1240),$(D 40),$(D 300),$(D 200)" | Out-Null
Pf fence create --portal $Ff --title 项目 --rect "$(D 20),$(D 620),$(D 300),$(D 180)" | Out-Null
foreach ($n in 'sdclick', 'sddouble', 'sdmove', 'sdother', 'sddesk', 'sdcopy', 'sdesc', 'sdmenu', 'sdenter') { Pf item move "$PfDesk\$n$Tag.txt" --to 收件 | Out-Null }
Pf item move "$PfDesk\sdicon$Tag.txt" --to 图标 | Out-Null
Start-Sleep -Seconds 4

Case 'A a click'
$typed = Search "sdclick$Tag"
$n = Opened
[G]::MoveTo($row[0], $row[1]); Start-Sleep -Milliseconds 200; MDown; Nap 700
$held = Opened; $peek = PeekOn
MUp; Start-Sleep -Seconds 2
Check 'A1 nothing opens while the button is down' ($typed -and $held -eq $n -and $peek) "opened before $n, while down $held, Peek $peek"
Check 'A2 it opens at the release' ((Opened) -eq $n + 1 -and (NotepadTitles) -like "*sdclick$Tag*" -and -not (PeekOn)) "opened $(Opened); notepad '$(NotepadTitles)'"
CloseWindows; Start-Sleep -Milliseconds 800
$typed = Search "sddouble$Tag"; $n = Opened
DoubleClick $row[0] $row[1]; Start-Sleep -Seconds 2
$np = @(Get-Process notepad -ErrorAction SilentlyContinue).Count
Check 'A3 a double-click opens it once' ((Opened) -eq $n + 1 -and $np -eq 1) "opened $((Opened) - $n), notepads $np"
CloseWindows; Start-Sleep -Milliseconds 800

Case 'B into a folder window under the box'
Start-Process explorer.exe $Dest
$ex = $null
for ($i = 0; $i -lt 50 -and -not $ex; $i++) { Start-Sleep -Milliseconds 200; $ex = @([W]::Tops('CabinetWClass')) | Select-Object -First 1 }
[L]::MoveWindow($ex, (D 380), (D 60), (D 900), (D 740), $true) | Out-Null
Start-Sleep -Seconds 1
$typed = Search "sdmove$Tag"
$before = UnderBox
$to = @([int](D 1000), [int](D 560))
HoldRow $to[0] $to[1]
$during = UnderBox
Shot 'b-during-the-drag'
MUp; Start-Sleep -Milliseconds 1800
Check 'B1 the box is away during the drag' ($before -eq 'PecoFence.PeekSearch' -and $during -ne 'PecoFence.PeekSearch') "at the row before the drag $before, during it $during"
Check 'B2 the file is in the folder' ((Test-Path "$Dest\sdmove$Tag.txt") -and -not (Test-Path "$PfDesk\sdmove$Tag.txt")) "in the folder $(Test-Path "$Dest\sdmove$Tag.txt"), on the desktop $(Test-Path "$PfDesk\sdmove$Tag.txt")"
Check 'B3 the Peek ended, the window is in front' (-not (PeekOn) -and [W]::Cls([L]::GetForegroundWindow()) -eq 'CabinetWClass') "peek $(PeekOn), in front $([W]::Cls([L]::GetForegroundWindow()))"

Case 'C a row of a folder fence'
$typed = Search "sdfolder$Tag"
DropRow $to[0] $to[1]
Check 'C1 the file is in the folder window''s folder' ((Test-Path "$Dest\sdfolder$Tag.txt") -and -not (Test-Path "$Ff\sdfolder$Tag.txt") -and -not (PeekOn)) "there $(Test-Path "$Dest\sdfolder$Tag.txt"), left $(Test-Path "$Ff\sdfolder$Tag.txt"), peek $(PeekOn)"

Case 'D onto another fence'
$q = "sdother$Tag"; $typed = Search $q; $n = Opened
$t = Title 归档
DropRow $t[0] $t[1]
$where = WaitItemFence "$q.txt" 归档 5
Check 'D1 the icon is in that fence, the file where it was' ($where -eq '归档' -and (Test-Path "$PfDesk\$q.txt") -and (Opened) -eq $n) "fence $where"
Check 'D2 the Peek and the box stay' ((PeekOn) -and (UnderBox) -eq 'PecoFence.PeekSearch') "peek $(PeekOn), at the row $(UnderBox)"
Shot 'd-after-the-drop'
[G]::Type('z'); Start-Sleep -Milliseconds 700
Check 'D3 typing goes on in the box' ([M]::BoxText() -eq "$($q)z") "'$([M]::BoxText())'"
EndSearch

Case 'E a result of the whole computer'
$q = "sdevfence$Tag"; $typed = Search $q
$t = Title 归档
DropRow $t[0] $t[1]
$where = WaitItemFence "$q.txt" 归档 8
Check 'E1 onto a fence: as from a folder window' ($where -eq '归档' -and (Test-Path "$PfDesk\$q.txt") -and -not (Test-Path "$Ev\$q.txt")) "fence $where, desktop $(Test-Path "$PfDesk\$q.txt"), left $(Test-Path "$Ev\$q.txt")"
EndSearch
CloseWindows; Start-Sleep -Milliseconds 800
$q = "sdevdesk$Tag"; $typed = Search $q
$free = @((D 1100), (D 760))
DropRow $free[0] $free[1]
$where = WaitItemFence "$q.txt" 桌面 8
Check 'E2 onto the bare desktop: the file is there, in 「桌面」' ($where -eq '桌面' -and (Test-Path "$PfDesk\$q.txt") -and -not (Test-Path "$Ev\$q.txt")) "fence $where, desktop $(Test-Path "$PfDesk\$q.txt"), left $(Test-Path "$Ev\$q.txt")"
Shot 'e2-desktop'
EndSearch
$q = "sdprog$Tag"; $typed = Search $q
$t = Title 归档
DropRow $t[0] $t[1]
$where = WaitItemFence "$q.lnk" 归档 8
Check 'E3 a program of the Start menu onto a fence: a copy of its shortcut, the entry stays' ($where -eq '归档' -and (Test-Path "$PfDesk\$q.lnk") -and (Test-Path "$Prog\$q.lnk")) "fence $where, desktop $(Test-Path "$PfDesk\$q.lnk"), Start menu $(Test-Path "$Prog\$q.lnk")"
EndSearch
$q = "sdprogb$Tag"; $typed = Search $q
DropRow (D 1100) (D 640)
$where = WaitItemFence "$q.lnk" 桌面 8
Check 'E4 onto the bare desktop: the same' ((Test-Path "$PfDesk\$q.lnk") -and (Test-Path "$Prog\$q.lnk")) "fence $where, desktop $(Test-Path "$PfDesk\$q.lnk"), Start menu $(Test-Path "$Prog\$q.lnk")"
EndSearch
$q = "sddir$Tag"; $typed = Search $q
$t = Title 归档
DropRow $t[0] $t[1]
$where = WaitItemFence $q 归档 8
Check 'E5 a folder found on the computer onto a fence' ($where -eq '归档' -and (Test-Path "$PfDesk\$q\in.txt") -and -not (Test-Path "$Ev\$q")) "fence $where, desktop $(Test-Path "$PfDesk\$q\in.txt"), left $(Test-Path "$Ev\$q")"
EndSearch

Case 'F a fence''s row onto the bare desktop'
$q = "sddesk$Tag"; $typed = Search $q
DropRow (D 1000) (D 640)
$where = WaitItemFence "$q.txt" 桌面 8
Check 'F1 the icon is in 「桌面」' ($where -eq '桌面' -and (Test-Path "$PfDesk\$q.txt")) "fence $where"
EndSearch
$q = "sdcopy$Tag"; $typed = Search $q
HoldRow (D 700) (D 740)
[G]::KeyDown(0x11); Nap 400; MUp; Nap 400; [G]::KeyUp(0x11); Start-Sleep -Seconds 2
$copies = @(Get-ChildItem $PfDesk -Filter "$q*").Count
Check 'F2 with Ctrl held: a copy on the desktop, the icon stays in its fence' ((ItemFence "$q.txt") -eq '收件' -and $copies -eq 2) "fence $(ItemFence "$q.txt"), files $copies"
EndSearch

Case 'G nothing moves'
$q = "sdesc$Tag"; $typed = Search $q; $n = Opened
$t = Title 归档
HoldRow $t[0] $t[1]
[G]::Press(0x1B); Start-Sleep -Milliseconds 700
$box = UnderBox
MUp; Start-Sleep -Milliseconds 900
Check 'G1 Esc: the icon stays, the Peek and the box are back' ((ItemFence "$q.txt") -eq '收件' -and (PeekOn) -and (UnderBox) -eq 'PecoFence.PeekSearch' -and (Opened) -eq $n) "fence $(ItemFence "$q.txt"), peek $(PeekOn), box $box then $(UnderBox)"
[G]::MoveTo($row[0], $row[1]); Start-Sleep -Milliseconds 200; MDown; Nap 150; MUp; Start-Sleep -Seconds 2
Check 'G2 a click after that opens it' ((Opened) -eq $n + 1) "opened $((Opened) - $n)"
CloseWindows; Start-Sleep -Milliseconds 800
$typed = Search $q; $n = Opened
$scr = [Windows.Forms.Screen]::PrimaryScreen.Bounds
DropRow ([int]($scr.Width / 3)) ($scr.Bottom - (D 12))
Check 'G3 let go on the taskbar: nothing moves' ((ItemFence "$q.txt") -eq '收件' -and (Test-Path "$PfDesk\$q.txt") -and (Opened) -eq $n) "fence $(ItemFence "$q.txt")"
EndSearch
$typed = Search $q; $n = Opened
# The last row of the list is an action without a file: pressed and let go on another row.
$r = Rect (BoxWin); $last = [int]($r.B - (D 36) - (D 4) - (D 22))
[G]::MoveTo($row[0], $last); Start-Sleep -Milliseconds 300; MDown; Nap 200
Glide $row[0] $last $row[0] $row[1] 8 40; MUp; Start-Sleep -Milliseconds 900
Check 'G4 an action pressed and let go off its row does nothing' ((Opened) -eq $n -and (PeekOn)) "opened $((Opened) - $n), peek $(PeekOn)"
EndSearch

Case 'H as before'
$q = "sdmenu$Tag"; $typed = Search $q
[G]::RClick($row[0], $row[1]); $m = MenuWin 4
Check 'H1 the right-click menu' ((MenuTexts $m) -match '复制路径') (MenuTexts $m)
CloseMenus; EndSearch
$q = "sdenter$Tag"; $typed = Search $q; $n = Opened
[G]::Press(0x0D); Start-Sleep -Seconds 2
Check 'H2 Enter' ((Opened) -eq $n + 1 -and (NotepadTitles) -like "*$q*") (NotepadTitles)
CloseWindows; Start-Sleep -Milliseconds 800
$typed = Search $q; $n = Opened
Chord 0x11 0x31; Start-Sleep -Seconds 2
Check 'H3 Ctrl+1' ((Opened) -eq $n + 1 -and (NotepadTitles) -like "*$q*") (NotepadTitles)
CloseWindows; Start-Sleep -Milliseconds 800

Case 'I an icon out of a fence with the box open'
$q = "sdicon$Tag"; $typed = Search $q
# The one icon of that fence, the first of its three columns.
$r = (FenceGet 图标).windowRect
$p = @([int]($r.x + (D 50)), [int]($r.y + (D 68)))
$t = Title 归档
[G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 200; MDown; Nap 250
Glide $p[0] $p[1] $t[0] $t[1] 20 40; Nap 600
$during = UnderBox
MUp; Start-Sleep -Milliseconds 1200
Check 'I1 the box is away meanwhile and comes back' ($during -ne 'PecoFence.PeekSearch' -and (UnderBox) -eq 'PecoFence.PeekSearch' -and (WaitItemFence "$q.txt" 归档 5) -eq '归档') "during $during, after $(UnderBox), fence $(ItemFence "$q.txt")"
EndSearch

# 打开速览时显示搜索框 (peek.showSearch): the box is there before anything is typed.
$has = PfJson settings get peek
if ($null -ne $has.showSearch) {
  Case 'J an icon out of a fence onto the window behind the empty box'
  Pf settings set peek.showSearch true | Out-Null
  DeskFile "sdempty$Tag.txt" | Out-Null; Start-Sleep -Seconds 1
  Pf fence create --title 空框 --rect "$(D 1240),$(D 300),$(D 300),$(D 200)" | Out-Null
  Pf item move "$PfDesk\sdempty$Tag.txt" --to 空框 | Out-Null
  Start-Process explorer.exe $Dest
  $ex = $null
  for ($i = 0; $i -lt 50 -and -not $ex; $i++) { Start-Sleep -Milliseconds 200; $ex = @([W]::Tops('CabinetWClass')) | Select-Object -First 1 }
  [L]::MoveWindow($ex, (D 380), (D 60), (D 840), (D 740), $true) | Out-Null; Start-Sleep -Seconds 1
  if ($Open -eq 'ctrl') { DoubleCtrl } else { PeekKey }
  Start-Sleep -Milliseconds 1200
  $b = BoxWin; $q = if ($b) { Rect $b } else { $null }
  # The middle of the empty box, where the drop goes.
  if ($q) { $script:row = @([int](($q.L + $q.R) / 2), [int](($q.T + $q.B) / 2)) }
  $before = UnderBox; $text = [M]::BoxText()
  $r = (FenceGet 空框).windowRect; $sx = [int]($r.x + (D 50)); $sy = [int]($r.y + (D 68))
  [G]::MoveTo($sx, $sy); Start-Sleep -Milliseconds 200; MDown; Nap 250
  Glide $sx $sy $row[0] $row[1] 22 40; Nap 700
  $during = UnderBox; Shot 'j-over-the-empty-box'
  MUp; Start-Sleep -Milliseconds 1800
  Check 'J1 the empty box shows with the Peek and is away during the drag' ($before -eq 'PecoFence.PeekSearch' -and "$text" -eq '' -and $during -ne 'PecoFence.PeekSearch') "at the box before $before with '$text', during $during"
  Check 'J2 the file is in the folder behind the box and the Peek ended' ((Test-Path "$Dest\sdempty$Tag.txt") -and -not (Test-Path "$PfDesk\sdempty$Tag.txt") -and -not (PeekOn)) "in the folder $(Test-Path "$Dest\sdempty$Tag.txt"), peek $(PeekOn)"
  Pf settings set peek.showSearch false | Out-Null
  CloseWindows
}
Check 'no error in the log' (@(PfLogErrors).Count -eq 0) "$(@(PfLogErrors) | Select-Object -First 3)"
PfQuit
if ($evStarted) { Stop-Process -Id $evStarted.Id -Force -ErrorAction SilentlyContinue }
foreach ($d in $Dest, $Ff, $Ev) { Remove-Item -Recurse -Force $d -ErrorAction SilentlyContinue }
Remove-Item "$Prog\sdprog*.lnk" -ErrorAction SilentlyContinue
SdScaleBack