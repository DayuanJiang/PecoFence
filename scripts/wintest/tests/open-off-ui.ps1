# ShellExecuteEx off the UI thread (round 2026-12-07). A script row, a note link, the manual and the
# other pages PecoFence opens asked Windows inside a command on the UI thread: ShellExecuteEx comes
# back only once the program has started, or once a box of Windows is answered (the target is gone,
# the program asks for administrator rights), and no fence did anything until then. Now a thread of
# its own asks, as for an icon's double-click.
#   A  a row whose file is gone: Windows' box comes where it came before and belongs to the hidden
#      window an icon's open has; while it stands PecoFence answers the command line and another
#      fence takes a click
#   B  a row that opens a program asking for administrator rights, with the desktop in front
#      before the click: the UAC prompt is in front; PecoFence answers while it waits
#   N  the same with another program's window in front, and with a fence in front: the prompt is
#      in front (with the fence itself as the owner it waited in the taskbar, GitHub #284's fault)
#   L  a launcher plugin's item that asks for administrator rights (pf.launch.open), with the
#      desktop, another program's window and a fence in front: the prompt is in front
#   C  rows that open a web address, a text file and a folder: they open; the click's command is
#      short, and the log says how long Windows took on the thread
#   P  a plugin's pf.open and pf.openSystem (the call's own thread asks Windows; the plugin gets
#      the answer as before)
#   Q  PecoFence quits while Windows still starts what a row or an icon opened (the program's file
#      is kept from opening for some seconds, assets\hold-open.ps1): the fences, the tray icon and
#      every window go at once, the end's line is in the log and the name is given up, and only
#      the process stays until the program has started. A PecoFence started in that time starts as
#      any other: its own helper and watchdog, the same fences; also with the log held by a viewer.
#      At the end of the Windows session itself the process does not stay
# Parts B, N and L need "scripts/wintest/uac.sh answer <box> Escape &" on the dev box beside the run (the
# prompt is on the secure desktop). On a build before the change the checks marked (new) fail.
trap { PfTrap $_; continue }
if (-not $Part) { $Part = 'ABNLCPQ' }
# --var Reps=5: each way of parts B, N and L that many times.
if (-not $Reps) { $Reps = 1 }
$script:OuN = 0
Add-Type @'
using System; using System.Text; using System.Diagnostics; using System.Runtime.InteropServices;
public static class Ou {
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc f, IntPtr l);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsWindowEnabled(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetWindow(IntPtr h, uint cmd);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetWindowTextW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll", SetLastError=true)] static extern IntPtr OpenInputDesktop(uint f, bool inherit, uint access);
  [DllImport("user32.dll")] static extern bool CloseDesktop(IntPtr h);
  public static uint ThreadOf(IntPtr h) { uint pid; return GetWindowThreadProcessId(h, out pid); }
  [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr p, EnumProc f, IntPtr l);
  public static int PidOf(IntPtr h) { uint pid; GetWindowThreadProcessId(h, out pid); return (int)pid; }
  [StructLayout(LayoutKind.Sequential)] struct RC { public int L, T, R, B; }
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RC r);
  // The windows of a process, top-level ones and children of other programs' windows, "class 'title' left,top
  // width x height" each. seen: those a person can see (shown, with a size); else all of PecoFence's own classes,
  // hidden ones too, which another program finds by their class.
  public static string Windows(int pid, bool seen) {
    var sb = new StringBuilder();
    EnumProc one = (h, l) => {
      if (PidOf(h) != pid) return true;
      RC r; GetWindowRect(h, out r); var c = new StringBuilder(256); GetClassNameW(h, c, 256); var t = new StringBuilder(256); GetWindowTextW(h, t, 256);
      bool sized = r.R > r.L && r.B > r.T;
      if (seen ? IsWindowVisible(h) && sized : c.ToString().StartsWith("PecoFence."))
        sb.Append("[" + c + " '" + t + "' " + r.L + "," + r.T + " " + (r.R - r.L) + "x" + (r.B - r.T) + (IsWindowVisible(h) ? "" : " hidden") + "] ");
      return true; };
    EnumWindows((h, l) => { one(h, l); EnumChildWindows(h, one, IntPtr.Zero); return true; }, IntPtr.Zero);
    return sb.ToString().Trim();
  }
  static string Proc(IntPtr h) { uint pid; GetWindowThreadProcessId(h, out pid); try { return Process.GetProcessById((int)pid).ProcessName; } catch { return "?"; } }
  public static string Desc(IntPtr h) {
    if (h == IntPtr.Zero) return "none";
    var c = new StringBuilder(256); GetClassNameW(h, c, 256); var t = new StringBuilder(256); GetWindowTextW(h, t, 256);
    return Proc(h) + " " + c + " '" + t + "'" + (IsIconic(h) ? " minimized" : "");
  }
  // As tests/284-uac-prompt.ps1: the secure desktop of a UAC prompt cannot be opened from pf's session.
  public static string State() {
    IntPtr d = OpenInputDesktop(0, false, 1); string desk = d == IntPtr.Zero ? "cannot be opened" : "Default"; if (d != IntPtr.Zero) CloseDesktop(d);
    var sb = new StringBuilder("input desktop " + desk + "; foreground [" + Desc(GetForegroundWindow()) + "]; prompt windows:");
    EnumWindows((h, l) => { if (IsWindowVisible(h) && Proc(h) == "consent") sb.Append(" [" + Desc(h) + "]"); return true; }, IntPtr.Zero);
    return sb.ToString();
  }
}
'@

# The clickable rows of a script fence, as in tests/owner-script-rows.ps1.
function RowRects($w) {
  $v = DumpVal $w 'script_rows'
  if (-not $v -or $v -eq '-') { return @() }
  return @($v -split ';' | ForEach-Object {
    $pair = $_ -split ':'; $n = $pair[1] -split ','
    [pscustomobject]@{ i = [int]$pair[0]; l = [double]$n[0]; t = [double]$n[1]; r = [double]$n[2]; b = [double]$n[3] }
  })
}
function WaitRows($title, $n, $sec = 30) {
  for ($k = 0; $k -lt $sec * 2; $k++) { $w = DumpOf $title 3; if (@(RowRects $w).Count -ge $n) { return $w }; Start-Sleep -Milliseconds 300 }
  return $w
}
function RowPt($title, $line) {
  $w = DumpOf $title 5
  $p = @(RowRects $w | Where-Object { $_.i -eq $line }) | Select-Object -First 1
  if (-not $p) { Log "line $line of $title is no clickable row: $(DumpVal $w 'script_rows')"; return $null }
  $sc = [double](DumpVal $w 'content_y') / 36.0
  return @([int]($w.l + [double](DumpVal $w 'content_x') + ($p.l + $p.r) / 2 * $sc), [int]($w.t + [double](DumpVal $w 'content_y') + ($p.t + $p.b) / 2 * $sc))
}
function ClickRow($title, $line) {
  $at = RowPt $title $line
  if (-not $at) { return $false }
  [G]::Click($at[0], $at[1]); return $true
}
# PecoFence's boxes of Windows on screen (the class of a message box).
function OuBoxes() { return @([W]::Tops('#32770') | Where-Object { [W]::ProcOf($_) -eq 'pecofence' -and [G]::IsWindowVisible($_) }) }
# The command line's "fence list" with a limit: how long it took, or -1 when it had not answered.
function OuCli([int]$limit = 4000) {
  $sw = [Diagnostics.Stopwatch]::StartNew()
  $p = Start-Process "$PfApp\pecofence-cli.exe" -ArgumentList 'fence', 'list' -PassThru -WindowStyle Hidden -RedirectStandardOutput "$PfRun\ou-cli.txt"
  $done = $p.WaitForExit($limit); $ms = [int]$sw.ElapsedMilliseconds
  if (-not $done) { $p | Stop-Process -Force -ErrorAction SilentlyContinue; return -1 }
  return $ms
}
# What the log has since line $from: the commands of 8 ms and more, and the opens' own line.
$script:OuFrom = 0
function OuMark() { $script:OuFrom = @(Get-Content (PfLogPath) -Encoding UTF8).Count }
function OuSince() {
  $all = @(Get-Content (PfLogPath) -Encoding UTF8)
  if ($all.Count -le $script:OuFrom) { return @() }
  return @($all[$script:OuFrom..($all.Count - 1)])
}
function OuSaid($name) {
  $l = @(OuSince)
  $cmds = @($l | ForEach-Object { if ($_ -match 'slow command ms=([\d.]+) command="?(\w+)') { "$($Matches[2]) $($Matches[1])" } })
  $msgs = @($l | ForEach-Object { if ($_ -match 'slow message ms=([\d.]+)') { [double]$Matches[1] } })
  $open = @($l | ForEach-Object { if ($_ -match 'open: Windows was asked on a thread of its own.* what="?([^"]+?)"? ok=(\w+).* ms=([\d.]+)') { "$($Matches[1]) ok=$($Matches[2]) $($Matches[3])" } })
  $stall = @($l | Where-Object { $_ -match 'UI thread not responding|UI thread responding again' } | ForEach-Object { if ($_ -match '(UI thread \w+ \w+ ?\w* ms=\d+)') { $Matches[1] } })
  $longest = if ($msgs.Count) { ($msgs | Measure-Object -Maximum).Maximum } else { 0 }
  Log "OU $name | commands (ms): $($cmds -join ', ') | longest message of the UI thread: $longest ms | thread's open (ms): $($open -join ', ') | hang watch: $($stall -join ', ')"
  $worst = 0.0
  foreach ($c in $cmds) { $ms = [double](($c -split ' ')[1]); if ($ms -gt $worst) { $worst = $ms } }
  return @{ worst = $worst; longest = $longest; open = $open; stall = $stall }
}

Case 'setup'
CloseWindows
Set-Culture en-US
Get-Process msedge, notepad -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force "$PfRun\ou-docs" | Out-Null
Set-Content "$PfRun\ou-note.txt" 'a text file' -Encoding ASCII
# A program whose manifest asks for administrator rights, as tests/284-uac-prompt.ps1 builds it.
Set-Content "$PfRun\ou.manifest" @'
<?xml version="1.0" encoding="utf-8"?>
<assembly manifestVersion="1.0" xmlns="urn:schemas-microsoft-com:asm.v1">
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges>
    <requestedExecutionLevel level="requireAdministrator" uiAccess="false"/>
  </requestedPrivileges></security></trustInfo>
</assembly>
'@ -Encoding ASCII
Set-Content "$PfRun\ou.cs" @'
using System; using System.Windows.Forms;
static class P { [STAThread] static void Main(string[] a) {
  // When it started, for the steps (it closes by itself 2.5 s later).
  try { System.IO.File.AppendAllText(Application.ExecutablePath + ".started", DateTime.UtcNow.ToString("o") + "\r\n"); } catch { }
  var f = new Form(); f.Text = "ou program"; f.Width = 320; f.Height = 140;
  var t = new Timer(); t.Interval = 2500; t.Tick += (s, e) => f.Close(); t.Start(); Application.Run(f); } }
'@ -Encoding ASCII
& "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /target:winexe "/win32manifest:$PfRun\ou.manifest" "/out:$PfRun\ou-admin.exe" "$PfRun\ou.cs" | Out-Null
# The same program without the manifest: it starts without a prompt (part Q).
& "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /target:winexe "/out:$PfRun\ou-plain.exe" "$PfRun\ou.cs" | Out-Null
Check 'setup: the test programs are built' ((Test-Path "$PfRun\ou-admin.exe") -and (Test-Path "$PfRun\ou-plain.exe")) ''
# A program runs once here before a timed part opens it: Windows checks a program file it has never run, and on a
# box just started that took 1.0 to 3.2 s for a new program (0.03 to 0.08 s on a box that has run for a while;
# 0.005 s the second time). With that check on top, the open of part Q1, held for 9 s, was still out when the
# exit's 10 s were over: the program did not start (once in three runs as a box's first job).
function OuFirstRun([string]$exe) {
  $sw = [Diagnostics.Stopwatch]::StartNew()
  Start-Process $exe
  for ($i = 0; $i -lt 300 -and -not (Test-Path "$exe.started"); $i++) { Start-Sleep -Milliseconds 50 }
  Log "setup: the first run of $(Split-Path $exe -Leaf) began $([int]$sw.ElapsedMilliseconds) ms after it was asked for (Windows' check of a program it has never run)"
  Get-Process ([IO.Path]::GetFileNameWithoutExtension($exe)) -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
}
OuFirstRun "$PfRun\ou-plain.exe"
$rows = @"
# <pecofence.allow>run</pecofence.allow>
"gone | open=$PfRun\gone-file.txt"
"admin | open=$PfRun\ou-admin.exe"
"web | open=https://example.com/"
"text | open=$PfRun\ou-note.txt"
"folder | open=$PfRun\ou-docs"
"plain | open=$PfRun\ou-plain.exe"
"@
Set-Content "$PfRun\ou-rows.ps1" -Value $rows -Encoding UTF8
Set-Content "$PfRun\ou-other.ps1" -Value '"copy | copy=OU-OTHER-COPIED"' -Encoding UTF8
# A plugin whose rows call pf.open and pf.openSystem in a click and show what came back.
New-Item -ItemType Directory -Force "$PfRun\ou-plugin" | Out-Null
Set-Content "$PfRun\ou-plugin\plugin.json" '{ "id": "ou-open", "version": "1.0.0", "api": 1, "layer": "light", "name": { "en": "Open test" }, "description": { "en": "For tests/open-off-ui.ps1." }, "author": "DayuanJiang", "minPecoFence": "0.4.0", "permissions": { "links": ["example.com"] } }' -Encoding UTF8
Set-Content "$PfRun\ou-plugin\main.js" @'
let said = "nothing yet";
const show = () => pf.show({ rows: [{ text: "open a page", id: "page" }, { text: "open Task Manager", id: "tm" }, { text: said }] });
pf.on("start", show);
pf.on("click", async (c) => {
  try {
    if (c.id === "page") await pf.open("https://example.com/"); else if (c.id === "tm") await pf.openSystem("taskmgr"); else return;
    said = "ok " + c.id;
  } catch (e) { said = "error " + c.id + " " + e.message; }
  show();
});
'@ -Encoding UTF8
Set-Content "$PfRun\ou-plugin\README.md" '# Open test' -Encoding UTF8
PfPlacePlugin "$PfRun\ou-plugin" 'ou-open'
PfPlacePlugin 'C:\pf\kit\assets\launcher' 'launcher'
PfStart -Script (DumpScript 500 25 3000)
Pf settings set featureTips false | Out-Null
Start-Sleep -Seconds 2
ClearFences
Pf fence create --script "$PfRun\ou-rows.ps1" --title Rows --rect '120,110,420,260' | Out-Null
Pf fence create --script "$PfRun\ou-other.ps1" --title Other --rect '120,420,420,120' | Out-Null
$PlugId = PfPluginFence 'Plug' '600,110,360,160' 'ou-open'
if ($Part -match 'Q') {
  Copy-Item "$PfRun\ou-plain.exe" "$PfRun\ou-docs\ou-icon.exe" -Force
  OuFirstRun "$PfRun\ou-docs\ou-icon.exe"
  Pf fence create --portal "$PfRun\ou-docs" --title Docs --rect '1000,110,300,180' | Out-Null
}
$w = WaitRows 'Rows' 6
$o = WaitRows 'Other' 1
$pl = WaitRows 'Plug' 2
Check 'setup: the plugin fence shows its two rows' (@(RowRects $pl).Count -ge 2) "Plug: $(DumpVal $pl 'script_rows'); shows: $((FenceOut $PlugId) -replace '\s+', ' ')"
Check 'setup: the two script fences show their rows' (@(RowRects $w).Count -eq 6 -and @(RowRects $o).Count -eq 1) "Rows: $(DumpVal $w 'script_rows'); Other: $(DumpVal $o 'script_rows')"
# The launcher plugin's fence with the program that asks for administrator rights, added by the
# fence menu's dialog (part L).
$LaunchId = ''
if ($Part -match 'L') {
  $LaunchId = PfPluginFence 'Launch' '600,320,360,200' 'launcher'
  Start-Sleep -Seconds 3
  $lr = (FenceGet $LaunchId).windowRect
  [G]::RClick($lr.x + 120, $lr.y + $lr.h - 40); $lm = MenuWin 5
  MenuPick '^Add a program' $lm | Out-Null
  $dlg = WaitWin '#32770' 10
  if ($dlg -ne [IntPtr]::Zero) { [QS]::SetFileName($dlg, "$PfRun\ou-admin.exe"); Start-Sleep -Milliseconds 300; [G]::Press(0x0D) }
  for ($k = 0; $k -lt 20 -and (FenceOut $LaunchId) -notmatch 'ou-admin'; $k++) { Start-Sleep -Milliseconds 500 }
  Check 'setup: the launcher fence has the program that asks for administrator rights' ((FenceOut $LaunchId) -match 'ou-admin') "dialog=$dlg; the launcher shows: $((FenceOut $LaunchId) -replace '\s+', ' ')"
  ParkMouse
}
$Ctl = [G]::FindWindowW('PecoFence.Control', [NullString]::Value)
$UiThread = [Ou]::ThreadOf($Ctl)
ParkMouse

function OuGone() {
  trap { PfTrap $_; continue }
  Case 'A a row whose file is gone'
  OuMark
  $clicked = ClickRow 'Rows' 0
  $box = [IntPtr]::Zero
  for ($k = 0; $k -lt 40 -and $box -eq [IntPtr]::Zero; $k++) { Start-Sleep -Milliseconds 150; $box = @(OuBoxes) | Select-Object -First 1; if (-not $box) { $box = [IntPtr]::Zero } }
  Start-Sleep -Milliseconds 600
  $owner = if ($box -ne [IntPtr]::Zero) { [Ou]::GetWindow($box, 4) } else { [IntPtr]::Zero }
  $said = if ($box -ne [IntPtr]::Zero) { "$([W]::Title($box)) :: $([W]::Statics($box))" } else { '' }
  $fg = [Ou]::GetForegroundWindow()
  $enabled = [Ou]::IsWindowEnabled($w.hwnd)
  $boxThread = if ($box -ne [IntPtr]::Zero) { [Ou]::ThreadOf($box) } else { 0 }
  Shot 'a1-box'
  $place = if ($box -ne [IntPtr]::Zero) { [W]::Info($box) } else { '' }
  Log "A box=$box '$said' at [$place] owner=[$([Ou]::Desc($owner))] row's fence=$($w.hwnd) foreground=[$([Ou]::Desc($fg))] fence enabled=$enabled box thread=$boxThread UI thread=$UiThread"
  Check 'A Windows'' box about the gone file comes' ($clicked -and $box -ne [IntPtr]::Zero -and $said -match 'gone-file') "clicked=$clicked box='$said'"
  Check 'A the box belongs to the hidden window an open has, as for an icon (before: to the row''s fence)' ($owner -ne $w.hwnd -and [Ou]::Desc($owner) -match '^pecofence Static') "owner [$([Ou]::Desc($owner))], the fence $($w.hwnd)"
  Check 'A the box stands where it stood before, in the middle of the screen' ($place -match ' 506,325,1078,465$') "box: $place"
  # Where it stands: above the fences. Which window has the keyboard then is logged to compare builds.
  $above = "$([W]::Above())"
  Check 'A the box stands above the fences, as before' ($above -match '#32770') "foreground [$([Ou]::Desc($fg))]; above the fences: $above"
  Check 'A the row''s fence stays in use while the box stands (before: it took no click)' $enabled "enabled=$enabled"
  # While the box stands: the command line, a click on another fence, the UI thread's answer.
  $cli = OuCli 4000
  Set-Clipboard -Value 'nothing yet'
  $c2 = ClickRow 'Other' 0
  Start-Sleep -Milliseconds 900
  $clip = "$(Get-Clipboard)".Trim()
  $ping = [Th]::MaxPing($Ctl, 1200)
  Check 'A (new) PecoFence answers the command line while the box stands' ($cli -ge 0 -and $cli -lt 2000) "fence list: $(if ($cli -lt 0) { 'no answer in 4 s' } else { "$cli ms" })"
  Check 'A (new) another fence takes a click while the box stands' ($c2 -and $clip -eq 'OU-OTHER-COPIED') "clicked=$c2 clipboard='$clip'"
  Check 'A the UI thread answers a message within 100 ms while the box stands' ($ping -lt 100) "longest answer $ping ms"
  # The box is closed (its OK): it and nothing else goes.
  $stood = [Diagnostics.Stopwatch]::StartNew()
  if ($box -ne [IntPtr]::Zero) { [W]::PostMessageW($box, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null }
  for ($k = 0; $k -lt 30 -and @(OuBoxes).Count; $k++) { Start-Sleep -Milliseconds 150 }
  Start-Sleep -Milliseconds 700
  $s = OuSaid 'A gone file'
  Check 'A the box closes and the fence takes clicks again' (@(OuBoxes).Count -eq 0 -and [Ou]::IsWindowEnabled($w.hwnd)) "boxes left $(@(OuBoxes).Count), fence enabled=$([Ou]::IsWindowEnabled($w.hwnd))"
  Check 'A (new) the click''s command did not last as long as the box stood' ($s.worst -lt 300) "longest command $($s.worst) ms; the box stood about 4 s"
  Check 'A (new) the log says how long Windows took on the thread, and that nothing opened' (@($s.open | Where-Object { $_ -match '^script row ok=false' }).Count -eq 1) "$($s.open -join '; ')"
  ParkMouse
}

# $front: what has the keyboard before the click: 'desktop' (a click on the bare desktop),
# 'notepad' (another program's window, clicked) or 'fence' (the title of another fence, clicked).
# $what: 'row' (the script row) or 'launcher' (the launcher plugin's item).
function OuAdmin([string]$front = 'desktop', [string]$what = 'row') {
  trap { PfTrap $_; continue }
  Case "B a $what that opens a program asking for administrator rights ($front in front before the click)"
  if ($front -eq 'notepad') {
    if (-not (Get-Process notepad -ErrorAction SilentlyContinue)) { Start-Process notepad.exe; Start-Sleep -Seconds 2 }
    $np = (Get-Process notepad | Select-Object -First 1).MainWindowHandle
    [L]::MoveWindow($np, 1000, 560, 500, 260, $true) | Out-Null
    [G]::Click(1200, 572); Start-Sleep -Milliseconds 500
  } elseif ($front -eq 'fence') {
    $of = DumpOf 'Other' 5
    [G]::Click($of.l + 200, $of.t + 14); Start-Sleep -Milliseconds 500
  } else {
    DeskClick | Out-Null; Start-Sleep -Milliseconds 500
  }
  Log "B before the click: foreground [$([Ou]::Desc([Ou]::GetForegroundWindow()))]"
  for ($k = 0; $k -lt 3 -and (Get-Process consent -ErrorAction SilentlyContinue); $k++) { Set-Content "$PfRun\uac-end-0$k.txt" 'x'; Start-Sleep -Seconds 5; Remove-Item "$PfRun\uac-end-0$k.txt" -ErrorAction SilentlyContinue }
  OuMark
  if ($what -eq 'launcher') {
    $lr = (FenceGet $LaunchId).windowRect
    $clicked = OcrClick 'ou-admin' $lr.x $lr.y $lr.w $lr.h
    if (-not $clicked) { [G]::Click($lr.x + 90, $lr.y + 50); $clicked = $true; Log 'B the launcher item was not read on the screen: its first row is clicked' }
  } else {
    $clicked = ClickRow 'Rows' 1
  }
  for ($i = 0; $i -lt 40 -and -not (Get-Process consent -ErrorAction SilentlyContinue); $i++) { Start-Sleep -Milliseconds 250 }
  $up = [bool](Get-Process consent -ErrorAction SilentlyContinue)
  $where = 'no prompt'
  for ($i = 0; $i -lt 10 -and $up; $i++) {
    $st = [Ou]::State()
    if ($st -match 'input desktop cannot be opened') { $where = 'in front (it has the screen: the secure desktop)'; break }
    if ($st -match 'foreground \[consent ') { $where = 'in front (on the user''s desktop)'; break }
    $where = if ($st -match 'prompt windows: \[consent [^\]]* minimized\]') { 'minimized in the taskbar' } else { 'not in front' }
    Start-Sleep -Milliseconds 250
  }
  Log "B prompt: $where :: $([Ou]::State())"
  # Measured while the prompt has the screen; the checks come when it is gone (no picture of a
  # failed check can be taken of the secure desktop).
  $cli = OuCli 4000
  $ping = [Th]::MaxPing($Ctl, 1200)
  # The prompt is ended from the dev box (uac.sh answer): Esc for one in front.
  $ids = @(Get-Process consent -ErrorAction SilentlyContinue | ForEach-Object Id)
  $script:OuN++
  $f = "$PfRun\uac-$(if ($where -like 'in front*') { 'now' } else { 'end' })-$($script:OuN).txt"
  Set-Content $f 'x'
  $left = $ids.Count
  for ($i = 0; $i -lt 100 -and $left -ge $ids.Count -and $ids.Count; $i++) { Start-Sleep -Milliseconds 250; $left = @(Get-Process consent -ErrorAction SilentlyContinue | Where-Object { $ids -contains $_.Id }).Count }
  Remove-Item $f -ErrorAction SilentlyContinue
  Start-Sleep -Milliseconds 800
  $new = if ($front -eq 'desktop' -and $what -eq 'row') { '' } else { '(new) ' }
  Check "B $($new)the UAC prompt comes and is in front" ($clicked -and $up -and $where -like 'in front*') "clicked=$clicked prompt=$up, $where"
  Check 'B (new) PecoFence answers the command line while the prompt waits' ($cli -ge 0 -and $cli -lt 2000) "fence list: $(if ($cli -lt 0) { 'no answer in 4 s' } else { "$cli ms" })"
  Check 'B (new) the UI thread answers a message within 100 ms while the prompt waits' ($ping -lt 100) "longest answer $ping ms"
  Check 'B the prompt is ended from the dev box (uac.sh answer <box> Escape runs beside the steps)' ($ids.Count -gt 0 -and $left -lt $ids.Count) "consent.exe before $($ids.Count), left $left"
  Start-Sleep -Seconds 2
  $boxes = @(OuBoxes)
  Log "B after the refused prompt: boxes of Windows: $(($boxes | ForEach-Object { [W]::Title($_) + ' :: ' + [W]::Statics($_) }) -join ' / ')"
  foreach ($d in $boxes) { [W]::PostMessageW($d, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null }
  Start-Sleep -Milliseconds 700
  $s = OuSaid 'B administrator prompt'
  Check 'B (new) the click''s command did not last as long as the prompt waited' ($s.worst -lt 300 -and @($s.stall).Count -eq 0) "longest command $($s.worst) ms; hang watch: $($s.stall -join ', ')"
  ParkMouse
}

function OuOpens() {
  trap { PfTrap $_; continue }
  Case 'C rows that open a web address, a text file and a folder'
  OuMark
  $t0 = Get-Date
  $clicked = ClickRow 'Rows' 2
  $edge = 0
  for ($k = 0; $k -lt 60 -and -not $edge; $k++) { Start-Sleep -Milliseconds 250; $edge = @(Get-Process msedge -ErrorAction SilentlyContinue | Where-Object { $_.StartTime -ge $t0 }).Count }
  Start-Sleep -Seconds 2
  $s1 = OuSaid 'C web address'
  Check 'C the web address opens in the browser' ($clicked -and $edge -gt 0) "clicked=$clicked new msedge processes=$edge"
  Get-Process msedge -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue; Start-Sleep -Milliseconds 800; ParkMouse
  OuMark
  $clicked = ClickRow 'Rows' 3
  $np = $false
  for ($k = 0; $k -lt 40 -and -not $np; $k++) { Start-Sleep -Milliseconds 200; $np = [bool](Get-Process notepad -ErrorAction SilentlyContinue) }
  Start-Sleep -Seconds 1
  $s2 = OuSaid 'C text file'
  Check 'C the text file opens in Notepad' ($clicked -and $np) "clicked=$clicked notepad=$np"
  Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue; Start-Sleep -Milliseconds 500; ParkMouse
  OuMark
  $clicked = ClickRow 'Rows' 4
  for ($k = 0; $k -lt 40 -and (Explorers) -notmatch 'ou-docs'; $k++) { Start-Sleep -Milliseconds 200 }
  $ex = "$(Explorers)"
  Start-Sleep -Seconds 1
  $s3 = OuSaid 'C folder'
  Check 'C the folder opens in Explorer' ($clicked -and $ex -match 'ou-docs') "clicked=$clicked explorer windows: $ex"
  CloseWindows; ParkMouse
  $worst = [Math]::Max($s1.worst, [Math]::Max($s2.worst, $s3.worst))
  $opens = @($s1.open) + @($s2.open) + @($s3.open)
  Check 'C (new) the three clicks'' commands took under 50 ms each' ($worst -lt 50) "longest command $worst ms (web $($s1.worst), text $($s2.worst), folder $($s3.worst))"
  Check 'C (new) the log has the three opens with the time Windows took on the thread' (@($opens | Where-Object { $_ -match '^script row ok=true' }).Count -eq 3) "$($opens -join '; ')"
}

function OuPlugin() {
  trap { PfTrap $_; continue }
  Case 'P a plugin''s pf.open and pf.openSystem'
  Get-Process msedge, Taskmgr -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  OuMark
  $t0 = Get-Date
  $clicked = ClickRow 'Plug' 0
  $edge = 0
  for ($k = 0; $k -lt 60 -and -not $edge; $k++) { Start-Sleep -Milliseconds 250; $edge = @(Get-Process msedge -ErrorAction SilentlyContinue | Where-Object { $_.StartTime -ge $t0 }).Count }
  Start-Sleep -Seconds 2
  $shows = "$(FenceOut $PlugId)" -replace '\s+', ' '
  $line = @(OuSince | Where-Object { $_ -match 'plugin opened a page or Task Manager' }) | Select-Object -Last 1
  $said = if ("$line" -match 'plugin opened a page or Task Manager(.*)') { $Matches[1] } else { 'no line' }
  $s1 = OuSaid 'P pf.open'
  Check 'P pf.open opens the page in the browser and the plugin gets its answer' ($clicked -and $edge -gt 0 -and $shows -match 'ok page' -and "$line" -match 'ok=true') "clicked=$clicked new msedge processes=$edge; the plugin shows: $shows; the log: $said"
  Get-Process msedge -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue; Start-Sleep -Milliseconds 800; ParkMouse
  OuMark
  $clicked = ClickRow 'Plug' 1
  $tm = $false
  for ($k = 0; $k -lt 40 -and -not $tm; $k++) { Start-Sleep -Milliseconds 250; $tm = [bool](Get-Process Taskmgr -ErrorAction SilentlyContinue) }
  Start-Sleep -Seconds 1
  $shows = "$(FenceOut $PlugId)" -replace '\s+', ' '
  $s2 = OuSaid 'P pf.openSystem'
  Check 'P pf.openSystem starts Task Manager and the plugin gets its answer' ($clicked -and $tm -and $shows -match 'ok tm') "clicked=$clicked Task Manager=$tm; the plugin shows: $shows"
  Get-Process Taskmgr -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  $worst = [Math]::Max($s1.longest, $s2.longest)
  Check 'P the two calls keep the UI thread under 50 ms' ($worst -lt 50) "longest message of the UI thread $worst ms (pf.open $($s1.longest), pf.openSystem $($s2.longest))"
  ParkMouse
}

# The pecofence programs that run, oldest first: "name pid<-parent pid".
function OuProcs() { return (@(Get-CimInstance Win32_Process -Filter "Name like 'pecofence%'" | Sort-Object CreationDate | ForEach-Object { "$($_.Name -replace '\.exe$', '') $($_.ProcessId)<-$($_.ParentProcessId)" }) -join ', ') }
# The names of the programs in such a list that process $id started.
function OuKids([string]$procs, [int]$id) { return (@($procs -split ', ' | Where-Object { $_ -match "<-$id$" } | ForEach-Object { ($_ -split ' ')[0] } | Sort-Object) -join ' + ') }
function OuRuns([int]$id) { return ($id -gt 0 -and [bool](Get-Process -Id $id -ErrorAction SilentlyContinue)) }
# The log's lines from $since on: of the run that ends and of the one started after it (a start puts the log
# aside as .prev.log).
function OuLogs([datetime]$since) {
  $stamp = $since.ToString('yyyy-MM-ddTHH:mm:ss.ffffff') + 'Z'
  $cur = PfLogPath
  return @(@(($cur -replace '\.log$', '.prev.log'), $cur) | Where-Object { Test-Path $_ } | ForEach-Object { Get-Content $_ -Encoding UTF8 } |
    Where-Object { $_ -match '^\d{4}-' -and [string]::CompareOrdinal($_, $stamp) -ge 0 })
}
function OuLine([datetime]$since, [string]$regex, [switch]$First) {
  $l = @(OuLogs $since | Where-Object { $_ -match $regex })
  if ($First) { return ($l | Select-Object -First 1) }
  return ($l | Select-Object -Last 1)
}
# Milliseconds from log line $from to log line $line (or to a moment of this computer's clock); -1 without both.
function OuMs($line, $from) {
  $b = LogTime $from
  $a = if ($line -is [datetime]) { $line } else { LogTime $line }
  if ($a -and $b) { return [int]($a - $b).TotalMilliseconds }
  return -1
}
# The place of the fences on screen (they are within 120..1300 x 110..540).
function OuPlace([string]$name) { return (Crop $name 100 90 1240 470) }

# One quit while an open is still inside Windows (the opened program's file is kept from opening for $holdMs,
# assets\hold-open.ps1). $way: 'a row' or 'an icon'; $by: 'the tray menu', 'a request to close' (WM_ENDSESSION with
# ENDSESSION_CLOSEAPP, as a package update and the kit's PfQuit send it) or 'the end of the session' (WM_ENDSESSION
# without it, as a sign-out sends it: the exit does not wait then); $again: '' or how
# PecoFence is started again while the old process still waits: 'plain', or 'viewer' with the log held by a
# program that does not let it be renamed, as a log viewer does (the new start can only copy it then).
# -Settings: the settings window is open when PecoFence quits.
function OuQuitRound([string]$q, [string]$way, [string]$by, [int]$holdMs, [string]$again = '', [switch]$Settings) {
  trap { PfTrap $_; continue }
  Case "$q PecoFence quits by $by while Windows still starts what $way opened$(if ($Settings) { ', the settings window open' })$(if ($again) { "; PecoFence is started again meanwhile ($again)" })"
  Get-Process ou-plain, ou-icon -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  $file = if ($way -eq 'an icon') { "$PfRun\ou-docs\ou-icon.exe" } else { "$PfRun\ou-plain.exe" }
  $prog = [IO.Path]::GetFileNameWithoutExtension($file)
  $old = [Ou]::PidOf([G]::FindWindowW('PecoFence.Control', [NullString]::Value))
  # Kept open: the time the process ended is asked of it afterwards.
  $oldP = Get-Process -Id $old; [void]$oldP.Handle
  $stateBefore = (StateText) -join ' / '
  $procsBefore = OuProcs
  $since = [datetime]::UtcNow
  $out = "$PfRun\ou-hold-$q.txt"
  Remove-Item $out -ErrorAction SilentlyContinue
  Start-Process powershell -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', 'C:\pf\kit\assets\hold-open.ps1', '-Path', $file, '-HoldMs', "$holdMs", '-Out', $out -WindowStyle Hidden
  for ($i = 0; $i -lt 100 -and -not (Test-Path $out); $i++) { Start-Sleep -Milliseconds 100 }
  $clicked = $false
  if ($way -eq 'an icon') {
    $name = @(@(PfJson item list --fence Docs) | Where-Object { $_ -and "$($_.name)" -match '^ou-icon' } | ForEach-Object { $_.name }) | Select-Object -First 1
    $at = if ($name) { ItemPt 'Docs' $name } else { $null }
    if ($at) { DblClick $at[0] $at[1]; $clicked = $true }
  } else { $clicked = ClickRow 'Rows' 5 }
  for ($i = 0; $i -lt 50 -and "$(Get-Content $out -ErrorAction SilentlyContinue)" -notmatch 'broke'; $i++) { Start-Sleep -Milliseconds 100 }
  if ($Settings) { Pf settings open-ui | Out-Null; $sw0 = WaitWin 'PecoFence.Settings' 8; Start-Sleep -Milliseconds 500; Log "$q settings window: $sw0" }
  Start-Sleep -Milliseconds 300
  $shown = OuPlace "$q-0-before-the-quit"
  if ($by -eq 'the tray menu') { $asked = [bool](TrayPick '^Exit PecoFence') }
  else {
    $r = [IntPtr]::Zero; $h = [G]::FindWindowW('PecoFence.Control', [NullString]::Value)
    $kind = if ($by -eq 'the end of the session') { [IntPtr]0 } else { [IntPtr]1 }
    [G]::SendMessageTimeoutW($h, 0x11, [IntPtr]0, $kind, 2, 5000, [ref]$r) | Out-Null
    [G]::SendMessageTimeoutW($h, 0x16, [IntPtr]1, $kind, 2, 5000, [ref]$r) | Out-Null
    $asked = $h -ne [IntPtr]::Zero
  }
  # Every 20 ms: is a window of the old process still to be seen?
  $goneAt = $null; $seen = ''; $sw = [Diagnostics.Stopwatch]::StartNew()
  while (-not $goneAt -and $sw.ElapsedMilliseconds -lt 3000) { $seen = [Ou]::Windows($old, $true); if (-not $seen) { $goneAt = [datetime]::UtcNow } else { Start-Sleep -Milliseconds 20 } }
  $endLine = $null
  for ($i = 0; $i -lt 75 -and -not $endLine; $i++) { $endLine = OuLine $since ': process exiting'; if (-not $endLine) { Start-Sleep -Milliseconds 200 } }
  $ranAtLine = OuRuns $old
  $startedAtLine = [bool](@(Get-Content "$file.started" -ErrorAction SilentlyContinue | Where-Object { $_ } | Where-Object { [datetime]::Parse($_).ToUniversalTime() -ge $since }).Count)
  # What another program still finds of the old process: its windows by their class.
  $found = [Ou]::Windows($old, $false)
  $quitLine = OuLine $since 'quit: the fences fade out first|session ending: quitting' -First
  $goneMs = if ($goneAt) { OuMs $goneAt $quitLine } else { -1 }
  if ($by -eq 'the end of the session') {
    # Windows ends the session's programs: the process does not stay for the open.
    $oldLeft = -not $oldP.WaitForExit(12000)
    $oldGoneAt = if ($oldLeft) { [datetime]::UtcNow } else { $oldP.ExitTime.ToUniversalTime() }
    $sesLine = OuLine $since 'exit: the session ends'
    Start-Sleep -Milliseconds ($holdMs + 1500)
    $startedLater = [bool](@(Get-Content "$file.started" -ErrorAction SilentlyContinue | Where-Object { $_ } | Where-Object { [datetime]::Parse($_).ToUniversalTime() -ge $since }).Count)
    $held = "$((Get-Content $out -ErrorAction SilentlyContinue | ForEach-Object { ($_ -split ' ', 2)[1] -replace ':.*', '' }) -join ', ')"
    $said = if ("$sesLine" -match '(exit: the session ends.*)$') { $Matches[1] } else { 'no line' }
    Log "$q hold: $held; clicked=$clicked asked=$asked; the process ended $(OuMs $oldGoneAt $quitLine) ms after the quit's first line (the end's line at $(OuMs $endLine $quitLine) ms, no window to be seen at $goneMs ms); the program started later: $startedLater; the log: $said"
    Check "$q the open waited inside Windows when the session ended" ($clicked -and $asked -and $held -match 'broke') "the hold: $held; clicked=$clicked"
    Check "$q (new) the end of the session is not held: the process is gone at once, and the log says that the open is left to Windows" (-not $oldLeft -and (OuMs $oldGoneAt $quitLine) -lt 1500 -and $sesLine) "the process ended $(OuMs $oldGoneAt $quitLine) ms after the quit's first line in the log; the open was held for $holdMs ms; the program started afterwards (in a session that ends Windows ends it too): $startedLater; the log: $said"
    Get-Process $prog -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    return
  }
  $iconLeft = $null; $new = 0; $ctlMs = -1; $cli = -1; $oldRanThen = $false; $viewer = $null; $ranAtLook = $false; $procsInWait = ''; $peek = $false; $ranAtKey = $false; $stateInWait = ''
  if (-not $again) {
    # What is on screen while the process waits.
    Start-Sleep -Milliseconds 1200
    $inWait = OuPlace "$q-1-in-the-wait"
    $ranAtLook = OuRuns $old
    $procsInWait = OuProcs
    if ($by -eq 'the tray menu') { $iconLeft = [bool](TrayIconRect); Crop "$q-2-notification-area" 1100 560 500 340 | Out-Null; [G]::Press(0x1B); ParkMouse }
  } else {
    if ($again -eq 'viewer') { $viewer = [IO.File]::Open((PfLogPath), 'Open', 'Read', 'ReadWrite') }
    $sw = [Diagnostics.Stopwatch]::StartNew()
    $np = Start-Process "$PfApp\pecofence.exe" -ArgumentList '--portable', '--test-script', "$PfRun\script.txt" -WorkingDirectory $PfApp -PassThru
    $ctl = [IntPtr]::Zero
    while ($ctl -eq [IntPtr]::Zero -and -not $np.HasExited -and $sw.ElapsedMilliseconds -lt 15000) { $ctl = [G]::FindWindowW('PecoFence.Control', [NullString]::Value); if ($ctl -eq [IntPtr]::Zero) { Start-Sleep -Milliseconds 50 } }
    $ctlMs = [int]$sw.ElapsedMilliseconds
    if ($ctl -ne [IntPtr]::Zero) { $new = [Ou]::PidOf($ctl) }
    $oldRanThen = OuRuns $old
    if ($new -and $new -ne $old) {
      # The command line and the Peek shortcut, while the old process still waits.
      $cli = OuCli 8000
      $stateInWait = (StateText) -join ' / '
      PeekKey
      for ($i = 0; $i -lt 40 -and -not $peek; $i++) { $peek = @([W]::Tops('PecoFence.PeekDimmer') | Where-Object { [Ou]::PidOf($_) -eq $new }).Count -gt 0; if (-not $peek) { Start-Sleep -Milliseconds 50 } }
      $ranAtKey = OuRuns $old
      [G]::Press(0x1B); Start-Sleep -Milliseconds 400
    }
    $procsInWait = OuProcs
    if ($viewer) { $viewer.Close() }
  }
  # The program writes a line when it starts.
  $started = $false; $startedAt = [datetime]::UtcNow
  for ($i = 0; $i -lt 130 -and -not $started; $i++) {
    $stamp = @(Get-Content "$file.started" -ErrorAction SilentlyContinue | Where-Object { $_ } | ForEach-Object { [datetime]::Parse($_).ToUniversalTime() } | Where-Object { $_ -ge $since }) | Select-Object -First 1
    if ($stamp) { $started = $true; $startedAt = $stamp } else { Start-Sleep -Milliseconds 100 }
  }
  $oldLeft = -not $oldP.WaitForExit(12000)
  $oldGoneAt = if ($oldLeft) { [datetime]::UtcNow } else { $oldP.ExitTime.ToUniversalTime() }
  Start-Sleep -Milliseconds 700
  $held = "$((Get-Content $out -ErrorAction SilentlyContinue | ForEach-Object { ($_ -split ' ', 2)[1] -replace ':.*', '' }) -join ', ')"
  $waitLine = OuLine $since 'exit: waited for the opens'
  $said = if ("$waitLine" -match 'exit: waited for the opens.*?( at_first=.*)$') { $Matches[1] } else { ' no line' }
  $dropLine = OuLine $since 'tray: icon dropped'
  Get-Process $prog -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  $times = "after the quit's first line in the log: no window of PecoFence was to be seen at $goneMs ms$(if ($seen) { " (still there after 3 s: $seen)" }), the tray icon was taken out at $(OuMs $dropLine $quitLine) ms, the end's line came at $(OuMs $endLine $quitLine) ms, $(if ($started) { "the program started at $(OuMs $startedAt $quitLine) ms" } else { 'the program did not start' }), the process ended at $(OuMs $oldGoneAt $quitLine) ms"
  Log "$q hold: $held; clicked=$clicked asked=$asked; $times; at the end's line the process ran: $ranAtLine and the program ran: $startedAtLine; the log:$said; programs before: $procsBefore; in the wait: $procsInWait"
  Check "$q the open waited inside Windows when PecoFence quit" ($clicked -and $asked -and $held -match 'broke') "the hold: $held; clicked=$clicked; the quit was asked for: $asked"
  Check "$q $(if ($Settings) { '(new) the fences, the settings window' } else { 'the fences' }) and every other window of PecoFence go at once" ($goneMs -ge 0 -and $goneMs -lt 2000) $times
  Check "$q (new) no window of the old process is left for another program to find while it waits" ($ranAtLine -and -not $found) "windows of PecoFence's classes in the old process at the end's line: '$found'; the process ran then: $ranAtLine"
  Check "$q the program still starts" ($started -and -not $oldLeft) "$times; the old process still runs: $oldLeft"
  Check "$q (new) the end's line is in the log before the wait, and the process stays for the open" ($endLine -and $ranAtLine -and -not $startedAtLine) "at the end's line the process ran: $ranAtLine, the program ran already: $startedAtLine; $times"
  Check "$q the log says that the exit waited for the open and left none" ("$waitLine" -match 'left=0') "the log:$said"
  Check "$q (new) the old process's helper has ended while the process waits; its watchdog attends it to the end" ($procsInWait -notmatch "pecofence-shell \d+<-$old(,|$)" -and $procsInWait -match "pecofence-watchdog \d+<-$old(,|$)") "programs in the wait: $procsInWait"
  if (-not $again) {
    Start-Sleep -Milliseconds 600
    $after = OuPlace "$q-3-afterwards"
    $left = [Math]::Round([Px]::Diff($inWait, $after, 0, 1239, 0, 469), 3)
    $was = [Math]::Round([Px]::Diff($shown, $after, 0, 1239, 0, 469), 3)
    Check "$q (new) nothing of PecoFence is on screen while the process waits" ($ranAtLook -and $left -lt 0.01 -and $was -gt 0.5) "the fences' place in the wait against the same place after the process was gone: mean difference $left (before the quit: $was); the process ran when the picture was taken: $ranAtLook"
    Start-Sleep -Seconds 2
    $procsEnd = OuProcs
    Check "$q no PecoFence runs afterwards: the watchdog took the process that waited for no crash and started none" (-not $procsEnd -and -not ((OuLogs $since) -match 'UI thread not responding')) "programs 3 s after the process ended: '$procsEnd'"
    if ($by -eq 'the tray menu') {
      Check "$q the tray icon is out of the notification area" (-not $iconLeft -and "$dropLine" -match 'its removal is done') "an icon of PecoFence in the notification area afterwards: $iconLeft; $(if ("$dropLine" -match '(tray: icon dropped.*)') { $Matches[1] } else { 'no line of the removal' })"
    }
    return
  }
  # The PecoFence started in the wait.
  Start-Sleep -Seconds 3
  $procsAfter = OuProcs
  $stateAfter = if (OuRuns $new) { (StateText) -join ' / ' } else { 'no PecoFence' }
  $newLog = @(Get-Content (PfLogPath) -Encoding UTF8)
  $bad = @($newLog | Where-Object { $_ -match 'previous run did not end normally|stale icons-hidden marker|restarted after a crash' })
  $first = "$($newLog | Select-Object -First 1)" -replace '^\S+\s+', ''
  Log "$q the new start: Control window after $ctlMs ms (pid $new, old $old, the old one ran then: $oldRanThen); fence list answered in $cli ms; programs afterwards: $procsAfter; the new log begins: $first"
  Check "$q (new) a PecoFence started while the old process waits starts as any other" ($new -gt 0 -and $new -ne $old -and $oldRanThen -and (OuRuns $new) -and $cli -ge 0) "its Control window was there after $ctlMs ms (process $new; the old process $old still ran: $oldRanThen); the command line's fence list answered in $cli ms; it still runs: $(OuRuns $new)"
  $keyLines = @($newLog | Where-Object { $_ -match 'peek hotkey' } | ForEach-Object { if ($_ -match '(peek hotkey.*|no peek hotkey.*)$') { $Matches[1] } })
  Check "$q (new) the command line and the Peek shortcut reach the new PecoFence while the old process waits" ($ranAtKey -and $peek -and $stateInWait -eq $stateBefore -and "$keyLines" -match 'peek hotkey registered' -and "$keyLines" -notmatch 'taken|no peek hotkey') "the shortcut opened the new one's Peek: $peek (the old process ran then: $ranAtKey); the command line's fences, rules, items and theme are those of before the quit: $($stateInWait -eq $stateBefore); the new log: $($keyLines -join '; ')"
  Check "$q (new) it has its own helper and watchdog, and the old ones are gone with the old process" ((OuKids $procsAfter $new) -and (OuKids $procsAfter $new) -eq (OuKids $procsBefore $old) -and -not (OuKids $procsAfter $old)) "started by the new process: $(OuKids $procsAfter $new); by the old one before the quit: $(OuKids $procsBefore $old); left of the old one: '$(OuKids $procsAfter $old)'; in the wait: $procsInWait"
  Check "$q (new) it has the fences, rules, items and theme of before the quit" ($stateAfter -eq $stateBefore) "before: $stateBefore | after: $stateAfter"
  Check "$q (new) its log has no line of a run that did not end as it should or of icons left hidden" ($new -gt 0 -and $bad.Count -eq 0) "$($bad.Count) such lines: $(($bad | Select-Object -First 2) -join ' | ')"
  if ($again -eq 'viewer') {
    $fs = [IO.File]::Open((PfLogPath), 'Open', 'Read', 'ReadWrite, Delete'); $bytes = New-Object byte[] $fs.Length; [void]$fs.Read($bytes, 0, $bytes.Length); $fs.Close()
    $nul = [Array]::IndexOf($bytes, [byte]0)
    $whole = @($newLog | Where-Object { $_ -match '^\S+Z\s+INFO .*exit: waited for the opens.*left=0' }).Count
    Check "$q (new) with the log held by a viewer the old run's last line is whole in the log and the file has no gap" ($nul -lt 0 -and $whole -eq 1) "the first byte of value 0 in the log is at $nul (-1: none); the old run's line of the wait in the new run's log: $whole"
  }
  # The old run's log for the checks at the job's end (PfStart keeps the logs of earlier runs the same way).
  $prev = (PfLogPath) -replace '\.log$', '.prev.log'
  if ($new -gt 0 -and (Test-Path $prev)) {
    New-Item -ItemType Directory -Force "$PfRun\logs" | Out-Null
    Copy-Item $prev "$PfRun\logs\app-$(@(Get-ChildItem "$PfRun\logs\app-*.log" -ErrorAction SilentlyContinue).Count + 1).log"
  }
}

function OuQuit() {
  trap { PfTrap $_; continue }
  # 7 s: the quit comes about 2 s after the open began to wait (the tray menu), which leaves the exit's 10 s five
  # seconds for Windows to start the program once the file is let go.
  OuQuitRound 'Q1' 'a row' 'the tray menu' 7000
  PfStart -Script (DumpScript 500 25 3000); WaitRows 'Rows' 6 | Out-Null; ParkMouse
  OuQuitRound 'Q2' 'a row' 'a request to close' 8000 'plain'
  if (-not (PfAlive)) { PfStart -Script (DumpScript 500 25 3000) }
  WaitRows 'Rows' 6 | Out-Null; ParkMouse
  OuQuitRound 'Q3' 'a row' 'a request to close' 8000 'viewer'
  if (-not (PfAlive)) { PfStart -Script (DumpScript 500 25 3000) }
  WaitRows 'Rows' 6 | Out-Null; ParkMouse
  OuQuitRound 'Q4' 'an icon' 'a request to close' 4000
  PfStart -Script (DumpScript 500 25 3000); WaitRows 'Rows' 6 | Out-Null; ParkMouse
  OuQuitRound 'Q5' 'a row' 'a request to close' 9000 -Settings
  PfStart -Script (DumpScript 500 25 3000); WaitRows 'Rows' 6 | Out-Null; ParkMouse
  OuQuitRound 'Q6' 'a row' 'the end of the session' 5000
}

if ($Part -match 'A') { OuGone }
if ($Part -match 'B') { for ($i = 1; $i -le [int]$Reps; $i++) { OuAdmin 'desktop' } }
if ($Part -match 'N') { for ($i = 1; $i -le [int]$Reps; $i++) { OuAdmin 'notepad'; OuAdmin 'fence' } }
if ($Part -match 'L') { for ($i = 1; $i -le [int]$Reps; $i++) { OuAdmin 'desktop' 'launcher'; OuAdmin 'notepad' 'launcher'; OuAdmin 'fence' 'launcher' } }
if ($Part -match 'C') { OuOpens }
if ($Part -match 'P') { OuPlugin }
# Last: PecoFence is gone after it.
if ($Part -match 'Q') { OuQuit }
Case 'afterwards'
Check 'no box of Windows is left' (@(OuBoxes).Count -eq 0) "boxes: $(@(OuBoxes).Count)"
Get-Process msedge, notepad, ou-admin, ou-plain, ou-icon -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
# A refused prompt and a gone file are failed opens in the log.
$PfAllowLogErrors = $true
