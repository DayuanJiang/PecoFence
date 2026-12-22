# Text boxes in a script fence (pull request #308): a row or a cell with `input=` is a one-line
# text box; what is typed goes to the script as `action:"text"`. A streaming script records every
# line of its standard input, so each step reads what really arrived: a new text with Enter and with
# a click elsewhere, nothing after Esc or for the same text, two boxes in one row, quotes, percent
# signs and Chinese, a screen printed while a box is open. Then the notices of the theme and of the
# size, the hidden footer and its return after a failure, and a script that ends after every run.
#   run.sh scripts/wintest/tests/script-inputs.ps1
#   --var Scale=150  the same in a session at 150 % (under tests/free-placement.sh)
. C:\pf\kit\pixels.ps1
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

# The areas of the output's line $line (from 0), from the left: a text box, a button, a cell.
function LineCells($line) {
  $w = DumpOf $script:Title 5; $tops = @(); $lines = @()
  foreach ($c in @(CellRects $w | Sort-Object t, l)) {
    if (-not $tops.Count -or $c.t - $tops[-1] -gt 14) { $tops += $c.t; $lines += , @($c) } else { $lines[-1] = @($lines[-1]) + $c }
  }
  return @{ w = $w; cells = @($lines[$line] | Sort-Object l) }
}
function ClickAt($line, $nth, [switch]$Double) {
  $at = LineCells $line; $c = @($at.cells)[$nth]
  if (-not $c) { Log "no cell $nth in line $line"; return $false }
  $p = ContentPt $at.w (($c.l + $c.r) / 2) (($c.t + $c.b) / 2)
  if ($Double) { DoubleClick $p[0] $p[1] } else { [G]::Click($p[0], $p[1]) }
  Start-Sleep -Milliseconds 500
  return $true
}
# A text box is open: the popup window, or (from 0.5.7) the fence itself.
function BoxOpen($sec = 3) {
  $until = (Get-Date).AddSeconds($sec)
  do {
    if (@([W]::Tops('PecoFence.Rename')).Count -or (DumpVal (DumpOf $script:Title 3) 'box')) { return $true }
    Start-Sleep -Milliseconds 100
  } while ((Get-Date) -lt $until)
  return $false
}
function BoxClosed($sec = 3) {
  $until = (Get-Date).AddSeconds($sec)
  do {
    if (-not @([W]::Tops('PecoFence.Rename')).Count -and -not (DumpVal (DumpOf $script:Title 3) 'box')) { return $true }
    Start-Sleep -Milliseconds 100
  } while ((Get-Date) -lt $until)
  return $false
}
# The lines the script read since the last call, joined by " ; ".
function Got($wait = 900) {
  Start-Sleep -Milliseconds $wait
  $all = @(Get-Content $script:GotFile -Encoding UTF8 -ErrorAction SilentlyContinue)
  $new = @($all | Select-Object -Skip $script:Read); $script:Read = $all.Count
  return ($new -join ' ; ')
}
function Elsewhere() { $w = DumpOf $script:Title 5; [G]::Click($w.l + (S 60), $w.b - (S 12)); Start-Sleep -Milliseconds 400 }
# What the bottom line of the fence says.
function Footer($name) { $w = DumpOf $script:Title 5; return (OcrText $w.l ($w.b - (S 34)) ($w.r - $w.l) (S 32) $name) }

$path = "$PfRun\boxes.ps1"
Set-Content $path -Encoding UTF8 -Value @'
# <pecofence.type>streamable</pecofence.type>
# <pecofence.title>Boxes</pecofence.title>
# <pecofence.theme>notify</pecofence.theme>
# <pecofence.size>notify</pecofence.size>
# <pecofence.footer>hidden</pecofence.footer>
$log = Join-Path $env:PECOFENCE_DATA 'got.txt'
Set-Content $log -Encoding UTF8 -Value @()
$v = @{ name = 'Website'; date = '2027-01-15'; note = ''; same = 'as "it" is 50%' }
$in = New-Object IO.StreamReader([Console]::OpenStandardInput(), [Text.Encoding]::UTF8)
$read = $in.ReadLineAsync(); $tick = 0
function E($s) { [uri]::EscapeDataString($s) }
function Show {
  Write-Output ("~~~`n" + ((
    "start theme=$env:PECOFENCE_THEME size=$($env:PECOFENCE_WIDTH)x$($env:PECOFENCE_HEIGHT) tick=$tick | action=noop",
    ":: Name | action=name input=$(E $v.name) fill=true :: Date | action=date input=$(E $v.date) width=100 :: Save | action=save",
    "Write a note | action=note input=$(E $v.note)",
    ":: Same | action=same input=$(E $v.same) fill=true",
    "end name=$($v.name) date=$($v.date) note=$($v.note) same=$($v.same)") -join "`n"))
}
Show
$at = Get-Date
while ($true) {
  if ($read.IsCompleted) {
    $line = $read.Result; if ($null -eq $line) { break }
    $read = $in.ReadLineAsync(); Add-Content $log -Encoding UTF8 -Value $line
    if ($line -match '^(name|date|note|same):(".*")$') { $k = $Matches[1]; $v[$k] = "$(ConvertFrom-Json $Matches[2])"; Show }
    if ($line -eq 'save') { [Console]::Error.WriteLine('disk full'); exit 3 }
  }
  if (((Get-Date) - $at).TotalMilliseconds -gt 1000) { $at = Get-Date; $tick++; Show }
  Start-Sleep -Milliseconds 40
}
'@
$script:Title = 'Boxes'; $script:Read = 0

GreyWallpaper
PfStart -Script (DumpScript 300 12 3000)
Start-Sleep -Seconds 2
ClearFences
Pf fence create --script $path --rect (Place '260,140,420,260') | Out-Null
Start-Sleep -Seconds 5
FenceIds; $id = $script:Id['Boxes']
$script:GotFile = Join-Path "$PfApp\config\scripts-data" "$id\got.txt"
$out = FenceOut $id
Check 'the script starts and is told the size of its content' ($out -match 'size=(\d+)x(\d+)' -and [int]$Matches[1] -gt 300 -and [int]$Matches[2] -gt 100) (($out -split "`n")[0])
$null = Got 0
Shot 'boxes'

Case 'a new text'
Check 'the row of boxes has its two boxes and the button' (@((LineCells 1).cells).Count -eq 3) (DumpVal (DumpOf 'Boxes' 3) 'script_cells')
$null = ClickAt 1 0
Check 'a click opens the box' (BoxOpen) ''
Shot 'open'
[G]::Type('Shop'); Start-Sleep -Milliseconds 200; [G]::Press(0x0D)
Check 'Enter sends the text that took the old one''s place' ((Got) -eq 'name:"Shop"') "got=$(Get-Content $script:GotFile -Tail 1)"
Check 'the box closes and shows it' ((BoxClosed) -and (FenceOut $id) -match 'end name=Shop ') ''
$null = ClickAt 1 0; [G]::Press(0x23); [G]::Type(' 2'); Start-Sleep -Milliseconds 200; Elsewhere
Check 'a click elsewhere sends it too' ((Got) -eq 'name:"Shop 2"' -and (BoxClosed)) "got=$(Get-Content $script:GotFile -Tail 1)"
$null = ClickAt 1 0; [G]::Type('Gone'); Start-Sleep -Milliseconds 200; [G]::Press(0x1B)
$got = Got
Check 'Esc sends nothing' ($got -eq '' -and (BoxClosed)) "got=$got"
$null = ClickAt 1 0; $open = BoxOpen; Elsewhere; $got = Got
Check 'the same text is not sent' ($open -and $got -eq '' -and (BoxClosed)) "open=$open got=$got"

Case 'two boxes in one row'
$null = ClickAt 1 0; [G]::Type('First'); Start-Sleep -Milliseconds 200
$null = ClickAt 1 1; $got = Got; $open = BoxOpen
Check 'a click on the second box sends the first one''s text under its own action' ($got -eq 'name:"First"') "got=$got"
if (-not $open) { $null = ClickAt 1 1; $open = BoxOpen }
[G]::Type('2027-03-01'); Start-Sleep -Milliseconds 200; [G]::Press(0x0D); $got = Got
Check 'the second one''s goes under the second action' ($open -and $got -eq 'date:"2027-03-01"') "open=$open got=$got"

Case 'an empty box, signs and a long text'
$null = ClickAt 2 0; $open = BoxOpen
[Windows.Forms.Clipboard]::SetText("50% ""off"" \ $([char]0x9879)$([char]0x76EE) | ::"); Chord 0x11 0x56; Start-Sleep -Milliseconds 200; [G]::Press(0x0D); $got = Got
Check 'quotes, a percent sign, a backslash and Chinese arrive whole' ($open -and $got -eq "note:""50% \""off\"" \\ $([char]0x9879)$([char]0x76EE) | ::""") "open=$open got=$got"
$null = ClickAt 2 0; Start-Sleep -Milliseconds 300; [G]::Press(0x23); [G]::Type('!'); Start-Sleep -Milliseconds 200; [G]::Press(0x0D); $got = Got
Check 'the script''s value comes back whole into the box' ($got -eq "note:""50% \""off\"" \\ $([char]0x9879)$([char]0x76EE) | ::!""") "got=$got"
$long = "$([char]0x9879)" * 450
$null = ClickAt 2 0; Start-Sleep -Milliseconds 300; [Windows.Forms.Clipboard]::SetText($long); Chord 0x11 0x41; Chord 0x11 0x56; Start-Sleep -Milliseconds 300; [G]::Press(0x0D); $null = Got
$null = ClickAt 2 0; Start-Sleep -Milliseconds 300; [G]::Press(0x23); [G]::Type('x'); Start-Sleep -Milliseconds 200; [G]::Press(0x0D); $got = Got
Check 'a long text comes back whole' ($got -eq "note:""$($long)x""") "length=$($got.Length)"

Case 'a screen printed while a box is open'
$null = ClickAt 1 0; [G]::Type('Slow'); Start-Sleep -Milliseconds 2600
$tick = if ((FenceOut $id) -match 'tick=(\d+)') { [int]$Matches[1] } else { 0 }
[G]::Type(' typing'); Start-Sleep -Milliseconds 1500
$later = if ((FenceOut $id) -match 'tick=(\d+)') { [int]$Matches[1] } else { 0 }
[G]::Press(0x0D); $got = Got
Check 'new screens leave the open box and its text alone' ($later -gt $tick -and $got -eq 'name:"Slow typing"') "ticks=$tick,$later got=$got"
$null = ClickAt 1 0 -Double; [G]::Press(0x23); [G]::Type('.'); Start-Sleep -Milliseconds 200; [G]::Press(0x0D); $got = Got
Check 'a double-click opens it once' ($got -match '^name:"[^"]*\."$') "got=$got"

Case 'theme and size'
$null = Got 0
Pf settings set theme dark | Out-Null; Start-Sleep -Seconds 2; $a = Got
Pf settings set theme light | Out-Null; Start-Sleep -Seconds 2; $b = Got
Check 'the script hears that its fence draws light text now, or dark' (("$a ; $b" -match '"type":"theme","value":"dark"') -and ("$a ; $b" -match '"type":"theme","value":"light"')) "dark: $a  light: $b"
Pf fence move Boxes --rect (Place '300,180,420,260') | Out-Null; Start-Sleep -Seconds 1; $got = Got
Check 'a move alone is not told' ($got -notmatch 'size') "got=$got"
Pf fence move Boxes --rect (Place '300,180,520,300') | Out-Null; Start-Sleep -Seconds 1; $got = Got
Check 'a new size is told once, in DIPs' (@([regex]::Matches($got, '"type":"size"')).Count -eq 1 -and $got -match '"height":\d+' -and $got -match '"width":\d+') "got=$got"

Case 'the footer'
$quiet = Footer 'footer-hidden'
Check 'no footer while the script runs well' ($quiet -notmatch 'updated|Boxes|boxes') "read: $quiet"
$null = ClickAt 1 2; Start-Sleep -Seconds 2
$failed = Footer 'footer-failed'
Check 'after a failure the footer says so' ($failed -match '3') "read: $failed"
Shot 'failed'
Pf fence delete Boxes | Out-Null

Case 'a script that ends after every run'
$path = "$PfRun\plain.ps1"
Set-Content $path -Encoding UTF8 -Value @'
# <pecofence.title>Plain</pecofence.title>
$file = Join-Path $env:PECOFENCE_DATA 'v.txt'
$v = @(if (Test-Path $file) { Get-Content $file -Encoding UTF8 } else { 'one', 'two' })
if ($env:PECOFENCE_ACTION -match '^box(\d):(.*)$') { $v[[int]$Matches[1]] = "$(ConvertFrom-Json $Matches[2])"; Start-Sleep -Milliseconds 1500; Set-Content $file -Encoding UTF8 $v }
"First | action=box0 input=$([uri]::EscapeDataString($v[0]))"
"Second | action=box1 input=$([uri]::EscapeDataString($v[1]))"
"ran $env:PECOFENCE_ACTION"
'@
$script:Title = 'Plain'
Pf fence create --script $path --rect (Place '260,140,360,200') | Out-Null
Start-Sleep -Seconds 5; FenceIds; $id = $script:Id['Plain']
$null = ClickAt 0 0; $open = BoxOpen; [G]::Type('two words'); Start-Sleep -Milliseconds 200; [G]::Press(0x0D); Start-Sleep -Seconds 5
Check 'it runs again with the text as its action and shows it' ($open -and (FenceOut $id) -match 'input=two%20words' -and (FenceOut $id) -match 'ran box0:"two words"') (FenceOut $id)
Shot 'plain'
# Both boxes changed while the first change's run (over 1.5 s) goes on: no box falls back.
$null = ClickAt 0 0; [G]::Type('garden'); Start-Sleep -Milliseconds 100; $null = ClickAt 1 0; [G]::Type('kitchen'); Start-Sleep -Milliseconds 100; [G]::Press(0x0D)
$w = DumpOf 'Plain' 5; $until = (Get-Date).AddSeconds(8); $reads = @(); $done = $false
while ((Get-Date) -lt $until -and -not $done) {
  $done = (FenceOut $id) -match 'ran box1'
  $reads += (OcrText $w.l ($w.t + (S 36)) ($w.r - $w.l) (S 84) "typed-$($reads.Count)") -replace '\s+', ' '
  Start-Sleep -Milliseconds 100
}
$back = @($reads | Where-Object { $_ -notmatch 'garden' -or $_ -notmatch 'kitchen' })
Check 'two texts typed during one run stay in their boxes until the script has had both' ($done -and $reads.Count -gt 4 -and -not $back.Count) "$($reads.Count) reads, without a text: $($back.Count) $($back | Select-Object -First 2)"
Check 'no errors in the log' (-not (PfLogErrors)) ((PfLogErrors | Select-Object -First 2) -join ' / ')
PfQuit
if ($Scale -ne 100) {
  Set-Content C:\pf\resize-want.txt '1600x900' -Encoding ASCII
  for ($k = 0; $k -lt 150 -and (Test-Path C:\pf\resize-want.txt); $k++) { Start-Sleep -Seconds 1 }
}
