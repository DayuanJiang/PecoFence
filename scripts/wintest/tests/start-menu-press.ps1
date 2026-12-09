# A press on a fence while the Start menu, Search, Quick settings or the notification center is
# in front (round 2026-12-03).
# Up to 0.5.5 the icon was selected, but the Start menu stayed open and in front, and F2 and the
# typed name went into its search box. Now the Start menu closes and the fence has the keyboard,
# as after a click on Windows' own desktop.
# $Part picks the cases (default all three):
#   A  the Start menu, Search, Quick settings and the notification center in front, a click on
#      an icon, then F2, a name and Enter;
#   B  the other presses with the Start menu in front: the pointer at rest on the icon, the empty
#      plate and Ctrl+A, the right button, a slow double-click, a Peek, an icon dragged to another
#      fence, the title dragged, the strip outside an edge dragged;
#   C  what must be as before: a click with another program in front, the fences' place among the
#      windows after a click, the Start menu closed by Esc, by the Windows key, by a click on the
#      desktop and by a click on another program, and every fence a no-activate window again
#      once the Start menu is gone.
if (-not $Part) { $Part = 'ABC' }
. C:\pf\kit\zorder.ps1
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Sm {
  [DllImport("user32.dll")] static extern bool GetWindowBand(IntPtr h, out uint band);
  [DllImport("user32.dll", EntryPoint = "GetWindowLongW")] static extern int GetWindowLong(IntPtr h, int i);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr h, int a, out int v, int s);
  // The band of windows a window stands in: 1 ordinary windows, above it the shell's own.
  public static uint Band(IntPtr h) { uint b = 0; GetWindowBand(h, out b); return b; }
  public static bool NoActivate(IntPtr h) { return (GetWindowLong(h, -20) & 0x08000000) != 0; }
  // On screen: visible and not cloaked (a closed Start menu keeps its window, cloaked).
  public static bool Shown(IntPtr h) { int c; bool cloaked = DwmGetWindowAttribute(h, 14, out c, 4) == 0 && c != 0; return IsWindowVisible(h) && !cloaked; }
}
'@

$FlyRe = "^(Windows\.UI\.Core\.CoreWindow '(Start|Search|Notification Center|Windows Shell Experience Host)'|ControlCenterWindow )"
$FenceRe = "^PecoFence\.Fence '"
function Pt($n) { $p = ItemPt 'SM' $n; if (-not $p) { $p = ItemPt 'SM' "$n.txt" }; return $p }
function Sel($t) { $d = DumpOf $t 3; return "selected=$(DumpVal $d 'selected') focused=$(DumpVal $d 'focused')" }
function NoAct() { $all = @([W]::Tops('PecoFence.Fence')); return "$(@($all | Where-Object { [Sm]::NoActivate($_) }).Count) of $($all.Count) fences are no-activate windows" }
function AllNoAct() { $all = @([W]::Tops('PecoFence.Fence')); return ($all.Count -gt 0 -and @($all | Where-Object { -not [Sm]::NoActivate($_) }).Count -eq 0) }
# The fences, the desktop and Notepad from the top of the z-order down (zorder.ps1), without the foreground.
function Order() { return (([Zs]::Sig()) -replace ' fg=.*$', '') }
function AppAbove($o) { $s = " $o"; $a = $s.IndexOf(' A'); $f = $s.IndexOf(' f'); return ($a -ge 0 -and $f -gt $a) }
# Opens the Start menu (Win), Search (Win+S), Quick settings (Win+A) or the notification center
# (Win+N) and waits until it has the foreground; $FlyWin is its window.
function Fly($kind) {
  if ($kind -eq 'search') { Chord 0x5B 0x53 } elseif ($kind -eq 'quick') { Chord 0x5B 0x41 } elseif ($kind -eq 'notifications') { Chord 0x5B 0x4E } else { [G]::Press(0x5B) }
  for ($i = 0; $i -lt 40; $i++) { Start-Sleep -Milliseconds 150; if ((Fg) -match $FlyRe) { break } }
  Start-Sleep -Milliseconds 1200
  $script:FlyWin = [Sm]::GetForegroundWindow()
  return "$(Fg) (band $([Sm]::Band($script:FlyWin)))"
}
function FlyShown() { return [Sm]::Shown($script:FlyWin) }
# Back to rest: menus and the Start menu closed, the pointer off the fences, the desktop in front.
function Calm() {
  CloseMenus
  foreach ($k in 1, 2) { if ((Fg) -match $FlyRe) { [G]::Press(0x1B); Start-Sleep -Milliseconds 900 } }
  ParkMouse 760 800
  DeskClick 760 700 | Out-Null
}
# F2, a name, Enter: is the file renamed? The keys are sent only while a fence is in front: typed
# into the Start menu they would start a search.
function Rename($to, $front = $FenceRe) {
  if ((Fg) -notmatch $front) { return $false }
  [G]::Press(0x71); Start-Sleep -Milliseconds 700
  [G]::Type($to); Start-Sleep -Milliseconds 300
  [G]::Press(0x0D); Start-Sleep -Milliseconds 1500
  return (Test-Path -LiteralPath "$PfDesk\$to.txt")
}
function OpenNote($tag, $x, $y, $w, $h) {
  $f = "$PfRun\$tag.txt"; Set-Content $f "window $tag" -Encoding ASCII
  $p = Start-Process notepad.exe -ArgumentList $f -PassThru
  for ($i = 0; $i -lt 50; $i++) { Start-Sleep -Milliseconds 200; $p.Refresh(); if ($p.MainWindowHandle -ne 0) { break } }
  if ($p.MainWindowHandle -ne 0) { [L]::MoveWindow([IntPtr]$p.MainWindowHandle, $x, $y, $w, $h, $true) | Out-Null }
  return [IntPtr]$p.MainWindowHandle
}
function NoteClick($h) { $r = Rect $h; [G]::Click($r.L + 90, $r.T + 14); Start-Sleep -Milliseconds 700 }

# One flyout in front, a click on an icon of the fence, a rename by keyboard.
function ClickCase($kind, $item, $to) {
  trap { PfTrap $_; continue }
  Calm
  $p = Pt $item
  $open = Fly $kind
  Check "$kind is open and in front" ($open -match $FlyRe) "in front: $open"
  [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 900
  $fg = Fg
  Shot "A-$kind-after-click"
  Check 'the click on the icon closes it' (-not (FlyShown)) "its window is on screen: $(FlyShown); in front: $fg"
  Check 'and the fence has the foreground' ($fg -match "^PecoFence\.Fence 'SM'") "in front: $fg"
  $sel = Sel 'SM'
  Check 'the icon is selected' ($sel -match 'selected=1\b') $sel
  $ok = Rename $to
  Check 'F2, a name and Enter rename the icon' $ok "in front at F2: $fg; $to.txt on the desktop: $ok"
  Check 'every fence is a no-activate window again' (AllNoAct) (NoAct)
}

Case 'setup'
CloseWindows
foreach ($i in 1..8) { DeskFile "sm-0$i.txt" | Out-Null }
PfStart -Script (DumpScript 250 25)
Start-Sleep -Seconds 2
ClearFences | Out-Null
# Both fences left of the Start menu and of Search, which opens 775 px wide from x 648 on.
Pf fence create --title SM --rect '90,100,380,330' | Out-Null
Pf fence create --title SM2 --rect '90,470,380,300' | Out-Null
$paths = @(Get-ChildItem $PfDesk -Filter 'sm-0*.txt' | ForEach-Object { $_.FullName })
Pf item move @paths --to SM | Out-Null
Pf fence set --all sort name | Out-Null
Start-Sleep -Seconds 1
Calm
$tank = [G]::FindWindowW('StartAndCortanaFocusHoldingTank', [NullString]::Value)
Log "bands: the window that holds the keyboard while Start loads $([Sm]::Band($tank)), the taskbar $([Sm]::Band([G]::FindWindowW('Shell_TrayWnd', [NullString]::Value))), the desktop $([Sm]::Band([G]::FindWindowW('Progman', [NullString]::Value)))"
Check 'two fences with eight icons, all no-activate windows, the desktop in front' ((AllNoAct) -and (Fg) -match '^(Progman|WorkerW)' -and @(PfJson item list --fence SM).Count -eq 8) "$(NoAct); in front: $(Fg)"

if ($Part -match 'A') {
  Case 'A the Start menu in front, a click on an icon'
  ClickCase 'start' 'sm-01' 'zza1'
  Case 'A Search in front, a click on an icon'
  ClickCase 'search' 'sm-02' 'zza2'
  Case 'A Quick settings in front, a click on an icon'
  ClickCase 'quick' 'sm-03' 'zza3'
  Case 'A the notification center in front, a click on an icon'
  ClickCase 'notifications' 'sm-04' 'zza4'
}

if ($Part -match 'B') {
  Case 'B the pointer at rest on the icon, the Start menu by its key, a press without a move'
  Calm
  $p = Pt 'sm-05'
  [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 700
  $open = Fly 'start'
  MDown; Nap 60; MUp; Start-Sleep -Milliseconds 900
  $fg = Fg
  Check 'the press closes the Start menu and the fence has the foreground' (-not (FlyShown) -and $fg -match "^PecoFence\.Fence 'SM'") "open: $open; in front: $fg"
  $ok = Rename 'zzb1'
  Check 'F2, a name and Enter rename the icon' $ok "zzb1.txt on the desktop: $ok"

  Case 'B the Start menu in front, a click on the empty plate'
  Calm
  $count = @(PfJson item list --fence SM).Count
  $r = (FenceGet 'SM').windowRect
  $open = Fly 'start'
  [G]::Click($r.x + 200, $r.y + $r.h - 20); Start-Sleep -Milliseconds 900
  $fg = Fg
  Check 'the click closes the Start menu and the fence has the foreground' (-not (FlyShown) -and $fg -match "^PecoFence\.Fence 'SM'") "open: $open; in front: $fg"
  if ($fg -match $FenceRe) { Chord 0x11 0x41; Start-Sleep -Milliseconds 700 }
  $sel = Sel 'SM'
  Check 'Ctrl+A then selects every icon of the fence' ($sel -match "selected=$count\b") "$sel of $count"

  Case 'B the Start menu in front, the right button on an icon'
  Calm
  $p = Pt 'sm-06'
  $open = Fly 'start'
  [G]::RClick($p[0], $p[1])
  $m = MenuWin 6
  Start-Sleep -Milliseconds 500
  $fg = Fg
  Shot 'B-right-button'
  Check 'the icon menu opens' ($m -ne [IntPtr]::Zero) "menu window $m"
  Check 'and the Start menu is closed, the fence in front' (-not (FlyShown) -and $fg -match "^PecoFence\.Fence 'SM'") "open: $open; in front: $fg"
  CloseMenus

  Case 'B the Start menu in front, a slow double-click on an icon'
  Calm
  $p = Pt 'sm-06'
  $open = Fly 'start'
  # The second click comes 0.38 s after the first, inside Windows' double-click time (0.5 s).
  # With Windows' animations on (the default on a PC; a Remote Desktop session starts with
  # them off) the Start menu closes with an animation, and meanwhile its window takes every
  # click on the screen (measured: from 0.08 to 0.3 s after the click that closed it, over
  # any program's window and over Windows' own desktop too), so the second click of a fast
  # double-click never reaches the window under the pointer: 15 of 16 double-clicks 0.1 to
  # 0.25 s apart opened nothing with the animations on, 49 of 49 opened the file with them
  # off. Windows' doing, not checked here.
  [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 350
  MDown; Nap 30; MUp
  $note = ''
  for ($i = 0; $i -lt 40 -and $note -notmatch 'sm-06'; $i++) { Start-Sleep -Milliseconds 200; $note = NotepadTitles }
  Start-Sleep -Milliseconds 800
  $fg = Fg
  Check 'the file opens' ($note -match 'sm-06') "Notepad windows: $note; double-click time $([Windows.Forms.SystemInformation]::DoubleClickTime) ms"
  Check 'and the Start menu is closed, Notepad in front' (-not (FlyShown) -and $fg -match '^Notepad') "open: $open; in front: $fg"
  CloseWindows

  Case 'B the Start menu in front, a Peek by its keys, a click on an icon'
  Calm
  $p = Pt 'sm-06'
  $open = Fly 'start'
  PeekKey; Start-Sleep -Milliseconds 1500
  $dim = @([W]::Tops('PecoFence.PeekDimmer')).Count
  $fg0 = Fg
  [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 900
  $fg = Fg
  Shot 'B-peek-after-click'
  Check 'the Peek is on' ($dim -gt 0) "dimmer windows: $dim; in front after the keys: $fg0"
  Check 'the click closes the Start menu and PecoFence has the keyboard' (-not (FlyShown) -and $fg -match '^PecoFence\.') "open: $open; in front: $fg"
  $ok = Rename 'zzb2' '^PecoFence\.'
  Check 'F2, a name and Enter rename the icon' $ok "zzb2.txt on the desktop: $ok"
  foreach ($k in 1, 2) { if (@([W]::Tops('PecoFence.PeekDimmer')).Count) { [G]::Press(0x1B); Start-Sleep -Milliseconds 900 } }
  Check 'Esc ends the Peek, every fence a no-activate window again' (@([W]::Tops('PecoFence.PeekDimmer')).Count -eq 0 -and (AllNoAct)) "dimmer windows: $(@([W]::Tops('PecoFence.PeekDimmer')).Count); $(NoAct)"

  Case 'B the Start menu in front, an icon dragged to another fence'
  Calm
  $p = Pt 'sm-07'
  $t = (FenceGet 'SM2').windowRect
  $open = Fly 'start'
  DragTo $p[0] $p[1] ($t.x + 150) ($t.y + 200)
  $in = WaitItemFence 'sm-07.txt' 'SM2' 6
  $fg = Fg
  Check 'the icon is in the other fence' ($in -eq 'SM2') "sm-07.txt is in: $in"
  Check 'and the Start menu is closed, a fence in front' (-not (FlyShown) -and $fg -match $FenceRe) "open: $open; in front: $fg"

  Case 'B the Start menu in front, the title dragged'
  Calm
  [G]::SystemParametersInfoW(0x25, 1, [NullString]::Value, 3) | Out-Null
  $r0 = (FenceGet 'SM').windowRect
  $open = Fly 'start'
  DragTo ($r0.x + 200) ($r0.y + 14) ($r0.x + 200) ($r0.y + 14 - 70)
  $r1 = (FenceGet 'SM').windowRect
  $fg = Fg
  Check 'the fence moves with the pointer' ($r0.y - $r1.y -ge 40) "top $($r0.y) -> $($r1.y)"
  Check 'and the Start menu is closed, the fence in front' (-not (FlyShown) -and $fg -match "^PecoFence\.Fence 'SM'") "open: $open; in front: $fg"
  Check 'every fence is a no-activate window again' (AllNoAct) (NoAct)

  Case 'B the Start menu in front, the strip just outside the left edge dragged'
  Calm
  $r0 = (FenceGet 'SM').windowRect
  $open = Fly 'start'
  # The pointer comes onto the strip (2 px outside the edge) and drags it 50 px to the right.
  [G]::MoveTo($r0.x - 12, $r0.y + 200); Start-Sleep -Milliseconds 200
  DragTo ($r0.x - 2) ($r0.y + 200) ($r0.x + 48) ($r0.y + 200)
  $r1 = (FenceGet 'SM').windowRect
  $fg = Fg
  Check 'the fence gets narrower' ($r0.w - $r1.w -ge 30) "width $($r0.w) -> $($r1.w)"
  Check 'and the Start menu is closed, the fence in front' (-not (FlyShown) -and $fg -match "^PecoFence\.Fence 'SM'") "open: $open; in front: $fg"
  Start-Sleep -Milliseconds 600
  $grab = @([W]::Tops('PecoFence.GrabEdge'))
  Check 'every fence and every frame outside the edges is a no-activate window again' ((AllNoAct) -and @($grab | Where-Object { -not [Sm]::NoActivate($_) }).Count -eq 0) "$(NoAct); frames: $($grab.Count)"
}

if ($Part -match 'C') {
  Case 'C Notepad in front, a click on an icon'
  Calm
  $r = (FenceGet 'SM').windowRect
  # Notepad lies over the lower right corner of the fence.
  $np = OpenNote 'sm-note' ($r.x + 180) ($r.y + $r.h - 80) 260 300
  NoteClick $np
  $o0 = Order; $fg0 = Fg
  Check 'Notepad is in front and above the fences' ($fg0 -match '^Notepad' -and (AppAbove $o0)) "in front: $fg0; order: $o0"
  $p = Pt 'sm-08'
  [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 900
  $fg = Fg
  $o1 = Order
  Check 'the click gives the fence the foreground' ($fg -match "^PecoFence\.Fence 'SM'") "in front: $fg"
  Check 'Notepad stays above the fences' (AppAbove $o1) "before: $o0; after: $o1"
  $ok = Rename 'zzc1'
  Check 'F2, a name and Enter rename the icon' $ok "zzc1.txt on the desktop: $ok"

  Case 'C Notepad in front, the Start menu, a click on an icon'
  NoteClick $np
  $p = Pt 'zzc1'
  $open = Fly 'start'
  [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 900
  $o2 = Order
  Check 'the fences and Notepad stand as after the click without the Start menu' ($o2 -eq $o1) "without: $o1; with: $o2; in front: $(Fg)"
  Calm

  Case 'C Notepad in front, the Start menu closed by Esc'
  NoteClick $np
  $o0 = Order
  $p = Pt 'zzc1'
  $open = Fly 'start'
  # The pointer comes onto the fence while the Start menu is open and rests there.
  [G]::MoveTo($p[0] - 30, $p[1]); Start-Sleep -Milliseconds 200; [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 500
  [G]::Press(0x1B); Start-Sleep -Milliseconds 1300
  $fg = Fg; $o1 = Order
  Check 'Notepad is in front again' (-not (FlyShown) -and $fg -match '^Notepad') "open: $open; in front: $fg"
  Check 'the fences and Notepad stand as before' ($o1 -eq $o0) "before: $o0; after: $o1"
  Check 'every fence is a no-activate window again' (AllNoAct) (NoAct)

  Case 'C a fence in front, the Start menu closed by Esc'
  Calm
  $p = Pt 'zzc1'
  [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 700
  $fg0 = Fg; $o0 = Order
  $open = Fly 'start'
  [G]::Press(0x1B); Start-Sleep -Milliseconds 1300
  $fg = Fg; $o1 = Order
  Check 'the fence is in front again and its icon still selected' (-not (FlyShown) -and $fg -eq $fg0 -and (Sel 'SM') -match 'selected=1\b') "before: $fg0; open: $open; after: $fg; $(Sel 'SM')"
  Check 'the fences and Notepad stand as before' ($o1 -eq $o0) "before: $o0; after: $o1"
  Check 'every fence is a no-activate window again' (AllNoAct) (NoAct)

  Case 'C the desktop in front, the Start menu closed by the Windows key'
  Calm
  $fg0 = Fg; $o0 = Order
  $open = Fly 'start'
  [G]::Press(0x5B); Start-Sleep -Milliseconds 1300
  $fg = Fg; $o1 = Order
  Check 'the desktop is in front again' (-not (FlyShown) -and $fg -eq $fg0) "before: $fg0; open: $open; after: $fg"
  Check 'the fences and Notepad stand as before' ($o1 -eq $o0) "before: $o0; after: $o1"
  Check 'every fence is a no-activate window again' (AllNoAct) (NoAct)

  Case 'C the Start menu closed by a click on the desktop'
  $open = Fly 'start'
  $d = DeskClick 760 700
  Start-Sleep -Milliseconds 600
  $fg = Fg; $o1 = Order
  Check 'the desktop is in front' (-not (FlyShown) -and $fg -match '^(Progman|WorkerW)') "open: $open; in front: $fg"
  Check 'the fences and Notepad stand as before' ($o1 -eq $o0) "before: $o0; after: $o1"
  Check 'every fence is a no-activate window again' (AllNoAct) (NoAct)

  Case 'C the Start menu closed by a click on Notepad'
  $open = Fly 'start'
  NoteClick $np
  Start-Sleep -Milliseconds 600
  $fg = Fg; $o1 = Order
  Check 'Notepad is in front and above the fences' (-not (FlyShown) -and $fg -match '^Notepad' -and (AppAbove $o1)) "open: $open; in front: $fg; order: $o1"
  Check 'every fence is a no-activate window again' (AllNoAct) (NoAct)
  CloseWindows
}

Case 'end'
Calm
$lines = @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'take a press as ordinary windows|no-activate style follows' })
Log "log lines about the fences' no-activate style: $($lines.Count)"
Check 'PecoFence is still running, every fence a no-activate window' ((PfAlive) -and (AllNoAct)) (NoAct)
