# Where 属性 comes up. The lead's word (2026-12-05): where 0.5.6 before the shell helper opened it, for each way in.
# Measured on that build (run.sh --bin <its folder> passes every check here): the sheet's top left is at the point
# the way in has, the pointer for Alt+Enter and Alt+double-click and the point the menu was opened at for 属性
# chosen in a menu (the icon menu, Peek's menu), moved into the work area where the sheet would not fit; a second
# ask for an open sheet brings it to the front where it is. With the shell helper the sheet opens in a process of
# its own, which gets that point (crates/platform/src/shell.rs, show_properties).
#   A  Alt+Enter (one file, two files, the pointer elsewhere, low right), Alt+double-click, the Recycle Bin
#   M  属性 in the icon menu (one file, two files, the Recycle Bin, the menu by Shift+F10)
#   P  属性 in the menu of a Peek search row
#   S  a second ask for a sheet that is open
if (-not $Part) { $Part = 'AMPS' }
trap { PfTrap $_; continue }
function PpSheets() { return @(@(ProcTops '#32770' 'pecofence-shell') + @(ProcTops '#32770' 'pecofence') | Where-Object { [W]::Title($_) -match 'Properties$' }) }
function PpClose() { for ($i = 0; $i -lt 20 -and @(PpSheets).Count; $i++) { foreach ($w in @(PpSheets)) { [W]::PostMessageW($w, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null }; Start-Sleep -Milliseconds 300 } }
# The sheet that came up against the point $x,$y, $near pixels of tolerance; the sheet is closed again. Where the
# sheet would not fit, Windows moves it to the work area's right edge and to 4 pixels above its lower edge.
function PpAt($what, $x, $y, [switch]$Keep, $near = 3) {
  $s = @(); for ($i = 0; $i -lt 40 -and -not $s.Count; $i++) { Start-Sleep -Milliseconds 250; $s = @(PpSheets) }
  Start-Sleep -Milliseconds 600
  $r = if ($s.Count) { Rect $s[0] } else { $null }; $wa = [Windows.Forms.Screen]::PrimaryScreen.WorkingArea
  if ($r) { $x = [math]::Min($x, $wa.Right - ($r.R - $r.L)); $y = [math]::Min($y, $wa.Bottom - 4 - ($r.B - $r.T)) }
  Check "$($what): the sheet's top left is at the point" ($s.Count -eq 1 -and [math]::Abs($r.L - $x) -le $near -and [math]::Abs($r.T - $y) -le $near) "wanted $x,$y; sheets: $($s.Count)$(if ($r) { "; '$([W]::Title($s[0]))' of $([W]::ProcOf($s[0])) at $($r.L),$($r.T) size $($r.R - $r.L)x$($r.B - $r.T)" }); pointer $([Windows.Forms.Cursor]::Position.X),$([Windows.Forms.Cursor]::Position.Y)"
  if (-not $Keep) { PpClose }
}
function PpSel($p) { [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 400 }
function PpBoth() { PpSel $pa; [G]::KeyDown(0x11); [G]::Click($pb[0], $pb[1]); [G]::KeyUp(0x11); Start-Sleep -Milliseconds 300 }
function PpRow($m) { $row = MenuPoint $m '^P&?roperties'; [G]::Click($row[0], $row[1]) }

Case 'setup'
CloseWindows
$a = DeskFile 'pp a.txt'; $b = DeskFile 'pp b.txt'
PfStart
Pf settings set featureTips false | Out-Null
ClearFences | Out-Null
Pf fence create --title PP --rect '300,150,400,220' | Out-Null
Start-Sleep -Seconds 2
Pf item move $a $b --to PP | Out-Null
Pf fence set PP sort name | Out-Null
Start-Sleep -Seconds 2
$pa = ItemPt 'PP' 'pp a'; $pb = ItemPt 'PP' 'pp b'
$binFence = ItemFence 'Recycle Bin'
$pr = if ($binFence) { Pf fence set $binFence sort name | Out-Null; Start-Sleep -Milliseconds 800; ItemPt $binFence 'Recycle Bin' } else { $null }
Check 'the two files are in the fence PP' ($pa -and $pb) "pp a at $($pa -join ','), pp b at $($pb -join ','); the Recycle Bin in '$binFence' at $($pr -join ',')"

if ($Part -match 'A') {
  Case 'A Alt+Enter and Alt+double-click'
  PpSel $pa; Chord 0x12 0x0D; PpAt 'A Alt+Enter, one file, the pointer on its icon' $pa[0] $pa[1]
  PpSel $pa; [G]::MoveTo(700, 300); Start-Sleep -Milliseconds 200; Chord 0x12 0x0D; PpAt 'A Alt+Enter, one file, the pointer moved to 700,300' 700 300
  PpBoth; [G]::MoveTo(700, 300); Start-Sleep -Milliseconds 200; Chord 0x12 0x0D; PpAt 'A Alt+Enter, two files, the pointer at 700,300' 700 300
  [G]::KeyDown(0x12); DoubleClick $pa[0] $pa[1]; [G]::KeyUp(0x12); PpAt 'A Alt+double-click on an icon' $pa[0] $pa[1]
  PpSel $pa; [G]::MoveTo(1400, 800); Start-Sleep -Milliseconds 200; Chord 0x12 0x0D; PpAt 'A Alt+Enter, the pointer low right at 1400,800, where the sheet does not fit' 1400 800
  if ($pr) { PpSel $pr; Chord 0x12 0x0D; PpAt 'A Alt+Enter, the Recycle Bin, the pointer on its icon' $pr[0] $pr[1] }
}

if ($Part -match 'M') {
  Case 'M 属性 in the icon menu'
  [G]::RClick($pa[0], $pa[1]); $m = MenuWin 8; Start-Sleep -Milliseconds 400; PpRow $m; PpAt 'M the menu row, one file, the menu opened by a right-click on its icon' $pa[0] $pa[1]
  PpBoth; [G]::RClick($pb[0], $pb[1]); $m = MenuWin 8; Start-Sleep -Milliseconds 400; PpRow $m; PpAt 'M the menu row, two files, the menu opened by a right-click on the second' $pb[0] $pb[1]
  if ($pr) { [G]::RClick($pr[0], $pr[1]); $m = MenuWin 8; Start-Sleep -Milliseconds 400; PpRow $m; PpAt 'M the menu row, the Recycle Bin' $pr[0] $pr[1] }
  # The menu by the keyboard opens at the lower left corner of the selected icon's cell, and the sheet comes up there, also
  # when the menu had no room below it (Windows 11's look is taller) and stood beside the icon.
  PpSel $pa; [G]::MoveTo(900, 600); Start-Sleep -Milliseconds 200; Chord 0x10 0x79; $m = MenuWin 8; Start-Sleep -Milliseconds 400; PpRow $m
  PpAt 'M the menu row, the menu opened by Shift+F10 (the point is the lower left corner of the icon''s cell, to 6 pixels)' ($pa[0] - 40) ($pa[1] + 60) -near 6
}

if ($Part -match 'P') {
  Case 'P 属性 in the menu of a Peek search row'
  [G]::Click(900, 800); Start-Sleep -Milliseconds 400
  PeekKey; Start-Sleep -Milliseconds 800
  [G]::Type('pp a'); Start-Sleep -Milliseconds 1600
  $box = [G]::FindWindowW('PecoFence.PeekSearch', [NullString]::Value); $br = Rect $box
  # The first row of the first group: under the 56 px box, the 38 px type tabs, the 4 px gap and the group heading.
  $row = @(($br.L + 200), ($br.T + 144))
  [G]::RClick($row[0], $row[1]); Start-Sleep -Milliseconds 900; $m = MenuWin 3
  Check 'P the row''s menu is open' ($m -ne [IntPtr]::Zero) "search box '$([M]::BoxText())' at $($br.L),$($br.T); menu rows: $(MenuTexts $m)"
  PpRow $m; PpAt 'P the menu row of a Peek search result, the menu opened by a right-click on the row' $row[0] $row[1]
  for ($i = 0; $i -lt 3 -and @([W]::Tops('PecoFence.PeekDimmer')).Count; $i++) { [G]::Press(0x1B); Start-Sleep -Milliseconds 400 }
}

if ($Part -match 'S') {
  Case 'S a second ask for a sheet that is open'
  PpSel $pa; Chord 0x12 0x0D; PpAt 'S the first ask' $pa[0] $pa[1] -Keep:$true
  [G]::MoveTo(1200, 600); PpSel $pa; [G]::MoveTo(900, 500); Start-Sleep -Milliseconds 200; Chord 0x12 0x0D; Start-Sleep -Milliseconds 3500
  $s = @(PpSheets); $r = if ($s.Count) { Rect $s[0] } else { $null }
  Check 'S the second ask, the pointer at 900,500: one sheet, where it was, in front' ($s.Count -eq 1 -and [math]::Abs($r.L - $pa[0]) -le 3 -and [math]::Abs($r.T - $pa[1]) -le 3 -and [L]::GetForegroundWindow() -eq $s[0]) "sheets: $($s.Count)$(if ($r) { " at $($r.L),$($r.T)" }); in front: $(Fg)"
  PpClose
}

Case 'cleanup'
PfQuit
Get-ChildItem -LiteralPath $PfDesk -Force | Where-Object { $_.Name -like 'pp *' } | Remove-Item -Force -ErrorAction SilentlyContinue
Check 'no sheet and no helper process is left' (-not @(PpSheets).Count -and -not (Get-Process pecofence-shell -ErrorAction SilentlyContinue)) ''
