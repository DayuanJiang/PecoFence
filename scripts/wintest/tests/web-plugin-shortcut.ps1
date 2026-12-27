# A web plugin (assets/web-focus) and the keyboard: its shortcut puts the caret into its page (GitHub
# #375), also with the Start menu in front; the shortcut again, Esc and a click beside the fence end
# the Peek, and what is typed next goes to the window it did before; Esc the page uses itself keeps
# the Peek; the same after a click in the page in a Peek of all fences. Then 重新启动插件 and
# pecofence-cli fence refresh (GitHub #373): edited files of the page and of main.js run.
$Place = "$PfApp\config\plugins\web-focus\1.0.0"; $State = "$PfApp\config\plugins-data\web-focus\state.txt"; $Typed = 'C:\pf\run\typed.txt'
function St() { for ($i = 0; $i -lt 20; $i++) { try { $s = [IO.File]::ReadAllText($State) | ConvertFrom-Json; if ($s) { return $s } } catch { }; Start-Sleep -Milliseconds 100 } }
function WaitSt([scriptblock]$ok, $sec = 8) { for ($i = 0; $i -lt $sec * 5; $i++) { $s = St; if (& $ok $s) { return $true }; Start-Sleep -Milliseconds 200 }; return $false }
function Dims() { return @([W]::Tops('PecoFence.PeekDimmer')).Count }
function Hot() { [G]::KeyDown(0x11); [G]::KeyDown(0x12); [G]::Press(0x4A); [G]::KeyUp(0x12); [G]::KeyUp(0x11) }
function Typed() { try { return [IO.File]::ReadAllText($Typed) } catch { return '' } }
# The window with a text box in front, its box empty (F8 empties it).
function ToWindow() { $r = Rect ([G]::FindWindowW([NullString]::Value, 'PF typed')); [G]::Click($r.L + 200, $r.T + 200); Start-Sleep -Milliseconds 300; [G]::Press(0x77); Start-Sleep -Milliseconds 200 }
# After the Peek was ended: it is gone, and 'xyz' goes to the window.
function Back([string]$what) {
  Start-Sleep -Milliseconds 1000; $d = Dims; [G]::Type('xyz'); Start-Sleep -Milliseconds 500
  Check "$($what): the Peek ends and typing goes to the window again" ($d -eq 0 -and (Typed) -match 'xyz' -and (St).text -notmatch 'xyz') "dimmers $d; window '$(Typed)'; page '$((St).text)'; in front $(Fg)"
  if (Dims) { Hot; Start-Sleep -Milliseconds 1000 }
}

Case 'setup'
CloseWindows
PfPlacePlugin 'C:\pf\kit\assets\web-focus' 'web-focus'
PfStart -Lang en -LogLevel 'pecofence=debug'
ClearFences | Out-Null
$fid = PfPluginFence 'Web focus' '60,120,420,260' 'web-focus'
Check 'the page and its main.js run' (WaitSt { $args[0].app -eq 'app-1' -and $args[0].main -eq 'main-1' } 30) (ConvertTo-Json (St) -Compress)
PfQuit
$file = "$PfApp\config\config.json"; $c = [IO.File]::ReadAllText($file) | ConvertFrom-Json; $spec = $c.scripts.$fid
if (-not $spec.settings) { $spec | Add-Member settings ([pscustomobject]@{}) }
$spec.settings | Add-Member -Force __keys ([pscustomobject]@{ add = 'Ctrl+Alt+J' })
[IO.File]::WriteAllText($file, ($c | ConvertTo-Json -Depth 60))
PfStart -Lang en -LogLevel 'pecofence=debug'
Check 'the shortcut Ctrl+Alt+J is registered' ([bool](PfWaitLog 'plugin shortcut registered.*Ctrl\+Alt\+J' 20)) ''
Set-Content 'C:\pf\run\typed.ps1' @'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$f = New-Object Windows.Forms.Form -Property @{ Text = 'PF typed'; StartPosition = 'Manual'; Location = '700,120'; Size = '520,360' }
$t = New-Object Windows.Forms.TextBox -Property @{ Multiline = $true; Dock = 'Fill' }
$t.Add_TextChanged({ [IO.File]::WriteAllText('C:\pf\run\typed.txt', $t.Text) })
$t.Add_KeyDown({ if ($_.KeyCode -eq 'F8') { $t.Text = '' } })
$f.Controls.Add($t)
[Windows.Forms.Application]::Run($f)
'@
$window = Start-Process powershell -ArgumentList '-NoProfile', '-WindowStyle', 'Hidden', '-ExecutionPolicy', 'Bypass', '-File', 'C:\pf\run\typed.ps1' -PassThru
for ($i = 0; $i -lt 60 -and [G]::FindWindowW([NullString]::Value, 'PF typed') -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 250 }
Start-Sleep -Seconds 1

Case 'the shortcut, letters, and the end of the Peek'
foreach ($end in 'the shortcut again', 'Esc', 'a click beside the fence') {
  ToWindow; Hot; Start-Sleep -Milliseconds 500; [G]::Type('abc'); Start-Sleep -Milliseconds 600
  Check "$($end): the letters go into the page's box" ((Dims) -ge 1 -and (St).text -eq 'abc' -and -not (Typed)) "page '$((St).text)'; window '$(Typed)'; in front $(Fg)"
  switch ($end) { 'the shortcut again' { Hot }; 'Esc' { [G]::Press(0x1B) }; default { [G]::Click(20, 500) } }
  Back $end
}
Case 'Esc the page has a use for'
ToWindow; Hot; Start-Sleep -Milliseconds 700; [G]::Type('q'); Start-Sleep -Milliseconds 500; $n = (St).esc; [G]::Press(0x1B); Start-Sleep -Milliseconds 900
Check 'the page gets it and the Peek stays' ((St).esc -eq $n + 1 -and (Dims) -ge 1) "Esc $($n) then $((St).esc), dimmers $(Dims)"
[G]::Press(0x08); Start-Sleep -Milliseconds 400; [G]::Press(0x1B); Back 'Esc without the q'
Case 'with the Start menu in front'
ToWindow; [G]::Press(0x5B); Start-Sleep -Milliseconds 1500; $front = Fg; Hot; Start-Sleep -Milliseconds 1200; [G]::Type('abc'); Start-Sleep -Milliseconds 600
Check 'the letters go into the page''s box' ((Dims) -ge 1 -and (St).text -eq 'abc') "in front before $front; page '$((St).text)'; in front $(Fg)"
[G]::Press(0x1B); Start-Sleep -Milliseconds 1000; Check 'Esc ends the Peek, and the page has the keyboard no more' ((Dims) -eq 0 -and (Fg) -notmatch 'PecoFence') "in front $(Fg)"
Case 'a click in the page in a Peek of all fences'
ToWindow; PeekKey; Start-Sleep -Milliseconds 900; $w = Rect (@([W]::Tops('PecoFence.Fence') | Where-Object { [L]::Text($_) -eq 'Web focus' })[0])
[G]::Click($w.L + 100, $w.T + 48); Start-Sleep -Milliseconds 500; [G]::Type('de'); Start-Sleep -Milliseconds 500
Check 'typing goes into the page' ((St).text -match 'de$') "page '$((St).text)'"
[G]::Press(0x1B); Back 'Esc after a click'
Stop-Process -Id $window.Id -Force

Case 'edited files, and the plugin started again'
function Mark([string]$from, [string]$to) { foreach ($f in 'app.js', 'main.js') { $t = [IO.File]::ReadAllText("$Place\$f"); [IO.File]::WriteAllText("$Place\$f", $t.Replace("app-$from", "app-$to").Replace("main-$from", "main-$to")) } }
Mark '1' '2'; Pf fence refresh $fid | Out-Null
Check 'fence refresh runs the new app.js and main.js' (WaitSt { $args[0].app -eq 'app-2' -and $args[0].main -eq 'main-2' }) (ConvertTo-Json (St) -Compress)
Mark '2' '3'; $w = Rect (@([W]::Tops('PecoFence.Fence') | Where-Object { [L]::Text($_) -eq 'Web focus' })[0]); [G]::RClick($w.L + 200, $w.T + 14)
MenuPick '^Restart plugin' (MenuWin 6) | Out-Null
Check 'and so does Restart plugin in the fence''s menu' (WaitSt { $args[0].app -eq 'app-3' -and $args[0].main -eq 'main-3' }) (ConvertTo-Json (St) -Compress)
CloseMenus
Check 'no errors in the log' (@(PfLogErrors).Count -eq 0) ((PfLogErrors) -join ' | ')
