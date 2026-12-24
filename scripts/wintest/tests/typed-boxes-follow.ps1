# A box that is typed in while the command line changes its fence: the name box of a fence and of an
# icon, and a note's editor (the filter box: left-tabs-filter.ps1, part X). The box goes along with a
# fence that is moved, and ends with its text when its place is gone. Until 0.5.6 it stayed where it had
# been, over other icons or alone on the desktop, and a note deleted that way lost what was being typed.
. C:\pf\kit\editbox.ps1
trap { PfTrap $_; continue }
CloseWindows
PfStart -Lang en -Script (DumpScript 250 20 1500)
Pf settings set featureTips false | Out-Null
$Class = @{ title = 'PecoFence.Rename'; icon = 'PecoFence.Rename'; note = 'PecoFence.NoteEdit' }
function BoxAt($what) { $h = [G]::FindWindowW($Class[$what], [NullString]::Value); if ($h -eq [IntPtr]::Zero -or -not [G]::IsWindowVisible($h)) { return $null }; return (Rect $h) }
function Said($b) { if ($b) { "$($b.L),$($b.T)" } else { 'none' } }
# The fence Work with one icon and the note Memo; the box of $what is open, "zz" typed in it.
function Kept($what) { if ($what -eq 'icon') { return (Test-Path -LiteralPath (Join-Path $PfDesk 'zz.txt')) } elseif ($what -eq 'note') { return ((FenceGet $On).noteText -match 'zz') } else { return [bool](FenceGet zz) } }
function Open($what) {
  ClearFences | Out-Null; Remove-Item -LiteralPath (Join-Path $PfDesk 'zz.txt') -Force -ErrorAction SilentlyContinue
  $p = DeskFile 'Alpha.txt'; Start-Sleep -Milliseconds 900
  Pf fence create --title Work --rect '160,120,400,260' | Out-Null; Pf item move $p --to Work | Out-Null; Start-Sleep -Milliseconds 900
  if ($what -eq 'note') { Pf fence create --tool note --title Memo --text 'x' --rect '700,120,300,200' | Out-Null; Start-Sleep -Milliseconds 900; [G]::Click(850, 240); $script:On = 'Memo' }
  else {
    $c = CellPt Work 0; [G]::Click($c[0], $c[1]); Start-Sleep -Milliseconds 400
    if ($what -eq 'title') { [G]::MoveTo(260, 136); foreach ($k in 1, 2) { [G]::Press(0x1B); Start-Sleep -Milliseconds 300 } }
    [G]::Press(0x71); $script:On = 'Work'
  }
  Start-Sleep -Milliseconds 900; [G]::Type('zz'); Start-Sleep -Milliseconds 400
  return (BoxAt $what)
}
foreach ($what in 'title', 'icon', 'note') {
  Case "$what"
  $a = Open $what; $r0 = (FenceGet $On).windowRect; $c0 = @([Bx]::Caret() -split ',')
  Pf fence move $On --x 400 --y 300 | Out-Null; Start-Sleep -Milliseconds 1200; $b = BoxAt $what; $r = (FenceGet $On).windowRect
  Check "$($what): the fence moved, the box goes with it" ($a -and $b -and $b.L - $a.L -eq $r.x - $r0.x -and $b.T - $a.T -eq $r.y - $r0.y -and $r.x -ne $r0.x) "fence $($r0.x),$($r0.y) to $($r.x),$($r.y); box $(Said $a) to $(Said $b)"
  if ($what -eq 'note') {
    # (The note's editor shows nothing itself: an input method's window opens at its caret.)
    [G]::Type('a'); Start-Sleep -Milliseconds 500; $c = @([Bx]::Caret() -split ',')
    Check 'note: the next letter, its caret is where the note shows it' ($c.Count -eq 3 -and [int]$c[1] - [int]$c0[1] -eq $r.y - $r0.y -and [math]::Abs([int]$c[0] - [int]$c0[0] - ($r.x - $r0.x)) -le 12) "caret $($c0 -join ',') to $($c -join ',')"
  }
  [G]::Press(0x1B); Start-Sleep -Milliseconds 500

  # Another size with the place: the icons and a note's lines stand elsewhere then, and a title's box has no room.
  $a = Open $what
  Pf fence move $On --rect '700,400,260,220' | Out-Null; Start-Sleep -Milliseconds 1400; $b = BoxAt $what; Shot "$what-resized"
  Check "$($what): moved and narrower, the box ends and what was typed is kept" ($a -and -not $b -and (Kept $what)) "$(Said $a) then $(Said $b)"
  [G]::Press(0x1B); Start-Sleep -Milliseconds 500

  $a = Open $what; Pf fence create --title Other --rect '1100,120,300,200' | Out-Null; Start-Sleep -Milliseconds 500; $still = BoxAt $what
  Pf fence merge $On --into Other | Out-Null; Start-Sleep -Milliseconds 1400; $b = BoxAt $what; Shot "$what-merged"
  Check "$($what): a tab of another fence now, the box ends and what was typed is kept" ($a -and $still -and -not $b -and (Kept $what)) "$(Said $a), $(Said $still), then $(Said $b)"

  $a = Open $what
  Pf fence roll $On | Out-Null; Start-Sleep -Milliseconds 1400; $b = BoxAt $what; Shot "$what-rolled"
  if ($what -eq 'title') { Check 'title: rolled up, its row is still there and so is the box' ($a -and (Said $a) -eq (Said $b)) "$(Said $a) then $(Said $b)" }
  elseif ($what -eq 'icon') { Check 'icon: rolled up, the box ends and the file has the name' ($a -and -not $b -and (Test-Path -LiteralPath (Join-Path $PfDesk 'zz.txt'))) "$(Said $a) then $(Said $b); $((Get-ChildItem $PfDesk -Filter *.txt).Name -join ', ')" }
  else { Check 'note: rolled up, the editor ends and the text is kept' ($a -and -not $b -and (FenceGet Memo).noteText -match 'zz') "$(Said $a) then $(Said $b); [$((FenceGet Memo).noteText)]" }
  [G]::Press(0x1B); Start-Sleep -Milliseconds 500

  $a = Open $what; $id = (FenceGet $On).id
  Pf fence delete $On | Out-Null; Start-Sleep -Milliseconds 1400; $b = BoxAt $what; Shot "$what-deleted"
  Check "$($what): deleted, no box is left" ($a -and -not $b) "$(Said $a) then $(Said $b)"
  if ($what -eq 'note') { $l = @(PfLogAll | Where-Object { $_ -match "note text saved id=$id" }); Check 'note: deleted, what was typed is saved with it' ($l.Count -ge 1) "$($l | Select-Object -First 1)" }

  $a = Open $what
  Pf fence hide-all | Out-Null; Start-Sleep -Milliseconds 1400; $b = BoxAt $what; Pf fence show-all | Out-Null; Start-Sleep -Milliseconds 800
  Check "$($what): every fence hidden, no box is left" ($a -and -not $b) "$(Said $a) then $(Said $b)"
  [G]::Press(0x1B); Start-Sleep -Milliseconds 500
}

Case 'a fence that grows by its top edge'
$a = Open icon; [G]::Press(0x1B); Start-Sleep -Milliseconds 500
Pf fence move Work --rect '160,500,400,160' | Out-Null; Pf fence set Work expandUpward true | Out-Null; Pf fence set Work autoHeight true | Out-Null; Start-Sleep -Milliseconds 900
Pf fence roll Work | Out-Null; Start-Sleep -Milliseconds 1200; Pf fence unroll Work | Out-Null; Start-Sleep -Milliseconds 1500
$more = @('Beta', 'Gamma', 'Omega', 'Sigma', 'Theta', 'Zeta' | ForEach-Object { DeskFile "$_.txt" }); Start-Sleep -Milliseconds 900
$r0 = (FenceGet Work).windowRect; [G]::Click($r0.x + 40, $r0.y + 60); Start-Sleep -Milliseconds 400; [G]::Press(0x71); Start-Sleep -Milliseconds 900; $a = BoxAt icon
foreach ($p in $more) { Pf item move $p --to Work | Out-Null }; Start-Sleep -Milliseconds 2000
$b = BoxAt icon; $r = (FenceGet Work).windowRect; Shot 'icon-grown'
Check 'icon: the row of titles is below and the fence grew upward, the box goes up with the icon' ($a -and $b -and $r.y -lt $r0.y -and $b.T - $r.y -eq $a.T - $r0.y -and $b.L -eq $a.L) "fence $($r0.y) to $($r.y), $($r0.h) to $($r.h) high; box $(Said $a) to $(Said $b)"
[G]::Press(0x1B); Start-Sleep -Milliseconds 500

Case 'a rolled title as wide as its name at the right of the screen'
$a = Open icon; [G]::Press(0x1B); Start-Sleep -Milliseconds 500
$sw = [G]::GetSystemMetrics(0); Pf settings set rollUp.compactRolled true | Out-Null
Pf fence move Work --rect "$($sw - 420),120,400,260" | Out-Null; Start-Sleep -Milliseconds 900; [G]::Click($sw - 100, 340); Start-Sleep -Milliseconds 300; [G]::MoveTo(400, 600)
Pf fence roll Work | Out-Null; Start-Sleep -Milliseconds 1500; $r0 = (FenceGet Work).windowRect
# (F2 is the title's with the pointer on it; the row opens only after a wait, and the box takes the pointer first.)
[G]::MoveTo($r0.x + 30, $r0.y + 18); Start-Sleep -Milliseconds 20; [G]::MoveTo($r0.x + 32, $r0.y + 18); Start-Sleep -Milliseconds 30; [G]::Press(0x71); Start-Sleep -Milliseconds 900; [G]::Type('zz'); Start-Sleep -Milliseconds 300
$a = BoxAt title; $r0 = (FenceGet Work).windowRect; Shot 'title-narrow'
[G]::MoveTo($r0.x + $r0.w - 20, $r0.y + 14); Start-Sleep -Milliseconds 100; [G]::MoveTo($r0.x + $r0.w - 24, $r0.y + 18); Start-Sleep -Milliseconds 2500
$b = BoxAt title; $r = (FenceGet Work).windowRect; Shot 'title-hovered'
Check 'title: the pointer opens the fence to the left, the box is on the title' ($a -and $b -and $r.x -lt $r0.x -and $b.L - $r.x -eq $a.L - $r0.x -and $b.T -eq $a.T) "fence $($r0.x), $($r0.w) wide, to $($r.x), $($r.w) wide; box $(Said $a) to $(Said $b)"
[G]::Press(0x1B); Pf settings set rollUp.compactRolled false | Out-Null
PfQuit
