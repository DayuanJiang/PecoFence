# 插件的轻量层, the boxes a fence types in itself (the setting tools.ownEditor), the rest after
# plugin-editor.ps1: a box of several lines (line breaks, a tab, Up and Down by the drawn lines,
# Home and End on a wrapped line, scrolling, the wheel, Ctrl+Enter and Esc), a number box (no
# letters, the arrows' step, no input method), the clipboard and its limits, undo and redo,
# word stops, whole characters (a mark on a letter, an emoji sequence), the pointer (double
# click, a third press, Shift, a drag that scrolls, the I-beam, the menu, a button that stands
# in the box's corner), the caret as wide as Windows' text cursor, a view that moves
# or drops the box's row, a press in a fence that takes no keyboard, and the cases that take
# today's popup (a screen reader, the text cursor indicator, a date without an id, a Peek).
# With the kit's test
# plugin assets/plugin-editor/edit.
#   run.sh --bin target/wintest-bin-debug tests/plugin-editor-keys.ps1
$Assets = 'C:\pf\kit\assets\plugin-editor'
$script:BoxFence = 'Edit'
. C:\pf\kit\editbox.ps1
$LF = [string][char]10
function Txt() { return ((Box) -split ' ')[1] }
function Sel() { return ((Box) -split ' ')[2] }
function CaretY([string]$box) { return [int]((($box -split ' ')[4] -split ',')[1]) }
function Put([string]$t) { Set-Clipboard -Value $t; Start-Sleep -Milliseconds 200; Chord 0x11 0x56; Start-Sleep -Milliseconds 300 }
# The Reset button is the view's last row.
function Reset() {
  $last = [int]((@(CellRects (DumpOf 'Edit' 5)) | Measure-Object -Property i -Maximum).Maximum / 100)
  ClickAt (Hit $last); WaitEv 'event: click reset \|' 5 | Out-Null; Start-Sleep -Milliseconds 300
}
function Popups() { return @([W]::Tops('PecoFence.Rename')).Count }

Case 'setup'
CloseWindows
Start-Process notepad
$np = WaitWin 'Notepad' 10
[L]::MoveWindow($np, 700, 400, 500, 300, $true) | Out-Null
PfPlacePlugin "$Assets\edit" 'edit'
PfStart -Lang en -Script (DumpScript 400 60 3000) -LogLevel 'pecofence=debug'
Pf settings set tools.enabled true | Out-Null
Pf settings set theme light | Out-Null
Pf settings set tools.ownEditor true | Out-Null
ClearFences | Out-Null
$script:F = PfPluginFence 'Edit' '60,20,460,520' 'edit'
Check 'the test plugin runs and its view shows' (WaitEv 'event: - \| i=0 t=0 c=0 s=0 end' 15) (Ev $script:F)
ParkMouse; Start-Sleep -Seconds 1

Case 'a box of several lines'
ClickAt (Hit 2)
$b = Box
Check 'it opens on the fence with the caret at its end and nothing selected' ($b -like '2 - 0..0 - *' -and (Popups) -eq 0 -and [Bx]::FgClass() -eq 'PecoFence.Fence') "box '$b'; popups $(Popups); in front $([Bx]::FgClass())"
Keys 'ab'; [G]::Press(0x0D); Keys 'cd'; [G]::Press(0x09); Keys 'e'
Check 'Enter puts in a line break and Tab a tab, and the plugin hears each change' ((Txt) -eq '61,62,a,63,64,9,65' -and (WaitEv ' i=7 ')) "box '$(Box)'; $(Ev $script:F)"
Chord 0x11 0x41; Put ("abcdef" + $LF + "ab" + $LF + "abcdef")
$s0 = Sel
[G]::Press(0x26); $u1 = Sel; [G]::Press(0x26); $u2 = Sel; [G]::Press(0x28); [G]::Press(0x28); $d = Sel
Check 'Up and Down go by the lines and keep the place across a shorter line' ($s0 -eq '16..16' -and $u1 -eq '9..9' -and $u2 -eq '6..6' -and $d -eq '16..16') "after the paste $s0; Up $u1; Up $u2; Down Down $d"
[G]::Press(0x24); $h = Sel; [G]::Press(0x23); $e = Sel
With @(0x11) 0x24; $ch = Sel; With @(0x11) 0x23; $ce = Sel; With @(0x10) 0x26; $su = Sel
Check 'Home and End stay on the line, with Ctrl they go to the ends of the text, Shift+Up selects' ($h -eq '10..10' -and $e -eq '16..16' -and $ch -eq '0..0' -and $ce -eq '16..16' -and $su -eq '9..16') "Home $h; End $e; Ctrl+Home $ch; Ctrl+End $ce; Shift+Up $su"
Chord 0x11 0x41; Put (('word ' * 40).Trim())
With @(0x11) 0x24; $top = Box
[G]::Press(0x23); $e1 = Box; [G]::Press(0x23); $e2 = Box
[G]::Press(0x28); [G]::Press(0x24); $h2 = Box
$at = [int]((($e1 -split ' ')[2] -split '\.\.')[0])
Check 'End on a wrapped line goes to that line''s end and stays; Home on the next line is the same place, drawn a line lower' ($at -gt 10 -and $at -lt 199 -and ($e1 -split ' ')[2] -eq ($e2 -split ' ')[2] -and (CaretY $e1) -eq (CaretY $top) -and ($h2 -split ' ')[2] -eq ($e1 -split ' ')[2] -and (CaretY $h2) -gt (CaretY $e1)) "top '$(($top -split ' ')[2..4])'; End '$(($e1 -split ' ')[2..4])'; End again '$(($e2 -split ' ')[2..4])'; Down, Home '$(($h2 -split ' ')[2..4])'"
With @(0x11) 0x23; $end = Box; $m = BoxMore
$field = Hit 2; $w = DumpOf 'Edit' 5
$bottom = [int]($w.t + [double](DumpVal $w 'content_y') + $field.b)
$cy = CaretY $end; $ch2 = [int]((($end -split ' ')[4] -split ',')[2])
Check 'more lines than the box shows: the text moves up and the caret stays inside the box' ([double](($m -split ' ')[0] -split ',')[1] -gt 0 -and ($cy + $ch2) -le $bottom + 1) "scroll $m; caret $(($end -split ' ')[4]); the box's bottom $bottom"
[G]::Press(0x21); [G]::Press(0x21); [G]::Press(0x21); $pu = Box; $m2 = BoxMore
Check 'Page Up goes back to the first line and the text moves down again' ((CaretY $pu) -eq (CaretY $top) -and ($m2 -split ' ')[0] -eq '0,0') "caret '$(($pu -split ' ')[2..4])'; scroll $m2"
$p = At $field 0.5 0.5; [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 300
[Bx]::Wheel(-1); Start-Sleep -Milliseconds 500; $w1 = BoxMore
[Bx]::Wheel(1); Start-Sleep -Milliseconds 500; $w2 = BoxMore
Check 'the wheel over the box scrolls its lines' ([double](($w1 -split ' ')[0] -split ',')[1] -gt 0 -and ($w2 -split ' ')[0] -eq '0,0') "a notch down $w1; a notch up $w2"
ParkMouse
Chord 0x11 0x41; Keys 'xy'; With @(0x11) 0x0D
Check 'Ctrl+Enter closes the box: the plugin hears change, then submit' ((WaitEv 'event: change t=78,79 then submit t \|') -and (Box) -eq 'closed' -and (Field 's') -eq '1') "box '$(Box)'; $(Ev $script:F)"
ClickAt (Hit 2); Keys 'z'; [G]::Press(0x1B)
Check 'Esc closes a box of several lines with its text: change' ((WaitEv 'event: change t=78,79,7a \|') -and (Box) -eq 'closed') "box '$(Box)'; $(Ev $script:F)"

Case 'a number box'
Reset
ClickAt (Hit 3); $b = Box
Keys 'a2b'
Check 'it opens with its text selected and takes no letters' ($b -like '3 31 0..1 - *' -and (Txt) -eq '32') "box '$b'; after a, 2, b '$(Box)'"
[G]::Press(0x26); $n1 = Txt; $s1 = Sel; [G]::Press(0x26); $n2 = Txt; [G]::Press(0x26); $n3 = Txt; [G]::Press(0x28); $n4 = Txt
Check 'the arrows step the value and stop at its greatest, the caret after the value as in today''s box' ($n1 -eq '32,2e,35' -and $s1 -eq '3..3' -and $n2 -eq '33' -and $n3 -eq '33' -and $n4 -eq '32,2e,35') "Up $n1, selection $s1; Up $n2; Up $n3; Down $n4"
[G]::Press(0x0D)
Check 'Enter closes it: the plugin hears the text, its number and that it is valid' ((WaitEv 'event: text n=32,2e,35 as 2\.5 valid=true \|') -and (Box) -eq 'closed') "box '$(Box)'; $(Ev $script:F)"

Case 'the clipboard'
Reset
ClickAt (Hit 1); Keys 'abcdef'; With @(0x10) 0x24
Set-Clipboard -Value 'before'; Chord 0x11 0x43; Start-Sleep -Milliseconds 300; $c1 = Get-Clipboard
[G]::Press(0x23); Set-Clipboard -Value 'keep'; Chord 0x11 0x43; Start-Sleep -Milliseconds 300; $c2 = Get-Clipboard
Check 'Ctrl+C copies the selection, and nothing without one' ($c1 -eq 'abcdef' -and $c2 -eq 'keep') "with a selection '$c1'; without '$c2'"
With @(0x10) 0x24; Chord 0x11 0x58; Start-Sleep -Milliseconds 300; $cut = Txt; $c3 = Get-Clipboard
Chord 0x11 0x56; $back = Txt
Check 'Ctrl+X cuts and Ctrl+V pastes' ($cut -eq '-' -and $c3 -eq 'abcdef' -and $back -eq '61,62,63,64,65,66') "after the cut '$cut', clipboard '$c3'; after the paste '$back'"
Chord 0x11 0x41; Put ("ab" + [char]9 + "cd" + [char]13 + [char]10 + "ef")
Check 'a paste into a one-line box ends at the first line break and keeps a tab' ((Txt) -eq '61,62,9,63,64') "box '$(Box)'"
Chord 0x11 0x41; With @(0x11) 0x2D; [G]::Press(0x23); With @(0x10) 0x2D; $two = Txt
With @(0x10) 0x24; With @(0x10) 0x2E; Start-Sleep -Milliseconds 300; $gone = Txt; $c4 = Get-Clipboard
Check 'Ctrl+Insert, Shift+Insert and Shift+Delete do the same' ($two -eq '61,62,9,63,64,61,62,9,63,64' -and $gone -eq '-' -and "$c4".Length -eq 10) "after copy and paste '$two'; after the cut '$gone', clipboard of $("$c4".Length) characters"
Put ('a' * 5000)
Check 'a paste is cut at the most the box takes' (@((Txt) -split ',').Count -eq 4096) "$(@((Txt) -split ',').Count) units"
ClickAt (Hit 2); Chord 0x11 0x41; Put ("ab" + [char]13 + [char]10 + "cd")
Check 'a box of several lines takes the line break as one line feed' ((Txt) -eq '61,62,a,63,64') "box '$(Box)'"
[G]::Press(0x1B); Start-Sleep -Milliseconds 400

Case 'undo and redo'
Reset
ClickAt (Hit 1); Keys 'ab'; Put 'XYZ'; Keys 'c'
$t0 = Txt
Chord 0x11 0x5A; $z1 = Txt; Chord 0x11 0x5A; $z2 = Txt; Chord 0x11 0x5A; $z3 = Txt; Chord 0x11 0x5A; $z4 = Txt
Chord 0x11 0x59; $y1 = Txt; With @(0x11, 0x10) 0x5A; $y2 = Txt
Check 'Ctrl+Z goes back step by step (a run of typing is one step, a paste one), Ctrl+Y and Ctrl+Shift+Z forward' ($t0 -eq '61,62,58,59,5a,63' -and $z1 -eq '61,62,58,59,5a' -and $z2 -eq '61,62' -and $z3 -eq '-' -and $z4 -eq '-' -and $y1 -eq '61,62' -and $y2 -eq '61,62,58,59,5a') "typed '$t0'; undo '$z1' '$z2' '$z3' '$z4'; redo '$y1' '$y2'"
Keys 'q'; Chord 0x11 0x59
Check 'a new change drops what was undone' ((Txt) -eq '61,62,58,59,5a,71') "box '$(Box)'; steps $(BoxMore)"

Case 'words and whole characters'
Reset
ClickAt (Hit 1); Put 'aa bb cc'; [G]::Press(0x24)
With @(0x11) 0x27; $r1 = Sel; With @(0x11) 0x27; $r2 = Sel; With @(0x11) 0x27; $r3 = Sel; With @(0x11) 0x25; $l1 = Sel
Check 'Ctrl+Right and Ctrl+Left stop at the starts of the words' ($r1 -eq '3..3' -and $r2 -eq '6..6' -and $r3 -eq '8..8' -and $l1 -eq '6..6') "Ctrl+Right $r1 $r2 $r3; Ctrl+Left $l1"
[G]::Press(0x24); With @(0x11) 0x27; With @(0x11) 0x2E; $d = Txt
[G]::Press(0x23); With @(0x11) 0x08; $k = Txt
Check 'Ctrl+Delete takes the next word with its blank, Ctrl+Backspace goes back to the word''s start' ($d -eq '61,61,20,63,63' -and $k -eq '61,61,20') "Ctrl+Delete '$d'; Ctrl+Backspace '$k'"
ClickAt (Hit 2); Put 'aa bb'; With @(0x11) 0x08
Check 'Ctrl+Backspace in a box of several lines does nothing, as in today''s box' ((Txt) -eq '61,61,20,62,62') "box '$(Box)'"
[G]::Press(0x1B); Start-Sleep -Milliseconds 400
Reset
$family = [char]::ConvertFromUtf32(0x1F468) + [char]0x200D + [char]::ConvertFromUtf32(0x1F469) + [char]0x200D + [char]::ConvertFromUtf32(0x1F467)
ClickAt (Hit 1); Put ('e' + [char]0x301 + $family + 'x')
$all = Sel
$stops = @(); foreach ($i in 1..3) { [G]::Press(0x25); $stops += (Sel) }
Check 'Left goes by whole characters: a letter with its mark, an emoji sequence' ($all -eq '11..11' -and ($stops -join ' ') -eq '10..10 2..2 0..0') "the end $all; Left three times: $($stops -join ' ')"
Shot 'clusters'
[G]::Press(0x27); [G]::Press(0x08); $bs = Txt
[G]::Press(0x2E); $del = Txt
Check 'Backspace takes a mark off its letter alone, Delete takes a whole emoji sequence' ($bs -like '65,d83d,dc68,200d,*' -and $del -eq '65,78') "after Right, Backspace '$bs'; after Delete '$del'"

Case 'the pointer'
Reset
ClickAt (Hit 1); Put 'abcdef gh'
$row = Hit 1
$p = At $row 0.06 0.5; [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 700
[Bx]::Twice(); $two = Sel
Start-Sleep -Milliseconds 700
[Bx]::Thrice(); $three = Sel
Check 'a double click takes the word without the blank after it, a third press the whole line' ($two -eq '0..6' -and $three -eq '0..9') "double click $two; third press $three"
Start-Sleep -Milliseconds 700
$a = At $row 0.012 0.5; $z = At $row 0.5 0.5
[G]::Click($a[0], $a[1]); Start-Sleep -Milliseconds 700; $c0 = Sel
[G]::KeyDown(0x10); [G]::Click($z[0], $z[1]); [G]::KeyUp(0x10); $sh = Sel
Check 'a press puts the caret there, Shift and a press select up to there' ($c0 -eq '0..0' -and $sh -eq '0..9') "press $c0; Shift and press $sh"
Start-Sleep -Milliseconds 700
[G]::MoveTo($z[0], $z[1]); Start-Sleep -Milliseconds 200; [Bx]::Button($true)
foreach ($i in 1..8) { [G]::MoveTo($z[0] - $i * [int](($z[0] - $a[0]) / 8), $a[1]); Start-Sleep -Milliseconds 60 }
[Bx]::Button($false); $dr = Sel
Check 'a drag selects' ($dr -eq '0..9') "drag from the end to the start: $dr"
Chord 0x11 0x41; Put ('abcdefghij' * 12); [G]::Press(0x24)
# (The plugin's first row grew with the text it heard: the box stands lower now.)
Start-Sleep -Milliseconds 800
$row = Hit 1; $z = At $row 0.5 0.5
$w = DumpOf 'Edit' 5
[G]::MoveTo($z[0], $z[1]); Start-Sleep -Milliseconds 200; [Bx]::Button($true)
[G]::MoveTo([int]$w.r + 60, $z[1]); Start-Sleep -Milliseconds 2500
$far = Sel; $m = BoxMore
[Bx]::Button($false); Start-Sleep -Milliseconds 300
$to = [int](($far -split '\.\.')[1])
Check 'held past the box''s edge the drag goes on selecting and the line scrolls' ($to -gt 90 -and [double](($m -split ' ')[0] -split ',')[0] -gt 0) "selection $far; scroll $m"
[G]::MoveTo($z[0], $z[1]); [G]::MoveTo($z[0] + 2, $z[1]); Start-Sleep -Milliseconds 500; $beam = [Bx]::IBeam()
ParkMouse; Start-Sleep -Milliseconds 500; $arrow = [Bx]::IBeam()
Check 'the pointer is the I-beam over the open box''s text' ($beam -and -not $arrow) "over the text $beam; beside the fence $arrow"
[G]::Press(0x23); Set-Clipboard -Value 'none'
[G]::RClick($z[0], $z[1]); $menu = WaitWin '#32768' 4
[G]::Press(0x26); [G]::Press(0x0D); Start-Sleep -Milliseconds 600; $allsel = Box
Check 'the right button opens the box''s menu, the box stays open, and 全选 selects the whole text' ($menu -ne [IntPtr]::Zero -and $allsel -like '1 * 0..120 *') "menu $menu; box '$(($allsel -split ' ')[0, 2])'"
With @(0x10) 0x79; $menu2 = WaitWin '#32768' 4
[G]::Press(0x28); [G]::Press(0x28); [G]::Press(0x28); [G]::Press(0x0D); Start-Sleep -Milliseconds 600
Check 'Shift+F10 opens it at the caret, and 复制 copies the selection' ($menu2 -ne [IntPtr]::Zero -and "$(Get-Clipboard)".Length -eq 120 -and (Box) -ne 'closed') "menu $menu2; clipboard of $("$(Get-Clipboard)".Length) characters; box '$(((Box) -split ' ')[0, 2])'"
[G]::Press(0x5D); $menu3 = WaitWin '#32768' 4
[G]::Press(0x1B); Start-Sleep -Milliseconds 500
Check 'the menu key opens it too, and Esc closes the menu alone' ($menu3 -ne [IntPtr]::Zero -and (Box) -ne 'closed') "menu $menu3; box '$(((Box) -split ' ')[0, 2])'"
[G]::Press(0x1B); Start-Sleep -Milliseconds 400

Case 'a button in the box''s corner'
Reset
ClickAt (Hit 6) 0.3; Keys 'cc'
$t0 = [int](Field 't')
ClickAt (Hit 7)
Check 'a press on a button that stands in the open box''s corner is the button''s: the box closes with its text, then the button acts' ((WaitEv 'event: click clear \|') -and (Box) -eq 'closed' -and [int](Field 't') -eq $t0 + 1) "box '$(Box)'; text events $t0 -> $(Field 't'); $(Ev $script:F)"

Case 'the view changes while a box is open'
Reset
ClickAt (Hit 1); $b0 = Box
Keys 'mm'; Start-Sleep -Milliseconds 800; $b1 = Box; $sys = [Bx]::Caret()
Check 'a new view moves the box''s row: the box stays open with its text, and the caret follows' ($b1 -like '2 6d,6d 2..2 - *' -and (CaretY $b1) -gt (CaretY $b0) -and $sys -eq ($b1 -split ' ')[4]) "before '$b0'; after '$b1'; system caret $sys"
[G]::Press(0x1B); Start-Sleep -Milliseconds 400
Reset
ClickAt (Hit 1); Keys 'zz'
Check 'a new view without the box: it closes with its text' ((WaitEv 'event: text q=7a,7a \|') -and (Box) -eq 'closed') "box '$(Box)'; $(Ev $script:F)"

Case 'a press in a fence that takes no keyboard'
Reset
Pf fence create --tool clock --title Clock --rect '600,20,260,140' | Out-Null
Start-Sleep -Seconds 1
ClickAt (Hit 1); Keys 'k'
[G]::Click(730, 100); Start-Sleep -Milliseconds 800
Check 'a press in a clock fence closes the box with its text' ((WaitEv 'event: text q=6b \|') -and (Box) -eq 'closed') "box '$(Box)'; $(Ev $script:F)"

Case 'the caret''s width'
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class CaretW {
  [DllImport("user32.dll")] static extern bool SystemParametersInfoW(uint a, uint b, IntPtr v, uint f);
  [DllImport("user32.dll")] static extern bool SystemParametersInfoW(uint a, uint b, ref uint v, uint f);
  public static uint Get() { uint v = 0; SystemParametersInfoW(0x2006, 0, ref v, 0); return v; }
  public static void Set(uint px) { SystemParametersInfoW(0x2007, 0, (IntPtr)px, 0); }
}
'@
# The widest run of dark pixels at the caret's place in ten looks 120 ms apart (the caret
# blinks). The box's text ends with a blank, so that no letter stands beside the caret.
function CaretSeen() {
  $c = @((((Box) -split ' ')[4]) -split ',' | ForEach-Object { [int]$_ })
  $most = 0
  foreach ($i in 1..10) {
    $bmp = [Px]::Grab($c[0] - 2, $c[1] + [int]($c[2] / 2), 14, 1)
    $ground = $bmp.GetPixel(13, 0); $run = 0; $best = 0
    foreach ($x in 0..13) {
      $p = $bmp.GetPixel($x, 0)
      if (([int]$ground.R + $ground.G + $ground.B) - ([int]$p.R + $p.G + $p.B) -gt 150) { $run++; if ($run -gt $best) { $best = $run } } else { $run = 0 }
    }
    $bmp.Dispose()
    if ($best -gt $most) { $most = $best }
    Start-Sleep -Milliseconds 120
  }
  return $most
}
Reset
$was = [CaretW]::Get()
ClickAt (Hit 1); Keys 'a'; [G]::Press(0x20); $w1 = CaretSeen
[G]::Press(0x1B); Start-Sleep -Milliseconds 400
[CaretW]::Set(4)
ClickAt (Hit 1); Keys 'a'; [G]::Press(0x20); $w4 = CaretSeen
[G]::Press(0x1B); Start-Sleep -Milliseconds 400
[CaretW]::Set($was)
Check 'the caret is as wide as Windows'' text cursor: 1 px as the box has it, 4 px when it is set to 4' ($was -eq 1 -and $w1 -eq 1 -and $w4 -eq 4) "Windows' width $was; seen $w1 px, then $w4 px"

Case 'the cases that take today''s popup'
Reset
$narrator = New-Object System.Threading.Mutex($false, 'NarratorRunning')
ClickAt (Hit 1); $pop1 = WaitWin 'PecoFence.Rename' 4; $b1 = Box
[G]::Press(0x1B); Start-Sleep -Milliseconds 500
$narrator.Dispose()
Check 'while the mutex that Narrator holds exists, the popup opens' ($pop1 -ne [IntPtr]::Zero -and $b1 -eq 'closed') "popup $pop1; box '$b1'"
# A screen reader that says so itself (the system setting NVDA and JAWS set).
[G]::SystemParametersInfoW(0x47, 1, [NullString]::Value, 2) | Out-Null
ClickAt (Hit 1); $pop6 = WaitWin 'PecoFence.Rename' 4; $b6 = Box
[G]::Press(0x1B); Start-Sleep -Milliseconds 500
[G]::SystemParametersInfoW(0x47, 0, [NullString]::Value, 2) | Out-Null
Check 'while the system setting says that a screen reader runs, the popup opens' ($pop6 -ne [IntPtr]::Zero -and $b6 -eq 'closed') "popup $pop6; box '$b6'"
$Acc = 'HKCU:\Software\Microsoft\Windows NT\CurrentVersion\Accessibility'
$was = (Get-ItemProperty $Acc -ErrorAction SilentlyContinue).Configuration
New-Item $Acc -Force -ErrorAction SilentlyContinue | Out-Null
Set-ItemProperty $Acc Configuration 'cursorindicator' -Type String
ClickAt (Hit 1); $pop2 = WaitWin 'PecoFence.Rename' 4; $b2 = Box
[G]::Press(0x1B); Start-Sleep -Milliseconds 500
if ($null -ne $was) { Set-ItemProperty $Acc Configuration $was -Type String } else { Remove-ItemProperty $Acc Configuration -ErrorAction SilentlyContinue }
Check 'while Windows'' text cursor indicator is on, the popup opens' ($pop2 -ne [IntPtr]::Zero -and $b2 -eq 'closed') "popup $pop2; box '$b2'"
ClickAt (Hit 1); $b3 = Box
Check 'without them the box is typed in on the fence again' ($b3 -like '1 - 0..0 - *' -and (Popups) -eq 0) "box '$b3'; popups $(Popups)"
[G]::Press(0x1B); Start-Sleep -Milliseconds 400
# A date without an id gets no flyout of PecoFence's (the flyout needs the id): Windows' picker.
ClickAt (Hit 4); $pop4 = WaitWin 'PecoFence.Rename' 4; $b4 = Box
[G]::Press(0x1B); Start-Sleep -Milliseconds 500
Check 'a date without an id opens Windows'' picker, and no box on the fence' ($pop4 -ne [IntPtr]::Zero -and $b4 -eq 'closed') "popup $pop4; box '$b4'"
# In a Peek the dimmer has the keyboard: the popup.
[G]::Click(950, 550); Start-Sleep -Milliseconds 600
PeekKey; Start-Sleep -Milliseconds 1500
$dimmer = [G]::FindWindowW('PecoFence.PeekDimmer', [NullString]::Value)
$peek = ($dimmer -ne [IntPtr]::Zero -and [G]::IsWindowVisible($dimmer))
ClickAt (Hit 1); $pop5 = WaitWin 'PecoFence.Rename' 4; $b5 = Box
[G]::Press(0x1B); Start-Sleep -Milliseconds 500; [G]::Press(0x1B); Start-Sleep -Milliseconds 1200
Check 'in a Peek the popup opens' ($peek -and $pop5 -ne [IntPtr]::Zero -and $b5 -eq 'closed') "peek $peek; popup $pop5; box '$b5'"
$reasons = @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'or the popup opens for the reason named' -and $_ -match 'popup=Some' } | ForEach-Object { if ($_ -match 'popup=Some\("([^"]*)"\)') { $Matches[1] } })
Check 'the log names the reason at each opening' (($reasons -join ' | ') -eq 'a screen reader runs | a screen reader runs | the text cursor indicator is on | a date or a time | a Peek') ($reasons -join ' | ')

Case 'the end'
Check 'no errors in the log' (@(PfLogErrors).Count -eq 0) ((PfLogErrors) -join ' | ')
PfQuit
Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force