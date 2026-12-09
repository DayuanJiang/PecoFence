# Another program that answers the same keys as the Peek (feedback #306, 0.5.4: "the fences come in
# front, but now and then the search box does not appear"; the report's log has "foreground changed
# during peek; ending it" 40 to 500 ms after the Peek began). Listary 6.3 opens its launcher at Ctrl
# twice, its default hot key, and so does PecoFence's 双击 Ctrl: Listary's window takes the foreground
# about 30 ms after the Peek began, the Peek's search box takes it back as the keyboard hand-over
# ends, and Listary takes it once more without a second event.
#   S  a window asked to the front right after the double Ctrl (Windows refuses the request and still
#      reports it): the Peek stays, with the keyboard
#   L  Listary running: the Peek is never left on under Listary's launcher (it ends, as in 0.5.5)
# Manual: Listary must be on the box. As Administrator over ssh:
#   Invoke-WebRequest https://dl.listary.net/Listary.exe -OutFile C:\inst-li\Listary.exe -UseBasicParsing
#   Start-Process C:\inst-li\Listary.exe -ArgumentList '/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART','/SP-'
# The installer starts Listary in that session: end that Listary.exe (not Listary.Service).
# --var Part=SL, --var Tries=20
if (-not $Part) { $Part = 'SL' }
if (-not $Tries) { $Tries = 20 }
trap { PfTrap $_; continue }
function Peeking() { $h = [G]::FindWindowW('PecoFence.PeekDimmer', [NullString]::Value); return ($h -ne [IntPtr]::Zero -and [G]::IsWindowVisible($h)) }
function EndPeek() { for ($n = 0; $n -lt 4 -and ((Peeking) -or [M]::BoxText() -ne $null); $n++) { [G]::Press(0x1B); Start-Sleep -Milliseconds 600 } }
function Mark() { $p = PfLogPath; if (Test-Path $p) { return (Get-Item $p).Length }; return 0 }
function Since($mark) {
  $p = PfLogPath; if (-not (Test-Path $p)) { return @() }
  $fs = [IO.File]::Open($p, 'Open', 'Read', 'ReadWrite'); $fs.Position = [Math]::Min($mark, $fs.Length)
  $sr = New-Object IO.StreamReader($fs, [Text.Encoding]::UTF8); $buf = $sr.ReadToEnd(); $sr.Close()
  return @($buf -split "\r?\n" | Where-Object { $_ -match 'peek on|peek off|peek ending|search box|foreground changed during peek|double Ctrl|peek: |refused' -and $_ -notmatch 'pecofence::test' } | ForEach-Object { $_ -replace '^\S+T(\S+)Z\s+\S+\s+', '$1 ' })
}
function FrontCls() { return [L]::Cls([L]::GetForegroundWindow()) }
Case 'setup'
$files = @('pk-a', 'pk-b', 'pk-c' | ForEach-Object { $f = "$PfDesk\$_.txt"; Set-Content $f 'x'; $f })
Get-Process Listary* -ErrorAction SilentlyContinue | Where-Object { $_.ProcessName -ne 'Listary.Service' } | Stop-Process -Force -ErrorAction SilentlyContinue
PfStart
Pf settings set featureTips false | Out-Null
ClearFences | Out-Null
Pf fence create --title Box --rect '660,30,600,300' | Out-Null
Start-Sleep -Seconds 2
Pf item move $files --to Box | Out-Null
Pf settings set peek.doubleCtrl true | Out-Null
Start-Sleep -Seconds 2
Log "build $((Get-Item "$PfBin\pecofence.exe").VersionInfo.FileVersion)"
Start-Process notepad; Start-Sleep -Seconds 3
$np = @([W]::Tops('Notepad')) | Select-Object -First 1
$nr = Rect $np
function NotepadFront() { [G]::Click([int](($nr.L + $nr.R) / 2), [int](($nr.T + $nr.B) / 2)); Start-Sleep -Milliseconds 400 }
if ($Part -match 'S') {
  Case 'S a window brought to the front right after the double Ctrl'
  foreach ($gap in 45, 500) {
    $ended = 0; $under = 0; $notes = @()
    foreach ($t in 1..5) {
      DeskClick | Out-Null; Start-Sleep -Milliseconds 500
      $mark = Mark
      DoubleCtrl
      Start-Sleep -Milliseconds $gap
      $was = Peeking
      $took = [G]::SetForegroundWindow($np)
      Start-Sleep -Milliseconds 1000
      $peek = Peeking; $box = [M]::BoxText()
      if ($was -and -not $peek) { $ended++ }
      if ($peek -and (FrontCls) -notmatch '^PecoFence\.') { $under++ }
      if ($notes.Count -lt 2) { $notes += "try $t (Peek on before the window came: $was; asked the front: $took; in front now: $(Fg); Peek on now: $peek; box: $($box -ne $null)): $((Since $mark) -join ' ;; ')" }
      EndPeek; Start-Sleep -Milliseconds 400
    }
    Log "OBS S a window asked to the front $gap ms after the double Ctrl: 5 tries, Peek ended by it: $ended, Peek left on under another program's window: $under"
    foreach ($n in $notes) { Log "   $n" }
    Check "S a window asked to the front $gap ms after the double Ctrl: the Peek is never left on under another program's window, 5 of 5" ($under -eq 0) "left on under it: $under; ended: $ended; $($notes -join ' || ')"
  }
}
if ($Part -match 'L') {
  Case 'L Listary running'
  $exe = @('C:\Program Files\Listary\Listary.exe', 'C:\Program Files (x86)\Listary\Listary.exe') | Where-Object { Test-Path $_ } | Select-Object -First 1
  Check 'L Listary is installed' ([bool]$exe) "$exe $(if ($exe) { (Get-Item $exe).VersionInfo.ProductVersion })"
  if ($exe) {
    Start-Process $exe; Start-Sleep -Seconds 15
    Log "L Listary processes: $((Get-Process Listary* -ErrorAction SilentlyContinue | ForEach-Object { "$($_.ProcessName) $($_.Id)" }) -join ', ')"
    Log "L Listary windows after its start: $(([L]::Tops('Listary')) -replace "\n", ' || ')"
    $tut = [G]::FindWindowW([NullString]::Value, 'Listary Tutorial')
    if ($tut -ne [IntPtr]::Zero) { $q = [IntPtr]::Zero; [G]::SendMessageTimeoutW($tut, 0x10, [IntPtr]0, [IntPtr]0, 2, 3000, [ref]$q) | Out-Null; Start-Sleep -Seconds 1 }
    Shot 'L-listary-started'
    $nopeek = 0; $nobox = 0; $listary = 0; $under = 0; $notes = @(); $screen = @{}; $lmark = Mark
    foreach ($t in 1..([int]$Tries)) {
      NotepadFront
      $before = Fg; $mark = Mark
      DoubleCtrl
      Start-Sleep -Milliseconds 1000
      $peek = Peeking; $box = [M]::BoxText(); $cls = FrontCls; $proc = [W]::ProcOf([L]::GetForegroundWindow())
      $lw = ([L]::Tops('Listary')) -replace "\n", ' || '
      if (-not $peek) { $nopeek++ }
      if ($peek -and $box -eq $null) { $nobox++ }
      if ($proc -match 'Listary') { $listary++ }
      if ($peek -and $cls -notmatch '^PecoFence\.') { $under++ }
      # What is on the screen and which program has the keyboard.
      $launcher = $lw -match 'LauncherSearchWindow'
      $on = if ($peek -and $launcher) { "the Peek with its box and Listary's launcher" } elseif ($peek) { 'the Peek with its box' } elseif ($launcher) { "Listary's launcher alone" } else { 'neither' }
      $what = "$on, keyboard in $proc"
      $screen[$what] = 1 + [int]$screen[$what]
      if ($t -le 2) { Shot "L-try-$t" }
      if ($notes.Count -lt 3) { $notes += "try $t (in front before: $before; a second later: $proc, class '$cls'; Peek on: $peek; our box: $($box -ne $null); Listary's windows: $lw): $((Since $mark) -join ' ;; ')" }
      [G]::Press(0x1B); Start-Sleep -Milliseconds 500
      EndPeek; Start-Sleep -Milliseconds 400
    }
    Log "OBS L Listary running, double Ctrl: $Tries tries, Peek not on a second later: $nopeek, Peek on without its box: $nobox, a Listary window in front: $listary, Peek left on under another program's window: $under"
    Log "SCREEN L a second after Ctrl twice, $Tries tries: $((@($screen.Keys | Sort-Object | ForEach-Object { "$_ = $($screen[$_])" })) -join '; ')"
    $since = @(Since $lmark)
    Log "L how the Peek ended: by the foreground event at once $(@($since | Where-Object { $_ -match 'peek ending reason="another window came to the front"' }).Count), event passed over $(@($since | Where-Object { $_ -match 'peek kept' }).Count), keyboard loss looked at $(@($since | Where-Object { $_ -match 'lost the keyboard after' }).Count) (late look $(@($since | Where-Object { $_ -match 'lost the keyboard after' -and $_ -match 'late=true' }).Count), no window in front $(@($since | Where-Object { $_ -match 'lost the keyboard after' -and $_ -match 'class=\s*$|class= ' }).Count))"
    foreach ($n in $notes) { Log "   $n" }
    Check "L with Listary running the Peek is never left on under Listary's window, $Tries of $Tries" ($under -eq 0) "left on under it: $under; Peek not on: $nopeek; Listary in front: $listary"
    # The class of a WPF window has ';': the shareable log, the one a feedback report sends, left it out.
    $share = (PfLogPath) -replace '\.log$', '.share.log'
    $named = @(Get-Content $share -Encoding UTF8 -ErrorAction SilentlyContinue | Where-Object { $_ -match 'foreground changed during peek; ending it class=HwndWrapper\[Listary\.exe;;' }).Count
    $left = @(Get-Content $share -Encoding UTF8 -ErrorAction SilentlyContinue | Where-Object { $_ -match 'foreground changed during peek; ending it class=<omitted>' }).Count
    Check "L the shareable log names Listary's window in the line that ended the Peek" ($named -gt 0 -and $left -eq 0) "named in $named lines, left out in $left"
    Get-Process Listary* -ErrorAction SilentlyContinue | Where-Object { $_.ProcessName -ne 'Listary.Service' } | Stop-Process -Force -ErrorAction SilentlyContinue
  }
}
Case 'cleanup'
Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force
ClearFences | Out-Null
