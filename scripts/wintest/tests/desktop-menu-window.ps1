# The empty window that Explorer keeps of Windows 11's desktop menu (class XamlExplorerHostIslandWindow_WASDK) once
# that menu was open: when a window that has the keyboard closes, Windows gives the keyboard to the next window in
# line, and that can be this one. PecoFence took that for a desktop menu that had just opened: the next new icons went
# to the pointer. And the keys went to that window instead of the fence. The steps show the window (it has no
# size) and put it first in line.
#   R  the name box of a fence just made with a rectangle on the desktop, Enter
#   T  the name box of a fence's title, Enter and Esc      I  the name box of an icon, Enter and Esc
#   F  the filter box (from the fence's menu, Ctrl+F)              N  the editor of a note, Esc
#   P  a Peek opened from the desktop, Esc                 W  a window of another program that closes
#   M  the menu itself still counts as opened, at the pointer
# After R, T, I, F and N the fence has the keyboard, after P the desktop. (T, I, F and N: the fence had it before the
# box opened, so Windows gives it back by itself and the menu's window never comes to the front.)
trap { PfTrap $_; continue }
Add-Type 'using System; using System.Runtime.InteropServices; public static class Dw { [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int w, int hh, uint f); [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int n); [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h); }'
$HostClass = 'XamlExplorerHostIslandWindow_WASDK'
function HostWin() { return [G]::FindWindowW($HostClass, [NullString]::Value) }
function HostFirst() {
  $h = HostWin; Log "the menu's window: shown $([Dw]::IsWindowVisible($h))"
  [Dw]::ShowWindow($h, 8) | Out-Null; [Dw]::SetWindowPos($h, [IntPtr](-1), 0, 0, 0, 0, 0x13) | Out-Null; Start-Sleep -Milliseconds 200
}
function Signs() { return @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'desktop menu opened there' }).Count }
function Took() { return @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'the window in front is noted class=XamlExplorerHostIslandWindow_WASDK' }).Count }
function Front() { return [W]::Cls([L]::GetForegroundWindow()) }

Case 'setup'
CloseWindows
Get-ChildItem -LiteralPath $PfDesk | Where-Object { $_.Name -match '^dmw ' } | Remove-Item -Force -ErrorAction SilentlyContinue
$files = 'dmw one', 'dmw two', 'dmw three' | ForEach-Object { "$PfDesk\$_.txt" }
foreach ($f in $files) { Set-Content -LiteralPath $f 'x' }
PfStart
Pf settings set featureTips false | Out-Null
ClearFences | Out-Null
$note = (PfJson fence create --tool note --rect '1000,420,420,260').fence
Pf fence create --title Alpha --rect '1000,60,420,260' | Out-Null; Start-Sleep -Seconds 1
Pf item move $files --to Alpha | Out-Null; Start-Sleep -Seconds 1
# The desktop's menu once, closed with Esc: from now on its window is there.
$d = FreeSpot 620 620
[G]::RClick($d[0], $d[1]); Start-Sleep -Milliseconds 1500; [G]::Press(0x1B); Start-Sleep -Milliseconds 600
$has = (HostWin) -ne [IntPtr]::Zero
Check 'setup: the note, the fence and the window of the desktop menu are there' ([bool]$note -and [bool](FenceGet Alpha).windowRect -and $has) "note $($note.id); menu window $has"

# $open opens the box, $key closes it.
function Try-Close($what, [scriptblock]$open, $cls, [int]$key, $wantFront) {
  # First in line under the box: put to the top before the box opens.
  HostFirst
  & $open | Out-Null
  $w = WaitWin $cls 4; Start-Sleep -Milliseconds 400
  $s0 = Signs; $t0 = Took; $in = Front
  [G]::Press($key); Start-Sleep -Milliseconds 1500
  $s1 = Signs; $front = Front
  $detail = "in front with the box: $in; after it closed: $front; the menu's window came to the front $((Took) - $t0) times; taken for a menu $($s1 - $s0) times"
  Check "$($what): no desktop menu is seen" ($w -ne [IntPtr]::Zero -and $s1 -eq $s0) $detail
  Check "$($what): the keyboard is with $wantFront" ($front -match $wantFront) $detail
}
function OnIcon() { $p = ItemPt 'Alpha' 'dmw one'; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 500 }
$icon = { OnIcon; [G]::Press(0x71) }
$title = { $r = (FenceGet Alpha).windowRect; [G]::RClick($r.x + 200, $r.y + 14); $m = MenuWin 5; Start-Sleep -Milliseconds 400; MenuPick '^Rename' $m }
$filter = { OnIcon; Chord 0x11 0x46 }
# The menu opened with the desktop in front: the fence itself had no keyboard before.
$filterMenu = { DeskClick 620 620; $r = (FenceGet Alpha).windowRect; [G]::RClick($r.x + 200, $r.y + $r.h - 30); $m = MenuWin 5; Start-Sleep -Milliseconds 400; MenuPick '^Filter' $m }
$edit = { $r = (FenceGet $note.id).windowRect; DoubleClick ($r.x + 60) ($r.y + 90) }

Case 'R the name box of a new fence'
Try-Close 'R Enter' {
  $fr = FreeRect 360 260 300 200
  DragTo ($fr[0] + 10) ($fr[1] + 10) ($fr[0] + 340) ($fr[1] + 240) 12
  $or = Rect (WaitWin 'PecoFence.MarqueeOffer' 4); [G]::Click($or.R - 40, [int](($or.T + $or.B) / 2)); Start-Sleep -Milliseconds 1200
} 'PecoFence.Rename' 0x0D 'PecoFence.Fence'
Case 'T the name box of a title'
Try-Close 'T Enter' $title 'PecoFence.Rename' 0x0D 'PecoFence.Fence'
Try-Close 'T Esc' $title 'PecoFence.Rename' 0x1B 'PecoFence.Fence'
Case 'I the name box of an icon'
Try-Close 'I Enter' $icon 'PecoFence.Rename' 0x0D 'PecoFence.Fence'
Try-Close 'I Esc' $icon 'PecoFence.Rename' 0x1B 'PecoFence.Fence'
Case 'F the filter box'
Try-Close 'F from the menu, Enter' $filterMenu 'PecoFence.Filter' 0x0D 'PecoFence.Fence'
Try-Close 'F Enter' $filter 'PecoFence.Filter' 0x0D 'PecoFence.Fence'
Try-Close 'F Esc' $filter 'PecoFence.Filter' 0x1B 'PecoFence.Fence'
Case 'N the editor of a note'
Try-Close 'N Esc' $edit 'PecoFence.NoteEdit' 0x1B 'PecoFence.Fence'
Case 'P a Peek from the desktop'
Try-Close 'P Esc' { DeskClick 620 620; PeekKey } 'PecoFence.PeekDimmer' 0x1B '^(Progman|WorkerW)$'

Case 'W another program closes'
Start-Process notepad.exe -WorkingDirectory C:\pf; Start-Sleep -Seconds 2
$n = [G]::FindWindowW('Notepad', [NullString]::Value); [L]::MoveWindow($n, 60, 60, 500, 300, $true) | Out-Null; TitleClick $n
# An "always on top" window, over the menu's: the next in line is then in that band.
HostFirst; [Dw]::SetWindowPos($n, [IntPtr](-1), 0, 0, 0, 0, 0x13) | Out-Null; Start-Sleep -Milliseconds 200
$s0 = Signs; $t0 = Took
[L]::PostMessageW($n, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null; Start-Sleep -Milliseconds 1500
$s1 = Signs
Check 'W no desktop menu is seen' ($s1 -eq $s0) "after Notepad closed: $(Front); the menu's window came to the front $((Took) - $t0) times; taken for a menu $($s1 - $s0) times"

Case 'M the menu itself'
[G]::RClick($d[0], $d[1]); Start-Sleep -Milliseconds 1500
$s2 = Signs
Check 'M a right-click on the desktop counts, at its place' ($s2 -eq $s1 + 1) "noticed $($s2 - $s1) times; in front $(Front)"
[G]::Press(0x1B); Start-Sleep -Milliseconds 500; CloseMenus

Case 'end'
Check 'no error in the log' (@(PfLogErrors).Count -eq 0) "$(@(PfLogErrors) | Select-Object -First 3)"
PfQuit
foreach ($f in $files) { Remove-Item -LiteralPath $f -Force -ErrorAction SilentlyContinue }