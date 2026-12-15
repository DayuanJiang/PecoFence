# GitHub #310: 允许栅栏重叠 (settings set snapping.allowOverlap true), off by default.
# Part A (the default, a release build): the switch off, then on.
#   off  a fence let go on another one's body moves to free room, as always
#   on   it stays there and is in front; a press on the one under brings that one up, a right
#        press too; a restart keeps both places and the order; a fence let go on a body over a
#        covered title row joins no fence, on a title row in sight it becomes a tab; one let go
#        half off the screen comes back in
#   on   a rolled fence that the pointer opens still slides the fence below away (推开 on) and it
#        comes back, and that fence, standing open, hands the same shift to the fence under
#        it; opened by a double-click it stands open over that fence, which stays; kept
#        open by a click, a hover-open stops fading the fence it lies on
#   on   Tab brings the fence the keys go to in front; a fence with 自动高度 that gets files stops
#        above the fence below; an edge dragged by hand goes past a neighbour; Win+D and the Peek
#        keep the order; a snapshot restored keeps fences on each other
#   off again: fences on each other move apart at once, a locked one stays, Ctrl+Z puts them back
#   on   a restart of Explorer keeps the order and the places
# Part M (the merge target, with the switch off): 推开 off, a fence opened over the one below it;
#   a third fence let go on the open one's body over the covered title row joins neither.
#   The released 0.5.6 fails this part: the third fence becomes a tab of the covered fence.
# Part P (a debug build, the page over CDP): the fence picked in Settings › 栅栏 comes in front.
# Without --var: A. 1600x900 at 100 %. Part A at another scale: tests/free-placement.sh --part A
# --steps gh310-allow-overlap.ps1 --var Scale=150 (the session is 2400x1350 at 150 % then, and
# every place and length of part A is taken times 1.5; parts M and P are written for 100 %).
trap { PfTrap $_; continue }
if (-not $Part) { $Part = 'A' }
if (-not $Scale) { $Scale = 100 }
$Q = [int]$Scale / 100
# A length of the 100 % desktop at the scale of the run; SR takes the four numbers of a --rect.
function S($n) { return [int]($n * $Q) }
function SR($s) { return (@($s -split ',') | ForEach-Object { S ([int]$_) }) -join ',' }
Add-Type @"
using System; using System.Text; using System.Runtime.InteropServices;
public static class OvTop {
  [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
  [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(POINT p);
  [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr h, uint f);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetWindowTextW(IntPtr h, StringBuilder s, int n);
  public static string TitleAt(int x, int y) { var p = new POINT(); p.X = x; p.Y = y; var h = GetAncestor(WindowFromPoint(p), 2); var s = new StringBuilder(256); GetWindowTextW(h, s, 256); return s.ToString(); }
}
"@
function Park() { ParkMouse (S 1500) (S 800); Start-Sleep -Milliseconds 500 }
function WR($t) { return (FenceGet $t).windowRect }
function RS($t) { $r = WR $t; return "$t $($r.x),$($r.y) $($r.w)x$($r.h)" }
# Place among the fence windows, 0 the one in front; -1 no window.
function ZAt($t) { $all = @([W]::Tops('PecoFence.Fence')); for ($i = 0; $i -lt $all.Count; $i++) { if ([W]::Title($all[$i]) -eq $t) { return $i } }; return -1 }
function Above($a, $b) { $za = ZAt $a; $zb = ZAt $b; return ($za -ge 0 -and $zb -ge 0 -and $za -lt $zb) }
function Front() { return (@([W]::Tops('PecoFence.Fence')) | ForEach-Object { [W]::Title($_) } | Where-Object { $_ }) -join ' > ' }
function Meet($a, $b) { $p = WR $a; $q = WR $b; return ($p.x -lt $q.x + $q.w -and $q.x -lt $p.x + $p.w -and $p.y -lt $q.y + $q.h -and $q.y -lt $p.y + $p.h) }
# Drags fence $t by its title row so that its top-left corner is let go at ($x, $y).
function DragFence($t, $x, $y, $grab = (S 60)) { $r = WR $t; DragTo ($r.x + $grab) ($r.y + (S 16)) ($x + $grab) ($y + (S 16)) 20; Start-Sleep -Milliseconds 700 }
function Saved($t) { $r = (FenceGet $t).rect; return "$t $($r.x),$($r.y) $($r.w)x$($r.h)" }
function Near($t, $x, $y, $d = 30) { $r = WR $t; return ([Math]::Abs($r.x - $x) -le $d -and [Math]::Abs($r.y - $y) -le $d) }
function Tabs($t) { $d = DumpOf $t 3; return (@($d.tabs) -join ',') }
function Overlap($on) { Pf settings set snapping.allowOverlap $on | Out-Null; Start-Sleep -Milliseconds 900 }
foreach ($i in 1..14) { Set-Content -LiteralPath (Join-Path $PfDesk "ov$i.txt") -Value "$i" }

if ($Scale -ne 100) {
  Case "the desktop at $Scale %"
  Set-Content C:\pf\resize-want.txt "$(S 1600)x$(S 900)@$Scale" -Encoding ASCII
  for ($k = 0; $k -lt 150 -and (Test-Path C:\pf\resize-want.txt); $k++) { Start-Sleep -Seconds 1 }
  Start-Sleep -Seconds 6
}

Case 'setup'
CloseWindows
[G]::SystemParametersInfoW(0x25, 1, [NullString]::Value, 3) | Out-Null
PfStart -Script (DumpScript 400 20)
Pf settings set language zh-CN | Out-Null
Pf settings set featureTips false | Out-Null
ClearFences | Out-Null

if ($Part -match 'A') {
  Pf fence create --title Alpha --rect (SR '300,150,320,260') | Out-Null
  Pf fence create --title Beta --rect (SR '900,150,300,220') | Out-Null
  Start-Sleep -Seconds 2; Park
  Check 'the switch is off in a new configuration' ("$(Pf settings get snapping.allowOverlap)".Trim() -eq 'false') "$(Pf settings get snapping.allowOverlap)"

  Case 'off: a fence let go on another one'
  DragFence Beta (S 380) (S 260)
  Check 'off: it moves to free room' (-not (Meet Alpha Beta)) "$(RS Alpha); $(RS Beta)"
  Pf fence move Beta --rect (SR '900,150,300,220') | Out-Null; Start-Sleep -Milliseconds 900

  Case 'on: a fence let go on another one'
  Overlap true
  DragFence Beta (S 380) (S 260)
  Start-Sleep -Milliseconds 1200
  Check 'on: it stays where it is let go, on the other fence' ((Meet Alpha Beta) -and (Near Beta (S 380) (S 260))) "$(RS Alpha); $(RS Beta)"
  Check 'on: the fence let go is in front' ((Above Beta Alpha) -and [OvTop]::TitleAt((S 480), (S 360)) -eq 'Beta') "front to back: $(Front); at $(S 480),$(S 360): '$([OvTop]::TitleAt((S 480), (S 360)))'"
  Shot 'on-beta-on-alpha'
  [G]::Click((S 330), (S 164)); Start-Sleep -Milliseconds 600; Park
  Check 'on: a press on the fence under it brings that one in front' ((Above Alpha Beta) -and [OvTop]::TitleAt((S 480), (S 360)) -eq 'Alpha') "front to back: $(Front); at $(S 480),$(S 360): '$([OvTop]::TitleAt((S 480), (S 360)))'"
  [G]::RClick((S 660), (S 440)); Start-Sleep -Milliseconds 900; CloseMenus; Start-Sleep -Milliseconds 400; Park
  Check 'on: a right press brings a fence in front too' (Above Beta Alpha) "front to back: $(Front)"
  [G]::Click((S 330), (S 164)); Start-Sleep -Milliseconds 600; Park
  $before = "$(RS Alpha); $(RS Beta)"

  Case 'on: a restart'
  PfQuit
  PfStart -Script (DumpScript 400 20)
  Start-Sleep -Seconds 4; Park
  Check 'on: after a restart both fences are where they were, one on the other' ("$(RS Alpha); $(RS Beta)" -eq $before -and (Meet Alpha Beta)) "before: $before; now: $(RS Alpha); $(RS Beta)"
  Check 'on: after a restart the fence pressed last is in front' ((Above Alpha Beta) -and [OvTop]::TitleAt((S 480), (S 360)) -eq 'Alpha') "front to back: $(Front)"

  Case 'on: a merge needs a title row in sight'
  Pf fence create --title Gamma --rect (SR '1000,520,240,180') | Out-Null; Start-Sleep -Seconds 1
  [G]::Click((S 330), (S 164)); Start-Sleep -Milliseconds 500; Park
  # The pointer is let go at 500,276: on Alpha's body, where Beta's title row lies under it.
  DragFence Gamma (S 440) (S 260)
  Check 'on: let go on a body over a covered title row, the fence joins none and stays' ((Tabs Beta) -notmatch 'Gamma' -and (Tabs Alpha) -notmatch 'Gamma' -and (ZAt Gamma) -ge 0 -and (Near Gamma (S 440) (S 260))) "Beta's tabs '$(Tabs Beta)', Alpha's '$(Tabs Alpha)'; $(RS Gamma)"
  # On Alpha's own title row, which is in sight (Gamma covers it from x 440 on): let go at 360,166.
  DragFence Gamma (S 300) (S 150)
  Start-Sleep -Milliseconds 800
  Check 'on: let go on a title row in sight, it becomes a tab of that fence' ((Tabs Alpha) -match 'Gamma') "Alpha's tabs '$(Tabs Alpha)'; front to back: $(Front)"
  Pf fence delete Gamma | Out-Null; Start-Sleep -Milliseconds 800

  Case 'on: half off the screen'
  $wa = [Windows.Forms.Screen]::PrimaryScreen.WorkingArea
  # Beta's title row is under Alpha up to x 620: it is taken by the part in sight.
  DragFence Beta ($wa.Right - (S 120)) (S 300) (S 280)
  Start-Sleep -Milliseconds 900
  $b = WR Beta
  Check 'on: a fence let go half off the screen comes back in' ($b.x + $b.w -le $wa.Right -and $b.x -ge $wa.Right - $b.w - (S 40)) "$(RS Beta); work area right $($wa.Right)"
  Pf fence move Beta --rect (SR '380,260,300,220') | Out-Null; Start-Sleep -Milliseconds 900

  Case 'on: a rolled fence opened by the pointer and by a double-click'
  Pf fence create --title Roll --rect (SR '900,100,300,260') | Out-Null
  Pf item move (1..3 | ForEach-Object { Join-Path $PfDesk "ov$_.txt" }) --to Roll | Out-Null
  Pf fence roll Roll | Out-Null; Start-Sleep -Milliseconds 900
  Pf fence create --title Low --rect (SR '900,144,300,180') | Out-Null
  Pf fence create --title Rider --rect (SR '1130,84,150,120') | Out-Null
  Pf fence create --title Tail --rect (SR '900,334,300,100') | Out-Null
  Start-Sleep -Seconds 1; Park
  Check 'setup: Rider lies on the rolled title row and Low rests under it' ((Meet Roll Rider) -and (WR Low).y -eq (S 144)) "$(RS Roll); $(RS Rider); $(RS Low)"
  [G]::MoveTo((S 960), (S 118)); Start-Sleep -Milliseconds 1500
  $open = WR Roll; $low = WR Low
  Check 'on: opened by the pointer, the rolled fence slides the fence below away' ($open.h -gt (S 200) -and $low.y -ge $open.y + $open.h) "$(RS Roll); $(RS Low)"
  Check 'on: the fence that lies on its title row is not pushed' ((WR Rider).y -eq (S 84)) "$(RS Rider)"
  # Low stands open: it pushes nothing itself and hands the shift it gets to the fence under it.
  Check 'on: the open fence that is slid away passes the same shift on to the fence under it' ($low.y -gt (S 144) -and (WR Tail).y - (S 334) -eq $low.y - (S 144)) "$(RS Low); $(RS Tail)"
  Shot 'on-hover-open'
  Park; Start-Sleep -Milliseconds 1200
  Check 'on: it rolls up and the fences below are back' ((WR Roll).h -lt (S 60) -and (WR Low).y -eq (S 144) -and (WR Tail).y -eq (S 334)) "$(RS Roll); $(RS Low); $(RS Tail)"
  # Kept open by a double-click on its title while the pointer has it open.
  $n0 = LogCount 'hover expansion kept open'
  [G]::MoveTo((S 960), (S 118)); Start-Sleep -Milliseconds 1500
  DoubleClick (S 960) (S 118); Start-Sleep -Milliseconds 1500; Park
  $fades = @(PfLogAll | Where-Object { $_ -match 'peek fade started' -and $_ -match 'Rider' })
  $last = if ($fades.Count) { $fades[-1] -replace '^\S+\s+\S+\s+\S+\s+', '' } else { 'none' }
  Check 'on: kept open, it stands open over the fence below, which is back at its place' ((LogCount 'hover expansion kept open') -gt $n0 -and (WR Roll).h -gt (S 200) -and (WR Low).y -eq (S 144) -and (Above Roll Low)) "$(RS Roll); $(RS Low); front to back: $(Front)"
  Check 'on: the fence it lies on is not left faded away' ($last -eq 'none' -or $last -match 'to=1') "last fade of Rider: $last"
  Shot 'on-kept-open'
  DoubleClick (S 960) (S 118); Start-Sleep -Milliseconds 1200; Park
  Check 'on: a double-click rolls it up again' ((WR Roll).h -lt (S 60)) "$(RS Roll)"
  DoubleClick (S 960) (S 118); Start-Sleep -Milliseconds 1200; Park
  Check 'on: opened by a double-click it stands open over the fence below, which does not move' ((WR Roll).h -gt (S 200) -and (WR Low).y -eq (S 144) -and [OvTop]::TitleAt((S 1000), (S 250)) -eq 'Roll') "$(RS Roll); $(RS Low); at $(S 1000),$(S 250): '$([OvTop]::TitleAt((S 1000), (S 250)))'"

  Case 'on: a fence that grows by itself, and an edge dragged by hand'
  Pf fence create --title Auto --rect (SR '60,470,300,130') | Out-Null
  Pf fence set Auto autoHeight true | Out-Null
  Pf fence create --title Under --rect (SR '60,640,300,150') | Out-Null
  Start-Sleep -Seconds 1
  Pf item move (4..14 | ForEach-Object { Join-Path $PfDesk "ov$_.txt" }) --to Auto | Out-Null
  Start-Sleep -Seconds 2; Park
  $a = WR Auto
  Check 'on: 自动高度 grows to the fence below and stops, and that fence stays' ($a.y + $a.h -le (S 640) -and $a.h -gt (S 130) -and (WR Under).y -eq (S 640)) "$(RS Auto); $(RS Under)"

  Case 'on: Tab'
  # Auto and Roll hold files; an icon of Auto pressed, then Tab: the keys go to Roll.
  $p = CellPt Auto 0
  [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 500
  $was = Above Auto Roll
  # Tab goes round the fences that hold something (「桌面」 is one, and stays the lowest).
  $went = @()
  foreach ($k in 1..3) { [G]::Press(0x09); Start-Sleep -Milliseconds 700; $went += [L]::Text([L]::GetForegroundWindow()); if ($went[-1] -eq 'Roll') { break } }
  Check 'on: Tab moves the keys to another fence and brings it in front' ($was -and $went[-1] -eq 'Roll' -and (Above Roll Auto)) "Auto in front before: $was; the keys went to: $($went -join ', '); front to back: $(Front)"
  Park
  Pf fence create --title Edge --rect (SR '420,560,240,110') | Out-Null
  Pf fence create --title Stop --rect (SR '420,700,240,120') | Out-Null
  Start-Sleep -Seconds 1
  $e = WR Edge
  DragTo ($e.x + (S 120)) ($e.y + $e.h - 2) ($e.x + (S 120)) ($e.y + $e.h + (S 90)) 18
  Start-Sleep -Milliseconds 800; Park
  $e = WR Edge
  Check 'on: an edge dragged by hand goes past the neighbour' ($e.y + $e.h -gt (S 700) + (S 20) -and (WR Stop).y -eq (S 700)) "$(RS Edge); $(RS Stop)"

  Case 'on: Win+D, the Peek, a snapshot'
  [G]::Click((S 330), (S 164)); Start-Sleep -Milliseconds 500; Park
  $want = Above Alpha Beta
  Chord 0x5B 0x44; Start-Sleep -Milliseconds 1500
  $shown = Above Alpha Beta
  Chord 0x5B 0x44; Start-Sleep -Milliseconds 1500
  Check 'on: Win+D and back keep which fence is in front' ($want -and $shown -and (Above Alpha Beta)) "before $want, shown $shown, after $(Above Alpha Beta); front to back: $(Front)"
  PeekKey; Start-Sleep -Milliseconds 1500
  $peek = Above Alpha Beta
  [G]::Press(0x1B); Start-Sleep -Milliseconds 1200
  Check 'on: the Peek and back keep which fence is in front' ($peek -and (Above Alpha Beta)) "in the Peek $peek, after $(Above Alpha Beta)"
  Pf snapshot save overlap-test | Out-Null; Start-Sleep -Milliseconds 800
  Pf fence move Beta --rect (SR '1250,560,300,220') | Out-Null; Start-Sleep -Milliseconds 800
  $snap = @(Snaps) | Where-Object { $_.name -eq 'overlap-test' } | Select-Object -First 1
  Pf snapshot restore $snap.id | Out-Null; Start-Sleep -Seconds 3; Park
  Check 'on: a restored snapshot leaves the fences on each other' ((Meet Alpha Beta) -and (Near Beta (S 380) (S 260) 4)) "$(RS Alpha); $(RS Beta)"

  Case 'off again'
  # Two fences side by side on each other: neither rests under the other's title row.
  Pf fence create --title Left --rect (SR '1250,560,180,150') | Out-Null
  Pf fence create --title Right --rect (SR '1330,540,180,150') | Out-Null
  Pf fence set Beta locked true | Out-Null
  Start-Sleep -Seconds 1; Park
  $lockedAt = Saved Beta; $sideAt = "$(Saved Left); $(Saved Right)"
  Check 'setup: the two side by side lie on each other' (Meet Left Right) "$(RS Left); $(RS Right)"
  Overlap false
  Start-Sleep -Milliseconds 1500; Park
  Check 'off again: no fence lies on another any more' (-not (Meet Alpha Beta) -and -not (Meet Edge Stop) -and -not (Meet Left Right)) "$(RS Alpha); $(RS Beta); $(RS Edge); $(RS Stop); $(RS Left); $(RS Right)"
  Check 'off again: the locked fence keeps its saved place (a fence open above it may slide it down, as always)' ((Saved Beta) -eq $lockedAt) "before: $lockedAt; now: $(Saved Beta); its window: $(RS Beta)"
  $moved = "$(Saved Left); $(Saved Right)"
  [G]::Click((WR Alpha).x + (S 30), (WR Alpha).y + (S 14)); Start-Sleep -Milliseconds 400
  Chord 0x11 0x5A; Start-Sleep -Milliseconds 1500; Park
  Check 'off again: the fences that were moved for good are noted, and Ctrl+Z puts them back' ($moved -ne $sideAt -and "$(Saved Left); $(Saved Right)" -eq $sideAt) "before: $sideAt; moved to: $moved; after Ctrl+Z: $(Saved Left); $(Saved Right)"
  Overlap true
  Start-Sleep -Milliseconds 1200; Park
  Check 'on once more: the fences that were only slid apart lie on each other again' ((Meet Alpha Beta) -and (Meet Edge Stop)) "$(RS Alpha); $(RS Beta); $(RS Edge); $(RS Stop)"
  Pf fence set Beta locked false | Out-Null

  Case 'on: a restart of Explorer'
  # Explorer ends and Windows starts it again: the fences stand on a new desktop window. The log
  # line of the new taskbar says when PecoFence has heard of it.
  [G]::Click((WR Alpha).x + (S 30), (WR Alpha).y + (S 14)); Start-Sleep -Milliseconds 600; Park
  $order = Front; $places = "$(RS Alpha); $(RS Beta)"; $tb = LogCount 'TaskbarCreated'
  Get-Process explorer -ErrorAction SilentlyContinue | Stop-Process -Force
  for ($i = 0; $i -lt 80 -and (LogCount 'TaskbarCreated') -le $tb; $i++) {
    Start-Sleep -Milliseconds 500
    if ($i -eq 12 -and -not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer.exe }
  }
  Start-Sleep -Seconds 6; Park
  Check 'on: after a restart of Explorer the fences are in the same order, on each other' ((LogCount 'TaskbarCreated') -gt $tb -and (Front) -eq $order -and "$(RS Alpha); $(RS Beta)" -eq $places -and (Meet Alpha Beta)) "new taskbar heard: $((LogCount 'TaskbarCreated') -gt $tb); before: $order; now: $(Front); $(RS Alpha); $(RS Beta)"
}

if ($Part -match 'M') {
  Case 'M the merge target under a fence opened over another (switch off)'
  ClearFences | Out-Null
  Pf settings set rollUp.pushNeighbors false | Out-Null
  Pf fence create --title Top --rect '400,100,300,300' | Out-Null
  Pf item move (1..3 | ForEach-Object { Join-Path $PfDesk "ov$_.txt" }) --to Top | Out-Null
  Pf fence roll Top | Out-Null; Start-Sleep -Milliseconds 900
  Pf fence create --title Mid --rect '400,150,300,150' | Out-Null
  Pf fence create --title Third --rect '1000,520,200,150' | Out-Null
  Start-Sleep -Seconds 1; Park
  DoubleClick 460 118; Start-Sleep -Milliseconds 1500; Park
  $t = WR Top
  Check 'M setup: the rolled fence is open over the fence below it and in front of it' ($t.h -gt 250 -and (WR Mid).y -eq 150 -and [OvTop]::TitleAt(560, 168) -eq 'Top') "$(RS Top); $(RS Mid); at 560,168: '$([OvTop]::TitleAt(560, 168))'"
  # Let go at 560,168: on Top's body, where Mid's title row lies under it.
  DragFence Third 500 152
  Start-Sleep -Milliseconds 900
  Shot 'M-after-drop'
  Check 'M the fence let go there joins neither fence' ((Tabs Mid) -notmatch 'Third' -and (Tabs Top) -notmatch 'Third' -and (ZAt Third) -ge 0) "Mid's tabs '$(Tabs Mid)', Top's '$(Tabs Top)'; $(RS Third); front to back: $(Front)"
  Pf settings set rollUp.pushNeighbors true | Out-Null
}

if ($Part -match 'P') {
  Case 'P the fence picked in Settings'
  $env:PECOFENCE_WEBVIEW_ARGS = '--remote-debugging-port=9352'
  PfQuit
  PfStart -Script (DumpScript 400 20)
  ClearFences | Out-Null
  Overlap true
  Pf fence create --title Under --rect '300,150,300,220' | Out-Null
  Pf fence create --title Cover --rect '260,110,420,320' | Out-Null
  Start-Sleep -Seconds 1
  [G]::Click(300, 124); Start-Sleep -Milliseconds 500; Park
  Check 'P setup: one fence lies wholly under the other' ((Above Cover Under) -and [OvTop]::TitleAt(450, 260) -eq 'Cover') "front to back: $(Front)"
  if ($PfDebugBuild) {
    Check 'P settings open over CDP' (PfSettings)
    FenceIds; $id = $script:Id['Under']
    Js "(() => { document.querySelector('[data-page=fences]').click(); return true; })()" | Out-Null
    Start-Sleep -Milliseconds 800
    Js "(() => { const s = document.getElementById('fenceSel'); s.value = '$id'; s.dispatchEvent(new Event('change', { bubbles: true })); return s.value; })()" | Out-Null
    Start-Sleep -Milliseconds 1200
    Check 'P the fence picked in Settings › 栅栏 comes in front' (Above Under Cover) "front to back: $(Front)"
  }
}

Case 'end'
Overlap false
[void](ClearFences)
if ($Scale -ne 100) {
  Set-Content C:\pf\resize-want.txt '1600x900' -Encoding ASCII
  for ($k = 0; $k -lt 150 -and (Test-Path C:\pf\resize-want.txt); $k++) { Start-Sleep -Seconds 1 }
}