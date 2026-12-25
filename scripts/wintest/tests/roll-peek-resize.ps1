# Rolled fences with Expand upward that rest on the taskbar, real mouse, Windows animations on.
#   A  GitHub #262: a hover peek opens the fence, its top edge is dragged down while it is open,
#      the pointer leaves. The next hover peeks open it where the saved rect is, and it rolls back
#      to its place on the taskbar. (The report's shift of 94 px did not come on the test boxes on
#      0.5.1 either: these checks keep the sequence from breaking.)
#   B  PR #272 and its follow-up: a press on the top edge of a fence that is still opening starts
#      no resize, and a title drag begun then lets it go on to its full height. On 0.5.1 the
#      system's size or move loop took the window at the height it had just then: it stayed that
#      tall (351 of 520 px), that height was saved as the fence's own, and its bottom edge went
#      under the taskbar.
trap { PfTrap $_; continue }

function RpRect($h) { $r = Rect $h; return [pscustomobject]@{ T = $r.T; H = $r.B - $r.T; B = $r.B; L = $r.L; R = $r.R } }
function RpText($r) { return "y=$($r.T) h=$($r.H) bottom=$($r.B)" }
function RpSaved($t) { $f = FenceGet $t; return "$($f.rect.x),$($f.rect.y),$($f.rect.w),$($f.rect.h)" }
# A fence with Expand upward, rolled, its title row on the taskbar; the pointer parked beside it.
function RpFence($t, $x, $tabs) {
  Pf fence create --title $t --rect "$x,$script:RpTop,400,520" | Out-Null
  Pf fence set $t autoHeight false | Out-Null
  Pf fence set $t expandUpward true | Out-Null
  if ($tabs -eq 2) {
    Pf fence create --title "$($t)b" --rect '60,60,300,200' | Out-Null
    Pf fence merge "$($t)b" --into $t | Out-Null
    Start-Sleep -Milliseconds 600
  }
  $script:RpPark = @(($x - 150), ($script:RpWa.Bottom - 300))
  [G]::MoveTo($script:RpPark[0], $script:RpPark[1])
  Pf fence roll $t | Out-Null
  Start-Sleep -Milliseconds 900
  # Placed while rolled, a fence with Expand upward has its title row at the bottom of the rect.
  Pf fence move $t --x $x --y $script:RpTop | Out-Null
  Start-Sleep -Milliseconds 800
  return [G]::FindWindowW('PecoFence.Fence', $t)
}
# The pointer comes to the title row from bare desktop and rests there until the peek has opened.
function RpHover($h) {
  $r = Rect $h
  Glide $script:RpPark[0] $script:RpPark[1] ([int](($r.L + $r.R) / 2)) ($r.B - 12) 10 15
  Start-Sleep -Milliseconds 1500
}
function RpLeave() {
  $p = [Windows.Forms.Cursor]::Position
  Glide $p.X $p.Y $script:RpPark[0] $script:RpPark[1] 10 15
  Start-Sleep -Milliseconds 1500
}

# Windows drags the whole window while an edge is dragged (an RDP session shows an outline).
[G]::SystemParametersInfoW(0x25, 1, [NullString]::Value, 3) | Out-Null
$RpAnimWas = [Anim]::Get()
[Anim]::Set($true)
PfStart
ClearFences | Out-Null
# 普通: the steps look at a fence on its way, and it is there for twice as long as with 快, the default.
Pf settings set rollUp.rollSpeed normal | Out-Null
Pf settings set rollUp.hoverPeek true | Out-Null
Pf settings set rollUp.pushNeighbors true | Out-Null
$script:RpWa = [Windows.Forms.Screen]::PrimaryScreen.WorkingArea
$script:RpTop = $script:RpWa.Bottom - 520
$wa = $script:RpWa; $top = $script:RpTop

Case 'A: a hover peek after its top edge was dragged (#262)'
$t = 'Up'
$h = RpFence $t 300 2
$rest = RpRect $h
Check 'rolled: the title row rests on the taskbar' ($rest.B -eq $wa.Bottom -and $rest.H -lt 80) "$(RpText $rest) work area bottom=$($wa.Bottom) saved=$(RpSaved $t)"
foreach ($round in 1..2) {
  RpHover $h
  $o = RpRect $h
  Check "hover peek $round before the resize opens to the saved rect" ($o.T -eq $top -and $o.B -eq $wa.Bottom) "$(RpText $o)"
  RpLeave
  $c = RpRect $h
  Check "pointer leaves $round before the resize: back on the taskbar" ($c.T -eq $rest.T -and $c.B -eq $wa.Bottom) "$(RpText $c)"
}
RpHover $h
$o = RpRect $h
$mx = [int](($o.L + $o.R) / 2)
DragTo $mx ($o.T + 1) $mx ($o.T + 121) 12
$s = RpRect $h
Check 'top edge dragged down 120 px while the peek is open' ($s.T -eq $top + 120 -and $s.B -eq $wa.Bottom) "$(RpText $s) saved=$(RpSaved $t)"
RpLeave
$c = RpRect $h
Check 'pointer leaves after the resize: back on the taskbar' ($c.T -eq $rest.T -and $c.B -eq $wa.Bottom) "$(RpText $c) saved=$(RpSaved $t)"
foreach ($round in 1..3) {
  RpHover $h
  $o = RpRect $h
  Check "hover peek $round after the resize opens to the saved rect" ($o.T -eq $top + 120 -and $o.B -eq $wa.Bottom) "$(RpText $o) saved=$(RpSaved $t)"
  RpLeave
  $c = RpRect $h
  Check "pointer leaves $round after the resize: back on the taskbar" ($c.T -eq $rest.T -and $c.B -eq $wa.Bottom) "$(RpText $c) saved=$(RpSaved $t)"
}
Check 'the saved rect is the resized one' ((RpSaved $t) -eq "300,$($top + 120),400,400") "saved=$(RpSaved $t)"
Shot 'a-after'

Case 'B: a press on the top of the fence while it is still opening (PR #272)'
$t = 'Open'
$h = RpFence $t 900 1
$rest = RpRect $h
# Three times: the pointer comes to the title row, and at the moment the window is between its
# title row and its full height it goes to the window's top edge, presses, moves 60 px down and
# lets go. The press lands on the top edge or, a frame later, in the title row under it (a
# title drag): either way the fence must end open at its own height, inside the work area.
foreach ($try in 1..3) {
  $r0 = Rect $h
  $x = [int](($r0.L + $r0.R) / 2)
  Glide $script:RpPark[0] $script:RpPark[1] $x ($r0.B - 12) 10 15
  $sw = [Diagnostics.Stopwatch]::StartNew()
  $pressed = $null
  while ($sw.ElapsedMilliseconds -lt 4000) {
    $r = RpRect $h
    if ($r.H -ge 320 -and $r.H -le 500) {
      [G]::MoveTo($x, $r.T + 1)
      MDown
      $pressed = $r
      break
    }
    Start-Sleep -Milliseconds 1
  }
  Check "press $($try): it came while the fence was opening" ($pressed -ne $null) "pressed at $(if ($pressed) { RpText $pressed } else { 'never' }) after $($sw.ElapsedMilliseconds) ms"
  Start-Sleep -Milliseconds 150
  $p0 = [Windows.Forms.Cursor]::Position.Y
  for ($s = 1; $s -le 6; $s++) { [G]::MoveTo($x, [int]($p0 + 60 * $s / 6)); Start-Sleep -Milliseconds 40 }
  Start-Sleep -Milliseconds 300
  MUp
  Start-Sleep -Milliseconds 1200
  $o = RpRect $h
  $f = FenceGet $t
  Check "press $($try): the fence is open at its own height, inside the work area" ($o.H -eq 520 -and $o.B -le $wa.Bottom) "$(RpText $o)"
  Check "press $($try): its saved height is its own" ($f.rect.h -eq 520) "saved=$(RpSaved $t)"
  RpLeave
  $c = RpRect $h
  Check "press $($try): the pointer leaves, the title row is inside the work area" ($c.H -eq $rest.H -and $c.B -le $wa.Bottom) "$(RpText $c)"
}
RpHover $h
$o = RpRect $h
Check 'the next hover peek opens it in full' ($o.H -eq 520 -and $o.B -le $wa.Bottom) "$(RpText $o) saved=$(RpSaved $t)"
# Open and at rest, the top edge resizes as before.
$mx = [int](($o.L + $o.R) / 2)
DragTo $mx ($o.T + 1) $mx ($o.T + 81) 10
$s = RpRect $h
Check 'at rest the top edge resizes: 80 px down' ($s.T -eq $o.T + 80 -and $s.B -eq $o.B) "$(RpText $s) saved=$(RpSaved $t)"
RpLeave
Shot 'b-after'
[Anim]::Set($RpAnimWas)
