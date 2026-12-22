# A Peek opened with a key while a window of Windows' own shell is in front (the Start menu, Search, the notification
# center, Quick settings). Windows refuses such a program the foreground there, so the Peek had no keyboard: Esc closed
# the Start menu first and the Peek sometimes stayed. The shell window closes for the Peek now.
#   Part S  first of all, with nothing clicked: on a box just signed in a window of the shell that shows nothing often
#           has the keyboard (StartAndCortanaFocusHoldingTank, or Search's hidden window); the hotkey's Peek gets it
#           (a row without a check when the desktop is in front)
#   Part H  the Peek's hotkey with each of them in front; with Notepad in front (control: nothing is closed); with the
#           Start menu opened over Notepad (the Peek stays, Esc gives Notepad the keyboard back); with text typed into
#           the Start menu; with Widgets in front where the box has them; with a toast in front, which stays (a row
#           without a check: Esc does not close a toast, the Peek has no keyboard there, as before)
#   Part K  the hotkey's keys held 0.4 s (the Start menu closes when they are up) and 1.5 s (it stays, as before:
#           with Ctrl or Alt down an Esc would be another shortcut of Windows)
#   Part D  Ctrl twice with the Start menu and with Search in front: the search box has the keyboard, typed letters
#           are in it
#   Part T  the tray icon right-clicked with the Start menu in front, Settings chosen: the press closes the Start menu
#           (nothing is sent to it), the menu and Settings have the keyboard
#   Part O  the fences stand over the Peek's dimmer after the Peek took the keyboard from the Start menu: Rounds
#           openings (5; --var Rounds=N), each with the window under a point on a fence's title read; and the dimmer
#           raised to the top of its band from outside, as Windows raises it when it makes it the foreground window
#           once more without a change of the focus (1 opening in 120 had the dimmer over the fences that way, and a
#           click on a fence ended the Peek): the fences are over it again 300 ms later
#   Known, Windows 11 preview build 26300: the first Start menu of a session closes at the Esc and Windows leaves
#   the foreground on its hidden window; it gives it to no program until a click (the log: got=false same_window=true
#   with hidden_at). The Peek is open without the keyboard there, as in 0.5.5. Such a case checks that state instead
#   (the Start menu has closed, the hotkey closes the Peek, a click on a fence gives the Peek the keyboard and Esc
#   closes it) and runs once more: from the second Start menu on the case holds.
#   run.sh peek-shell-front.ps1 [--var Part=SHKDTO] [--var Rec=before|after]   (Rec: a recording of the Start menu case)
trap { PfTrap $_; continue }
if (-not $Part) { $Part = 'SHKDTO' }
if (-not $Rounds) { $Rounds = 5 }
$Rounds = [int]$Rounds
$script:PsRows = @()
Add-Type -TypeDefinition @'
using System; using System.Text; using System.Runtime.InteropServices;
public static class PsWin {
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr FindWindowW(string cls, string title);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr FindWindowExW(IntPtr parent, IntPtr after, string cls, string title);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr SendMessageW(IntPtr h, uint m, IntPtr w, StringBuilder l);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
  public struct RECT { public int L, T, R, B; }
  // A point on the title of a fence that stands in a column (the desktop's own fence is as wide as the screen).
  public static int[] FenceTitle() {
    IntPtr h = IntPtr.Zero;
    while ((h = FindWindowExW(IntPtr.Zero, h, "PecoFence.Fence", null)) != IntPtr.Zero) {
      RECT r; if (!IsWindowVisible(h) || !GetWindowRect(h, out r)) continue;
      if (r.R - r.L > 120 && r.R - r.L < 700 && r.B - r.T > 60) return new int[] { r.L + 50, r.T + 14 };
    }
    return null;
  }
  [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
  [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(POINT p);
  [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr h, uint f);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern IntPtr GetWindow(IntPtr h, uint cmd);
  [DllImport("user32.dll")] static extern IntPtr GetTopWindow(IntPtr h);
  [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int cx, int cy, uint flags);
  static string Cls(IntPtr h) { StringBuilder s = new StringBuilder(128); GetClassNameW(h, s, 128); return s.ToString(); }
  // The class of the top-level window under a point.
  public static string At(int x, int y) { POINT p; p.X = x; p.Y = y; return Cls(GetAncestor(WindowFromPoint(p), 2)); }
  // PecoFence's visible top-level windows from the top down: F a fence, D the Peek's dimmer, o another.
  public static string Order() {
    StringBuilder s = new StringBuilder(); IntPtr h = GetTopWindow(IntPtr.Zero); int n = 0;
    while (h != IntPtr.Zero && n < 400) { n++;
      if (IsWindowVisible(h)) { string c = Cls(h); if (c == "PecoFence.Fence") s.Append('F'); else if (c == "PecoFence.PeekDimmer") s.Append('D'); else if (c.StartsWith("PecoFence.")) s.Append('o'); }
      h = GetWindow(h, 2); }
    return s.ToString();
  }
  // The window goes to the top of its band without being activated.
  public static bool Raise(IntPtr h) { return SetWindowPos(h, IntPtr.Zero, 0, 0, 0, 0, 0x0013); }
  public static string BoxText() {
    IntPtr box = FindWindowW("PecoFence.PeekSearch", null); if (box == IntPtr.Zero) return "(no box)";
    IntPtr edit = FindWindowExW(box, IntPtr.Zero, "Edit", null); if (edit == IntPtr.Zero) return "(no edit)";
    StringBuilder s = new StringBuilder(256); SendMessageW(edit, 0x000D, (IntPtr)256, s); return s.ToString();
  }
}
'@
function PsLog() { return @(Get-Content (PfLogPath) -Encoding UTF8 -ErrorAction SilentlyContinue) }
function PsPeekOn() { $h = [G]::FindWindowW('PecoFence.PeekDimmer', [NullString]::Value); return ($h -ne [IntPtr]::Zero -and [G]::IsWindowVisible($h)) }
# A window of Windows' shell that keeps the foreground (the taskbar and the desktop are ordinary windows).
function PsShell([string]$fg) { return $fg -match 'CoreWindow|ControlCenterWindow|WindowsDashboard' }
function PsWinChord([int]$vk) { [G]::KeyDown(0x5B); Start-Sleep -Milliseconds 40; [G]::Press($vk); Start-Sleep -Milliseconds 40; [G]::KeyUp(0x5B) }
function PsNotepad() {
  Start-Process notepad.exe -WorkingDirectory C:\pf; Start-Sleep -Seconds 2
  $nh = @(Get-Process notepad -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne [IntPtr]::Zero } | Select-Object -First 1 | ForEach-Object { $_.MainWindowHandle })
  if ($nh.Count) { TitleClick $nh[0] }
}
function PsToast() {
  [void][Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime]
  [void][Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom.XmlDocument, ContentType = WindowsRuntime]
  $x = New-Object Windows.Data.Xml.Dom.XmlDocument
  $x.LoadXml('<toast><visual><binding template="ToastGeneric"><text>peek-shell-front</text><text>a toast in front</text></binding></visual></toast>')
  $t = New-Object Windows.UI.Notifications.ToastNotification $x
  [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe').Show($t)
}
function PsChevron() {
  $tray = [Windows.Automation.AutomationElement]::FromHandle([G]::FindWindowW('Shell_TrayWnd', [NullString]::Value))
  $all = @($tray.FindAll([Windows.Automation.TreeScope]::Descendants, [Windows.Automation.Condition]::TrueCondition))
  if ($all | Where-Object { $_.Current.Name -match '^PecoFence' -and $_.Current.Name -notmatch 'running window' -and (OnScreen $_) }) { return $null }
  $c = $all | Where-Object { $_.Current.Name -match 'hidden icons|chevron' -and (OnScreen $_) } | Select-Object -First 1
  if ($c) { return $c.Current.BoundingRectangle }
  return $null
}
function PsFront([string]$f) {
  CloseWindows; [G]::Click(700, 500); Start-Sleep -Milliseconds 500
  switch ($f) {
    'start' { [G]::Press(0x5B) }
    'search' { PsWinChord 0x53 }
    'notify' { PsWinChord 0x4E }
    'quick' { PsWinChord 0x41 }
    'notepad' { PsNotepad }
    'notepad-start' { PsNotepad; [G]::Press(0x5B) }
    'start-typed' { [G]::Press(0x5B); Start-Sleep -Milliseconds 1200; [G]::Type('abc') }
    'widgets' { PsWinChord 0x57; Start-Sleep -Seconds 2 }
    # Windows gives a toast the foreground when the window in front closes.
    'toast' { PsNotepad; try { PsToast } catch { Log "no toast: $_" }; Start-Sleep -Milliseconds 1500; CloseWindows }
  }
  Start-Sleep -Milliseconds 1300
}
# What the log says of the key-opened Peek since line $from.
function PsClaim([int]$from) {
  $new = @(PsLog | Select-Object -Skip $from)
  $claim = "$(@($new -match 'peek opened by a key: the keyboard') | Select-Object -Last 1)"
  $how = if ($claim -match 'claim=(\w+)') { $Matches[1] } else { 'no line' }
  $esc = "$(@($new -match 'was in front and got Esc.* got=true') | Select-Object -Last 1)"
  $stayed = "$(@($new -match 'was in front and got Esc.* got=false') | Select-Object -Last 1)"
  $ms = if ($esc -match 'keys_ms=(\d+) escapes=(\d+).* got_ms=(\d+)') { "keys up after $($Matches[1]) ms, $($Matches[2]) Esc, closed after $($Matches[3]) ms" } elseif ($stayed -match 'escapes=(\d+)') { "$($Matches[1]) Esc, the window stayed" } else { 'no Esc sent' }
  # The window got the Esc, went away and still has the foreground (see "Known" at the top).
  $kept = @($new -match 'was in front and got Esc.* hidden_at=Some\(\d+\).* got=false same_window=true').Count -gt 0
  return @{ how = $how; ms = $ms; kept = $kept; closed = @($new -match 'was in front and got Esc').Count; ended = "$(@($new -match 'peek ending reason=') | Select-Object -Last 1)" -replace '.*reason=', '' }
}
function PsEnd() {
  if (PsPeekOn) { PeekKey; Start-Sleep -Milliseconds 800 }
  if (PsShell (Fg)) { [G]::Press(0x1B); Start-Sleep -Milliseconds 500 }
}

# The known state (see the top), entered with the Peek open and the person's Esc already pressed: what is checked
# there. $script:PsAgain says whether the case is to run once more.
$script:PsKeptSeen = @{}; $script:PsAgain = $false
function PsKept([string]$what, [bool]$peekOpen) {
  $fgh = [L]::GetForegroundWindow(); $fg = Fg; $shows = [W]::Shows($fgh)
  $on0 = PsPeekOn
  if ($on0) { PeekKey; Start-Sleep -Milliseconds 900 }
  $offKey = -not (PsPeekOn)
  PeekKey
  $peek = $false; for ($i = 0; $i -lt 60 -and -not $peek; $i++) { $peek = PsPeekOn; if (-not $peek) { Start-Sleep -Milliseconds 50 } }
  Start-Sleep -Milliseconds 1200
  $fg3 = Fg
  $at = [PsWin]::FenceTitle()
  if ($at) { [G]::Click($at[0], $at[1]); Start-Sleep -Milliseconds 700 }
  $fg4 = Fg; $on4 = PsPeekOn
  [G]::Press(0x1B); Start-Sleep -Milliseconds 1200
  $on5 = PsPeekOn; $fg5 = Fg
  PsEnd
  $row = "$what | known: Windows left the foreground on its closed window ($fg; on screen: $shows) | Peek open: $peekOpen, after the person's Esc: $on0 | the hotkey closes it: $offKey | opened again, in front: $fg3 | after a click on a fence's title: Peek open $on4, in front $fg4 | after Esc: Peek open $on5, in front $fg5"
  Log $row; $script:PsRows += $row
  Check "$what known state: the shell window has closed and the Peek is open" ($peekOpen -and -not $shows) "Peek open: $peekOpen; in front: $fg, on screen: $shows"
  Check "$what known state: the hotkey closes the Peek" $offKey "Peek open after the hotkey: $(-not $offKey)"
  Check "$what known state: a click on a fence gives the Peek the keyboard, and Esc closes it" ($peek -and $at -and $on4 -and $fg4 -match 'PecoFence' -and -not $on5) "opened again: $peek; fence found: $([bool]$at); after the click: Peek open $on4, in front $fg4; after Esc: Peek open $on5, in front $fg5"
  $script:PsAgain = -not $script:PsKeptSeen[$what]; $script:PsKeptSeen[$what] = $true
}

if (PfAlive) { PfQuit }
Remove-Item -Recurse -Force "$PfApp\config" -ErrorAction SilentlyContinue
foreach ($i in 1..3) { [IO.File]::WriteAllText("$PfDesk\ps-doc$i.txt", "x $i") }
PfStart -Lang ''
$null = PfWaitLog 'startup done ms=' 30
Start-Sleep -Seconds 3

if ($Part -match 'S') {
  Case 'S the hotkey with nothing clicked since the job began'
  $fg0 = Fg; $from = (PsLog).Count
  if ($fg0 -match 'StartAndCortanaFocusHoldingTank|CoreWindow') {
    PeekKey
    $peek = $false; for ($i = 0; $i -lt 60 -and -not $peek; $i++) { $peek = PsPeekOn; if (-not $peek) { Start-Sleep -Milliseconds 50 } }
    Start-Sleep -Milliseconds 1500
    $fg1 = Fg
    [G]::Press(0x1B); Start-Sleep -Milliseconds 1200
    $on2 = PsPeekOn; $fg2 = Fg
    $new = @(PsLog | Select-Object -Skip $from)
    $how = if ("$(@($new -match 'peek opened by a key: the keyboard') | Select-Object -Last 1)" -match 'claim=(\w+)') { $Matches[1] } else { 'no line' }
    if ((PsClaim $from).kept) { PsKept 'S' $peek | Out-Null } else {
    PsEnd
    $row = "S | in front at the job's start: $fg0 | Peek opened: $peek | 1.5 s later in front: $fg1 | the keyboard: $how | after Esc: Peek open $on2, in front $fg2"
    Log $row; $script:PsRows += $row
    Check 'S the Peek opens and has the keyboard, and Esc closes it' ($peek -and $fg1 -match 'PecoFence' -and -not $on2) "in front before: $fg0; with the Peek: $fg1; $how; Peek open after Esc: $on2"
    }
  } else {
    $row = "S | skipped: an ordinary window is in front at the job's start ($fg0)"
    Log $row; $script:PsRows += $row
  }
}

if ($Rec) {
  . C:\pf\kit\rec.ps1
  Case "the Start menu case, recorded ($Rec)"
  CloseWindows; [G]::Click(700, 500); Start-Sleep -Milliseconds 800
  RecStart "peek-start-$Rec" -X 0 -Y 0 -W 1600 -H 900 -Fps 12
  Start-Sleep -Milliseconds 600
  RecMark 'Open the Start menu'; [G]::Press(0x5B); Start-Sleep -Milliseconds 1800
  RecMark 'Press the Peek shortcut'; PeekKey; Start-Sleep -Milliseconds 2200
  RecMark 'Press Esc'; [G]::Press(0x1B); Start-Sleep -Milliseconds 2200
  RecStop
  Log "recorded: Peek still open: $(PsPeekOn); in front: $(Fg)"
  PsEnd
}

if ($Part -match 'H') {
  $cases = New-Object Collections.ArrayList; [void]$cases.AddRange(@('start', 'search', 'notify', 'quick', 'notepad', 'notepad-start', 'start-typed', 'widgets', 'toast'))
  for ($ci = 0; $ci -lt $cases.Count; $ci++) {
    $f = $cases[$ci]
    Case "H the Peek's hotkey with $f in front"
    PsFront $f
    $fg0 = Fg; $h0 = [L]::GetForegroundWindow(); $from = (PsLog).Count
    # Windows 10 has no Win+N; Windows Server has no Widgets; a toast gets the keyboard only sometimes.
    if ($f -in 'notify', 'widgets', 'toast' -and -not (PsShell $fg0)) {
      $row = "H $f | skipped: this box has no such window in front ($fg0)"
      Log $row; $script:PsRows += $row; PsEnd; continue
    }
    PeekKey
    $peek = $false; for ($i = 0; $i -lt 60 -and -not $peek; $i++) { $peek = PsPeekOn; if (-not $peek) { Start-Sleep -Milliseconds 50 } }
    Start-Sleep -Milliseconds 1200
    $fg1 = Fg; $on1 = PsPeekOn; $gone = -not [W]::Shows($h0)
    [G]::Press(0x1B); Start-Sleep -Milliseconds 1200
    $on2 = PsPeekOn; $fg2 = Fg
    $c = PsClaim $from
    $shell = PsShell $fg0
    if ($c.kept -and $f -ne 'toast') {
      PsKept "H $f" ($peek -and $on1) | Out-Null
      if ($script:PsAgain) { [void]$cases.Insert($ci + 1, $f) }
      continue
    }
    PsEnd
    if ($f -eq 'toast') {
      # Known: a toast that has the foreground does not close at Esc, the Peek has no keyboard there, as before.
      $row = "H toast | in front before: $fg0 | Peek opened: $peek | 1.2 s later: Peek open $on1, in front $fg1 | the keyboard: $($c.how), $($c.ms) | after Esc: Peek open $on2, in front $fg2"
      Log $row; $script:PsRows += $row; continue
    }
    $row = "H $f | in front before: $fg0 | Peek opened: $peek | 1.2 s later: Peek open $on1, in front $fg1 | the keyboard: $($c.how), $($c.ms) | after Esc: Peek open $on2, in front $fg2 | the Peek ended by: $($c.ended) | the window that was in front is off the screen: $gone"
    Log $row; $script:PsRows += $row
    $want = ($f -eq 'notepad') -or $shell
    Check "H $f the front before the hotkey is what the case is about" $want "in front: $fg0"
    Check "H $f the Peek opens and has the keyboard" ($peek -and $on1 -and $fg1 -match 'PecoFence') "opened: $peek; 1.2 s later open: $on1, in front: $fg1; $($c.how), $($c.ms)"
    Check "H $f Esc closes the Peek, and no window of Windows' shell is in front" (-not $on2 -and -not (PsShell $fg2)) "Peek open after Esc: $on2; in front: $fg2; ended by: $($c.ended)"
    if ($c.how -in 'ShellClosed', 'HandedOver') { Check "H $f the window of Windows' shell is off the screen while the Peek is open" $gone "$fg0 on screen: $(-not $gone); $($c.how)" }
    if ($f -eq 'notepad') { Check 'H notepad nothing is closed for the Peek over an ordinary window' ($c.closed -eq 0 -and $c.how -eq 'Granted') "Esc sent: $($c.closed); $($c.how)" }
    if ($f -eq 'notepad-start') { Check 'H notepad-start after Esc Notepad has the keyboard again' ($fg2 -match 'Notepad') "in front: $fg2" }
  }
}
if ($Part -match 'K') {
  $cases = New-Object Collections.ArrayList; [void]$cases.AddRange(@(400, 1500))
  for ($ci = 0; $ci -lt $cases.Count; $ci++) {
    $hold = $cases[$ci]
    Case "K the hotkey's keys held $hold ms with the Start menu in front"
    PsFront 'start'
    $fg0 = Fg; $from = (PsLog).Count
    [G]::KeyDown(0x11); [G]::KeyDown(0x12); [G]::Press(0x20); Start-Sleep -Milliseconds $hold; [G]::KeyUp(0x12); [G]::KeyUp(0x11)
    $peek = $false; for ($i = 0; $i -lt 60 -and -not $peek; $i++) { $peek = PsPeekOn; if (-not $peek) { Start-Sleep -Milliseconds 50 } }
    Start-Sleep -Milliseconds 1500
    $fg1 = Fg; $on1 = PsPeekOn
    $c = PsClaim $from
    $stay = "$(@(PsLog | Select-Object -Skip $from) -match 'a key stays held' | Select-Object -Last 1)" -replace '.*(vk=\d+ keys_ms=\d+).*', '$1'
    [G]::Press(0x1B); Start-Sleep -Milliseconds 1200
    $on2 = PsPeekOn; $fg2 = Fg
    if ($c.kept) {
      PsKept "K $hold ms" ($peek -and $on1) | Out-Null
      if ($script:PsAgain) { [void]$cases.Insert($ci + 1, $hold) }
      continue
    }
    PsEnd
    $row = "K held $hold ms | in front before: $fg0 | Peek opened: $peek | 1.5 s later: Peek open $on1, in front $fg1 | the keyboard: $($c.how), $($c.ms) $stay | after Esc: Peek open $on2, in front $fg2"
    Log $row; $script:PsRows += $row
    if ($hold -lt 1000) {
      Check "K $hold ms: the Start menu closes when the keys are up, and the Peek has the keyboard" ($peek -and $fg1 -match 'PecoFence' -and $c.how -eq 'ShellClosed' -and -not $on2) "in front: $fg1; $($c.how), $($c.ms); Peek open after Esc: $on2"
    } else {
      Check "K $hold ms: nothing is sent while the keys are held, the Start menu stays in front" ($peek -and (PsShell $fg1) -and $c.how -eq 'ShellStayed' -and $c.closed -eq 0) "in front: $fg1; $($c.how) $stay; Esc sent: $($c.closed)"
    }
  }
}
if ($Part -match 'T') {
  Case 'T the tray icon right-clicked with the Start menu in front, Settings chosen'
  # Where the first press goes is read before the Start menu opens: the arrow of the hidden icons when the icon is
  # among them (as on a test box), else the icon itself.
  CloseWindows; [G]::Click(700, 500); Start-Sleep -Milliseconds 500
  $chev = PsChevron
  $at = if ($chev) { $null } else { TrayIconRect }
  if (-not $chev -and -not $at) {
    # The kit reads Windows 11's taskbar; on Windows 10 it finds neither the icon nor the arrow.
    $row = 'T | skipped: the kit finds no tray icon on this taskbar'
    Log $row; $script:PsRows += $row
  } else {
  PsFront 'start'
  $fg0 = Fg; $from = (PsLog).Count
  if ($chev) {
    [G]::Click([int]($chev.X + $chev.Width / 2), [int]($chev.Y + $chev.Height / 2)); Start-Sleep -Milliseconds 900
    Log "after the press on the arrow of the hidden icons in front: $(Fg)"
    $at = TrayIconRect
  }
  if ($at) { [G]::RClick([int]($at.X + $at.Width / 2), [int]($at.Y + $at.Height / 2)) }
  $menu = MenuWin 5; Start-Sleep -Milliseconds 500
  $fgm = Fg
  $picked = MenuPick 'Settings|设置' $menu
  $sw = WaitWin 'PecoFence.Settings' 10
  Start-Sleep -Seconds 2
  $fgs = Fg
  $sent = @(@(PsLog | Select-Object -Skip $from) -match 'was in front and got Esc').Count
  $row = "T | in front before: $fg0 | the icon found: $([bool]$at) | with the menu open in front: $fgm | picked: $picked | with Settings open in front: $fgs | Esc sent by PecoFence: $sent"
  Log $row; $script:PsRows += $row
  Check 'T the press on the tray icon closes the Start menu, and the menu opens' ((PsShell $fg0) -and $menu -ne [IntPtr]::Zero -and -not (PsShell $fgm)) "before: $fg0; with the menu: $fgm"
  Check 'T Settings opens in front with the keyboard, and PecoFence sent no Esc' ($sw -ne [IntPtr]::Zero -and $fgs -match 'PecoFence.Settings' -and $sent -eq 0) "in front: $fgs; Esc sent: $sent"
  if ($sw -ne [IntPtr]::Zero) { [L]::PostMessageW($sw, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null; Start-Sleep -Seconds 2 }
  PsEnd
  }
}
if ($Part -match 'O') {
  Case "O the fences over the Peek's dimmer after the keyboard was taken from the Start menu ($Rounds openings)"
  $pt = [PsWin]::FenceTitle()
  $under = 0; $rows = @()
  for ($r = 1; $r -le $Rounds -and $pt; $r++) {
    PsFront 'start'
    $from = (PsLog).Count
    PeekKey
    $peek = $false; for ($i = 0; $i -lt 60 -and -not $peek; $i++) { $peek = PsPeekOn; if (-not $peek) { Start-Sleep -Milliseconds 50 } }
    Start-Sleep -Milliseconds 700
    $at = [PsWin]::At($pt[0], $pt[1]); $order = [PsWin]::Order()
    $new = @(PsLog | Select-Object -Skip $from)
    $back = @($new -match 'the keyboard is taken back').Count; $moved = @($new -match 'reason="?peek mask moved').Count
    if ($at -ne 'PecoFence.Fence') { $under++; Shot "O-mask-over-$r" }
    $rows += "$r $at $order back=$back moved=$moved"
    PsEnd
  }
  $row = "O | the point: $($pt -join ',') | openings with the dimmer under the point: $under of $Rounds | each: $($rows -join '; ')"
  Log $row; $script:PsRows += $row
  Check 'O a fence is under the point on its title in every opening, the Peek open' ($pt -and $under -eq 0 -and @($rows -match 'D').Count -eq $Rounds) "$under of $Rounds; $($rows -join '; ')"
  Case 'O the dimmer raised to the top of its band from outside'
  PsFront 'start'
  PeekKey
  $peek = $false; for ($i = 0; $i -lt 60 -and -not $peek; $i++) { $peek = PsPeekOn; if (-not $peek) { Start-Sleep -Milliseconds 50 } }
  Start-Sleep -Milliseconds 1000
  $d = [G]::FindWindowW('PecoFence.PeekDimmer', [NullString]::Value)
  $o0 = [PsWin]::Order(); $ok = [PsWin]::Raise($d); $o1 = [PsWin]::Order()
  Start-Sleep -Milliseconds 300
  $o2 = [PsWin]::Order(); $at = if ($pt) { [PsWin]::At($pt[0], $pt[1]) } else { '' }
  if ($pt) { [G]::Click($pt[0], $pt[1]); Start-Sleep -Milliseconds 700 }
  $on = PsPeekOn; $fg = Fg
  PsEnd
  $row = "O raised | order before: $o0 | raised ($ok), at once: $o1 | 300 ms later: $o2, under the point: $at | after a click on the fence's title: Peek open $on, in front $fg"
  Log $row; $script:PsRows += $row
  Check 'O the fences are over the dimmer again 300 ms after it was raised' ($ok -and $o2 -notmatch '^[o]*D' -and $at -eq 'PecoFence.Fence') "before $o0; at once $o1; 300 ms later $o2; under the point: $at"
  Check 'O a click on the fence then goes to the fence: the Peek stays and PecoFence has the keyboard' ($on -and $fg -match 'PecoFence') "Peek open: $on; in front: $fg"
}
if ($Part -match 'D') {
  Pf settings set peek.doubleCtrl true | Out-Null; Start-Sleep -Seconds 1
  $cases = New-Object Collections.ArrayList; [void]$cases.AddRange(@('start', 'search', 'notepad'))
  for ($ci = 0; $ci -lt $cases.Count; $ci++) {
    $f = $cases[$ci]
    Case "D Ctrl twice with $f in front"
    PsFront $f
    $fg0 = Fg; $from = (PsLog).Count
    DoubleCtrl
    $peek = $false; for ($i = 0; $i -lt 60 -and -not $peek; $i++) { $peek = PsPeekOn; if (-not $peek) { Start-Sleep -Milliseconds 50 } }
    Start-Sleep -Milliseconds 1500
    $fg1 = Fg
    [G]::Type('zq'); Start-Sleep -Milliseconds 700
    $text = [PsWin]::BoxText()
    [G]::Press(0x1B); Start-Sleep -Milliseconds 1200
    $on2 = PsPeekOn; $fg2 = Fg
    $c = PsClaim $from
    if ($c.kept) {
      PsKept "D $f" $peek | Out-Null
      if ($script:PsAgain) { [void]$cases.Insert($ci + 1, $f) }
      continue
    }
    PsEnd
    $row = "D $f | in front before: $fg0 | Peek opened: $peek | 1.5 s later in front: $fg1 | the keyboard: $($c.how), $($c.ms) | the box after typing zq: '$text' | after Esc: Peek open $on2, in front $fg2"
    Log $row; $script:PsRows += $row
    Check "D $f the search box has the keyboard and the typed letters" ($peek -and $fg1 -match 'PecoFence' -and $text -eq 'zq') "opened: $peek; in front: $fg1; the box: '$text'; $($c.how), $($c.ms)"
    Check "D $f Esc closes the Peek, and no window of Windows' shell is in front" (-not $on2 -and -not (PsShell $fg2)) "Peek open after Esc: $on2; in front: $fg2"
  }
}
$errs = @(PsLog | Where-Object { $_ -cmatch ' ERROR |panicked' })
Check 'no error line in the log' ($errs.Count -eq 0) ($errs -join ' / ')
PfQuit
CloseWindows
Get-ChildItem -LiteralPath $PfDesk -Filter 'ps-doc*' -ErrorAction SilentlyContinue | Remove-Item -Force -ErrorAction SilentlyContinue
[IO.File]::WriteAllLines("$PfRun\peek-shell-front.txt", [string[]]$script:PsRows)
Copy-Item "$PfRun\peek-shell-front.txt" "$PfShots\peek-shell-front.txt" -ErrorAction SilentlyContinue
