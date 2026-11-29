# Stress round 2026-11-27, motion pass on the merged build (st-motion): one part per fix, each with a
# check that fails on a2d7ddd3 and a short recording (shots\rec-motion-NN, for scripts/wintest/mkanim.py).
#   W  motion-01  after a wheel notch the hover highlight goes at once to the icon the glide brings
#                 under the pointer (it stayed on the icon that scrolls away until the glide had ended)
#   T  motion-02  a press and a wheel notch take an icon's tip away in that frame, as Explorer does (it
#                 faded for 250 ms over the icon, the picture of a drag and the icons the wheel scrolled)
#   L  motion-03  icons that glide to new places under a resting pointer (a delete): the hover goes at
#                 once to the icon that comes under the pointer (it rode along on the icon that glides away)
#   N  motion-08  收起时缩到标题的宽度: the row of a fence rolled up by a click narrows to its title
#                 when the pointer leaves it, and travels there (it took the new width in one frame)
#   R  motion-11  a press on the bare desktop while the new-fence buttons of a rectangle show: the
#                 rectangle fades with the buttons (it went in the frame of the press)
#   K  motion-16  a rectangle drawn while Windows shows the desktop (after Win+D) is drawn (it
#                 selected fences and offered a new one without showing at all)
#   B  motion-13  the two buttons beside a drawn rectangle and the parts of a corner card take
#                 their hover and pressed colours in 83 ms (they changed in one frame)
#   D  motion-06  the start of a drag out of a fence: the log splits the time into our own work
#                 and Windows' start of the drag, and ours stays under 8 ms (there was no split)
#   S  motion-04  icons that come into a fence with room for them: the log says nothing of a
#                 scroll bar (it said "new icons bring a scroll bar" whenever icons came)
#   P  fileops-21 another program in front, a press and a drag on the desktop where one of
#                 Windows' own (hidden) icons stands: the rectangle is drawn from where the button
#                 went down and the two buttons show (the press did nothing)
# run.sh [--bin <build>] scripts/wintest/tests/stress-motion.ps1 [--var Part=WTLNRKBDSP]   (default: all, about two minutes)
if (-not $Part) { $Part = 'WTLNRKBDSP' }
. C:\pf\kit\rec.ps1
trap { PfTrap $_; continue }
function SmOn($p) { return ($Part -match $p) }
# The app's log lines written after byte $pos, each with its time of day in ms.
function SmLogFrom($pos) {
  $fs = [IO.File]::Open((PfLogPath), 'Open', 'Read', 'ReadWrite'); $fs.Position = $pos
  $sr = New-Object IO.StreamReader($fs, [Text.Encoding]::UTF8); $buf = $sr.ReadToEnd(); $sr.Close()
  $out = @()
  foreach ($l in ($buf -split "`n")) {
    if ($l -match '^\d{4}-\d\d-\d\dT(\d\d):(\d\d):(\d\d\.\d+)Z\s+\w+\s+(.*)$') {
      $out += [pscustomobject]@{ ms = ([int]$Matches[1] * 3600 + [int]$Matches[2] * 60 + [double]$Matches[3]) * 1000.0; text = $Matches[4] }
    }
  }
  return $out
}
function SmLogPos() { return (Get-Item (PfLogPath)).Length }

Case 'setup'
CloseWindows
[Anim]::Set($true)
$SmF = '滚动'
$names = @(1..40 | ForEach-Object { "动{0:D2} 文件.txt" -f $_ })
foreach ($n in $names) { Set-Content -LiteralPath (Join-Path $PfDesk $n) -Value 'motion' -Encoding ASCII }
PfStart -Lang 'zh-CN'
Start-Sleep -Seconds 2
ClearFences
Pf fence create --title $SmF --rect '300,140,430,300' | Out-Null
Start-Sleep -Seconds 1
$paths = @($names | ForEach-Object { Join-Path $PfDesk $_ })
Pf item move @paths --to $SmF | Out-Null
Start-Sleep -Seconds 4
$in = @(@(PfJson item list --fence $SmF) | Where-Object { $_ -and $_.name })
Check 'setup: forty files in a fence that scrolls' ($in.Count -eq 40) "items: $($in.Count)"
$w = (FenceGet $SmF).windowRect

if (SmOn 'W') {
  Case 'W the hover highlight answers a wheel notch at once (motion-01)'
  # The pointer rests on the third icon of the second row; a notch brings the icon below it under the pointer.
  $p = CellPt $SmF 7
  [G]::MoveTo(1250, 720); Start-Sleep -Milliseconds 500
  [G]::MoveTo($p[0] - 3, $p[1] + 2); Start-Sleep -Milliseconds 200; [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 1500
  RecStart 'motion-01' -X ($w.x - 10) -Y ($w.y - 10) -W ($w.w + 20) -H ($w.h + 20) -Fps 30
  Start-Sleep -Milliseconds 500
  $pos = SmLogPos
  RecMark '指针停在图标上不动，滚轮向下滚一格'
  [CW]::Wheel(-1); Start-Sleep -Milliseconds 110
  # The step above ends in the middle of the glide: that frame is the one the clip's sheet shows.
  RecMark '滚动停下'
  Start-Sleep -Milliseconds 1400
  $log = @(SmLogFrom $pos)
  RecStop
  # From the log: when the glide's first frame was drawn, when the hover's fade began, when the glide ended.
  $glide = @($log | Where-Object { $_.text -match 'content draw .* scroll=([0-9.]+)' -and [double]$Matches[1] -gt 0.5 })
  $fade = @($log | Where-Object { $_.text -match 'fill drawn hover=' })
  $end = @($log | Where-Object { $_.text -match 'content draw .* scroll=96\.0' }) | Select-Object -First 1
  $said = @($log | Where-Object { $_.text -match 'the hover goes to the icon the motion brings under the pointer.*why="wheel"' }) | Select-Object -First 1
  $t0 = if ($glide.Count) { $glide[0].ms } else { -1 }
  $after = if ($fade.Count -and $t0 -ge 0) { [int]($fade[0].ms - $t0) } else { -1 }
  $took = if ($end -and $t0 -ge 0) { [int]($end.ms - $t0) } else { -1 }
  Check 'W the hover starts to move over with the first frames of the glide' ($after -ge -20 -and $after -lt 60 -and $took -gt 150) "the hover's fade began $after ms after the glide's first frame; the glide took $took ms; log: $(if ($said) { $said.text -replace '^.*: the hover', 'the hover' } else { 'no line about the hover at the wheel' })"
  [G]::MoveTo(1250, 720); Start-Sleep -Milliseconds 400
}

if (SmOn 'T') {
  Case 'T a press and a wheel notch take the tip away at once (motion-02)'
  function SmTip() { return @([W]::Tops('tooltips_class32') | Where-Object { [W]::ProcOf($_) -eq 'pecofence' -and [G]::IsWindowVisible($_) }).Count }
  function SmRest($p) { [G]::MoveTo(1250, 720); Start-Sleep -Milliseconds 500; [G]::MoveTo($p[0] - 3, $p[1] + 2); Start-Sleep -Milliseconds 200; [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 1600 }
  $p = CellPt $SmF 6
  SmRest $p
  $up = SmTip
  RecStart 'motion-02' -X ($w.x - 10) -Y ($w.y - 10) -W ($w.w + 20) -H ($w.h + 20) -Fps 30
  Start-Sleep -Milliseconds 500
  $pos = SmLogPos
  RecMark '指针停在图标上，提示出现后按下左键'
  MDown; Start-Sleep -Milliseconds 90
  $at90 = SmTip
  # The step above ends 0.1 s after the press: that frame is the one the clip's sheet shows.
  RecMark '松开左键'
  Start-Sleep -Milliseconds 60; MUp; Start-Sleep -Milliseconds 900
  RecStop
  $said = @(SmLogFrom $pos | Where-Object { $_.text -match 'infotip taken down at once' }) | Select-Object -First 1
  Check 'T 90 ms after a press on the icon its tip is gone' ($up -ge 1 -and $at90 -eq 0) "tip windows before the press: $up, 90 ms after it: $at90; log: $(if ($said) { $said.text -replace '^.*infotip ', '' } else { 'no line' })"
  $null = DeskClick 1300 600
  SmRest $p
  $up = SmTip
  [CW]::Wheel(-1); Start-Sleep -Milliseconds 90
  $at90 = SmTip
  Start-Sleep -Milliseconds 900
  Check 'T 90 ms after a wheel notch the tip is gone' ($up -ge 1 -and $at90 -eq 0) "tip windows before the notch: $up, 90 ms after it: $at90"
  [G]::MoveTo(1250, 720); Start-Sleep -Milliseconds 400
}

if (SmOn 'L') {
  Case 'L icons glide to new places: the hover goes at once to the one that comes under the pointer (motion-03)'
  # The second icon is selected, the pointer rests on the fourth: Delete moves the fifth under the pointer.
  $a = CellPt $SmF 1; $b = CellPt $SmF 3
  [G]::Click($a[0], $a[1]); Start-Sleep -Milliseconds 400
  [G]::Press(0x24); Start-Sleep -Milliseconds 700
  [G]::Click($a[0], $a[1]); Start-Sleep -Milliseconds 400
  [G]::MoveTo($b[0] - 3, $b[1] + 2); Start-Sleep -Milliseconds 200; [G]::MoveTo($b[0], $b[1]); Start-Sleep -Milliseconds 300
  RecStart 'motion-03' -X ($w.x - 10) -Y ($w.y - 10) -W ($w.w + 20) -H ($w.h + 20) -Fps 30
  Start-Sleep -Milliseconds 500
  $pos = SmLogPos
  RecMark '选中第二个图标，指针停在第四个图标上，按 Delete'
  [G]::Press(0x2E)
  # The step above ends 0.1 s after the icons begin to move: that frame is the one the clip's sheet shows.
  $t = [Diagnostics.Stopwatch]::StartNew(); $seen = $false
  while ($t.ElapsedMilliseconds -lt 3000 -and -not $seen) { Start-Sleep -Milliseconds 15; $seen = @(SmLogFrom $pos | Where-Object { $_.text -match 'icons leaving fade out' }).Count -gt 0 }
  Start-Sleep -Milliseconds 90
  RecMark '图标滑到新位置'
  Start-Sleep -Milliseconds 1300
  $log = @(SmLogFrom $pos)
  RecStop
  $start = @($log | Where-Object { $_.text -match 'icons leaving fade out' }) | Select-Object -First 1
  $ended = @($log | Where-Object { $_.text -match 'layout motion ended' }) | Select-Object -First 1
  $said = @($log | Where-Object { $_.text -match 'the hover goes to the icon the motion brings under the pointer.*why="layout"' }) | Select-Object -First 1
  # A hover fade in flight: its value is under 1 (the selection's own fade logs hover=1).
  $fade = @($log | Where-Object { $start -and $_.ms -ge $start.ms - 1 -and $_.text -match 'fill drawn hover=([0-9.]+)' -and [double]$Matches[1] -lt 0.99 }) | Select-Object -First 1
  $after = if ($start -and $fade) { [int]($fade.ms - $start.ms) } else { -1 }
  $took = if ($start -and $ended) { [int]($ended.ms - $start.ms) } else { -1 }
  Check 'L the hover starts to move over when the icons start to glide' ($after -ge 0 -and $after -lt 60 -and $took -gt 150) "the hover's fade began $after ms after the icons began to move; they moved for $took ms; log: $(if ($said) { $said.text -replace '^.*: the hover', 'the hover' } else { 'no line about the hover' })"
  [G]::MoveTo(1250, 720); Start-Sleep -Milliseconds 300
  Chord 0x11 0x5A; Start-Sleep -Milliseconds 1500
}

if (SmOn 'N') {
  Case 'N a rolled row narrows to its title in steps (motion-08)'
  Pf settings set rollUp.compactRolled true | Out-Null; Start-Sleep -Seconds 1
  $fh = @([W]::Tops('PecoFence.Fence') | Where-Object { [W]::Title($_) -eq $SmF }) | Select-Object -First 1
  $ax = $w.x + $w.w - 18; $ay = $w.y + 18
  [G]::MoveTo(1250, 720); Start-Sleep -Milliseconds 400
  [G]::MoveTo($ax, $ay); Start-Sleep -Milliseconds 600
  RecStart 'motion-08' -X ($w.x - 10) -Y ($w.y - 10) -W ($w.w + 20) -H 70 -Fps 30
  Start-Sleep -Milliseconds 400
  RecMark '点箭头收起栅栏，指针留在标题行上'
  [G]::Click($ax, $ay); Start-Sleep -Milliseconds 1000
  $full = (Rect $fh); $full = $full.R - $full.L
  RecMark '指针移开，标题行缩到标题的宽度'
  [G]::MoveTo(1250, 720)
  # The window's width every few ms for a third of a second; the clip's sheet shows the frame 0.1 s in.
  $ws = @(); $marked = $false; $t = [Diagnostics.Stopwatch]::StartNew()
  while ($t.ElapsedMilliseconds -lt 340) {
    $r = Rect $fh; $ws += ($r.R - $r.L)
    if (-not $marked -and $t.ElapsedMilliseconds -ge 110) { $marked = $true; RecMark '停下' }
    Start-Sleep -Milliseconds 8
  }
  Start-Sleep -Milliseconds 800
  RecStop
  $steps = @($ws | Select-Object -Unique)
  Check 'N the row narrows through several widths' ($steps.Count -ge 4 -and $steps[0] -eq $full -and $steps[-1] -lt $full - 40) "widths seen in a third of a second: $($steps -join ', ') (rolled up by the click: $full)"
  Pf settings set rollUp.compactRolled false | Out-Null; Start-Sleep -Milliseconds 800
  Pf fence unroll $SmF | Out-Null; Start-Sleep -Milliseconds 1000
  [G]::MoveTo(1250, 720); Start-Sleep -Milliseconds 300
}

if (SmOn 'R') {
  Case 'R a press elsewhere: the rectangle leaves with its buttons (motion-11)'
  # Pixels of a strip across the rectangle's top edge that differ from the bare wallpaper.
  function SmEdge($base) {
    $b = [Px]::Grab(960, 246, 60, 8); $n = 0
    for ($y = 0; $y -lt 8; $y++) { for ($x = 0; $x -lt 60; $x++) { $p = $b.GetPixel($x, $y); $q = $base.GetPixel($x, $y); if ([math]::Abs($p.R - $q.R) + [math]::Abs($p.G - $q.G) + [math]::Abs($p.B - $q.B) -gt 24) { $n++ } } }
    $b.Dispose(); return $n
  }
  [G]::MoveTo(1250, 720); Start-Sleep -Milliseconds 500
  $base = [Px]::Grab(960, 246, 60, 8)
  RecStart 'motion-11' -X 790 -Y 200 -W 430 -H 340 -Fps 30
  Start-Sleep -Milliseconds 400
  RecMark '在桌面空白处拖出一个矩形，出现两个按钮'
  [G]::MoveTo(820, 250); Start-Sleep -Milliseconds 300; MDown; Start-Sleep -Milliseconds 120
  Glide 820 250 1170 480 12 25; Start-Sleep -Milliseconds 300; MUp; Start-Sleep -Milliseconds 900
  $shown = SmEdge $base
  [G]::MoveTo(1195, 300); Start-Sleep -Milliseconds 400
  RecMark '在桌面别处按下左键（画面停在按下后 0.07 秒）'
  MDown; Start-Sleep -Milliseconds 70
  $mid = SmEdge $base
  RecMark '松开左键'
  MUp; Start-Sleep -Milliseconds 700
  $end = SmEdge $base
  RecStop
  $base.Dispose()
  Check 'R 70 ms after the press the rectangle is still there, fading; then it is gone' ($shown -ge 40 -and $mid -ge 20 -and $end -le 3) "pixels of its top edge that show: $shown with the buttons, $mid at 70 ms after the press, $end at the end"
  [G]::MoveTo(1250, 720); Start-Sleep -Milliseconds 300
}

if (SmOn 'K') {
  Case 'K a rectangle while Windows shows the desktop (motion-16)'
  function SmEdgeK($base) {
    $b = [Px]::Grab(960, 246, 60, 8); $n = 0
    for ($y = 0; $y -lt 8; $y++) { for ($x = 0; $x -lt 60; $x++) { $p = $b.GetPixel($x, $y); $q = $base.GetPixel($x, $y); if ([math]::Abs($p.R - $q.R) + [math]::Abs($p.G - $q.G) + [math]::Abs($p.B - $q.B) -gt 24) { $n++ } } }
    $b.Dispose(); return $n
  }
  # A window for Win+D to put away; after Win+D the desktop is raised over every window, and no
  # normal window can go above it until another window comes to the front.
  $kn = Start-Process notepad -PassThru; Start-Sleep -Seconds 3
  $knh = (Get-Process notepad | Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -First 1).MainWindowHandle
  [L]::MoveWindow($knh, 1050, 560, 480, 260, $true) | Out-Null; Start-Sleep -Milliseconds 500
  [G]::Click(1290, 700); Start-Sleep -Milliseconds 600
  Chord 0x5B 0x44; Start-Sleep -Milliseconds 2000
  $front = Fg; $gone = [W]::RootClassAt(1290, 700)
  [G]::MoveTo(1250, 720); Start-Sleep -Milliseconds 500
  $base = [Px]::Grab(960, 246, 60, 8)
  RecStart 'motion-16' -X 790 -Y 200 -W 430 -H 340 -Fps 30
  Start-Sleep -Milliseconds 400
  RecMark '按 Win+D 显示桌面之后，在桌面空白处拖出一个矩形'
  [G]::MoveTo(820, 250); Start-Sleep -Milliseconds 300; MDown; Start-Sleep -Milliseconds 120
  Glide 820 250 1170 480 12 25; Start-Sleep -Milliseconds 400
  $held = SmEdgeK $base
  RecMark '松开左键'
  MUp; Start-Sleep -Milliseconds 900
  $after = SmEdgeK $base
  RecStop
  $base.Dispose()
  $h = [G]::FindWindowW('PecoFence.MarqueeOffer', [NullString]::Value)
  $buttons = ($h -ne [IntPtr]::Zero -and [G]::IsWindowVisible($h))
  Check 'K the rectangle shows while it is drawn and with its buttons' ($front -match '^Progman' -and $gone -ne 'Notepad' -and $held -ge 40 -and $after -ge 20 -and $buttons) "after Win+D in front: $front, at Notepad's place: $gone; pixels of the rectangle's top edge that show: $held while drawn, $after with the buttons; buttons shown: $buttons"
  [G]::Press(0x1B); Start-Sleep -Milliseconds 700
  # Win+D again brings the window back: the desktop is no longer raised for the parts after this.
  Chord 0x5B 0x44; Start-Sleep -Milliseconds 1500
  Stop-Process -Id $kn.Id -Force -ErrorAction SilentlyContinue; Start-Sleep -Milliseconds 500
  [G]::MoveTo(1250, 720); Start-Sleep -Milliseconds 300
}

if (SmOn 'B') {
  Case 'B the buttons of a rectangle and of a card change colour in steps (motion-13)'
  # How many different pictures a small part of a button shows in $ms ms (grabbed as fast as the box gives them).
  function SmLooks($x, $y, $ms) {
    $seen = @{}; $t = [Diagnostics.Stopwatch]::StartNew()
    while ($t.ElapsedMilliseconds -lt $ms) {
      $b = [Px]::Grab($x, $y, 8, 8)
      $k = "$($b.GetPixel(1, 1).ToArgb()),$($b.GetPixel(4, 4).ToArgb()),$($b.GetPixel(6, 6).ToArgb())"
      $b.Dispose(); $seen[$k] = 1
    }
    return $seen.Count
  }
  function SmLook($x, $y) { $b = [Px]::Grab($x, $y, 8, 8); $k = $b.GetPixel(4, 4).ToArgb(); $b.Dispose(); return $k }
  function SmOfferRect() { $h = [G]::FindWindowW('PecoFence.MarqueeOffer', [NullString]::Value); if ($h -ne [IntPtr]::Zero -and [G]::IsWindowVisible($h)) { return (Rect $h) }; return $null }
  function SmDrawRect() { [G]::MoveTo(820, 250); Start-Sleep -Milliseconds 300; MDown; Start-Sleep -Milliseconds 120; Glide 820 250 1170 480 12 25; Start-Sleep -Milliseconds 300; MUp; Start-Sleep -Milliseconds 900 }
  [G]::MoveTo(1250, 720); Start-Sleep -Milliseconds 400
  # First for the clip: the pointer comes onto 新建栅栏, then the button goes down.
  RecStart 'motion-13' -X 1040 -Y 464 -W 170 -H 80 -Fps 30
  Start-Sleep -Milliseconds 300
  RecMark '在桌面空白处拖出一个矩形，出现两个按钮'
  SmDrawRect
  $o = SmOfferRect
  Check 'B the two buttons show' ([bool]$o) ''
  $bx = $o.R - 40; $by = [int](($o.T + $o.B) / 2)
  RecMark '指针移到「新建栅栏」上（画面停在 0.04 秒后）'
  [G]::MoveTo($bx, $by); Start-Sleep -Milliseconds 40
  RecMark '停在按钮上'
  Start-Sleep -Milliseconds 500
  RecMark '按下左键（画面停在 0.04 秒后）'
  MDown; Start-Sleep -Milliseconds 40
  RecMark '按住'
  Start-Sleep -Milliseconds 500
  RecStop
  [G]::MoveTo($o.L + 30, $by); Start-Sleep -Milliseconds 200; MUp; Start-Sleep -Milliseconds 200
  [G]::Press(0x1B); Start-Sleep -Milliseconds 700
  # Then counted.
  [G]::MoveTo(1250, 720); Start-Sleep -Milliseconds 400
  SmDrawRect
  $o = SmOfferRect
  $bx = $o.R - 40; $by = [int](($o.T + $o.B) / 2)
  [G]::MoveTo($bx, $by); $hover = SmLooks ($o.R - 12) ($o.T + 4) 260
  MDown; $press = SmLooks ($o.R - 12) ($o.T + 4) 260
  [G]::MoveTo($o.L + 30, $by); Start-Sleep -Milliseconds 200; MUp; Start-Sleep -Milliseconds 200
  [G]::Press(0x1B); Start-Sleep -Milliseconds 700
  Check 'B 「新建栅栏」 takes its hover colour and its pressed colour in steps' ($hover -ge 3 -and $press -ge 3) "different pictures of the button in a quarter of a second: $hover after the pointer came, $press after the press (a change in one frame: 1 or 2)"
  # A corner card: the undo card after a fence was deleted from its menu, and its ×.
  UndoCardsNew
  Pf fence create --title '删我' --rect '820,250,300,200' | Out-Null
  Start-Sleep -Milliseconds 800
  Set-Content -LiteralPath (Join-Path $PfDesk '删我的文件.txt') -Value 'motion' -Encoding ASCII
  Start-Sleep -Milliseconds 1500
  Pf item move (Join-Path $PfDesk '删我的文件.txt') --to '删我' | Out-Null
  Start-Sleep -Milliseconds 1200
  $d = (FenceGet '删我').windowRect
  [G]::RClick($d.x + 60, $d.y + 14); $m = MenuWin 6
  $null = MenuPick '^删除栅栏' $m; Start-Sleep -Milliseconds 900
  $box = @([W]::Tops('#32770') | Where-Object { [W]::ProcOf($_) -eq 'pecofence' })
  if ($box.Count -gt 0) { $null = ClickButton $box[0] '是|Yes' }
  Start-Sleep -Milliseconds 1800
  $n = [G]::FindWindowW('PecoFence.Notice', [NullString]::Value)
  $card = ($n -ne [IntPtr]::Zero -and [G]::IsWindowVisible($n))
  Check 'B the undo card shows after the fence was deleted from its menu' $card ''
  if ($card) {
    $r = Rect $n
    [G]::MoveTo($r.L + 40, $r.T - 60); Start-Sleep -Milliseconds 400
    # The accent button 「撤销」: the pointer comes, the button goes down, and comes up away from it (nothing is undone).
    [G]::MoveTo($r.R - 76, $r.B - 32); $hover = SmLooks ($r.R - 36) ($r.B - 45) 260
    MDown; $press = SmLooks ($r.R - 36) ($r.B - 45) 260
    [G]::MoveTo($r.L + 40, $r.T - 60); Start-Sleep -Milliseconds 200; MUp; Start-Sleep -Milliseconds 400
    Check 'B the button of a card takes its hover colour and its pressed colour in steps' ($hover -ge 3 -and $press -ge 3) "different pictures of 「撤销」 in a quarter of a second: $hover after the pointer came, $press after the press (a change in one frame: 1 or 2)"
    # Its ×: the hover (its pressed colour is three steps of 255 from the hover colour, too close to count).
    [G]::MoveTo($r.R - 24, $r.T + 24); $hover = SmLooks ($r.R - 37) ($r.T + 11) 260
    [G]::MoveTo($r.L + 40, $r.T - 60); Start-Sleep -Milliseconds 300
    Check 'B the × of a card takes its hover colour in steps' ($hover -ge 3) "different pictures of the × in a quarter of a second after the pointer came: $hover (a change in one frame: 1 or 2)"
    # Windows' animations off: the same colours come in one frame.
    [Anim]::Set($false); Start-Sleep -Milliseconds 1200
    $rest = SmLook ($r.R - 36) ($r.B - 45)
    [G]::MoveTo($r.R - 76, $r.B - 32); $hover = SmLooks ($r.R - 36) ($r.B - 45) 260
    $over = SmLook ($r.R - 36) ($r.B - 45)
    [G]::MoveTo($r.L + 40, $r.T - 60); Start-Sleep -Milliseconds 300
    [Anim]::Set($true); Start-Sleep -Milliseconds 1200
    Check 'B with the animations of Windows off the button changes in one frame' ($hover -le 2 -and $over -ne $rest) "different pictures of 「撤销」 in a quarter of a second after the pointer came: $hover; its colour at rest $('{0:x8}' -f $rest), under the pointer $('{0:x8}' -f $over)"
    $null = CloseNotice
  }
  [G]::MoveTo(1250, 720); Start-Sleep -Milliseconds 300
}

if (SmOn 'D') {
  Case 'D the start of a drag out: where the time goes (motion-06)'
  $p = CellPt $SmF 2
  $ours = @(); $shell = @()
  foreach ($k in 1..5) {
    [G]::MoveTo(1250, 720); Start-Sleep -Milliseconds 300
    [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 400
    $pos = SmLogPos
    MDown; Start-Sleep -Milliseconds 150
    Glide $p[0] $p[1] ($p[0] + 60) ($p[1] + 20) 6 20; Start-Sleep -Milliseconds 400
    [G]::Press(0x1B); Start-Sleep -Milliseconds 300; MUp; Start-Sleep -Milliseconds 600
    $a = -1; $b = -1; $c = -1
    foreach ($l in @(SmLogFrom $pos)) {
      if ($l.text -match 'drag out begins: our work before Windows. drag loop.* total_ms=([0-9.]+)') { $a = [double]$Matches[1] }
      if ($l.text -match 'drag picture asked for by Windows ours=\w+ ms=([0-9.]+)') { $b = [double]$Matches[1] }
      if ($l.text -match 'which button carries it .*shell_start_ms=([0-9.]+)') { $c = [double]$Matches[1] }
    }
    if ($a -ge 0 -and $b -ge 0) { $ours += [math]::Round($a + $b, 1) }
    if ($b -ge 0 -and $c -ge 0) { $shell += [math]::Round($c - $b, 1) }
  }
  $worst = if ($ours.Count) { ($ours | Measure-Object -Maximum).Maximum } else { -1 }
  Check 'D our own work at the start of a drag stays under 8 ms' ($ours.Count -eq 5 -and $worst -lt 8) "five drags of one icon. ms of our own work (before Windows' drag loop, and the drag picture): $($ours -join ', '); ms inside Windows' own start of the drag: $($shell -join ', ')"
  $null = DeskClick 1300 600
}

if (SmOn 'S') {
  Case 'S no word of a scroll bar when icons come into a fence with room (motion-04)'
  Pf fence create --title '有空' --rect '760,520,300,200' | Out-Null; Start-Sleep -Milliseconds 800
  Set-Content -LiteralPath (Join-Path $PfDesk '空1 文件.txt') -Value 'motion' -Encoding ASCII
  Start-Sleep -Milliseconds 1500
  $pos = SmLogPos
  Pf item move (Join-Path $PfDesk '空1 文件.txt') --to '有空' | Out-Null
  Start-Sleep -Milliseconds 1500
  $log = @(SmLogFrom $pos)
  $came = @($log | Where-Object { $_.text -match 'new icons fade in with their pictures' }).Count
  $bar = @($log | Where-Object { $_.text -match 'new icons bring a scroll bar' }).Count
  Check 'S the icon fades in and the log says nothing of a scroll bar' ($came -ge 1 -and $bar -eq 0) "log lines after the icon came: 'new icons fade in with their pictures' $came, 'new icons bring a scroll bar' $bar"
}

if (SmOn 'P') {
  Case 'P a press where a hidden Windows icon stands, another program in front (fileops-21)'
  if (-not ('DeskIcons' -as [type])) { . C:\pf\kit\deskicons.ps1 }
  # 「桌面」 as an ordinary fence away from the first column: no window of ours lies over the
  # places of Windows' own icons, which PecoFence keeps hidden.
  Pf fence set inbox desktopLayout false | Out-Null; Start-Sleep -Milliseconds 800
  $inbox = (@(PfJson fence list) | Where-Object { $_ -and $_.kind -eq 'inbox' } | Select-Object -First 1).title
  Pf fence move $inbox --rect '1100,520,420,300' | Out-Null; Start-Sleep -Milliseconds 800
  $icons = @([DeskIcons]::List()); $org = ([DeskIcons]::Origin() -split ',')
  $ic = $icons[[math]::Min(1, $icons.Count - 1)] -split '\|'
  $px = [int]$ic[1] + [int]$org[0] + 24; $py = [int]$ic[2] + [int]$org[1] + 24
  $at = [W]::RootClassAt($px, $py)
  $np = Start-Process notepad -PassThru; Start-Sleep -Seconds 3
  $nph = (Get-Process notepad | Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -First 1).MainWindowHandle
  [L]::MoveWindow($nph, 1050, 60, 480, 300, $true) | Out-Null; Start-Sleep -Milliseconds 500
  [G]::Click(1290, 200); Start-Sleep -Milliseconds 600
  $fg0 = Fg
  Check 'P setup: the place of the Windows icon is bare desktop and Notepad is in front' ($at -eq 'Progman' -and $fg0 -match '^Notepad') "Windows' icon '$($ic[3])', press at $px,$py, window there: $at; in front: $fg0"
  RecStart 'fileops-21' -X 0 -Y 60 -W 420 -H 330 -Fps 30
  Start-Sleep -Milliseconds 300
  $pos = SmLogPos
  [G]::MoveTo($px, $py); Start-Sleep -Milliseconds 400
  RecMark '记事本在前面。在桌面上被隐藏的 Windows 图标所在的位置按下左键并拖动'
  MDown; Glide $px $py ($px + 200) ($py + 180) 10 30; Start-Sleep -Milliseconds 500
  RecMark '松开左键'
  MUp; Start-Sleep -Milliseconds 1200
  RecStop
  # What the press gave: the two buttons, and the rectangle's corner from the log.
  function SmPressGave($pos, $px, $py) {
    $h = [G]::FindWindowW('PecoFence.MarqueeOffer', [NullString]::Value)
    $buttons = ($h -ne [IntPtr]::Zero -and [G]::IsWindowVisible($h))
    $l = -1; $t = -1; $how = ''
    foreach ($line in @(SmLogFrom $pos)) {
      if ($line.text -match 'marquee offer shown rect=RECT \{ left: (-?\d+), top: (-?\d+)') { $l = [int]$Matches[1]; $t = [int]$Matches[2] }
      if ($line.text -match 'the button is down and no window is in front.* pt=POINT \{ x: (-?\d+), y: (-?\d+) \} reports=(\d+) beside=\((-?\d+), (-?\d+)\)') { $how = "found with the pointer at $($Matches[1]),$($Matches[2]), $($Matches[3]) reports, the newest $($Matches[4]),$($Matches[5]) px from the cursor" }
    }
    return @{ ok = ($buttons -and [math]::Abs($l - $px) -le 8 -and [math]::Abs($t - $py) -le 8); text = "buttons shown: $buttons, corner $l,$t ($how)" }
  }
  $g = SmPressGave $pos $px $py
  Check 'P the first press draws a rectangle from where the button went down, and the two buttons show' $g.ok "the button went down at $px,$($py): $($g.text)"
  # Three more, into the lower half of the screen. For input that names whole-screen places (the
  # kit's, a remote session's, a tablet's) Windows keeps the pointer's reports rounded another
  # way than the cursor: one pixel below it in the lower half of the screen, one to the right
  # in the right half. The reports were not found there and the rectangle began where the
  # pointer was when the press was noticed (ec2-37, a Windows icon at y 410).
  $bad = @()
  foreach ($k in 0..2) {
    [G]::Press(0x1B); Start-Sleep -Milliseconds 600
    [G]::Click(1290, 200); Start-Sleep -Milliseconds 600
    $pos = SmLogPos
    [G]::MoveTo($px, $py); Start-Sleep -Milliseconds 400
    # A small first move, as a hand makes it: when Explorer brings the desktop to the front at
    # that move after all, the rectangle begins there, a few pixels from the press.
    MDown; Start-Sleep -Milliseconds 40; [G]::MoveTo($px + 3, $py + 5); Start-Sleep -Milliseconds 60
    [G]::MoveTo($px + 40, 500 + 12 * $k); Start-Sleep -Milliseconds 30
    Glide ($px + 40) (500 + 12 * $k) ($px + 200) (640 + 7 * $k) 8 30; Start-Sleep -Milliseconds 500
    MUp; Start-Sleep -Milliseconds 1200
    $g = SmPressGave $pos $px $py
    Log "P drag $k into the lower half: ok=$($g.ok) $($g.text)"
    if (-not $g.ok) { $bad += $g.text }
  }
  Check 'P three more such drags into the lower half of the screen: each rectangle starts where the button went down' ($bad.Count -eq 0) "wrong: $($bad.Count) of 3. $($bad -join ' | ')"
  [G]::Press(0x1B); Start-Sleep -Milliseconds 600
  Stop-Process -Id $np.Id -Force -ErrorAction SilentlyContinue
  Pf fence set inbox desktopLayout true | Out-Null; Start-Sleep -Milliseconds 500
}

Case 'end'
PfQuit
