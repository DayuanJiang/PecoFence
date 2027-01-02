# 「双击 Ctrl」 that opens nothing says why in the log (feedback #361 and #323 point 2: the setting was on, two
# presses of Ctrl opened no Peek, and the log had no line for it). Every try that opens nothing writes one info
# line with the rule that refused it and its numbers: the second press too late, a press held too long, a key
# between the presses, or a full-screen program in front while the full-screen option is off.
# Turning the option on lets it open, then a second double tap returns the focus. The next change of the setting counts what
# came in since it was switched on (keys, presses of Ctrl, taps, double taps, refused tries) and says whether
# the raw keyboard input still goes to PecoFence's window. At most six such lines a minute.
# Runs on a 1600x900 box at 100 %.
trap { PfTrap $_; continue }
Add-Type -AssemblyName System.Windows.Forms
function Tap($heldMs = 60) { [L]::ScanKey(0xA2, 0x1D, $false); Start-Sleep -Milliseconds $heldMs; [L]::ScanKey(0xA2, 0x1D, $true) }
# The program's own log (PfLogAll has every line twice: the log and its shareable copy).
function Lines() { return @(Get-Content (PfLogPath) -Encoding UTF8) }
function Opened() { return @(Lines | Where-Object { $_ -match 'search box opened by double Ctrl' }).Count }
function NoTap() { return @(Lines | Where-Object { $_ -match 'double Ctrl: two presses of Ctrl made no double tap' }) }
function Refused() { return @(Lines | Where-Object { $_ -match 'double Ctrl: a double tap opened nothing' }) }
function EndPeek() { for ($i = 0; $i -lt 2; $i++) { [G]::Press(0x1B); Start-Sleep -Milliseconds 500 } }
function Num($line, $key) { if ($line -match " $key=(\d+)") { return [int]$Matches[1] } return -1 }

Case 'setup'
CloseWindows
PfStart -Script @('sleep 3600000')
Pf settings set peek.doubleCtrl true | Out-Null; Start-Sleep -Milliseconds 800
DeskClick 1500 820 | Out-Null

Case '1 two quick presses open the search'
$o = Opened
DoubleCtrl; Start-Sleep -Seconds 1
Check 'a double tap opens the search box, and no line says that it opened nothing' ((Opened) -eq $o + 1 -and (NoTap).Count -eq 0 -and (Refused).Count -eq 0) "opened $((Opened) - $o); lines: $((NoTap).Count), $((Refused).Count)"
EndPeek

Case '2 the second press too late'
$o = Opened; $n = (NoTap).Count
Tap; Start-Sleep -Milliseconds 700; Tap; Start-Sleep -Milliseconds 800
$line = @(NoTap | Select-Object -Skip $n)
Check 'nothing opens and one line names the rule and the gap' ((Opened) -eq $o -and $line.Count -eq 1 -and $line[0] -match 'the second press came too late' -and (Num $line[0] 'gap_ms') -ge 600 -and (Num $line[0] 'gap_max_ms') -eq 400) "opened $((Opened) - $o); $($line -join ' | ')"
Start-Sleep -Milliseconds 1600

Case '3 a press held too long'
$o = Opened; $n = (NoTap).Count
Tap; Start-Sleep -Milliseconds 110; Tap 600; Start-Sleep -Milliseconds 800
$line = @(NoTap | Select-Object -Skip $n)
Check 'the second press held 600 ms: one line with the rule and the time' ((Opened) -eq $o -and $line.Count -eq 1 -and $line[0] -match 'the second press was held too long' -and (Num $line[0] 'held_ms') -ge 550) "opened $((Opened) - $o); $($line -join ' | ')"
Start-Sleep -Milliseconds 1600
$n = (NoTap).Count
Tap 600; Start-Sleep -Milliseconds 110; Tap; Start-Sleep -Milliseconds 800
$line = @(NoTap | Select-Object -Skip $n)
Check 'the first press held 600 ms: one line with the rule and the time' ((Opened) -eq $o -and $line.Count -eq 1 -and $line[0] -match 'the first press was held too long' -and (Num $line[0] 'first_held_ms') -ge 550) "opened $((Opened) - $o); $($line -join ' | ')"
Start-Sleep -Milliseconds 1600

Case '4 a key between the presses'
$o = Opened; $n = (NoTap).Count
Tap; Start-Sleep -Milliseconds 60; [G]::Press(0x10); Start-Sleep -Milliseconds 60; Tap; Start-Sleep -Milliseconds 800
$line = @(NoTap | Select-Object -Skip $n)
Check 'Shift between the presses: one line with the rule and the kind of key, never the key' ((Opened) -eq $o -and $line.Count -eq 1 -and $line[0] -match 'another key between the presses' -and $line[0] -match 'key_kind="?shift' -and @(Get-Content ((PfLogPath) -replace '\.log$', '.share.log') -Encoding UTF8 | Where-Object { $_ -match 'reason=another key between the presses.* key_kind=shift' }).Count -eq 1) "opened $((Opened) - $o); $($line -join ' | ')"
Start-Sleep -Milliseconds 1600
$n = (NoTap).Count
Chord 0x11 0x43; Start-Sleep -Milliseconds 150; Chord 0x11 0x43; Start-Sleep -Milliseconds 800
Check 'Ctrl+C twice is no try: no line' ((Opened) -eq $o -and (NoTap).Count -eq $n) "opened $((Opened) - $o); new lines: $((NoTap).Count - $n)"
Start-Sleep -Milliseconds 1600

Case '5 a full-screen program in front'
$form = New-Object Windows.Forms.Form
$form.FormBorderStyle = 'None'; $form.StartPosition = 'Manual'; $form.TopMost = $true
$form.Bounds = [Windows.Forms.Screen]::PrimaryScreen.Bounds
$form.BackColor = [Drawing.Color]::Black
$form.Show(); $form.Activate(); [Windows.Forms.Application]::DoEvents()
[G]::SetForegroundWindow($form.Handle) | Out-Null
try {
  for ($i = 0; $i -lt 20; $i++) { [Windows.Forms.Application]::DoEvents(); Start-Sleep -Milliseconds 100 }
  $o = Opened; $n = (Refused).Count
  DoubleCtrl; Start-Sleep -Seconds 1
  $line = @(Refused | Select-Object -Skip $n)
  Check 'a double tap over a full-screen window is refused by default' ((Opened) -eq $o -and $line.Count -eq 1 -and $line[0] -match 'a full-screen program is in front' -and (Num $line[0] 'state') -ge 2) "opened $((Opened) - $o); $($line -join ' | ')"

  Pf settings set peek.allowFullscreenDoubleCtrl true | Out-Null
  $n = (Refused).Count
  DoubleCtrl; Start-Sleep -Seconds 1
  $box = [G]::FindWindowW('PecoFence.PeekSearch', [NullString]::Value)
  Check 'the full-screen option allows double Ctrl to show the search box' ((Opened) -eq $o + 1 -and (Refused).Count -eq $n -and $box -ne [IntPtr]::Zero -and [G]::IsWindowVisible($box)) "opened $((Opened) - $o); foreground $(Fg)"
  DoubleCtrl; Start-Sleep -Seconds 1
  Check 'double Ctrl closes Peek and returns the focus to the full-screen window' (-not [G]::IsWindowVisible($box) -and [L]::GetForegroundWindow() -eq $form.Handle) "foreground $(Fg)"
} finally {
  $form.Close(); $form.Dispose()
}
Start-Sleep -Milliseconds 800
DeskClick 1500 820 | Out-Null
Start-Sleep -Milliseconds 1600

Case '6 at most six lines a minute, and the counts at the change of the setting'
# A minute of its own for the count: the lines above are older than that.
Start-Sleep -Seconds 61
$n = (NoTap).Count
foreach ($k in 1..10) { Tap; Start-Sleep -Milliseconds 700 }
Start-Sleep -Milliseconds 800
$said = (NoTap).Count - $n
Pf settings set peek.doubleCtrl false | Out-Null; Start-Sleep -Milliseconds 800
$off = @(Lines | Where-Object { $_ -match 'double Ctrl on=false' }) | Select-Object -Last 1
Check 'ten presses 700 ms apart are nine tries: six lines' ($said -eq 6) "lines: $said"
Check 'the line at the change counts keys, presses, taps, double taps and refused tries, three of them without a line' ((Num $off 'presses') -ge 20 -and (Num $off 'taps') -ge 14 -and (Num $off 'doubles') -eq 4 -and (Num $off 'refused') -ge 14 -and (Num $off 'unsaid') -eq 3 -and (Num $off 'keys') -ge (Num $off 'presses')) "$off"
Check 'the raw keyboard input still goes to PecoFence' ($off -match 'sink_ours=true') "$off"

PfQuit
