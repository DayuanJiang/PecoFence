# GitHub #269 item 1: tabs in a column on the left, 标题对齐 → 靠右 (the rows stand at the column's
# end) and 向上展开. Rolled up, the fence is its column at the bottom of its place; opened upward,
# the rows must stand where they stood in the collapsed column: a click on a tab opens the fence
# and leaves the pointer on that tab. In 0.5.3 the open column kept the collapse arrow's room
# (44 DIP) under the rows and the collapsed one 8 DIP: the rows stood 36 DIP higher once open.
trap { PfTrap $_; continue }
Add-Type @"
using System; using System.Runtime.InteropServices;
public class Dpi269 { [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h); }
"@
function K269($t) { return ([Dpi269]::GetDpiForWindow([G]::FindWindowW('PecoFence.Fence', $t)) / 96.0) }
# Screen y of each row's top and bottom in the column of the window that shows tab $t.
function Rows269($t) {
  $d = DumpOf $t; $k = K269 $d.title
  $rows = @($d.rects | ForEach-Object { , @([int][math]::Round($d.t + $_[0] * $k), [int][math]::Round($d.t + ($_[0] + $_[1]) * $k)) })
  return [pscustomobject]@{ d = $d; k = $k; rows = $rows; text = (($rows | ForEach-Object { "$($_[0])..$($_[1])" }) -join ' ') }
}
function Same269($a, $b) {
  if ($a.rows.Count -ne $b.rows.Count -or $a.rows.Count -eq 0) { return $false }
  for ($i = 0; $i -lt $a.rows.Count; $i++) { if ([math]::Abs($a.rows[$i][0] - $b.rows[$i][0]) -gt 1) { return $false } }
  return $true
}

Case 'setup'
CloseWindows
$AnimWas = [Anim]::Get(); [Anim]::Set($true)
PfStart -Script (DumpScript 250 20)
ClearFences | Out-Null
Pf settings set rollUp.hoverPeek false | Out-Null
$wa = [Windows.Forms.Screen]::PrimaryScreen.WorkingArea
$x0 = $wa.Left + [int]($wa.Width * 0.4); $top = $wa.Bottom - 560
function Park269() { [G]::MoveTo($x0 - 200, $wa.Bottom - 300); Start-Sleep -Milliseconds 500 }
Pf fence create --title Back --rect "$x0,$top,460,560" | Out-Null
Pf fence create --title Orig --rect "$($wa.Left + 40),$($wa.Top + 60),300,200" | Out-Null
Pf fence create --title Third --rect "$($wa.Left + 40),$($wa.Top + 300),300,200" | Out-Null
Pf fence merge Orig --into Back | Out-Null
Pf fence merge Third --into Back | Out-Null
Pf settings set tabBar left | Out-Null
Pf fence set Back autoHeight false | Out-Null
Pf fence set Back expandUpward true | Out-Null
Start-Sleep -Milliseconds 800; Park269
# Rolled and placed while rolled: the column rests at the bottom of the fence's place, on the
# taskbar, and opens upward from there.
Pf fence roll Back | Out-Null; Start-Sleep -Milliseconds 900
Pf fence move Back --x $x0 --y $top | Out-Null; Start-Sleep -Milliseconds 900; Park269

foreach ($al in 'right', 'left') {
  Case "标题对齐 $al"
  Pf settings set titleAlign $al | Out-Null; Start-Sleep -Milliseconds 900; Park269
  $c = Rows269 'Back'
  Check "$al collapsed: the column rests on the taskbar" ($c.d.rolled -and $c.d.b -eq $wa.Bottom) "rolled=$($c.d.rolled) window=$($c.d.t)..$($c.d.b) work area bottom=$($wa.Bottom) rows=$($c.text)"
  Shot "269-$al-collapsed"
  Pf fence unroll Back | Out-Null; Start-Sleep -Milliseconds 1200; Park269
  $o = Rows269 'Back'
  Check "$al opened: upward, the bottom edge stays" (-not $o.d.rolled -and $o.d.b -eq $wa.Bottom -and $o.d.t -eq $top) "rolled=$($o.d.rolled) window=$($o.d.t)..$($o.d.b) rows=$($o.text)"
  Shot "269-$al-open"
  if ($al -eq 'right') {
    Check 'right: the rows stand where they stood in the collapsed column' (Same269 $c $o) "collapsed $($c.text) | open $($o.text)"
    # The arrow that rolls the fence up is still there: the pointer over the column shows it, a
    # click on it rolls the fence up.
    $first = $o.rows[0][0]
    $ax = $o.d.l + [int](($o.d.contentX) / 2)
    $hits = @(foreach ($y in ($o.d.t + [int](22 * $o.k)), ($o.d.b - [int](22 * $o.k))) { "$y=$(NcHit $o.d.hwnd $ax $y)" })
    Log "269 arrow probes (1 = a control, 2 = the column's free part): $($hits -join ' ') first row at $first"
  } else {
    Check 'left: the rows start at the top of the open column (as before)' ($o.rows[0][0] - $o.d.t -le [int](16 * $o.k)) "open $($o.text) window top $($o.d.t)"
  }
  Pf fence roll Back | Out-Null; Start-Sleep -Milliseconds 1000; Park269
  $c2 = Rows269 'Back'
  Check "$al collapsed again: the rows are where they were" (Same269 $c $c2) "before $($c.text) | after $($c2.text)"
}

Case 'a click on a tab of the collapsed column (右对齐)'
Pf settings set titleAlign right | Out-Null; Start-Sleep -Milliseconds 900; Park269
$c = Rows269 'Back'
$names = @($c.d.tabs)
$i = $names.Count - 1
$px = $c.d.l + [int](40 * $c.k); $py = [int](($c.rows[$i][0] + $c.rows[$i][1]) / 2)
[G]::MoveTo($px, $py); Start-Sleep -Milliseconds 300
[G]::Click($px, $py); Start-Sleep -Milliseconds 1400
$o = Rows269 'Back'
$under = -1
for ($j = 0; $j -lt $o.rows.Count; $j++) { if ($py -ge $o.rows[$j][0] -and $py -lt $o.rows[$j][1]) { $under = $j } }
FenceIds
$activeTitle = $script:IdTitle["$($o.d.active)"]
Check 'the click opens the fence on the clicked tab' (-not $o.d.rolled -and $activeTitle -eq $names[$i]) "rolled=$($o.d.rolled) active=$activeTitle clicked=$($names[$i])"
Check 'the pointer is still on the tab it clicked' ($under -eq $i) "pointer y=$py is on row $under of the open column ($($o.text)); it clicked row $i ($($names[$i]))"
Shot '269-click-open'
# A second click at the same place: still that tab, the fence stays open.
[G]::Click($px, $py); Start-Sleep -Milliseconds 1200
$o2 = Rows269 'Back'
$active2 = $script:IdTitle["$($o2.d.active)"]
Check 'a second click at the same place keeps the tab and the fence open' (-not $o2.d.rolled -and $active2 -eq $names[$i]) "rolled=$($o2.d.rolled) active=$active2"

Case 'end'
[Anim]::Set($AnimWas)
