# 插件的轻量层, containers (PecoFence 0.5.7): a row with children is a CSS flexbox container.
#
# Part demo (the default), with the kit's test plugins of assets/plugin-flex:
#   the pointer in a card: a click on a text with only a tip and on a plain text goes to the card,
#   a click on a button (a text with an id) to the button, a text box is typed in where it
#   stands and the plugin gets what was typed; the plate is the card's under a text without
#   an id; the tip is the text's own, else the card's; the card's entry is in the right-click
#   menu from anywhere in the card; hover: "event" on the card tells of the pointer coming and
#   going; a box in a container that is typed in stays open with its text and stands in its
#   new place when the fence is made narrower (the popup, as it opens while a screen reader
#   runs, closes with its text there), and it closes with its text when the view has no such
#   box any more; a container that holds a row with a
#   look under the pointer is not shown and the fence says why; a row of cells in a card: its
#   button is clicked, its slider is set, the wheel over a row that takes it and over the card,
#   a row dragged out of the card; a plugin that declares less than 0.5.7 gets one line;
#   a build made before the release's version commit reports the release before and counts as
#   0.5.7 for a plugin, so the test plugins, which declare 0.5.7, run in it, and a copy that
#   declares the version after that does not start;
#   a button with a glyph and words at the right end of a row in a grid is drawn as the same
#   button at top level (its glyph once, its words whole);
#   frames of hovering compute no boxes. Pictures of the two lines of text.
# Part examples (--extra <folder with translator-before, translator-after, calendar-before,
#   calendar-after, cards-before, cards-after, devices.json>): the three examples of the plan in
#   copies of their plugins. The Translator's two boxes side by side from 432 DIPs and stacked
#   under it, a sentence translated from the source box (needs the internet); the calendar's
#   grid, a day chosen, the wheel's stops in a fence 150 DIPs tall; the cards of pull request
#   #53 of the store with a stand-in for the author's local service: a card's details, its
#   menu, the top bar under the pointer. Pictures before and after. With --var Frames=1 (a
#   release build): the frames of each example while the pointer glides over it, while it is
#   shown again and while its edge is dragged, from the log's "script frame" lines.
#   run.sh --bin target/wintest-bin-debug [--var Part=examples --extra <folder>] [--var Scale=150] tests/plugin-flex.ps1
$Assets = 'C:\pf\kit\assets\plugin-flex'
if (-not "$Part") { $Part = 'demo' }
if (-not "$Scale") { $Scale = '100' }
$K = [double]$Scale / 100.0
$script:Config = "$PfApp\config"

Add-Type -ReferencedAssemblies System.Drawing @'
using System; using System.Drawing; using System.Drawing.Imaging; using System.Runtime.InteropServices; using System.Security.Cryptography;
public static class PxHash {
  public static string Of(Bitmap b) {
    var d = b.LockBits(new Rectangle(0, 0, b.Width, b.Height), ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
    var a = new byte[b.Width * b.Height * 4]; Marshal.Copy(d.Scan0, a, 0, a.Length); b.UnlockBits(d);
    using (var s = SHA256.Create()) return BitConverter.ToString(s.ComputeHash(a)).Replace("-", "").ToLower();
  }
}
'@
function WaitOut([string]$fid, $pattern, $sec = 8) {
  for ($n = 0; $n -lt $sec * 4; $n++) { if ((FenceOut $fid) -match $pattern) { return $true }; Start-Sleep -Milliseconds 250 }
  return $false
}
function Ev([string]$fid) { return @((FenceOut $fid) -split "`n" | Where-Object { $_ -like 'event:*' })[0] }
function CellRects($w) {
  $v = DumpVal $w 'script_cells'
  if (-not $v -or $v -eq '-') { return @() }
  return @($v -split ';' | ForEach-Object { $pair = $_ -split ':'; $n = $pair[1] -split ','
    [pscustomobject]@{ i = [int]$pair[0]; l = [double]$n[0]; t = [double]$n[1]; r = [double]$n[2]; b = [double]$n[3] } })
}
# Row row of the fence titled title as drawn now (content DIPs); rows count in document order.
function Hit($title, $row) { $w = DumpOf $title 5; return @(CellRects $w | Where-Object { $_.i -eq $row * 100 }) | Select-Object -First 1 }
function Hits($title) { $w = DumpOf $title 5; return @(CellRects $w) }
# A point of the fence's content (DIPs) on screen (px).
function Pt($title, $x, $y) {
  $w = DumpOf $title 5
  return @([int]($w.l + [double](DumpVal $w 'content_x') + $x * $K), [int]($w.t + [double](DumpVal $w 'content_y') + $y * $K))
}
function HitPt($title, $row, $fx = 0.5, $fy = 0.5) {
  $r = Hit $title $row
  if (-not $r) { Log "no area of row $row in $title"; return $null }
  return Pt $title ($r.l + ($r.r - $r.l) * $fx) ($r.t + ($r.b - $r.t) * $fy)
}
# A click on row row: the pointer goes there first and the row is looked up again (a view that
# says where the pointer is may move its rows when the pointer arrives).
function ClickHit($title, $row, $fx = 0.5, $fy = 0.5) {
  $p = HitPt $title $row $fx $fy
  if (-not $p) { return $false }
  [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 600
  $p = HitPt $title $row $fx $fy
  if (-not $p) { return $false }
  [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 700
  return $true
}
function Near($a, $b, $by = 1.0) { return [math]::Abs($a - $b) -le $by }
function FenceShot([string]$fid, [string]$name) { $r = (FenceGet $fid).windowRect; ParkMouse; Start-Sleep -Milliseconds 600; (Crop $name ($r.x - 8) ($r.y - 8) ($r.w + 16) ($r.h + 16)).Dispose() }
# The infotip PecoFence shows now (OCR of its window), '' when none is up.
function TipText($name) {
  $tip = @([W]::Tops('tooltips_class32') | Where-Object { [W]::ProcOf($_) -eq 'pecofence' }) | Select-Object -First 1
  if (-not $tip) { return '' }
  $r = Rect $tip
  return (OcrText $r.L $r.T ($r.R - $r.L) ($r.B - $r.T) $name)
}
function HoverTip($x, $y, $name) {
  ParkMouse; Start-Sleep -Milliseconds 400
  [G]::MoveTo($x - 3, $y); Start-Sleep -Milliseconds 120; [G]::MoveTo($x, $y)
  for ($i = 0; $i -lt 12; $i++) { Start-Sleep -Milliseconds 300; $t = TipText $name; if ($t) { return $t } }
  return ''
}
# The "script frame" lines of fence fid in the log from byte pos on: the frames' times (ms) and
# how many of them computed boxes.
function Frames([long]$pos, [string]$fid) {
  Start-Sleep -Milliseconds 600
  $fs = [IO.File]::Open((PfLogPath), 'Open', 'Read', 'ReadWrite'); $fs.Position = $pos
  $sr = New-Object IO.StreamReader($fs, [Text.Encoding]::UTF8); $buf = $sr.ReadToEnd(); $sr.Close()
  $ms = @(); $computed = 0
  foreach ($m in [regex]::Matches($buf, "script frame fence=$fid ms=([\d.]+) rows=(\d+) computed=(\d+)")) {
    if ([int]$m.Groups[2].Value -gt 0) { $ms += [double]$m.Groups[1].Value; $computed += [int]$m.Groups[3].Value }
  }
  return [pscustomobject]@{ ms = $ms; computed = $computed }
}
function Stat($list) {
  $a = @($list | Sort-Object); if (-not $a.Count) { return 'n=0' }
  return "n=$($a.Count) median=$($a[[int][math]::Floor(($a.Count - 1) / 2)]) p95=$($a[[int][math]::Floor(($a.Count - 1) * 0.95)]) worst=$($a[-1])"
}
function Size($w, $h) { return "$([int]($w * $K)),$([int]([math]::Min($h * $K, 840)))" }

if ($Part -eq 'demo') {
  Case 'setup'
  CloseWindows
  PfPlacePlugin "$Assets\flexdemo" 'flexdemo'; PfPlacePlugin "$Assets\flexold" 'flexold'; PfPlacePlugin "$Assets\flexcells" 'flexcells'; PfPlacePlugin "$Assets\flexblur" 'flexblur'; PfPlacePlugin "$Assets\flexbutton" 'flexbutton'
  # The floor: what this build reports, what it counts as for a plugin's minPecoFence
  # (plugins::running_version in the program), and a copy of the test plugin that declares
  # the version after that.
  # (The build's files are in $PfBin until the first start copies them.)
  $reported = [version]("$(& "$PfBin\pecofence-cli.exe" --version | Out-String)" -replace '[^\d.]', '')
  $counts = if ($reported -lt [version]'0.5.7') { [version]'0.5.7' } else { $reported }
  $next = "$($counts.Major).$($counts.Minor).$($counts.Build + 1)"
  Remove-Item 'C:\pf\run\flexnext' -Recurse -Force -ErrorAction SilentlyContinue
  Copy-Item "$Assets\flexdemo" 'C:\pf\run\flexnext' -Recurse -Force
  $mj = Get-Content 'C:\pf\run\flexnext\plugin.json' -Raw -Encoding UTF8
  $mj = $mj -replace '("minPecoFence":\s*)"[^"]*"', ('$1"' + $next + '"') -replace '("id":\s*)"flexdemo"', '$1"flexnext"'
  [IO.File]::WriteAllText('C:\pf\run\flexnext\plugin.json', $mj)
  PfPlacePlugin 'C:\pf\run\flexnext' 'flexnext'
  PfStart -Lang en -Script (DumpScript 400 30 3000) -LogLevel 'pecofence=debug,pecofence::script_frame=trace'
  Pf settings set tools.enabled true | Out-Null
  Pf settings set theme light | Out-Null
  ClearFences | Out-Null
  $script:D = PfPluginFence 'Flex' "60,20,$(Size 420 520)" 'flexdemo'
  Check "this build reports $reported and counts as $counts for a plugin: the test plugin, which declares 0.5.7, runs and its view shows" ((WaitOut $script:D 'event: -' 15) -and $counts -ge [version]'0.5.7') "$(Ev $script:D)"
  $nf = PfPluginFence 'Next' "500,20,$(Size 300 120)" 'flexnext'; Start-Sleep -Seconds 3
  $refused = @(Get-Content (PfLogPath) | Where-Object { $_ -match 'plugins: not started, it needs a newer PecoFence' -and $_ -match 'flexnext' }) | Select-Object -Last 1
  Check "a copy that declares $next does not start: it needs a newer PecoFence" ($refused -and "$(FenceOut $nf)" -notmatch 'event: -') "out='$(FenceOut $nf)' $refused"
  Pf fence delete $nf | Out-Null
  ParkMouse; Start-Sleep -Seconds 1
  FenceShot $script:D 'demo'

  Case 'where the rows stand'
  $card = Hit 'Flex' 2; $tip = Hit 'Flex' 3; $btn = Hit 'Flex' 4; $box = Hit 'Flex' 5; $left = Hit 'Flex' 10; $right = Hit 'Flex' 11
  Check 'the card, the text with a tip, the button, the box and the line of two are drawn' ($card -and $tip -and $btn -and $box -and $left -and $right) (($(Hits 'Flex') | ForEach-Object { "$($_.i)=$($_.l),$($_.t),$($_.r),$($_.b)" }) -join ' ')
  # A top-level container starts at the text's left edge and ends as far from the right one
  # (fence_chrome.rs: TEXT_LEFT, 16); the fence is 420 DIPs wide.
  Check 'the card spans the fence''s rows (from the text''s left edge, 16 DIPs at each side) and holds its rows' ((Near $card.l 16) -and (Near $card.r (420 - 16)) -and $tip.l -gt $card.l -and $tip.r -lt $card.r -and $box.b -lt $card.b -and $tip.t -gt $card.t) "card $($card.l),$($card.t),$($card.r),$($card.b); text $($tip.l),$($tip.t),$($tip.r),$($tip.b)"
  Check 'the button is as wide as its text and its padding, not as the card' (($btn.r - $btn.l) -lt 140 -and ($btn.r - $btn.l) -gt 50) "button $($btn.l) to $($btn.r)"
  Check 'left and right stand side by side, 8 DIPs apart, equally wide' ((Near $left.t $right.t 0.1) -and (Near ($right.l - $left.r) 8 0.6) -and (Near ($left.r - $left.l) ($right.r - $right.l) 0.6)) "left $($left.l)-$($left.r) right $($right.l)-$($right.r)"

  Case 'a click goes to the first row upward that takes one'
  ClickHit 'Flex' 3 | Out-Null
  Check 'a click on the text with only a tip: the card' (WaitOut $script:D 'event: click card') (Ev $script:D)
  ClickHit 'Flex' 4 | Out-Null
  Check 'a click on the button: the button' (WaitOut $script:D 'event: click own') (Ev $script:D)
  # The plain text has no area of its own: a point of the card under the box.
  $p = Pt 'Flex' (($card.l + $card.r) / 2) ($box.b + 16)
  [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 700
  Check 'a click on the plain text of the card: the card' (WaitOut $script:D 'event: click card') (Ev $script:D)
  ClickHit 'Flex' 11 | Out-Null
  Check 'a click on "right": right' (WaitOut $script:D 'event: click right') (Ev $script:D)

  Case 'a click on the box in the card: it is typed in where it stands'
  $want = Hit 'Flex' 5; $a = Pt 'Flex' $want.l $want.t; $b = Pt 'Flex' $want.r $want.b
  ClickHit 'Flex' 5 | Out-Null
  $ed = OwnBox 'Flex' 5
  # The caret of the open box, in screen px: "x,y,height".
  $c = @("$(DumpVal (DumpOf 'Flex' 5) 'box_caret')" -split ',' | Where-Object { $_ -match '^-?\d+$' } | ForEach-Object { [int]$_ })
  Check 'the box is typed in on the fence, its caret inside the box' ($ed -eq '5' -and $c.Count -eq 3 -and $c[0] -ge $a[0] -and $c[0] -le $b[0] -and $c[1] -ge $a[1] -and ($c[1] + $c[2]) -le ($b[1] + 2) -and @([W]::Tops('PecoFence.Rename')).Count -eq 0) "the open box's row '$ed'; caret $($c -join ','); box $($a[0]),$($a[1]),$($b[0]),$($b[1])"
  [G]::Type('typed in the card'); Start-Sleep -Milliseconds 300
  [G]::Press(0x0D); Start-Sleep -Milliseconds 800
  Check 'Enter: the plugin gets the text with the box''s id' ((WaitOut $script:D 'event: text box \|.*box=typed in the card') -and (NoOwnBox 'Flex' 3)) (Ev $script:D)

  Case 'the plate, the tip, the menu, hover: "event"'
  ParkMouse; Start-Sleep -Seconds 1
  # A strip of the card's own padding at its top left: the plate shows there, the pointer and its tip stand elsewhere.
  $c0 = Pt 'Flex' ($card.l + 3) ($card.t + 2); $cw = [int](60 * $K); $ch = [int](5 * $K)
  $rest = [PxHash]::Of([Px]::Grab($c0[0], $c0[1], $cw, $ch))
  $p = HitPt 'Flex' 3 0.8; [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 450
  $overTip = [PxHash]::Of([Px]::Grab($c0[0], $c0[1], $cw, $ch))
  Check 'hover: "event" on the card: the plugin hears enter with the card''s id' (WaitOut $script:D 'hover: enter card') (Ev $script:D)
  $q = Pt 'Flex' ($card.r - 30) ($box.b + 16); [G]::MoveTo($q[0], $q[1]); Start-Sleep -Milliseconds 450
  $overPlain = [PxHash]::Of([Px]::Grab($c0[0], $c0[1], $cw, $ch))
  Check 'the pointer on a text without an id: the card wears the plate, the same over the text with a tip and over the plain text' ($overTip -ne $rest -and $overTip -eq $overPlain) "rest $($rest.Substring(0, 8)) over the tip text $($overTip.Substring(0, 8)) over the plain text $($overPlain.Substring(0, 8))"
  Check 'no leave while the pointer stays in the card' ((FenceOut $script:D) -match 'hover: enter card') (Ev $script:D)
  $t1 = HoverTip $p[0] $p[1] 'tip-own'
  Check 'the tip over the text with a tip: the text''s own' ($t1 -match "text.s tip") "tip='$t1'"
  $pb = HitPt 'Flex' 4
  $t2 = HoverTip $pb[0] $pb[1] 'tip-card'
  Check 'the tip over the button, which has none: the card''s' ($t2 -match "card.s tip") "tip='$t2'"
  ParkMouse; Start-Sleep -Milliseconds 600
  Check 'the pointer off the card: leave' (WaitOut $script:D 'hover: leave') (Ev $script:D)
  [G]::RClick($pb[0], $pb[1]); $m = MenuWin 5
  $texts = if ($m -ne [IntPtr]::Zero) { MenuTexts $m } else { '' }
  Check 'a right-click on the button: the card''s entry is in the menu' ($texts -match "The card.s entry") $texts
  if ($m -ne [IntPtr]::Zero) { MenuPick "The card.s entry" $m | Out-Null; Start-Sleep -Milliseconds 800 }
  Check 'the entry sends command with the card''s id as its row' (WaitOut $script:D 'event: command entry via menu row card') (Ev $script:D)
  CloseMenus

  Case 'a to-do and a blurred text in the card'
  ParkMouse; Start-Sleep -Milliseconds 600
  $secret = Hit 'Flex' 8
  $s0 = Pt 'Flex' $secret.l $secret.t; $sw = [int](($secret.r - $secret.l) * $K); $sh = [int](($secret.b - $secret.t) * $K)
  $hidden = [PxHash]::Of([Px]::Grab($s0[0], $s0[1], $sw, $sh))
  $sp = HitPt 'Flex' 8 0.9; [G]::MoveTo($sp[0], $sp[1]); Start-Sleep -Milliseconds 700
  $sharp = [PxHash]::Of([Px]::Grab($s0[0], $s0[1], $sw, $sh))
  (Crop 'secret-under-the-pointer' $s0[0] $s0[1] $sw $sh).Dispose()
  ParkMouse; Start-Sleep -Milliseconds 900
  $again = [PxHash]::Of([Px]::Grab($s0[0], $s0[1], $sw, $sh))
  (Crop 'secret-blurred' $s0[0] $s0[1] $sw $sh).Dispose()
  Check 'the blurred text is sharp only while the pointer is on it' ($hidden -ne $sharp -and $hidden -eq $again) "blurred $($hidden.Substring(0, 8)) under the pointer $($sharp.Substring(0, 8)) after $($again.Substring(0, 8))"
  ClickHit 'Flex' 7 | Out-Null
  Check 'a click on the to-do ticks it and the plugin gets change with its id' (WaitOut $script:D 'event: change todo=True|event: change todo=true') (Ev $script:D)

  Case 'frames of hovering compute no boxes'
  ParkMouse; Start-Sleep -Seconds 1
  $pos = StepPos
  $s = Pt 'Flex' 40 20; $e2 = Pt 'Flex' 300 ($card.b + 30)
  Glide $s[0] $s[1] $e2[0] $e2[1] 40 40
  ParkMouse; Start-Sleep -Seconds 1
  $f = Frames $pos $script:D
  # The plugin shows a new first row at enter and leave: its container is as it was.
  Check 'the pointer glided over the card and the line of two: frames were drawn, no boxes computed' ($f.ms.Count -ge 3 -and $f.computed -eq 0) "$(Stat $f.ms); boxes computed $($f.computed)"

  Case 'the open box of a container when the fence is made narrower, and when its row leaves the view'
  ClickHit 'Flex' 5 | Out-Null
  $ed = OwnBox 'Flex' 5
  [G]::Type('the second text'); Start-Sleep -Milliseconds 300
  Pf fence move $script:D --rect "60,20,$(Size 300 520)" | Out-Null; Start-Sleep -Seconds 2
  # The box stays open and goes with its row, as a text field of a page keeps the keyboard when
  # the window is made narrower: its caret stands inside the box where the box is now.
  $now = Hit 'Flex' 5; $a = Pt 'Flex' $now.l $now.t; $b = Pt 'Flex' $now.r $now.b
  $c = @("$(DumpVal (DumpOf 'Flex' 5) 'box_caret')" -split ',' | Where-Object { $_ -match '^-?\d+$' } | ForEach-Object { [int]$_ })
  $text = (@('the second text'.ToCharArray() | ForEach-Object { '{0:x}' -f [int]$_ }) -join ',')
  Check 'the fence made narrower: the box stays open with its text, its caret inside the box where it stands now' ($ed -eq '5' -and (OwnBox 'Flex' 2) -eq '5' -and (OwnBoxText 'Flex') -eq $text -and $c.Count -eq 3 -and $c[0] -ge $a[0] -and $c[0] -le $b[0] -and $c[1] -ge $a[1] -and ($c[1] + $c[2]) -le ($b[1] + 2)) "the open box's row '$(OwnBox 'Flex' 1)', its text '$(OwnBoxText 'Flex')'; caret $($c -join ','); box $($a[0]),$($a[1]),$($b[0]),$($b[1])"
  FenceShot $script:D 'demo-narrow'
  [G]::Type('!'); [G]::Press(0x0D); Start-Sleep -Milliseconds 800
  Check 'typed on and closed with Enter there: the plugin has the text' ((WaitOut $script:D 'box=the second text!') -and (NoOwnBox 'Flex' 3)) (Ev $script:D)
  Pf fence move $script:D --rect "60,20,$(Size 420 520)" | Out-Null; Start-Sleep -Seconds 2
  # The popup (as it opens while a screen reader runs: the steps set Windows' flag) cannot go
  # with its row: it closes with its text when the box under it moves.
  [G]::SystemParametersInfoW(0x47, 1, [NullString]::Value, 2) | Out-Null
  ClickHit 'Flex' 5 | Out-Null
  $pop = WaitWin 'PecoFence.Rename' 5
  [G]::Type('the popup text'); Start-Sleep -Milliseconds 300
  Pf fence move $script:D --rect "60,20,$(Size 300 520)" | Out-Null
  Check 'the popup: the fence made narrower closes it and the plugin has the text' ($pop -ne [IntPtr]::Zero -and (WaitGoneWin 'PecoFence.Rename' 4) -and (WaitOut $script:D 'box=the popup text')) (Ev $script:D)
  Check 'the log says why it closed' ([bool](PfWaitLog "the text box in a container moved and closes with its text|the box typed in: its place is gone, it ends" 5)) ''
  [G]::SystemParametersInfoW(0x47, 0, [NullString]::Value, 2) | Out-Null
  Pf fence move $script:D --rect "60,20,$(Size 420 520)" | Out-Null; Start-Sleep -Seconds 2
  ClickHit 'Flex' 10 | Out-Null
  Check 'a click on "left" (the box leaves the view in six seconds)' (WaitOut $script:D 'event: click left') (Ev $script:D)
  ClickHit 'Flex' 5 | Out-Null
  $ed = OwnBox 'Flex' 3
  [G]::Type('the third text'); Start-Sleep -Milliseconds 300
  Check 'the view without the box: the box closes and the plugin has the text' ($ed -eq '5' -and (NoOwnBox 'Flex' 9) -and (WaitOut $script:D 'box=the third text')) (Ev $script:D)
  Check 'the view shows that the box is gone' ((FenceOut $script:D) -match 'the box is gone') ''

  Case 'the two lines of text'
  Check 'a container that holds a row with a look under the pointer is not shown: the fence says why, the rest shows' ((FenceOut $script:D) -match 'This part cannot be shown: hover inside a container') ((FenceOut $script:D) -split "`n" | Select-Object -Last 1)
  Check 'the log names it' ([bool](PfWaitLog 'plugin view: a container is not shown' 3)) ''
  FenceShot $script:D 'line-refused-en'
  $script:O = PfPluginFence 'Old' "520,20,$(Size 420 200)" 'flexold'
  Check 'a plugin that declares 0.5.0 and shows a container: one line, no view' (WaitOut $script:O '^This view uses containers: plugin\.json must say minPecoFence 0\.5\.7\.$' 10) (FenceOut $script:O)
  FenceShot $script:O 'line-floor-en'
  # The lines are made when a view is shown: new fences in Chinese.
  Pf fence delete $script:O | Out-Null; Pf fence delete $script:D | Out-Null
  Pf settings set language zh-CN | Out-Null; Start-Sleep -Seconds 2
  $script:D = PfPluginFence 'Flex' "60,20,$(Size 420 520)" 'flexdemo'
  $script:O = PfPluginFence 'Old' "520,20,$(Size 420 200)" 'flexold'
  Check 'the two lines in Chinese' ((WaitOut $script:O '这个视图用了容器：plugin\.json 的 minPecoFence 要写 0\.5\.7' 8) -and (WaitOut $script:D '这部分显示不了：hover inside a container' 8)) "$(FenceOut $script:O)"
  FenceShot $script:O 'line-floor-zh'; FenceShot $script:D 'line-refused-zh'
  Pf settings set language en | Out-Null

  Case 'cells, the wheel and a drag out inside a container'
  Pf fence delete $script:O | Out-Null; Start-Sleep -Seconds 1
  $script:C = PfPluginFence 'Cells' "520,20,$(Size 420 260)" 'flexcells'
  Check 'a card that holds a row of cells shows' (WaitOut $script:C 'event: - \| vol=0\.40 count=0' 10) (FenceOut $script:C)
  ParkMouse; Start-Sleep -Seconds 1
  $cellOf = { param($row, $cell) $w = DumpOf 'Cells' 5; @(CellRects $w | Where-Object { $_.i -eq $row * 100 + $cell }) | Select-Object -First 1 }
  $card = Hit 'Cells' 1; $c1 = & $cellOf 2 0; $vol = & $cellOf 2 1; $n = Hit 'Cells' 3; $file = Hit 'Cells' 4
  Check 'the button, the slider, the counter and the row to drag are drawn inside the card' ($card -and $c1 -and $vol -and $n -and $file -and $c1.l -gt $card.l -and $vol.r -lt $card.r -and $file.b -lt $card.b) (($(Hits 'Cells') | ForEach-Object { "$($_.i)=$($_.l),$($_.t),$($_.r),$($_.b)" }) -join ' ')
  $p = Pt 'Cells' (($c1.l + $c1.r) / 2) (($c1.t + $c1.b) / 2)
  [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 500; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 700
  Check 'a click on the button of the row of cells: the button, not the card' (WaitOut $script:C 'event: click c1') (Ev $script:C)
  $p = Pt 'Cells' ($vol.l + ($vol.r - $vol.l) * 0.75) (($vol.t + $vol.b) / 2)
  [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 700
  Check 'a press at three quarters of the slider sets it there' (WaitOut $script:C 'event: change vol \| vol=0\.7\d') (Ev $script:C)
  $p = Pt 'Cells' (($n.l + $n.r) / 2) (($n.t + $n.b) / 2)
  [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 500
  [CW]::Wheel(1); Start-Sleep -Milliseconds 300; [CW]::Wheel(1); Start-Sleep -Milliseconds 500
  Check 'the wheel over the row that takes it: two steps to that row' (WaitOut $script:C 'event: wheel n \d \|.* count=2') (Ev $script:C)
  # The plain text has no area of its own: a point of the card under the row to drag.
  $p = Pt 'Cells' (($card.l + $card.r) / 2) ($file.b + 14)
  [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 500
  [CW]::Wheel(-1); Start-Sleep -Milliseconds 600
  Check 'the wheel over a plain text of the card: the card takes it' (WaitOut $script:C 'event: wheel tools -1') (Ev $script:C)
  $p = Pt 'Cells' (($c1.l + $c1.r) / 2) (($c1.t + $c1.b) / 2)
  [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 500
  [CW]::Wheel(1); Start-Sleep -Milliseconds 600
  Check 'the wheel over the button, which does not take it: the card' (WaitOut $script:C 'event: wheel tools 1') (Ev $script:C)
  $p = Pt 'Cells' (($file.l + $file.r) / 2) (($file.t + $file.b) / 2)
  DragTo $p[0] $p[1] ($p[0] + [int](60 * $K)) ($p[1] + [int](200 * $K))
  Check 'the row dragged out of the card: its plugin hears of the end of the drag' (WaitOut $script:C 'event: dragend file (true|false)') (Ev $script:C)
  FenceShot $script:C 'cells-in-a-card'

  Case 'a text in a container that a later view blurs'
  # The boxes of a container are kept for its content, and a view that only turns a text's blur on has the
  # same content: the kept box had no text for the blur to draw, and the row was blank (found 2026-12-18).
  $script:B = PfPluginFence 'Blur' "520,$([int](300 * $K)),$(Size 420 200)" 'flexblur'
  Check 'the test plugin shows two texts in containers, not blurred' (WaitOut $script:B 'event: blur off' 10) (FenceOut $script:B)
  ParkMouse; Start-Sleep -Milliseconds 800
  # The ink of row row: the pixels far from the first pixel of their column (the area's first row is the plate).
  function InkOf($row) {
    $r = Hit 'Blur' $row; $p = Pt 'Blur' $r.l $r.t; $gw = [int](($r.r - $r.l) * $K); $gh = [int](($r.b - $r.t) * $K)
    $g = [Px]::Grab($p[0], $p[1], $gw, $gh); $px = [Px]::Pixels($g); $g.Dispose(); $n = 0
    for ($y = 1; $y -lt $gh; $y++) {
      for ($x = 0; $x -lt $gw; $x++) {
        $a = $px[$y * $gw + $x]; $b = $px[$x]
        $far = [math]::Abs((($a -shr 16) -band 255) - (($b -shr 16) -band 255)) + [math]::Abs((($a -shr 8) -band 255) - (($b -shr 8) -band 255)) + [math]::Abs(($a -band 255) - ($b -band 255))
        if ($far -gt 40) { $n++ }
      }
    }
    return $n
  }
  $sharp = @((InkOf 2), (InkOf 4))
  ClickHit 'Blur' 0 | Out-Null
  $on = WaitOut $script:B 'event: blur on'
  ParkMouse; Start-Sleep -Milliseconds 900
  $smudge = @((InkOf 2), (InkOf 4))
  FenceShot $script:B 'blur-turned-on'
  Check 'after the view that blurs them the two texts show as smudges' ($on -and $sharp[0] -gt 100 -and $sharp[1] -gt 50 -and $smudge[0] -gt 30 -and $smudge[1] -gt 15) "ink of the text cut to an ellipsis and of the plain text: sharp $($sharp -join ', '), blurred $($smudge -join ', ')"
  Pf fence delete $script:B | Out-Null

  Case 'a button with a glyph and words in a grid'
  # A row of cells is measured first and gets its box then, whose edges are put on whole pixels: a box a
  # fraction of a pixel narrower than the button made the button lay its label out again, cut, with the glyph
  # a second time among the words (found 2026-12-19 in the store's pc-status at 150 %: "Open Task Manag…").
  # The box is narrower only at a scale that is not whole (--var Scale=150): at 100 % a button measures whole
  # pixels, and this case passed before the fix too.
  ClearFences | Out-Null
  $script:G = PfPluginFence 'Buttons' "60,20,$(Size 420 560)" 'flexbutton'
  Check 'the test plugin shows six buttons at top level and the same six in a grid' (WaitOut $script:G 'event: buttons' 10) (FenceOut $script:G)
  ParkMouse; Start-Sleep -Milliseconds 800
  # The columns of a button's area that hold ink (its glyph and its words), from its left edge.
  function InkCols($row, $wide) {
    $r = Hit 'Buttons' $row; $p = Pt 'Buttons' $r.l $r.t
    $g = [Px]::Grab($p[0], $p[1], $wide, [int](($r.b - $r.t) * $K)); $ink = [Px]::Ink($g, 0, $g.Height - 1); $g.Dispose()
    return @($ink | ForEach-Object { $_ -ge 60 })
  }
  $off = @(); $inked = @()
  for ($n = 0; $n -lt 6; $n++) {
    $a = Hit 'Buttons' (1 + 2 * $n); $b = Hit 'Buttons' (15 + 3 * $n)
    if (-not $a -or -not $b) { $off += 999; continue }
    $wide = [int]([math]::Min($a.r - $a.l, $b.r - $b.l) * $K) - 2
    $ca = InkCols (1 + 2 * $n) $wide; $cb = InkCols (15 + 3 * $n) $wide
    # (A column counts where one has ink and the other has none there nor beside it: the two stand a
    # fraction of a pixel apart, which moves the edge of a letter by a column.)
    $near = { param($c, $x) $c[$x] -or ($x -gt 0 -and $c[$x - 1]) -or ($x + 1 -lt $wide -and $c[$x + 1]) }
    $d = 0; for ($x = 0; $x -lt $wide; $x++) { if (($ca[$x] -and -not (& $near $cb $x)) -or ($cb[$x] -and -not (& $near $ca $x))) { $d++ } }
    $off += $d; $inked += @($ca | Where-Object { $_ }).Count
  }
  FenceShot $script:G 'buttons-in-a-grid'
  Check 'each button in the grid is drawn as the same button at top level: its glyph once, its words whole' (@($off | Where-Object { $_ -gt 12 }).Count -eq 0 -and @($inked | Where-Object { $_ -lt 20 }).Count -eq 0) "columns of ink that differ, by button: $($off -join ', '); columns with ink at top level: $($inked -join ', ')"
  Check 'no errors in the log' (@(PfLogErrors).Count -eq 0) ((PfLogErrors) -join ' | ')
}

if ($Part -eq 'examples') {
  Case 'setup'
  CloseWindows
  [G]::SystemParametersInfoW(0x25, 1, [NullString]::Value, 3) | Out-Null
  $AnimWas = [Anim]::Get(); [Anim]::Set($true)
  foreach ($n in 'translator-before', 'translator-after', 'calendar-before', 'calendar-after', 'cards-before', 'cards-after') { PfPlacePlugin "$PfExtra\$n" $n }
  # The author's local service of the cards plugin: a stand-in that answers with five devices.
  $svc = Start-Process powershell.exe -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "$Assets\json-service.ps1", '-Port', '19215', '-File', "$PfExtra\devices.json" -WindowStyle Hidden -PassThru
  PfStart -Lang en -Script (DumpScript 400 40 3000) -LogLevel 'pecofence=debug,pecofence::script_frame=trace'
  Pf settings set tools.enabled true | Out-Null
  Pf settings set theme light | Out-Null
  ClearFences | Out-Null
  Log "the program reports $(Pf --version); the examples declare 0.5.7"
  $fr = @{}
  # The frames of fence fid (titled title, w wide) while the pointer glides over it and while
  # its right edge is dragged 150 px narrower and back.
  function Moving([string]$name, [string]$title, [string]$fid, [switch]$Before) {
    ParkMouse; Start-Sleep -Seconds 1
    $r = (FenceGet $fid).windowRect
    $pos = StepPos
    Glide ($r.x + 60) ($r.y + 50) ($r.x + 60) ($r.y + $r.h - 20) 50 40
    Glide ($r.x + $r.w - 80) ($r.y + $r.h - 20) ($r.x + $r.w - 80) ($r.y + 50) 50 40
    ParkMouse; Start-Sleep -Seconds 1
    $h = Frames $pos $fid
    $pos = StepPos
    $edge = $r.x + $r.w + 1; $mid = $r.y + [int]($r.h / 2)
    [G]::MoveTo($edge, $mid); Start-Sleep -Milliseconds 300
    MDown; Nap 200
    Glide $edge $mid ($edge - 150) $mid 40 50
    Glide ($edge - 150) $mid $edge $mid 40 50
    Nap 300; MUp; Start-Sleep -Seconds 1; ParkMouse
    $e = Frames $pos $fid
    $p95 = { param($l) $a = @($l | Sort-Object); if ($a.Count) { $a[[int][math]::Floor(($a.Count - 1) * 0.95)] } else { 99 } }
    $w2 = (FenceGet $fid).windowRect.w
    if ($Before) {
      # The plugin as it is without containers, for comparison: its numbers only.
      Check "$name frames (for comparison), the pointer gliding over it and its edge dragged" ($h.ms.Count -gt 5 -and $e.ms.Count -gt 20) "gliding $(Stat $h.ms); edge $(Stat $e.ms); width $($r.w) then $w2"
      return
    }
    Check "$name frames, the pointer gliding over it: the 95th percentile under 1.7 ms" ((& $p95 $h.ms) -lt 1.7 -and $h.ms.Count -gt 5) "$(Stat $h.ms); boxes computed $($h.computed)"
    Check "$name frames, its edge dragged: the 95th percentile under 1.7 ms, the boxes computed as the width changed" ((& $p95 $e.ms) -lt 1.7 -and $e.ms.Count -gt 20 -and $e.computed -gt 20) "$(Stat $e.ms); boxes computed $($e.computed); width $($r.w) then $w2"
  }

  Case 'the Translator: two boxes side by side'
  $script:TB = PfPluginFence 'Translator before' "40,20,$(Size 520 470)" 'translator-before'
  $script:TA = PfPluginFence 'Translator after' "$([int](600 * $K)),20,$(Size 520 470)" 'translator-after'
  Check 'both show' ((WaitOut $script:TB 'Engine:' 15) -and (WaitOut $script:TA 'Engine:' 15)) "$(FenceOut $script:TA)"
  # Rows in document order: 0 the languages, 1 the container, 2 the source box, 3 the result box, 4 the buttons.
  $s = Hit 'Translator after' 2; $r = Hit 'Translator after' 3; $b = Hit 'Translator after' 4
  Check 'the result box stands right of the source box: one top, equal widths, their plates 12 DIPs apart (the frames 24)' ($s -and $r -and $r.l -gt $s.r -and (Near $s.t $r.t 0.1) -and (Near ($s.r - $s.l) ($r.r - $r.l) 0.6) -and (Near ($r.l - $s.r) 24 0.6)) "source $($s.l),$($s.t),$($s.r),$($s.b) result $($r.l),$($r.t),$($r.r),$($r.b)"
  Check 'the boxes'' frames start where the rows'' texts start (16 DIPs) and the buttons stand under them' ((Near $s.l 16 0.6) -and $b -and $b.t -ge $s.b) "source left $($s.l); buttons top $($b.t), boxes bottom $($s.b)"
  $p = HitPt 'Translator after' 2
  [G]::Click($p[0], $p[1]); $ed = OwnBox 'Translator after' 5
  $a = Pt 'Translator after' $s.l $s.t; $z = Pt 'Translator after' $s.r $s.b
  $c = @("$(DumpVal (DumpOf 'Translator after' 5) 'box_caret')" -split ',' | Where-Object { $_ -match '^-?\d+$' } | ForEach-Object { [int]$_ })
  Check 'a click on the source box: it is typed in where it stands, its caret inside the box' ($ed -eq '2' -and $c.Count -eq 3 -and $c[0] -ge $a[0] -and $c[0] -le $z[0] -and $c[1] -ge $a[1] -and ($c[1] + $c[2]) -le ($z[1] + 2)) "the open box's row '$ed'; caret $($c -join ','); box $($a[0]),$($a[1]),$($z[0]),$($z[1])"
  [G]::Type('Good morning. The two boxes of the translator now stand side by side.'); Start-Sleep -Milliseconds 300
  Chord 0x11 0x0D
  $ok = WaitOut $script:TA 'Auto-detect \(English\)' 30
  Check 'Ctrl+Enter translates the sentence from the source box (the internet)' $ok ((FenceOut $script:TA) -split "`n" | Select-Object -First 3 | Out-String)
  # The same sentence in the store's version, for the picture.
  $p = HitPt 'Translator before' 1
  if ($p) { [G]::Click($p[0], $p[1]); OwnBox 'Translator before' 5 | Out-Null; [G]::Type('Good morning. The two boxes of the translator now stand side by side.'); Start-Sleep -Milliseconds 300; Chord 0x11 0x0D; WaitOut $script:TB 'Auto-detect \(English\)' 30 | Out-Null }
  FenceShot $script:TB 'translator-before'; FenceShot $script:TA 'translator-after'
  if ($Frames) { Moving 'Translator as it is' 'Translator before' $script:TB -Before; Moving 'Translator' 'Translator after' $script:TA }
  Pf fence move $script:TA --rect "$([int](600 * $K)),20,$(Size 420 620)" | Out-Null; Start-Sleep -Seconds 2
  $s2 = Hit 'Translator after' 2; $r2 = Hit 'Translator after' 3
  Check 'in a fence 420 wide the result box stands under the source box, each as wide as the fence allows' ($s2 -and $r2 -and $r2.t -ge $s2.b -and (Near $r2.l $s2.l 0.1) -and (Near ($s2.r - $s2.l) (420 - 32) 1.0)) "source $($s2.l),$($s2.t),$($s2.r),$($s2.b) result $($r2.l),$($r2.t),$($r2.r),$($r2.b)"
  FenceShot $script:TA 'translator-after-420'
  Pf fence delete $script:TA | Out-Null; Pf fence delete $script:TB | Out-Null; Start-Sleep -Seconds 1

  Case 'the calendar: a month grid of seven equal columns'
  $script:CB = PfPluginFence 'Calendar before' "40,20,$(Size 360 330)" 'calendar-before'
  $script:CA = PfPluginFence 'Calendar after' "$([int](440 * $K)),20,$(Size 360 330)" 'calendar-after'
  Start-Sleep -Seconds 4
  # The days are the rows with an area under the month's buttons: 42 of them, in order.
  $days = @(Hits 'Calendar after' | Where-Object { $_.i -ge 1300 } | Sort-Object t, l)
  $first = @($days | Select-Object -First 7)
  $widths = @($first | ForEach-Object { $_.r - $_.l } | Measure-Object -Minimum -Maximum)
  Check 'forty-two days, seven in the first line, all equally wide' ($days.Count -eq 42 -and (Near $first[0].t $first[6].t 0.1) -and ($widths.Maximum - $widths.Minimum) -lt 0.2) "$($days.Count) days; widths $([math]::Round($widths.Minimum, 2)) to $([math]::Round($widths.Maximum, 2)); first line $($first[0].l) to $($first[6].r)"
  # How tall each day's area is when it shows whole (the line with today's box is taller).
  $full = @{}; foreach ($d in $days) { $full[$d.i] = [math]::Round($d.b - $d.t, 1) }
  $day = $days[16]
  $c0 = Pt 'Calendar after' $day.l $day.t; $cw = [int](($day.r - $day.l) * $K); $ch = [int](($day.b - $day.t) * $K)
  ParkMouse; Start-Sleep -Milliseconds 800
  $before = [PxHash]::Of([Px]::Grab($c0[0], $c0[1], $cw, $ch))
  FenceShot $script:CB 'calendar-before'; FenceShot $script:CA 'calendar-after'
  $pos = StepPos
  $p = Pt 'Calendar after' (($day.l + $day.r) / 2) (($day.t + $day.b) / 2)
  [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 800; ParkMouse; Start-Sleep -Milliseconds 800
  $after = [PxHash]::Of([Px]::Grab($c0[0], $c0[1], $cw, $ch))
  $f = Frames $pos $script:CA
  Check 'a click on a day: the plugin shows the view again with that day marked' ($before -ne $after -and [bool](PfWaitLog 'plugin fence: row clicked.*name="?click' 3)) "the day's picture $($before.Substring(0, 8)) then $($after.Substring(0, 8)); frames $(Stat $f.ms), boxes computed $($f.computed)"
  FenceShot $script:CA 'calendar-after-day'
  if ($Frames) { Moving 'Calendar as it is' 'Calendar before' $script:CB -Before; Moving 'Calendar' 'Calendar after' $script:CA }

  Case 'the calendar in a fence 150 DIPs tall: the wheel and the thumb rest on a week''s top'
  Pf fence move $script:CA --rect "$([int](440 * $K)),20,$(Size 360 150)" | Out-Null; Start-Sleep -Seconds 2
  # The top line of days in view is whole when the band rests on a line's top (a line cut by the
  # band's top edge has a lower area).
  function TopLine() {
    $d = @(Hits 'Calendar after' | Where-Object { $_.i -ge 1300 } | Sort-Object t, l)
    if (-not $d.Count) { return $null }
    return [pscustomobject]@{ top = $d[0].t; h = [math]::Round($d[0].b - $d[0].t, 1); whole = $full[$d[0].i]; n = $d.Count; scroll = [double](DumpVal (DumpOf 'Calendar after' 5) 'scroll') }
  }
  $t0 = TopLine
  $r = (FenceGet $script:CA).windowRect
  Wheel ($r.x + 150) ($r.y + [int](100 * $K)) -1; Start-Sleep -Seconds 2; ParkMouse; Start-Sleep -Milliseconds 500
  $t1 = TopLine
  Check 'one notch of the wheel: the grid scrolled and its top line shows whole' ($t1 -and $t1.scroll -gt $t0.scroll -and (Near $t1.h $t1.whole 0.2)) "scroll $($t0.scroll) to $($t1.scroll); top line $($t1.h) tall of $($t1.whole)"
  foreach ($notch in 1..2) { Wheel ($r.x + 150) ($r.y + [int](100 * $K)) -1; Start-Sleep -Milliseconds 300 }
  Start-Sleep -Seconds 2; ParkMouse; Start-Sleep -Milliseconds 500
  $t3 = TopLine
  Check 'three notches of the wheel: the grid scrolled and the top line of days shows whole' ($t3 -and $t3.scroll -gt $t0.scroll -and (Near $t3.h $t3.whole 0.2)) "scroll $($t0.scroll) to $($t3.scroll); top line $($t3.h) tall of $($t3.whole), $($t3.n) days in view"
  # The thumb pulled a little and let go.
  [G]::MoveTo($r.x + $r.w - 6, $r.y + [int](90 * $K)); Start-Sleep -Milliseconds 700
  $th = $r.y + [int](36 * $K) + 46
  [G]::MoveTo($r.x + $r.w - 6, $th); Start-Sleep -Milliseconds 300
  MDown; Nap 150; Glide ($r.x + $r.w - 6) $th ($r.x + $r.w - 6) ($th + 17) 10 40; Nap 150; MUp
  Start-Sleep -Seconds 2; ParkMouse; Start-Sleep -Milliseconds 500
  $t4 = TopLine
  Check 'the thumb let go: the top line of days shows whole' ($t4 -and (Near $t4.h $t4.whole 0.2)) "scroll $($t4.scroll); top line $($t4.h) tall of $($t4.whole)"
  FenceShot $script:CA 'calendar-after-150'
  Pf fence delete $script:CA | Out-Null; Pf fence delete $script:CB | Out-Null; Start-Sleep -Seconds 1

  Case 'the cards of pull request #53: each card is clicked itself'
  $script:KB = PfPluginFence 'Cards before' "40,20,$(Size 520 400)" 'cards-before'
  $script:KA = PfPluginFence 'Cards after' "$([int](600 * $K)),20,$(Size 520 400)" 'cards-after'
  $shown = (WaitOut $script:KA 'MX Master' 20)
  Check 'the stand-in service answers and the cards show' $shown ((FenceOut $script:KA) -split "`n" | Select-Object -First 4 | Out-String)
  ParkMouse; Start-Sleep -Seconds 2
  FenceShot $script:KB 'cards-before'; FenceShot $script:KA 'cards-after'
  # The cards are the wide areas, in order.
  $cards = @(Hits 'Cards after' | Where-Object { ($_.r - $_.l) -gt 150 -and ($_.b - $_.t) -gt 60 } | Sort-Object t, l)
  Check 'five cards, two in a line' ($cards.Count -ge 4 -and (Near $cards[0].t $cards[1].t 0.1) -and $cards[1].l -gt $cards[0].r) "$($cards.Count) cards; first $($cards[0].l),$($cards[0].t),$($cards[0].r),$($cards[0].b) second $($cards[1].l),$($cards[1].t)"
  if ($Frames) { Moving 'Cards as they are' 'Cards before' $script:KB -Before; Moving 'Cards' 'Cards after' $script:KA }
  $second = Pt 'Cards after' (($cards[1].l + $cards[1].r) / 2) (($cards[1].t + $cards[1].b) / 2)
  [G]::MoveTo($second[0], $second[1]); Start-Sleep -Seconds 2
  Check 'the pointer over a card: the plugin hears it and shows its top bar' (WaitOut $script:KA '●' 4) ((FenceOut $script:KA) -split "`n" | Select-Object -First 1)
  FenceShot $script:KA 'cards-after-hover'
  [G]::MoveTo($second[0], $second[1]); Start-Sleep -Seconds 1
  $cards = @(Hits 'Cards after' | Where-Object { ($_.r - $_.l) -gt 150 -and ($_.b - $_.t) -gt 60 } | Sort-Object t, l)
  $second = Pt 'Cards after' (($cards[1].l + $cards[1].r) / 2) (($cards[1].t + $cards[1].b) / 2)
  # The cards went down under the pointer when the top bar came. The pointer goes to the card's
  # new middle first: the card's tip, moved left to stay on the screen, may lie there, and it
  # leaves as the pointer comes onto it (a click in that moment goes to the tip).
  [G]::MoveTo($second[0], $second[1]); Start-Sleep -Milliseconds 1500
  $cards = @(Hits 'Cards after' | Where-Object { ($_.r - $_.l) -gt 150 -and ($_.b - $_.t) -gt 60 } | Sort-Object t, l)
  $second = Pt 'Cards after' (($cards[1].l + $cards[1].r) / 2) (($cards[1].t + $cards[1].b) / 2)
  [G]::RClick($second[0], $second[1]); $m = MenuWin 5
  $texts = if ($m -ne [IntPtr]::Zero) { MenuTexts $m } else { '' }
  Check 'a right-click on the second card: its two entries, for that device' ($texts -match 'Detail: Keychron' -and $texts -match 'Hide device: Keychron') $texts
  CloseMenus; Start-Sleep -Milliseconds 500
  $out0 = FenceOut $script:KA
  [G]::Click($second[0], $second[1]); Start-Sleep -Seconds 2
  $out1 = FenceOut $script:KA
  Check 'a click on the second card opens that device''s details (before: the first card of the row)' ($out1 -ne $out0 -and $out1 -match 'Keychron' -and -not ($out1 -match 'MX Master')) (($out1 -split "`n" | Select-Object -First 3) -join ' / ')
  ParkMouse; Start-Sleep -Seconds 1
  FenceShot $script:KA 'cards-after-detail'
  if ($svc) { Stop-Process -Id $svc.Id -Force -ErrorAction SilentlyContinue }
  [Anim]::Set($AnimWas)
  Check 'no errors in the log' (@(PfLogErrors).Count -eq 0) ((PfLogErrors) -join ' | ')
}
