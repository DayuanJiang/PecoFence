# PR #257 (issue #184): after an icon's name box closes, the keyboard is with the fence again.
# In 0.5.1 Enter or Esc in the box left the keyboard with no fence: a second F2 did nothing
# until the fence was clicked, and with Windows' single-click open the next icon the pointer
# rested on was not selected.
# Every way a name box ends, in every kind of fence that holds files:
#   ends:   Enter (the new name is taken), Esc, a click on the empty desktop, a click in
#           another fence, another program coming to the front (Alt+Tab to Notepad)
#   fences: an ordinary fence, the desktop fence arranged like the desktop, a folder fence, a tab
# After Enter and Esc the fence has the keyboard (it is the foreground window) and F2 opens the
# box again; after a click elsewhere or Alt+Tab the keyboard stays where the user went (the
# desktop, the other fence, Notepad), and
# resting on an icon behind the other program selects nothing.
# A Notepad window stays open beside the fences the whole time, as some program's window is on
# a real desktop: when the name box goes, Windows gives the keyboard to the next window, and
# with no other window open that is always the fence.
#   run.sh --var Click=double tests/pr257-rename-focus.ps1   a click selects, F2 (about 3 minutes)
#   run.sh --var Click=single tests/pr257-rename-focus.ps1   Explorer's single-click open: resting
#                                                            on the icon selects it, F2
trap { PfTrap $_; continue }
if (-not $Click) { $Click = 'double' }
$Single = $Click -eq 'single'

function Rest257($x, $y) { $c = [Windows.Forms.Cursor]::Position; Glide $c.X $c.Y $x $y 10 20; Start-Sleep -Milliseconds 1500 }
# The window of a fence (by title or tab title) from the next dump line.
function Win257($title) { return (DumpOf $title 3) }
function Focused257($title) { $w = Win257 $title; if ($w -and $w.raw -match ' focused=Some\("((?:[^"\\]|\\.)*)"\)') { return $Matches[1] }; return '' }
function HasKeyboard257($title) { $w = Win257 $title; return ($w -and [L]::GetForegroundWindow() -eq $w.hwnd) }
# The middle of an icon. The kit's ItemPt, or for a tab (whose `fence get` has no window
# rectangle) the same sum from the window in the dump: icons by name, 80 px cells under the
# 36 px title row.
function Pt257($fence, $name) {
  $p = ItemPt $fence $name
  if ($p) { return $p }
  $w = Win257 $fence
  $order = @(NameOrder @(@(PfJson item list --fence $fence) | Where-Object { $_ -and $_.name }) | ForEach-Object { $_.name })
  $i = [array]::IndexOf($order, $name)
  if (-not $w -or $i -lt 0) { return $null }
  $cols = [math]::Max(1, [math]::Floor(($w.r - $w.l) / 80)); $pitch = ($w.r - $w.l) / $cols
  return @([int]($w.l + ($i % $cols) * $pitch + $pitch / 2), [int]($w.t + 36 + 8 + [math]::Floor($i / $cols) * 96 + 32))
}
# Selects the icon the way the mode does and presses F2; the name box's window or zero.
function Begin257($fence, $name) {
  $p = Pt257 $fence $name
  if (-not $p) { return [IntPtr]::Zero }
  if ($Single) { Rest257 $p[0] $p[1] } else { [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 700 }
  [G]::Press(0x71)
  $ren = WaitWin 'PecoFence.Rename' 3
  Start-Sleep -Milliseconds 300
  return $ren
}
function CloseBox257() { if ([G]::FindWindowW('PecoFence.Rename', [NullString]::Value) -ne [IntPtr]::Zero) { [G]::Press(0x1B); WaitGoneWin 'PecoFence.Rename' 3 | Out-Null; Start-Sleep -Milliseconds 300 } }

# One fence: $fence is what the CLI calls it, $title its window's title, $dir the folder of its
# files, $a and $b two files in it (names without .txt), $other another fence's title.
function Kind257($kind, $fence, $title, $dir, $a, $b, $other) {
  trap { PfTrap $_; continue }
  Case "$kind, $Click-click mode"
  # ---- Enter
  DeskClick | Out-Null
  $ren = Begin257 $fence $a
  [G]::Type("$a-enter"); Start-Sleep -Milliseconds 200; [G]::Press(0x0D); Start-Sleep -Milliseconds 1500
  $took = Test-Path "$dir\$a-enter.txt"
  $kb = HasKeyboard257 $title; $fg = Fg
  Check "$($kind): Enter takes the name" ($ren -ne [IntPtr]::Zero -and $took) "name box=$ren renamed=$took"
  Check "$($kind): after Enter the fence has the keyboard" $kb "foreground=$fg"
  [G]::Press(0x71); $again = WaitWin 'PecoFence.Rename' 3
  Check "$($kind): after Enter F2 opens the name box again" ($again -ne [IntPtr]::Zero) "name box=$again foreground=$fg focused=$(Focused257 $title)"
  CloseBox257
  if ($took) { $a = "$a-enter" }
  if ($Single) {
    # The next icon the pointer rests on is selected, and F2 renames that one.
    $ren = Begin257 $fence $b
    [G]::Type("$b-next"); Start-Sleep -Milliseconds 200; [G]::Press(0x0D); Start-Sleep -Milliseconds 1500
    $took = Test-Path "$dir\$b-next.txt"
    Check "$($kind): after Enter, resting on another icon and F2 renames that one" ($ren -ne [IntPtr]::Zero -and $took) "name box=$ren renamed=$took foreground=$(Fg)"
    CloseBox257
    if ($took) { $b = "$b-next" }
  }
  # ---- Esc
  DeskClick | Out-Null
  $ren = Begin257 $fence $a
  [G]::Type('never'); Start-Sleep -Milliseconds 200; [G]::Press(0x1B); Start-Sleep -Milliseconds 1200
  $kb = HasKeyboard257 $title; $fg = Fg
  Check "$($kind): Esc keeps the old name" ($ren -ne [IntPtr]::Zero -and (Test-Path "$dir\$a.txt") -and -not (Test-Path "$dir\never.txt")) "name box=$ren"
  Check "$($kind): after Esc the fence has the keyboard" $kb "foreground=$fg"
  [G]::Press(0x71); $again = WaitWin 'PecoFence.Rename' 3
  Check "$($kind): after Esc F2 opens the name box again" ($again -ne [IntPtr]::Zero) "name box=$again foreground=$fg focused=$(Focused257 $title)"
  CloseBox257
  # ---- a click on the empty desktop
  DeskClick | Out-Null
  $ren = Begin257 $fence $a
  [G]::Type("$a-click"); Start-Sleep -Milliseconds 200
  DeskClick | Out-Null; Start-Sleep -Milliseconds 1200
  $took = Test-Path "$dir\$a-click.txt"; $fg = Fg
  $gone = [G]::FindWindowW('PecoFence.Rename', [NullString]::Value) -eq [IntPtr]::Zero
  Check "$($kind): a click on the desktop closes the box and takes the name" ($ren -ne [IntPtr]::Zero -and $gone -and $took) "name box=$ren gone=$gone renamed=$took"
  Check "$($kind): after that click the desktop keeps the keyboard" ($fg -match '^(Progman|WorkerW)') "foreground=$fg"
  CloseBox257
  if ($took) { $a = "$a-click" }
  # ---- a click in another fence (its empty part)
  DeskClick | Out-Null
  $ren = Begin257 $fence $a
  [G]::Type("$a-other"); Start-Sleep -Milliseconds 200
  $o = (FenceGet $other).windowRect
  [G]::Click($o.x + $o.w - 40, $o.y + $o.h - 30); Start-Sleep -Milliseconds 1200
  $took = Test-Path "$dir\$a-other.txt"; $fg = Fg; $kb = HasKeyboard257 $other
  Check "$($kind): a click in another fence closes the box and takes the name" ($ren -ne [IntPtr]::Zero -and $took) "name box=$ren renamed=$took"
  Check "$($kind): after that click the other fence keeps the keyboard" $kb "foreground=$fg"
  CloseBox257
  if ($took) { $a = "$a-other" }
  # ---- another program comes to the front
  DeskClick | Out-Null
  $ren = Begin257 $fence $a
  [G]::Type("$a-prog"); Start-Sleep -Milliseconds 200
  Chord 0x12 0x09; Start-Sleep -Milliseconds 1500
  $fg1 = Fg
  $gone = [G]::FindWindowW('PecoFence.Rename', [NullString]::Value) -eq [IntPtr]::Zero
  Check "$($kind): Alt+Tab to Notepad closes the box" ($ren -ne [IntPtr]::Zero -and $gone) "name box=$ren gone=$gone"
  Check "$($kind): Notepad keeps the keyboard" ($fg1 -match 'Notepad') "foreground=$fg1"
  if (Test-Path "$dir\$a-prog.txt") { $a = "$a-prog" }
  # Resting on the other icon behind Notepad selects nothing and takes nothing: the icon looks
  # the same before and after (a selected icon keeps its plate when the pointer has gone).
  $q = Pt257 $fence $b
  ParkMouse | Out-Null; Start-Sleep -Milliseconds 700
  $c0 = [Px]::Grab($q[0] - 32, $q[1] - 32, 64, 64)
  Rest257 $q[0] $q[1]
  $fg2 = Fg
  ParkMouse | Out-Null; Start-Sleep -Milliseconds 700
  $c1 = [Px]::Grab($q[0] - 32, $q[1] - 32, 64, 64)
  $diff = [math]::Round([Px]::Diff($c0, $c1, 0, 63, 0, 63), 2)
  $c0.Dispose(); $c1.Dispose()
  Check "$($kind): resting on an icon while Notepad is in front selects nothing and leaves the keyboard with Notepad" ($fg2 -match 'Notepad' -and $diff -lt 1.0) "foreground=$fg2, the icon's pixels changed by $diff"
}

Case 'setup'
CloseWindows
[Th]::SetSingleClick($Single)
$Dir = 'C:\pf\ren257'
Remove-Item $Dir -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $Dir | Out-Null
foreach ($n in 'fa', 'fb') { Set-Content -LiteralPath "$Dir\$n.txt" -Value $n -Encoding ASCII }
$made = @()
foreach ($n in 'pa', 'pb', 'da', 'db', 'ta', 'tb') { $made += DeskFile "$n.txt" }
PfFresh (DumpScript)
Start-Sleep -Seconds 4
ClearFences | Out-Null
Start-Process notepad.exe; Start-Sleep -Seconds 2
$np = Get-Process notepad -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne [IntPtr]::Zero } | Select-Object -First 1
if ($np) { [L]::MoveWindow($np.MainWindowHandle, 1080, 600, 480, 240, $true) | Out-Null; Start-Sleep -Milliseconds 500 }
Pf fence create --title Alpha --rect '300,120,300,200' | Out-Null
Pf fence create --title TabA --rect '640,120,300,200' | Out-Null
Pf fence create --title TabB --rect '980,120,300,200' | Out-Null
Pf fence create --portal $Dir --title Folder257 --rect '300,360,300,200' | Out-Null
Start-Sleep -Seconds 2
Pf fence merge TabB --into TabA | Out-Null; Start-Sleep -Seconds 1
FenceIds
$tabWin = Win257 'TabA'
$tab = if ($tabWin -and $tabWin.active -and $IdTitle[$tabWin.active]) { $IdTitle[$tabWin.active] } else { 'TabA' }
Pf item move "$PfDesk\pa.txt" "$PfDesk\pb.txt" --to Alpha | Out-Null
Pf item move "$PfDesk\ta.txt" "$PfDesk\tb.txt" --to $tab | Out-Null
Pf fence set Folder257 sort name | Out-Null
Start-Sleep -Seconds 2
$inbox = FenceGet 'inbox'
Check 'the fences hold their files; the desktop fence is arranged like the desktop' ((ItemFence 'pa.txt') -eq 'Alpha' -and (ItemFence 'ta.txt') -eq $tab -and (ItemFence 'da.txt') -eq $inbox.title -and $inbox.desktopLayout) "pa=$(ItemFence 'pa.txt') ta=$(ItemFence 'ta.txt') (tab on show: $tab) da=$(ItemFence 'da.txt') desktopLayout=$($inbox.desktopLayout)"

Kind257 'an ordinary fence' 'Alpha' 'Alpha' $PfDesk 'pa' 'pb' 'Folder257'
Kind257 'the desktop fence' 'inbox' $inbox.title $PfDesk 'da' 'db' 'Folder257'
Kind257 'a folder fence' 'Folder257' 'Folder257' $Dir 'fa' 'fb' 'Alpha'
Kind257 'a tab' $tab $tab $PfDesk 'ta' 'tb' 'Folder257'

Case 'cleanup'
CloseWindows
[Th]::SetSingleClick($false)
PfQuit
Get-ChildItem $PfDesk -Filter '*.txt' | Where-Object { $_.Name -match '^(pa|pb|da|db|ta|tb)' } | Remove-Item -Force -ErrorAction SilentlyContinue
Remove-Item $Dir -Recurse -Force -ErrorAction SilentlyContinue
