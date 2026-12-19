# Feedback #347: "the wheel scrolls a fence only after a click on that fence". Which window gets
# the wheel is Windows' choice (设置 › 蓝牙和其他设备 › 鼠标 › 当我悬停在非活动窗口上方时对其进行滚动,
# SPI_SETMOUSEWHEELROUTING: 2 = the window under the pointer, Windows' default; 0 = the window with
# the keyboard; 1 = Windows 8's way: under the pointer for the programs Windows counts as "immersive",
# File Explorer among them, the window with the keyboard for every other program). A fence is a
# desktop program's window: it must scroll without a click exactly when another desktop program's
# window that is not in front does.
# The steps turn real wheel notches over a fence with more icons than fit, over a File Explorer
# window and over a Notepad that is not in front, for each of the three settings and with five
# windows in front (the desktop, another Notepad, another fence, the File Explorer window, the fence
# itself), and write the table shots\wheel.tsv. Measured 2026-12-20 on build 26100 with 0.5.6 and
# with this version, PecoFence a standard user and PecoFence and Explorer elevated (UAC off), the
# same in all four: with 2 all three scroll under the pointer; with 0 none scrolls before a click on
# it, and the wheel over a fence scrolls the fence that has the keyboard; with 1 File Explorer alone
# scrolls under the pointer. A touchpad's input cannot be injected (Windows makes pen and touch
# devices only: the last row says how it refused).
# The steps change Windows' wheel setting and put it back.
#   run.sh tests/fb347-wheel-routing.ps1      (release build, about 2 minutes)
trap { PfTrap $_; continue }
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class WhR {
  [DllImport("user32.dll", SetLastError=true)] static extern bool SystemParametersInfoW(uint action, uint param, ref uint value, uint flags);
  [DllImport("user32.dll", SetLastError=true)] static extern bool SystemParametersInfoW(uint action, uint param, IntPtr value, uint flags);
  [DllImport("user32.dll", SetLastError=true)] static extern IntPtr CreateSyntheticPointerDevice(int pointerType, uint maxCount, int mode);
  [DllImport("user32.dll")] static extern void DestroySyntheticPointerDevice(IntPtr device);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowExW(IntPtr parent, IntPtr after, string cls, string title);
  [DllImport("user32.dll")] public static extern IntPtr SendMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("kernel32.dll")] static extern IntPtr OpenProcess(uint access, bool inherit, int pid);
  [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
  [DllImport("user32.dll")] static extern bool IsImmersiveProcess(IntPtr process);
  // Whether Windows counts a process among its "immersive" ones (the Store app kind).
  public static string Immersive(int pid) { IntPtr h = OpenProcess(0x1000, false, pid); if (h == IntPtr.Zero) return "unreadable"; bool b = IsImmersiveProcess(h); CloseHandle(h); return b ? "yes" : "no"; }
  [StructLayout(LayoutKind.Sequential)] public struct GUI { public int cb, flags; public IntPtr active, focus, capture, menuOwner, moveSize, caret; public int l, t, r, b; }
  [DllImport("user32.dll")] static extern bool GetGUIThreadInfo(uint thread, ref GUI g);
  public static uint Get() { uint v = 99; SystemParametersInfoW(0x201C, 0, ref v, 0); return v; }
  // SPIF_UPDATEINIFILE | SPIF_SENDCHANGE: as the Settings app writes it.
  public static bool Set(uint v) { return SystemParametersInfoW(0x201D, 0, (IntPtr)v, 3); }
  // The window with the keyboard, whichever thread has it.
  public static IntPtr Focus() { var g = new GUI(); g.cb = Marshal.SizeOf(typeof(GUI)); return GetGUIThreadInfo(0, ref g) ? g.focus : IntPtr.Zero; }
  // A precision touchpad's input cannot be made by a program: Windows makes pen (3) and touch (2) devices only.
  public static string Touchpad() {
    IntPtr d = CreateSyntheticPointerDevice(5, 2, 1); int e = Marshal.GetLastWin32Error();
    if (d != IntPtr.Zero) { DestroySyntheticPointerDevice(d); return "made"; }
    return "refused, error " + e;
  }
}
'@
$routing0 = [WhR]::Get()
CloseWindows
$tab = [char]9
# Two folders with more files than their fences show.
foreach ($d in 'wheel-a', 'wheel-b') {
  New-Item -ItemType Directory -Force "$PfRun\$d" | Out-Null
  1..80 | ForEach-Object { [IO.File]::WriteAllText(("$PfRun\$d\{0:D3} file.txt" -f $_), 'x') }
}
New-Item -ItemType Directory -Force "$PfRun\wheel-x" | Out-Null
1..300 | ForEach-Object { [IO.File]::WriteAllText(("$PfRun\wheel-x\{0:D3} file.txt" -f $_), 'x') }
[IO.File]::WriteAllText("$PfRun\wheel-long.txt", ((1..600 | ForEach-Object { "line $_" }) -join "`r`n"))

PfStart -Script (DumpScript 250 14)
Start-Sleep -Seconds 3; CloseNotice | Out-Null; ClearFences | Out-Null
Pf fence create --portal "$PfRun\wheel-a" --title Wheel --rect '60,60,380,300' | Out-Null
Pf fence create --portal "$PfRun\wheel-b" --title Other --rect '60,420,380,300' | Out-Null
Start-Sleep -Seconds 4
$started = "$(PfWaitLog 'process started' 5)"
$elev = if ($started -match 'elevated=(\S+)') { $Matches[1] } else { '?' }
$fi = "$(PfWaitLog 'Windows sends the wheel to' 5)" -replace '^\S+\s+\S+\s+\S+\s+', ''

# A File Explorer window (300 files, so it scrolls), a Notepad with 600 lines below it (another
# desktop program's window that is not in front), and an empty Notepad that lies over the right edge
# of both (the program in front).
$had = @([W]::Tops('CabinetWClass'))
Start-Process explorer.exe "`"$PfRun\wheel-x`""
$ex = $null; for ($k = 0; $k -lt 40 -and -not $ex; $k++) { Start-Sleep -Milliseconds 300; $ex = @([W]::Tops('CabinetWClass') | Where-Object { $had -notcontains $_ }) | Select-Object -First 1 }
Start-Sleep -Seconds 2
[L]::MoveWindow($ex, 480, 40, 640, 420, $true) | Out-Null
function NewNotepad($arg) {
  $had = @(Get-Process notepad -ErrorAction SilentlyContinue | ForEach-Object { $_.Id })
  if ($arg) { Start-Process notepad.exe $arg } else { Start-Process notepad.exe }
  for ($k = 0; $k -lt 40; $k++) {
    Start-Sleep -Milliseconds 300
    foreach ($pr in @(Get-Process notepad -ErrorAction SilentlyContinue)) { if ($had -notcontains $pr.Id -and $pr.MainWindowHandle -ne [IntPtr]::Zero) { return $pr.MainWindowHandle } }
  }
  return [IntPtr]::Zero
}
$nb = NewNotepad "`"$PfRun\wheel-long.txt`""
[L]::MoveWindow($nb, 480, 470, 640, 370, $true) | Out-Null
$nbEdit = [WhR]::FindWindowExW($nb, [IntPtr]::Zero, 'Edit', [NullString]::Value)
$np = NewNotepad $null
[L]::MoveWindow($np, 1080, 40, 480, 800, $true) | Out-Null
Start-Sleep -Seconds 2
$immersive = "explorer.exe $([WhR]::Immersive((Get-Process explorer | Select-Object -First 1).Id)), notepad.exe $([WhR]::Immersive((Get-Process notepad | Select-Object -First 1).Id)), pecofence.exe $([WhR]::Immersive((Get-Process pecofence | Select-Object -First 1).Id))"

# The Explorer window's list: its place on screen and how far it is scrolled (UI Automation).
function ExList() {
  $root = [Windows.Automation.AutomationElement]::FromHandle($ex)
  $c = New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::ClassNameProperty, 'UIItemsView')
  return $root.FindFirst([Windows.Automation.TreeScope]::Descendants, $c)
}
function ExScroll() {
  $l = ExList; if (-not $l) { return -1 }
  $p = $null
  if ($l.TryGetCurrentPattern([Windows.Automation.ScrollPattern]::Pattern, [ref]$p)) { return [math]::Round($p.Current.VerticalScrollPercent, 2) }
  return -1
}
# The first line the background Notepad shows (EM_GETFIRSTVISIBLELINE).
function NScroll() { return [int64][WhR]::SendMessageW($nbEdit, 0xCE, [IntPtr]::Zero, [IntPtr]::Zero) }
function FScroll($t) { $d = DumpOf $t 4; if (-not $d) { return -1 }; return [double](DumpVal $d 'scroll') }
$lr = (ExList).Current.BoundingRectangle
# A point of the list that Notepad does not cover.
$exPt = @([int]($lr.X + [math]::Min($lr.Width, 1070 - $lr.X) / 2), [int]($lr.Y + $lr.Height / 2))
$fw = (FenceGet 'Wheel').windowRect; $fo = (FenceGet 'Other').windowRect
$fPt = @([int]($fw.x + $fw.w / 2), [int]($fw.y + $fw.h / 2))
$oPt = @([int]($fo.x + $fo.w / 2), [int]($fo.y + $fo.h / 2))
$nPt = @(780, 660)
Check 'setup: the fence, the other fence and the File Explorer window each hold more than they show' ((FScroll 'Wheel') -eq 0 -and (FScroll 'Other') -eq 0 -and (ExScroll) -eq 0 -and (NScroll) -eq 0 -and $nbEdit -ne [IntPtr]::Zero -and [W]::RootClassAt($nPt[0], $nPt[1]) -eq 'Notepad' -and [W]::RootClassAt($exPt[0], $exPt[1]) -eq 'CabinetWClass' -and [W]::RootClassAt($fPt[0], $fPt[1]) -eq 'PecoFence.Fence') "fence scroll $(FScroll 'Wheel'), other $(FScroll 'Other'), Explorer $(ExScroll) %, the Notepad behind line $(NScroll); immersive to Windows: $immersive; at the list's point $([W]::RootClassAt($exPt[0], $exPt[1])), at the fence's point $([W]::RootClassAt($fPt[0], $fPt[1])); PecoFence elevated=$elev; $fi"

# Two notches over a point; down, or up when the thing is already scrolled.
function Turn($pt, [bool]$up) {
  [G]::MoveTo($pt[0], $pt[1]); Start-Sleep -Milliseconds 250
  [CW]::Wheel($(if ($up) { 2 } else { -2 })); Start-Sleep -Milliseconds 900
}
# The other fence starts in its middle, so that a wheel message that reaches it moves it either way.
[G]::MoveTo($oPt[0], $oPt[1]); Start-Sleep -Milliseconds 250; [CW]::Wheel(-6); Start-Sleep -Milliseconds 1200
$script:Rows = @()
Add-Content "$PfShots\wheel.tsv" ("wheel setting$($tab)in front$($tab)window in front$($tab)window with the keyboard$($tab)fence scrolled$($tab)File Explorer scrolled$($tab)Notepad behind scrolled$($tab)other fence scrolled$($tab)fence px$($tab)Explorer %$($tab)Notepad line$($tab)other fence px") -Encoding UTF8
# One row of the table: the wheel over the fence, over the File Explorer window and over the Notepad
# behind; what each did, and whether the other fence moved at the turn over the fence.
function Probe($setting, $front) {
  $fg = Fg; $focus = [L]::Cls([WhR]::Focus())
  $f0 = FScroll 'Wheel'; $o0 = FScroll 'Other'; $e0 = ExScroll; $n0 = NScroll
  Turn $fPt ($f0 -gt 0)
  $f1 = FScroll 'Wheel'; $o1 = FScroll 'Other'
  Turn $exPt ($e0 -gt 0)
  $e1 = ExScroll
  Turn $nPt ($n0 -gt 0)
  $n1 = NScroll
  $row = [pscustomobject]@{ setting = $setting; front = $front; fg = $fg; focus = $focus; fence = ($f1 -ne $f0); explorer = ($e1 -ne $e0); notepad = ($n1 -ne $n0); other = ($o1 -ne $o0); f = "$f0 > $f1"; e = "$e0 > $e1"; n = "$n0 > $n1"; o = "$o0 > $o1" }
  $script:Rows += $row
  Add-Content "$PfShots\wheel.tsv" (@($row.setting, $row.front, $row.fg, $row.focus, $row.fence, $row.explorer, $row.notepad, $row.other, $row.f, $row.e, $row.n, $row.o) -join $tab) -Encoding UTF8
  Log "probe $setting | $front | fg $fg | focus $focus | fence $($row.fence) ($($row.f)) | explorer $($row.explorer) ($($row.e)) | notepad behind $($row.notepad) ($($row.n)) | other $($row.other) ($($row.o))"
  return $row
}
function Front($what) {
  switch ($what) {
    'the desktop' { DeskClick 1300 700 | Out-Null }
    'Notepad' { [G]::Click(1320, 400); Start-Sleep -Milliseconds 500 }
    'another fence' { [G]::Click($oPt[0], $oPt[1]); Start-Sleep -Milliseconds 500 }
    'the File Explorer window' { [G]::Click($exPt[0], $exPt[1] + 120); Start-Sleep -Milliseconds 500 }
    'the fence itself' { [G]::Click($fPt[0], $fPt[1]); Start-Sleep -Milliseconds 500 }
  }
}
$names = @{ 2 = 'the window under the pointer'; 0 = 'the window with the keyboard'; 1 = 'the window with the keyboard (desktop programs)' }
foreach ($s in 2, 0, 1) {
  Case "Windows sends the wheel to $($names[$s])"
  $set = [WhR]::Set($s); Start-Sleep -Milliseconds 700
  $r = @{}
  foreach ($front in 'the desktop', 'Notepad', 'another fence', 'the File Explorer window', 'the fence itself') { Front $front; $r[$front] = Probe $names[$s] $front }
  $fronts = @('the desktop', 'Notepad', 'another fence', 'the File Explorer window', 'the fence itself')
  $line = ($fronts | ForEach-Object { "$_ in front: fence $($r[$_].fence), Notepad behind $($r[$_].notepad), Explorer $($r[$_].explorer)" }) -join '; '
  # A fence is a desktop program's window: it gets the wheel without a click exactly when the
  # Notepad behind does (never in front in these rows, as the fence but for the last row).
  Check 'the fence scrolls without a click exactly when another desktop program''s window that is not in front does' ($set -and [WhR]::Get() -eq $s -and @($fronts[0..3] | Where-Object { $r[$_].fence -ne $r[$_].notepad }).Count -eq 0) $line
  Check 'after a click on it the fence scrolls' $r['the fence itself'].fence "fence $($r['the fence itself'].f)"
  if ($s -eq 2) {
    Check 'the wheel scrolls the fence under the pointer whatever is in front' (@($r.Values | Where-Object { -not $_.fence }).Count -eq 0) $line
    Check 'and a fence in front stays where it is while the wheel turns over another one' (-not $r['another fence'].other) "other fence $($r['another fence'].o)"
  } else {
    Check 'Windows hands the wheel to the window with the keyboard: no fence under the pointer scrolls before a click on it' (@($fronts[0..3] | Where-Object { $r[$_].fence }).Count -eq 0) $line
  }
}
[WhR]::Set($routing0) | Out-Null
Case 'the end'
Log "touchpad device: $([WhR]::Touchpad())"
Check 'Windows'' wheel setting is as it was' ([WhR]::Get() -eq $routing0) "now $([WhR]::Get()), was $routing0; a touchpad device for injected input: $([WhR]::Touchpad())"
[L]::PostMessageW($np, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
[L]::PostMessageW($nb, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
CloseWindows
PfQuit
