# GitHub #324: a corner card (the update card, what's new, a tip) is drawn on the opaque ground of
# the colour mode with the text colours of the theme. A theme file that sets its text for its own
# plate and leaves that ground alone, as the ready-made midnight did up to 0.5.6 (white text; it
# has a dark ground of its own since pull request #337), gave white text on the light ground in
# light mode. For every look (Fluent, Liquid Glass, the four ready-made
# themes) in light and in dark mode the what's-new card comes up after a start, and its title must
# read against the card: 4.5 : 1 or more between the title's pixels and the card's ground.
# Part U (a wait of a minute on a release build): the update card with its two buttons in midnight
# and light mode, from a local feed. Part O: the offer after a rectangle drawn on the desktop,
# whose plain button stands on the same ground, in midnight and light mode.
# Without --var: W. The suite line runs WUO. Chinese interface, 1600x900 at 100 %.
trap { PfTrap $_; continue }
if (-not $Part) { $Part = 'W' }
Add-Type -AssemblyName System.Drawing
function NoticeWin() { $n = [G]::FindWindowW('PecoFence.Notice', [NullString]::Value); if ($n -ne [IntPtr]::Zero -and [G]::IsWindowVisible($n)) { return $n }; return [IntPtr]::Zero }
function WaitNotice($sec = 6) { for ($i = 0; $i -lt $sec * 5; $i++) { $n = NoticeWin; if ($n -ne [IntPtr]::Zero) { Start-Sleep -Milliseconds 600; return $n }; Start-Sleep -Milliseconds 200 }; return [IntPtr]::Zero }
function NoticeTitle() { $n = NoticeWin; if ($n -eq [IntPtr]::Zero) { return '' }; return [L]::Text($n) }
function CardCross() { $n = NoticeWin; if ($n -eq [IntPtr]::Zero) { return }; $r = Rect $n; [G]::Click($r.R - 24, $r.T + 24); Start-Sleep -Milliseconds 400; ParkMouse 700 450 }
function PfStartPlain() {
  if (PfAlive) { PfQuit }
  $cur = PfLogPath
  if (Test-Path $cur) {
    New-Item -ItemType Directory -Force "$PfRun\logs" | Out-Null
    $n = @(Get-ChildItem "$PfRun\logs\app-*.log" -ErrorAction SilentlyContinue).Count + 1
    Copy-Item $cur "$PfRun\logs\app-$n.log"
  }
  if (-not (Test-Path "$PfApp\pecofence.exe")) { Copy-Item "$PfBin\*" $PfApp -Force }
  $env:PECOFENCE_INSTANCE = $PfInst
  $env:RUST_LOG = 'pecofence=debug'
  Start-Process "$PfApp\pecofence.exe" -ArgumentList '--portable' -WorkingDirectory $PfApp
  $h = WaitWin 'PecoFence.Control' 20 -Hidden
  Log "started plain $PfInst control=$h"
  Start-Sleep -Seconds 3
}
function CfgFile($name) { return (Join-Path $script:CfgDir $name) }
function ReadJson($name) { $j = Get-Content (CfgFile $name) -Raw -ErrorAction SilentlyContinue; if ($j) { return ($j | ConvertFrom-Json) }; return $null }
function WriteJson($name, $value) { [IO.File]::WriteAllText((CfgFile $name), ($value | ConvertTo-Json), (New-Object Text.UTF8Encoding($false))) }
# WCAG's contrast of two colours.
function Lin([double]$c) { $c = $c / 255.0; if ($c -le 0.04045) { return $c / 12.92 }; return [math]::Pow(($c + 0.055) / 1.055, 2.4) }
function Lum($p) { return 0.2126 * (Lin $p.R) + 0.7152 * (Lin $p.G) + 0.0722 * (Lin $p.B) }
function Ratio($a, $b) { $x = Lum $a; $y = Lum $b; if ($x -lt $y) { $x, $y = $y, $x }; return [math]::Round(($x + 0.05) / ($y + 0.05), 2) }
function Hex($p) { return ('#{0:X2}{1:X2}{2:X2}' -f $p.R, $p.G, $p.B) }
# The colour of the text in a rectangle of the screen: the pixel furthest from the ground.
function InkIn([int]$x, [int]$y, [int]$w, [int]$h, $ground) {
  $b = [Px]::Grab($x, $y, $w, $h); $gl = Lum $ground; $best = $ground; $far = 0.0
  for ($i = 0; $i -lt $w; $i++) { for ($j = 0; $j -lt $h; $j++) { $p = $b.GetPixel($i, $j); $d = [math]::Abs((Lum $p) - $gl); if ($d -gt $far) { $far = $d; $best = $p } } }
  $b.Dispose(); return $best
}
# The card on screen: its ground (a spot in its left padding), its title's colour and their contrast.
function CardLook([string]$tag, [int]$sec = 12) {
  $n = WaitNotice $sec
  if ($n -eq [IntPtr]::Zero) { Log "C324 $tag no card"; return 0 }
  ParkMouse 700 450; Start-Sleep -Milliseconds 300
  $r = Rect $n
  $gb = [Px]::Grab($r.L + 8, [int](($r.T + $r.B) / 2), 1, 1); $g = $gb.GetPixel(0, 0); $gb.Dispose()
  $ink = InkIn ($r.L + 16) ($r.T + 12) ([math]::Min(240, $r.R - $r.L - 70)) 30 $g
  $ratio = Ratio $ink $g
  Log "C324 $tag title='$(NoticeTitle)' card=$($r.R - $r.L)x$($r.B - $r.T) ground=$(Hex $g) title text=$(Hex $ink) contrast=$ratio"
  Crop "card-$tag" ($r.L - 20) ($r.T - 20) ($r.R - $r.L + 40) ($r.B - $r.T + 40) | Out-Null
  return $ratio
}
function SetLook([string]$look, [string]$mode) {
  Pf settings set theme $mode | Out-Null
  switch -Regex ($look) {
    '^fluent$' { Pf settings set customTheme null | Out-Null; Pf settings set themeStyle fluent | Out-Null }
    '^glass$' { Pf settings set customTheme null | Out-Null; Pf settings set themeStyle liquidGlass | Out-Null }
    default { Pf settings set themeStyle liquidGlass | Out-Null; Pf settings set customTheme "builtin:$look" --string | Out-Null }
  }
  Start-Sleep -Seconds 1
}
Case 'setup'
CloseWindows
PfStartPlain
WaitNotice 12 | Out-Null
$script:CfgDir = Split-Path ((PfJson paths).config)
CardCross
Pf settings set language zh-CN | Out-Null
Pf settings set featureTips false | Out-Null
ClearFences | Out-Null
Pf fence create --title Cards --rect '300,150,360,220' | Out-Null
Start-Sleep -Seconds 1
if ($Part -match 'W') {
  foreach ($look in 'midnight', 'warm', 'solid', 'frosted', 'fluent', 'glass') {
    foreach ($mode in 'light', 'dark') {
      Case "what's new: $look, $mode mode"
      SetLook $look $mode
      PfQuit
      $rec = ReadJson 'notices.json'; $rec.whatsNew = 1; WriteJson 'notices.json' $rec
      PfStartPlain
      $c = CardLook "$look-$mode"
      Check "$look in $mode mode: the card's title reads against the card (4.5 : 1 or more)" ($c -ge 4.5) "contrast $c : 1"
      CardCross
    }
  }
}
if ($Part -match 'O') {
  Case 'the offer after a rectangle: midnight, light mode'
  SetLook 'midnight' 'light'
  if (-not (PfAlive)) { PfStartPlain; CardCross }
  Start-Sleep -Seconds 1
  # A rectangle 400 x 110 on the empty desktop, right of the icons and under the fence.
  [G]::MoveTo(700, 520); Start-Sleep -Milliseconds 150
  MDown; Start-Sleep -Milliseconds 70
  Glide 700 520 1100 630 16 22
  Start-Sleep -Milliseconds 80
  MUp
  $o = [IntPtr]::Zero
  for ($i = 0; $i -lt 20 -and $o -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 100; $w = [G]::FindWindowW('PecoFence.MarqueeOffer', [NullString]::Value); if ($w -ne [IntPtr]::Zero -and [G]::IsWindowVisible($w)) { $o = $w } }
  Start-Sleep -Milliseconds 900
  $c = 0
  if ($o -ne [IntPtr]::Zero) {
    # The plain button is the left one: its ground beside its glyph, its label in its left half.
    $r = Rect $o; $mid = [int](($r.T + $r.B) / 2)
    $gb = [Px]::Grab($r.L + 6, $mid, 1, 1); $g = $gb.GetPixel(0, 0); $gb.Dispose()
    $ink = InkIn ($r.L + 8) ($r.T + 6) ([int](($r.R - $r.L) / 2) - 16) ($r.B - $r.T - 12) $g
    $c = Ratio $ink $g
    Log "C324 offer-midnight-light window=$($r.R - $r.L)x$($r.B - $r.T) ground=$(Hex $g) label=$(Hex $ink) contrast=$c"
    Crop 'offer-midnight-light' ($r.L - 20) ($r.T - 20) ($r.R - $r.L + 40) ($r.B - $r.T + 40) | Out-Null
  }
  Check 'the offer comes and the label of its plain button reads against the button (4.5 : 1 or more)' ($c -ge 4.5) "contrast $c : 1"
  [G]::Press(0x1B); Start-Sleep -Milliseconds 600
}
if ($Part -match 'U') {
  Case 'the update card with its two buttons: midnight, light mode'
  SetLook 'midnight' 'light'
  PfQuit
  $v = [version]((& "$PfBin\pecofence-cli.exe" describe 2>$null | Out-String) | ConvertFrom-Json).cli
  $next = "$($v.Major).$($v.Minor).$($v.Build + 1)"
  $feed = Start-Process powershell.exe -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', 'C:\pf\kit\assets\serve-update.ps1', '-Port', '8721', '-Tag', "v$next" -WindowStyle Hidden -PassThru
  Remove-Item (CfgFile 'notices.json') -ErrorAction SilentlyContinue
  # The setup edition's card has two buttons: its uninstaller beside the program says which edition this is.
  Set-Content "$PfApp\unins000.exe" 'test'
  $env:PECOFENCE_UPDATE_URL = 'http://127.0.0.1:8721/repos/DayuanJiang/PecoFence/releases/latest'
  $env:PECOFENCE_TEST_UPDATE_MS = '8000,600000,6000,3000'
  PfStartPlain
  Pf settings set featureTips false | Out-Null
  CardCross
  [G]::MoveTo(700, 450)
  $t = ''
  for ($i = 0; $i -lt 90 -and $t -notmatch [regex]::Escape($next); $i++) { Start-Sleep -Seconds 1; $t = NoticeTitle }
  $c = CardLook 'update-midnight-light' 2
  Shot 'update-midnight-light-screen'
  $line = @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'update card shown' } | Select-Object -Last 1) -replace '^\S+\s+\S+\s+\S+\s+', ''
  Check "the update card of $next shows and its title reads against the card (4.5 : 1 or more)" ($t -match [regex]::Escape($next) -and $c -ge 4.5) "title='$t' contrast $c : 1; $line"
  CardCross
  PfQuit
  Remove-Item "$PfApp\unins000.exe" -ErrorAction SilentlyContinue
  Remove-Item Env:\PECOFENCE_UPDATE_URL, Env:\PECOFENCE_TEST_UPDATE_MS -ErrorAction SilentlyContinue
  if ($feed) { Stop-Process -Id $feed.Id -Force -ErrorAction SilentlyContinue }
}
