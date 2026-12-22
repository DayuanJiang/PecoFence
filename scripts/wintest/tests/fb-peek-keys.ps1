# Feedback #240: during a Peek opened by double Ctrl the search box has the keyboard, and the
# shortcuts for the file just clicked in a fence (Delete, F2, Ctrl+C / X / V, Enter, the arrows)
# went to the box. Every way of opening the Peek x every key, each with a file of its own; each
# check reads the outcome (the file gone, renamed, on the clipboard, opened; the icon that has
# the keyboard), never only a screenshot.
#   h   Ctrl+Alt+Space, no search box          ht  Ctrl+Alt+Space, then "k" typed (box showing)
#   d   double Ctrl (empty box showing)        dt  double Ctrl, then "k" typed
#   da  double Ctrl, the file clicked at once
#   s   Ctrl+Alt+Space, the empty box showing (打开速览时显示搜索框 on, the default since 0.5.7)
# run.sh --var Part=h,ht,d,dt,da,s picks some of them (default: all).
if (-not $Part) { $Part = 'h,ht,d,dt,da,s' }
$paths = @($Part -split '[ ,]+' | Where-Object { $_ })
$how = @{ h = 'Ctrl+Alt+Space, no search box'; ht = 'Ctrl+Alt+Space, text in the search box'; d = 'double Ctrl, empty search box'; dt = 'double Ctrl, text in the search box'; da = 'double Ctrl, clicked at once'; s = 'Ctrl+Alt+Space, empty search box' }
$keys = @('del', 'f2', 'copy', 'cut', 'paste', 'ent', 'arr1', 'arr2', 'type')

Case 'setup'
CloseWindows
Add-Type -AssemblyName System.Windows.Forms
Get-ChildItem $PfDesk -ErrorAction SilentlyContinue | Where-Object { $_.Name -match '^(k(h|ht|d|dt|da|s)-|pasted-)' } | Remove-Item -Force -ErrorAction SilentlyContinue
$made = @()
foreach ($p in $paths) { foreach ($k in $keys) { $f = "$PfDesk\k$p-$k.txt"; Set-Content $f "$p $k"; $made += $f } }
Set-Culture en-US
PfStart -Script (DumpScript 300 14 3000)
ClearFences | Out-Null
Pf fence create --title Keys --rect '660,30,900,560' | Out-Null
Start-Sleep -Seconds 2
Pf item move $made --to Keys | Out-Null
Start-Sleep -Seconds 2
$n = @(PfJson item list --fence Keys | Where-Object { $_ }).Count
Check 'the files are in the fence' ($n -eq $made.Count) "items=$n of $($made.Count)"
Start-Process notepad.exe -WorkingDirectory C:\pf
Start-Sleep -Seconds 2
$np = [G]::FindWindowW('Notepad', [NullString]::Value)
[L]::MoveWindow($np, 10, 40, 600, 500, $true) | Out-Null; Start-Sleep -Milliseconds 500

function Peeking() { $h = [G]::FindWindowW('PecoFence.PeekDimmer', [NullString]::Value); return ($h -ne [IntPtr]::Zero -and [G]::IsWindowVisible($h)) }
function EndPeek() {
  for ($i = 0; $i -lt 4 -and (Peeking); $i++) { [G]::Press(0x1B); Start-Sleep -Milliseconds 700 }
  $r = [G]::FindWindowW('PecoFence.Rename', [NullString]::Value)
  if ($r -ne [IntPtr]::Zero -and [G]::IsWindowVisible($r)) { [G]::Press(0x1B); Start-Sleep -Milliseconds 500 }
}
# The Peek opened the way $p says, from a Notepad in front (only the test's own clean one).
function OpenPeek($p) {
  EndPeek
  Get-Process notepad -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowTitle -like 'k*' -or $_.MainWindowTitle -like '`**' } | Stop-Process -Force
  Start-Sleep -Milliseconds 300
  $script:np = [G]::FindWindowW('Notepad', [NullString]::Value)
  if ($script:np -eq [IntPtr]::Zero) {
    Start-Process notepad.exe -WorkingDirectory C:\pf; Start-Sleep -Seconds 2
    $script:np = [G]::FindWindowW('Notepad', [NullString]::Value)
    [L]::MoveWindow($script:np, 10, 40, 600, 500, $true) | Out-Null; Start-Sleep -Milliseconds 500
  }
  TitleClick $script:np
  switch ($p) {
    'h' { PeekKey; Start-Sleep -Milliseconds 1200 }
    's' { PeekKey; Start-Sleep -Milliseconds 1200 }
    'ht' { PeekKey; Start-Sleep -Milliseconds 1200; [G]::Type('k'); Start-Sleep -Milliseconds 900 }
    'd' { DoubleCtrl; Start-Sleep -Milliseconds 1200 }
    'dt' { DoubleCtrl; Start-Sleep -Milliseconds 1200; [G]::Type('k'); Start-Sleep -Milliseconds 900 }
    'da' { DoubleCtrl; Start-Sleep -Milliseconds 200 }
  }
}
# Opens the Peek and clicks the file of key $k; false when the Peek or the file is not there.
function PeekAndClick($p, $k) {
  OpenPeek $p
  $pt = ItemPt 'Keys' "k$p-$k"
  if (-not $pt -or -not (Peeking)) { Log "no peek or no icon: peek=$(Peeking) pt=$pt"; return $false }
  [G]::Click($pt[0], $pt[1]); Start-Sleep -Milliseconds 700
  return (Peeking)
}
function WaitGone($path, $sec = 6) { for ($i = 0; $i -lt $sec * 5; $i++) { if (-not (Test-Path -LiteralPath $path)) { return $true }; Start-Sleep -Milliseconds 200 }; return $false }
function WaitThere($path, $sec = 6) { for ($i = 0; $i -lt $sec * 5; $i++) { if (Test-Path -LiteralPath $path) { return $true }; Start-Sleep -Milliseconds 200 }; return $false }
function Focused() { return "$(DumpVal (DumpOf 'Keys' 5) 'focused')" }

foreach ($p in $paths) {
  Case "opened by $($how[$p])"
  # 「双击 Ctrl」 replaces the key combination: the Ctrl+Alt+Space groups run with it off.
  $dc = if ($p -like 'd*') { 'true' } else { 'false' }
  Pf settings set peek.doubleCtrl $dc | Out-Null
  Pf settings set peek.showSearch "$($p -eq 's')".ToLower() | Out-Null; Start-Sleep -Milliseconds 800
  $box = $p -ne 'h'

  $ok = PeekAndClick $p 'del'
  if ($box) { $t0 = [M]::BoxText() }
  [G]::Press(0x2E)
  $gone = WaitGone "$PfDesk\k$p-del.txt"
  Check 'Delete sends the clicked file to the Recycle Bin' ($ok -and $gone) "clicked=$ok gone=$gone box='$([M]::BoxText())'"
  if ($box) { Check 'the search box stays open with its text' ((Peeking) -and [M]::BoxText() -eq $t0) "box='$([M]::BoxText())' was '$t0'" }
  # 0.5.1: Windows' hidden progress window of the delete has the keyboard for a moment, and the
  # Esc that ends this Peek would go to it (delete-then-key.ps1 is the test of that).
  Start-Sleep -Milliseconds 800

  $ok = PeekAndClick $p 'f2'
  [G]::Press(0x71); $rn = WaitWin 'PecoFence.Rename' 3
  if ($rn -ne [IntPtr]::Zero) { Start-Sleep -Milliseconds 300; [G]::Type("k$p-renamed"); Start-Sleep -Milliseconds 300; [G]::Press(0x0D) }
  $there = WaitThere "$PfDesk\k$p-renamed.txt" 5
  Check 'F2 renames the clicked file' ($ok -and $there) "clicked=$ok name box=$($rn -ne [IntPtr]::Zero) renamed=$there"

  [Windows.Forms.Clipboard]::Clear()
  $ok = PeekAndClick $p 'copy'
  Chord 0x11 0x43; Start-Sleep -Milliseconds 800
  $c = @(ClipFiles) -join ' | '
  Check 'Ctrl+C copies the clicked file' ($ok -and $c -like "*k$p-copy.txt" -and (ClipEffect) -ne 2) "clipboard=$c effect=$(ClipEffect)"

  [Windows.Forms.Clipboard]::Clear()
  $ok = PeekAndClick $p 'cut'
  Chord 0x11 0x58; Start-Sleep -Milliseconds 800
  $c = @(ClipFiles) -join ' | '
  Check 'Ctrl+X cuts the clicked file' ($ok -and $c -like "*k$p-cut.txt" -and (ClipEffect) -eq 2) "clipboard=$c effect=$(ClipEffect)"

  # A file from outside the desktop on the clipboard: Ctrl+V after a click in the fence.
  $src = "$PfRun\pasted-$p.txt"; Set-Content $src 'pasted'
  $list = New-Object Collections.Specialized.StringCollection; $list.Add($src) | Out-Null
  [Windows.Forms.Clipboard]::SetFileDropList($list)
  $ok = PeekAndClick $p 'paste'
  Chord 0x11 0x56
  $there = WaitThere "$PfDesk\pasted-$p.txt" 6
  Check 'Ctrl+V pastes into the clicked fence' ($ok -and $there) "clicked=$ok pasted=$there box='$([M]::BoxText())'"
  Start-Sleep -Milliseconds 800
  [Windows.Forms.Clipboard]::Clear()

  $ok = PeekAndClick $p 'arr1'
  $f0 = Focused
  [G]::Press(0x27); Start-Sleep -Milliseconds 600
  $f1 = Focused
  Check 'Right moves to the icon beside the clicked one' ($ok -and $f0 -like "*k$p-arr1*" -and $f1 -like "*k$p-arr2*") "focused $f0 -> $f1"

  if ($box) {
    # Typing is for the box again, and then its keys are too.
    $ok = PeekAndClick $p 'type'
    $t0 = [M]::BoxText()
    [G]::Type('q'); Start-Sleep -Milliseconds 600
    $t1 = [M]::BoxText()
    [G]::Press(0x08); Start-Sleep -Milliseconds 500
    $t2 = [M]::BoxText()
    Check 'a letter typed after the click goes into the box, Backspace takes it out' ($ok -and $t1 -eq ($t0 + 'q') -and $t2 -eq $t0) "box '$t0' -> '$t1' -> '$t2'"
    Check 'the clicked file is still there' (Test-Path "$PfDesk\k$p-type.txt") ''
  }

  $ok = PeekAndClick $p 'ent'
  [G]::Press(0x0D); Start-Sleep -Seconds 2
  $t = NotepadTitles
  Check 'Enter opens the clicked file' ($ok -and $t -like "*k$p-ent*") "notepad=$t"
  Check 'and the Peek ends' (-not (Peeking)) ''
  Shot "after-$p"
}

Case 'end'
EndPeek
Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force
Pf settings set peek.doubleCtrl false | Out-Null
[Windows.Forms.Clipboard]::Clear()