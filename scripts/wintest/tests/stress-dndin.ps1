# Stress round 2026-11-27, icons dragged inside PecoFence (st-dndin): one case per fix.
#   U  Ctrl+Z after a reorder puts the order back, and leaves an earlier move alone (dndin-01)
#   S  icons dropped into another fence or on the desktop are selected there, the fence
#      scrolls to them and takes the keyboard (dndin-10, dndin-04)
#   G  an icon let go in the strip between two fences, or 2 px past an edge, lands in the
#      fence beside it (dndin-03)
#   P  in a fence sorted by name only a program's icon opens the file (dndin-16)
#   T  a title row that shows on hover comes out under a dragged icon (dndin-17)
#   Q  a new file filed into a fence does not scroll it under a held icon (dndin-15)
#   X  a sorted fence says why its icons cannot be put in another order (dndin-02)
#   W  the wheel scrolls the fence under a dragged icon (dndin-08)
# Parts with run.sh --var Part=...; default all. 1600x900 at 100 %.
if (-not $Part) { $Part = 'USGPTQXW' }
trap { PfTrap $_; continue }

function Names($t) { return @(@(PfJson item list --fence $t) | Where-Object { $_ -and $_.name } | ForEach-Object { $_.name -replace '\.(txt|lnk)$', '' }) }
function Short($t) { return ((Names $t | ForEach-Object { ($_ -split ' ')[0] }) -join ' ') }
function Count($t) { return @(Names $t).Count }
function Idx($t, $short) { return [array]::IndexOf(@(Names $t | ForEach-Object { ($_ -split ' ')[0] }), $short) }
function FR($t) { return (FenceGet $t).windowRect }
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
function FocusIn($t) { $r = FR $t; [G]::Click($r.x + $r.w - 14, $r.y + $r.h - 14); Start-Sleep -Milliseconds 300 }
function CtrlZ() { Chord 0x11 0x5A; Start-Sleep -Milliseconds 1300 }
$SdStems = @('报告', '预算表', '会议纪要 11月', '照片说明', '待办', '发票', '行程安排', '清单', '合同（修订版）', '很长的文件名用来测试两行 2026')
function MkFiles($prefix, $n) { for ($i = 1; $i -le $n; $i++) { [IO.File]::WriteAllText((Join-Path $PfDesk ("{0}{1:D2} {2}.txt" -f $prefix, $i, $SdStems[($i - 1) % $SdStems.Count])), "sd $prefix $i") } }
function NewFence($title, $rect, $sort = 'manual') { Pf fence create --title $title --rect $rect | Out-Null; Pf fence set $title sort $sort | Out-Null }
function Fill($fence, $glob) { Pf item move --glob $glob --to $fence | Out-Null }
$AlphaStart = 'aa01 aa02 aa03 aa04 aa05 aa06 aa07 aa08 aa09 aa10'
function ResetAlpha() {
  if ((Short 'Alpha') -eq $AlphaStart) { return }
  Pf fence delete Alpha | Out-Null; Start-Sleep -Milliseconds 300
  NewFence 'Alpha' '60,60,340,340'; Fill 'Alpha' 'aa*.txt'; Start-Sleep -Milliseconds 900
  ParkMouse 1300 800
}
function Sel($t) { $d = DumpOf $t; return "selected=$(DumpVal $d 'selected') scroll=$(DumpVal $d 'scroll')" }
function Pads() { return @(Get-Process notepad -ErrorAction SilentlyContinue).Count }
function ClosePads() { Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue; Start-Sleep -Milliseconds 600 }

Case 'setup'
CloseWindows
MkFiles 'aa' 10; MkFiles 'cc' 60; MkFiles 'gg' 3; MkFiles 'hh' 3; MkFiles 'ee' 4; MkFiles 'ff' 4
foreach ($i in 1..6) { DeskLink "sc$i app.lnk" | Out-Null }
[Anim]::Set($true)
PfStart -Script (DumpScript 400 14) -Lang 'zh-CN'
Start-Sleep -Seconds 3
ClearFences | Out-Null
NewFence 'Alpha' '60,60,340,340'
NewFence 'Progs' '420,60,340,340' 'name'
NewFence 'Charlie' '780,60,340,340'
NewFence 'Golf' '1140,60,300,220'
NewFence 'Hotel' '1140,288,300,220'
NewFence 'Echo' '420,440,420,300'
NewFence 'Fox' '860,440,300,300'
Start-Sleep -Milliseconds 800
Fill 'Alpha' 'aa*.txt'; Fill 'Progs' 'sc*.lnk'; Fill 'Charlie' 'cc*.txt'; Fill 'Golf' 'gg*.txt'; Fill 'Hotel' 'hh*.txt'; Fill 'Echo' 'ee*.txt'; Fill 'Fox' 'ff*.txt'
Start-Sleep -Milliseconds 800
Pf fence merge Fox --into Echo | Out-Null
Start-Sleep -Milliseconds 1500
ParkMouse 1300 800
Check 'setup: Alpha 10 in order, Charlie 60, Progs 6' ((Short 'Alpha') -eq $AlphaStart -and (Count 'Charlie') -eq 60 -and (Count 'Progs') -eq 6) "Alpha [$(Short 'Alpha')] Charlie $(Count 'Charlie') Progs $(Count 'Progs')"

if ($Part -match 'U') {
  Case 'U Ctrl+Z after a reorder (dndin-01)'
  $c0 = CellPt 'Alpha' 0; $c1 = CellPt 'Alpha' 1; $c5 = CellPt 'Alpha' 5; $c9 = CellPt 'Alpha' 9; $pitch = $c1[0] - $c0[0]
  Hold $c0[0] $c0[1] ($c5[0] - [int]($pitch / 2)) $c5[1]; Drop
  $o1 = Short 'Alpha'
  CtrlZ
  Check 'U1 Ctrl+Z after a reorder puts the icon back' ($o1 -eq 'aa02 aa03 aa04 aa05 aa01 aa06 aa07 aa08 aa09 aa10' -and (Short 'Alpha') -eq $AlphaStart) "after the drag [$o1], after Ctrl+Z [$(Short 'Alpha')]"
  ResetAlpha
  # an earlier move stays, the reorder goes
  $g = FR 'Golf'
  Hold $c9[0] $c9[1] ($g.x + 150) ($g.y + 16); Drop
  Hold $c0[0] $c0[1] ($c5[0] - [int]($pitch / 2)) $c5[1]; Drop
  $o2 = Short 'Alpha'
  CtrlZ
  Check 'U2 Ctrl+Z takes the reorder back and leaves the move made before it' ((Short 'Alpha') -eq 'aa01 aa02 aa03 aa04 aa05 aa06 aa07 aa08 aa09' -and (Idx 'Golf' 'aa10') -ge 0) "after the reorder [$o2], after Ctrl+Z [$(Short 'Alpha')], aa10 in Golf at $(Idx 'Golf' 'aa10')"
  CtrlZ
  Check 'U2 a second Ctrl+Z takes the move back' ((Short 'Alpha') -eq $AlphaStart) (Short 'Alpha')
  ResetAlpha
  # a loose icon moved to another cell of the freely placed desktop
  $fr = FreeRect 400 230 900 540
  $x = $fr[0] + 40; $y = $fr[1] + 50
  Hold $c0[0] $c0[1] $x $y; Drop 1300
  $f = FenceGet 'inbox'; $it = @(@(PfJson item list --fence inbox) | Where-Object { $_.name -like 'aa01*' })[0]
  $cell1 = $f.desktopCells."$($it.id)"
  ParkMouse 1500 820; Start-Sleep -Milliseconds 800
  $px = 4 + $cell1[0] * 80 + 40; $py = 4 + $cell1[1] * 96 + 30
  Hold $px $py ($px + 160) $py; Drop 1300
  $cell2 = (FenceGet 'inbox').desktopCells."$($it.id)"
  CtrlZ
  $cell3 = (FenceGet 'inbox').desktopCells."$($it.id)"
  Check 'U3 Ctrl+Z after a loose desktop icon was moved two cells puts it back in its cell, still on the desktop' ("$cell2" -ne "$cell1" -and "$cell3" -eq "$cell1" -and (Idx 'inbox' 'aa01') -ge 0) "cell $($cell1 -join ',') -> $($cell2 -join ',') -> $($cell3 -join ','); on the desktop: $((Idx 'inbox' 'aa01') -ge 0)"
  CtrlZ
  ResetAlpha
}

if ($Part -match 'S') {
  Case 'S dropped icons are selected and in view (dndin-10, dndin-04)'
  ResetAlpha
  $c0 = CellPt 'Alpha' 0; $k = FR 'Charlie'
  Hold $c0[0] $c0[1] ($k.x + 150) ($k.y + 16); Drop 1500
  $d = DumpOf 'Charlie'
  Check 'S1 an icon let go on the title of a fence of 60: it is the last, selected, and the fence scrolled to it' ((Idx 'Charlie' 'aa01') -eq 60 -and (DumpVal $d 'selected') -eq '1' -and [double](DumpVal $d 'scroll') -gt 500) "index $(Idx 'Charlie' 'aa01'); $(Sel 'Charlie')"
  Check 'S1 the fence it went to has the keyboard' ((Fg) -match "'Charlie'") (Fg)
  Chord 0x11 0x41; Start-Sleep -Milliseconds 500
  Check 'S1 Ctrl+A right after the drop selects in that fence' ((DumpVal (DumpOf 'Charlie') 'selected') -eq '61' -and (DumpVal (DumpOf 'Alpha') 'selected') -eq '0') "Charlie $(Sel 'Charlie'); Alpha $(Sel 'Alpha')"
  [G]::Press(0x1B); Start-Sleep -Milliseconds 200
  CtrlZ
  Check 'S1 Ctrl+Z from there brings it back' ((Short 'Alpha') -eq $AlphaStart) (Short 'Alpha')
  FocusIn 'Charlie'; [G]::Press(0x24); Start-Sleep -Milliseconds 900; [G]::Press(0x1B)
  ResetAlpha
  $fs = FreeSpot 1300 650
  Hold $c0[0] $c0[1] $fs[0] $fs[1]; Drop 1300
  Check 'S2 an icon let go on the desktop is selected there' ((DumpVal (DumpOf '桌面') 'selected') -eq '1' -and (Idx 'inbox' 'aa01') -ge 0) "桌面 $(Sel '桌面')"
  CtrlZ
  ResetAlpha
}

if ($Part -match 'G') {
  Case 'G beside a fence (dndin-03)'
  ResetAlpha
  $c0 = CellPt 'Alpha' 0; $g = FR 'Golf'; $h = FR 'Hotel'
  $inb = Count 'inbox'
  Hold $c0[0] $c0[1] ($g.x + 150) ($g.y + $g.h + 3); Drop 1300
  Check 'G1 let go in the 8 px strip between two fences, nearer the upper one: it is in that fence' ((Idx 'Golf' 'aa01') -ge 0 -and (Count 'inbox') -eq $inb) "Golf [$(Short 'Golf')] Hotel [$(Short 'Hotel')] 桌面 $inb -> $(Count 'inbox')"
  CtrlZ; ResetAlpha
  Hold $c0[0] $c0[1] ($g.x + $g.w + 3) ($g.y + 120); Drop 1300
  Check 'G2 let go 3 px right of a fence: it is in that fence' ((Idx 'Golf' 'aa01') -ge 0 -and (Count 'inbox') -eq $inb) "Golf [$(Short 'Golf')] 桌面 $inb -> $(Count 'inbox')"
  CtrlZ; ResetAlpha
  Hold $c0[0] $c0[1] ($g.x + $g.w + 40) ($g.y + 120); Drop 1300
  Check 'G3 let go 40 px right of a fence: it is on the desktop' ((Idx 'inbox' 'aa01') -ge 0 -and (Count 'Golf') -eq 3) "Golf [$(Short 'Golf')] 桌面 $inb -> $(Count 'inbox')"
  CtrlZ; ResetAlpha
}

if ($Part -match 'P') {
  Case 'P a sorted fence of programs (dndin-16)'
  ResetAlpha
  ClosePads
  $c0 = CellPt 'Alpha' 0; $p1 = CellPt 'Progs' 1
  Hold $c0[0] $c0[1] $p1[0] ($p1[1] + 40) 800; Drop 2500
  $pads = Pads
  Check 'P1 a file let go on a program''s name in a fence sorted by name moves into the fence, the program does not start' ($pads -eq 0 -and (Idx 'Progs' 'aa01') -ge 0) "Notepad windows $pads; Progs [$(Short 'Progs')]"
  ClosePads
  if ((Idx 'Progs' 'aa01') -ge 0) { CtrlZ }
  ResetAlpha
  Hold $c0[0] $c0[1] $p1[0] $p1[1] 800; Drop 2500
  $pads = Pads
  Check 'P2 let go on the program''s icon itself: the program opens the file, the icon stays in its fence' ($pads -ge 1 -and (Idx 'Progs' 'aa01') -lt 0 -and (Short 'Alpha') -eq $AlphaStart) "Notepad windows $pads; Progs [$(Short 'Progs')]"
  ClosePads; CloseWindows
}

if ($Part -match 'T') {
  Case 'T title row on hover under a drag (dndin-17)'
  ResetAlpha
  $d = DumpOf 'Echo'
  $fi = [array]::IndexOf(@($d.tabs), 'Fox'); $ei = [array]::IndexOf(@($d.tabs), 'Echo')
  $fp = @([int]($d.l + $d.rects[$fi][0] + $d.rects[$fi][1] / 2), [int]($d.t + 18)); $ep = @([int]($d.l + $d.rects[$ei][0] + $d.rects[$ei][1] / 2), [int]($d.t + 18))
  [G]::Click($ep[0], $ep[1]); Start-Sleep -Milliseconds 800
  Pf settings set rollUp.titleOnHover true | Out-Null
  ParkMouse 1300 800; Start-Sleep -Milliseconds 1500
  $r = FR 'Echo'
  # the title row's words by their ink: the strip where the tab names stand
  $b0 = [Px]::Grab($r.x + 8, $r.y + 6, 120, 24); $ink0 = [Px]::MaxInk($b0, 0, 119, 0, 23); $b0.Save("$PfShots\T-title-away.png"); $b0.Dispose()
  $c0 = CellPt 'Alpha' 0
  Hold $c0[0] $c0[1] ($r.x + 300) ($r.y + 120) 1000
  $b1 = [Px]::Grab($r.x + 8, $r.y + 6, 120, 24); $ink1 = [Px]::MaxInk($b1, 0, 119, 0, 23); $b1.Save("$PfShots\T-title-under-drag.png"); $b1.Dispose()
  [G]::Press(0x1B); Start-Sleep -Milliseconds 250; MUp; Start-Sleep -Milliseconds 600
  Check 'T1 the tab names show while an icon is held over the fence, and not with the pointer away' ($ink1 -ge 60 -and $ink0 -lt 30) "ink of the tab strip: pointer away $ink0, icon held over the fence $ink1"
  Pf settings set rollUp.titleOnHover false | Out-Null; Start-Sleep -Milliseconds 800
}

if ($Part -match 'Q') {
  Case 'Q a new file while an icon is held over the fence (dndin-15)'
  ResetAlpha
  Pf rule add --name 'log to Charlie' --ext log --to Charlie | Out-Null; Start-Sleep -Milliseconds 600
  $c0 = CellPt 'Alpha' 0; $k1 = CellPt 'Charlie' 1; $k2 = CellPt 'Charlie' 2
  Hold $c0[0] $c0[1] ($k2[0] - [int](($k2[0] - $k1[0]) / 2)) $k2[1] 300
  [IO.File]::WriteAllText((Join-Path $PfDesk 'new1.log'), 'x')
  Start-Sleep -Milliseconds 2500
  Drop 1500
  Check 'Q1 the icon lands where it was aimed (third), the new file is the last' ((Idx 'Charlie' 'aa01') -eq 2 -and (Names 'Charlie')[-1] -eq 'new1') "aa01 at $(Idx 'Charlie' 'aa01'), last [$((Names 'Charlie')[-1])]"
  CtrlZ
  Pf rule remove 'log to Charlie' | Out-Null
  Remove-Item -LiteralPath (Join-Path $PfDesk 'new1.log') -Force -ErrorAction SilentlyContinue
  ResetAlpha
}

if ($Part -match 'X') {
  Case 'X a sorted fence says why (dndin-02)'
  ResetAlpha
  $p0 = CellPt 'Progs' 0; $p4 = CellPt 'Progs' 4
  $pos = LogPos
  Hold $p0[0] $p0[1] $p4[0] ($p4[1] + 40) 900
  Shot 'X-hold-in-sorted'
  [G]::Press(0x1B); Start-Sleep -Milliseconds 250; MUp; Start-Sleep -Milliseconds 600
  $badge = @(LogSince $pos 'drag badge changed') -join ' ## '
  Check 'X1 an icon held over its own fence sorted by name: the badge says it is sorted' ($badge -match 'image=None' -and $badge -match '排序|[Ss]orted') "$badge"
  Check 'X1 the order is as it was' ((Short 'Progs') -eq 'sc1 sc2 sc3 sc4 sc5 sc6') (Short 'Progs')
}

if ($Part -match 'W') {
  Case 'W the wheel under a dragged icon (dndin-08)'
  ResetAlpha
  FocusIn 'Charlie'; [G]::Press(0x24); Start-Sleep -Milliseconds 900; [G]::Press(0x1B); ParkMouse 1300 800
  $c0 = CellPt 'Alpha' 0; $k = FR 'Charlie'
  $s0 = [double](DumpVal (DumpOf 'Charlie') 'scroll')
  Hold $c0[0] $c0[1] ($k.x + 170) ($k.y + 200) 400
  [CW]::Wheel(-3); Start-Sleep -Milliseconds 1200
  $s1 = [double](DumpVal (DumpOf 'Charlie') 'scroll')
  # let go between the second and third icon now shown in the first row
  $k1 = CellPt 'Charlie' 1; $k2 = CellPt 'Charlie' 2
  Glide ($k.x + 170) ($k.y + 200) ($k2[0] - [int](($k2[0] - $k1[0]) / 2)) $k2[1] 10 30; Start-Sleep -Milliseconds 600
  Drop 1500
  Check 'W1 three wheel notches while an icon is held over a fence of 60 scroll it' ($s0 -eq 0 -and $s1 -ge 96) "scroll before $s0, after the wheel $s1"
  $rows = [int][math]::Round($s1 / 96)
  Check 'W1 the icon lands between the icons shown under the pointer after the scroll' ((Idx 'Charlie' 'aa01') -eq ($rows * 4 + 2)) "aa01 at $(Idx 'Charlie' 'aa01'), scrolled $rows rows"
  CtrlZ
  ResetAlpha
}
