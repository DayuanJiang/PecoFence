# Feedback #329 point 2 (0.5.6): the chosen Peek shortcut was held by another process when PecoFence started
# (there: the previous copy, which had not quite ended), the fallback was taken, and the chosen one was never
# asked for again in that run; the command line's pipe, held the same way, stayed off until the next start.
# Both are now asked for again: 3 s later, then after twice the pause each time, up to once in 5 minutes.
#   1 the job holds Ctrl+Alt+Space at PecoFence's start and lets it go: PecoFence takes it back and it opens a Peek
#   2 the job holds every combination, then lets the fallback go: PecoFence takes the fallback
#   3 the job holds the pipe's name at the start and lets it go: the command line answers
# On 0.5.6 the fallback and the missing command line stay.
trap { PfTrap $_; continue }
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Hk {
  [DllImport("user32.dll")] public static extern bool RegisterHotKey(IntPtr h, int id, uint mods, uint vk);
  [DllImport("user32.dll")] public static extern bool UnregisterHotKey(IntPtr h, int id);
}
'@
function Lines() { return @(Get-Content (PfLogPath) -Encoding UTF8) }
function Count($re) { return @(Lines | Where-Object { $_ -match $re }).Count }
function WaitLine($re, $sec) { for ($i = 0; $i -lt $sec * 5; $i++) { if (Count $re) { return $true }; Start-Sleep -Milliseconds 200 }; return $false }
function PeekOn() { return (@([W]::Tops('PecoFence.PeekDimmer')).Count -gt 0) }

Case '1 the chosen shortcut held at the start, then let go'
CloseWindows
if (PfAlive) { PfQuit }
$held = [Hk]::RegisterHotKey([IntPtr]::Zero, 0x7201, 3, 0x20)
PfStart -Lang ''
$fallback = Count 'peek hotkey taken; using fallback'
$armed = Count 'held by another process: it is asked for again later'
Check 'Ctrl+Alt+Space is held by the job: PecoFence takes the fallback and says that it asks again' ($held -and $fallback -eq 1 -and $armed -eq 1) "held $held; fallback lines $fallback; armed lines $armed"
# Longer than the first pause: a try while the keys are still held changes nothing.
Start-Sleep -Seconds 4
Check 'still held 7 s after the start: nothing changed' ((Count 'a Peek shortcut is free again') -eq 0 -and (Count 'peek hotkey registered') -eq 1) "free lines $(Count 'a Peek shortcut is free again'); registered lines $(Count 'peek hotkey registered')"
$let = [Hk]::UnregisterHotKey([IntPtr]::Zero, 0x7201); Log "let go: $let"
$back = WaitLine 'peek hotkey registered hotkey=Ctrl\+Alt\+Space' 15
Check 'let go: PecoFence has the chosen shortcut within 15 s, without a second notice of a fallback' ($back -and (Count 'a Peek shortcut is free again') -eq 1 -and (Count 'peek hotkey taken; using fallback') -eq 1 -and (WaitLine 'nothing is held by another process any more' 3)) "registered again: $back; free lines $(Count 'a Peek shortcut is free again'); fallback lines $(Count 'peek hotkey taken; using fallback')"
DeskClick 1500 820 | Out-Null
PeekKey; Start-Sleep -Seconds 1
$on = PeekOn
[G]::Press(0x1B); Start-Sleep -Milliseconds 800
Check 'Ctrl+Alt+Space opens a Peek' $on "peek on: $on"

Case '2 every combination held, then the fallback let go'
PfQuit
$h1 = [Hk]::RegisterHotKey([IntPtr]::Zero, 0x7201, 3, 0x20)
$h2 = [Hk]::RegisterHotKey([IntPtr]::Zero, 0x7202, 9, 0x20)
PfStart -Lang ''
Check 'Ctrl+Alt+Space and Win+Alt+Space are held by the job: no shortcut, and PecoFence says that it asks again' ($h1 -and $h2 -and (Count 'no peek hotkey combination is free') -eq 1 -and (Count 'held by another process: it is asked for again later') -eq 1) "held $h1 $h2; none-free lines $(Count 'no peek hotkey combination is free')"
[Hk]::UnregisterHotKey([IntPtr]::Zero, 0x7202) | Out-Null
$got = WaitLine 'peek hotkey registered hotkey=Win\+Alt\+Space' 15
Check 'the fallback let go: PecoFence takes it within 15 s' $got "registered: $got; lines: $((Lines | Where-Object { $_ -match 'peek hotkey|free again' } | ForEach-Object { ($_ -split ' ', 4)[3] }) -join ' | ')"
[Hk]::UnregisterHotKey([IntPtr]::Zero, 0x7201) | Out-Null
$got = WaitLine 'peek hotkey registered hotkey=Ctrl\+Alt\+Space' 30
Check 'the chosen one let go too: PecoFence takes it within 30 s' $got "registered: $got"

Case '3 the pipe of the command line held at the start, then let go'
$short = ''
foreach ($l in Lines) { if ($l -match 'listening pipe=.*pipe\\+(PecoFence\.[^" ]+)') { $short = $Matches[1] } }
PfQuit
$pipe = New-Object IO.Pipes.NamedPipeServerStream($short, [IO.Pipes.PipeDirection]::InOut, 1)
PfStart -Lang ''
$off = Count 'pipe name unavailable; CLI disabled'
$out = (& "$PfApp\pecofence-cli.exe" fence list 2>&1 | Out-String).Trim()
Check 'the pipe is held by the job: PecoFence runs without the command line and says that it asks again' ($short -and $off -eq 1 -and (Count 'held by another process: it is asked for again later') -eq 1 -and $out -notmatch '^\[') "pipe '$short'; unavailable lines $off; cli: $($out.Substring(0, [math]::Min(120, $out.Length)))"
$pipe.Dispose()
$got = WaitLine "the command line's pipe is free again" 15
$list = @(PfJson fence list)
Check 'let go: the command line answers within 15 s' ($got -and $list.Count -ge 1) "line: $got; fences listed: $($list.Count)"

PfQuit
