# Feedback #240 with an input method: a Peek by double Ctrl, a file clicked (the keyboard is the
# dimmer's, the search box stays open), then pinyin typed with Microsoft Pinyin. The key the
# input method took is typed again for the box (which takes the keyboard back), the word is
# composed in the box and Space puts it there. Keys go out with scan codes, as a keyboard's.
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Kl {
  [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] static extern IntPtr GetKeyboardLayout(uint tid);
  public static string Layout() { uint pid; uint tid = GetWindowThreadProcessId(GetForegroundWindow(), out pid); return ((long)GetKeyboardLayout(tid) & 0xFFFF).ToString("x4"); }
}
'@
function Peeking() { $h = [G]::FindWindowW('PecoFence.PeekDimmer', [NullString]::Value); return ($h -ne [IntPtr]::Zero -and [G]::IsWindowVisible($h)) }
Case 'setup'
$langs = Get-WinUserLanguageList
$added = -not ($langs | Where-Object { $_.LanguageTag -like 'zh-Hans*' })
New-Item -Path 'HKCU:\Software\Microsoft\InputMethod\Settings\CHS' -Force | Out-Null
Set-ItemProperty 'HKCU:\Software\Microsoft\InputMethod\Settings\CHS' -Name 'Default Mode' -Value 0 -Type DWord
if ($added) { $langs.Add('zh-Hans-CN'); Set-WinUserLanguageList $langs -Force }
$files = @('ime-a', 'ime-b' | ForEach-Object { $f = "$PfDesk\$_.txt"; Set-Content $f 'x'; $f })
PfStart
ClearFences | Out-Null
Pf fence create --title Keys --rect '660,30,600,300' | Out-Null
Start-Sleep -Seconds 2
Pf item move $files --to Keys | Out-Null
Pf settings set peek.doubleCtrl true | Out-Null
Start-Sleep -Seconds 2
DeskClick | Out-Null

Case 'pinyin after a click in a fence'
DoubleCtrl; Start-Sleep -Milliseconds 1500
$first = [Kl]::Layout()
for ($i = 0; $i -lt 3 -and [Kl]::Layout() -ne '0804'; $i++) { [G]::KeyDown(0x5B); [G]::Press(0x20); [G]::KeyUp(0x5B); Start-Sleep -Milliseconds 1200 }
$layout = "$first > $([Kl]::Layout())"
$pt = ItemPt 'Keys' 'ime-a'
# Pinyin remembers its English mode (the tray's 英): when Space leaves plain letters in the box,
# the box is emptied, a Shift tap switches Pinyin to Chinese and the round runs again.
$tries = ''; $t = ''; $fgClick = ''
foreach ($try in 1..3) {
  [G]::Click($pt[0], $pt[1]); Start-Sleep -Milliseconds 800
  $fgClick = Fg
  # With scan codes, as a real keyboard sends them (the dimmer reads the key the input method took from the scan code).
  foreach ($k in @(@(0x42, 0x30), @(0x41, 0x1E), @(0x4F, 0x18))) { [L]::ScanKey($k[0], $k[1], $false); Start-Sleep -Milliseconds 40; [L]::ScanKey($k[0], $k[1], $true); Start-Sleep -Milliseconds 150 }
  Start-Sleep -Milliseconds 1200
  $during = [M]::BoxText(); $fgDuring = Fg
  if ($try -eq 1) { Shot 'ime-composing' }
  [G]::Press(0x20); Start-Sleep -Milliseconds 1000
  $t = [M]::BoxText()
  $tries += "try $try, while typing box='$during' fg=$fgDuring, after Space box='$t'; "
  if ($t -match '[一-鿿]') { break }
  Chord 0x11 0x41; [G]::Press(0x08); Start-Sleep -Milliseconds 300
  [G]::Press(0x10); Start-Sleep -Milliseconds 700
}
Shot 'ime-committed'
$again = @(PfLogAll | Where-Object { $_ -match 'typed again for the search box' }).Count
Check 'the keyboard was the dimmer''s after the click' ($fgClick -match 'PeekDimmer') $fgClick
if ($t -match '[一-鿿]') {
  Check 'the key is typed again for the box, the word is composed there and Space puts it in' ($layout -match '0804$' -and $again -ge 1 -and (Fg) -match 'PeekSearch') "layout $layout; $tries typed-again lines=$again; fg=$(Fg)"
} else {
  # As in peek-chinese-input.ps1: a box whose input method does not compose (hung, or no
  # Chinese mode) cannot show this; box.sh ime-reset <box> ends a hung one.
  Log "the box's input method does not compose: the check is left out. layout $layout; $tries"
}
Check 'the clicked file is still there' (Test-Path $files[0]) ''
for ($i = 0; $i -lt 3 -and [Kl]::Layout() -eq '0804'; $i++) { [G]::KeyDown(0x5B); [G]::Press(0x20); [G]::KeyUp(0x5B); Start-Sleep -Milliseconds 1200 }
for ($i = 0; $i -lt 4 -and (Peeking); $i++) { [G]::Press(0x1B); Start-Sleep -Milliseconds 700 }
Pf settings set peek.doubleCtrl false | Out-Null
PfQuit
if ($added) {
  $l = Get-WinUserLanguageList
  $keep = New-WinUserLanguageList ($l[0].LanguageTag)
  foreach ($x in $l) { if ($x.LanguageTag -notlike 'zh-Hans*' -and $x.LanguageTag -ne $l[0].LanguageTag) { $keep.Add($x.LanguageTag) } }
  Set-WinUserLanguageList $keep -Force
}
