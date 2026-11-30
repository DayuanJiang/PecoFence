# Keys in an open list belong to the list (found by the 0.5.2 release test). In the smart
# fence editor Enter with a list open (最多显示: a click, an arrow key, Enter) was taken as the
# editor's 好: the editor closed and the choice was lost; Esc there was 取消. The rule editor on
# Settings > 整理规则 took the Esc of an open list as its Cancel. Now Enter takes the list's
# choice and Esc closes the list, and the window around it stays; with no list open Enter is 好
# and Esc is 取消 as before. Debug build (the page over CDP). The lists are the ones the page
# draws (appearance: base-select): a runtime without them cannot say whether a list is open.

# One list of the page: its value and whether it is open.
function ListState([string]$sel, [int]$i = 0) {
  $q = $sel | ConvertTo-Json
  return Js "(() => { const s = document.querySelectorAll($q)[$i]; if (!s) return null; let open = false; try { open = s.matches(':open'); } catch (e) {} return { value: s.value, n: s.options.length, open: open, label: s.getAttribute('aria-label') || s.className }; })()"
}
function ListLine([string]$sel, [int]$i = 0) { return ((ListState $sel $i) | ConvertTo-Json -Compress) }
function EdUp() { return (EditorCount) -eq 1 }
# The editor's page is gone with its window: Js must not be asked then (it has no time limit).
function EdLine([string]$sel, [int]$i = 0) { if (EdUp) { return (ListLine $sel $i) } else { return 'the editor is gone' } }
function OpenLim() {
  $m = FenceMenuOf 'Lim'; MenuPick '^Edit conditions' $m | Out-Null
  return (EditorWin)
}
function EndLim() {
  for ($k = 0; $k -lt 3 -and (EdUp); $k++) { [G]::Press(0x1B); Start-Sleep -Milliseconds 700 }
  WaitGoneWin 'PecoFence.SmartEditor' 5 | Out-Null
  Start-Sleep -Milliseconds 500
}
$Lim = '#seWindow .se-limit select'

Case 'setup'
CloseWindows
DownloadsScene
Check 'a debug build (the page is reached over CDP)' $PfDebugBuild
$env:PECOFENCE_WEBVIEW_ARGS = '--remote-debugging-port=9352'
PfStart -Lang en
Start-Sleep -Seconds 2
Pf fence create --smart downloads --title 'Lim' --rect '130,150,420,260' | Out-Null
Start-Sleep -Seconds 2
$lim0 = (SmartOf 'Lim').spec.limit

Case 'the editor: Enter in the open list takes the choice, Enter after it is OK'
$h = OpenLim
Check 'the editor opens' ($h -ne [IntPtr]::Zero -and (EdUp)) "h=$h"
PageClick $Lim
$s1 = ListState $Lim
Check 'a click opens the list' ($s1.open) ($s1 | ConvertTo-Json -Compress)
[G]::Press(0x26); Start-Sleep -Milliseconds 300
Shot 'e1-list-open'
[G]::Press(0x0D); Start-Sleep -Milliseconds 900
$up = EdUp
$after = EdLine $Lim
Check 'Enter in the open list: the editor stays open' $up "after Enter: $after; saved limit $((SmartOf 'Lim').spec.limit) (was $lim0)"
$s2 = if ($up) { ListState $Lim } else { $null }
Check 'Enter took the choice one above (100) and closed the list' ($s2 -and $s2.value -eq '100' -and -not $s2.open) "before: $($s1 | ConvertTo-Json -Compress) after: $after"
Shot 'e1-after-enter'
# With no list open Enter is the editor's OK: it saves what the list chose.
if ($up) { [G]::Press(0x0D) }
$gone = WaitGoneWin 'PecoFence.SmartEditor' 5
Start-Sleep -Milliseconds 800
$lim1 = (SmartOf 'Lim').spec.limit
Check 'Enter with no list open is OK: the editor closes and the fence shows at most 100' ($up -and $gone -and $lim1 -eq 100) "editor gone=$gone saved limit=$lim1 (was $lim0)"
EndLim

Case 'the editor: Esc in the open list closes the list, Esc after it is Cancel'
function Cancelled() { return @(PfLogAll | Where-Object { $_ -match 'smart fence editor closed.*why="cancelled"' }).Count }
$c0 = Cancelled
$h = OpenLim
Check 'the editor opens' ($h -ne [IntPtr]::Zero -and (EdUp)) "h=$h"
$v0 = (ListState $Lim).value
PageClick $Lim
[G]::Press(0x28); Start-Sleep -Milliseconds 300
$s1 = ListLine $Lim
[G]::Press(0x1B); Start-Sleep -Milliseconds 900
$up = EdUp
$after = EdLine $Lim
$s2 = if ($up) { ListState $Lim } else { $null }
Check 'Esc in the open list: the editor stays open, the list is closed, its value as before' ($up -and $s2 -and -not $s2.open -and $s2.value -eq $v0) "open list: $s1; after Esc: $after (value before $v0)"
if ($up) { [G]::Press(0x1B) }
$gone = WaitGoneWin 'PecoFence.SmartEditor' 5
Start-Sleep -Milliseconds 800
$cancelled = (Cancelled) - $c0
Check 'Esc with no list open is Cancel: the editor closes, nothing saved' ($up -and $gone -and $cancelled -ge 1 -and (SmartOf 'Lim').spec.limit -eq $lim1) "editor gone=$gone cancelled lines=$cancelled saved limit=$((SmartOf 'Lim').spec.limit) (was $lim1)"
EndLim

Case 'the editor: every list takes Enter for itself'
function EveryList() {
  trap { PfTrap $_; continue }
  $all = '#seWindow select:not(:disabled)'
  # A choice in a row's first list makes the row anew: the lists are counted at every step.
  $seen = @(); $bad = @()
  for ($i = 0; (EdUp) -and $i -lt [int](Js "document.querySelectorAll('$all').length"); $i++) {
    $s = ListState $all $i
    if (-not $s) { break }
    PageClick $all $i
    $open = (ListState $all $i).open
    [G]::Press(0x28); Start-Sleep -Milliseconds 250
    [G]::Press(0x0D); Start-Sleep -Milliseconds 800
    $up = EdUp
    $still = if ($up) { [bool](Js "[...document.querySelectorAll('#seWindow select')].some(s => { try { return s.matches(':open'); } catch (e) { return false; } })") } else { $false }
    $seen += "$($s.label)"
    if (-not $open -or -not $up -or $still) { $bad += "$($s.label): opened=$open editor=$up a list still open=$still" }
  }
  return @($seen.Count, $seen, $bad)
}
$h = OpenLim
Check 'the editor opens' ($h -ne [IntPtr]::Zero -and (EdUp)) "h=$h"
$r = EveryList
Check 'each list opened by a click, one arrow key, Enter: the list closes and the editor stays open' ($r[0] -ge 5 -and @($r[2]).Count -eq 0 -and (EdUp)) "lists: $($r[0]) ($(@($r[1]) -join ', ')); wrong: $(@($r[2]) -join ' | ')"
Shot 'e3-every-list'
EndLim

Case 'the rule editor: Esc in the open list closes the list, Enter takes the choice, Esc after it is Cancel'
$E = '#ruleList .rule.editing'
$opened = PfSettings -ReadyJs "document.querySelectorAll('#ruleList [data-row-id]').length > 0"
Check 'Settings opens' $opened ''
PageClick 'nav a[data-page=rules]'
JsWait "document.getElementById('page-rules').classList.contains('on')" 5 | Out-Null
$rid = Js "document.querySelector('#ruleList [data-row-id]').dataset.rowId"
$sig0 = (Rules | ForEach-Object { RuleSig $_ }) -join ';'
PageClick "#ruleList [data-row-id=`"$rid`"] [data-act=edit]"
Check 'the rule editor opens' ([bool](Js "!!document.querySelector('$E')")) "rule $rid"
$t0 = ListState "$E .r-target"
PageClick "$E .r-target"
$t1 = ListState "$E .r-target"
[G]::Press(0x28); Start-Sleep -Milliseconds 300
[G]::Press(0x1B); Start-Sleep -Milliseconds 800
$formUp = [bool](Js "!!document.querySelector('$E')")
$t2 = if ($formUp) { ListState "$E .r-target" } else { $null }
Check 'Esc in the open list: the rule editor stays open, the list is closed, its value as before' ($t1.open -and $formUp -and $t2 -and -not $t2.open -and $t2.value -eq $t0.value) "clicked: $($t1 | ConvertTo-Json -Compress); after Esc: editor=$formUp $($t2 | ConvertTo-Json -Compress)"
if (-not $formUp) { PageClick "#ruleList [data-row-id=`"$rid`"] [data-act=edit]" }
PageClick "$E .r-target"
[G]::Press($(if ((Js "document.querySelector('$E .r-target').selectedIndex") -eq 0) { 0x28 } else { 0x26 })); Start-Sleep -Milliseconds 300
[G]::Press(0x0D); Start-Sleep -Milliseconds 800
$formUp = [bool](Js "!!document.querySelector('$E')")
$t3 = if ($formUp) { ListState "$E .r-target" } else { $null }
Check 'Enter in the open list: another target is chosen, the list is closed, the rule editor stays open' ($formUp -and $t3 -and -not $t3.open -and $t3.value -ne $t0.value) "before: $($t0 | ConvertTo-Json -Compress) after Enter: editor=$formUp $($t3 | ConvertTo-Json -Compress)"
Shot 'r-after-enter'
[G]::Press(0x1B); Start-Sleep -Milliseconds 800
$formUp = [bool](Js "!!document.querySelector('$E')")
$sig1 = (Rules | ForEach-Object { RuleSig $_ }) -join ';'
Check 'Esc with no list open is Cancel: the rule editor closes, the rules are as before' (-not $formUp -and $sig1 -eq $sig0) "editor=$formUp rules unchanged=$($sig1 -eq $sig0)"

Case 'cleanup'
CloseWindows
PfQuit
ClearDownloads
