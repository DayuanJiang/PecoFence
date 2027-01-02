# GitHub #372: with 「鼠标悬停时切换标签页」 a tab that a title row a little too short cuts off by
# some pixels did not switch under a resting pointer (0.2.2 to 0.5.7; the rows got 52 DIPs less
# room for tabs with 0.5.7). It switches now when the switch leaves the pointer on that tab, and
# a pointer that rests switches one tab at most, wherever on the strip it rests.
#   --var Part=WFRQMC W two tabs in widths that cut the second one off, and back to the first
#                     F five tabs, one after the other to the right and to the left
#                     R a pointer that rests at every 8 DIPs of a strip of three and of five
#                     Q the second of two hover switches that follow each other waits 50 ms
#                     M a rest at the end of a whole tab, whose switch brings the last tab under
#                       the pointer, and the way from there down to the icons
#                     C a column of tabs at the left that scrolls
#   --var Kind=057    a build of before: 056 (no view button, no handle in the row) or 057. The
#                     cut-off tabs are only reported then.
#   --var Scale=150   the same in a session at 150 % (under tests/free-placement.sh)
trap { PfTrap $_; continue }
. C:\pf\kit\pixels.ps1
if (-not (Get-Variable Part -ErrorAction SilentlyContinue)) { $Part = 'WFRQMC' }
if (-not (Get-Variable Kind -ErrorAction SilentlyContinue)) { $Kind = 'new' }
if (-not (Get-Variable Scale -ErrorAction SilentlyContinue)) { $Scale = '100' }
$K = [double]$Scale / 100.0
$Off = @([int](1300 * $K), [int](780 * $K))
$Wait = 700

# The tabs a hover switched since byte $pos of the log.
function Switched([long]$pos) {
  $fs = [IO.File]::Open((PfLogPath), 'Open', 'Read', 'ReadWrite')
  try { [void]$fs.Seek($pos, 'Begin'); $t = (New-Object IO.StreamReader $fs, ([Text.Encoding]::UTF8)).ReadToEnd() } finally { $fs.Close() }
  $script:Text = $t
  return @([regex]::Matches($t, 'tab hover switch tab=(\d+)') | ForEach-Object { [int]$_.Groups[1].Value })
}
# The dump of the fence, with the part of each tab that shows (DIPs): from, to, whole.
function Strip([string]$name) {
  Start-Sleep -Milliseconds 550
  $d = DumpOf $name
  $left = 8.0; $width = $d.cw / $K
  $last = $d.rects[$d.ntabs - 1]; $span = $last[0] + $last[1] - $d.rects[0][0]
  $end = $width - 44; if ($Kind -ne '056') { $end -= 28; if ($span -gt $end - 8 - 24 + 0.5 -and $end - 8 - 24 -ge 48) { $end -= 24 } }
  if ($script:Column) { $left = $d.rects[0][0]; $end = 9999.0 }
  $parts = @(foreach ($r in $d.rects) { , @([math]::Max($r[0], $left), [math]::Min($r[0] + $r[1], $end), ($r[0] -ge $left - 0.6 -and $r[0] + $r[1] -le $end + 0.6)) })
  $d | Add-Member parts $parts; $d | Add-Member end $end
  $d | Add-Member hidden ([math]::Round([math]::Max(0, 8 + $span - $end), 1))
  return $d
}
function PtOf($d, [double]$at) {
  if ($script:Column) { return @([int]($d.l + $d.ox + 40 * $K), [int]($d.t + $d.oy + $at * $K)) }
  return @([int]($d.l + $d.ox + $at * $K), [int]($d.t + $d.oy + 18 * $K))
}
# Rests the pointer at $at DIPs of the strip, moving 1 px now and then as a hand does, and tells
# the tabs the hover switched meanwhile. It comes from the icons, with -Direct from where it was.
function RestAt($d, [double]$at, [int]$ms = $Wait, [switch]$Direct) {
  $p = PtOf $d $at; $pos = StepPos
  if (-not $Direct) {
    if ($script:Column) { [G]::MoveTo($d.r - 60, $p[1]) } else { [G]::MoveTo($p[0], $p[1] + [int](60 * $K)) }
    Start-Sleep -Milliseconds 40
  }
  [G]::MoveTo($p[0] - 1, $p[1] + 3); Start-Sleep -Milliseconds 20; [G]::MoveTo($p[0], $p[1])
  $sw = [Diagnostics.Stopwatch]::StartNew(); $n = 0
  while ($sw.ElapsedMilliseconds -lt $ms) { Start-Sleep -Milliseconds 60; $n++; [G]::MoveTo($p[0] + $n % 2, $p[1]) }
  return @(Switched $pos)
}
# Shows tab $i with the wheel and takes the pointer away before the hover waits its time.
function ShowTab([string]$name, [int]$i) {
  # (In a column on a row that shows: the first one may be scrolled off.)
  $d = DumpOf $name; $row = @($d.rects | Where-Object { $_[0] -ge 20 })[0]
  $p = PtOf $d ($(if ($script:Column) { $row[0] + 6 } else { 12.0 }))
  Pf settings set rollUp.switchTabOnHover false | Out-Null
  Wheel $p[0] $p[1] 15; Start-Sleep -Milliseconds 120
  if ($i) { Wheel $p[0] $p[1] (-$i); Start-Sleep -Milliseconds 120 }
  [G]::MoveTo($Off[0], $Off[1]); Start-Sleep -Milliseconds 200
  Pf settings set rollUp.switchTabOnHover true | Out-Null; Start-Sleep -Milliseconds 250
}
function Shown([string]$title) { return ($null -ne (FenceGet $title).fit) }
function Make([string[]]$titles, [int]$w, [int]$h) {
  $n = 0
  foreach ($t in $titles) {
    Pf fence create --title $t --rect "$([int](200 * $K)),$([int]((120 + 330 * [math]::Min($n, 1)) * $K)),$([int]($w * $K)),$([int]($h * $K))" | Out-Null
    if ($n) { Pf fence merge $t --into $titles[0] | Out-Null }
    $n++
  }
  Start-Sleep -Milliseconds 800
}
function Size([string]$name, [double]$w, [double]$h) { Pf fence move $name --rect "$([int](200 * $K)),$([int](120 * $K)),$([int]($w * $K)),$([int]($h * $K))" | Out-Null }
function Row($d, $name) { return (Crop $name ($d.l - 8) ($d.t - 8) ($d.r - $d.l + 16) ([int](60 * $K))) }
$New = $Kind -eq 'new'

if ($Scale -ne '100') {
  Case "the desktop at $Scale %"
  Set-Content C:\pf\resize-want.txt "$([int](1600 * $K))x$([int](900 * $K))@$Scale" -Encoding ASCII
  for ($i = 0; $i -lt 150 -and (Test-Path C:\pf\resize-want.txt); $i++) { Start-Sleep -Seconds 1 }
  Start-Sleep -Seconds 6
  Check "the session is at $Scale %" ([Windows.Forms.Screen]::PrimaryScreen.Bounds.Width -eq [int](1600 * $K)) "$([Windows.Forms.Screen]::PrimaryScreen.Bounds)"
}
CloseWindows
PfStart -Lang en -Script (DumpScript 250 25)
Pf settings set featureTips false | Out-Null
ClearFences | Out-Null
Pf settings set rollUp.hoverPeek false | Out-Null
Pf settings set rollUp.hoverSpeed fast | Out-Null
Pf settings set rollUp.switchTabOnHover true | Out-Null
$Column = $false

if ($Part -match 'W') {
  Case 'W two tabs, the second one cut off'
  Make @('文件夹', '文档') 238 220
  $rows = @(); $bad = @()
  foreach ($w in 260, 238, 226, 218, 212, 206, 200, 194, 188, 182, 176, 170, 164, 158) {
    Size '文件夹' $w 220; ShowTab '文件夹' 0
    $d = Strip '文件夹'; $q = $d.parts[1]
    if ($w -in 238, 194, 182) { Row $d "W-$w" | Out-Null }
    if ($q[1] - $q[0] -lt 6) { $rows += "$w px: hidden $($d.hidden), the second tab has no room"; continue }
    $there = @(RestAt $d (($q[0] + $q[1]) / 2)); $two = Shown '文档'
    if ($w -eq 182) { Row $d "W-$w-after" | Out-Null }
    $d2 = Strip '文件夹'; $q = $d2.parts[0]
    $back = '-'; if ($two) { $b = @(RestAt $d2 (($q[0] + $q[1]) / 2)); $back = if ((Shown '文件夹') -and $b.Count -eq 1) { 'yes' } else { "NO ($($b -join ','))" } }
    $ok = $two -and $there.Count -eq 1
    $rows += "$w px: hidden $($d.hidden), hover shows the second: $(if ($ok) { 'yes' } else { "NO ($($there -join ','))" }), and back: $back"
    if (-not $ok -or $back -ne 'yes') { $bad += $w }
    [G]::MoveTo($Off[0], $Off[1])
  }
  $rows | ForEach-Object { Log "W $_" }
  if ($New) { Check 'W the hover shows the second tab and the first again, however much is cut off' ($bad.Count -eq 0) ($rows -join ' | ') }
  else { Check "W reported for $Kind" $true ($rows -join ' | ') }
}

$five = 'Alpha', 'Bravo', 'Charlie', 'Delta', 'Echo'
if ($Part -match 'F') {
  Case 'F five tabs, one after the other'
  ClearFences | Out-Null; Make $five 300 220
  ShowTab 'Alpha' 0
  $ran = @(); $whole = @(); $list = @()
  foreach ($i in 1, 2, 3, 4, 3, 2, 1, 0) {
    $d = Strip 'Alpha'; $q = $d.parts[$i]
    if ($q[1] - $q[0] -lt 4) { $list += "$($i): out of sight"; [G]::Click((PtOf $d ($(if ($i -gt 2) { $d.end - 4 } else { 12 })))[0], (PtOf $d 0)[1]); continue }
    $s = @(RestAt $d (($q[0] + $q[1]) / 2)); $on = Shown $five[$i]
    $list += "$i $(if ($q[2]) { 'whole' } else { 'cut' }): $(if ($on) { 'yes' } else { 'no' })"
    if ($s.Count -gt 1) { $ran += "$i -> $($s -join ',')" }
    if (-not $on -and ($q[2] -or $i -in 0, 4)) { $whole += $i }
    # A tab the hover leaves: a click, as a user does it.
    if (-not $on) { $p = PtOf $d (($q[0] + $q[1]) / 2); [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 700; $list += "$i clicked: $(Shown $five[$i])" }
  }
  Check 'F no rest switched more than one tab' ($ran.Count -eq 0) "$($list -join ' | ') $($ran -join '; ')"
  if ($New) { Check 'F the hover shows every whole tab and the first and the last one, cut off too' ($whole.Count -eq 0) ($list -join ' | ') } else { Log "F $Kind left: $($whole -join ',')" }
  [G]::MoveTo($Off[0], $Off[1])
}

if ($Part -match 'Q') {
  Case 'Q the second of two hover switches'
  ClearFences | Out-Null; Make @('文件夹', '文档') 194 220; ShowTab '文件夹' 0
  $d = Strip '文件夹'; $q = $d.parts[1]; $a = @(RestAt $d (($q[0] + $q[1]) / 2))
  # From there straight to the first tab, which that switch has cut off.
  $d = Strip '文件夹'; $q = $d.parts[0]; $b = @(RestAt $d (($q[0] + $q[1]) / 2) 450 -Direct)
  $armed = [regex]::Match($Text, 'tab hover switch armed tab=0 delay_ms=(\d+)').Groups[1].Value
  Check 'Q the hover goes on to a cut-off tab after 50 ms' (-not $New -or ("$($a -join '')" -eq '1' -and "$($b -join '')" -eq '0' -and $armed -eq '50' -and -not $q[2])) "first $($a -join ','), then $($b -join ','), waited $armed ms, whole $($q[2])"
  [G]::MoveTo($Off[0], $Off[1])
}

if ($Part -match 'M') {
  Case 'M from the end of a whole tab down to the icons'
  ClearFences | Out-Null; Make $five[0..2] 260 220; ShowTab 'Alpha' 0
  # The room ends 10 DIPs behind the second tab: its switch scrolls 18 on, for the 28 the strip
  # keeps free beside a tab with one behind it.
  $d = DumpOf 'Alpha'; $e = $d.rects[1][0] + $d.rects[1][1]
  Size 'Alpha' ($e + 10 + $(if ($Kind -eq '056') { 44 } else { 96 })) 220; ShowTab 'Alpha' 0; $d = Strip 'Alpha'
  $s = @(RestAt $d ($e - 3)); $pos = StepPos; $p = PtOf $d ($e - 3)
  for ($y = 0; $y -le 60; $y += 3) { [G]::MoveTo($p[0], $p[1] + [int]($y * $K)); Start-Sleep -Milliseconds 12 }
  Start-Sleep -Milliseconds 400; $s2 = @(Switched $pos)
  Check 'M the second tab shows, and still does when the pointer has gone down to its icons' ("$($s -join '')" -eq '1' -and $s2.Count -eq 0 -and (Shown $five[1])) "rest: $($s -join ','), on the way down: $($s2 -join ','), whole $($d.parts[1][2]), hidden $($d.hidden)"
  $d = Strip 'Alpha'; $q = $d.parts[2]; $s = @(RestAt $d (($q[0] + $q[1]) / 2)); $on = Shown $five[2]
  Check 'M the pointer that comes back to the last tab shows it' (-not $New -or ($on -and $s.Count -eq 1)) "switched $($s -join ','), whole $($q[2])"
  [G]::MoveTo($Off[0], $Off[1])
}

if ($Part -match 'R') {
  foreach ($set in 'five', 'three') {
    Case "R a resting pointer anywhere on $set tabs"
    ClearFences | Out-Null
    if ($set -eq 'five') { Make $five 300 220 } else { Make $five[0..2] 200 220; Size 'Alpha' $(if ($Kind -eq '056') { 190 } else { 220 }) 220 }
    $last = if ($set -eq 'three') { 2 } else { 4 }
    $ran = @(); $n = 0; $took = 0
    foreach ($from in 0, [int]($last / 2), $last) {
      ShowTab 'Alpha' $from; $d = Strip 'Alpha'; if ($from -eq 0) { Row $d "R-$set" | Out-Null }
      for ($at = 10.0; $at -lt $d.end; $at += 8) {
        $s = @(RestAt $d $at 520); $n++
        if ($s.Count) { $took++ }
        if ($s.Count -gt 1) { $ran += "from $from at $($at): $($s -join ',')" }
        if ($s.Count) { ShowTab 'Alpha' $from } else { [G]::MoveTo($Off[0], $Off[1]); Start-Sleep -Milliseconds 60 }
      }
    }
    Check "R $($set): no rest switched more than one tab" ($ran.Count -eq 0 -and $took -gt 5) "$n places, $took of them switched; $($ran -join ' | ')"
  }
}

if ($Part -match 'C') {
  Case 'C a column of tabs at the left that scrolls'
  ClearFences | Out-Null; Make $five 300 220
  Pf settings set tabBar left | Out-Null; $Column = $true; Start-Sleep -Milliseconds 800
  Size 'Alpha' 300 150; ShowTab 'Alpha' 0; $d = Strip 'Alpha'; Crop 'C-column' ($d.l - 8) ($d.t - 8) ($d.r - $d.l + 16) ($d.b - $d.t + 16) | Out-Null
  Log "C rows $((@($d.rects) | ForEach-Object { "$([math]::Round($_[0]))+$([math]::Round($_[1]))" }) -join ' ') in a fence $($d.ch / $K) tall"
  $ran = @(); $seen = @{}; $n = 0
  foreach ($from in 0, 2, 4) {
    ShowTab 'Alpha' $from; $d = Strip 'Alpha'
    for ($at = 6.0; $at -lt $d.ch / $K - 6; $at += 6) {
      $s = @(RestAt $d $at 520); $n++; foreach ($x in $s) { $seen["$from>$x"] = 1 }
      if ($s.Count -gt 1) { $ran += "from $from at $($at): $($s -join ',')" }
      if ($s.Count) { ShowTab 'Alpha' $from } else { [G]::MoveTo($Off[0], $Off[1]); Start-Sleep -Milliseconds 60 }
    }
  }
  Check 'C no rest switched more than one tab' ($ran.Count -eq 0 -and $seen.Count -ge 3) "$n places; switched $((@($seen.Keys) | Sort-Object) -join ' '); $($ran -join ' | ')"
  Pf settings set tabBar top | Out-Null; $Column = $false
}
[G]::MoveTo($Off[0], $Off[1])
PfQuit
if ($Scale -ne '100') {
  Set-Content C:\pf\resize-want.txt '1600x900' -Encoding ASCII
  for ($i = 0; $i -lt 150 -and (Test-Path C:\pf\resize-want.txt); $i++) { Start-Sleep -Seconds 1 }
}
