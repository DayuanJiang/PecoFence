# pf.caret() in the controls that keep no system caret and no MSAA caret (PR #288): the test
# plugin of plugin-seeing (assets\seeing) shows what pf.caret() answers while File Explorer's
# address box, Windows Terminal and the search box of Settings have the keyboard: a narrow box
# inside the window that moves right with the typing, also for the first letter after 3 s of
# rest (the text pattern is asked twice a second while the caret rests). The rows "cost" log
# the CPU time of the program in front and of PecoFence; they hold nothing.
# Debug build, 1600x900 at 100 %.
$Kit = 'C:\pf\kit\assets\seeing'
trap { PfTrap $_; continue }
function Out($fid) { return FenceOut $fid }
function RectOf($fid, $word) { if ((Out $fid) -match "$word (-?\d+),(-?\d+),(\d+),(\d+)") { return @([int]$Matches[1], [int]$Matches[2], [int]$Matches[3], [int]$Matches[4]) }; return $null }
function Wait($test, $sec = 6) { for ($i = 0; $i -lt $sec * 4; $i++) { if (& $test) { return $true }; Start-Sleep -Milliseconds 250 }; return $false }
function CpuOf($name) { $t = 0.0; foreach ($q in @(Get-Process -Name $name -ErrorAction SilentlyContinue)) { try { $t += $q.TotalProcessorTime.TotalMilliseconds } catch {} }; return $t }
function Cost($name, $sec) { $a = CpuOf $name; $b = CpuOf 'pecofence'; Start-Sleep -Seconds $sec; return "$name $([int]((CpuOf $name) - $a)) ms, pecofence $([int]((CpuOf 'pecofence') - $b)) ms in $sec s" }
# CPU of the program in front and of PecoFence over $sec seconds while a letter is typed every 300 ms.
function TypingCost($name, $sec) {
  $a = CpuOf $name; $b = CpuOf 'pecofence'; $n = 0
  $end = (Get-Date).AddSeconds($sec)
  while ((Get-Date) -lt $end) { [G]::Type('k'); $n++; Start-Sleep -Milliseconds 300 }
  $r = "$name $([int]((CpuOf $name) - $a)) ms, pecofence $([int]((CpuOf 'pecofence') - $b)) ms in $sec s, $n letters"
  foreach ($k in 1..$n) { [G]::Press(0x08); Start-Sleep -Milliseconds 30 }
  return $r
}
# After 3 s without a key, one letter: how far pf.caret moved 450 ms later.
function KeyAfterRest() {
  Start-Sleep -Seconds 3
  $c1 = RectOf $script:See 'caret'
  [G]::Type('m'); Start-Sleep -Milliseconds 450
  $c2 = RectOf $script:See 'caret'
  return @($c1, $c2)
}
function MoveLine() { return "$(PfWaitLog 'plugins: the focus or the caret moved' 1)" -replace '^.*? INFO ', '' }

Case 'setup'
CloseWindows
$script:Config = "$PfApp\config"
PfPlacePlugin $Kit 'seeing'
$env:PECOFENCE_WEBVIEW_ARGS = '--remote-debugging-port=9352'
PfStart -Lang zh-CN
$script:See = PfPluginFence '看位置' '40,60,520,170' 'seeing'
Check 'the plugin starts' ((Wait { (Out $script:See) -match 'pull pointer' } 20)) "$(Out $script:See)"

Case 'File Explorer, the address box'
Start-Process explorer 'C:\pf'; Start-Sleep -Seconds 5
$ex = @([W]::Tops('CabinetWClass'))[0]
[L]::MoveWindow($ex, 600, 60, 900, 520, $true) | Out-Null; Start-Sleep -Seconds 1
[G]::Click(1050, 480); Start-Sleep -Milliseconds 500
Chord 0x12 0x44; Start-Sleep -Milliseconds 900
[G]::Type('ab'); Start-Sleep -Milliseconds 1500
$c1 = RectOf $script:See 'caret'
[G]::Type('cdefgh'); Start-Sleep -Milliseconds 1500
$c2 = RectOf $script:See 'caret'
Check 'address box: pf.caret answers a narrow box inside the Explorer window' ($c2 -and $c2[0] -ge 600 -and $c2[0] -le 1500 -and $c2[1] -ge 60 -and $c2[1] -le 580 -and $c2[2] -le 8) "caret=$($c2 -join ','); plugin: $((Out $script:See) -replace '\s+', ' ')"
Check 'address box: the caret moves right with the typing' ($c1 -and $c2 -and $c2[0] -gt $c1[0] + 20) "after 2 letters $($c1 -join ','), after 8 letters $($c2 -join ',')"
Log "address: $(MoveLine)"
Crop 'explorer-address' 30 50 1480 300 | Out-Null
ParkMouse 1500 860
Check 'address box: cost at rest' $true (Cost 'explorer' 10)
Check 'address box: cost at rest, again' $true (Cost 'explorer' 10)
$k = KeyAfterRest
Check 'address box: after 3 s of rest a letter moves pf.caret within half a second' ($k[0] -and $k[1] -and $k[1][0] -gt $k[0][0]) "before $($k[0] -join ','), 450 ms after the key $($k[1] -join ',')"
Check 'address box: cost while typing' $true (TypingCost 'explorer' 10)
[G]::Press(0x1B); Start-Sleep -Milliseconds 400; [G]::Press(0x1B); Start-Sleep -Milliseconds 400
Chord 0x12 0x73; Start-Sleep -Seconds 1

Case 'Windows Terminal'
Start-Process wt.exe; Start-Sleep -Seconds 7
$wt = @([W]::Tops('CASCADIA_HOSTING_WINDOW_CLASS'))[0]
[L]::MoveWindow($wt, 600, 60, 900, 520, $true) | Out-Null; Start-Sleep -Seconds 1
[G]::Click(1050, 400); Start-Sleep -Milliseconds 700
[G]::Type('ab'); Start-Sleep -Milliseconds 1500
$c1 = RectOf $script:See 'caret'
[G]::Type('cdefgh'); Start-Sleep -Milliseconds 1500
$c2 = RectOf $script:See 'caret'
Check 'terminal: pf.caret answers a narrow box inside the Terminal window' ($c2 -and $c2[0] -ge 600 -and $c2[0] -le 1500 -and $c2[1] -ge 60 -and $c2[1] -le 580 -and $c2[2] -le 8) "caret=$($c2 -join ','); plugin: $((Out $script:See) -replace '\s+', ' ')"
Check 'terminal: the caret moves right with the typing' ($c1 -and $c2 -and $c2[0] -gt $c1[0] + 20) "after 2 letters $($c1 -join ','), after 8 letters $($c2 -join ',')"
Log "terminal: $(MoveLine)"
Crop 'terminal' 30 50 1480 300 | Out-Null
ParkMouse 1500 860
Check 'terminal: cost at rest' $true (Cost 'WindowsTerminal' 10)
Check 'terminal: cost at rest, again' $true (Cost 'WindowsTerminal' 10)
$k = KeyAfterRest
Check 'terminal: after 3 s of rest a letter moves pf.caret within half a second' ($k[0] -and $k[1] -and $k[1][0] -gt $k[0][0]) "before $($k[0] -join ','), 450 ms after the key $($k[1] -join ',')"
Check 'terminal: cost while typing' $true (TypingCost 'WindowsTerminal' 10)
Log "log lines of the text pattern: $(LogCount 'the caret comes from a UI Automation text pattern')"
Chord 0x12 0x73; Start-Sleep -Seconds 1; [G]::Press(0x0D); Start-Sleep -Seconds 1

Case 'the search box of Settings'
Start-Process 'ms-settings:'; Start-Sleep -Seconds 7
$st = [G]::GetForegroundWindow()
[L]::MoveWindow($st, 600, 60, 900, 520, $true) | Out-Null; Start-Sleep -Seconds 1
Chord 0x11 0x45; Start-Sleep -Milliseconds 900
[G]::Type('ab'); Start-Sleep -Milliseconds 1500
$c1 = RectOf $script:See 'caret'
[G]::Type('cdefgh'); Start-Sleep -Milliseconds 1500
$c2 = RectOf $script:See 'caret'
Check 'settings search: pf.caret answers a narrow box inside the Settings window' ($c2 -and $c2[0] -ge 600 -and $c2[0] -le 1500 -and $c2[1] -ge 60 -and $c2[1] -le 580 -and $c2[2] -le 8) "caret=$($c2 -join ','); plugin: $((Out $script:See) -replace '\s+', ' ')"
Check 'settings search: the caret moves right with the typing' ($c1 -and $c2 -and $c2[0] -gt $c1[0] + 20) "after 2 letters $($c1 -join ','), after 8 letters $($c2 -join ',')"
Crop 'settings-search' 30 50 1480 300 | Out-Null
ParkMouse 1500 860
Check 'settings search: cost at rest' $true (Cost 'SystemSettings' 10)
Chord 0x12 0x73; Start-Sleep -Seconds 1

Case 'end'
CloseWindows
PfQuit
