# 「收起时保持置顶」 (keepRolledAboveWindows, GitHub #393): a fence docked at the top and one docked at the
# left stay above another program's window while they are rolled up. Off (the default) they lie
# under it. On: the window keeps the keyboard, a hover opens them in front, a Peek and show desktop
# leave them where they were, a pinned window and the open panel at the top stay above them, and a program that fills the
# screen has it to itself within a few seconds, also when it does so without coming to the front
# first (F11). Opened with a double-click the fence stays until the window is clicked.
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class Rf {
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int w, int t, uint flags);
}
'@
$Fence = 'PecoFence.Fence'
function FWin($t) { return [G]::FindWindowW('PecoFence.Fence', $t) }
# ms until the window at the point is one of this class, -1 after 4 s.
function WaitAt($p, $cls) {
  $t0 = [Diagnostics.Stopwatch]::StartNew()
  while ($t0.ElapsedMilliseconds -lt 4000) { if ([W]::RootClassAt($p[0], $p[1]) -eq $cls) { return [int]$t0.ElapsedMilliseconds }; Start-Sleep -Milliseconds 50 }
  return -1
}
# Both strips belong to this class, and still do half a second later.
function Strips($what, $cls) {
  $ms = (WaitAt $Top $cls), (WaitAt $Side $cls); Start-Sleep -Milliseconds 500
  $now = [W]::RootClassAt($Top[0], $Top[1]), [W]::RootClassAt($Side[0], $Side[1])
  Check $what ($now[0] -eq $cls -and $now[1] -eq $cls) "at the top: $($now[0]) after $($ms[0]) ms, at the left: $($now[1]) after $($ms[1]) ms; in front: $(Fg)"
}
function Hover($p) { [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 300; [G]::MoveTo($p[0] + 2, $p[1]); Start-Sleep -Milliseconds 1500 }
function Away() { [G]::MoveTo(1200, 600); Start-Sleep -Milliseconds 1500 }

Case 'setup'
CloseWindows
PfStart -Lang 'zh-CN'
Start-Sleep -Seconds 3
ClearFences | Out-Null
Pf fence create --title 抽屉 --rect '700,300,320,240' | Out-Null
Pf fence create --title 侧栏 --rect '100,300,300,240' | Out-Null
Start-Sleep -Seconds 1
Pf fence dock-top 抽屉 | Out-Null; Pf fence set 侧栏 dock left | Out-Null; Start-Sleep -Milliseconds 1800
$r = Rect (FWin '抽屉'); $s = Rect (FWin '侧栏')
$Top = @(($r.L + 160), ($r.T + 18)); $Side = @([int](($s.L + $s.R) / 2), [int](($s.T + $s.B) / 2))
$Open = @(($r.L + 160), ($r.T + 150)); $SideOpen = @(($s.R + 120), ($s.T + 60))
$b = [Windows.Forms.Screen]::PrimaryScreen.Bounds; $wa = [Windows.Forms.Screen]::PrimaryScreen.WorkingArea
$cover = Start-Process powershell.exe -WindowStyle Hidden -PassThru -ArgumentList '-NoProfile', '-Command', 'Add-Type -AssemblyName System.Windows.Forms; $form = New-Object System.Windows.Forms.Form; $form.Text = ''Rolled front cover''; $form.BackColor = [System.Drawing.Color]::FromArgb(40,90,160); [System.Windows.Forms.Application]::Run($form)'
$h = [IntPtr]::Zero
for ($i = 0; $i -lt 40 -and $h -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 200; $h = [G]::FindWindowW([NullString]::Value, 'Rolled front cover') }
$Cov = [L]::Cls($h)
function Cover($height) { [L]::MoveWindow($h, $b.Left, $b.Top, $b.Width, $height, $true) | Out-Null }
# (A form of a hidden process stays hidden at its first show.)
[Rf]::SetWindowPos($h, [IntPtr]::Zero, 0, 0, 0, 0, 0x0057) | Out-Null
Cover $wa.Height
[G]::Click(1200, 600); Away
Check 'setup: rolled up at the edges, the other program in front' (($r.B - $r.T) -lt 60 -and ($s.R - $s.L) -lt 60 -and [G]::GetForegroundWindow() -eq $h) "top fence $($r.L),$($r.T),$($r.R),$($r.B); left fence $($s.L),$($s.T),$($s.R),$($s.B); in front $(Fg)"

Case 'off by default'
Strips 'off: both lie under the window' $Cov

Case 'on'
foreach ($t in '抽屉', '侧栏') { Pf fence set $t keepRolledAboveWindows true | Out-Null }
Strips 'on: both are above the window' $Fence
Check 'on: the window keeps the keyboard' ([G]::GetForegroundWindow() -eq $h) "$(Fg)"
Shot 'rolled-front-on'
foreach ($f in @('抽屉', $Top, $Open), @('侧栏', $Side, $SideOpen)) {
  Hover $f[1]; $at = [W]::RootClassAt($f[2][0], $f[2][1]); Away
  $after = [W]::RootClassAt($f[2][0], $f[2][1])
  Check "on: a hover opens $($f[0]) in front of the window and it closes again" ($at -eq $Fence -and $after -eq $Cov) "open: $at, afterwards: $after"
}
Strips 'on: after the hovers both are above the window' $Fence

Case 'a program fills the screen'
Cover $b.Height
Strips 'full screen: both are under the program' $Cov
Cover $wa.Height
Strips 'full screen ended: both are above the window again' $Fence

Case 'a Peek and show desktop'
PeekKey; Start-Sleep -Milliseconds 1500; Strips 'in a Peek both show with the other fences' $Fence
[G]::Press(0x1B); Start-Sleep -Milliseconds 1500
Strips 'after a Peek both are above the window' $Fence
Chord 0x5B 0x44; Start-Sleep -Milliseconds 2000; Strips 'show desktop: both show' $Fence
Chord 0x5B 0x44; Start-Sleep -Milliseconds 2000; [G]::Click(1200, 600)
$mid = [W]::RootClassAt(1200, 600)
Strips 'after show desktop both are above the window' $Fence
Check 'after show desktop the window is back' ($mid -eq $Cov) "$mid"

Case 'a pinned window'
[Rf]::SetWindowPos($h, [IntPtr](-1), 0, 0, 0, 0, 0x0013) | Out-Null
Strips 'a pinned window is above both' $Cov
[Rf]::SetWindowPos($h, [IntPtr](-2), 0, 0, 0, 0, 0x0013) | Out-Null
Strips 'no longer pinned: both are above it' $Fence

Case 'opened with a double-click'
DblClick $Top[0] $Top[1]; Start-Sleep -Milliseconds 500; Away
$at = [W]::RootClassAt($Open[0], $Open[1])
Check 'opened by hand the fence stays in front' ($at -eq $Fence) "$at; in front $(Fg); rolled $((FenceGet 抽屉).rolledUp)"
[G]::Click(1200, 600)
$ms = WaitAt $Open $Cov
Check 'a click on the window puts the open fence under it' ($ms -ge 0) "after $ms ms"
Pf fence roll 抽屉 | Out-Null
Strips 'rolled up again: both are above the window' $Fence

if ("$(Pf settings get topPanel.enabled 2>$null)" -match 'true|false') {
  Case 'the panel at the top of the screen'
  Pf settings set featureTips false | Out-Null; Pf settings set topPanel.enabled true | Out-Null; Start-Sleep -Seconds 2
  Pf panel open | Out-Null; Start-Sleep -Milliseconds 1500
  $q = Rect ([G]::FindWindowW('PecoFence.TopPanel', [NullString]::Value)); $at = [W]::RootClassAt($Top[0], $Top[1])
  Check 'the open panel lies over the fence at the top' ($q.L -lt $Top[0] -and $q.R -gt $Top[0] -and $at -ne $Fence -and $at -ne $Cov) "panel $($q.L),$($q.T),$($q.R),$($q.B); at the fence's place: $at"
  Shot 'rolled-front-panel'
  Pf panel close | Out-Null
  Strips 'the panel closed: both are above the window' $Fence
  Pf settings set topPanel.enabled false | Out-Null
} else { Log 'this build has no panel at the top: its case is skipped' }

Case 'off again'
foreach ($t in '抽屉', '侧栏') { Pf fence set $t keepRolledAboveWindows false | Out-Null }
Strips 'off: both are under the window' $Cov
$edge = [W]::RootClassAt($r.L - 2, $r.T + 18)
Check 'off: nothing of the fence''s edges is left above the window' ($edge -eq $Cov) "2 px beside the top fence: $edge"
Check 'no errors in the log' (@(PfLogErrors).Count -eq 0) "$(PfLogErrors | Select-Object -First 3)"
$reply = [IntPtr]::Zero
[G]::SendMessageTimeoutW($h, 0x10, [IntPtr]::Zero, [IntPtr]::Zero, 2, 3000, [ref]$reply) | Out-Null
PfQuit
