# 插件的轻量层, the keys a light plugin hears (the DOM's keydown, PecoFence 0.5.7). With the
# kit's test plugin assets/plugin-keys/keys: a fence that has the keyboard hands its plugin
# the keys PecoFence does not keep for itself: named keys, letters, Shift+1 as "!", Ctrl+A as
# "a" with ctrlKey, a held key that repeats; the keys PecoFence keeps do their work (Tab,
# Ctrl+F, F5 refreshes) and are not told; an open box takes its own keys; with
# Microsoft Pinyin as the input method the fence still hears plain letters and the box still
# takes Chinese. The pf user's language list gets zh-Hans-CN for the run and loses it again.
#   run.sh --bin target/wintest-bin-debug [--var Scale=150] tests/plugin-keys.ps1
$Assets = 'C:\pf\kit\assets\plugin-keys'
if (-not "$Scale") { $Scale = '100' }
$K = [double]$Scale / 100.0
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class KeyIme {
  [DllImport("user32.dll")] static extern IntPtr LoadKeyboardLayoutW(string id, uint flags);
  [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, IntPtr pid);
  [DllImport("user32.dll")] static extern IntPtr GetKeyboardLayout(uint thread);
  // Asks the foreground window to switch to a keyboard layout: 00000804 is Chinese (PRC) with
  // its default input method, Microsoft Pinyin; 00000409 is English (US).
  public static void Use(string id) { var hkl = LoadKeyboardLayoutW(id, 1); PostMessageW(GetForegroundWindow(), 0x50, IntPtr.Zero, hkl); }
  public static string Layout() { var t = GetWindowThreadProcessId(GetForegroundWindow(), IntPtr.Zero); return GetKeyboardLayout(t).ToInt64().ToString("X"); }
}
"@

function Ev([string]$fid) { return @((FenceOut $fid) -split [char]10 | Where-Object { $_ -like 'event:*' })[0] }
function WaitEv([string]$fid, $pattern, $sec = 8) {
  for ($n = 0; $n -lt $sec * 5; $n++) { if ("$(Ev $fid)".TrimEnd() -match $pattern) { return $true }; Start-Sleep -Milliseconds 200 }
  return $false
}
function Count([string]$fid, [string]$name) { if ((Ev $fid) -match " $name=(\d+)") { return [int]$Matches[1] }; return -1 }
function CellRects($w) {
  $v = DumpVal $w 'script_cells'
  if (-not $v -or $v -eq '-') { return @() }
  return @($v -split ';' | ForEach-Object { $pair = $_ -split ':'; $n = $pair[1] -split ','
    [pscustomobject]@{ i = [int]$pair[0]; l = [double]$n[0]; t = [double]$n[1]; r = [double]$n[2]; b = [double]$n[3] } })
}
# A click on the middle of row row of the Keys fence.
function ClickRow($row) {
  $w = DumpOf 'Keys' 5; $r = @(CellRects $w | Where-Object { $_.i -eq $row * 100 }) | Select-Object -First 1
  $x = [int]($w.l + [double](DumpVal $w 'content_x') + ($r.l + $r.r) / 2 * $K); $y = [int]($w.t + [double](DumpVal $w 'content_y') + ($r.t + $r.b) / 2 * $K)
  [G]::MoveTo($x, $y); Start-Sleep -Milliseconds 400; [G]::Click($x, $y); Start-Sleep -Milliseconds 600
}
function Key($vk) { [G]::Press($vk); Start-Sleep -Milliseconds 150 }

Case 'setup'
CloseWindows
PfPlacePlugin "$Assets\keys" 'keys'
PfStart -Lang en -Script (DumpScript 400 30 3000) -LogLevel 'pecofence=debug'
Pf settings set tools.enabled true | Out-Null
# The boxes of this file are the popup's, the small window with Windows' edit control that the
# setting tools.ownEditor off brings back (it is on by default since 0.5.7): the box typed in on
# the fence itself is plugin-editor.ps1's and plugin-editor-keys.ps1's.
Pf settings set tools.ownEditor false | Out-Null
Pf settings set theme light | Out-Null
ClearFences | Out-Null
$script:Keys = PfPluginFence 'Keys' "60,20,$([int](460 * $K)),$([int](220 * $K))" 'keys'
Check 'the test plugin runs and its view shows' (WaitEv $script:Keys 'event:  \| keys=0 box= ' 15) (Ev $script:Keys)
Check 'the log says that the plugin hears the keys' ([bool](PfWaitLog 'its plugin hears the keys, or no more.* keys=true' 5)) ''
ParkMouse; Start-Sleep -Seconds 1

Case 'the keys a plugin hears'
ClickRow 0
Key 0x28; Key 0x41
[G]::KeyDown(0x10); Key 0x31; [G]::KeyUp(0x10)
Key 0x0D
Check 'the down arrow, a letter, Shift+1 and Enter arrive by the DOM''s names and as the characters they make' (WaitEv $script:Keys 'event: ArrowDown a S\+! Enter \| keys=4 ') (Ev $script:Keys)
[G]::KeyDown(0x11); Key 0x41; [G]::KeyUp(0x11)
Key 0x20; Key 0x72; Key 0x1B
Check 'Ctrl+A is the letter with ctrlKey; Space, F3 and Esc arrive too' (WaitEv $script:Keys 'event: C\+a Space F3 Escape \| keys=8 ') (Ev $script:Keys)
[G]::KeyDown(0x4A); Start-Sleep -Milliseconds 60; [G]::KeyDown(0x4A); Start-Sleep -Milliseconds 60; [G]::KeyDown(0x4A); Start-Sleep -Milliseconds 60; [G]::KeyUp(0x4A)
Check 'a held key repeats in order and says so' (WaitEv $script:Keys 'event: Escape j j\* j\* \| keys=11 ') (Ev $script:Keys)

Case 'the keys PecoFence keeps, and an open box'
Key 0x09
[G]::KeyDown(0x11); Key 0x46; [G]::KeyUp(0x11)
Start-Sleep -Milliseconds 800
Key 0x1B; Start-Sleep -Milliseconds 400
ClickRow 0
Check 'Tab and Ctrl+F are PecoFence''s: the plugin is not told' ((Ev $script:Keys) -notmatch 'Tab|C\+f' -and (Count $script:Keys 'keys') -le 12) (Ev $script:Keys)
$heard = Count $script:Keys 'keys'
ClickRow 1
$ed = WaitWin 'PecoFence.Rename' 5
[G]::Type('ab'); Key 0x0D
Check 'an open box takes its own keys: its text arrives, and the plugin hears no key meanwhile' ($ed -ne [IntPtr]::Zero -and (WaitEv $script:Keys ' box=ab ') -and (Count $script:Keys 'keys') -eq $heard) (Ev $script:Keys)

Case 'the input method'
$langs = Get-WinUserLanguageList
$script:AddedZh = -not ($langs | Where-Object { $_.LanguageTag -like 'zh-Hans*' })
if ($AddedZh) { $langs.Add('zh-Hans-CN'); Set-WinUserLanguageList $langs -Force }
Check 'Microsoft Pinyin is an input method of pf' (@(Get-WinUserLanguageList | Where-Object { $_.InputMethodTips -match '0804:' }).Count -ge 1) "added=$AddedZh"
ClickRow 0
# Left Alt + Left Shift goes to the next input language, as a user's keys do.
for ($i = 0; $i -lt 2 -and [KeyIme]::Layout() -notmatch '804$'; $i++) {
  [G]::KeyDown(0xA4); [G]::KeyDown(0xA0); Start-Sleep -Milliseconds 60; [G]::KeyUp(0xA0); [G]::KeyUp(0xA4); Start-Sleep -Milliseconds 1000
}
$layout = [KeyIme]::Layout()
$heard = Count $script:Keys 'keys'
Key 0x44; Key 0x45; Key 0x20
Check 'with Microsoft Pinyin the fence still hears plain letters: no word is composed over it' ($layout -match '804$' -and (WaitEv $script:Keys "event: .*d e Space \| keys=$($heard + 3) ")) "$(Ev $script:Keys); layout $layout"
ClickRow 1
$ed = WaitWin 'PecoFence.Rename' 5
[G]::KeyDown(0x11); Key 0x41; [G]::KeyUp(0x11)
Key 0x44; Key 0x45; Start-Sleep -Milliseconds 400; Key 0x20; Start-Sleep -Milliseconds 400
Key 0x0D
$zh = WaitEv $script:Keys ' box=[^\x00-\x7F]+ ' 6
Check 'the box still takes Chinese' ($ed -ne [IntPtr]::Zero -and $zh) (Ev $script:Keys)
for ($i = 0; $i -lt 2 -and [KeyIme]::Layout() -match '804$'; $i++) {
  [G]::KeyDown(0xA4); [G]::KeyDown(0xA0); Start-Sleep -Milliseconds 60; [G]::KeyUp(0xA0); [G]::KeyUp(0xA4); Start-Sleep -Milliseconds 1000
}
if ($AddedZh) {
  $langs = Get-WinUserLanguageList
  $zhl = $langs | Where-Object { $_.LanguageTag -like 'zh-Hans*' }
  if ($zhl) { [void]$langs.Remove($zhl) }
  Set-WinUserLanguageList $langs -Force
}
Check 'pf''s languages are as before' (-not $AddedZh -or -not (Get-WinUserLanguageList | Where-Object { $_.LanguageTag -like 'zh-Hans*' })) ''

Case 'F5 stays PecoFence''s'
ClickRow 0
$heard = Count $script:Keys 'keys'
Key 0x74
$own = PfWaitLog 'reason="manual refresh"' 6
Start-Sleep -Milliseconds 800
Check 'F5 refreshes as in any fence, and the plugin is not told the key' ([bool]$own -and (Count $script:Keys 'keys') -eq $heard -and (Ev $script:Keys) -notmatch 'F5') (Ev $script:Keys)
Check 'no errors in the log' (@(PfLogErrors).Count -eq 0) ((PfLogErrors) -join ' | ')
