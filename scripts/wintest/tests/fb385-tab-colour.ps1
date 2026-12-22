# Feedback #385: 标签页颜色 on 「跟随色调」 is the colour of the window's 色调, as Settings shows it for every tab. Up to
# 0.5.6 only the first tab of a window followed it: the others had no colour bar, and 色调 chosen on their page
# changed the bar of the first tab.
#   run.sh [--var Bar=left] fb385-tab-colour.ps1
trap { PfTrap $_; continue }
if (-not $Bar) { $Bar = 'top' }
Add-Type -AssemblyName System.Drawing
# The colour mark of each tab, by its strongest colour: the bar under the name, or the dot in a left column.
function Marks() {
  $d = @(PfDump | Where-Object { $_.ntabs -eq 3 })[0]
  $out = @()
  foreach ($r in $d.rects) {
    if ($Bar -eq 'left') { $x = 12; $y = [int]($r[0] + $r[1] / 2 - 5); $w = 10; $h = 10 } else { $x = [int]($r[0] + $r[1] / 2 - 9); $y = 26; $w = 18; $h = 5 }
    $b = [Px]::Grab($d.l + $x, $d.t + $y, $w, $h); $best = $null; $sat = 0
    for ($i = 0; $i -lt $w; $i++) { for ($j = 0; $j -lt $h; $j++) { $c = $b.GetPixel($i, $j); $s = [Math]::Max($c.R, [Math]::Max($c.G, $c.B)) - [Math]::Min($c.R, [Math]::Min($c.G, $c.B)); if ($s -gt $sat) { $sat = $s; $best = $c } } }
    $b.Dispose()
    # On the light plate: a mark is far more colourful than the plate, also the tinted one.
    if ($sat -lt 90) { $out += 'none' }
    elseif ($best.R -gt $best.B + 60 -and $best.R -gt $best.G + 60) { $out += 'red' }
    elseif ($best.G -gt $best.R + 40 -and $best.G -gt $best.B + 20) { $out += 'green' }
    else { $out += 'blue' }
  }
  return ($out -join ' ')
}
. C:\pf\kit\pixels.ps1
CloseWindows
PfStart -Lang 'zh-CN' -Script (DumpScript 300 10)
Pf settings set featureTips false | Out-Null
Pf settings set theme light | Out-Null
Pf settings set customTheme builtin:solid | Out-Null
Pf settings set tabBar $Bar | Out-Null
ClearFences | Out-Null
foreach ($t in '办公', '影音', '下载') { Pf fence create --title $t --rect '500,120,420,240' | Out-Null; Start-Sleep -Milliseconds 300 }
Pf fence merge 影音 --into 办公 | Out-Null; Start-Sleep -Milliseconds 500
Pf fence merge 下载 --into 办公 | Out-Null; Start-Sleep -Milliseconds 700
ParkMouse 1450 800; Start-Sleep -Milliseconds 800

Case "tabs $Bar"
Pf fence set 办公 tint '#E74856' | Out-Null; Start-Sleep -Milliseconds 800
$m = Marks; Shot 'tint-red'
Check '跟随色调: every tab has the colour of the window''s tint' ($m -eq 'red red red') $m
Pf fence set 影音 tabColor '#00B050' | Out-Null; Start-Sleep -Milliseconds 800
$m = Marks
Check 'a tab with a colour of its own keeps it, the others follow' ($m -eq 'red green red') $m
Pf fence set 下载 tint '#0078D4' | Out-Null; Start-Sleep -Milliseconds 800
$m = Marks; Shot 'tint-on-another-tab'
Check '色调 chosen for another tab of the window: every tab that follows takes it' ($m -eq 'blue green blue') $m
Pf fence set 影音 tabColor null | Out-Null; Start-Sleep -Milliseconds 800
$m = Marks
Check '跟随色调 chosen again follows' ($m -eq 'blue blue blue') $m
Pf fence set 影音 tint null | Out-Null; Start-Sleep -Milliseconds 800
$m = Marks
Check 'without a tint no tab but the shown one has a mark' ($m -match $(if ($Bar -eq 'left') { '^none none none$' } else { '^none none blue$|^none blue none$|^blue none none$' })) $m

Case 'a tinted fence becomes a tab'
Pf fence create --title 照片 --rect '980,120,300,200' | Out-Null
Pf fence set 照片 tint '#00B050' | Out-Null
Pf fence delete 影音 | Out-Null; Start-Sleep -Milliseconds 500
Pf fence set 办公 tint '#E74856' | Out-Null
Pf fence merge 照片 --into 办公 | Out-Null; Start-Sleep -Milliseconds 1200
ParkMouse 1450 800; Start-Sleep -Milliseconds 800
$m = Marks; Shot 'merged-green'
Check 'it brings its colour with it, as before' ($m -eq 'red red green') $m
Pf fence set 照片 tint '#0078D4' | Out-Null; Start-Sleep -Milliseconds 800
$m = Marks
Check '色调 chosen for it: the window and its own bar take the colour' ($m -eq 'blue blue blue') $m
PfQuit
