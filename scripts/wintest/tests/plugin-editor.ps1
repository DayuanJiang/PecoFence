# 插件的轻量层, a light plugin's text box typed in on the fence itself (the setting
# tools.ownEditor, off by default; first part: a one-line box). With the kit's test plugin
# assets/plugin-input-ime/ime (a box "q" at top level, a box "c" in a card, a Reset button; it
# writes what it hears as code points):
#   a press opens the box on the fence: no popup window, the fence has the keyboard, the whole
#   text is selected; characters, Left, Right, Home, End with and without Shift, Backspace,
#   Delete, Ctrl+A; the plugin hears input for each change; Enter and Tab close with text,
#   Esc closes and the row keeps its text; a press on another box, on a button and in another
#   program closes the box with its text first; the system caret stands where the caret is
#   drawn; Microsoft Pinyin composes in the row's own text (no window of Windows with the
#   letters), its list stands clear of the word, Space puts the word in once, and a word being
#   composed is kept when the box closes; with the setting off the popup opens as before.
#   run.sh --bin target/wintest-bin-debug tests/plugin-editor.ps1
$Assets = 'C:\pf\kit\assets\plugin-input-ime'
Add-Type @'
using System; using System.Text; using System.Collections.Generic; using System.Runtime.InteropServices;
public static class Bx {
  [StructLayout(LayoutKind.Sequential)] public struct R { public int l, t, r, b; }
  [StructLayout(LayoutKind.Sequential)] public struct P { public int x, y; }
  [StructLayout(LayoutKind.Sequential)] public struct GTI { public int size, flags; public IntPtr active, focus, capture, menu, movesize, caret; public R rc; }
  [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] static extern IntPtr GetKeyboardLayout(uint tid);
  [DllImport("user32.dll")] static extern bool GetGUIThreadInfo(uint tid, ref GTI g);
  [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr h, ref P p);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern IntPtr FindWindowExW(IntPtr parent, IntPtr after, IntPtr cls, IntPtr title);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out R r);
  public static string Layout() { uint pid; uint tid = GetWindowThreadProcessId(GetForegroundWindow(), out pid); return ((long)GetKeyboardLayout(tid) & 0xFFFF).ToString("x4"); }
  public static string FgClass() { var s = new StringBuilder(256); GetClassNameW(GetForegroundWindow(), s, 256); return s.ToString(); }
  // The system caret of the window in front, in screen px: "x,y,height", or "-".
  public static string Caret() {
    uint pid; uint tid = GetWindowThreadProcessId(GetForegroundWindow(), out pid);
    var g = new GTI(); g.size = Marshal.SizeOf(typeof(GTI));
    if (!GetGUIThreadInfo(tid, ref g) || g.caret == IntPtr.Zero) return "-";
    var p = new P { x = g.rc.l, y = g.rc.t }; ClientToScreen(g.caret, ref p);
    return p.x + "," + p.y + "," + (g.rc.b - g.rc.t);
  }
  // Every visible top-level window, the shell's bands included: "class | rect".
  public static string[] Tops() {
    var list = new List<string>(); IntPtr h = IntPtr.Zero;
    while ((h = FindWindowExW(IntPtr.Zero, h, IntPtr.Zero, IntPtr.Zero)) != IntPtr.Zero) {
      if (!IsWindowVisible(h)) continue;
      var c = new StringBuilder(256); GetClassNameW(h, c, 256); R r; GetWindowRect(h, out r);
      if (r.r - r.l <= 0 || r.b - r.t <= 0) continue;
      list.Add(c + " | " + r.l + "," + r.t + "," + r.r + "," + r.b);
    }
    return list.ToArray();
  }
}
'@
function Ev([string]$fid) { return "$(@((FenceOut $fid) -split [char]10 | Where-Object { $_ -like 'event:*' })[0])".TrimEnd() }
function Field([string]$name) { if ((Ev $script:F) -match " $name=(\S*) ") { return $Matches[1] }; return '?' }
function WaitEv($pattern, $sec = 6) {
  for ($n = 0; $n -lt $sec * 5; $n++) { if ((Ev $script:F) -match $pattern) { return $true }; Start-Sleep -Milliseconds 200 }
  return $false
}
function CellRects($w) {
  $v = DumpVal $w 'script_cells'
  if (-not $v -or $v -eq '-') { return @() }
  return @($v -split ';' | ForEach-Object { $pair = $_ -split ':'; $n = $pair[1] -split ','
    [pscustomobject]@{ i = [int]$pair[0]; l = [double]$n[0]; t = [double]$n[1]; r = [double]$n[2]; b = [double]$n[3] } })
}
function Hit($row, $cell = 0) { $w = DumpOf 'Ime' 5; return @(CellRects $w | Where-Object { $_.i -eq $row * 100 + $cell }) | Select-Object -First 1 }
function Mid($r, $fx = 0.5) {
  $w = DumpOf 'Ime' 5
  return @([int]($w.l + [double](DumpVal $w 'content_x') + ($r.l + ($r.r - $r.l) * $fx)), [int]($w.t + [double](DumpVal $w 'content_y') + ($r.t + $r.b) / 2))
}
function ClickAt($r, $fx = 0.5) { $p = Mid $r $fx; [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 300; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 700 }
function Keys([string]$letters, [int]$gap = 60) { foreach ($ch in $letters.ToUpper().ToCharArray()) { [G]::Press([uint16][int]$ch); Start-Sleep -Milliseconds $gap } }
# The open box as the fence's dump tells it: "row text sel comp caret" ('-' for none), 'closed'.
function Box() {
  Start-Sleep -Milliseconds 500
  $w = DumpOf 'Ime' 5
  $row = DumpVal $w 'box'
  if (-not $row) { return 'closed' }
  return "$row $(DumpVal $w 'box_text') $(DumpVal $w 'box_sel') $(DumpVal $w 'box_comp') $(DumpVal $w 'box_caret')"
}
function LayoutTo([string]$want) {
  for ($i = 0; $i -lt 6 -and [Bx]::Layout() -ne $want; $i++) { [G]::KeyDown(0x5B); [G]::Press(0x20); [G]::KeyUp(0x5B); Start-Sleep -Milliseconds 1300 }
  return [Bx]::Layout()
}
# Types the syllables until the input method composes them (the box's composition is not '-');
# letters that arrive as text mean Pinyin's letter mode: taken back, a Shift tap, once more.
function Compose([string]$letters) {
  foreach ($try in 1..3) {
    Keys $letters; Start-Sleep -Milliseconds 600
    $b = Box
    if (($b -split ' ')[3] -ne '-') { return $b }
    Chord 0x11 0x41; [G]::Press(0x08); Start-Sleep -Milliseconds 300; [G]::Press(0x10); Start-Sleep -Milliseconds 800
  }
  return (Box)
}
function Reset() { ClickAt (Hit 5); Start-Sleep -Milliseconds 300 }

Case 'setup'
CloseWindows
$langs = Get-WinUserLanguageList
$script:AddedZh = -not ($langs | Where-Object { $_.LanguageTag -like 'zh-Hans*' })
New-Item -Path 'HKCU:\Software\Microsoft\InputMethod\Settings\CHS' -Force | Out-Null
Set-ItemProperty 'HKCU:\Software\Microsoft\InputMethod\Settings\CHS' -Name 'Default Mode' -Value 0 -Type DWord
if ($script:AddedZh) { $langs.Add('zh-Hans-CN'); Set-WinUserLanguageList $langs -Force }
Start-Process notepad
$np = WaitWin 'Notepad' 10
[L]::MoveWindow($np, 700, 300, 500, 300, $true) | Out-Null
PfPlacePlugin "$Assets\ime" 'ime'
PfStart -Lang en -Script (DumpScript 400 30 3000) -LogLevel 'pecofence=debug'
Pf settings set tools.enabled true | Out-Null
Pf settings set theme light | Out-Null
Pf settings set tools.ownEditor true | Out-Null
ClearFences | Out-Null
$script:F = PfPluginFence 'Ime' '60,20,420,320' 'ime'
Check 'the test plugin runs and its view shows' (WaitEv 'event: - \| n=\d+ inputs=0 seq= q= c= end' 15) (Ev $script:F)
ParkMouse; Start-Sleep -Seconds 1

Case 'a press opens the box on the fence'
ClickAt (Hit 1)
$b = Box
Check 'no popup window: the fence has the keyboard and its dump names the box' ($b -like '1 - 0..0 - *' -and @([W]::Tops('PecoFence.Rename')).Count -eq 0 -and [Bx]::FgClass() -eq 'PecoFence.Fence') "box '$b'; in front $([Bx]::FgClass()); popups $(@([W]::Tops('PecoFence.Rename')).Count)"
$caret = [Bx]::Caret()
Check 'the system caret stands where the fence draws the caret' ($caret -ne '-' -and $caret -eq ($b -split ' ')[4]) "system caret $caret; the box's caret $(($b -split ' ')[4])"

Case 'typing and the keys'
Keys 'ab'; [G]::Press(0x20); Keys 'cd'
$b = Box
Check 'characters go into the box and the plugin hears each change' ($b -like '1 61,62,20,63,64 5..5 - *' -and (WaitEv ' inputs=5 seq=iiiii q=61,62,20,63,64 ')) "box '$b'; $(Ev $script:F)"
[G]::Press(0x25); [G]::Press(0x25)
$a = Box
[G]::KeyDown(0x10); [G]::Press(0x25); [G]::KeyUp(0x10)
$s = Box
Check 'Left moves the caret, Shift+Left selects' ($a -like '1 * 3..3 *' -and $s -like '1 * 2..3 *') "after Left twice '$a'; after Shift+Left '$s'"
[G]::Press(0x24); $h = Box
[G]::KeyDown(0x10); [G]::Press(0x23); [G]::KeyUp(0x10); $e = Box
Check 'Home goes to the start, Shift+End selects to the end' ($h -like '1 * 0..0 *' -and $e -like '1 * 0..5 *') "after Home '$h'; after Shift+End '$e'"
[G]::Press(0x24); [G]::Press(0x2E); $d = Box
[G]::Press(0x23); [G]::Press(0x08); $k = Box
Check 'Delete takes the character after the caret, Backspace the one before' ($d -like '1 62,20,63,64 0..0 *' -and $k -like '1 62,20,63 3..3 *') "after Home, Delete '$d'; after End, Backspace '$k'"
Chord 0x11 0x41; $all = Box
Keys 'z'; $z = Box
Check 'Ctrl+A selects the whole text and a character takes its place' ($all -like '1 * 0..3 *' -and $z -like '1 7a 1..1 *') "after Ctrl+A '$all'; after z '$z'"
$caret = [Bx]::Caret()
Check 'the system caret followed the typing' ($caret -eq ($z -split ' ')[4]) "system caret $caret; the box's caret $(($z -split ' ')[4])"

Case 'Enter, Esc, Tab'
$seq0 = Field 'seq'
[G]::Press(0x0D)
Check 'Enter closes the box with its text: the plugin hears text after its last input' ((WaitEv 'event: text q=7a \|') -and (Box) -eq 'closed' -and (Field 'seq') -eq "$($seq0)t" -and [Bx]::FgClass() -eq 'PecoFence.Fence') "box '$(Box)'; seq $seq0 -> $(Field 'seq'); in front $([Bx]::FgClass()); $(Ev $script:F)"
ClickAt (Hit 1)
$b = Box
Check 'the box opens again with its whole text selected' ($b -like '1 7a 0..1 - *') "box '$b'"
Keys 'q'; $seq1 = Field 'seq'
[G]::Press(0x1B)
Start-Sleep -Milliseconds 800
Check 'Esc closes the box and its row keeps the text it had: no text event' ((Box) -eq 'closed' -and (Field 'seq') -eq $seq1 -and (Ev $script:F) -notmatch 'event: text') "box '$(Box)'; seq $seq1 -> $(Field 'seq'); $(Ev $script:F)"
ClickAt (Hit 1); Keys 'w'
[G]::Press(0x09)
Check 'Tab closes the box with its text, and the keyboard stays with this fence' ((WaitEv 'event: text q=77 \|') -and (Box) -eq 'closed' -and [Bx]::FgClass() -eq 'PecoFence.Fence') "box '$(Box)'; $(Ev $script:F)"

Case 'a press elsewhere'
Reset
ClickAt (Hit 1); Keys 'ab'
ClickAt (Hit 4)
$b = Box
Check 'a press on another box closes the first with its text, then opens the other' ((Field 'q') -eq '61,62' -and (Field 'seq') -match '^i+t$' -and $b -like '4 - 0..0 *') "box '$b'; $(Ev $script:F)"
Keys 'c'
ClickAt (Hit 5)
Check 'a press on a button closes the box with its text first, then the button acts' ((WaitEv 'event: click reset \|') -and (Box) -eq 'closed') "box '$(Box)'; $(Ev $script:F)"
ClickAt (Hit 1); Keys 'n'
[G]::Click(950, 480); Start-Sleep -Milliseconds 800
Check 'a press in another program closes the box with its text' ((WaitEv 'event: text q=6e \|') -and (Box) -eq 'closed' -and [Bx]::FgClass() -eq 'Notepad') "box '$(Box)'; in front $([Bx]::FgClass()); $(Ev $script:F)"

Case 'Microsoft Pinyin'
Reset
ClickAt (Hit 1)
$layout = LayoutTo '0804'
$i0 = [int](Field 'inputs')
$before = [Bx]::Tops()
$b = Compose 'nihao'
$wins = @([Bx]::Tops() | Where-Object { $before -notcontains $_ })
Shot 'pinyin-composing'
$p = $b -split ' '
Check 'a word is composed in the row''s own text: the dump names its place, the plugin hears nothing' ($layout -eq '0804' -and $p[3] -eq '0..6' -and $p[1] -eq '6e,69,27,68,61,6f' -and [int](Field 'inputs') -eq $i0) "layout $layout; box '$b'; inputs $i0 -> $(Field 'inputs')"
$caret = @($p[4] -split ',' | ForEach-Object { [int]$_ })
$letters = @($wins | Where-Object { $_ -like 'MSCTFIME Composition*' })
$over = @($wins | Where-Object { $r = @(($_ -split ' \| ')[1] -split ',' | ForEach-Object { [int]$_ }); $r[1] -lt ($caret[1] + $caret[2]) -and $r[3] -gt $caret[1] -and $r[0] -lt $caret[0] -and $r[2] -gt ($caret[0] - 40) })
Check 'Windows draws no window with the letters, and the candidate list stands clear of the word' ($wins.Count -ge 1 -and $letters.Count -eq 0 -and $over.Count -eq 0) "caret $($p[4]); windows $($wins -join ' ## ')"
[G]::Press(0x20)
Check 'Space puts the word into the box: one input with it' ((WaitEv 'event: input q=4f60,597d \|') -and [int](Field 'inputs') -eq $i0 + 1 -and (Box) -like '1 4f60,597d 2..2 - *') "box '$(Box)'; inputs $i0 -> $(Field 'inputs'); $(Ev $script:F)"
[G]::Press(0x0D); Start-Sleep -Milliseconds 600
# (The candidate list of the top box stands over the card: the card's box is typed in, and the
# top box is pressed.)
ClickAt (Hit 4)
$b = Compose 'shijie'
ClickAt (Hit 1)
Check 'a press on another box while a word is composed: the word is kept in the first box, nothing of it is in the other' ((Field 'c') -match '^73,68,69(,27)?,6a,69,65$' -and (Box) -like '1 4f60,597d 0..2 *' -and (Field 'q') -eq '4f60,597d') "box '$(Box)'; $(Ev $script:F)"
[G]::Press(0x1B); Start-Sleep -Milliseconds 500
LayoutTo '0409' | Out-Null

Case 'the setting off'
Pf settings set tools.ownEditor false | Out-Null
Start-Sleep -Milliseconds 500
ClickAt (Hit 1)
$pop = WaitWin 'PecoFence.Rename' 5
Check 'with tools.ownEditor off the popup opens as before' ($pop -ne [IntPtr]::Zero -and (Box) -eq 'closed') "popup $pop; box '$(Box)'"
[G]::Press(0x1B); Start-Sleep -Milliseconds 500

Case 'the end'
Check 'no errors in the log' (@(PfLogErrors).Count -eq 0) ((PfLogErrors) -join ' | ')
PfQuit
Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force
if ($script:AddedZh) {
  $l = Get-WinUserLanguageList
  $keep = New-WinUserLanguageList ($l[0].LanguageTag)
  foreach ($x in $l) { if ($x.LanguageTag -notlike 'zh-Hans*' -and $x.LanguageTag -ne $l[0].LanguageTag) { $keep.Add($x.LanguageTag) } }
  Set-WinUserLanguageList $keep -Force
}
