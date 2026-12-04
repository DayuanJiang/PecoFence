# Owner round 2026-11-12, third batch, package ux3-chrome: the fence's chrome (title strip, tab
# strip, edges, shadow, drag feedback). Parts (run.sh --var Part=...):
#   G  the alignment guides fade out at the release (they vanished in one frame); looks in
#      light and dark mode, the landing outline
#   K  a docked fence has square top corners and can float above a normal window on hover
#   T  a tab pulled out of its fence is drawn from its first frame
#   F  a folder fence that is a tab: its name fades in with the icons of the subfolder
#   N  the name box of a centred and a right-aligned title and of a tab with a glyph opens on
#      the name
#   B  measures: the bar under the shown tab against a Chinese caption, where a tab's caption
#      and a single title start
# Default: all parts. Runs on a 1600x900 box at 100 %, Fluent, light mode, grey wallpaper.
if (-not (Get-Variable Part -ErrorAction SilentlyContinue)) { $Part = 'GKTFNB' }

function Sx($d, $x) { return [int]($d.l + $d.ox + $x) }
function TitleY($d) { return [int]($d.t + $d.oy + 18) }
function TabX($d, $i) { return (Sx $d ($d.rects[$i][0] + $d.rects[$i][1] / 2)) }
function FWin($t) { return [G]::FindWindowW('PecoFence.Fence', $t) }
function LastLog($pattern) { return ((PfLogAll | Select-String -Pattern $pattern | Select-Object -Last 1) -replace '^\S+\s+', '') }
function SmallInbox() {
  Pf fence set inbox desktopLayout false | Out-Null
  Pf fence move inbox --x 1300 --y 500 | Out-Null
  Pf fence resize inbox --w 280 --h 300 | Out-Null
}
# Brightness (0..255) of one screen pixel.
function Lum($x, $y) { $b = [Px]::Grab($x, $y, 1, 1); $c = MeanRgb $b; $b.Dispose(); return [int](($c[0] + $c[1] + $c[2]) / 3) }
function SaveCrop($name, $x, $y, $w, $h) { $b = Crop $name $x $y $w $h; $b.Dispose() }
# The box of the dark pixels (text) and the rows of the saturated pixels (the accent bar) in a
# screen rectangle: @(left, top, right, bottom, barTop, barBottom), -1 where there is none.
function InkBox($x, $y, $w, $h) {
  $b = [Px]::Grab($x, $y, $w, $h); $px = [Px]::Pixels($b); $b.Dispose()
  $l = -1; $t = -1; $r = -1; $bt = -1; $at = -1; $ab = -1
  for ($j = 0; $j -lt $h; $j++) {
    for ($i = 0; $i -lt $w; $i++) {
      $c = $px[$j * $w + $i]; $cr = ($c -shr 16) -band 255; $cg = ($c -shr 8) -band 255; $cb = $c -band 255
      $mx = [Math]::Max($cr, [Math]::Max($cg, $cb)); $mn = [Math]::Min($cr, [Math]::Min($cg, $cb))
      if ($mx - $mn -gt 90) { if ($at -lt 0) { $at = $j }; $ab = $j }
      elseif ($mx -lt 100) { if ($l -lt 0 -or $i -lt $l) { $l = $i }; if ($i -gt $r) { $r = $i }; if ($t -lt 0) { $t = $j }; $bt = $j }
    }
  }
  return @($l, $t, $r, $bt, $at, $ab)
}

function PartG() {
  trap { PfTrap $_; continue }
  Case 'G guides and the landing outline fade'
  ClearFences | Out-Null; SmallInbox
  Pf fence create --title 左边 --rect '300,200,300,220' | Out-Null
  Pf fence create --title 右边 --rect '700,460,300,200' | Out-Null
  Start-Sleep -Seconds 1
  ParkMouse 1200 820
  # 右边 held level with 左边's top, 40 px to its right: a guide runs along the two top edges.
  [G]::MoveTo(850, 478); Start-Sleep -Milliseconds 250; MDown; Start-Sleep -Milliseconds 150
  Glide 850 478 790 220 20 25; Start-Sleep -Milliseconds 700
  $g = @([W]::Tops('PecoFence.DragGuide') | ForEach-Object { Rect $_ } | Where-Object { ($_.R - $_.L) -gt ($_.B - $_.T) }) | Select-Object -First 1
  $held = Rect (FWin '右边')
  Check 'G a guide runs along the two top edges while the fence is held level' ($g -and $held.T -eq 200) "guide $(if ($g) { "$($g.L),$($g.T),$($g.R),$($g.B)" }); 右边 at $($held.L),$($held.T)"
  SaveCrop 'G-guide-light' 560 170 130 70
  # The white line between the two fences (bare wallpaper), frame by frame; the button is let
  # go after the first frame.
  $gy = if ($g) { $g.T + 1 } else { 200 }
  [Px]::Burst(606, $gy, 28, 1, 500, 3)
  $vals = @([Px]::Frames | ForEach-Object { (MeanRgb $_)[0] })
  $first = $vals[0]; $last = $vals[-1]
  $part = @($vals | Where-Object { $_ -lt $first - 10 -and $_ -gt $last + 10 }).Count
  Check 'G the line is on screen while held and gone after the release' ($first - $last -ge 60) "brightness $first held, $last after"
  Check 'G the guide fades out (frames that show it part-way)' ($part -ge 1) "$part of $($vals.Count) frames part-way; brightness per frame: $(($vals | Select-Object -First 40) -join ' ')"
  Start-Sleep -Milliseconds 600

  # While the pointer keeps moving the fade still runs (it is ticked on the frame clock; a
  # window timer waits behind mouse moves): 300 ms of moves along the level top, then the line
  # is at full strength in the first picture taken.
  Pf fence move 右边 --rect '700,460,300,200' | Out-Null; Start-Sleep -Milliseconds 700
  [G]::MoveTo(850, 478); Start-Sleep -Milliseconds 250; MDown; Start-Sleep -Milliseconds 150
  Glide 850 478 800 262 12 25; Start-Sleep -Milliseconds 300
  $sw = [Diagnostics.Stopwatch]::StartNew(); $moves = 0
  while ($sw.ElapsedMilliseconds -lt 300) { [G]::MoveTo(800 + ($moves % 30), 220); $moves++ }
  $b = [Px]::Grab(606, 200, 28, 1); $moving = (MeanRgb $b)[0]; $b.Dispose()
  Check 'G the guide reaches full strength while the pointer keeps moving' ($moving -ge 235) "brightness $moving right after $moves moves in 300 ms (243 at full strength, 128 without the line)"
  MUp; Start-Sleep -Milliseconds 700

  # The same drag for the report: in, held, let go.
  Pf fence move 右边 --rect '700,460,300,200' | Out-Null; Start-Sleep -Milliseconds 700
  RecStart 'G-guides' -X 280 -Y 150 -W 760 -H 380 -Fps 30
  [G]::MoveTo(850, 478); Start-Sleep -Milliseconds 250; MDown; Start-Sleep -Milliseconds 150
  RecMark '拖动'; Glide 850 478 790 221 24 25; Start-Sleep -Milliseconds 500
  RecMark '松开'; MUp; Start-Sleep -Milliseconds 600
  RecStop

  # The landing outline: 右边 held over 左边.
  Pf fence move 右边 --rect '700,460,300,200' | Out-Null; Start-Sleep -Milliseconds 700
  RecStart 'G-outline' -X 180 -Y 150 -W 900 -H 560 -Fps 30
  [G]::MoveTo(850, 478); Start-Sleep -Milliseconds 250; MDown; Start-Sleep -Milliseconds 150
  RecMark '拖到另一个栅栏上'; Glide 850 478 520 330 20 25; Start-Sleep -Milliseconds 600
  $o = @([W]::Tops('PecoFence.DropPreview') | ForEach-Object { Rect $_ }) | Select-Object -First 1
  Check 'G the landing outline shows while the fence is held over another' ([bool]$o) "outline $(if ($o) { "$($o.L),$($o.T),$($o.R),$($o.B)" })"
  if ($o) { SaveCrop 'G-outline-light' ($o.L - 20) ($o.T - 20) 200 120 }
  RecMark '松开'; MUp; Start-Sleep -Milliseconds 700
  RecStop

  # Dark mode: the same two looks.
  Pf settings set theme dark | Out-Null; Start-Sleep -Seconds 2
  Pf fence move 右边 --rect '700,460,300,200' | Out-Null; Start-Sleep -Milliseconds 700
  [G]::MoveTo(850, 478); Start-Sleep -Milliseconds 250; MDown; Start-Sleep -Milliseconds 150
  Glide 850 478 790 220 20 25; Start-Sleep -Milliseconds 700
  SaveCrop 'G-guide-dark' 560 170 130 70
  Glide 790 220 520 330 12 25; Start-Sleep -Milliseconds 600
  $o = @([W]::Tops('PecoFence.DropPreview') | ForEach-Object { Rect $_ }) | Select-Object -First 1
  if ($o) { SaveCrop 'G-outline-dark' ($o.L - 20) ($o.T - 20) 200 120 }
  MUp; Start-Sleep -Milliseconds 700
  Pf settings set theme light | Out-Null; Start-Sleep -Seconds 2

  # With Windows' animations off the guide still goes at once.
  [Anim]::Set($false); Start-Sleep -Milliseconds 800
  Pf fence move 右边 --rect '700,460,300,200' | Out-Null; Start-Sleep -Milliseconds 700
  [G]::MoveTo(850, 478); Start-Sleep -Milliseconds 250; MDown; Start-Sleep -Milliseconds 150
  Glide 850 478 790 220 20 25; Start-Sleep -Milliseconds 700
  $g = @([W]::Tops('PecoFence.DragGuide') | ForEach-Object { Rect $_ } | Where-Object { ($_.R - $_.L) -gt ($_.B - $_.T) }) | Select-Object -First 1
  $gy = if ($g) { $g.T + 1 } else { 200 }
  [Px]::Burst(606, $gy, 28, 1, 400, 3)
  $vals = @([Px]::Frames | ForEach-Object { (MeanRgb $_)[0] })
  $first = $vals[0]; $last = $vals[-1]
  $part = @($vals | Where-Object { $_ -lt $first - 10 -and $_ -gt $last + 10 }).Count
  Check 'G with animations off the guide shows and goes at once' ($first - $last -ge 60 -and $part -eq 0) "$part of $($vals.Count) frames part-way; brightness per frame: $(($vals | Select-Object -First 20) -join ' ')"
  [Anim]::Set($true); Start-Sleep -Milliseconds 600
}

function PartK() {
  trap { PfTrap $_; continue }
  Case 'K a fence at the top edge has square top corners'
  ClearFences | Out-Null; SmallInbox
  Pf fence create --title 抽屉 --rect '700,300,320,240' | Out-Null
  Start-Sleep -Seconds 1
  ParkMouse 1200 820
  Pf fence dock-top 抽屉 | Out-Null; Start-Sleep -Milliseconds 1800
  $r = Rect (FWin '抽屉')
  # One pixel inside each top corner against the plate further along the top edge.
  $cl = Lum ($r.L + 1) ($r.T + 1); $cr = Lum ($r.R - 2) ($r.T + 1); $mid = Lum ($r.L + 40) ($r.T + 1)
  Check 'K docked: the fence stands rolled up at the top edge' ($r.T -eq 0 -and ($r.B - $r.T) -lt 60) "top $($r.T), height $($r.B - $r.T)"
  Check 'K docked: both top corners are filled by the plate (square)' ([Math]::Abs($cl - $mid) -le 25 -and [Math]::Abs($cr - $mid) -le 25) "brightness: left corner $cl, right corner $cr, plate $mid"
  SaveCrop 'K-docked-left' ($r.L - 14) 0 60 50
  SaveCrop 'K-docked' ($r.L - 20) 0 ($r.R - $r.L + 40) 60
  # Opened by the pointer (the drawer hangs from the edge): still square at the top.
  RecStart 'K-drawer' -X ($r.L - 20) -Y 0 -W ($r.R - $r.L + 40) -H 300 -Fps 30
  RecMark '指针移到停靠的栅栏上'
  [G]::MoveTo($r.L + 100, 18); Start-Sleep -Milliseconds 300; [G]::MoveTo($r.L + 102, 18); Start-Sleep -Milliseconds 1200
  $open = Rect (FWin '抽屉')
  $ol = Lum ($open.L + 1) ($open.T + 1); $om = Lum ($open.L + 40) ($open.T + 1)
  Check 'K docked and opened by the pointer: still square at the top' (($open.B - $open.T) -gt 100 -and [Math]::Abs($ol - $om) -le 25) "height $($open.B - $open.T); brightness: left corner $ol, plate $om"
  SaveCrop 'K-docked-open' ($r.L - 20) 0 ($r.R - $r.L + 40) 280
  RecMark '指针移开'
  ParkMouse 1200 820; Start-Sleep -Milliseconds 1500
  RecStop
  Pf settings set themeStyle liquidGlass | Out-Null; Start-Sleep -Seconds 2
  SaveCrop 'K-docked-glass' ($r.L - 20) 0 ($r.R - $r.L + 40) 60
  Pf settings set themeStyle fluent | Out-Null; Start-Sleep -Seconds 2
  # Away from the edge the corners are round again: the wallpaper shows in them.
  Pf fence move 抽屉 --x 700 --y 140 | Out-Null; Start-Sleep -Milliseconds 1200
  $r = Rect (FWin '抽屉')
  $cl = Lum ($r.L + 1) ($r.T + 1); $cr = Lum ($r.R - 2) ($r.T + 1); $mid = Lum ($r.L + 40) ($r.T + 2)
  Check 'K moved away: the top corners are round again' ($r.T -eq 140 -and [Math]::Abs($cl - $mid) -ge 40 -and [Math]::Abs($cr - $mid) -ge 40) "top $($r.T); brightness: left corner $cl, right corner $cr, plate $mid"
  SaveCrop 'K-away' ($r.L - 20) ($r.T - 14) ($r.R - $r.L + 40) 60
  # Dragged back up against the edge by its title: square again.
  DragTo ($r.L + 100) ($r.T + 18) ($r.L + 100) 14 12
  Start-Sleep -Milliseconds 600; ParkMouse 1200 820
  $r = Rect (FWin '抽屉')
  $cl = Lum ($r.L + 1) ($r.T + 1); $mid = Lum ($r.L + 40) ($r.T + 1)
  Check 'K dragged up against the edge: square again' ($r.T -eq 0 -and [Math]::Abs($cl - $mid) -le 25) "top $($r.T); brightness: left corner $cl, plate $mid"

  Case 'K docked hover can rise above a normal window without activating the fence'
  Add-Type -Name DockHoverWindows -Namespace Wintest -MemberDefinition @'
[DllImport("user32.dll")] public static extern int GetWindowLongW(IntPtr window, int index);
[DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr window, IntPtr after, int x, int y, int width, int height, uint flags);
'@
  $cover = Start-Process powershell.exe -WindowStyle Hidden -PassThru -ArgumentList '-NoProfile', '-Command', 'Add-Type -AssemblyName System.Windows.Forms; $form = New-Object System.Windows.Forms.Form; $form.Text = ''Dock hover cover''; [System.Windows.Forms.Application]::Run($form)'
  try {
    $h = [IntPtr]::Zero
    for ($i = 0; $i -lt 20 -and $h -eq [IntPtr]::Zero; $i++) {
      Start-Sleep -Milliseconds 200
      $h = [G]::FindWindowW([NullString]::Value, 'Dock hover cover')
      $coverOwner = [uint32]0
      [L]::GetWindowThreadProcessId($h, [ref]$coverOwner) | Out-Null
      if ($coverOwner -ne $cover.Id) { $h = [IntPtr]::Zero }
    }
    if ($h -eq [IntPtr]::Zero) { throw 'Cover window did not appear' }
    $x = $r.L + 100; $y = $r.T + 100
    [L]::MoveWindow($h, ($r.L - 20), ($r.T + 60), 380, 260, $true) | Out-Null
    # Keep the PowerShell host hidden and show the form explicitly.
    if (-not [Wintest.DockHoverWindows]::SetWindowPos($h, [IntPtr]::Zero, 0, 0, 0, 0, 0x0057)) { throw 'Could not show the cover window' }
    [G]::Click($x, $y); Start-Sleep -Milliseconds 300
    $coverClass = [L]::Cls($h)
    foreach ($enabled in @($false, $true)) {
      Pf fence set 抽屉 raiseOnHover ($enabled.ToString().ToLowerInvariant()) | Out-Null
      [G]::MoveTo($x, ($r.T + 18)); Start-Sleep -Milliseconds 3600
      $top = [W]::RootClassAt($x, $y)
      $expected = if ($enabled) { 'PecoFence.Fence' } else { $coverClass }
      $fence = FWin '抽屉'
      $expanded = Rect $fence
      $fenceTopmost = ([Wintest.DockHoverWindows]::GetWindowLongW($fence, -20) -band 0x0008) -ne 0
      Check "K hover raise $enabled expands the fence and keeps the cover focused" ($expanded.B -gt $y -and $top -eq $expected -and $fenceTopmost -eq $enabled -and [G]::GetForegroundWindow() -eq $h) "bottom=$($expanded.B) top=$top expected=$expected fence topmost=$fenceTopmost; $(Fg)"
      ParkMouse 1200 820; Start-Sleep -Milliseconds 1100
      $fenceTopmost = ([Wintest.DockHoverWindows]::GetWindowLongW($fence, -20) -band 0x0008) -ne 0
      Check "K hover raise $enabled leaves a rolled fence in the normal band" ((Rect $fence).B -lt $y -and -not $fenceTopmost) "fence topmost=$fenceTopmost"
    }
    [L]::MoveWindow($h, ($r.L - 20), $r.T, 380, 260, $true) | Out-Null
    $top = [W]::RootClassAt($x, ($r.T + 18))
    Check 'K leaving the docked fence restores its desktop layer' ($top -eq $coverClass) "top=$top expected=$coverClass"

    [L]::MoveWindow($h, ($r.L - 20), ($r.T + 60), 700, 260, $true) | Out-Null
    # Pin the cover before opening the fence, the same ordering used by PowerToys.
    if (-not [Wintest.DockHoverWindows]::SetWindowPos($h, [IntPtr](-1), 0, 0, 0, 0, 0x0013)) { throw 'Could not pin the cover window' }
    [G]::MoveTo($x, ($r.T + 18)); Start-Sleep -Milliseconds 1300
    $top = [W]::RootClassAt($x, $y)
    $fenceTopmost = ([Wintest.DockHoverWindows]::GetWindowLongW((FWin '抽屉'), -20) -band 0x0008) -ne 0
    $expanded = Rect (FWin '抽屉')
    Check 'K hovered fence enters the topmost band below an already pinned window' ($expanded.B -gt $y -and $top -eq $coverClass -and $fenceTopmost -and [G]::GetForegroundWindow() -eq $h) "bottom=$($expanded.B) top=$top fence topmost=$fenceTopmost; $(Fg)"
    ParkMouse 1200 820; Start-Sleep -Milliseconds 900
    $fenceTopmost = ([Wintest.DockHoverWindows]::GetWindowLongW((FWin '抽屉'), -20) -band 0x0008) -ne 0
    $coverTopmost = ([Wintest.DockHoverWindows]::GetWindowLongW($h, -20) -band 0x0008) -ne 0
    Check 'K rolling up demotes the fence and leaves the cover pinned' (-not $fenceTopmost -and $coverTopmost) "fence topmost=$fenceTopmost cover topmost=$coverTopmost"
    if (-not [Wintest.DockHoverWindows]::SetWindowPos($h, [IntPtr](-2), 0, 0, 0, 0, 0x0013)) { throw 'Could not unpin the cover window' }

    Case 'K returning before a docked hover collapses restores its front position'
    $otherLeft = $r.R + 20
    Pf fence create --title 邻抽屉 --rect "$otherLeft,300,220,240" | Out-Null
    Pf fence dock-top 邻抽屉 | Out-Null
    Pf fence set 邻抽屉 raiseOnHover true | Out-Null
    Start-Sleep -Milliseconds 800
    $other = Rect (FWin '邻抽屉')
    $otherX = $other.L + 80
    [G]::Click($x, $y)
    [G]::MoveTo($x, ($r.T + 18)); Start-Sleep -Milliseconds 1000
    $firstAbove = [W]::RootClassAt($x, $y)
    [G]::MoveTo($otherX, ($other.T + 18))
    $handoff = [Diagnostics.Stopwatch]::StartNew()
    do {
      $secondAbove = [W]::RootClassAt($otherX, $y)
      if ($secondAbove -ne 'PecoFence.Fence') { Start-Sleep -Milliseconds 10 }
    } while ($secondAbove -ne 'PecoFence.Fence' -and $handoff.ElapsedMilliseconds -lt 300)
    [G]::MoveTo($x, ($r.T + 18))
    $returnedExpanded = (Rect (FWin '抽屉')).B -gt $y
    Start-Sleep -Milliseconds 90
    $firstAgain = [W]::RootClassAt($x, $y)
    Check 'K rapid return raises the still-open first fence again without moving focus' ($firstAbove -eq 'PecoFence.Fence' -and $secondAbove -eq 'PecoFence.Fence' -and $returnedExpanded -and $firstAgain -eq 'PecoFence.Fence' -and [G]::GetForegroundWindow() -eq $h) "first=$firstAbove second=$secondAbove first still open=$returnedExpanded returned=$firstAgain; $(Fg)"
  } finally {
    if (-not $cover.HasExited -and $h -ne [IntPtr]::Zero) {
      $reply = [IntPtr]::Zero
      [G]::SendMessageTimeoutW($h, 0x10, [IntPtr]::Zero, [IntPtr]::Zero, 2, 3000, [ref]$reply) | Out-Null
    }
    Pf fence set 抽屉 raiseOnHover false | Out-Null
  }
}

function PartT() {
  trap { PfTrap $_; continue }
  Case 'T a tab pulled out is drawn from its first frame'
  ClearFences | Out-Null; SmallInbox
  Pf fence create --title 工作 --rect '60,60,420,260' | Out-Null
  Pf fence create --title 图片素材 --rect '60,400,300,200' | Out-Null
  Pf fence merge 图片素材 --into 工作 | Out-Null
  Start-Sleep -Seconds 2
  DeskClick 1100 760; Start-Sleep -Milliseconds 400
  $d = DumpOf '工作'
  $i = [array]::IndexOf(@($d.tabs), '图片素材')
  $x0 = TabX $d $i; $y0 = TitleY $d
  RecStart 'T-tear' -X 40 -Y 40 -W 760 -H 560 -Fps 30
  [G]::MoveTo($x0, $y0); Start-Sleep -Milliseconds 250; MDown; Start-Sleep -Milliseconds 150
  RecMark '把标签拖出来'
  Glide $x0 $y0 ($x0 + 80) ($y0 + 140) 12 30; Start-Sleep -Milliseconds 500
  Glide ($x0 + 80) ($y0 + 140) ($x0 + 300) ($y0 + 300) 10 30; Start-Sleep -Milliseconds 300
  RecMark '松开'; MUp; Start-Sleep -Milliseconds 800
  RecStop
  $out = FenceGet '图片素材'
  Check 'T the tab is a fence of its own' (-not $out.tabHost) "host=$($out.tabHost)"
  $line = LastLog 'fade in ended at once'
  Check 'T the fence in the hand stands at full strength at once (no fade-in)' ([bool]$line) "$line"
}

function PartF() {
  trap { PfTrap $_; continue }
  Case 'F a folder tab: its name fades in with the icons'
  $root = "$PfRun\标题文件夹"
  New-Item -ItemType Directory -Force "$root\子文件夹甲乙丙丁" | Out-Null
  Set-Content -LiteralPath "$root\计划书.txt" 'x'; Set-Content -LiteralPath "$root\子文件夹甲乙丙丁\里面的文件.txt" 'x'
  ClearFences | Out-Null; SmallInbox
  $fid = (PfJson fence create --portal $root --rect '60,60,480,330').fence.id
  Pf fence rename $fid 资料 | Out-Null
  Pf fence create --title 普通 --rect '620,60,300,220' | Out-Null
  Pf fence merge 普通 --into $fid | Out-Null
  Start-Sleep -Seconds 2
  $d = DumpOf '资料'
  $i = [array]::IndexOf(@($d.tabs), '资料')
  [G]::Click((TabX $d $i), (TitleY $d)); Start-Sleep -Milliseconds 700
  DeskClick 1100 760; Start-Sleep -Milliseconds 300
  $p = ItemAt $fid '子文件夹甲乙丙丁'
  RecStart 'F-tab-title' -X 60 -Y 60 -W 480 -H 140 -Fps 30
  Start-Sleep -Milliseconds 300
  RecMark '进入子文件夹'
  DblClick $p[0] $p[1]; Start-Sleep -Milliseconds 900
  RecStop
  $d2 = DumpOf '普通'
  Check 'F the folder tab went into the subfolder' (@($d2.tabs) -contains '子文件夹甲乙丙丁') "tabs: $($d2.tabs -join ', ')"
  $line = LastLog 'folder navigation: the title fades in'
  Check 'F the tab''s name fades in with the icons' ($line -match 'tabs=2') "$line"
  # The longer name makes the pill wider: the next tab stands at its new place at once (it
  # slid there over 167 ms, across the end of the new name).
  $line = LastLog 'a tab got wider'
  Check 'F the next tab does not slide across the longer name' ([bool]$line) "$line"
  Shot 'F-after'
}

function NameBoxAt($what) {
  $h = WaitWin 'PecoFence.Rename' 5
  if ($h -eq [IntPtr]::Zero) { return $null }
  Start-Sleep -Milliseconds 300
  return (Rect $h)
}

function PartN() {
  trap { PfTrap $_; continue }
  Case 'N the name box opens on the name'
  ClearFences | Out-Null; SmallInbox
  Pf fence create --title 季度报告 --rect '200,200,420,220' | Out-Null
  Start-Sleep -Seconds 1
  foreach ($align in 'center', 'right') {
    Pf settings set titleAlign $align | Out-Null; Start-Sleep -Milliseconds 900
    ParkMouse 1200 820
    $r = Rect (FWin '季度报告')
    # The title's text before: its dark pixels in the title row.
    $t = InkBox ($r.L + 8) ($r.T + 4) ($r.R - $r.L - 48) 28
    SaveCrop "N-$align-title" $r.L $r.T ($r.R - $r.L) 40
    [G]::RClick($r.L + 30, $r.T + 18); Start-Sleep -Milliseconds 900
    MenuPick '^重命名' (MenuWin 5) | Out-Null
    $box = NameBoxAt $align
    Check "N ${align}: the name box opens" ($box -ne $null) ''
    if ($box) {
      # The same text in the box (selected: light on the accent colour, so take the selection's
      # run of saturated pixels and the box's frame).
      SaveCrop "N-$align-box" $r.L $r.T ($r.R - $r.L) 40
      $sel = InkBox $box.L $box.T ($box.R - $box.L) ($box.B - $box.T)
      $titleL = $r.L + 8 + $t[0]; $titleR = $r.L + 8 + $t[2]
      $inside = ($box.L -le $titleL -and $box.R -ge $titleR -and $box.L -ge $r.L -and $box.R -le $r.R)
      Check "N ${align}: the box lies on the title's text, inside the fence" $inside "title text $titleL to $titleR; box $($box.L) to $($box.R); fence $($r.L) to $($r.R)"
      $mid = ($titleL + $titleR) / 2
      $off = if ($align -eq 'center') { [Math]::Abs((($box.L + $box.R) / 2) - $mid) } else { [Math]::Abs(($box.R - 4) - $titleR) }
      Check "N ${align}: the text in the box stands where the title stood" ($off -le 3) "offset $off px (title text $titleL to $titleR, box $($box.L) to $($box.R))"
    }
    [G]::Press(0x1B); Start-Sleep -Milliseconds 500
  }
  Pf settings set titleAlign left | Out-Null; Start-Sleep -Milliseconds 600

  # A folder tab (a glyph before its caption): the box opens on the caption, not on the first tab.
  $root = "$PfRun\名称文件夹"
  New-Item -ItemType Directory -Force $root | Out-Null
  Set-Content -LiteralPath "$root\计划书.txt" 'x'
  $fid = (PfJson fence create --portal $root --rect '200,480,420,220').fence.id
  Pf fence rename $fid 资料夹 | Out-Null
  Pf fence merge $fid --into 季度报告 | Out-Null
  Start-Sleep -Seconds 2
  $d = DumpOf '季度报告'
  $i = [array]::IndexOf(@($d.tabs), '资料夹')
  $tx = Sx $d $d.rects[$i][0]; $tw = [int]$d.rects[$i][1]
  [G]::Click((TabX $d $i), (TitleY $d)); Start-Sleep -Milliseconds 700
  ParkMouse 1200 820
  $r = Rect (FWin '季度报告')
  SaveCrop 'N-tab-title' $r.L $r.T ($r.R - $r.L) 40
  # The caption's text: the dark pixels right of the glyph (the glyph is 16 px wide).
  $t = InkBox ($tx + 26) ($r.T + 4) ($tw - 30) 28
  [G]::RClick((TabX $d $i), (TitleY $d)); Start-Sleep -Milliseconds 900
  MenuPick '^重命名' (MenuWin 5) | Out-Null
  $box = NameBoxAt 'tab'
  Check 'N folder tab: the name box opens' ($box -ne $null) ''
  if ($box) {
    SaveCrop 'N-tab-box' $r.L $r.T ($r.R - $r.L) 40
    $capL = $tx + 26 + $t[0]
    Check 'N folder tab: the box starts at the caption, after the glyph' ([Math]::Abs(($box.L + 4) - $capL) -le 3 -and $box.L -gt $tx) "caption text from $capL; box from $($box.L); tab pill from $tx"
  }
  [G]::Press(0x1B); Start-Sleep -Milliseconds 500

  # The same two tabs in a left tab column: the box sits on the row's name.
  Pf settings set tabBar left | Out-Null; Start-Sleep -Seconds 2
  ParkMouse 1200 820
  $d = DumpOf '季度报告'
  $i = [array]::IndexOf(@($d.tabs), '资料夹')
  $rowY = [int]($d.t + $d.oy + $d.rects[$i][0]); $rowH = [int]$d.rects[$i][1]
  $r = Rect (FWin '季度报告')
  SaveCrop 'N-rail-title' $r.L $r.T 200 120
  # The name's text in its row: the dark pixels right of the folder glyph's slot.
  $t = InkBox ($r.L + 33) $rowY 120 $rowH
  [G]::RClick($r.L + 60, $rowY + [int]($rowH / 2)); Start-Sleep -Milliseconds 900
  MenuPick '^重命名' (MenuWin 5) | Out-Null
  $box = NameBoxAt 'rail'
  Check 'N left tab column: the name box opens' ($box -ne $null) ''
  if ($box) {
    SaveCrop 'N-rail-box' $r.L $r.T 200 120
    $capL = $r.L + 33 + $t[0]
    $mid = $rowY + $rowH / 2
    Check 'N left tab column: the box sits on the row''s name' ([Math]::Abs(($box.L + 4) - $capL) -le 3 -and [Math]::Abs((($box.T + $box.B) / 2) - $mid) -le 2) "name text from $capL, row middle $mid; box $($box.L),$($box.T),$($box.R),$($box.B)"
  }
  [G]::Press(0x1B); Start-Sleep -Milliseconds 500
  Pf settings set tabBar top | Out-Null; Start-Sleep -Seconds 1
}

function PartB() {
  trap { PfTrap $_; continue }
  Case 'B measures of the tab strip'
  ClearFences | Out-Null; SmallInbox
  Pf fence create --title 页签甲乙丙丁 --rect '60,60,420,220' | Out-Null
  Pf fence create --title 页签乙 --rect '60,400,300,200' | Out-Null
  Pf fence create --title 单独的标题 --rect '560,60,300,200' | Out-Null
  Pf fence merge 页签乙 --into 页签甲乙丙丁 | Out-Null
  Start-Sleep -Seconds 2
  $d = DumpOf '页签甲乙丙丁'
  $i = [array]::IndexOf(@($d.tabs), '页签甲乙丙丁')
  [G]::Click((TabX $d $i), (TitleY $d)); Start-Sleep -Milliseconds 700
  ParkMouse 1200 820; Start-Sleep -Milliseconds 500
  $d = DumpOf '页签甲乙丙丁'
  $tx = Sx $d $d.rects[$i][0]; $tw = [int]$d.rects[$i][1]
  $top = [int]($d.t + $d.oy)
  $b = InkBox $tx $top $tw 36
  $gap = $b[4] - $b[3] - 1
  SaveCrop 'B-tab' ([int]$d.l) $top 300 40
  Check 'B the bar under the shown tab keeps 2 px or more under a Chinese caption' ($b[4] -gt 0 -and $gap -ge 2) "caption rows $($b[1]) to $($b[3]), bar rows $($b[4]) to $($b[5]) of the 36 px title row: $gap px between"
  $capX = $tx + $b[0] - [int]$d.l
  $r = Rect (FWin '单独的标题')
  $t = InkBox $r.L $r.T 200 36
  Check 'B a tab''s caption starts where a single title starts' ([Math]::Abs($capX - $t[0]) -le 1) "tab caption $capX px from the fence's edge (pill from $($tx - [int]$d.l), $tw wide), single title $($t[0]) px"
}

# Pictures of the chrome for a look (no checks): the scrollbar at rest, under the pointer and at
# the end, a locked fence, a narrow fence, a rolled fence with a long title, in light and dark.
function PartH() {
  trap { PfTrap $_; continue }
  Case 'H pictures of the chrome'
  ClearFences | Out-Null; SmallInbox
  $files = @(1..18 | ForEach-Object { DeskFile "ux3 文件 $_ 的名字.txt" })
  Pf fence create --title 很多文件的栅栏 --rect '80,80,340,260' | Out-Null
  Pf item move @($files) --to 很多文件的栅栏 | Out-Null
  Pf fence create --title 锁住的栅栏 --rect '480,80,300,200' | Out-Null
  Pf fence set 锁住的栅栏 locked true | Out-Null
  Pf fence create --title 一个名字很长很长很长的栅栏标题放不下 --rect '840,80,200,160' | Out-Null
  Pf fence create --title 收起来的栅栏名字也很长很长很长 --rect '840,300,260,200' | Out-Null
  Pf fence roll 收起来的栅栏名字也很长很长很长 | Out-Null
  Start-Sleep -Seconds 2
  foreach ($mode in 'light', 'dark') {
    Pf settings set theme $mode | Out-Null; Start-Sleep -Seconds 2
    ParkMouse 1200 820
    SaveCrop "H-$mode-rest" 60 60 1060 460
    $r = Rect (FWin '很多文件的栅栏')
    [G]::MoveTo($r.L + 150, $r.T + 150); Start-Sleep -Milliseconds 700
    SaveCrop "H-$mode-scroll-hover" ($r.R - 60) ($r.T) 80 ($r.B - $r.T + 10)
    [G]::MoveTo($r.R - 6, $r.T + 100); Start-Sleep -Milliseconds 700
    SaveCrop "H-$mode-scroll-on-bar" ($r.R - 60) ($r.T) 80 ($r.B - $r.T + 10)
    Wheel ($r.L + 150) ($r.T + 150) -30; Start-Sleep -Milliseconds 1200
    SaveCrop "H-$mode-scroll-end" ($r.R - 60) ($r.T) 80 ($r.B - $r.T + 10)
    Wheel ($r.L + 150) ($r.T + 150) 30; Start-Sleep -Milliseconds 900
    $l = Rect (FWin '锁住的栅栏')
    [G]::MoveTo($l.L + 100, $l.T + 120); Start-Sleep -Milliseconds 700
    SaveCrop "H-$mode-lock-body" $l.L $l.T ($l.R - $l.L) 44
    [G]::MoveTo($l.L + 100, $l.T + 18); Start-Sleep -Milliseconds 700
    SaveCrop "H-$mode-lock-title" $l.L $l.T ($l.R - $l.L) 44
    [G]::MoveTo($l.R - 2, $l.T + 100); Start-Sleep -Milliseconds 500
    SaveCrop "H-$mode-lock-edge" ($l.R - 60) ($l.T + 60) 80 80
  }
  Pf settings set theme light | Out-Null
  foreach ($f in $files) { Remove-Item -LiteralPath $f -Force -ErrorAction SilentlyContinue }
}

# Recordings of drag and resize feedback for a look (no checks): an edge dragged towards a
# neighbour, a fence docked to the top and dragged away again, its chevron clicked at the edge.
function PartR() {
  trap { PfTrap $_; continue }
  Case 'R recordings of drag and resize feedback'
  ClearFences | Out-Null; SmallInbox
  Pf fence create --title 左边 --rect '200,200,300,220' | Out-Null
  Pf fence create --title 右边 --rect '560,200,300,220' | Out-Null
  Pf fence create --title 抽屉 --rect '940,300,320,240' | Out-Null
  Start-Sleep -Seconds 1
  ParkMouse 1200 820
  # The right edge of 左边 dragged towards 右边 (60 px away), slowly, past the gap and back.
  RecStart 'R-resize' -X 180 -Y 170 -W 700 -H 290 -Fps 30
  [G]::MoveTo(499, 320); Start-Sleep -Milliseconds 300; MDown; Start-Sleep -Milliseconds 150
  RecMark '拖动右边缘靠近旁边的栅栏'
  Glide 499 320 549 320 25 30; Start-Sleep -Milliseconds 400
  Glide 549 320 520 320 15 30; Start-Sleep -Milliseconds 300
  RecMark '松开'; MUp; Start-Sleep -Milliseconds 700
  RecStop
  # Docked to the top, then dragged away by its title, then back up.
  RecStart 'R-dock' -X 900 -Y 0 -W 420 -H 420 -Fps 30
  RecMark '停靠到屏幕顶部'
  Start-Process "$PfApp\pecofence-cli.exe" -ArgumentList 'fence dock-top 抽屉' -WindowStyle Hidden | Out-Null
  Start-Sleep -Milliseconds 1500
  $r = Rect (FWin '抽屉')
  [G]::MoveTo($r.L + 100, 18); Start-Sleep -Milliseconds 200; MDown; Start-Sleep -Milliseconds 150
  RecMark '按住标题往下拖'
  Glide ($r.L + 100) 18 ($r.L + 100) 140 20 30; Start-Sleep -Milliseconds 300
  RecMark '拖回顶边'
  Glide ($r.L + 100) 140 ($r.L + 100) 16 20 30; Start-Sleep -Milliseconds 300
  RecMark '松开'; MUp; Start-Sleep -Milliseconds 800
  # The chevron clicked at the edge: the fence opens and rolls up again.
  $r = Rect (FWin '抽屉')
  RecMark '点折叠箭头展开'
  [G]::Click($r.R - 14, $r.T + 18); Start-Sleep -Milliseconds 1200
  RecMark '再点一次收起'
  [G]::Click($r.R - 14, $r.T + 18); Start-Sleep -Milliseconds 1200
  RecStop
  ParkMouse 1200 820
}

Case 'setup'
CloseWindows
$AnimWas = [Anim]::Get(); [Anim]::Set($true)
# An RDP session shows only an outline while a window is dragged: show the window itself.
[G]::SystemParametersInfoW(0x25, 1, [NullString]::Value, 3) | Out-Null
GreyWallpaper
. C:\pf\kit\rec.ps1
PfStart -Script (DumpScript) -Lang 'zh-CN'
Start-Sleep -Seconds 3
Pf settings set theme light | Out-Null
Pf settings set rollUp.switchTabOnHover false | Out-Null
if ($Part -match 'G') { PartG }
if ($Part -match 'K') { PartK }
if ($Part -match 'T') { PartT }
if ($Part -match 'F') { PartF }
if ($Part -match 'N') { PartN }
if ($Part -match 'B') { PartB }
if ($Part -match 'H') { PartH }
if ($Part -match 'R') { PartR }

Case 'end'
[Anim]::Set($AnimWas)
if (PfAlive) { PfQuit }
