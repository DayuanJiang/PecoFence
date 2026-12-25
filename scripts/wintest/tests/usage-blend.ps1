# 图标融入背景 (round 2026-11-27, from the usage statistics; feedback #90): with the switch on an
# icon keeps most of its colour, and the fence the pointer is in shows its icons as they are.
# An icon's colour is the mean of max(r, g, b) - min(r, g, b) over its 48 px box, on a grey
# wallpaper (the plate is grey there, so only the icon counts). 0.5.1 fails the checks marked new.
trap { PfTrap $_; continue }
function Chroma($fence, $name) { return (ChromaAt (ItemPt $fence $name)) }
function ChromaAt($pt) {
  $b = [Px]::Grab($pt[0] - 24, $pt[1] - 24, 48, 48); $px = [Px]::Pixels($b); $b.Dispose(); $s = 0
  foreach ($c in $px) { $r = ($c -shr 16) -band 255; $g = ($c -shr 8) -band 255; $bl = $c -band 255; $s += [Math]::Max($r, [Math]::Max($g, $bl)) - [Math]::Min($r, [Math]::Min($g, $bl)) }
  return [Math]::Round($s / [Math]::Max(1, $px.Count), 1)
}
function Away() { [G]::MoveTo(1500, 820); Start-Sleep -Milliseconds 700 }
function Near($a, $b, $tol) { return [Math]::Abs($a - $b) -le $tol }
# Bursts of icon extraction so far ("icons extracted" in the log): the switch must add none.
function Extractions() { return @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'icons extracted' }).Count }

Case 'calm icons and the pointer'
GreyWallpaper
$sh = New-Object -ComObject WScript.Shell
$links = @{ 'bl-edge' = 'C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe'; 'bl-paint' = "$env:WINDIR\System32\mspaint.exe"; 'bl-regedit' = "$env:WINDIR\regedit.exe"; 'bl-defrag' = "$env:WINDIR\System32\dfrgui.exe" }
foreach ($n in $links.Keys) { $s = $sh.CreateShortcut((Join-Path $PfDesk "$n.lnk")); $s.TargetPath = $links[$n]; $s.Save() }
PfStart -Lang 'zh-CN'
Pf settings set featureTips false | Out-Null
Pf settings set theme light | Out-Null
ClearFences | Out-Null
Pf fence create --title CalmA --rect '100,120,360,220' | Out-Null
Pf fence create --title CalmB --rect '520,120,360,220' | Out-Null
Pf item move (Join-Path $PfDesk 'bl-edge.lnk') (Join-Path $PfDesk 'bl-paint.lnk') --to CalmA | Out-Null
Pf item move (Join-Path $PfDesk 'bl-regedit.lnk') (Join-Path $PfDesk 'bl-defrag.lnk') --to CalmB | Out-Null
Start-Sleep -Seconds 3
Away
$offA = Chroma CalmA 'bl-edge'; $offB = Chroma CalmB 'bl-regedit'
Check 'switch off: the icons have colour to lose' ($offA -gt 30 -and $offB -gt 30) "edge=$offA regedit=$offB"

$x0 = Extractions
Pf settings set icons.chameleon true | Out-Null
Start-Sleep -Seconds 3
Away
$swOn = PfWaitLog 'calm icons switched.* on=true ' 5
Check 'switch on: the cached icons stay, none is extracted again (new)' ((Extractions) -eq $x0 -and $swOn -match 'copies=[1-9].* reload=false') "extractions $x0 -> $(Extractions); $swOn"
$onA = Chroma CalmA 'bl-edge'; $onB = Chroma CalmB 'bl-regedit'
Shot 'calm-on'
Check 'switch on: an icon keeps more than half of its colour (new)' ($onA / $offA -gt 0.5 -and $onB / $offB -gt 0.5) "edge $onA of $offA, regedit $onB of $offB"
Check 'switch on: an icon is calmer than with the switch off' ($onA / $offA -lt 0.85 -and $onB / $offB -lt 0.85) "edge $onA of $offA, regedit $onB of $offB"

# The pointer on the title row of CalmA, then on an icon of it.
$a = (FenceGet CalmA).windowRect; $b = (FenceGet CalmB).windowRect
[G]::MoveTo($a.x + 200, $a.y + 18); Start-Sleep -Milliseconds 400
$inA = Chroma CalmA 'bl-edge'; $restB = Chroma CalmB 'bl-regedit'
Shot 'pointer-in-a'
Check 'pointer in a fence: its icons show their full colour (new)' (Near $inA $offA 2) "edge $inA, off $offA, calm $onA"
Check 'pointer in a fence: the other fence stays calm' (Near $restB $onB 2) "regedit $restB, calm $onB"
$p = ItemPt CalmA 'bl-paint'
[G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 300
$inA2 = Chroma CalmA 'bl-edge'
Check 'pointer on an icon: the fence keeps its full colours (new)' (Near $inA2 $offA 2) "edge $inA2, off $offA"

# Over to CalmB, then away.
[G]::MoveTo($b.x + 200, $b.y + 18); Start-Sleep -Milliseconds 400
$backA = Chroma CalmA 'bl-edge'; $inB = Chroma CalmB 'bl-regedit'
Check 'pointer in the other fence: the first one is calm again' (Near $backA $onA 2) "edge $backA, calm $onA"
Check 'pointer in the other fence: that one shows its full colour (new)' (Near $inB $offB 2) "regedit $inB, off $offB"
Away
$endA = Chroma CalmA 'bl-edge'; $endB = Chroma CalmB 'bl-regedit'
Check 'pointer away: both fences are calm' ((Near $endA $onA 2) -and (Near $endB $onB 2)) "edge $endA, regedit $endB"

# One fence is left out of it (GitHub #222): fence set <fence> blendIcons false.
Pf fence set CalmA blendIcons false | Out-Null
Away
$outA = Chroma CalmA 'bl-edge'; $outB = Chroma CalmB 'bl-regedit'
Shot 'one-left-out'
Check 'a fence that is left out shows its full colours at rest, the other stays calm' ((Near $outA $offA 2) -and (Near $outB $onB 2) -and (FenceGet CalmA).blendIcons -eq $false -and (FenceGet CalmB).blendIcons -eq $true) "edge $outA of $offA, regedit $outB, calm $onB"
[G]::MoveTo($a.x + 200, $a.y + 18); Start-Sleep -Milliseconds 400; Away
Check 'the pointer in it and away changes nothing there' (Near (Chroma CalmA 'bl-edge') $offA 2) ''
# As tabs of one window each keeps its own: the icons stand in CalmA's window as in their own.
$pa = ItemPt CalmA 'bl-edge'; $pb = ItemPt CalmB 'bl-regedit'; $pb = @(($pb[0] - $b.x + $a.x), ($pb[1] - $b.y + $a.y))
Pf fence merge CalmB --into CalmA | Out-Null; Start-Sleep -Milliseconds 800
[G]::Click($a.x + 118, $a.y + 18); Start-Sleep -Milliseconds 700; Away; Shot 'tab-calm'
$tabB = ChromaAt $pb
[G]::Click($a.x + 40, $a.y + 18); Start-Sleep -Milliseconds 700; Away; Shot 'tab-left-out'
$tabA = ChromaAt $pa
Check 'as tabs of one window each keeps its own' ((Near $tabA $offA 2) -and (Near $tabB $onB 2)) "edge $tabA of $offA, regedit $tabB, calm $onB"
Pf fence detach CalmB | Out-Null; Pf fence move CalmB --x 520 --y 120 | Out-Null; Start-Sleep -Milliseconds 600
PfStart -Lang 'zh-CN'
Start-Sleep -Seconds 4
Away
Check 'after a start it is still left out' ((Near (Chroma CalmA 'bl-edge') $offA 2) -and (Near (Chroma CalmB 'bl-regedit') $onB 2)) ''
Pf fence set CalmA blendIcons true | Out-Null

# A start with the switch on.
PfStart -Lang 'zh-CN'
Start-Sleep -Seconds 4
Away
$startA = Chroma CalmA 'bl-edge'; $startB = Chroma CalmB 'bl-regedit'
Check 'a start with the switch on: the icons are calm' ((Near $startA $onA 2) -and (Near $startB $onB 2)) "edge $startA, regedit $startB, calm $onA and $onB"
$x0 = Extractions

Pf settings set icons.chameleon false | Out-Null
Start-Sleep -Seconds 3
Away
$swOff = PfWaitLog 'calm icons switched.* on=false ' 5
Check 'switch off: the calm copies and their uploads go, no icon is extracted again (new)' ((Extractions) -eq $x0 -and $swOff -match 'copies=[1-9].* uploads_dropped=[1-9].* reload=false') "extractions $x0 -> $(Extractions); $swOff"
$offA2 = Chroma CalmA 'bl-edge'
Check 'switch off again: the full colour is back' (Near $offA2 $offA 2) "edge $offA2, off $offA"
PfQuit
