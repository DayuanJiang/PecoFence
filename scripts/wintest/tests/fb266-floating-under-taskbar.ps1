# Feedback #266: with showDesktop = keepVisible the fences float in the always-on-top band while Windows shows the
# desktop (Win+D, the corner of the taskbar, three fingers down on a touchpad, which is the shell's
# ToggleDesktop). They went to the top of
# that band, over the taskbar: where the taskbar hides itself the work area is the whole screen, a
# fence may reach the bottom edge, and the taskbar came up UNDER it. They also lay over any window
# another program keeps always on top. They now go to the bottom of the band, under the taskbar and
# every other always-on-top window, as before the desktop was raised.
#   A  the taskbar hides itself, a fence down to the bottom edge; Win+D and the corner: the fence
#      shows over the raised desktop, the taskbar comes up over the fence, the log says what the
#      fences float under
#   B  another program's always-on-top window over a fence stays over it after Win+D
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class Fb266 {
  [StructLayout(LayoutKind.Sequential)] struct RECT { public int L, T, R, B; }
  [StructLayout(LayoutKind.Sequential)] struct APPBARDATA { public int cbSize; public IntPtr hWnd; public uint uCallbackMessage; public uint uEdge; public RECT rc; public IntPtr lParam; }
  [DllImport("shell32.dll")] static extern IntPtr SHAppBarMessage(uint msg, ref APPBARDATA d);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindowW(string c, string t);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
  // The taskbar's state (1 = it hides itself); set >= 0 sets it first.
  public static int Bar(int set) {
    var d = new APPBARDATA(); d.cbSize = Marshal.SizeOf(typeof(APPBARDATA)); d.hWnd = FindWindowW("Shell_TrayWnd", null);
    if (set >= 0) { d.lParam = (IntPtr)set; SHAppBarMessage(10, ref d); System.Threading.Thread.Sleep(300); }
    return (int)SHAppBarMessage(4, ref d);
  }
  public static int TrayTop() { RECT r; GetWindowRect(FindWindowW("Shell_TrayWnd", null), out r); return r.T; }
}
'@
$b = [Windows.Forms.Screen]::PrimaryScreen.Bounds
function Fb266Lines() { return @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'show desktop: the fences float under the other always-on-top windows' }).Count }
# The pointer on the bottom edge brings a taskbar that hides itself up; the class of the window at the point.
function Fb266BarUp($x, $y) {
  [G]::MoveTo($x + 400, $b.Height - 1)
  for ($i = 0; $i -lt 30 -and [Fb266]::TrayTop() -ge $b.Height - 4; $i++) { Start-Sleep -Milliseconds 100 }
  Start-Sleep -Milliseconds 600
  return [W]::RootClassAt($x, $y)
}
function Fb266ShowDesktop($way) {
  if ($way -eq 'Win+D') { Chord 0x5B 0x44 } elseif ($way -eq 'the shell command') {
    # What three fingers down on a touchpad ask of the shell (the report's way): the same toggle as Win+D.
    (New-Object -ComObject Shell.Application).ToggleDesktop()
  } else {
    [G]::MoveTo($b.Width - 300, $b.Height - 1); Start-Sleep -Milliseconds 1200
    [G]::Click($b.Width - 3, $b.Height - 8)
  }
  Start-Sleep -Milliseconds 1500
}

Case 'A the taskbar hides itself'
$bar0 = [Fb266]::Bar(-1)
$null = [Fb266]::Bar(1)
Start-Sleep -Seconds 2
PfStart
Start-Sleep -Seconds 4
Pf fence create --title Low --rect "300,$($b.Height - 320),320,320" | Out-Null
Start-Sleep -Seconds 2
$low = (FenceGet Low).windowRect
Check 'the fence reaches the bottom edge of the screen' ($low.y + $low.h -eq $b.Height) "fence $($low.x),$($low.y),$($low.w),$($low.h) screen $($b.Width)x$($b.Height) work $([Windows.Forms.Screen]::PrimaryScreen.WorkingArea)"
Start-Process notepad.exe
Start-Sleep -Seconds 2
$px = $low.x + 160; $py = $b.Height - 20
foreach ($way in 'Win+D', 'the corner', 'the shell command') {
  $at = Fb266BarUp $px $py
  Check "$($way): before, the taskbar comes up over the fence" ($at -eq 'Shell_TrayWnd') "at $px,$($py): $at"
  [G]::MoveTo(800, 300); Start-Sleep -Milliseconds 1500
  $lines0 = Fb266Lines
  Fb266ShowDesktop $way
  [G]::MoveTo(800, 300); Start-Sleep -Milliseconds 1500
  $at = [W]::RootClassAt($px, $low.y + 60)
  Check "$($way): the fence shows over the raised desktop" ($at -eq 'PecoFence.Fence' -and (Fg) -match '^(Progman|WorkerW)') "at $px,$($low.y + 60): $at; in front: $(Fg)"
  $at = Fb266BarUp $px $py
  Check "$($way): the taskbar comes up over the floating fence" ($at -eq 'Shell_TrayWnd') "at $px,$($py): $at"
  Shot "A-$($way -replace '\W', '')-desktop-shown-taskbar-up"
  Check "$($way): the log says what the fences float under" ((Fb266Lines) - $lines0 -eq 1) "lines $((Fb266Lines) - $lines0)"
  [G]::MoveTo(800, 300); Start-Sleep -Milliseconds 1500
  Fb266ShowDesktop $way
  [G]::MoveTo(800, 300); Start-Sleep -Milliseconds 1200
  $at = Fb266BarUp $px $py
  Check "$($way): back, the taskbar comes up over the fence" ($at -eq 'Shell_TrayWnd') "at $px,$($py): $at"
  [G]::MoveTo(800, 300); Start-Sleep -Milliseconds 1200
}
Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force
PfQuit
Check 'the taskbar is as it was' ([Fb266]::Bar($bar0) -eq $bar0) "state $([Fb266]::Bar(-1)) before $bar0"
Start-Sleep -Seconds 2

Case 'B another program''s always-on-top window over a fence'
# An always-on-top tool window of another process, 200 x 120, in the middle of the fence.
Set-Content "$PfRun\pftop.ps1" -Encoding ASCII -Value @'
param([int]$X, [int]$Y)
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$f = New-Object Windows.Forms.Form
$f.Text = 'PFTop'; $f.StartPosition = 'Manual'; $f.Bounds = New-Object Drawing.Rectangle($X, $Y, 200, 120)
$f.BackColor = [Drawing.Color]::DarkOrange; $f.TopMost = $true
$f.FormBorderStyle = 'FixedToolWindow'; $f.ShowInTaskbar = $false
$t = New-Object Windows.Forms.Timer; $t.Interval = 200; $n = 0
$t.Add_Tick({ $script:n++; if ((Test-Path C:\pf\run\pftop.stop) -or $script:n -gt 600) { $t.Stop(); $f.Close() } })
$t.Start()
[Windows.Forms.Application]::Run($f)
'@
PfStart
Start-Sleep -Seconds 4
$low = (FenceGet Low).windowRect
$tx = $low.x + 60; $ty = $low.y + 80
Start-Process powershell.exe -WindowStyle Hidden -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-WindowStyle', 'Hidden', '-File', "$PfRun\pftop.ps1", '-X', $tx, '-Y', $ty
$top = [IntPtr]::Zero
for ($i = 0; $i -lt 100; $i++) { $top = [G]::FindWindowW([NullString]::Value, 'PFTop'); if ($top -ne [IntPtr]::Zero -and [G]::IsWindowVisible($top)) { break }; Start-Sleep -Milliseconds 100 }
$cls = [L]::Cls($top)
Start-Process notepad.exe
Start-Sleep -Seconds 2
[G]::MoveTo(800, 300); Start-Sleep -Milliseconds 500
$qx = $tx + 100; $qy = $ty + 80
$at = [W]::RootClassAt($qx, $qy)
Check 'before, the always-on-top window is over the fence' ($top -ne [IntPtr]::Zero -and $at -eq $cls) "at $qx,$($qy): $at; the window: $cls"
Chord 0x5B 0x44
Start-Sleep -Milliseconds 1500
$at = [W]::RootClassAt($low.x + 290, $low.y + 280)
Check 'Win+D: the fence shows over the raised desktop' ($at -eq 'PecoFence.Fence' -and (Fg) -match '^(Progman|WorkerW)') "at $($low.x + 290),$($low.y + 280): $at; in front: $(Fg)"
$at = [W]::RootClassAt($qx, $qy)
Check 'Win+D: the always-on-top window is still over the fence' ($at -eq $cls) "at $qx,$($qy): $at; the window: $cls"
Shot 'B-desktop-shown'
# Win+D again ends show desktop: left on, the desktop stays raised for the next job on the box.
Chord 0x5B 0x44
Start-Sleep -Milliseconds 1500
Set-Content "$PfRun\pftop.stop" 1
Start-Sleep -Milliseconds 800
Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force
