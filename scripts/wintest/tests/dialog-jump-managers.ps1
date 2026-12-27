# #361 对话框跳转 with a file manager that a plugin brings (permissions.fileManager; the first way to Arke was PR #371 by bq732):
# coming back to an Open dialog from an Arke window jumps it to the folder of that window's active pane (the active tab, the pane
# in use of a split tab), Ctrl+G jumps there too, also with Arke minimized and with no source noted yet; Explorer in between still
# works; a place without a folder, a hung Arke, a closed Arke leave the dialog where it is and PecoFence at work.
#   S  (the suite's line, needs nothing) a window of another program with the same class: it answers late, wrongly, too much or not
#      at all and does no harm; a right answer jumps; a window of a program the plugin does not name is never asked; the plugin has no
#      fence
#   no part: Arke's portable program has to be there as C:\pf\extra\arke.exe (--extra; arke-<version>.exe from
#      https://github.com/Koimsurai/Arke/releases, renamed), then S. Tried with 0.15.0.
#   A  PecoFence as administrator and Arke not, and a window of an administrator's program with PecoFence not; pf has to be an
#      administrator whom UAC does not ask (uac.sh admin-on).
$AkSource = @'
using System; using System.Runtime.InteropServices; using System.Text; using System.Threading;
public static class AK {
  [DllImport("ntdll.dll")] public static extern int NtSuspendProcess(IntPtr p);
  [DllImport("ntdll.dll")] public static extern int NtResumeProcess(IntPtr p);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int n);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int w, int hh, uint f);
  // A window of the class ArkeWindow that is not Arke's: what it does with a WM_COPYDATA is Mode.
  delegate IntPtr WndProc(IntPtr h, uint m, IntPtr w, IntPtr l);
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] struct WC { public uint style; public WndProc proc; public int a, b; public IntPtr inst, icon, cursor, brush; public string menu, name; }
  [StructLayout(LayoutKind.Sequential)] struct CDS { public IntPtr dw; public int cb; public IntPtr lp; }
  [StructLayout(LayoutKind.Sequential)] struct MSG { public IntPtr h; public uint m; public IntPtr w, l; public uint t; public int x, y; }
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern ushort RegisterClassW(ref WC c);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr CreateWindowExW(uint ex, string cls, string title, uint style, int x, int y, int w, int h, IntPtr p, IntPtr menu, IntPtr inst, IntPtr param);
  [DllImport("user32.dll")] static extern IntPtr DefWindowProcW(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] static extern int GetMessageW(out MSG m, IntPtr h, uint a, uint b);
  [DllImport("user32.dll")] static extern IntPtr DispatchMessageW(ref MSG m);
  [DllImport("user32.dll")] static extern IntPtr SendMessageW(IntPtr h, uint m, IntPtr w, ref CDS l);
  [DllImport("user32.dll")] static extern void PostQuitMessage(int c);
  [DllImport("kernel32.dll", CharSet = CharSet.Unicode)] static extern IntPtr GetModuleHandleW(string n);
  public static string Mode = "silent"; public static string Folder = ""; public static int Asked; public static long ReplyResult = -1; public static IntPtr Win;
  static WndProc keep;
  static IntPtr Proc(IntPtr h, uint m, IntPtr w, IntPtr l) {
    if (m == 2) { PostQuitMessage(0); return IntPtr.Zero; }
    if (m != 0x4A) return DefWindowProcW(h, m, w, l);
    Asked++;
    if (Mode == "silent") { Thread.Sleep(3000); return IntPtr.Zero; }
    if (Mode == "yes") return (IntPtr)1;
    if (Mode == "late") Thread.Sleep(1500);
    byte[] b;
    string good = "{\"v\":1,\"windows\":[{\"hwnd\":\"0x1\",\"active\":true,\"tabs\":[{\"active\":true,\"panes\":[{\"active\":true,\"location\":{\"kind\":\"folder\",\"path\":\"" + Folder.Replace("\\", "\\\\") + "\"}}]}]}]}";
    if (Mode == "garbage") { b = new byte[4096]; new Random(7).NextBytes(b); }
    else if (Mode == "deep") b = Encoding.UTF8.GetBytes(new string('[', 200000));
    else if (Mode == "big") b = Encoding.UTF8.GetBytes(new string(' ', 60000000) + good);
    else b = Encoding.UTF8.GetBytes(good);
    var pin = GCHandle.Alloc(b, GCHandleType.Pinned);
    var c = new CDS { dw = (IntPtr)0x454B5241, cb = b.Length, lp = pin.AddrOfPinnedObject() };
    ReplyResult = (long)SendMessageW(w, 0x4A, h, ref c); pin.Free();
    return (IntPtr)1;
  }
  public static void Open(int x, int y, int cx, int cy) {
    var t = new Thread(() => {
      keep = Proc; var wc = new WC { proc = keep, inst = GetModuleHandleW(null), name = "ArkeWindow", brush = (IntPtr)6 }; RegisterClassW(ref wc);
      Win = CreateWindowExW(0, "ArkeWindow", "not Arke", 0x10CF0000, x, y, cx, cy, IntPtr.Zero, IntPtr.Zero, wc.inst, IntPtr.Zero);
      ShowWindow(Win, 5); // (a process started hidden hides its first window)
      MSG m; while (GetMessageW(out m, IntPtr.Zero, 0, 0) > 0) DispatchMessageW(ref m);
    }); t.IsBackground = true; t.Start();
  }
}
'@
Add-Type $AkSource
$arke = 'C:\pf\extra\arke.exe'
$a = 'C:\pf\run\demo\Arke A'; $b = 'C:\pf\run\demo\Arke 文件 B'; $c = 'C:\pf\run\demo\Explorer C'
function Arkes() { return @([W]::Tops('ArkeWindow') | Where-Object { [W]::ProcOf($_) -eq 'arke' }) }
function EndArke() { Get-Process arke -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $arke } | Stop-Process -Force; Start-Sleep -Milliseconds 800 }
# A request of Arke's integration API through its command line; the reply as an object.
function Ask($o) {
  $psi = New-Object Diagnostics.ProcessStartInfo $arke, ('--api "' + ($(if ($o -is [string]) { $o } else { ConvertTo-Json $o -Compress }) -replace '"', '\"') + '"')
  $psi.UseShellExecute = $false; $psi.RedirectStandardOutput = $true; $psi.StandardOutputEncoding = [Text.Encoding]::UTF8
  $p = [Diagnostics.Process]::Start($psi); $t = $p.StandardOutput.ReadToEnd().Trim(); $p.WaitForExit()
  return $t
}
function Go($path, [bool]$tab = $false) { $r = Ask ([ordered]@{ v = 1; cmd = 'open'; path = $path; new_tab = $tab }); Start-Sleep -Milliseconds 1200; return $r }
function Cmd($id) { $r = Ask ([ordered]@{ v = 1; cmd = 'run'; id = $id }); Start-Sleep -Milliseconds 1200; return $r }
function State() { return Ask ([ordered]@{ v = 1; cmd = 'state'; selection = $false }) }
function PaneInUse() { $j = State | ConvertFrom-Json; $t = @(@($j.windows | Where-Object { $_.active })[0].tabs | Where-Object { $_.active })[0]; return @($t.panes | Where-Object { $_.active })[0].location.path }
# A click on the empty part of the window's title row: it comes to the front as with a person's click.
function InFront($h) { $r = Rect $h; [G]::Click($r.L + 290, $r.T + 14); Start-Sleep -Milliseconds 700 }
function Back() { [G]::Click($dr.L + 120, $dr.T + 14) }
function Away($dlg) {
  [QS]::SetFileName($dlg, 'C:\Windows'); [L]::PostMessageW($dlg, 0x111, [IntPtr]1, [IntPtr]0) | Out-Null
  $w = WaitAddr $dlg 'Windows'; [QS]::SetFileName($dlg, ''); return $w
}
function JumpLines() { return @(PfLogAll | Where-Object { $_ -match 'folder (not )?read by a plugin|dialog jump( |"|$)|the source has no folder' }) }
function LastLine($re) { $l = @(PfLogAll | Where-Object { $_ -match $re } | Sort-Object) | Select-Object -Last 1; if ($l) { return ($l -replace '^\S+\s+', '') }; return '(none)' }
function OpenDialog() {
  Start-Process notepad.exe -WorkingDirectory C:\pf; Start-Sleep -Seconds 2
  $script:np = [G]::FindWindowW('Notepad', [NullString]::Value)
  [L]::MoveWindow($np, 10, 40, 800, 760, $true) | Out-Null; Start-Sleep -Milliseconds 500
  TitleClick $np; Chord 0x11 0x4F; Start-Sleep -Seconds 3
  $script:dlg = [G]::FindWindowW('#32770', 'Open'); $script:dr = Rect $dlg
}

# The store's plugin for Arke; for the stand-in window it also names the program of these steps.
$Plugin = 'C:\pf\kit\assets\file-managers\arke'
$NotRead = 'folder not read by a plugin'; $AnyRead = 'folder (not )?read by a plugin'

if ($Part -eq 'A') {
function Elev($text) {
  [IO.File]::WriteAllText('C:\pf\run\elev.ps1', $text, (New-Object Text.UTF8Encoding($true)))
  Start-Process powershell.exe -Verb RunAs -WindowStyle Hidden -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', 'C:\pf\run\elev.ps1'
}
function KillAll() { Elev 'taskkill.exe /f /im arke.exe; taskkill.exe /f /im pecofence-watchdog.exe; taskkill.exe /f /im pecofence.exe; taskkill.exe /f /im pecofence-shell.exe'; Start-Sleep -Seconds 4 }
Case 'setup'
CloseWindows; KillAll
New-Item -ItemType Directory -Force $a, $b | Out-Null; Set-Content "$a\a.txt" x
Set-Culture en-US
PfPlacePlugin $Plugin 'arke'
PfStart; Pf settings set tools.dialogJump true | Out-Null; Start-Sleep -Seconds 1; PfQuit
Start-Process $arke -ArgumentList "`"$a`""; for ($i = 0; $i -lt 60 -and -not (Arkes).Count; $i++) { Start-Sleep -Milliseconds 500 }; Start-Sleep -Seconds 5
$w1 = (Arkes)[0]; [L]::MoveWindow($w1, 820, 40, 770, 480, $true) | Out-Null; Start-Sleep -Milliseconds 800; $null = Go $a

Case 'PecoFence as administrator, Arke not'
Elev "`$env:PECOFENCE_INSTANCE = '$PfInst'; `$env:RUST_LOG = 'pecofence=debug'; Start-Process '$PfApp\pecofence.exe' -ArgumentList '--portable', '--test-script', '$PfRun\script.txt' -WorkingDirectory '$PfApp'"
$null = WaitWin 'PecoFence.Control' 30 -Hidden; Start-Sleep -Seconds 5
$el = LastLine 'process started'; Check 'PecoFence runs as administrator' ($el -match 'elevated=Some\(true\)') $el
OpenDialog
InFront $w1; Back; $got = WaitAddr $dlg 'Arke A'
Check 'coming back from Arke jumps to its folder' ($got -like '*Arke A') "address=$got; $(LastLine $AnyRead)"
$null = Away $dlg; Chord 0x11 0x47; $got = WaitAddr $dlg 'Arke A'
Check 'Ctrl+G too' ($got -like '*Arke A') "address=$got; $(LastLine $AnyRead)"
Shot 'a1-pecofence-admin'
KillAll; Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force

# (Arke 0.15.0 started as administrator goes on without: a stand-in window takes its place.)
Case 'an ArkeWindow of an administrator''s program, PecoFence not'
PfStart; OpenDialog
# (No click of these steps reaches the dialog while an administrator's window is in front: that window minimizes itself.)
$n = @(JumpLines).Count
Elev ("Add-Type @'`n" + $AkSource + "`n'@`n[AK]::Mode = 'good'; [AK]::Folder = '$a'; [AK]::Open(820, 40, 760, 300); Start-Sleep -Seconds 4; [AK]::ShowWindow([AK]::Win, 6); Start-Sleep -Seconds 20")
for ($i = 0; $i -lt 200 -and @(JumpLines).Count -eq $n; $i++) { Start-Sleep -Milliseconds 100 }; Start-Sleep -Milliseconds 500; $got = [QS]::Address($dlg)
Check 'Windows lets no question through: the dialog stays, the log says why, PecoFence runs on' ($got -notlike '*Arke A' -and (LastLine $AnyRead) -match 'not read' -and @(Get-Process pecofence).Count -eq 1) "address=$got; front $(Fg); $(LastLine $AnyRead)"

Case 'cleanup'
Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force
PfQuit; KillAll
return
}

Case 'setup'
CloseWindows; EndArke
New-Item -ItemType Directory -Force $a, $b, $c | Out-Null; Set-Content "$a\a.txt" x; Set-Content "$b\b.txt" x
Set-Culture en-US
PfPlacePlugin $Plugin 'arke'
if ($Part -ne 'S') {
Check 'Arke is there' (Test-Path $arke) "$((Get-Item $arke -ErrorAction SilentlyContinue).VersionInfo.FileVersion)"
Start-Process $arke -ArgumentList "`"$a`""
for ($i = 0; $i -lt 60 -and -not (Arkes).Count; $i++) { Start-Sleep -Milliseconds 500 }
Start-Sleep -Seconds 5
$w1 = (Arkes)[0]; [L]::MoveWindow($w1, 820, 40, 770, 380, $true) | Out-Null; Start-Sleep -Milliseconds 800
$null = Go $a
}
PfStart
Pf settings set tools.dialogJump true | Out-Null
Check 'the plugin is there and has no fence' ((LastLine 'the file managers of plugins') -match 'count=1' -and @(PluginFences 'arke').Count -eq 0) "$(LastLine 'the file managers of plugins')"

if ($Part -ne 'S') {
Case 'no source yet'
# PecoFence has seen no file window in front since its start: Ctrl+G takes the topmost one.
OpenDialog
$first = [QS]::Address($dlg)
Check 'the dialog opens in its own folder' ($dlg -ne [IntPtr]::Zero -and $first -notlike '*Arke A') (DlgState 'open' $dlg)
Chord 0x11 0x47; $got = WaitAddr $dlg 'Arke A'
Check 'Ctrl+G with no source yet: the folder of the topmost Arke window' ($got -like '*Arke A') "address=$got; $(LastLine $AnyRead)"

Case 'back from Arke'
$null = Away $dlg; InFront $w1
Check 'the Arke window is in front' ((Fg) -like 'ArkeWindow*') (Fg)
$t0 = Get-Date; Back; $got = WaitAddr $dlg 'Arke A'
Check 'coming back from Arke jumps to its folder' ($got -like '*Arke A') "address=$got after $([int]((Get-Date) - $t0).TotalMilliseconds) ms; $(LastLine $AnyRead)"
Shot 'j01-back-from-arke'
$away = Away $dlg; Chord 0x11 0x47; $got = WaitAddr $dlg 'Arke A'
Check 'Ctrl+G jumps there too' ($away -like '*Windows' -and $got -like '*Arke A') "away=$away after Ctrl+G=$got"

Case 'tabs and panes'
$null = Go $b $true; InFront $w1; Back; $got = WaitAddr $dlg 'Arke 文件 B'
Check 'a new tab with another folder: that folder (a name with Chinese letters)' ($got -like '*Arke 文件 B') "address=$got"
$k = 0; do { $null = Cmd 'prev_tab'; $k++ } while ((PaneInUse) -ne $a -and $k -lt 4)
InFront $w1; Back; $got = WaitAddr $dlg 'Arke A'
Check 'the first tab again: its folder' ($got -like '*Arke A') "address=$got; steps back $k"
$null = Cmd 'toggle_split'; $null = Go $b
Shot 'j02-split'
$panes = @(@(@((State | ConvertFrom-Json).windows)[0].tabs | Where-Object { $_.active })[0].panes).Count
Check 'the tab is split into two panes' ($panes -eq 2) "panes $panes"
# Which pane is in use is Arke's to say; the dialog has to follow it, first one pane, then the other.
foreach ($round in 1, 2) {
  $null = Cmd 'focus_other_pane'; $use = PaneInUse
  $null = Away $dlg; [AK]::SetWindowPos($w1, [IntPtr]::Zero, 0, 0, 0, 0, 3) | Out-Null
  $r = Rect $w1; [G]::Click($r.L + 330, $r.T + 16); Start-Sleep -Milliseconds 700; $use2 = PaneInUse
  Back; $got = WaitAddr $dlg (Split-Path -Leaf $use2)
  Check "round ${round}: the pane in use counts" ($got -like "*$(Split-Path -Leaf $use2)") "in use '$use' then '$use2'; address=$got"
}
$null = Cmd 'toggle_split'

Case 'a folder written with other separators'
# Another program or a script may start Arke with such a path; the address bar of a dialog takes only the usual form.
Start-Process $arke -ArgumentList '"C:/pf/run/demo/Arke A"'; Start-Sleep -Seconds 2; Log "forward slashes: $(PaneInUse)"
$null = Away $dlg; InFront $w1; Back; $got = WaitAddr $dlg 'Arke A'
Check 'Arke started with forward slashes: the dialog jumps' ($got -like '*Arke A' -and @([W]::Tops('#32770') | Where-Object { [W]::Title($_) -eq 'File Explorer' }).Count -eq 0) "address=$got; $(LastLine $AnyRead)"

Case 'a place without a folder'
$null = Cmd 'go_home'; $null = Away $dlg; InFront $w1; Back; Start-Sleep -Milliseconds 1500; $got = [QS]::Address($dlg)
Check 'Home: the dialog stays, the log says why' ($got -like '*Windows' -and (LastLine "$NotRead|has no folder") -match 'folder') "address=$got; $(LastLine $NotRead)"
$null = Go $a

Case 'minimized'
InFront $w1; $null = [AK]::ShowWindow($w1, 6); Start-Sleep -Milliseconds 800; Back; $got = WaitAddr $dlg 'Arke A'
Check 'Arke minimized after it was used: still its folder' ($got -like '*Arke A') "address=$got"
$null = Away $dlg; Chord 0x11 0x47; $got = WaitAddr $dlg 'Arke A'
Check 'and Ctrl+G too' ($got -like '*Arke A') "address=$got"
$null = [AK]::ShowWindow($w1, 9); Start-Sleep -Milliseconds 800

Case 'two Arke windows'
$null = Cmd 'new_window'; for ($i = 0; $i -lt 20 -and (Arkes).Count -lt 2; $i++) { Start-Sleep -Milliseconds 300 }; Start-Sleep -Seconds 1
$w2 = @(Arkes | Where-Object { $_ -ne $w1 })[0]
[L]::MoveWindow($w2, 820, 526, 770, 480, $true) | Out-Null; Start-Sleep -Milliseconds 800; InFront $w2; $null = Go $b
InFront $w2; Back; $got = WaitAddr $dlg 'Arke 文件 B'
Check 'the second window: its folder' ($got -like '*Arke 文件 B') "address=$got; windows $((Arkes).Count)"
InFront $w1; Back; $got = WaitAddr $dlg 'Arke A'
Check 'back in the first window: its folder' ($got -like '*Arke A') "address=$got"
# The other window comes above the one last used without being used (a program raises it, or it is always on top).
$null = Away $dlg; InFront $w1
$null = [AK]::SetWindowPos($w2, [IntPtr](-1), 0, 0, 0, 0, 0x13); Start-Sleep -Milliseconds 500
Back; $got = WaitAddr $dlg 'Arke A'
Check 'the other window always on top: still the folder of the window last used' ($got -like '*Arke A') "address=$got"
$null = [AK]::SetWindowPos($w2, [IntPtr](-2), 0, 0, 0, 0, 0x13)

Case 'Explorer in between'
Start-Process explorer.exe "`"$c`""; Start-Sleep -Seconds 4
$ex = [G]::FindWindowW('CabinetWClass', [NullString]::Value); [L]::MoveWindow($ex, 820, 526, 770, 480, $true) | Out-Null; Start-Sleep -Milliseconds 600
TitleClick $ex; Back; $got = WaitAddr $dlg 'Explorer C'
Check 'Explorer still jumps' ($got -like '*Explorer C') "address=$got"
InFront $w1; Back; $got = WaitAddr $dlg 'Arke A'
Check 'and Arke after it' ($got -like '*Arke A') "address=$got"

Case 'Arke hangs'
$null = Away $dlg; InFront $w1
$pa = Get-Process arke | Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -First 1; if (-not $pa) { $pa = Get-Process arke | Sort-Object WorkingSet64 -Descending | Select-Object -First 1 }
$null = [AK]::NtSuspendProcess($pa.Handle)
Back; $worst = 0; for ($i = 0; $i -lt 8; $i++) { $s = [Diagnostics.Stopwatch]::StartNew(); Pf fence list | Out-Null; if ($s.ElapsedMilliseconds -gt $worst) { $worst = $s.ElapsedMilliseconds } }
Start-Sleep -Milliseconds 1200; $got = [QS]::Address($dlg)
Check 'suspended just now: the dialog stays, PecoFence answers all the time' ($got -like '*Windows' -and $worst -lt 400) "address=$got, slowest answer $worst ms; $(LastLine $NotRead)"
Start-Sleep -Seconds 6; $n1 = @(PfLogAll | Where-Object { $_ -match $NotRead }).Count
$s = [Diagnostics.Stopwatch]::StartNew(); Chord 0x11 0x47; for ($i = 0; $i -lt 40 -and @(PfLogAll | Where-Object { $_ -match $NotRead }).Count -eq $n1; $i++) { Start-Sleep -Milliseconds 100 }
Check 'hung for some seconds: Ctrl+G gives up at once' ($s.ElapsedMilliseconds -lt 2500 -and ([QS]::Address($dlg)) -like '*Windows') "$(LastLine $NotRead)"
$null = [AK]::NtResumeProcess($pa.Handle); Start-Sleep -Seconds 2
Chord 0x11 0x47; $got = WaitAddr $dlg 'Arke A'
Check 'running again (its answers of before come late): Ctrl+G jumps' ($got -like '*Arke A') "address=$got"

Case 'Arke closed'
$null = Away $dlg; InFront $w1; $null = [L]::PostMessageW($w1, 0x10, [IntPtr]::Zero, [IntPtr]::Zero); Start-Sleep -Seconds 1
Back; $got = WaitAddr $dlg 'Arke 文件 B'
Check 'the window last used is closed, another one is open: that one''s folder' ($got -like '*Arke 文件 B') "address=$got; windows $((Arkes).Count)"
$null = Away $dlg; EndArke; Chord 0x11 0x47; Start-Sleep -Milliseconds 1500; $got = [QS]::Address($dlg)
Check 'Arke ended: Ctrl+G leaves the dialog and says why' ($got -like '*Windows') "address=$got; $(LastLine 'has no folder')"

}
Case 'a window of another program that calls itself ArkeWindow'
if ($Part -eq 'S') { OpenDialog }
if ($ex) { [L]::PostMessageW($ex, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null }
[AK]::Folder = $c; [AK]::Mode = 'yes'; [AK]::Open(820, 40, 760, 300); Start-Sleep -Seconds 2; InFront ([AK]::Win); Back; Start-Sleep -Seconds 1
$mem0 = (Get-Process pecofence | Measure-Object PrivateMemorySize64 -Sum).Sum
foreach ($mode in 'silent', 'yes', 'garbage', 'deep', 'late', 'big', 'good') {
  [AK]::Mode = $mode; $null = Away $dlg; $asked = [AK]::Asked
  $n1 = @(JumpLines).Count; InFront ([AK]::Win); Back
  for ($i = 0; $i -lt 40 -and @(JumpLines).Count -eq $n1; $i++) { Start-Sleep -Milliseconds 100 }; Start-Sleep -Milliseconds $(if ($mode -eq 'late') { 2000 } elseif ($mode -eq 'silent') { 3000 } else { 600 })
  $got = [QS]::Address($dlg); $moves = $mode -eq 'good'
  $ok = if ($moves) { $got -like '*Explorer C' } else { $got -like '*Windows' }
  Check "it answers '$mode': $(if ($moves) { 'its folder, as Arke''s would be' } else { 'the dialog stays' }), PecoFence runs on" ($ok -and [AK]::Asked -gt $asked -and @(Get-Process pecofence -ErrorAction SilentlyContinue).Count -eq 1) "address=$got; asked $([AK]::Asked - $asked); reply taken $([AK]::ReplyResult); $(LastLine $AnyRead)"
}
Start-Sleep -Seconds 1; $mem1 = (Get-Process pecofence | Measure-Object PrivateMemorySize64 -Sum).Sum
# The kit's plugin names arke.exe and powershell.exe; without the second the window is somebody else's.
Check 'the big answer is not kept in memory' (($mem1 - $mem0) / 1MB -lt 30) "private memory $([int]($mem0 / 1MB)) then $([int]($mem1 / 1MB)) MB"

Case 'the same window, of a program the plugin does not name'
$cfg = "$PfApp\config\plugins\arke\1.0.0\plugin.json"
PfQuit; $json = [IO.File]::ReadAllText($cfg); [IO.File]::WriteAllText($cfg, ($json -replace ',\s*"powershell.exe"', '')); PfStart
[AK]::Mode = 'good'; $null = Away $dlg; $asked = [AK]::Asked; InFront ([AK]::Win); Back; Start-Sleep -Milliseconds 1500; $got = [QS]::Address($dlg)
Check 'it is not asked, the dialog stays' ([AK]::Asked -eq $asked -and $got -like '*Windows') "asked $([AK]::Asked - $asked); address=$got"
[L]::PostMessageW([AK]::Win, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null

if ($Part -ne 'S') {
Case 'a folder written with doubled separators'
Start-Process $arke -ArgumentList "`"$c`""; for ($i = 0; $i -lt 60 -and -not (Arkes).Count; $i++) { Start-Sleep -Milliseconds 500 }; Start-Sleep -Seconds 3
$w1 = (Arkes)[0]; [L]::MoveWindow($w1, 820, 40, 770, 380, $true) | Out-Null; Start-Sleep -Milliseconds 800
$null = Ask '{"v":1,"cmd":"open","path":"C:\\\\pf\\\\run\\\\demo\\\\Arke A"}'; Start-Sleep -Milliseconds 1200; Log "doubled separators: $(PaneInUse)"
$null = Away $dlg; InFront $w1; Back; $got = WaitAddr $dlg 'Arke A'; $box = @([W]::Tops('#32770') | Where-Object { [W]::Title($_) -eq 'File Explorer' })
Check 'doubled separators: the dialog jumps, no box of Windows' ($got -like '*Arke A' -and $box.Count -eq 0) "address=$got; boxes $($box.Count)"
foreach ($q in $box) { [L]::PostMessageW($q, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null }; Start-Sleep -Milliseconds 500
}

Case 'cleanup'
Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force
[L]::PostMessageW($dlg, 0x111, [IntPtr]2, [IntPtr]0) | Out-Null; Start-Sleep -Seconds 1
PfQuit; EndArke; CloseWindows