# A box that is typed in while the command line changes its fence: the name box of a fence and of an
# icon, and a note's editor (the filter box: left-tabs-filter.ps1, part X). The box goes along with a
# fence that is moved, and ends with its text when its place is gone. Until 0.5.6 it stayed where it had
# been, over other icons or alone on the desktop, and a note deleted that way lost what was being typed.
trap { PfTrap $_; continue }
CloseWindows
PfStart -Lang en -Script (DumpScript 250 20 1500)
Pf settings set featureTips false | Out-Null
$Class = @{ title = 'PecoFence.Rename'; icon = 'PecoFence.Rename'; note = 'PecoFence.NoteEdit' }
function BoxAt($what) { $h = [G]::FindWindowW($Class[$what], [NullString]::Value); if ($h -eq [IntPtr]::Zero -or -not [G]::IsWindowVisible($h)) { return $null }; return (Rect $h) }
function Said($b) { if ($b) { "$($b.L),$($b.T)" } else { 'none' } }
# The fence Work with one icon and the note Memo; the box of $what is open, "zz" typed in it.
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
  $a = Open $what; $r0 = (FenceGet $On).windowRect
  Pf fence move $On --x 400 --y 300 | Out-Null; Start-Sleep -Milliseconds 1200; $b = BoxAt $what; $r = (FenceGet $On).windowRect
  Check "$($what): the fence moved, the box goes with it" ($a -and $b -and $b.L - $a.L -eq $r.x - $r0.x -and $b.T - $a.T -eq $r.y - $r0.y -and $r.x -ne $r0.x) "fence $($r0.x),$($r0.y) to $($r.x),$($r.y); box $(Said $a) to $(Said $b)"
  [G]::Press(0x1B); Start-Sleep -Milliseconds 500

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
PfQuit
