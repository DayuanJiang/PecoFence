# GitHub #284, feedback #268: a program that asks for administrator rights, opened from a fence,
# gets its UAC prompt in front. 0.5.2 and 0.5.3 handed Windows PecoFence's own hidden window as
# the owner of what an open shows; Windows then left the prompt minimized in the taskbar while a
# fence was in front, and after a Peek search whenever another program's window was open.
# Every way an icon is opened starts a test program whose manifest asks for administrator rights;
# the check reads where the prompt is (it has the screen, or its taskbar button waits) and the
# prompt is ended.
#   1  the fences alone on the desktop: a double-click on a program and on a shortcut, Enter,
#      Enter on two selected, the menu's Open, Run as administrator in the menu and by
#      Ctrl+Shift+Enter, a Windows entry of the menu (it runs in the helper pecofence-shell.exe),
#      a Peek search row of a fence and of the whole computer (Everything)
#   2  another program's window open and in front before each way: a double-click, a double-click
#      and Ctrl+Shift+Enter during a Peek, the two Peek search rows
# The prompt is on the secure desktop, where no program in pf's session can press a key or end
# it: run "scripts/wintest/uac.sh answer <box> Escape &" on the dev box while the steps run
# (suite.sh does that for a "uac" line). pf is a standard user on the boxes, so the prompt asks
# for an administrator's password; with pf an administrator whom UAC asks (uac.sh approval-on
# <box> before, uac.sh admin-off <box> afterwards) the checks are the same.
# With the prompt on the user's own desktop (PromptOnSecureDesktop 0) there is nothing to check:
# every version shows it as the top window there, without the keyboard focus.
trap { PfTrap $_; continue }

Add-Type @'
using System; using System.Text; using System.Diagnostics; using System.Runtime.InteropServices;
public static class Uac284 {
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc f, IntPtr l);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetWindowTextW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll", SetLastError=true)] static extern IntPtr OpenInputDesktop(uint f, bool inherit, uint access);
  [DllImport("user32.dll")] static extern bool CloseDesktop(IntPtr h);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern bool GetUserObjectInformationW(IntPtr h, int idx, StringBuilder s, int n, out int need);
  static string Proc(IntPtr h) { uint pid; GetWindowThreadProcessId(h, out pid); try { return Process.GetProcessById((int)pid).ProcessName; } catch { return "?"; } }
  static string Desc(IntPtr h) {
    if (h == IntPtr.Zero) return "none";
    var c = new StringBuilder(256); GetClassNameW(h, c, 256); var t = new StringBuilder(256); GetWindowTextW(h, t, 256);
    return Proc(h) + " " + c + " '" + t + "'" + (IsIconic(h) ? " minimized" : "");
  }
  // The desktop that takes the keys now: "Default" is the user's own. The secure desktop of a
  // UAC prompt cannot be opened from the user's session.
  public static string InputDesktop() {
    IntPtr d = OpenInputDesktop(0, false, 1);
    if (d == IntPtr.Zero) return "cannot be opened (error " + Marshal.GetLastWin32Error() + ")";
    var s = new StringBuilder(256); int need; GetUserObjectInformationW(d, 2, s, 512, out need); CloseDesktop(d); return s.ToString();
  }
  // "input desktop ...; foreground [...]; prompt windows: [...]": the visible windows of consent.exe
  // on the user's desktop are the prompt itself (PromptOnSecureDesktop 0) or its taskbar button.
  public static string State() {
    var sb = new StringBuilder("input desktop " + InputDesktop() + "; foreground [" + Desc(GetForegroundWindow()) + "]; prompt windows:");
    EnumWindows((h, l) => { if (IsWindowVisible(h) && Proc(h) == "consent") sb.Append(" [" + Desc(h) + "]"); return true; }, IntPtr.Zero);
    return sb.ToString();
  }
  // Top-level windows of a class in a process, hidden ones too.
  public static int Count(int pid, string cls) {
    int n = 0;
    EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p); var c = new StringBuilder(256); GetClassNameW(h, c, 256); if (p == pid && c.ToString() == cls) n++; return true; }, IntPtr.Zero);
    return n;
  }
}
'@

function UaUp() { return [bool](Get-Process consent -ErrorAction SilentlyContinue) }
# Where the prompt is. One that is coming to the front gets up to 2.5 s for it.
function UaWhere() {
  $w = 'no prompt'
  for ($i = 0; $i -lt 10; $i++) {
    if (-not (UaUp)) { return 'no prompt' }
    $s = [Uac284]::State()
    if ($s -match 'input desktop cannot be opened') { return 'in front (it has the screen: the secure desktop)' }
    if ($s -match 'foreground \[consent ') { return 'in front (on the user''s desktop)' }
    $w = if ($s -match 'prompt windows: \[consent [^\]]* minimized\]') { 'minimized in the taskbar' } else { 'not in front' }
    Start-Sleep -Milliseconds 250
  }
  return $w
}
# Ends the prompt that is up, through uac.sh answer on the dev box: Esc for one in front (the
# marker uac-now-N.txt), consent.exe ended for one that waits in the taskbar, where no key
# reaches it (uac-end-N.txt). False: nothing happened within 20 s.
$script:UaN = 0
function UaEnd($where) {
  # By process id: the next prompt of several can be up before this one is seen to be gone.
  $ids = @(Get-Process consent -ErrorAction SilentlyContinue | ForEach-Object Id)
  $script:UaN++
  $f = "$PfRun\uac-$(if ($where -like 'in front*') { 'now' } else { 'end' })-$($script:UaN).txt"
  Set-Content $f 'x'
  $left = $ids.Count
  for ($i = 0; $i -lt 80 -and $left -ge $ids.Count; $i++) { Start-Sleep -Milliseconds 250; $left = @(Get-Process consent -ErrorAction SilentlyContinue | Where-Object { $ids -contains $_.Id }).Count }
  Remove-Item $f -ErrorAction SilentlyContinue
  return ($left -lt $ids.Count)
}
# After a way: Windows' box about a prompt that was ended from outside, an open menu, a Peek.
function UaTidy() {
  Start-Sleep -Milliseconds 400
  foreach ($d in @([W]::Tops('#32770') | Where-Object { [W]::ProcOf($_) -match '^pecofence(-shell)?$' })) { [W]::PostMessageW($d, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null }
  CloseMenus
  for ($i = 0; $i -lt 3 -and [G]::IsWindowVisible([G]::FindWindowW('PecoFence.PeekDimmer', [NullString]::Value)); $i++) { [G]::Press(0x1B); Start-Sleep -Milliseconds 500 }
  Start-Sleep -Milliseconds 300
}
# One way of opening: $act starts it, $prompts prompts are expected, each in front.
$script:UaDead = $false
function UaWay($name, [scriptblock]$act, $prompts = 1) {
  trap { PfTrap $_; continue }
  if ($script:UaDead) { Check "$($name): the UAC prompt is in front" $false 'left out: an earlier prompt was not ended (is "uac.sh answer <box> Escape" running on the dev box?)'; return }
  & $act
  for ($i = 0; $i -lt 40 -and -not (UaUp); $i++) { Start-Sleep -Milliseconds 250 }
  $seen = @()
  for ($k = 0; $k -lt 4 -and (UaUp); $k++) {
    $w = UaWhere; $seen += $w
    Log "$($name): prompt $($k + 1) $w :: $([Uac284]::State())"
    if (-not (UaEnd $w)) { $script:UaDead = $true; break }
    # The next of several prompts takes a moment to come.
    for ($i = 0; $i -lt 8 -and $seen.Count -lt $prompts -and -not (UaUp); $i++) { Start-Sleep -Milliseconds 250 }
    Start-Sleep -Milliseconds 600
  }
  $front = @($seen | Where-Object { $_ -like 'in front*' }).Count
  Check "$($name): the UAC prompt is in front" ($seen.Count -eq $prompts -and $front -eq $prompts) "prompts $($seen.Count) (expected $prompts): $($seen -join '; ')"
  if ($script:UaDead) { Check 'the prompt is ended from the dev box (uac.sh answer <box> Escape runs beside the steps)' $false "consent.exe still runs: $(@(Get-Process consent -ErrorAction SilentlyContinue).Count)" }
  UaTidy
}
function UaPt($name) { return (ItemPt 'UA' $name) }
function UaSel($name) { $p = UaPt $name; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 400 }
function UaKeys() { [G]::KeyDown(0x11); [G]::KeyDown(0x10); [G]::Press(0x0D); [G]::KeyUp(0x10); [G]::KeyUp(0x11) }
# The Peek with its search box and $text in it; $from: what is clicked first (the desktop, or the
# other program's window).
function UaSearch($text, [scriptblock]$from) {
  & $from
  PeekKey; Start-Sleep -Milliseconds 800
  [G]::Type($text); Start-Sleep -Milliseconds 1500
}
function UaOther() { $r = Rect $script:UaOtherWin; [G]::Click($r.L + 120, $r.T + 12); Start-Sleep -Milliseconds 400 }

Case 'setup'
CloseWindows
Set-Culture en-US
$pol = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System'
$UaAdmin = [bool]((whoami /groups) -match 'S-1-5-32-544')
Log "pf is an administrator: $UaAdmin; ConsentPromptBehaviorAdmin $($pol.ConsentPromptBehaviorAdmin), ConsentPromptBehaviorUser $($pol.ConsentPromptBehaviorUser), PromptOnSecureDesktop $($pol.PromptOnSecureDesktop)"
Check 'UAC asks pf (a standard user, or an administrator in Admin Approval Mode)' ($pol.EnableLUA -eq 1 -and ((-not $UaAdmin -and $pol.ConsentPromptBehaviorUser -ne 0) -or ($UaAdmin -and $pol.ConsentPromptBehaviorAdmin -ne 0))) "administrator $UaAdmin, EnableLUA $($pol.EnableLUA), ConsentPromptBehaviorAdmin $($pol.ConsentPromptBehaviorAdmin), ConsentPromptBehaviorUser $($pol.ConsentPromptBehaviorUser)"
Check 'the prompt comes on the secure desktop (PromptOnSecureDesktop 1, as Windows sets it)' ($pol.PromptOnSecureDesktop -eq 1) "PromptOnSecureDesktop $($pol.PromptOnSecureDesktop)"
# A prompt left by an earlier run would keep the screen for itself.
for ($k = 0; $k -lt 3 -and (UaUp); $k++) { Log "a prompt was left by an earlier run: $([Uac284]::State())"; UaEnd (UaWhere) | Out-Null; Start-Sleep -Seconds 1 }
Check 'no prompt is left from an earlier run' (-not (UaUp)) "consent.exe: $(@(Get-Process consent -ErrorAction SilentlyContinue).Count)"
# The test program: a window for 2.5 s, or with "stay" one that stays (the other program).
Set-Content "$PfRun\ua.manifest" @'
<?xml version="1.0" encoding="utf-8"?>
<assembly manifestVersion="1.0" xmlns="urn:schemas-microsoft-com:asm.v1">
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges>
    <requestedExecutionLevel level="requireAdministrator" uiAccess="false"/>
  </requestedPrivileges></security></trustInfo>
</assembly>
'@ -Encoding ASCII
Set-Content "$PfRun\ua.cs" @'
using System; using System.Windows.Forms;
static class P { [STAThread] static void Main(string[] a) {
  bool stay = a.Length > 0 && a[0] == "stay";
  var f = new Form(); f.Text = stay ? "ua other program" : "ua program"; f.Width = 320; f.Height = 140; f.StartPosition = FormStartPosition.Manual; f.Left = 1150; f.Top = stay ? 560 : 380;
  var t = new Timer(); t.Interval = stay ? 900000 : 2500; t.Tick += (s, e) => f.Close(); t.Start(); Application.Run(f); } }
'@ -Encoding ASCII
$csc = "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\csc.exe"
& $csc /nologo /target:winexe "/win32manifest:$PfRun\ua.manifest" "/out:$PfRun\ua-target.exe" "$PfRun\ua.cs" | Out-Null
& $csc /nologo /target:winexe "/out:$PfRun\ua-other.exe" "$PfRun\ua.cs" | Out-Null
Check 'the test programs are built' ((Test-Path "$PfRun\ua-target.exe") -and (Test-Path "$PfRun\ua-other.exe")) ''
Copy-Item "$PfRun\ua-target.exe" "$PfDesk\ua-admin.exe"
$sc = (New-Object -ComObject WScript.Shell).CreateShortcut("$PfDesk\ua-link.lnk"); $sc.TargetPath = "$PfRun\ua-target.exe"; $sc.Save()
# A kind of file whose Windows entry "PF ask test" starts the program: the entry runs in the
# helper (pecofence-shell.exe), which has to bring its own owner window to the front first.
& reg.exe add 'HKCU\Software\Classes\.uatest' /ve /d 'PfUaTest' /f | Out-Null
& reg.exe add 'HKCU\Software\Classes\PfUaTest\shell\pfask' /ve /d 'PF ask test' /f | Out-Null
& reg.exe add 'HKCU\Software\Classes\PfUaTest\shell\pfask\command' /ve /d "`"$PfRun\ua-target.exe`"" /f | Out-Null
Set-Content "$PfDesk\ua-entry.uatest" 'x' -Encoding ASCII
# A program in no fence, for the search row of the whole computer.
$UaFar = "$PfDocs\pf-uac-284"
New-Item -ItemType Directory -Force $UaFar | Out-Null
Copy-Item "$PfRun\ua-target.exe" "$UaFar\uafar284.exe"
$UaEvRan = EvRunning
$UaEv = EvStart
PfStart
Pf settings set featureTips false | Out-Null
if ($UaEv) { Pf settings set tools.everything true | Out-Null }
Start-Sleep -Seconds 3
CloseNotice | Out-Null
ClearFences
Pf fence create --title UA --rect '420,60,560,230' | Out-Null
Start-Sleep -Milliseconds 800
Pf item move --glob 'ua-*' --to UA | Out-Null
Pf fence set --all sort name | Out-Null
Start-Sleep -Milliseconds 1500
CloseNotice | Out-Null
$names = @(PfJson item list --fence UA | ForEach-Object { $_.name }) -join ', '
Check 'the fence UA holds the program, the file with the entry and the shortcut' ($names -eq 'ua-admin, ua-entry, ua-link') "UA: $names"
$UaPid = (Get-Process pecofence | Select-Object -First 1).Id

Case '1 the fences alone on the desktop'
UaWay 'a double-click on a program' { $p = UaPt 'ua-admin'; DoubleClick $p[0] $p[1] }
# The fences go on working while a prompt waits (0.5.1 opened on the thread of the fences).
$p = UaPt 'ua-link'; DoubleClick $p[0] $p[1]
for ($i = 0; $i -lt 40 -and -not (UaUp); $i++) { Start-Sleep -Milliseconds 250 }
Start-Sleep -Seconds 2
$sw = [Diagnostics.Stopwatch]::StartNew(); $txt = "$(Pf fence list)"; $ms = $sw.ElapsedMilliseconds
UaWay 'a double-click on a shortcut' { }
Check 'PecoFence answers while the prompt waits' ($txt -match 'UA' -and $ms -lt 5000) "fence list after $ms ms"
UaWay 'Enter on a program' { UaSel 'ua-admin'; [G]::Press(0x0D) }
UaWay 'Enter on two selected icons' { UaSel 'ua-admin'; [G]::KeyDown(0x11); $p = UaPt 'ua-link'; [G]::Click($p[0], $p[1]); [G]::KeyUp(0x11); Start-Sleep -Milliseconds 400; [G]::Press(0x0D) } 2
UaWay 'Open in the menu' { UaSel 'ua-admin'; $m = RClickItem 'UA' 'ua-admin'; MenuPick '^Open' $m | Out-Null }
UaWay 'Run as administrator in the menu' { UaSel 'ua-admin'; $m = RClickItem 'UA' 'ua-admin'; MenuPick '^Run as administrator' $m | Out-Null }
UaWay 'Ctrl+Shift+Enter' { UaSel 'ua-admin'; UaKeys }
UaWay 'a Windows entry of the menu' { $m = RClickItem 'UA' 'ua-entry'; MenuPick '^PF ask test' $m | Out-Null }
UaWay 'a Peek search row of a fence' { UaSearch 'ua-admin' { DeskClick 1500 820 | Out-Null }; [G]::Press(0x0D) }
if ($UaEv) {
  UaWay 'a Peek search row of the whole computer' { UaSearch 'uafar284' { DeskClick 1500 820 | Out-Null }; Start-Sleep -Seconds 2; [G]::Press(0x0D) }
} else { Check 'Everything runs (the search row of the whole computer needs it)' $false "installed=$(EvInstalled)" }

Case '2 another program''s window is open'
Start-Process "$PfRun\ua-other.exe" -ArgumentList stay
$script:UaOtherWin = [IntPtr]::Zero
for ($i = 0; $i -lt 40 -and $script:UaOtherWin -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 250; $script:UaOtherWin = [G]::FindWindowW([NullString]::Value, 'ua other program') }
Check 'the other program''s window is open' ($script:UaOtherWin -ne [IntPtr]::Zero) "$(Fg)"
UaWay 'with another window open, a double-click on a program' { UaOther; $p = UaPt 'ua-admin'; DoubleClick $p[0] $p[1] }
UaWay 'with another window open, a double-click during a Peek' { UaOther; PeekKey; Start-Sleep -Seconds 1; $p = UaPt 'ua-admin'; DoubleClick $p[0] $p[1] }
UaWay 'with another window open, Ctrl+Shift+Enter during a Peek' { UaOther; PeekKey; Start-Sleep -Seconds 1; UaSel 'ua-admin'; UaKeys }
UaWay 'with another window open, a Peek search row of a fence' { UaSearch 'ua-admin' { UaOther }; [G]::Press(0x0D) }
if ($UaEv) {
  UaWay 'with another window open, a Peek search row of the whole computer' { UaSearch 'uafar284' { UaOther }; Start-Sleep -Seconds 2; [G]::Press(0x0D) }
}

# --var Held=2: six ways once more, that many times, while the open of Windows' prompt program
# (consent.exe) is kept waiting 600 ms (assets\hold-open.ps1), as a cold start, a virus scan or a
# busy disk keep it: the prompt then comes after what PecoFence does in the first tenths of a second
# after the open. Round 2026-12-07, a Hyper-V guest: once in ten runs the prompt of a Peek search row
# waited minimized in the taskbar; with the hold it does every time (0.5.5 too): the Peek ends 0.1 s
# after the open and the foreground goes to the window that had it before, so the owner Windows got
# no longer belongs to the foreground window when the prompt comes. The other ways keep it in front.
if ($Held) {
  Case '2H the ways once more while Windows is slow to bring its prompt'
  $script:UaHoldN = 0
  function UaHeld($name, [scriptblock]$act) {
    $script:UaHoldN++
    $out = "$PfRun\ua-hold-$($script:UaHoldN).txt"
    Start-Process powershell -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', 'C:\pf\kit\assets\hold-open.ps1', '-Path', 'C:\Windows\System32\consent.exe', '-HoldMs', '600', '-Out', $out -WindowStyle Hidden
    for ($i = 0; $i -lt 100 -and -not (Test-Path $out); $i++) { Start-Sleep -Milliseconds 100 }
    UaWay "prompt held, $name" $act
    Log "hold for '$name': $((Get-Content $out -ErrorAction SilentlyContinue) -join ' / ')"
    Start-Sleep -Seconds 2
  }
  foreach ($n in 1..([int]$Held)) {
    UaHeld "$n with another window open, a double-click on a program" { UaOther; $p = UaPt 'ua-admin'; DoubleClick $p[0] $p[1] }
    UaHeld "$n with another window open, a double-click during a Peek" { UaOther; PeekKey; Start-Sleep -Seconds 1; $p = UaPt 'ua-admin'; DoubleClick $p[0] $p[1] }
    UaHeld "$n with another window open, Ctrl+Shift+Enter during a Peek" { UaOther; PeekKey; Start-Sleep -Seconds 1; UaSel 'ua-admin'; UaKeys }
    UaHeld "$n with another window open, a Peek search row of a fence" { UaSearch 'ua-admin' { UaOther }; [G]::Press(0x0D) }
    UaHeld "$n the fences in front, a double-click on a program" { DeskClick 1500 820 | Out-Null; $p = UaPt 'ua-admin'; DoubleClick $p[0] $p[1] }
    UaHeld "$n the fences in front, a Peek search row of a fence" { UaSearch 'ua-admin' { DeskClick 1500 820 | Out-Null }; [G]::Press(0x0D) }
  }
}

Case 'afterwards'
Start-Sleep -Seconds 1
$pidNow = @(Get-Process pecofence -ErrorAction SilentlyContinue | ForEach-Object Id) -join ','
Check 'PecoFence is the same process' ($pidNow -eq "$UaPid") "process $pidNow (was $UaPid)"
# The hidden window an open hands Windows as the owner goes when a window of another program is in
# front, 3 s after the open at the latest (Windows' "open with" window looks at it after the call
# has come back).
$left = 1
for ($i = 0; $i -lt 16 -and $left; $i++) { Start-Sleep -Milliseconds 500; $left = [Uac284]::Count($UaPid, 'Static') }
Check 'no hidden owner window is left' ($left -eq 0) "windows of the class Static in PecoFence: $left"
$said = @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'open: the owner of what Windows shows' })
$lost = @($said | Where-Object { $_ -match 'of_front=false' -and $_ -match 'took_front=false' })
Check 'the log says for each open which owner Windows got, and each belonged to the foreground window or was it' ($said.Count -ge 13 -and $lost.Count -eq 0) "lines $($said.Count), with neither $($lost.Count)"

for ($k = 0; $k -lt 3 -and (UaUp); $k++) { Log "a prompt is still up at the end: $([Uac284]::State())"; UaEnd (UaWhere) | Out-Null; Start-Sleep -Seconds 1 }
Get-Process ua-other, ua-admin, ua-target, uafar284 -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
if ($UaEv) { Pf settings set tools.everything false | Out-Null; if (-not $UaEvRan) { EvStop | Out-Null } }
Remove-Item -LiteralPath $UaFar -Recurse -Force -ErrorAction SilentlyContinue
& reg.exe delete 'HKCU\Software\Classes\PfUaTest' /f 2>$null | Out-Null
& reg.exe delete 'HKCU\Software\Classes\.uatest' /f 2>$null | Out-Null
# A prompt ended from outside is a failed open in the log.
$PfAllowLogErrors = $true
