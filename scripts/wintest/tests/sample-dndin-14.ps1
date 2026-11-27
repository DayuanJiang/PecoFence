# Sample for dndin-14 (option B): the icons make room while a dragged icon rests between them.
# The same steps on the st-dndin build (A) and the sample build (B).
#   R  recorded scene: a reorder with two rests, then an icon taken to the fence beside
#   T  checks on the sample build: Esc, animations off, three icons at once, a folder among
#      the icons, a fence of 300 icons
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
function Want($name, $ok, $detail) { if ($Sample) { Check $name $ok $detail } else { Log "notes $name (st-dndin build, not checked): $detail" } }
function Rooms($pos) { return @(LogSince $pos 'they make room there').Count }
function Closes($pos) { return @(LogSince $pos 'the room closes').Count }

Case 'setup'
CloseWindows
MkFiles 'aa' 10; MkFiles 'bb' 6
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
NewFence 'Gamma' '800,60,340,340'; NewFence 'Big' '60,440,700,300'
Start-Sleep -Milliseconds 600
Pf item move --glob 'g*' --to Gamma | Out-Null
if ($Part -match 'T') { Pf item move --glob 'zz*.txt' --to Big | Out-Null }
Start-Sleep -Milliseconds 1500
ParkMouse 1300 800
$A0 = 'aa01 aa02 aa03 aa04 aa05 aa06 aa07 aa08 aa09 aa10'
Check 'setup: Alpha 10 in order, Beta 6' ((Short 'Alpha') -eq $A0 -and (Short 'Beta') -eq 'bb01 bb02 bb03 bb04 bb05 bb06') "Alpha [$(Short 'Alpha')] Beta [$(Short 'Beta')]"

if ($Part -match 'R') {
  Case 'R recorded scene'
  $c0 = CellPt 'Alpha' 0; $g6 = Gap 'Alpha' 5; $g3 = Gap 'Alpha' 2
  $pos = LogPos
  RecStart 'dndin-14' -X 40 -Y 40 -W 740 -H 380 -Fps 20
  Start-Sleep -Milliseconds 500
  RecMark '把第一个图标拖到第二行的第二个位置，停一下'
  Hold $c0[0] $c0[1] $g6[0] $g6[1] 1200
  RecMark '再移到第一行的第三个位置'
  Glide $g6[0] $g6[1] $g3[0] $g3[1] 14 30; Start-Sleep -Milliseconds 1200
  RecMark '松手'
  Drop 1500
  Want 'R1 the icon stands third, where it was let go' ((Short 'Alpha') -eq 'aa02 aa03 aa01 aa04 aa05 aa06 aa07 aa08 aa09 aa10') "Alpha [$(Short 'Alpha')]"
  $c4 = CellPt 'Alpha' 4; $b2 = Gap 'Beta' 2
  RecMark '把另一个图标拖到旁边栅栏的第三个位置'
  Hold $c4[0] $c4[1] $b2[0] $b2[1] 1200
  RecMark '松手'
  Drop 1800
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
  Start-Sleep -Milliseconds 700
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
  Hold $c0[0] $c0[1] $g6[0] $g6[1] 500
  Shot 't4-held-no-animation'
  $l = @(LogSince $pos 'they make room there') | Select-Object -Last 1
  Drop 1200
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
}
