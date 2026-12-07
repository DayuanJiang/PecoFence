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
#   Q  PecoFence quits while Windows still starts what a row opened (the program's file is kept
#      from opening for 3 s, assets\hold-open.ps1): the program still starts, the exit waits for it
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
  var f = new Form(); f.Text = "ou program"; f.Width = 320; f.Height = 140;
  var t = new Timer(); t.Interval = 2500; t.Tick += (s, e) => f.Close(); t.Start(); Application.Run(f); } }
'@ -Encoding ASCII
& "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /target:winexe "/win32manifest:$PfRun\ou.manifest" "/out:$PfRun\ou-admin.exe" "$PfRun\ou.cs" | Out-Null
# The same program without the manifest: it starts without a prompt (part Q).
& "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /target:winexe "/out:$PfRun\ou-plain.exe" "$PfRun\ou.cs" | Out-Null
Check 'setup: the test programs are built' ((Test-Path "$PfRun\ou-admin.exe") -and (Test-Path "$PfRun\ou-plain.exe")) ''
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

function OuQuit() {
  trap { PfTrap $_; continue }
  Case 'Q PecoFence quits while Windows still starts what a row opened'
  Get-Process ou-plain -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  $out = "$PfRun\ou-hold.txt"
  Remove-Item $out -ErrorAction SilentlyContinue
  Start-Process powershell -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', 'C:\pf\kit\assets\hold-open.ps1', '-Path', "$PfRun\ou-plain.exe", '-HoldMs', '3000', '-Out', $out -WindowStyle Hidden
  for ($i = 0; $i -lt 100 -and -not (Test-Path $out); $i++) { Start-Sleep -Milliseconds 100 }
  $clicked = ClickRow 'Rows' 5
  for ($i = 0; $i -lt 50 -and "$(Get-Content $out -ErrorAction SilentlyContinue)" -notmatch 'broke'; $i++) { Start-Sleep -Milliseconds 100 }
  $held = "$((Get-Content $out -ErrorAction SilentlyContinue | ForEach-Object { ($_ -split ' ', 2)[1] -replace ':.*', '' }) -join ', ')"
  Start-Sleep -Milliseconds 300
  $sw = [Diagnostics.Stopwatch]::StartNew()
  PfQuit
  $quitMs = [int]$sw.ElapsedMilliseconds
  $started = $false
  for ($i = 0; $i -lt 80 -and -not $started; $i++) { $started = [bool](Get-Process ou-plain -ErrorAction SilentlyContinue); if (-not $started) { Start-Sleep -Milliseconds 100 } }
  $line = @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'exit: waited for the opens' }) | Select-Object -Last 1
  $said = if ("$line" -match 'exit: waited for the opens.*?( at_first=.*)$') { $Matches[1] } else { 'no line' }
  Log "Q hold: $held; clicked=$clicked; PecoFence was gone $quitMs ms after the quit; the program started=$started; the log:$said"
  Check 'Q the row''s open waited inside Windows when PecoFence quit' ($clicked -and $held -match 'broke') "the hold: $held"
  Check 'Q (new) the program still starts' $started "PecoFence was gone $quitMs ms after the quit; the program runs: $started"
  Check 'Q (new) the log says that the exit waited for the open and left none' ("$line" -match 'left=0') "the log:$said"
  Get-Process ou-plain -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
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
Get-Process msedge, notepad, ou-admin, ou-plain -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
# A refused prompt and a gone file are failed opens in the log.
$PfAllowLogErrors = $true
