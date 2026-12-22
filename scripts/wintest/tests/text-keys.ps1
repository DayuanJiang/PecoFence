# Ctrl+Backspace, Ctrl+Delete, Ctrl+Left / Right and Ctrl+A in every text box of PecoFence
# (feedback #320: in a note Ctrl+Backspace did nothing, 0.5.2 to 0.5.5; the name boxes had it
# since 0.5.2). The boxes: a note, a note with a to-do, the name box of an icon, the name box of
# a fence's title, the filter box of a fence (Ctrl+F) and the search box of the Peek.
#   Ctrl+Backspace  the word before the caret goes with the blanks after it; signs (a comma)
#                   are a run of their own. In a note it keeps to the line's own text: at the
#                   start of that text a to-do's check box goes (its marker is not shown), a
#                   plain line joins the line before. Ctrl+Z brings the word back.
#   Ctrl+Delete     what stands up to the start of the next word goes (Windows' own, as before)
#   Ctrl+Left / Right, Ctrl+Shift+Left, Ctrl+A   Windows' own, as before
#   While an input method composes a word (Microsoft Pinyin, letters typed and not yet put into
#   the text), Ctrl+Backspace deletes nothing of the text behind the letters: the key is the
#   input method's. Left out with a log line on a box whose input method does not compose.
# The text and the caret are read from the box's control: "alpha |beta" is a caret before beta,
# "[alpha]" a selection, " / " a line break.
trap { PfTrap $_; continue }
Add-Type @'
using System; using System.Runtime.InteropServices; using System.Text;
public static class Kx {
  [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [StructLayout(LayoutKind.Sequential)] struct GTI { public int cb; public int flags; public IntPtr active, focus, capture, menuOwner, moveSize, caret; public int l, t, r, b; }
  [DllImport("user32.dll")] static extern bool GetGUIThreadInfo(uint tid, ref GTI g);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr FindWindowW(string cls, string title);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr FindWindowExW(IntPtr p, IntPtr a, string c, string t);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr SendMessageW(IntPtr h, uint m, IntPtr w, StringBuilder l);
  [DllImport("user32.dll", EntryPoint="SendMessageW")] static extern IntPtr SendSel(IntPtr h, uint m, out int a, out int b);
  // The control of the text box that is open: the one with the keyboard, or the one in the
  // filter box's window (the fence keeps the keyboard and hands the keys on).
  static IntPtr Box() {
    IntPtr f = GetForegroundWindow(); uint pid; uint tid = GetWindowThreadProcessId(f, out pid);
    var g = new GTI(); g.cb = Marshal.SizeOf(typeof(GTI));
    if (GetGUIThreadInfo(tid, ref g) && g.focus != IntPtr.Zero) {
      var c = new StringBuilder(64); GetClassNameW(g.focus, c, 64);
      if (c.ToString() == "Edit") return g.focus;
    }
    IntPtr p = FindWindowW("PecoFence.Filter", null);
    if (p != IntPtr.Zero && IsWindowVisible(p)) return FindWindowExW(p, IntPtr.Zero, "Edit", null);
    return IntPtr.Zero;
  }
  // Its text with the caret as | and a selection as [ ]; a line break as " / ".
  public static string State() {
    IntPtr e = Box(); if (e == IntPtr.Zero) return "no text box";
    var sb = new StringBuilder(8192); SendMessageW(e, 0x0D, (IntPtr)8192, sb);
    int a, b; SendSel(e, 0xB0, out a, out b);
    string t = sb.ToString();
    a = Math.Min(a, t.Length); b = Math.Min(b, t.Length);
    string shown = a == b ? t.Substring(0, a) + "|" + t.Substring(a) : t.Substring(0, a) + "[" + t.Substring(a, b - a) + "]" + t.Substring(b);
    var o = new StringBuilder();
    foreach (char ch in shown) { if (ch == '\r') continue; if (ch == '\n') o.Append(" / "); else if (ch < 32 || ch == 127) o.Append("<" + ((int)ch).ToString("x2") + ">"); else o.Append(ch); }
    return o.ToString();
  }
}
'@
function St() { Start-Sleep -Milliseconds 250; return [Kx]::State() }
function CtrlShift($vk) { [G]::KeyDown(0x11); [G]::KeyDown(0x10); Start-Sleep -Milliseconds 30; [G]::Press($vk); Start-Sleep -Milliseconds 30; [G]::KeyUp(0x10); [G]::KeyUp(0x11) }
function TitleMenu($title) { $r = (FenceGet $title).windowRect; [G]::RClick([int]($r.x + 50), [int]($r.y + 14)); return (MenuWin 6) }
# The keys of one box that holds "alpha beta, gamma" with the caret at its end.
function BoxKeys($box) {
  $s0 = St
  # No box: the keys would go to the fence, where Ctrl+Delete deletes the selected icon.
  if ($s0 -eq 'no text box') { Check "$($box): its text box is open" $false $s0; return }
  Chord 0x11 0x08; $s1 = St
  Chord 0x11 0x08; $s2 = St
  Chord 0x11 0x08; $s3 = St
  Check "$($box): Ctrl+Backspace deletes the word before the caret, a comma by itself, then the next word" ($s0 -eq 'alpha beta, gamma|' -and $s1 -eq 'alpha beta, |' -and $s2 -eq 'alpha beta|' -and $s3 -eq 'alpha |') "$s0 -> $s1 -> $s2 -> $s3"
  [G]::Type('delta-epsilon zeta'); $t = St
  Chord 0x11 0x25; $l1 = St
  Chord 0x11 0x25; $l2 = St
  Chord 0x11 0x2E; $d1 = St
  Check "$($box): Ctrl+Left goes back word by word and Ctrl+Delete deletes up to the next word" ($l1 -eq 'alpha delta-epsilon |zeta' -and $l2 -eq 'alpha delta-|epsilon zeta' -and $d1 -eq 'alpha delta-|zeta') "$t -> $l1 -> $l2 -> $d1"
  Chord 0x11 0x41; $a = St
  [G]::Press(0x23); CtrlShift 0x25; $sl = St
  Check "$($box): Ctrl+A selects all of it, Ctrl+Shift+Left the word before the caret" ($a -eq '[alpha delta-zeta]' -and $sl -eq 'alpha delta-[zeta]') "$a; $sl"
  [G]::Press(0x1B); Start-Sleep -Milliseconds 500
}

Case 'setup'
CloseWindows
Set-Culture en-US
DeskFile 'kx one.txt' | Out-Null
PfStart -Lang en
Pf settings set featureTips false | Out-Null
ClearFences | Out-Null
Pf fence create --title Plain --rect '120,120,320,240' | Out-Null
Start-Sleep -Seconds 1
Pf item move "$PfDesk\kx one.txt" --to Plain | Out-Null
New-Item -ItemType Directory -Force C:\pf\run\kxdir | Out-Null
Set-Content 'C:\pf\run\kxdir\kf one.txt' 'x'
Pf fence create --title Fold --portal C:\pf\run\kxdir --rect '120,400,320,200' | Out-Null
Pf fence create --tool note --title N1 --text 'alpha beta, gamma' --rect '500,120,360,240' | Out-Null
Pf fence create --tool note --title N3 --text 'gamma delta' --rect '500,400,360,200' | Out-Null
Pf fence create --tool note --title N2 --text "first line here$([char]10)[ ] milk eggs$([char]10)last" --rect '900,120,360,240' | Out-Null
Start-Sleep -Seconds 2

Case 'a note'
$r = (FenceGet 'N1').windowRect
[G]::Click([int]($r.x + 60), [int]($r.y + 50)); Start-Sleep -Milliseconds 800
Chord 0x11 0x23; Start-Sleep -Milliseconds 200
BoxKeys 'note'
# Ctrl+Z brings a deleted word back (the note's own history).
[G]::Click([int]($r.x + 60), [int]($r.y + 50)); Start-Sleep -Milliseconds 800
Chord 0x11 0x23; $z0 = St
Chord 0x11 0x08; $z1 = St
Chord 0x11 0x5A; $z2 = St
Check 'note: Ctrl+Z brings the word back that Ctrl+Backspace deleted' ($z1 -ne $z0 -and $z2 -eq $z0) "$z0 -> $z1 -> $z2"
[G]::Press(0x1B); Start-Sleep -Milliseconds 500

Case 'a note with a to-do'
$r = (FenceGet 'N2').windowRect
[G]::Click([int]($r.x + 80), [int]($r.y + 50)); Start-Sleep -Milliseconds 800
Chord 0x11 0x23; Start-Sleep -Milliseconds 200
$seen = @(St)
foreach ($k in 1..6) { Chord 0x11 0x08; $seen += St }
$want = @(
  'first line here / [ ] milk eggs / last|',
  'first line here / [ ] milk eggs / |',
  'first line here / [ ] milk eggs|',
  'first line here / [ ] milk |',
  'first line here / [ ] |',
  'first line here / |',
  'first line here|'
)
Check 'to-do note: Ctrl+Backspace stops at the start of a line, then takes the line break, a to-do''s words, its check box, and the line break before it' (($seen -join ' >> ') -eq ($want -join ' >> ')) ($seen -join ' >> ')
[G]::Press(0x1B); Start-Sleep -Milliseconds 500

Case 'the name box of an icon'
$p = ItemPt 'Plain' 'kx one'
[G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 500
[G]::Press(0x71); Start-Sleep -Milliseconds 800
[G]::Type('alpha beta, gamma'); Start-Sleep -Milliseconds 300
BoxKeys 'icon name'

Case 'the name box of a fence title'
$m = TitleMenu 'Plain'; $null = MenuPick '^Rename' $m; Start-Sleep -Milliseconds 900
[G]::Type('alpha beta, gamma'); Start-Sleep -Milliseconds 300
BoxKeys 'fence title'

Case 'the filter box of a fence'
# Only a fence that shows a folder has one.
$p = ItemPt 'Fold' 'kf one'
[G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 400
Chord 0x11 0x46; Start-Sleep -Milliseconds 800
[G]::Type('alpha beta, gamma'); Start-Sleep -Milliseconds 300
BoxKeys 'filter box'
[G]::Press(0x1B); Start-Sleep -Milliseconds 400

Case 'the search box of the Peek'
DeskClick 1500 820 | Out-Null
PeekKey; Start-Sleep -Milliseconds 900
[G]::Type('alpha beta, gamma'); Start-Sleep -Milliseconds 300
BoxKeys 'Peek search'
[G]::Press(0x1B); Start-Sleep -Milliseconds 500
Case 'a note while an input method composes'
# Microsoft Pinyin as an input method of pf for this case (taken away again below), in its
# Chinese mode.
$langs = Get-WinUserLanguageList
$addedZh = -not ($langs | Where-Object { $_.LanguageTag -like 'zh-Hans*' })
New-Item -Path 'HKCU:\Software\Microsoft\InputMethod\Settings\CHS' -Force | Out-Null
Set-ItemProperty 'HKCU:\Software\Microsoft\InputMethod\Settings\CHS' -Name 'Default Mode' -Value 0 -Type DWord
if ($addedZh) { $langs.Add('zh-Hans-CN'); Set-WinUserLanguageList $langs -Force; Start-Sleep -Seconds 3 }
$r = (FenceGet 'N3').windowRect
[G]::Click([int]($r.x + 60), [int]($r.y + 50)); Start-Sleep -Milliseconds 800
Chord 0x11 0x23; Start-Sleep -Milliseconds 200
$l0 = [L]::Layout()
# The input method's own code keeps the thread of the program in front when Windows switches to
# it and at its first key: those stretches are no fault of PecoFence.
PfStallBegin 'Windows switches the note to Microsoft Pinyin, whose own code runs on the thread of the windows'
for ($i = 0; $i -lt 3 -and [L]::Layout() -notmatch '0804$'; $i++) { [G]::KeyDown(0x5B); [G]::Press(0x20); [G]::KeyUp(0x5B); Start-Sleep -Milliseconds 1500 }
$l1 = [L]::Layout()
# b, a, o by their scan codes, as a keyboard sends them: the input method composes "bao".
foreach ($k in @(@(0x42, 0x30), @(0x41, 0x1E), @(0x4F, 0x18))) { [L]::ScanKey($k[0], $k[1], $false); Start-Sleep -Milliseconds 40; [L]::ScanKey($k[0], $k[1], $true); Start-Sleep -Milliseconds 250 }
Start-Sleep -Milliseconds 900; $c0 = St
PfStallEnd
Shot 'ime-composing'
Chord 0x11 0x08; Start-Sleep -Milliseconds 400; $c1 = St
[G]::Press(0x20); Start-Sleep -Milliseconds 1000; $c2 = St
for ($i = 0; $i -lt 3 -and [L]::Layout() -match '0804$'; $i++) { [G]::KeyDown(0x5B); [G]::Press(0x20); [G]::KeyUp(0x5B); Start-Sleep -Milliseconds 1200 }
$composed = $l1 -match '0804$' -and $c2 -match '[一-鿿]'
if ($composed) {
  Check 'note: Ctrl+Backspace while the input method composes deletes nothing of the text, and Space then puts the word in' ($c0 -match '^gamma delta' -and $c1 -match '^gamma delta' -and $c2 -match '^gamma delta[一-鿿]+\|$') "$c0 -> $c1 -> $c2"
} else {
  Log "the box's input method does not compose: the check is left out. layout $l0 > $l1; $c0 -> $c1 -> $c2"
}
[G]::Press(0x1B); Start-Sleep -Milliseconds 500
if ($addedZh) {
  $langs = Get-WinUserLanguageList
  foreach ($x in @($langs | Where-Object { $_.LanguageTag -like 'zh-Hans*' })) { [void]$langs.Remove($x) }
  Set-WinUserLanguageList $langs -Force
}

Check 'the file kept its name through the name box''s Esc' (Test-Path "$PfDesk\kx one.txt") ''
Remove-Item "$PfDesk\kx one.txt" -ErrorAction SilentlyContinue
Remove-Item C:\pf\run\kxdir -Recurse -Force -ErrorAction SilentlyContinue
