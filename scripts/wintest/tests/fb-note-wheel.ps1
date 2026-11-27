# Feedback #233: the wheel over a note that is longer than its fence. A plugin fence whose view
# holds a note (the store's 便签, here the test plugin viewnote with the same view) shows the
# note in place of its rows; the wheel, the scrollbar and the caret's line took their range from
# the rows' empty band and nothing moved. Every state: pointer over plain text, over a to-do's
# box, over a to-do's text, with the editor open, the caret sent to the last line, after Esc.
#   run.sh scripts/wintest/tests/fb-note-wheel.ps1                    the plugin note
#   run.sh --var Kind=builtin scripts/wintest/tests/fb-note-wheel.ps1  a note fence without a
#     plugin (what 0.4.0 had, and what stays while the store cannot be reached)
$Assets = 'C:\pf\kit\assets\plugin-view'
if (-not $Kind) { $Kind = 'plugin' }
function CellRects($w, $field) {
  $v = DumpVal $w $field
  if (-not $v -or $v -eq '-') { return @() }
  return @($v -split ';' | ForEach-Object {
    $pair = $_ -split ':'; $n = $pair[1] -split ','
    [pscustomobject]@{ i = [int]$pair[0]; l = [double]$n[0]; t = [double]$n[1]; r = [double]$n[2]; b = [double]$n[3] }
  })
}
# The display scale of a dumped window: its title row is 36 DIPs tall.
function Dpi($w) { return [double](DumpVal $w 'content_y') / 36.0 }
function ContentPt($w, $x, $y) {
  $sc = Dpi $w
  return @([int]($w.l + [double](DumpVal $w 'content_x') + $x * $sc), [int]($w.t + [double](DumpVal $w 'content_y') + $y * $sc))
}
function Scroll() { return [double](DumpVal (DumpOf 'Note' 5) 'scroll') }
# The wheel at a screen point, then the offset once the glide has ended.
function WheelRead($p, $notches) { Wheel $p[0] $p[1] $notches; Start-Sleep -Milliseconds 1200; return Scroll }
function ToTop($p) { Wheel $p[0] $p[1] 40; Start-Sleep -Milliseconds 1200 }

Case "setup ($Kind)"
CloseWindows
if ($Kind -eq 'plugin') { PfPlacePlugin "$Assets\viewnote" 'viewnote' }
# No store: a note fence without a plugin stays one.
$env:PECOFENCE_PLUGINS_URL = 'http://127.0.0.1:9/'
PfStart -Lang en -Script (DumpScript 400 12 3000)
Pf settings set tools.enabled true | Out-Null
ClearFences | Out-Null
if ($Kind -eq 'plugin') {
  $script:Note = PfPluginFence 'Note' '80,40,300,230' 'viewnote'
  $ok = $null -ne (PfWaitLog 'its view holds a note now' 10)
} else {
  $f = PfJson fence create --title Note --tool note --rect '80,40,300,230'
  $script:Note = "$(if ($f.fence) { $f.fence.id } else { $f.id })"
  $ok = "$script:Note" -ne ''
}
Start-Sleep -Seconds 1
# 40 lines, a to-do on every third: about four fences tall.
# Pasted in the editor (the way that is the same in every version and for both kinds).
$text = (1..40 | ForEach-Object { if ($_ % 3 -eq 2) { "[ ] to-do $_" } else { "plain line $_" } }) -join "`r`n"
Set-Clipboard -Value $text
$w = DumpOf 'Note' 8
$p = ContentPt $w 150 12
[G]::Click($p[0], $p[1]); $ed = WaitWin 'PecoFence.NoteEdit' 5 -Hidden
Start-Sleep -Milliseconds 500
Chord 0x11 0x56; Start-Sleep -Milliseconds 800
[G]::Press(0x1B); Start-Sleep -Milliseconds 1200
$saved = "$((FenceGet $script:Note).noteText)"
Check 'the fence is a note with 40 lines' ($ok -and @($saved -split "`n").Count -eq 40) "ok=$ok lines=$(@($saved -split "`n").Count)"
$plain = ContentPt $w 150 12
# Back at the first line, whatever the paste left (the wheel may be the thing under test).
Pf fence move $script:Note --rect '80,40,300,231' | Out-Null; Start-Sleep -Milliseconds 300
ToTop $plain
$w = DumpOf 'Note' 8
$boxes = @(CellRects $w 'note_boxes')
Check 'the first to-do''s box is in sight' ($boxes.Count -gt 0) "boxes=$(DumpVal $w 'note_boxes')"
$b = $boxes[0]
$onBox = ContentPt $w (($b.l + $b.r) / 2) (($b.t + $b.b) / 2)
$onTodo = ContentPt $w ($b.r + 40) (($b.t + $b.b) / 2)
Shot 'note-top'

Case 'the wheel, the note not being edited'
$s0 = Scroll
$s1 = WheelRead $plain -3
Check 'over plain text the wheel scrolls the note' ($s0 -eq 0 -and $s1 -gt 20) "scroll $s0 -> $s1"
Shot 'note-wheeled'
$s2 = WheelRead $plain 3
Check 'the wheel the other way brings the first line back' ($s2 -eq 0) "scroll $s1 -> $s2"
$s3 = WheelRead $onBox -2
Check 'over a to-do''s box the wheel scrolls the note' ($s3 -gt 20) "scroll -> $s3"
Check 'the wheel ticks nothing' ("$((FenceGet $script:Note).noteText)" -eq $saved) ''
ToTop $plain
$s4 = WheelRead $onTodo -2
Check 'over a to-do''s text the wheel scrolls the note' ($s4 -gt 20) "scroll -> $s4"
ToTop $plain

Case 'the wheel and the caret, the note being edited'
[G]::Click($plain[0], $plain[1]); $ed = WaitWin 'PecoFence.NoteEdit' 5 -Hidden
Check 'a click on the text opens the editor' ($ed -ne [IntPtr]::Zero) ''
Start-Sleep -Milliseconds 600
$e0 = Scroll
$e1 = WheelRead $plain -3
Check 'with the editor open the wheel scrolls the note' ($e0 -eq 0 -and $e1 -gt 20) "scroll $e0 -> $e1"
Check 'the editor stays open' ((WaitWin 'PecoFence.NoteEdit' 1 -Hidden) -ne [IntPtr]::Zero) ''
# Ctrl+End: the caret goes to the last line, which comes into view.
Chord 0x11 0x23; Start-Sleep -Milliseconds 1200
$e2 = Scroll
Check 'the caret''s line is scrolled into view (Ctrl+End)' ($e2 -gt $e1 + 100) "scroll $e1 -> $e2"
Shot 'note-editing-end'
[G]::Press(0x1B); Start-Sleep -Milliseconds 1000
Check 'Esc closes the editor and the text is the same' ((WaitGoneWin 'PecoFence.NoteEdit' 3) -and "$((FenceGet $script:Note).noteText)" -eq $saved) ''
$e3 = WheelRead $plain 40
Check 'after the editor the wheel goes back to the first line' ($e3 -eq 0) "scroll -> $e3"
ParkMouse
Remove-Item Env:PECOFENCE_PLUGINS_URL -ErrorAction SilentlyContinue
