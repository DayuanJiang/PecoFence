# 插件的轻量层, a light plugin's boxes with an input method (PecoFence 0.5.7): Chinese typed with
# Microsoft Pinyin into a one-line box at top level and into one inside a container, with the
# kit's test plugin assets/plugin-input-ime/ime (it writes what it hears as code points).
#   a syllable typed: the word is composed in the box, the plugin hears no "input" meanwhile;
#   Space takes the first candidate: one "input" with the Chinese text;
#   the plugin's new views arrive while a second word is composed: the composition stays and
#   the box keeps its text;
#   Enter 60 ms after a commit: the "input" with the word, then the box's "text".
# The boxes are typed in on the fence itself (the default since 0.5.7). The first two checks run
# once more on the popup with Windows' edit control, opened as it opens while a screen reader
# runs (the steps set Windows' flag for one).
# The pf user's language list gets zh-Hans-CN for the run and loses it again at the end (as
# fb-peek-keys-ime.ps1). A box whose input method is hung (every key waits 10 s and arrives as
# a plain letter in every program) fails the first check: box.sh ime-reset <box>.
#   run.sh --bin target/wintest-bin-debug tests/plugin-input-ime.ps1
$Assets = 'C:\pf\kit\assets\plugin-input-ime'
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Kl {
  [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] static extern IntPtr GetKeyboardLayout(uint tid);
  public static string Layout() { uint pid; uint tid = GetWindowThreadProcessId(GetForegroundWindow(), out pid); return ((long)GetKeyboardLayout(tid) & 0xFFFF).ToString("x4"); }
}
'@
function Ev([string]$fid) { return "$(@((FenceOut $fid) -split [char]10 | Where-Object { $_ -like 'event:*' })[0])".TrimEnd() }
function Num([string]$fid, [string]$name) { if ((Ev $fid) -match "\b$name=(\d+)") { return [int]$Matches[1] }; return -1 }
function Seq([string]$fid) { if ((Ev $fid) -match ' seq=([it]*) ') { return $Matches[1] }; return '?' }
function WaitEv([string]$fid, $pattern, $sec = 8) {
  for ($n = 0; $n -lt $sec * 5; $n++) { if ((Ev $fid) -match $pattern) { return $true }; Start-Sleep -Milliseconds 200 }
  return $false
}
function CellRects($w) {
  $v = DumpVal $w 'script_cells'
  if (-not $v -or $v -eq '-') { return @() }
  return @($v -split ';' | ForEach-Object { $pair = $_ -split ':'; $n = $pair[1] -split ','
    [pscustomobject]@{ i = [int]$pair[0]; l = [double]$n[0]; t = [double]$n[1]; r = [double]$n[2]; b = [double]$n[3] } })
}
function Hit($row, $cell = 0) { $w = DumpOf 'Ime' 5; return @(CellRects $w | Where-Object { $_.i -eq $row * 100 + $cell }) | Select-Object -First 1 }
function Mid($r) {
  $w = DumpOf 'Ime' 5
  return @([int]($w.l + [double](DumpVal $w 'content_x') + ($r.l + $r.r) / 2), [int]($w.t + [double](DumpVal $w 'content_y') + ($r.t + $r.b) / 2))
}
function ClickAt($r) { $p = Mid $r; [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 400; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 600 }
# Letters as virtual keys, as a keyboard's (the input method composes them; a Unicode character
# would pass it by).
function Keys([string]$letters) { foreach ($ch in $letters.ToUpper().ToCharArray()) { [G]::Press([uint16][int]$ch); Start-Sleep -Milliseconds 120 } }
# Win+Space until the window in front types Chinese (PRC), and back.
function ChineseLayout() {
  for ($i = 0; $i -lt 3 -and [Kl]::Layout() -ne '0804'; $i++) { [G]::KeyDown(0x5B); [G]::Press(0x20); [G]::KeyUp(0x5B); Start-Sleep -Milliseconds 1200 }
  return [Kl]::Layout()
}
function EnglishLayout() {
  for ($i = 0; $i -lt 3 -and [Kl]::Layout() -eq '0804'; $i++) { [G]::KeyDown(0x5B); [G]::Press(0x20); [G]::KeyUp(0x5B); Start-Sleep -Milliseconds 1200 }
}
function Hex([string]$s) { return (@($s.ToCharArray() | ForEach-Object { '{0:x}' -f [int]$_ }) -join ',') }
# The box that is open: on the fence itself, or (Popup) the popup with Windows' edit control.
$script:Popup = $false
function BoxOpened() { if ($script:Popup) { return (WaitWin 'PecoFence.Rename' 5) -ne [IntPtr]::Zero }; return [bool](OwnBox 'Ime' 5) }
function BoxIsOpen() { if ($script:Popup) { return @([W]::Tops('PecoFence.Rename')).Count -gt 0 }; return [bool](OwnBox 'Ime' 1) }
function BoxClosed() { if ($script:Popup) { return (WaitGoneWin 'PecoFence.Rename' 3) }; return (NoOwnBox 'Ime' 3) }
# What the open box holds beside the word that is being composed, as code points ('' for
# nothing, '?' without a box): the popup's edit control keeps a composition out of its text,
# the fence's own box names the part that is composed.
function BoxHex() {
  if ($script:Popup) {
    $ed = @([W]::Tops('PecoFence.Rename'))
    if ($ed.Count -eq 0) { return '?' }
    $e = [M]::FindWindowExW($ed[0], [IntPtr]::Zero, 'Edit', [NullString]::Value)
    if ($e -eq [IntPtr]::Zero) { return '?' }
    return (Hex ([W]::Text($e)))
  }
  $w = DumpOf 'Ime' 3
  if (-not (DumpVal $w 'box')) { return '?' }
  $units = @("$(DumpVal $w 'box_text')" -split ',' | Where-Object { $_ -and $_ -ne '-' })
  if ("$(DumpVal $w 'box_comp')" -match '^(\d+)\.\.(\d+)$') {
    $from = [int]$Matches[1]; $to = [int]$Matches[2]
    $units = @(0..[math]::Max(0, $units.Count - 1) | Where-Object { $_ -lt $units.Count -and ($_ -lt $from -or $_ -ge $to) } | ForEach-Object { $units[$_] })
  }
  return ($units -join ',')
}
# A word is being composed (the popup cannot tell: its edit control only keeps it out of its text).
function Composes() { if ($script:Popup) { return $true }; return (OwnBoxComp 'Ime') -match '^\d' }
# Does the box's own Microsoft Pinyin compose at all? "nihao" and Space in Notepad give 你好.
function PinyinInNotepad() {
  Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force
  Start-Process notepad
  $np = WaitWin 'Notepad' 10
  [L]::MoveWindow($np, 700, 300, 500, 300, $true) | Out-Null
  Start-Sleep -Milliseconds 800
  [G]::Click(950, 480); Start-Sleep -Milliseconds 500
  $layout = ChineseLayout
  $e = [M]::FindWindowExW($np, [IntPtr]::Zero, 'Edit', [NullString]::Value)
  $text = ''
  foreach ($try in 1..2) {
    Keys 'nihao'; [G]::Press(0x20)
    $sw = [Diagnostics.Stopwatch]::StartNew()
    while ($sw.ElapsedMilliseconds -lt 4000 -and $text -notmatch '你好') {
      Start-Sleep -Milliseconds 200
      $res = [IntPtr]::Zero
      $answered = [G]::SendMessageTimeoutW($np, 0, [IntPtr]0, [IntPtr]0, 2, 1000, [ref]$res) -ne [IntPtr]::Zero
      if ($answered -and $e -ne [IntPtr]::Zero) { $text = [W]::Text($e) }
    }
    if ($text -match '你好') { break }
    # Pinyin remembers its English mode (the tray's 英): empty the window, a Shift tap, once more.
    Chord 0x11 0x41; [G]::Press(0x08); Start-Sleep -Milliseconds 300; [G]::Press(0x10); Start-Sleep -Milliseconds 700
  }
  EnglishLayout
  Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force
  Start-Sleep -Milliseconds 500
  return @{ text = $text; layout = $layout }
}
# The four checks on the box of row $row, whose id is $id; the second word $word2 is typed as $keys2.
# Short: the first two only, then Enter closes the box.
function Round([string]$what, [int]$row, [string]$id, [string]$keys2, [string]$word2, [switch]$Short) {
  trap { PfTrap $_; continue }
  $fid = $script:F
  ClickAt (Hit $row)
  $ed = BoxOpened
  $layout = ChineseLayout
  # A syllable: the letters stand in the composition, the box's text is as before.
  $composed = $false; $tries = ''; $i0 = 0
  foreach ($try in 1..3) {
    $i0 = Num $fid 'inputs'
    Keys 'nihao'; Start-Sleep -Milliseconds 1200
    $during = BoxHex
    $tries += "try $try, the box holds '$during' while the syllable is typed; "
    if ($during -eq '' -and (Composes)) { $composed = $true; break }
    # Pinyin in its English mode: the letters went into the box. It is emptied, a Shift tap
    # switches Pinyin to Chinese, and the syllable is typed again.
    Chord 0x11 0x41; [G]::Press(0x08); Start-Sleep -Milliseconds 400; [G]::Press(0x10); Start-Sleep -Milliseconds 900
  }
  Shot "$id-composing"
  Start-Sleep -Milliseconds 600
  $i1 = Num $fid 'inputs'
  Check "$($what): a syllable typed with Microsoft Pinyin is composed in the box, and the plugin hears no input meanwhile" ($ed -and $layout -eq '0804' -and $composed -and $i1 -eq $i0) "layout $layout; $tries inputs $i0 -> $i1; $(Ev $fid)"
  # Space takes the first candidate.
  [G]::Press(0x20)
  $heard = WaitEv $fid "event: input $id=4f60,597d \|" 8
  Start-Sleep -Milliseconds 600
  $i2 = Num $fid 'inputs'
  Check "$($what): Space puts the word into the box: one input with the Chinese text" ($heard -and $i2 -eq $i0 + 1 -and (BoxHex) -eq '4f60,597d') "inputs $i0 -> $i2; the box holds $(BoxHex); $(Ev $fid)"
  if ($Short) { [G]::Press(0x0D); BoxClosed | Out-Null; return }
  # A second word, and the plugin's views that come while it is composed.
  $n0 = Num $fid 'n'
  Keys $keys2; Start-Sleep -Milliseconds 2800
  $n1 = Num $fid 'n'; $i3 = Num $fid 'inputs'
  $open = BoxIsOpen
  $kept = BoxHex
  Shot "$id-composing-over-views"
  $seq = Seq $fid
  # Space commits it and Enter follows 60 ms later, sooner than a person's next key. With no
  # time between the two keys Windows' input method loses the race now and then on a box (7
  # of 240 rounds: the Enter reaches the box before the word, 5, or is taken by the input
  # method, 2; Notepad lost the Enter once in 200 rounds); with 60 ms, none of 110.
  [G]::Press(0x20); Start-Sleep -Milliseconds 60; [G]::Press(0x0D)
  $both = "4f60,597d,$(Hex $word2)"
  $text = WaitEv $fid "event: text $id=$both \|" 8
  $gone = BoxClosed
  Check "$($what): the plugin's new views come while a second word is composed: the composition stays and the box keeps its text" ($open -and $n1 -ge $n0 + 2 -and $i3 -eq $i2 -and $kept -eq '4f60,597d' -and $text) "n $n0 -> $n1; inputs $i2 -> $i3; the box held $kept and was open: $open; $(Ev $fid)"
  Check "$($what): Enter 60 ms after the commit: the input with the word, then the box's text" ($text -and $gone -and (Seq $fid) -eq "$($seq)it" -and (Ev $fid) -match " $id=$both ") "the order of events $seq -> $(Seq $fid); $(Ev $fid); the box is closed: $gone"
}

Case 'setup'
CloseWindows
$langs = Get-WinUserLanguageList
$script:AddedZh = -not ($langs | Where-Object { $_.LanguageTag -like 'zh-Hans*' })
# Pinyin starts in its Chinese mode.
New-Item -Path 'HKCU:\Software\Microsoft\InputMethod\Settings\CHS' -Force | Out-Null
Set-ItemProperty 'HKCU:\Software\Microsoft\InputMethod\Settings\CHS' -Name 'Default Mode' -Value 0 -Type DWord
if ($script:AddedZh) { $langs.Add('zh-Hans-CN'); Set-WinUserLanguageList $langs -Force }
Check 'Microsoft Pinyin is an input method of pf' (@(Get-WinUserLanguageList | Where-Object { $_.InputMethodTips -match '0804:' }).Count -ge 1) "added=$($script:AddedZh)"
$np = PinyinInNotepad
$script:Works = $np.text -match '你好'
Check 'Notepad takes Chinese from Microsoft Pinyin (the box''s input method works)' $script:Works "Notepad holds $(Hex $np.text) (code points), layout $($np.layout)"
PfPlacePlugin "$Assets\ime" 'ime'
PfStart -Lang en -Script (DumpScript 400 30 3000) -LogLevel 'pecofence=debug'
Pf settings set tools.enabled true | Out-Null
Pf settings set theme light | Out-Null
ClearFences | Out-Null
$script:F = PfPluginFence 'Ime' '60,20,420,320' 'ime'
Check 'the test plugin runs and its view shows' (WaitEv $script:F 'event: - \| n=\d+ inputs=0 seq= q= c= end' 15) (Ev $script:F)
ParkMouse; Start-Sleep -Seconds 1
Check 'the two boxes are drawn: one at top level, one inside the card' ((Hit 1) -and (Hit 4) -and (Hit 4).l -gt (Hit 1).l + 40 -and (Hit 4).t -gt (Hit 1).b) (DumpVal (DumpOf 'Ime' 5) 'script_cells')

Case 'a box at top level'
if ($script:Works) { Round 'a box at top level' 1 'q' 'shijie' '世界' } else { Log 'the box''s input method does not compose: the checks are left out' }

Case 'a box inside a container'
if ($script:Works) { Round 'a box inside a container' 4 'c' 'zhongguo' '中国' } else { Log 'the box''s input method does not compose: the checks are left out' }

Case 'the popup, as it opens while a screen reader runs'
if ($script:Works) {
  EnglishLayout
  ClickAt (Hit 5); WaitEv $script:F 'event: click reset \|' 5 | Out-Null
  # Windows' flag for a screen reader (SPI_SETSCREENREADER): a box opens as the popup then.
  [G]::SystemParametersInfoW(0x47, 1, [NullString]::Value, 2) | Out-Null
  $script:Popup = $true
  Round 'the popup' 1 'q' '' '' -Short
  $script:Popup = $false
  [G]::SystemParametersInfoW(0x47, 0, [NullString]::Value, 2) | Out-Null
} else { Log 'the box''s input method does not compose: the checks are left out' }

Case 'the box of a script fence'
if ($script:Works) {
  # A script that keeps running and prints a new screen every 0.7 s; what it reads goes to a file.
  Set-Content "$PfRun\typed.ps1" -Encoding UTF8 -Value @'
# <pecofence.type>streamable</pecofence.type>
# <pecofence.title>Typed</pecofence.title>
$in = New-Object IO.StreamReader([Console]::OpenStandardInput(), [Text.Encoding]::UTF8)
$read = $in.ReadLineAsync(); $n = 0; $v = ''; $log = Join-Path $env:PECOFENCE_DATA 'got.txt'
while ($true) {
  if ($read.IsCompleted) {
    if ($null -eq $read.Result) { break }
    Add-Content $log -Encoding UTF8 -Value $read.Result
    if ($read.Result -match '^name:(.*)$') { $v = "$(ConvertFrom-Json $Matches[1])" }
    $read = $in.ReadLineAsync()
  }
  $n++; '~~~'; "n=$n"; ":: Name | action=name input=$([uri]::EscapeDataString($v)) fill=true :: Go | action=go"
  Start-Sleep -Milliseconds 700
}
'@
  Pf fence create --script "$PfRun\typed.ps1" --rect '500,20,320,160' | Out-Null
  Start-Sleep -Seconds 4; FenceIds; $sid = $script:Id['Typed']
  $w = DumpOf 'Typed' 5; $box = @(CellRects $w | Sort-Object l)[0]
  $at = @([int]($w.l + [double](DumpVal $w 'content_x') + ($box.l + $box.r) / 2), [int]($w.t + [double](DumpVal $w 'content_y') + ($box.t + $box.b) / 2))
  [G]::Click($at[0], $at[1]); $open = [bool](OwnBox 'Typed' 5); $layout = ChineseLayout
  $composed = $false; $n0 = 0; $n1 = 0
  foreach ($try in 1..3) {
    if ((FenceOut $sid) -match 'n=(\d+)') { $n0 = [int]$Matches[1] }
    Keys 'nihao'; Start-Sleep -Milliseconds 1600
    if ((FenceOut $sid) -match 'n=(\d+)') { $n1 = [int]$Matches[1] }
    if ((OwnBoxComp 'Typed') -match '^\d') { $composed = $true; break }
    Chord 0x11 0x41; [G]::Press(0x08); Start-Sleep -Milliseconds 400; [G]::Press(0x10); Start-Sleep -Milliseconds 900
  }
  Shot 'script-composing'
  Check 'a script''s box: a syllable is composed in it while the script prints new screens' ($open -and $composed -and $n1 -ge $n0 + 2) "open=$open layout=$layout composed=$composed n=$n0,$n1"
  [G]::Press(0x20); Start-Sleep -Milliseconds 500; $held = OwnBoxText 'Typed'; [G]::Press(0x0D); Start-Sleep -Milliseconds 1500
  $got = "$(Get-Content (Join-Path "$PfApp\config\scripts-data" "$sid\got.txt") -Encoding UTF8 -ErrorAction SilentlyContinue)"
  Check 'a script''s box: Space puts the word in, Enter sends it to the script' ($held -eq '4f60,597d' -and $got -eq 'name:"你好"') "held=$held got=$(Hex $got)"
} else { Log 'the box''s input method does not compose: the checks are left out' }

Case 'the end'
EnglishLayout
Check 'no errors in the log' (@(PfLogErrors).Count -eq 0) ((PfLogErrors) -join ' | ')
PfQuit
if ($script:AddedZh) {
  $l = Get-WinUserLanguageList
  $keep = New-WinUserLanguageList ($l[0].LanguageTag)
  foreach ($x in $l) { if ($x.LanguageTag -notlike 'zh-Hans*' -and $x.LanguageTag -ne $l[0].LanguageTag) { $keep.Add($x.LanguageTag) } }
  Set-WinUserLanguageList $keep -Force
}
