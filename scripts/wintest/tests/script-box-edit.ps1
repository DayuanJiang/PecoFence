# The text box of a script fence is typed in as a light plugin's (PecoFence 0.5.7, pull request #308):
# on the fence itself, with the mouse, Ctrl+Z, the clipboard, the right-click menu, Tab, and an input
# method (plugin-input-ime.ps1 has that part). Then what ends an open box: a press in another fence, on
# the second box, on a button, another tab; and the popup, while a screen reader runs and in a Peek.
# The script writes every line of its standard input to a file, so each step reads what arrived.
#   run.sh --bin target/wintest-bin-debug scripts/wintest/tests/script-box-edit.ps1
#   --var Scale=150  the same in a session at 150 % (under tests/free-placement.sh)
if (-not $Scale) { $Scale = 100 }
$By = [int]$Scale / 100
function S($v) { return [int][Math]::Round($v * $By) }
function Place($rect) { return (@($rect -split ',' | ForEach-Object { S ([int]$_) }) -join ',') }
if ($Scale -ne 100) {
  Case "the desktop at $Scale %"
  Set-Content C:\pf\resize-want.txt "$(S 1600)x$(S 900)@$Scale" -Encoding ASCII
  for ($k = 0; $k -lt 150 -and (Test-Path C:\pf\resize-want.txt); $k++) { Start-Sleep -Seconds 1 }
  Start-Sleep -Seconds 6
  Check "the session is at $Scale %" ([Windows.Forms.Screen]::PrimaryScreen.Bounds.Width -eq (S 1600)) "$([Windows.Forms.Screen]::PrimaryScreen.Bounds)"
}
function CellRects($w, $field = 'script_cells') {
  $v = DumpVal $w $field
  if (-not $v -or $v -eq '-') { return @() }
  return @($v -split ';' | ForEach-Object {
    $pair = $_ -split ':'; $n = $pair[1] -split ','
    [pscustomobject]@{ i = [int]$pair[0]; l = [double]$n[0]; t = [double]$n[1]; r = [double]$n[2]; b = [double]$n[3] }
  })
}
function Cell($w, $i) { return @(CellRects $w | Where-Object { $_.i -eq $i }) | Select-Object -First 1 }
function ContentPt($w, $x, $y) {
  $sc = [double](DumpVal $w 'content_y') / 36.0
  return @([int]($w.l + [double](DumpVal $w 'content_x') + $x * $sc), [int]($w.t + [double](DumpVal $w 'content_y') + $y * $sc))
}

function BoxPoint($line, $nth, $at = 0.5) {
  $w = DumpOf $script:Title 5; $tops = @(); $lines = @()
  foreach ($c in @(CellRects $w | Sort-Object t, l)) {
    if (-not $tops.Count -or $c.t - $tops[-1] -gt 14) { $tops += $c.t; $lines += , @($c) } else { $lines[-1] = @($lines[-1]) + $c }
  }
  $c = @($lines[$line] | Sort-Object l)[$nth]
  return (ContentPt $w ($c.l + ($c.r - $c.l) * $at) (($c.t + $c.b) / 2))
}
function Open($line, $nth) { $p = BoxPoint $line $nth; [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 250; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 500; return [bool](OwnBox $script:Title 4) }
function Got($wait = 900) {
  Start-Sleep -Milliseconds $wait
  $all = @(Get-Content $script:GotFile -Encoding UTF8 -ErrorAction SilentlyContinue)
  $new = @($all | Select-Object -Skip $script:Read); $script:Read = $all.Count
  return ($new -join ' ; ')
}
function Text() { $h = OwnBoxText $script:Title; if ($h -match '^[0-9a-f,]+$') { return -join @($h -split ',' | ForEach-Object { [char][Convert]::ToInt32($_, 16) }) }; return $h }
function Popup($sec = 4) { return (WaitWin 'PecoFence.Rename' $sec) -ne [IntPtr]::Zero }

$path = "$PfRun\edit.ps1"
Set-Content $path -Encoding UTF8 -Value @'
# <pecofence.type>streamable</pecofence.type>
# <pecofence.title>Edit</pecofence.title>
$log = Join-Path $env:PECOFENCE_DATA 'got.txt'
Set-Content $log -Encoding UTF8 -Value @()
$v = @{ a = 'one two three'; b = 'right' }
$in = New-Object IO.StreamReader([Console]::OpenStandardInput(), [Text.Encoding]::UTF8)
$read = $in.ReadLineAsync(); $n = 0
function E($s) { [uri]::EscapeDataString($s) }
function Show { Write-Output ("~~~`nn=$n | action=noop`n:: A | action=a input=$(E $v.a) fill=true :: B | action=b input=$(E $v.b) width=90 :: Go | action=go`nend") }
Show; $at = Get-Date
while ($true) {
  if ($read.IsCompleted) {
    $line = $read.Result; if ($null -eq $line) { break }
    $read = $in.ReadLineAsync(); Add-Content $log -Encoding UTF8 -Value $line
    if ($line -match '^(a|b):(".*")$') { $k = $Matches[1]; $v[$k] = "$(ConvertFrom-Json $Matches[2])"; Show }
  }
  if (((Get-Date) - $at).TotalMilliseconds -gt 700) { $at = Get-Date; $n++; Show }
  Start-Sleep -Milliseconds 40
}
'@
$script:Title = 'Edit'; $script:Read = 0
GreyWallpaper
PfStart -Script (DumpScript 300 20 3000)
Start-Sleep -Seconds 2
ClearFences
Pf fence create --script $path --rect (Place '260,140,420,220') | Out-Null
Pf fence create --tool note --text 'beside' --title Memo --rect (Place '760,140,260,220') | Out-Null
Start-Sleep -Seconds 5
FenceIds; $id = $script:Id['Edit']
$script:GotFile = Join-Path "$PfApp\config\scripts-data" "$id\got.txt"
Check 'the script runs' (Test-Path $script:GotFile) (FenceOut $id)

Case 'typed in on the fence'
$open = Open 1 0
Check 'a click opens the box on the fence itself, with its whole text selected' ($open -and (DumpVal (DumpOf 'Edit' 3) 'box_sel') -eq '0..13' -and -not @([W]::Tops('PecoFence.Rename')).Count) "text=$(Text) sel=$(DumpVal (DumpOf 'Edit' 3) 'box_sel')"
[G]::Type('four'); Start-Sleep -Milliseconds 300; $typed = Text
Chord 0x11 0x5A; Chord 0x11 0x5A; Start-Sleep -Milliseconds 300; $undone = Text
Check 'Ctrl+Z takes the typing back' ($typed -eq 'four' -and $undone -eq 'one two three') "typed=$typed undone=$undone"
$left = BoxPoint 1 0 0.0
DoubleClick ($left[0] + (S 16)) $left[1]; Start-Sleep -Milliseconds 500
$sel = DumpVal (DumpOf 'Edit' 3) 'box_sel'
Check 'a double-click selects a word' ($sel -match '^0\.\.[34]$') "sel=$sel"
Chord 0x11 0x43; Start-Sleep -Milliseconds 200; $clip = "$([Windows.Forms.Clipboard]::GetText())".Trim()
[G]::Press(0x23); Chord 0x11 0x56; Start-Sleep -Milliseconds 300
Check 'Ctrl+C and Ctrl+V copy it to the end' ($clip -eq 'one' -and (Text) -match '^one two threeone ?$') "clip=$clip text=$(Text)"
[G]::Press(0x24); [G]::KeyDown(0x10); foreach ($i in 1..4) { [G]::Press(0x27) }; [G]::KeyUp(0x10); [G]::Press(0x2E); Start-Sleep -Milliseconds 300
Check 'Shift with the arrow keys selects, Delete takes it out' ((Text) -match '^two threeone ?$') "text=$(Text)"
$n0 = if ((FenceOut $id) -match 'n=(\d+)') { [int]$Matches[1] }
Start-Sleep -Milliseconds 1600; $n1 = if ((FenceOut $id) -match 'n=(\d+)') { [int]$Matches[1] }
Check 'the script''s new screens leave the box alone' ($n1 -gt $n0 -and (Text) -match '^two threeone ?$') "n=$n0,$n1 text=$(Text)"
[G]::Press(0x09); $got = Got
Check 'Tab ends the box as Enter does' ($got -match '^a:"two threeone ?"$' -and (NoOwnBox 'Edit')) "got=$got"

Case 'the menu of the box'
$null = Open 1 0
$p = BoxPoint 1 0 0.3; [G]::RClick($p[0], $p[1]); $m = MenuWin 5; $rows = MenuTexts $m
Check 'a right-click has Undo, Cut, Copy, Paste and Select all' ($rows -match 'Undo' -and $rows -match 'Cut' -and $rows -match 'Copy' -and $rows -match 'Paste' -and $rows -match 'Select all') $rows
CloseMenus; Start-Sleep -Milliseconds 300; [G]::Press(0x1B); $null = NoOwnBox 'Edit'; $got = Got
Check 'Esc sends nothing' ($got -eq '') "got=$got"

Case 'what ends a box'
$null = Open 1 1; [G]::Type('B1'); Start-Sleep -Milliseconds 200
$r = DumpOf 'Memo' 5; [G]::Click($r.l + (S 120), $r.b - (S 30)); $got = Got
Check 'a press in another fence ends it with its text' ($got -eq 'b:"B1"' -and (NoOwnBox 'Edit')) "got=$got"
DeskClick
$null = Open 1 0; [G]::Type('A1'); Start-Sleep -Milliseconds 200; $second = Open 1 1; $got = Got
Check 'a click on the second box ends the first one with its text and opens the second' ($got -eq 'a:"A1"' -and $second) "got=$got second=$second"
[G]::Type('B2'); Start-Sleep -Milliseconds 200; $p = BoxPoint 1 2; [G]::Click($p[0], $p[1]); $got = Got
Check 'a click on a button ends the box, then the button acts' ($got -eq 'b:"B2" ; go') "got=$got"
Pf fence merge Memo --into Edit | Out-Null; Start-Sleep -Seconds 2
$script:Title = @('Edit', 'Memo') | Where-Object { DumpOf $_ 3 } | Select-Object -First 1
$tabs = DumpOf $script:Title 5
if ($tabs -and $tabs.rects.Count -ge 2) {
  $edit = [array]::IndexOf(@($tabs.tabs), 'Edit'); $memo = [array]::IndexOf(@($tabs.tabs), 'Memo')
  $tab = { param($k) $w = DumpOf $script:Title 5; $r = $w.rects[$k]; [G]::Click([int]($w.l + (S ($r[0] + $r[1] / 2))), $w.t + (S 18)); Start-Sleep -Milliseconds 900 }
  & $tab $edit
  $script:Title = @('Edit', 'Memo') | Where-Object { DumpOf $_ 3 } | Select-Object -First 1
  $open = Open 1 0; [G]::Type('Tab text'); Start-Sleep -Milliseconds 200
  & $tab $memo; $got = Got
  Check 'another tab shown: the box ends with its text' ($open -and $got -eq 'a:"Tab text"') "open=$open got=$got"
  & $tab $edit; $script:Title = @('Edit', 'Memo') | Where-Object { DumpOf $_ 3 } | Select-Object -First 1
} else { Check 'the two fences are tabs of one window' $false "$($tabs.raw)" }
Shot 'tabs'

Case 'the popup'
[G]::SystemParametersInfoW(0x47, 1, [NullString]::Value, 2) | Out-Null
$p = BoxPoint 1 0; [G]::Click($p[0], $p[1]); $popup = Popup
[G]::Type('For the reader'); Start-Sleep -Milliseconds 300; [G]::Press(0x0D); $got = Got
[G]::SystemParametersInfoW(0x47, 0, [NullString]::Value, 2) | Out-Null
Check 'while a screen reader runs the box opens as the popup, and its text arrives' ($popup -and $got -eq 'a:"For the reader"') "popup=$popup got=$got"
DeskClick; PeekKey; Start-Sleep -Seconds 2
$p = BoxPoint 1 0; [G]::Click($p[0], $p[1]); $popup = Popup; Shot 'peek-popup'
[G]::Type('In a Peek'); Start-Sleep -Milliseconds 300; [G]::Press(0x0D); $got = Got
Check 'in a Peek the box opens as the popup, and its text arrives' ($popup -and $got -eq 'a:"In a Peek"') "popup=$popup got=$got"
[G]::Press(0x1B); Start-Sleep -Milliseconds 600; if ((DumpVal (DumpOf $script:Title 3) 'peeking') -eq 'true') { PeekKey; Start-Sleep -Seconds 1 }
Check 'no errors in the log' (-not (PfLogErrors)) ((PfLogErrors | Select-Object -First 2) -join ' / ')
PfQuit
if ($Scale -ne 100) {
  Set-Content C:\pf\resize-want.txt '1600x900' -Encoding ASCII
  for ($k = 0; $k -lt 150 -and (Test-Path C:\pf\resize-want.txt); $k++) { Start-Sleep -Seconds 1 }
}
