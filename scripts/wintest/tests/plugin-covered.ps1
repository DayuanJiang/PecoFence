# PR #336: a web plugin's page is told when its fence is covered by another program's window
# (the event "occluded" with {occluded: true|false}; the host's log line "web plugin: page
# occlusion changed"), and when it shows again. The ways a fence gets covered and shows again
# without a change of the front window are the point: the window in front maximised and put back
# by its title, a Peek over it, the fence moved, the window dragged away. On the pull request's
# head a page was told only at a change of the front window: it stayed "covered" while it
# showed, or was never told (6 of the 15 checks fail there).
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Wn {
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int w, int cy, uint flags);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int cmd);
  [DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr h);
  [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
}
'@
# What the page was told last: 'true', 'false', or 'never'.
function Told() {
  $l = @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'page occlusion changed' })
  if ($l.Count -and $l[-1] -match 'occluded=(\w+)') { return $Matches[1] }
  return 'never'
}
function WaitTold([string]$want, $sec = 4) {
  for ($i = 0; $i -lt $sec * 5; $i++) { if ((Told) -eq $want) { return $true }; Start-Sleep -Milliseconds 200 }
  return $false
}
# The page is not told "covered": never told, or told the end of it.
function WaitShown($sec = 4) {
  for ($i = 0; $i -lt $sec * 5; $i++) { if ((Told) -ne 'true') { return $true }; Start-Sleep -Milliseconds 200 }
  return $false
}
function NewNotepad() { $old = @(Get-Process notepad -ErrorAction SilentlyContinue | ForEach-Object { $_.Id }); Start-Process notepad; for ($i = 0; $i -lt 40; $i++) { Start-Sleep -Milliseconds 250; $p = Get-Process notepad -ErrorAction SilentlyContinue | Where-Object { $old -notcontains $_.Id -and $_.MainWindowHandle -ne 0 } | Select-Object -First 1; if ($p) { return $p.MainWindowHandle } }; return [IntPtr]::Zero }
function Seen($h) { $r = Rect $h; return "told=$(Told) window max=$([Wn]::IsZoomed($h)) rect=$($r.L),$($r.T),$($r.R),$($r.B) foreground=$(Fg)" }
Case 'setup'
CloseWindows
PfPlacePlugin 'C:\pf\kit\assets\webdemo' 'webdemo'
PfStart
ClearFences | Out-Null
$fid = PfPluginFence 'Web' '200,150,360,300' 'webdemo'
Check 'the page loads' ($null -ne (PfWaitLog 'web plugin: page loading' 30)) ''
Start-Sleep -Seconds 3
DeskClick | Out-Null
Start-Sleep -Seconds 2
Check 'at rest the page is not told covered' ((Told) -ne 'true') "told=$(Told)"

Case 'the window in front is maximised and put back by its title'
$a = NewNotepad
[Wn]::SetWindowPos($a, [IntPtr]::Zero, 700, 120, 600, 420, 0x0004) | Out-Null
Start-Sleep -Seconds 2
Check 'a window beside the fence covers nothing' ((Told) -ne 'true') (Seen $a)
DblClick 1000 135
Check 'maximised by a double-click on its title: the page is told covered' (WaitTold 'true') (Seen $a)
DblClick 600 10
Check 'put back by a double-click on its title: the page is told the end of it' (WaitTold 'false') (Seen $a)

Case 'a Peek over a maximised window'
DblClick 1000 135
Check 'maximised again: covered' (WaitTold 'true') (Seen $a)
PeekKey
Check 'the Peek shows the fence: the page is told the end of it' (WaitTold 'false') (Seen $a)
Shot 'peek'
[G]::Press(0x1B)
Check 'the Peek over: covered again' (WaitTold 'true') (Seen $a)
[Wn]::ShowWindow($a, 6) | Out-Null
Check 'the window minimised: the end of it' (WaitTold 'false') (Seen $a)
[Wn]::PostMessageW($a, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
Start-Sleep -Seconds 1

Case 'a small window over the whole fence, and the two moved apart'
$b = NewNotepad
[Wn]::SetWindowPos($b, [IntPtr]::Zero, 150, 100, 500, 420, 0x0004) | Out-Null
Check 'a window of 500 x 420 over the whole fence: covered' (WaitTold 'true') (Seen $b)
Pf fence move $fid --rect '900,400,360,300' | Out-Null
Check 'the fence moved out from under it: the end of it' (WaitTold 'false') (Seen $b)
[Wn]::SetWindowPos($b, [IntPtr]::Zero, 850, 350, 500, 420, 0x0004) | Out-Null
Check 'the window put over it again: covered' (WaitTold 'true') (Seen $b)
DragTo 1100 360 400 110
Check 'the window dragged away by its title: the end of it' (WaitTold 'false') (Seen $b)
[Wn]::SetWindowPos($b, [IntPtr]::Zero, 700, 300, 400, 300, 0x0004) | Out-Null
Start-Sleep -Seconds 2
Check 'a window over a part of the fence covers nothing' ((Told) -ne 'true') (Seen $b)
CloseWindows
Check 'no error in the log' (@(PfLogErrors).Count -eq 0) "$(@(PfLogErrors).Count)"
