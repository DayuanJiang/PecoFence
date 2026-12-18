# What a light plugin is told when its fence gets another size without a drag (found by the store-plugins teammate
# with the weather plugin on bin-152: sized by the command line it kept its one-line view until its next view).
# The plugin of assets\sp-size has no timer: its one row says "size W x H, resize events N", shown at its start and
# at each resize event, so the text is what the plugin knew when it last heard of a size.
#   S  at its start
#   C  the command line's fence move: another height, another width
#   T  the title row folded away for good (titleOnHover never) and back: the content grows by the row
#   N  a snapshot restored
#   D  a drag of the bottom edge: one event, at its end
#   Z  Ctrl+Z of that drag
# Before the change only S and D told the plugin; C, T, N and Z left it with the old size.
trap { PfTrap $_; continue }
function Told($f) { return (FenceOut $f) }
function Events($f) { if ((FenceOut $f) -match 'resize events (\d+)') { return [int]$Matches[1] }; return -1 }

Case 'S at the start'
CloseWindows
PfPlacePlugin 'C:\pf\kit\assets\sp-size' 'sp-size'
PfStart -Lang zh-CN
Pf settings set tools.enabled true | Out-Null
ClearFences | Out-Null
[G]::MoveTo(1500, 300)
$f = PfPluginFence 'Size' '620,60,360,200' 'sp-size'; Start-Sleep -Seconds 4
Check 'S the plugin knows its size at the start' ((Told $f) -match 'size 360 x 164, resize events 0') (Told $f)

Case 'C the command line'
Pf fence move $f --rect '620,60,360,290' | Out-Null; Start-Sleep -Seconds 2
Check 'C1 another height: the plugin is told, once' ((Told $f) -match 'size 360 x 254, resize events 1') "window $((FenceGet $f).windowRect.h) high | $(Told $f)"
Pf fence move $f --rect '620,60,420,290' | Out-Null; Start-Sleep -Seconds 2
Check 'C2 another width: the plugin is told, once' ((Told $f) -match 'size 420 x 254, resize events 2') "window $((FenceGet $f).windowRect.w) wide | $(Told $f)"
Pf fence move $f --rect '640,80,420,290' | Out-Null; Start-Sleep -Seconds 2
Check 'C3 another place and the same size: no event' ((Told $f) -match 'size 420 x 254, resize events 2') (Told $f)

Case 'T the title row'
Pf fence set $f titleOnHover never | Out-Null; Start-Sleep -Seconds 2
$e = Events $f
Check 'T1 the title row folded away for good: the content has the row''s height too' ((Told $f) -match 'size 420 x 290, resize events 3') (Told $f)
Pf fence set $f titleOnHover default | Out-Null; Start-Sleep -Seconds 2
Check 'T2 the title row back: the content is as before' ((Told $f) -match 'size 420 x 254, resize events 4') (Told $f)

Case 'N a snapshot restored'
Pf snapshot save 'size-told' | Out-Null
$snap = @(Snaps | Where-Object { $_.name -eq 'size-told' })[0]
Pf fence move $f --rect '640,80,360,200' | Out-Null; Start-Sleep -Seconds 2
$before = Told $f
Pf snapshot restore $snap.id | Out-Null; Start-Sleep -Seconds 3
Check 'N the fence has the snapshot''s size again and the plugin is told' ($before -match 'size 360 x 164' -and (Told $f) -match 'size 420 x 254') "after the move: $before | after the restore: $(Told $f)"

Case 'D a drag of the bottom edge'
$e = Events $f
$r = (FenceGet $f).windowRect
$x = $r.x + [int]($r.w / 2); $y = $r.y + $r.h
[G]::MoveTo($x, $y); Start-Sleep -Milliseconds 300; MDown; Start-Sleep -Milliseconds 150
Glide $x $y $x ($y + 10) 10 30; Start-Sleep -Milliseconds 200; MUp; Start-Sleep -Seconds 2
Check 'D ten pixels down: the plugin is told once, at the end of the drag' ((Told $f) -match 'size 420 x 264' -and (Events $f) -eq $e + 1) "events before $e | $(Told $f)"

Case 'Z Ctrl+Z of the drag'
$e = Events $f
[G]::KeyDown(0x11); [G]::Press(0x5A); [G]::KeyUp(0x11); Start-Sleep -Seconds 3
Check 'Z the fence has its size of before the drag and the plugin is told' ((FenceGet $f).windowRect.h -eq 290 -and (Told $f) -match 'size 420 x 254' -and (Events $f) -eq $e + 1) "window $((FenceGet $f).windowRect.h) high; events before $e | $(Told $f)"
PfQuit
