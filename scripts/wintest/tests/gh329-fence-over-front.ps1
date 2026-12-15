# GitHub #329 ("切换窗口后栅栏被放到普通窗口前面": after a switch between windows the fences
# stood in front of the window; not reproduced, and the log of that state had no line that says
# why). A fence that stands above the window in front where both are on screen, with no Peek, no
# show desktop and no hover that brought it there, is named in the log by the second anchor check
# that finds it for the same window, with what the anchor sees, and once more when it is over.
# The anchor's own short ways through that state write nothing.
#   A  a stand-in for a window the anchor does not count (it cloaks itself, so nothing of it is
#      on screen and the fences stay where they are) has the keyboard and is put under the
#      fences: the line comes with front_cloaked=true and the count of the fences that lie over it;
#      when the window closes, the line that says how long it lasted
#   B  an ordinary window put under the fences is above them again at the next check: no line
#   C  Alt+Tab between two windows, Win+D and Win+D again: no line
#   D  a folder window of File Explorer in front and kept under the fences from outside (GitHub
#      #273: "a folder opens a window that may appear behind the fences"): the line names it too,
#      though it is a window of the desktop's own process
Add-Type @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class Z329 {
  delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc f, IntPtr l);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr window, IntPtr after, int x, int y, int width, int height, uint flags);
  [DllImport("user32.dll")] static extern IntPtr GetShellWindow();
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  // Is w a window of the process that has the desktop (Explorer's own)?
  public static bool OfTheDesktopsProcess(IntPtr w) {
    uint a, b; GetWindowThreadProcessId(w, out a); GetWindowThreadProcessId(GetShellWindow(), out b);
    return a != 0 && a == b;
  }
  // How many visible fences stand above window w in the z-order; -1 when w is not there.
  public static int FencesAbove(IntPtr w) {
    int n = 0; bool found = false;
    EnumProc cb = (h, l) => {
      if (h == w) { found = true; return false; }
      var s = new StringBuilder(64); GetClassNameW(h, s, 64);
      if (IsWindowVisible(h) && s.ToString() == "PecoFence.Fence") n++;
      return true;
    };
    EnumWindows(cb, IntPtr.Zero); GC.KeepAlive(cb);
    return found ? n : -1;
  }
}
'@
function OverLines() { return @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'a fence stands above the window in front' }) }
function EndLines() { return @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'no fence stands above the window in front any more' }) }
# The window directly under the lowest fence: w goes there without a change of the window in front.
function PutUnderFences($w) {
  $lowest = @([W]::Tops('PecoFence.Fence'))[-1]
  return [Z329]::SetWindowPos($w, $lowest, 0, 0, 0, 0, 0x13)
}
function NewNotepad() {
  $before = @([W]::Tops('Notepad'))
  Start-Process notepad.exe
  for ($i = 0; $i -lt 40 -and @([W]::Tops('Notepad')).Count -le $before.Count; $i++) { Start-Sleep -Milliseconds 200 }
  Start-Sleep -Milliseconds 600
  return @([W]::Tops('Notepad') | Where-Object { $before -notcontains $_ })[0]
}

Case 'setup'
CloseWindows
PfStart
Start-Sleep -Seconds 4
ClearFences | Out-Null
Pf fence create --title One --rect '200,200,320,240' | Out-Null
Pf fence create --title Two --rect '700,300,320,240' | Out-Null
Start-Sleep -Milliseconds 1500
ParkMouse 1200 820
Check 'setup: this build writes no line while nothing stands under a fence' ((OverLines).Count -eq 0) "lines $((OverLines).Count)"

Case 'A a window the anchor does not count, in front and under the fences'
Set-Content "$PfRun\gh329cloak.ps1" -Encoding ASCII -Value @'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -Namespace N -Name D -MemberDefinition '[DllImport("dwmapi.dll")] public static extern int DwmSetWindowAttribute(IntPtr h, int a, ref int v, int s);'
$f = New-Object Windows.Forms.Form
$f.Text = 'GH329Cloak'; $f.StartPosition = 'Manual'; $f.Bounds = New-Object Drawing.Rectangle(100, 100, 1200, 640)
$f.BackColor = [Drawing.Color]::SteelBlue
$t = New-Object Windows.Forms.Timer; $t.Interval = 100; $n = 0
$t.Add_Tick({
  $script:n++
  if (Test-Path C:\pf\run\gh329cloak.go) {
    Remove-Item C:\pf\run\gh329cloak.go -Force
    $on = 1
    $hr = [N.D]::DwmSetWindowAttribute($f.Handle, 13, [ref]$on, 4)
    Set-Content C:\pf\run\gh329cloak.done -Value "hr $hr"
  }
  if ((Test-Path C:\pf\run\gh329cloak.stop) -or $script:n -gt 3000) { $t.Stop(); $f.Close() }
})
$t.Start()
[Windows.Forms.Application]::Run($f)
'@
Start-Process powershell.exe -WindowStyle Hidden -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-WindowStyle', 'Hidden', '-File', "$PfRun\gh329cloak.ps1"
$cw = [IntPtr]::Zero
for ($i = 0; $i -lt 60 -and $cw -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 200; $cw = [G]::FindWindowW([NullString]::Value, 'GH329Cloak') }
Start-Sleep -Milliseconds 600
[G]::Click(1150, 110); Start-Sleep -Milliseconds 600
$front = ([G]::GetForegroundWindow() -eq $cw)
Set-Content "$PfRun\gh329cloak.go" -Value go
for ($i = 0; $i -lt 30 -and -not (Test-Path "$PfRun\gh329cloak.done"); $i++) { Start-Sleep -Milliseconds 100 }
$put = PutUnderFences $cw
Start-Sleep -Milliseconds 300
$all = @([W]::Tops('PecoFence.Fence')).Count
Check 'A: the stand-in has the keyboard, is cloaked and stands under every fence' ($front -and $put -and ([G]::GetForegroundWindow() -eq $cw) -and $all -ge 2 -and [Z329]::FencesAbove($cw) -eq $all) "in front before=$front, put=$put, in front now=$([G]::GetForegroundWindow() -eq $cw), cloak: $(Get-Content "$PfRun\gh329cloak.done" -ErrorAction SilentlyContinue), fences above it $([Z329]::FencesAbove($cw)) of $all"
for ($i = 0; $i -lt 60 -and (OverLines).Count -eq 0; $i++) { Start-Sleep -Milliseconds 100 }
$line = "$(@(OverLines)[-1])"
Log "line: $line"
Check 'A: the log says that a fence stands above the window in front' ((OverLines).Count -eq 1) "lines $((OverLines).Count)"
Check 'A: the line has the window''s class, that it is cloaked and both fences' ($line -match 'class=WindowsForms10' -and $line -match 'front_cloaked=true' -and $line -match 'fences_above=2' -and $line -match 'desktop_above_front=false') $line
Start-Sleep -Milliseconds 2500
Check 'A: the line is written once while it lasts' ((OverLines).Count -eq 1 -and (EndLines).Count -eq 0) "lines $((OverLines).Count), end lines $((EndLines).Count)"
Check 'A: the fences stayed where they were' ([Z329]::FencesAbove($cw) -eq $all) "fences above the stand-in $([Z329]::FencesAbove($cw))"
Set-Content "$PfRun\gh329cloak.stop" -Value stop
for ($i = 0; $i -lt 60 -and (EndLines).Count -eq 0; $i++) { Start-Sleep -Milliseconds 100 }
$end = "$(@(EndLines)[-1])"
$ms = -1; if ($end -match 'lasted_ms=(\d+)') { $ms = [int]$Matches[1] }
Check 'A: when the window is gone the log says how long it lasted' ((EndLines).Count -eq 1 -and $ms -ge 2500) "end lines $((EndLines).Count), lasted_ms=$ms"

Case 'B an ordinary window put under the fences'
$np = NewNotepad
[L]::MoveWindow($np, 100, 100, 1200, 640, $true) | Out-Null
[G]::Click(1150, 110); Start-Sleep -Milliseconds 600
$lines0 = (OverLines).Count
$put = PutUnderFences $np
$under = [Z329]::FencesAbove($np)
for ($i = 0; $i -lt 40 -and [Z329]::FencesAbove($np) -ne 0; $i++) { Start-Sleep -Milliseconds 100 }
Check 'B: the window stood under the fences and is above them again within 4 s' ($put -and $under -eq $all -and [Z329]::FencesAbove($np) -eq 0) "put=$put, fences above it then $under, now $([Z329]::FencesAbove($np))"
Start-Sleep -Milliseconds 2500
Check 'B: no line for a state the next check ended' ((OverLines).Count -eq $lines0) "lines $((OverLines).Count - $lines0)"

Case 'C switches between windows and show desktop'
$np2 = NewNotepad
[L]::MoveWindow($np2, 300, 150, 900, 600, $true) | Out-Null
foreach ($k in 1..4) { [G]::KeyDown(0x12); Start-Sleep -Milliseconds 60; [G]::Press(0x09); Start-Sleep -Milliseconds 300; [G]::KeyUp(0x12); Start-Sleep -Milliseconds 900 }
Chord 0x5B 0x44; Start-Sleep -Milliseconds 1600
Chord 0x5B 0x44; Start-Sleep -Milliseconds 1600
[G]::KeyDown(0x12); Start-Sleep -Milliseconds 60; [G]::Press(0x09); Start-Sleep -Milliseconds 300; [G]::KeyUp(0x12)
Start-Sleep -Milliseconds 3000
Check 'C: no line after Alt+Tab, Win+D and Win+D again' ((OverLines).Count -eq $lines0) "lines $((OverLines).Count - $lines0); fences above the windows: $([Z329]::FencesAbove($np)), $([Z329]::FencesAbove($np2))"
Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force

Case 'D a folder window in front, kept under the fences'
$dir = "$PfRun\gh273-folder"; New-Item -ItemType Directory -Force $dir | Out-Null
$had = @([W]::Tops('CabinetWClass'))
# Opened as a fence opens a folder, by the shell: the window is one of the desktop's own process
# (explorer.exe started with a path makes its window in a second process).
(New-Object -ComObject Shell.Application).Open($dir)
$fw = [IntPtr]::Zero
for ($i = 0; $i -lt 100 -and $fw -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 200; $fw = @([W]::Tops('CabinetWClass') | Where-Object { $had -notcontains $_ })[0]; if (-not $fw) { $fw = [IntPtr]::Zero } }
Start-Sleep -Milliseconds 1500
[L]::MoveWindow($fw, 100, 100, 1200, 640, $true) | Out-Null
[G]::Click(1000, 112); Start-Sleep -Milliseconds 800
$front = ([G]::GetForegroundWindow() -eq $fw)
$lines0 = (OverLines).Count; $ends0 = (EndLines).Count
# The anchor puts the fences under the window in front at its next check (part B), so the state
# is kept from outside: the window goes back under the fences every 30 ms until the line comes.
# To the bottom of the ordinary windows, which is above the desktop and under the fences: a
# folder window did not move when it was asked to stand right under the lowest fence (Server
# 2025, the call returned true), as Notepad's does in part B.
$puts = 0; $under = 0; $until = (Get-Date).AddSeconds(12)
while ((Get-Date) -lt $until) {
  if ([Z329]::SetWindowPos($fw, [IntPtr]1, 0, 0, 0, 0, 0x13)) { $puts++ }
  $under = [Math]::Max($under, [Z329]::FencesAbove($fw))
  Start-Sleep -Milliseconds 30
  if ($puts % 10 -eq 0 -and (OverLines).Count -gt $lines0) { break }
}
$line = "$(@(OverLines)[-1])"
Log "line: $line"
Check 'D: the folder window is one of the desktop''s own process and in front' ($front -and [Z329]::OfTheDesktopsProcess($fw)) "in front=$front, of the desktop's process=$([Z329]::OfTheDesktopsProcess($fw))"
Check 'D: a folder window in front under the fences is named by the log' ((OverLines).Count -eq $lines0 + 1 -and $line -match 'class=CabinetWClass' -and $line -match 'fences_above=2') "puts=$puts, fences above it then $under, new lines $((OverLines).Count - $lines0): $line"
for ($i = 0; $i -lt 60 -and (EndLines).Count -eq $ends0; $i++) { Start-Sleep -Milliseconds 100 }
Check 'D: left alone, the window is above the fences again and the log says how long it lasted' ((EndLines).Count -eq $ends0 + 1 -and [Z329]::FencesAbove($fw) -eq 0) "end lines $((EndLines).Count - $ends0), fences above it $([Z329]::FencesAbove($fw))"
CloseWindows
PfQuit
