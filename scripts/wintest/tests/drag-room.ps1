# The icons make room for dragged icons (dndin-14): in a 手动 fence the cell under a resting
# pointer becomes the room for the icons of a drag of our own, and the others glide aside.
#   R  the recorded scene of the before / after clip: a reorder with two rests, then an icon
#      taken to the fence beside. --var Old=1 for a build without the room: the steps run,
#      where the icons stand is only noted.
#   T  Esc and leaving the fence glide back; a pass over the fence; three icons at once;
#      animations off; a folder among the icons; 300 icons; a room that pushes rows out of
#      view (the edge scroll and the wheel of the drag reach them, Esc there glides back);
#      a fence grouped by date and the icons of 「桌面」 make no room; 24 icons at once;
#      list and details views; three icons of the fence that do not stand together; an
#      auto-height fence that grows with the room, and the fences below it that it pushes.
if (-not $Part) { $Part = 'RT' }
. C:\pf\kit\rec.ps1
trap { PfTrap $_; continue }

function Names($t) { return @(@(PfJson item list --fence $t) | Where-Object { $_ -and $_.name } | ForEach-Object { $_.name -replace '\.(txt|lnk)$', '' }) }
function Short($t) { return ((Names $t | ForEach-Object { ($_ -split ' ')[0] }) -join ' ') }
function LogPos() { $p = PfLogPath; if (-not (Test-Path $p)) { return 0 }; $fs = [IO.File]::Open($p, 'Open', 'Read', 'ReadWrite'); $n = $fs.Length; $fs.Close(); return $n }
function LogSince($pos, $regex) {
  $p = PfLogPath; if (-not (Test-Path $p)) { return @() }
  $fs = [IO.File]::Open($p, 'Open', 'Read', 'ReadWrite'); $fs.Position = $pos
  $sr = New-Object IO.StreamReader($fs, [Text.Encoding]::UTF8); $buf = $sr.ReadToEnd(); $sr.Close()
  return @($buf -split "`n" | Where-Object { $_ -match $regex })
}
function Hold($x0, $y0, $x1, $y1, $ms = 600) {
  [G]::MoveTo($x0, $y0); Start-Sleep -Milliseconds 200
  MDown; Start-Sleep -Milliseconds 250
  Glide $x0 $y0 $x1 $y1 16 30
  Start-Sleep -Milliseconds $ms
}
function Drop($ms = 1000) { MUp; Start-Sleep -Milliseconds $ms }
function CtrlZ() { Chord 0x11 0x5A; Start-Sleep -Milliseconds 1300 }
$Stems = @('报告', '预算表', '会议纪要', '照片说明', '待办', '发票', '行程安排', '清单', '合同', '名单')
function MkFiles($prefix, $n) { for ($i = 1; $i -le $n; $i++) { [IO.File]::WriteAllText((Join-Path $PfDesk ("{0}{1:D2} {2}.txt" -f $prefix, $i, $Stems[($i - 1) % $Stems.Count])), "gap $prefix $i") } }
function NewFence($title, $rect) { Pf fence create --title $title --rect $rect | Out-Null; Pf fence set $title sort manual | Out-Null }
# A point in the cell of icon $i, a little left of its middle (on the st-dndin build the nearest boundary is then the one before that icon).
function Gap($t, $i) { $b = CellPt $t $i; return @(($b[0] - 14), $b[1]) }
function Want($name, $ok, $detail) { if (-not $Old) { Check $name $ok $detail } else { Log "notes $name (a build without the room, not checked): $detail" } }
function Scroll($t) { return [double](DumpVal (DumpOf $t) 'scroll') }
function Rooms($pos) { return @(LogSince $pos 'they make room there').Count }
function Closes($pos) { return @(LogSince $pos 'the room closes').Count }

Case 'setup'
CloseWindows
MkFiles 'aa' 10; MkFiles 'bb' 6; MkFiles 'ss' 8
foreach ($n in 'g1 a', 'g2 b', 'g4 c', 'g5 d') { [IO.File]::WriteAllText((Join-Path $PfDesk "$n.txt"), "gap $n") }
New-Item -ItemType Directory -Force (Join-Path $PfDesk 'g3 dir') | Out-Null
if ($Part -match 'T') { MkFiles 'zz' 300 }
[Anim]::Set($true)
PfStart -Script (DumpScript 400 14) -Lang 'zh-CN'
Start-Sleep -Seconds 3
ClearFences | Out-Null
NewFence 'Alpha' '60,60,340,340'
NewFence 'Beta' '420,60,340,340'
Start-Sleep -Milliseconds 800
Pf item move --glob 'aa*.txt' --to Alpha | Out-Null; Pf item move --glob 'bb*.txt' --to Beta | Out-Null
NewFence 'Gamma' '800,60,340,340'; NewFence 'Big' '60,440,700,300'; NewFence 'Small' '800,440,340,230'
Start-Sleep -Milliseconds 600
Pf item move --glob 'g*' --to Gamma | Out-Null; Pf item move --glob 'ss*.txt' --to Small | Out-Null
if ($Part -match 'T') { Pf item move --glob 'zz*.txt' --to Big | Out-Null }
Start-Sleep -Milliseconds 1500
ParkMouse 1300 800
$A0 = 'aa01 aa02 aa03 aa04 aa05 aa06 aa07 aa08 aa09 aa10'
Check 'setup: Alpha 10 in order, Beta 6' ((Short 'Alpha') -eq $A0 -and (Short 'Beta') -eq 'bb01 bb02 bb03 bb04 bb05 bb06') "Alpha [$(Short 'Alpha')] Beta [$(Short 'Beta')]"

if ($Part -match 'R') {
  Case 'R recorded scene'
  $c0 = CellPt 'Alpha' 0; $g6 = Gap 'Alpha' 5; $g3 = Gap 'Alpha' 2
  $pos = LogPos
  RecStart 'dndin-14' -X 40 -Y 40 -W 740 -H 380 -Fps 30
  Start-Sleep -Milliseconds 500
  RecMark '把第一个图标拖到第二行的第二个位置，停一下'
  Hold $c0[0] $c0[1] $g6[0] $g6[1] 1200
  RecMark '再移到第一行的第三个位置'
  Glide $g6[0] $g6[1] $g3[0] $g3[1] 14 30; Start-Sleep -Milliseconds 1200
  RecMark '松手'
  Drop 800
  # off the icon, so its tooltip does not come up over the scene
  $aw = (FenceGet 'Alpha').windowRect; [G]::MoveTo($aw.x + $aw.w - 40, $aw.y + $aw.h - 30); Start-Sleep -Milliseconds 700
  Want 'R1 the icon stands third, where it was let go' ((Short 'Alpha') -eq 'aa02 aa03 aa01 aa04 aa05 aa06 aa07 aa08 aa09 aa10') "Alpha [$(Short 'Alpha')]"
  $c4 = CellPt 'Alpha' 4; $b2 = Gap 'Beta' 2
  RecMark '把另一个图标拖到旁边栅栏的第三个位置'
  Hold $c4[0] $c4[1] $b2[0] $b2[1] 1200
  RecMark '松手'
  Drop 900
  $bw = (FenceGet 'Beta').windowRect; [G]::MoveTo($bw.x + $bw.w - 40, $bw.y + $bw.h - 30); Start-Sleep -Milliseconds 900
  RecStop
  Want 'R2 it stands third in the other fence' ((Short 'Beta') -match '^bb01 bb02 aa0\d bb03 bb04 bb05 bb06$') "Beta [$(Short 'Beta')]"
  Log "notes R: rooms made $(Rooms $pos), closed $(Closes $pos)"
  foreach ($l in @(LogSince $pos 'drag over a place between the icons') | Select-Object -First 12) { Log ("notes R: " + $l.Substring(0, [Math]::Min(230, $l.Length))) }
  CtrlZ; CtrlZ
  Start-Sleep -Milliseconds 600
  Check 'R3 two Ctrl+Z put both back' ((Short 'Alpha') -eq $A0 -and (Short 'Beta') -eq 'bb01 bb02 bb03 bb04 bb05 bb06') "Alpha [$(Short 'Alpha')] Beta [$(Short 'Beta')]"
}

if ($Part -match 'T') {
  Case 'T1 Esc closes the room and changes nothing'
  $c0 = CellPt 'Alpha' 0; $g6 = Gap 'Alpha' 5
  $pos = LogPos
  Hold $c0[0] $c0[1] $g6[0] $g6[1] 900
  Shot 't1-held'
  [G]::Press(0x1B); Start-Sleep -Milliseconds 700
  MUp; Start-Sleep -Milliseconds 800
  Shot 't1-after-esc'
  Check 'T1 the order is the old one' ((Short 'Alpha') -eq $A0) "Alpha [$(Short 'Alpha')] rooms $(Rooms $pos) closes $(Closes $pos)"
  Check 'T1 the room was made and closed' ((Rooms $pos) -ge 1 -and (Closes $pos) -ge 1) "rooms $(Rooms $pos) closes $(Closes $pos)"
  $cl = [string](@(LogSince $pos 'the room closes') | Select-Object -Last 1) -replace '^.*drag over a place', 'drag over a place'
  Check 'T1 after Esc the icons glide back' ($cl -match 'gliding=[1-9]' -and $cl -match 'animated=true') $cl
  # The same when the drag leaves the fence for the desktop.
  $pos = LogPos
  Hold $c0[0] $c0[1] $g6[0] $g6[1] 900
  $out = FreeSpot 1350 760
  Glide $g6[0] $g6[1] $out[0] $out[1] 12 30; Start-Sleep -Milliseconds 600
  $cl = [string](@(LogSince $pos 'the room closes') | Select-Object -Last 1) -replace '^.*drag over a place', 'drag over a place'
  [G]::Press(0x1B); Start-Sleep -Milliseconds 400; MUp; Start-Sleep -Milliseconds 800
  Check 'T1 dragged out of the fence: the room closes and the icons glide back' ($cl -match 'gliding=[1-9]' -and (Short 'Alpha') -eq $A0) "$cl; Alpha [$(Short 'Alpha')]"

  Case 'T2 the pointer moved over many places: one room at a time, no flicker at rest'
  $pos = LogPos
  Hold $c0[0] $c0[1] $g6[0] $g6[1] 300
  $n0 = (Rooms $pos) + (Closes $pos)
  Start-Sleep -Milliseconds 2000
  $n1 = (Rooms $pos) + (Closes $pos)
  Check 'T2 a resting pointer changes nothing' ($n1 -eq $n0) "changes while moving $n0, after 2 s at rest $n1"
  # a fast pass over four cells makes no room on the way (the pointer has to rest)
  $pos2 = LogPos
  $c9 = CellPt 'Alpha' 9
  Glide $g6[0] $g6[1] $c0[0] $c0[1] 6 12
  Glide $c0[0] $c0[1] $c9[0] $c9[1] 10 12
  $onWay = (Rooms $pos2)
  # no caret to move in a fence that makes room: the cells the pointer crossed draw nothing
  $aid = (FenceGet 'Alpha').id
  $whole = @(LogSince $pos2 "content draw fence=$aid .*part=`"all`"").Count
  Start-Sleep -Milliseconds 700
  Check 'T2 the pass over the cells does not draw the whole content at every cell' ($aid -and $whole -le 2) "fence ${aid}: whole-content draws during the pass over eight cells: $whole"
  Check 'T2 a pass over the fence opens one room, where the pointer came to rest' ($onWay -le 1 -and (Rooms $pos2) -ge 1 -and (Rooms $pos2) -le 2) "rooms right after the pass $onWay, after the rest $(Rooms $pos2)"
  Drop 1500
  Check 'T2 dropped on the last place' ((Short 'Alpha') -eq 'aa02 aa03 aa04 aa05 aa06 aa07 aa08 aa09 aa10 aa01') "Alpha [$(Short 'Alpha')]"
  CtrlZ
  Check 'T2 Ctrl+Z' ((Short 'Alpha') -eq $A0) "Alpha [$(Short 'Alpha')]"

  Case 'T3 three icons at once to the other fence'
  $c1 = CellPt 'Alpha' 1; $c2 = CellPt 'Alpha' 2
  [G]::Click($c0[0], $c0[1]); Start-Sleep -Milliseconds 200
  [G]::KeyDown(0x11); [G]::Click($c1[0], $c1[1]); Start-Sleep -Milliseconds 150; [G]::Click($c2[0], $c2[1]); [G]::KeyUp(0x11); Start-Sleep -Milliseconds 300
  $b1 = Gap 'Beta' 1
  $pos = LogPos
  Hold $c1[0] $c1[1] $b1[0] $b1[1] 1000
  Shot 't3-held'
  Drop 1500
  Check 'T3 the three stand after the first' ((Short 'Beta') -eq 'bb01 aa01 aa02 aa03 bb02 bb03 bb04 bb05 bb06') "Beta [$(Short 'Beta')] rooms $(Rooms $pos)"
  CtrlZ
  Check 'T3 Ctrl+Z' ((Short 'Alpha') -eq $A0) "Alpha [$(Short 'Alpha')]"

  Case 'T4 animations off: the icons take their places at once'
  [Anim]::Set($false); Start-Sleep -Milliseconds 1500
  $pos = LogPos
  # a pass over the fence first: the pointer has to rest with animations off too
  $c9 = CellPt 'Alpha' 9
  [G]::MoveTo($c0[0], $c0[1]); Start-Sleep -Milliseconds 200
  MDown; Start-Sleep -Milliseconds 250
  Glide $c0[0] $c0[1] $c9[0] $c9[1] 10 12
  Glide $c9[0] $c9[1] $g6[0] $g6[1] 10 12
  $onWay = Rooms $pos
  Start-Sleep -Milliseconds 500
  Shot 't4-held-no-animation'
  $l = @(LogSince $pos 'they make room there') | Select-Object -Last 1
  Drop 1200
  Check 'T4 animations off: a pass over the fence opens no room on the way' ($onWay -eq 0 -and (Rooms $pos) -ge 1) "rooms right after the pass $onWay, after the rest $(Rooms $pos)"
  Check 'T4 room made without a glide' ($l -and $l -match 'animated=false') ("" + $l).Substring(0, [Math]::Min(200, ("" + $l).Length))
  Check 'T4 the icon went there' ((Short 'Alpha') -eq 'aa02 aa03 aa04 aa05 aa06 aa01 aa07 aa08 aa09 aa10') "Alpha [$(Short 'Alpha')]"
  [Anim]::Set($true); Start-Sleep -Milliseconds 800
  CtrlZ

  Case 'T5 a folder among the icons'
  $dir = Join-Path $PfDesk 'g3 dir'
  Check 'T5 setup: four files and a folder, the folder third' ((Short 'Gamma') -eq 'g1 g2 g3 g4 g5') "Gamma [$(Short 'Gamma')]"
  $g4 = CellPt 'Gamma' 4; $r0 = Gap 'Gamma' 0; $k2 = CellPt 'Gamma' 2; $k3 = CellPt 'Gamma' 3
  # The room opens at the first place: the folder now stands fourth. The pointer goes to the
  # third place, where the folder stood before: a file is drawn there now.
  $pos = LogPos
  Hold $g4[0] $g4[1] $r0[0] $r0[1] 800
  Glide $r0[0] $r0[1] $k2[0] $k2[1] 10 30; Start-Sleep -Milliseconds 800
  Shot 't5-on-the-folders-old-place'
  Drop 1500
  $inDir = @(Get-ChildItem -LiteralPath $dir -ErrorAction SilentlyContinue).Count
  Check 'T5 let go where the folder stood before the icons made room: the icon takes that place, nothing goes into the folder' ((Short 'Gamma') -eq 'g1 g2 g5 g3 g4' -and $inDir -eq 0) "Gamma [$(Short 'Gamma')], files in the folder $inDir, rooms $(Rooms $pos)"
  CtrlZ
  Check 'T5 Ctrl+Z' ((Short 'Gamma') -eq 'g1 g2 g3 g4 g5') "Gamma [$(Short 'Gamma')]"
  # Again, and on to the folder where it is drawn now (fourth): it takes the file, and the
  # room stays open under it meanwhile.
  $pos = LogPos
  Hold $g4[0] $g4[1] $r0[0] $r0[1] 800
  $rooms0 = Rooms $pos
  Glide $r0[0] $r0[1] $k3[0] $k3[1] 10 30; Start-Sleep -Milliseconds 900
  Shot 't5-on-the-folder'
  $closed = Closes $pos; $rooms1 = Rooms $pos
  Drop 2000
  $inDir = @(Get-ChildItem -LiteralPath $dir -ErrorAction SilentlyContinue | ForEach-Object { $_.Name }) -join ', '
  Check 'T5 let go on the folder where it is drawn while the icons stand apart: the file is in the folder' ($inDir -eq 'g5 d.txt' -and (Short 'Gamma') -eq 'g1 g2 g3 g4') "in the folder [$inDir], Gamma [$(Short 'Gamma')]"
  Check 'T5 the room stayed open while the pointer was on the folder' ($closed -eq 0 -and $rooms1 -eq $rooms0 -and $rooms0 -ge 1) "rooms before the folder $rooms0, after $rooms1, closed $closed"
  # A file taken slowly from the place beside the folder onto the folder: the pointer is
  # under way all the time, so the folder keeps its place and takes the file.
  $pos = LogPos
  $k1 = CellPt 'Gamma' 1; $k2 = CellPt 'Gamma' 2
  [G]::MoveTo($k1[0], $k1[1]); Start-Sleep -Milliseconds 200
  MDown; Start-Sleep -Milliseconds 250
  Glide $k1[0] $k1[1] $k2[0] $k2[1] 16 35
  $onWay = Rooms $pos
  Start-Sleep -Milliseconds 600
  Drop 2000
  $inDir = @(Get-ChildItem -LiteralPath $dir -ErrorAction SilentlyContinue | ForEach-Object { $_.Name } | Sort-Object) -join ', '
  Check 'T5 a file taken slowly from beside the folder onto it: no room opens on the way, the file is in the folder' ($onWay -eq 0 -and $inDir -eq 'g2 b.txt, g5 d.txt' -and (Short 'Gamma') -eq 'g1 g3 g4') "rooms on the way $onWay; in the folder [$inDir]; Gamma [$(Short 'Gamma')]"

  Case 'T6 a fence of 300 icons'
  $b0 = CellPt 'Beta' 0; $z = Gap 'Big' 5
  $pos = LogPos
  Hold $b0[0] $b0[1] $z[0] $z[1] 900
  $l = [string](@(LogSince $pos 'they make room there') | Select-Object -Last 1)
  $looked = if ($l -match 'looked_at=(\d+)') { [int]$Matches[1] } else { -1 }
  $all = if ($l -match 'icons=(\d+)') { [int]$Matches[1] } else { -1 }
  Shot 't6-held'
  Drop 1500
  $big = @(Names 'Big')
  Check 'T6 the room in a fence of 300 icons looks only at the icons near the part in view' ($all -eq 300 -and $looked -gt 0 -and $looked -le 120) "icons $all, looked at $looked"
  Check 'T6 the icon stands sixth' ($big.Count -eq 301 -and $big[5] -like 'bb01*') "Big has $($big.Count), sixth: $($big[5])"
  CtrlZ
  Case 'T7 a room that pushes the last rows out of view'
  $sr = (FenceGet 'Small').windowRect
  [G]::MoveTo($sr.x + 170, $sr.y + 120); Start-Sleep -Milliseconds 300
  [CW]::Wheel(-6); Start-Sleep -Milliseconds 1000; $max0 = Scroll 'Small'
  [CW]::Wheel(6); Start-Sleep -Milliseconds 1000
  $c0 = CellPt 'Alpha' 0
  [G]::Click($c0[0], $c0[1]); Start-Sleep -Milliseconds 200
  [G]::KeyDown(0x11); foreach ($i in 1..4) { $c = CellPt 'Alpha' $i; [G]::Click($c[0], $c[1]); Start-Sleep -Milliseconds 150 }; [G]::KeyUp(0x11); Start-Sleep -Milliseconds 300
  $c2 = CellPt 'Alpha' 2; $s0 = Gap 'Small' 0
  $pos = LogPos
  Hold $c2[0] $c2[1] $s0[0] $s0[1] 900
  # held at the bottom edge: the fence scrolls on under the drag
  Glide $s0[0] $s0[1] ($sr.x + 170) ($sr.y + $sr.h - 10) 10 30; Start-Sleep -Milliseconds 2000
  $s1 = Scroll 'Small'
  Shot 't7-held-at-the-edge'
  Check 'T7 held at the bottom edge the fence scrolls to the rows the room pushed down' ((Rooms $pos) -ge 1 -and $s1 -gt $max0 + 60) "the fence by itself scrolls to $max0; with the room of five, held at the edge: $s1"
  # Esc there: the room closes, the content ends above the place the fence is scrolled to.
  # The offset goes back with the room and the icons glide from where they stand.
  [G]::Press(0x1B); Start-Sleep -Milliseconds 700; MUp; Start-Sleep -Milliseconds 600
  $cl = [string](@(LogSince $pos 'the room closes') | Select-Object -Last 1) -replace '^.*drag over a place', 'drag over a place'
  $back = if ($cl -match 'scroll_back=([\d.]+)') { [double]$Matches[1] } else { -1 }
  $s4 = Scroll 'Small'
  Check 'T7 Esc at those rows: the fence goes back by what the room added and the icons glide from where they stand' ($back -gt 60 -and $cl -match 'gliding=[1-9]' -and $s4 -le $max0 + 1 -and (Short 'Alpha') -eq $A0) "scrolled to $s1, taken back by $back, now at $s4; $cl"
  # again, in the middle of the fence: the wheel takes it down to those rows and up again
  $pos = LogPos
  Hold $c2[0] $c2[1] $s0[0] $s0[1] 900
  Glide $s0[0] $s0[1] ($sr.x + 170) ($sr.y + 130) 6 30; Start-Sleep -Milliseconds 500
  [CW]::Wheel(-6); Start-Sleep -Milliseconds 1000; $s3 = Scroll 'Small'
  [CW]::Wheel(6); Start-Sleep -Milliseconds 1000; $s2 = Scroll 'Small'
  Drop 1500
  Check 'T7 the wheel under the drag scrolls down to those rows and up again' ((Rooms $pos) -ge 1 -and $s3 -gt $max0 + 60 -and $s2 -lt $s3 - 60) "after the wheel down $s3, up again $s2"
  Check 'T7 the five icons are in the fence' (@(Names 'Small').Count -eq 13 -and @(Names 'Alpha').Count -eq 5) "Small $(@(Names 'Small').Count), Alpha $(@(Names 'Alpha').Count)"
  CtrlZ
  Check 'T7 Ctrl+Z' ((Short 'Alpha') -eq $A0) "Alpha [$(Short 'Alpha')]"

  # (Grouping by date sorts the fence by date, so it takes icons of another fence as a sorted
  # fence does.)
  Case 'T8 a fence grouped by date and the icons of 「桌面」: no room'
  Pf fence set Beta groupByDate true | Out-Null; Start-Sleep -Milliseconds 1200
  $c0 = CellPt 'Alpha' 0; $b1 = CellPt 'Beta' 1; $b2 = CellPt 'Beta' 2
  $pos = LogPos
  Hold $c0[0] $c0[1] ([int](($b1[0] + $b2[0]) / 2)) $b2[1] 900
  $rooms = Rooms $pos
  Shot 't8-grouped-held'
  Drop 1500
  Check 'T8 grouped by date: no room is made, the icon goes into the fence as before' ($rooms -eq 0 -and (Short 'Beta') -match 'aa01' -and @(Names 'Beta').Count -eq 7) "rooms $rooms; Beta [$(Short 'Beta')]"
  CtrlZ
  Pf fence set Beta groupByDate false | Out-Null; Pf fence set Beta sort manual | Out-Null; Start-Sleep -Milliseconds 800
  $d0 = CellPt 'inbox' 0
  $pos = LogPos
  Hold $c0[0] $c0[1] $d0[0] ($d0[1] + 44) 900
  $rooms = Rooms $pos
  [G]::Press(0x1B); Start-Sleep -Milliseconds 400; MUp; Start-Sleep -Milliseconds 800
  Check 'T8 held on an icon of 「桌面」: no room' ($rooms -eq 0 -and (Short 'Alpha') -eq $A0) "rooms $rooms; Alpha [$(Short 'Alpha')]"

  Case 'T9 twenty-four icons at once (the drag shield of 20 and more icons is up)'
  $z0 = CellPt 'Big' 0; $z23 = CellPt 'Big' 23
  [G]::Click($z0[0], $z0[1]); Start-Sleep -Milliseconds 200
  [G]::KeyDown(0x10); [G]::Click($z23[0], $z23[1]); [G]::KeyUp(0x10); Start-Sleep -Milliseconds 400
  $picked = DumpVal (DumpOf 'Big') 'selected'
  $a1 = Gap 'Alpha' 1
  $pos = LogPos
  Hold $z0[0] $z0[1] $a1[0] $a1[1] 1000
  $l = [string](@(LogSince $pos 'they make room there') | Select-Object -Last 1)
  $shield = @(LogSince $pos 'drag shield raised').Count
  Shot 't9-held'
  Drop 2000
  $alpha = @(Names 'Alpha')
  Check 'T9 the room for 24 icons opens after the first icon and they land there' ($picked -eq '24' -and $shield -eq 1 -and $l -match 'dragged=24' -and $alpha.Count -eq 34 -and $alpha[0] -like 'aa01*' -and $alpha[1] -like 'zz*' -and $alpha[24] -like 'zz*' -and $alpha[25] -like 'aa02*') "selected $picked; shield raised $shield; Alpha has $($alpha.Count): $($alpha[0]), $($alpha[1]) ... $($alpha[24]), $($alpha[25])"
  CtrlZ
  Check 'T9 Ctrl+Z' ((Short 'Alpha') -eq $A0 -and @(Names 'Big').Count -eq 300) "Alpha [$(Short 'Alpha')], Big $(@(Names 'Big').Count)"

  Case 'T10 list and details views: the row under the pointer becomes the room'
  Pf fence set Alpha layout list | Out-Null; Start-Sleep -Milliseconds 1200
  $wr = (FenceGet 'Alpha').windowRect
  # Rows of 28 px under the title row (36 px) and 4 px of padding; details has its header row above them.
  function RowPt($i, $top = 0) { return @(($wr.x + 60), [int]($wr.y + 54 + $top + $i * 28)) }
  foreach ($view in 'list', 'details') {
    $top = if ($view -eq 'details') { 28 } else { 0 }
    Pf fence set Alpha layout $view | Out-Null; Start-Sleep -Milliseconds 1200
    $r0 = RowPt 0 $top; $r5 = RowPt 5 $top
    $pos = LogPos
    # a little above the middle of the sixth row: the nearest boundary is the one before it
    Hold $r0[0] $r0[1] $r5[0] ($r5[1] - 5) 900
    $l = [string](@(LogSince $pos 'they make room there') | Select-Object -Last 1)
    Shot "t10-$view-held"
    Drop 1500
    Check "T10 $view view: the room is the sixth row and the icon lands in it" ((Short 'Alpha') -eq 'aa02 aa03 aa04 aa05 aa06 aa01 aa07 aa08 aa09 aa10' -and $l -match 'cell=Some\(5\)') "Alpha [$(Short 'Alpha')]; $($l -replace '^.*they make room there', 'room')"
    CtrlZ
  }
  Pf fence set Alpha layout icons | Out-Null; Start-Sleep -Milliseconds 1200
  Check 'T10 Ctrl+Z and back to icons' ((Short 'Alpha') -eq $A0) "Alpha [$(Short 'Alpha')]"

  Case 'T11 three icons of the fence that do not stand together'
  $c0 = CellPt 'Alpha' 0; $c2 = CellPt 'Alpha' 2; $c4 = CellPt 'Alpha' 4; $g7 = Gap 'Alpha' 7
  [G]::Click($c0[0], $c0[1]); Start-Sleep -Milliseconds 200
  [G]::KeyDown(0x11); [G]::Click($c2[0], $c2[1]); Start-Sleep -Milliseconds 150; [G]::Click($c4[0], $c4[1]); [G]::KeyUp(0x11); Start-Sleep -Milliseconds 300
  $pos = LogPos
  Hold $c2[0] $c2[1] $g7[0] $g7[1] 900
  $l = [string](@(LogSince $pos 'they make room there') | Select-Object -Last 1)
  Shot 't11-held'
  Drop 1500
  Check 'T11 the room of three cells opens after the seven others and the three land in it' ((Short 'Alpha') -eq 'aa02 aa04 aa06 aa07 aa08 aa09 aa10 aa01 aa03 aa05' -and $l -match 'cell=Some\(7\)' -and $l -match 'dragged=3') "Alpha [$(Short 'Alpha')]; $($l -replace '^.*they make room there', 'room')"
  CtrlZ
  Check 'T11 Ctrl+Z' ((Short 'Alpha') -eq $A0) "Alpha [$(Short 'Alpha')]"

  Case 'T12 an auto-height fence is as tall with the room as after the drop'
  # Eight icons in two full rows: a ninth from another fence needs a third row.
  Pf fence set Small autoHeight true | Out-Null; Start-Sleep -Milliseconds 1500
  function SmallH() { return [int](FenceGet 'Small').windowRect.h }
  $h0 = SmallH
  $c0 = CellPt 'Alpha' 0; $s1 = Gap 'Small' 1
  # the first icon alone (T11 left three selected)
  [G]::Click($c0[0], $c0[1]); Start-Sleep -Milliseconds 400
  $pos = LogPos
  Hold $c0[0] $c0[1] $s1[0] $s1[1] 1200
  $h1 = SmallH; $sc = Scroll 'Small'
  Shot 't12-held'
  [G]::Press(0x1B); Start-Sleep -Milliseconds 400; MUp; Start-Sleep -Milliseconds 900
  $h2 = SmallH
  Check 'T12 the fence grows by a row with the room, nothing scrolls out of view' ((Rooms $pos) -ge 1 -and $h1 -ge $h0 + 80 -and $sc -eq 0) "height $h0, with the room $h1, scrolled to $sc"
  Check 'T12 Esc: the fence is as tall as before' ($h2 -eq $h0 -and (Short 'Alpha') -eq $A0) "after Esc $h2; Alpha [$(Short 'Alpha')]"
  Hold $c0[0] $c0[1] $s1[0] $s1[1] 1200
  $h3 = SmallH
  Drop 1500
  $h4 = SmallH
  Check 'T12 let go: the fence keeps the height it took with the room' ($h3 -ge $h0 + 80 -and $h4 -eq $h3 -and (Short 'Small') -eq 'ss01 aa01 ss02 ss03 ss04 ss05 ss06 ss07 ss08') "with the room $h3, after the drop $h4; Small [$(Short 'Small')]"
  CtrlZ
  Check 'T12 Ctrl+Z' ((SmallH) -eq $h0 -and (Short 'Alpha') -eq $A0) "height $(SmallH); Alpha [$(Short 'Alpha')]"

  Case 'T13 two fences below an auto-height fence slide down once with the room and back once'
  # 「展开时把下面的栅栏推开」 on. Four icons in one full row; a fifth from another fence needs a second row.
  MkFiles 'pp' 4; Start-Sleep -Seconds 3
  Pf settings set rollUp.pushNeighbors true | Out-Null
  NewFence 'Push' '1180,60,340,150'; Pf fence set Push autoHeight true | Out-Null; Start-Sleep -Milliseconds 600
  Pf item move --glob 'pp*.txt' --to Push | Out-Null; Start-Sleep -Milliseconds 1500
  $pr = (FenceGet 'Push').windowRect
  NewFence 'P1' "1180,$($pr.y + $pr.h + 8),340,110"; NewFence 'P2' "1180,$($pr.y + $pr.h + 126),340,110"
  Start-Sleep -Milliseconds 1500
  function Win($t) { return @([W]::Tops('PecoFence.Fence') | Where-Object { [W]::Title($_) -eq $t })[0] }
  $hp = Win 'Push'; $h1 = Win 'P1'; $h2 = Win 'P2'
  # The height of Push and the tops of the two fences below it, read every 15 ms.
  function Watch($ms) {
    $sw = [Diagnostics.Stopwatch]::StartNew()
    while ($sw.ElapsedMilliseconds -lt $ms) { $a = Rect $hp; $b = Rect $h1; $c = Rect $h2; [void]$script:Seen.Add(@(($a.B - $a.T), $b.T, $c.T)); Start-Sleep -Milliseconds 15 }
  }
  function Walk($x0, $y0, $x1, $y1, $steps) { foreach ($i in 1..$steps) { [G]::MoveTo([int]($x0 + ($x1 - $x0) * $i / $steps), [int]($y0 + ($y1 - $y0) * $i / $steps)); Watch 30 } }
  # How often a column of the readings turns round (down then up is one turn), and its first, largest and last value.
  function Course($col) {
    $v = @($script:Seen | ForEach-Object { $_[$col] }); $turns = 0; $dir = 0
    for ($i = 1; $i -lt $v.Count; $i++) { $d = [math]::Sign($v[$i] - $v[$i - 1]); if ($d -ne 0) { if ($dir -ne 0 -and $d -ne $dir) { $turns++ }; $dir = $d } }
    return [pscustomobject]@{ turns = $turns; first = $v[0]; max = ($v | Measure-Object -Maximum).Maximum; last = $v[-1] }
  }
  function Told($c) { return "$($c.first) to $($c.max), then $($c.last), $($c.turns) turn(s)" }
  $c0 = CellPt 'Alpha' 0; $g1 = Gap 'Push' 1; $g2 = Gap 'Push' 2; $g0 = Gap 'Push' 0
  [G]::Click($c0[0], $c0[1]); Start-Sleep -Milliseconds 400
  # held on the second place, moved to the third, the first and into the row the room added, then Esc
  $script:Seen = New-Object System.Collections.ArrayList
  $pos = LogPos
  [G]::MoveTo($c0[0], $c0[1]); Start-Sleep -Milliseconds 200; MDown; Start-Sleep -Milliseconds 250
  Walk $c0[0] $c0[1] $g1[0] $g1[1] 16; Watch 900
  Walk $g1[0] $g1[1] $g2[0] $g2[1] 6; Watch 500
  Walk $g2[0] $g2[1] $g0[0] $g0[1] 6; Watch 500
  Walk $g0[0] $g0[1] $g0[0] ($g0[1] + 96) 6; Watch 600
  $inRow = Rect $hp; $closedOnWay = Closes $pos; $layoutH = [int](FenceGet 'Push').geometry.h
  Shot 't13-held-in-the-added-row'
  [G]::Press(0x1B); Watch 900; MUp; Watch 300
  $p = Course 0; $a = Course 1; $b = Course 2
  $savedRects = @(LogSince $pos 'fence rect saved').Count
  Check 'T13 the room adds a row: the fence grows once and the two fences below slide down once, by as much' ((Rooms $pos) -ge 1 -and $p.max -ge $p.first + 80 -and ($a.max - $a.first) -eq ($p.max - $p.first) -and ($b.max - $b.first) -eq ($p.max - $p.first)) "height $(Told $p); first fence below $(Told $a); second $(Told $b)"
  Check 'T13 no slide while the pointer goes from place to place, and the row it rests in stays under it' ($closedOnWay -eq 0 -and ($inRow.B - $inRow.T) -eq $p.max -and $p.turns -eq 1 -and $a.turns -eq 1 -and $b.turns -eq 1) "rooms closed on the way $closedOnWay; height with the pointer in the added row $($inRow.B - $inRow.T); turns $($p.turns), $($a.turns), $($b.turns)"
  Check 'T13 Esc: everything is back where it was' ($p.last -eq $p.first -and $a.last -eq $a.first -and $b.last -eq $b.first -and (Short 'Alpha') -eq $A0) "height $($p.last), tops $($a.last), $($b.last); Alpha [$(Short 'Alpha')]"
  Check 'T13 the height with the room is not saved: the layout keeps the fence''s own height' ($savedRects -eq 0 -and $layoutH -eq $p.first) "fence rects saved between the hold and Esc: $savedRects; height in the layout while the window was $($inRow.B - $inRow.T) px tall: $layoutH"
  # again, and let go
  $script:Seen = New-Object System.Collections.ArrayList
  $pos = LogPos
  [G]::MoveTo($c0[0], $c0[1]); Start-Sleep -Milliseconds 200; MDown; Start-Sleep -Milliseconds 250
  Walk $c0[0] $c0[1] $g1[0] $g1[1] 16; Watch 900
  MUp; Watch 1500
  $p2 = Course 0; $a2 = Course 1; $b2 = Course 2
  $savedRects = @(LogSince $pos 'fence rect saved') | ForEach-Object { if ($_ -match 'by="?([a-z ]+)') { $Matches[1].Trim() } }
  Check 'T13 let go: the fences below went down once and stay, the icon is in the room' ($p2.turns -eq 0 -and $a2.turns -eq 0 -and $b2.turns -eq 0 -and $a2.last -eq $a.max -and $b2.last -eq $b.max -and (Short 'Push') -eq 'pp01 aa01 pp02 pp03 pp04') "height $(Told $p2); first fence below $(Told $a2); second $(Told $b2); Push [$(Short 'Push')]"
  Check 'T13 the height is saved once, with the drop' (@($savedRects).Count -eq 1) "fence rects saved: $(@($savedRects) -join ', ')"
  $script:Seen = New-Object System.Collections.ArrayList
  Chord 0x11 0x5A; Watch 1500
  $p3 = Course 0; $a3 = Course 1; $b3 = Course 2
  Check 'T13 Ctrl+Z puts everything back' ($p3.last -eq $p.first -and $a3.last -eq $a.first -and $b3.last -eq $b.first -and $a3.turns -eq 0 -and (Short 'Alpha') -eq $A0 -and (Short 'Push') -eq 'pp01 pp02 pp03 pp04') "height $($p3.last), tops $($a3.last), $($b3.last), turns $($a3.turns); Alpha [$(Short 'Alpha')]; Push [$(Short 'Push')]"
}
