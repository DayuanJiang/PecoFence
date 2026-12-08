# What comes while a start waits for its reads, and a quit in the middle of that wait. The start waits for the read of
# the desktop (before the desktop sync), for the wallpaper and for the fences' texts laid out on their thread (both
# before the fence windows are made) with the message loop running; no fence has a window then. The steps keep the
# open of one file waiting with an oplock (assets\hold-open.ps1): a shortcut on the desktop, the wallpaper's picture
# or the file of the fences' font (设置 → 外观 → 字体 set to a font no program has open; that wait ends by itself after
# 2 s, so its hold is 1.9 s at most). The start stays in that wait for HoldMs, and meanwhile
#   Part Q  end the session (as the kit's quit does): the process ends at once, nothing is lost, the next start is whole
#   Part C  ask the command line for two fences and a list, press the Peek hotkey, put three files on the desktop: every
#           one is carried out once the windows are made, in the order it came, none lost, none twice
#   Part R  right-click the tray icon: its menu opens once, when the windows are made
#   Part M  Windows tells the program of a changed setting, theme, wallpaper, display, work area and time and of a new
#           taskbar (Explorer started again), and the clipboard changes: the UI thread answers throughout, the fences
#           come as on any start, the tray icon is added again once, and the fonts are set and the display change is
#           carried out when the windows are made
#   Part T  a command line call with --timeout 1000 while the wait lasts 6 s: what it prints, and that the request is
#           not carried out later
# One row a part and wait in start-stages.txt: how long each call waited and what it printed.
#   Part I  a second copy is started: it ends by itself and the first start goes on
#   Part N  a start with a folder fence on a share that does not answer (the configuration is pointed at one)
#   Part B  a first and a second start with 1,200 and with 2,000 files on the desktop
#   run.sh start-stages.ps1 --var Part=QCMRTINB --var HoldMs=3500 [--var Stages=desktop,wallpaper,text]
trap { PfTrap $_; continue }
if (-not $Part) { $Part = 'QCMRTINB' }
if (-not $Stages) { $Stages = 'desktop,wallpaper,text' }
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class SgMsg {
  [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern uint RegisterWindowMessageW(string name);
  [DllImport("user32.dll")] public static extern int GetSystemMetrics(int i);
}
'@
# A font of Windows that no program has open as a rule: the wait for the texts is a hold on its file.
$SgFont = @(@{ family = 'Gabriola'; file = 'Gabriola.ttf' }, @{ family = 'Ink Free'; file = 'Inkfree.ttf' }, @{ family = 'Javanese Text'; file = 'javatext.ttf' }, @{ family = 'Bahnschrift'; file = 'bahnschrift.ttf' }) | Where-Object { Test-Path "$env:WINDIR\Fonts\$($_.file)" } | Select-Object -First 1
if (-not (Get-Variable HoldMs -ErrorAction SilentlyContinue)) { $HoldMs = '3500' }
$HoldMs = [int]$HoldMs
$script:SgRows = @()
$SgLp = '\\?\' + $PfDesk + '\'
Add-Type -AssemblyName System.Drawing
function SgPicture([string]$path) {
  $bmp = New-Object Drawing.Bitmap 1920, 1080
  $g = [Drawing.Graphics]::FromImage($bmp); $rnd = New-Object Random 7
  $g.Clear([Drawing.Color]::FromArgb(255, 40, 110, 200))
  for ($i = 0; $i -lt 200; $i++) {
    $b = New-Object Drawing.SolidBrush ([Drawing.Color]::FromArgb(255, $rnd.Next(256), $rnd.Next(256), $rnd.Next(256)))
    $g.FillRectangle($b, $rnd.Next(1920), $rnd.Next(1080), $rnd.Next(40, 500), $rnd.Next(40, 400)); $b.Dispose()
  }
  $g.Dispose(); $bmp.Save($path, [Drawing.Imaging.ImageFormat]::Png); $bmp.Dispose()
}
$SgWall = "$PfRun\sg-wall.png"
if (-not (Test-Path $SgWall)) { SgPicture $SgWall }
$SgFiles = @('sg-prog1.lnk', 'sg-prog2.lnk', 'sg-prog3.lnk', 'sg-site1.url', 'sg-site2.url', 'sg-site3.url', 'sg-doc1.txt', 'sg-doc2.txt', 'sg-doc3.txt')
function SgLog() { return @(Get-Content (PfLogPath) -Encoding UTF8 -ErrorAction SilentlyContinue) }
function SgClean() { Get-ChildItem -LiteralPath $PfDesk -Filter 'sg-*' -Force -ErrorAction SilentlyContinue | Remove-Item -Force -ErrorAction SilentlyContinue }
function SgPeekOn() { $h = [G]::FindWindowW('PecoFence.PeekDimmer', [NullString]::Value); return ($h -ne [IntPtr]::Zero -and [G]::IsWindowVisible($h)) }
# A first start that stays HoldMs in the wait named by $stage ('desktop' or 'wallpaper'), or for 'text' a second start
# with the fences' font set to $SgFont (a start before it sets the font); the hold's file, and whether the log says
# the start is in that wait.
function SgBegin([string]$stage, [int]$holdMs, [string]$tag) {
  if (PfAlive) { PfQuit }
  $cur = PfLogPath
  if (Test-Path $cur) {
    New-Item -ItemType Directory -Force "$PfRun\logs" | Out-Null
    $n = @(Get-ChildItem "$PfRun\logs\app-*.log" -ErrorAction SilentlyContinue).Count + 1
    Copy-Item $cur "$PfRun\logs\app-$n.log"
  }
  Remove-Item -Recurse -Force "$PfApp\config" -ErrorAction SilentlyContinue
  SgClean
  $nl = [Environment]::NewLine; $sh = New-Object -ComObject WScript.Shell
  foreach ($i in 1..3) { $s = $sh.CreateShortcut("$PfDesk\sg-prog$i.lnk"); $s.TargetPath = "$env:WINDIR\System32\mspaint.exe"; $s.Save() }
  foreach ($i in 1..3) { [IO.File]::WriteAllText("$PfDesk\sg-site$i.url", "[InternetShortcut]" + $nl + "URL=https://example.com/$i" + $nl) }
  foreach ($i in 1..3) { [IO.File]::WriteAllText("$PfDesk\sg-doc$i.txt", "x $i") }
  $held = if ($stage -eq 'desktop') { "$PfDesk\sg-prog2.lnk" } elseif ($stage -eq 'text') { "$env:WINDIR\Fonts\$($SgFont.file)" } else { $SgWall }
  if ($stage -eq 'text') {
    PfStart -Lang ''; $null = SgDone; Start-Sleep -Seconds 2
    Pf settings set font $SgFont.family | Out-Null; Start-Sleep -Seconds 2
    PfQuit
    # The texts' wait ends by itself after 2 s (START_TEXT_LIMIT): the hold stays under it.
    $holdMs = [Math]::Min($holdMs, 1900)
  }
  Start-Sleep -Seconds 6
  $out = "$PfRun\hold-$tag.txt"; Remove-Item $out -ErrorAction SilentlyContinue
  Start-Process powershell -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', 'C:\pf\kit\assets\hold-open.ps1', '-Path', $held, '-HoldMs', "$holdMs", '-WaitSec', '40', '-Out', $out -WindowStyle Hidden
  for ($i = 0; $i -lt 150 -and -not (Test-Path $out); $i++) { Start-Sleep -Milliseconds 100 }
  if (-not (Test-Path "$PfApp\pecofence.exe")) { New-Item -ItemType Directory -Force $PfApp | Out-Null; Copy-Item "$PfBin\*" $PfApp -Force }
  $env:PECOFENCE_INSTANCE = $PfInst; $env:RUST_LOG = 'pecofence=debug'
  [IO.File]::WriteAllLines("$PfRun\script.txt", [string[]]@('sleep 3600000'), (New-Object Text.UTF8Encoding($false)))
  $t = [Diagnostics.Stopwatch]::StartNew()
  Start-Process "$PfApp\pecofence.exe" -ArgumentList '--portable', '--test-script', "$PfRun\script.txt", '--wallpaper', $SgWall -WorkingDirectory $PfApp
  $want = if ($stage -eq 'desktop') { 'start: the desktop is not read yet' } elseif ($stage -eq 'text') { 'start: the texts are not laid out yet' } else { 'start: the wallpaper is not read yet' }
  $in = $false
  for ($i = 0; $i -lt 200 -and -not $in; $i++) { Start-Sleep -Milliseconds 50; $in = [bool](@(SgLog) -match $want).Count }
  Log "start for $($tag): in the wait for the $stage after $($t.ElapsedMilliseconds) ms: $in"
  return @{ t = $t; out = $out; inWait = $in }
}
function SgHold($b) { return (@(Get-Content $b.out -ErrorAction SilentlyContinue) | ForEach-Object { ($_ -split ' ', 2)[1] -replace ' C:.*', '' -replace ':.*', '' }) -join ', ' }
function SgDone([int]$sec = 30) { return (PfWaitLog 'startup done ms=' $sec) }
# How often each of the desktop files has an item, and where: 'name=fence' for one item, 'name x2' or 'name x0' else.
function SgItems([string[]]$names) {
  $items = @(PfJson item list)
  return @($names | ForEach-Object { $n = $_; $hit = @($items | Where-Object { $_ -and $_.fileName -eq $n }); if ($hit.Count -eq 1) { "$n=$($hit[0].fenceTitle)" } else { "$n x$($hit.Count)" } })
}
function SgCli([string]$name, [string[]]$a) {
  $o = "$PfRun\sg-cli-$name.txt"; $e = "$PfRun\sg-cli-$name.err"; Remove-Item $o, $e -ErrorAction SilentlyContinue
  $p = Start-Process "$PfApp\pecofence-cli.exe" -ArgumentList $a -RedirectStandardOutput $o -RedirectStandardError $e -WindowStyle Hidden -PassThru
  # Without the handle taken here, ExitCode stays empty once the process has ended.
  $null = $p.Handle
  return @{ p = $p; o = $o; e = $e; name = $name; sw = [Diagnostics.Stopwatch]::StartNew() }
}
function SgCliEnd($c, [int]$sec = 30) {
  $ok = $c.p.WaitForExit($sec * 1000); $ms = $c.sw.ElapsedMilliseconds
  $text = ("$(Get-Content $c.o -Raw -ErrorAction SilentlyContinue)$(Get-Content $c.e -Raw -ErrorAction SilentlyContinue)").Trim()
  $code = if ($ok) { $c.p.ExitCode } else { 'still running' }
  if (-not $ok) { try { $c.p.Kill() } catch { } }
  $short = if ($text.Length -gt 160) { $text.Substring(0, 160) + '...' } else { $text }
  Log "cli $($c.name): exit $code after $ms ms: $short"
  return @{ code = $code; ms = $ms; text = $text; short = $short }
}
function SgStalls() { return @(SgLog | ForEach-Object { if ($_ -match 'UI thread responding again ms=(\d+)') { [int]$Matches[1] } }) }

# A box's first start of PecoFence and of the command line program takes seconds (nothing of them is in memory yet):
# one start and two calls before the timed ones, so that a hold of HoldMs is still on when the calls are made.
if (PfAlive) { PfQuit }
PfStart -Lang ''; $null = SgDone; foreach ($w in 1, 2) { $null = SgCliEnd (SgCli 'warm' @('fence', 'list')) }; PfQuit

foreach ($stage in @('desktop', 'wallpaper', 'text' | Where-Object { $Stages -match $_ })) {
  if ($stage -eq 'text' -and -not $SgFont) { Log 'text: skipped, this Windows has none of the fonts the steps know'; continue }
  if ($Part -match 'Q') {
    Case "Q the session ends while the start waits for the $stage"
    $b = SgBegin $stage $HoldMs "q-$stage"
    $before = @(Get-Process pecofence -ErrorAction SilentlyContinue).Count
    $sw = [Diagnostics.Stopwatch]::StartNew()
    $h = [G]::FindWindowW('PecoFence.Control', [NullString]::Value); $r = [IntPtr]::Zero
    [G]::SendMessageTimeoutW($h, 0x11, [IntPtr]0, [IntPtr]1, 2, 5000, [ref]$r) | Out-Null
    [G]::SendMessageTimeoutW($h, 0x16, [IntPtr]1, [IntPtr]1, 2, 5000, [ref]$r) | Out-Null
    for ($i = 0; $i -lt 100 -and (Get-Process pecofence -ErrorAction SilentlyContinue); $i++) { Start-Sleep -Milliseconds 50 }
    $gone = $sw.ElapsedMilliseconds; $left = [bool](Get-Process pecofence -ErrorAction SilentlyContinue)
    Start-Sleep -Seconds 4
    $back = [bool](Get-Process pecofence -ErrorAction SilentlyContinue)
    $log = SgLog
    $errs = @($log | Where-Object { $_ -cmatch ' ERROR |panicked|CRASH' })
    $doneQ = @($log -match 'startup done ms=').Count
    $icons = [W]::IconsVisible()
    $cfg = "$PfApp\config\config.json"
    $cfgState = if (Test-Path $cfg) { try { $null = Get-Content $cfg -Raw | ConvertFrom-Json; 'valid' } catch { 'broken' } } else { 'none written' }
    # The next start, with nothing held: the nine files, each in a fence once.
    PfStart -Lang ''
    $items = SgItems $SgFiles
    $whole = @($items | Where-Object { $_ -match ' x\d' }).Count -eq 0
    $row = "Q $stage (hold: $(SgHold $b)) | in the wait: $($b.inWait) | process gone $gone ms after the session's end (still there: $left; back 4 s later: $back) | error lines: $($errs.Count) | startup done lines before the end: $doneQ | Windows' icons shown: $icons | configuration file: $cfgState | next start: $($items -join ', ')"
    Log $row; $script:SgRows += $row
    Check "Q $stage the start was in the wait when the session ended" ($b.inWait -and $doneQ -eq 0) "in the wait: $($b.inWait); startup done lines: $doneQ"
    Check "Q $stage the process ended within 2 s and stayed away" (-not $left -and $gone -lt 2000 -and -not $back) "gone after $gone ms; still there: $left; back later: $back"
    Check "Q $stage no error line, Windows' icons shown, the configuration file whole or not written" ($errs.Count -eq 0 -and $icons -and $cfgState -ne 'broken') "errors: $($errs -join ' / '); icons: $icons; configuration: $cfgState"
    Check "Q $stage the next start files every desktop file once" $whole ($items -join ', ')
    PfQuit
  }
  if ($Part -match 'C') {
    Case "C commands, a hotkey and new files while the start waits for the $stage"
    # Another program's window is in front when the hotkey is pressed, as on a PC in use.
    # (A real click brings it there. With a window of Windows' own shell in front, Start or Search, which also has the
    # keyboard on a box just signed in, no Peek gets the keyboard, pressed after the start or during it; 0.5.5 alike.)
    CloseWindows; Start-Process notepad.exe -WorkingDirectory C:\pf; Start-Sleep -Seconds 2
    $nh = @(Get-Process notepad -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne [IntPtr]::Zero } | Select-Object -First 1 | ForEach-Object { $_.MainWindowHandle })
    if ($nh.Count) { TitleClick $nh[0] }
    $b = SgBegin $stage $HoldMs "c-$stage"
    $c1 = SgCli 'a' @('fence', 'create', '--title', 'SgA', '--rect', '100,500,300,200'); Start-Sleep -Milliseconds 250
    $c2 = SgCli 'b' @('fence', 'create', '--title', 'SgB', '--rect', '450,500,300,200'); Start-Sleep -Milliseconds 250
    $fgAsked = Fg; PeekKey; Start-Sleep -Milliseconds 250
    [IO.File]::WriteAllText("$PfDesk\sg-new1.txt", 'n1'); [IO.File]::WriteAllText("$PfDesk\sg-new2.txt", 'n2')
    $s = (New-Object -ComObject WScript.Shell).CreateShortcut("$PfDesk\sg-new3.lnk"); $s.TargetPath = "$env:WINDIR\System32\mspaint.exe"; $s.Save()
    Start-Sleep -Milliseconds 250
    $c3 = SgCli 'list' @('fence', 'list')
    $stillWaiting = @((SgLog) -match 'startup done ms=').Count -eq 0
    $r1 = SgCliEnd $c1; $r2 = SgCliEnd $c2; $r3 = SgCliEnd $c3
    $done = SgDone
    $peek = $false; for ($i = 0; $i -lt 60 -and -not $peek; $i++) { $peek = SgPeekOn; if (-not $peek) { Start-Sleep -Milliseconds 50 } }
    Start-Sleep -Milliseconds 800
    $fgPeek = Fg
    [G]::Press(0x1B); Start-Sleep -Milliseconds 1500
    # Still open: Esc went to another window. The hotkey closes it then.
    $peekLeft = SgPeekOn; if ($peekLeft) { PeekKey; Start-Sleep -Milliseconds 800 }
    Start-Sleep -Seconds 3
    $fences = @(PfJson fence list)
    $nA = @($fences | Where-Object { $_.title -eq 'SgA' }).Count; $nB = @($fences | Where-Object { $_.title -eq 'SgB' }).Count
    $listed = @(try { $r3.text | ConvertFrom-Json } catch { @() }) | ForEach-Object { $_.title }
    $new = SgItems @('sg-new1.txt', 'sg-new2.txt', 'sg-new3.lnk'); $old = SgItems $SgFiles
    $log = SgLog
    $kept = @($log -match 'start: a command, a hotkey or a click on the tray icon came before').Count
    $fsKept = @($log -match 'start: folder changes came before').Count
    $taken = @($log -match 'start: what came before the fence windows were made is taken up now').Count
    $peekOns = @($log -match 'pecofence::anchor: peek on ').Count
    $own = if ("$done" -match ' ms=(\d+)') { [int]$Matches[1] } else { -1 }
    $stalls = SgStalls
    $row = "C $stage (hold: $(SgHold $b)) | in the wait when the last call was made: $stillWaiting | fence create SgA: exit $($r1.code) after $($r1.ms) ms; SgB: exit $($r2.code) after $($r2.ms) ms; fence list: exit $($r3.code) after $($r3.ms) ms, it lists $(@($listed | Where-Object { $_ -match '^Sg' }) -join ' then ') | fences afterwards: SgA x$nA, SgB x$nB | in front when the hotkey was pressed: $fgAsked | Peek open after the start: $peek, opened $peekOns time, in front then: $fgPeek, still open after Esc: $peekLeft | new files: $($new -join ', ') | kept: $kept messages, $fsKept folder batch, taken up $taken time | start's own time $own ms, hang records: $(if ($stalls.Count) { $stalls -join ', ' } else { 'none' })"
    Log $row; $script:SgRows += $row
    Check "C $stage everything was asked while the start was in the wait" ($b.inWait -and $stillWaiting -and $kept -ge 2) "in the wait: $($b.inWait), still at the last call: $stillWaiting; kept lines: $kept"
    Check "C $stage each command line call is answered once the windows are made (exit 0)" ($r1.code -eq 0 -and $r2.code -eq 0 -and $r3.code -eq 0) "SgA: $($r1.code) after $($r1.ms) ms [$($r1.short)]; SgB: $($r2.code) after $($r2.ms) ms; list: $($r3.code) after $($r3.ms) ms"
    Check "C $stage the two fences are made once each, and the list that was asked last has both, in order" ($nA -eq 1 -and $nB -eq 1 -and (@($listed | Where-Object { $_ -match '^Sg' }) -join ',') -eq 'SgA,SgB') "afterwards SgA x$nA, SgB x$nB; the list call printed: $(@($listed) -join ', ')"
    Check "C $stage the Peek opens once, after the start" ($peek -and $peekOns -eq 1) "open after the start: $peek; opened $peekOns time"
    Check "C $stage the Peek has the keyboard though another program's window was in front, and Esc closes it" ($fgAsked -match 'Notepad' -and $fgPeek -match 'PecoFence' -and -not $peekLeft) "in front when the hotkey was pressed: $fgAsked; with the Peek open: $fgPeek; still open after Esc: $peekLeft"
    Check "C $stage the files that arrived, and the nine that were there, have one item each in a fence" (@(($new + $old) | Where-Object { $_ -match ' x\d' -or $_ -match '=$' }).Count -eq 0 -and $fsKept -ge 1) "new: $($new -join ', '); there before: $($old -join ', '); folder batch kept: $fsKept"
    Check "C $stage the UI thread answered throughout and the start's own time is under 1 s" ($stalls.Count -eq 0 -and $own -ge 0 -and $own -lt 1000) "own $own ms; hang records: $($stalls -join ', ')"
    PfQuit
    CloseWindows
  }
  if ($Part -match 'M') {
    Case "M Windows' broadcasts while the start waits for the $stage"
    $b = SgBegin $stage $HoldMs "m-$stage"
    $h = [G]::FindWindowW('PecoFence.Control', [NullString]::Value)
    $created = [SgMsg]::RegisterWindowMessageW('TaskbarCreated')
    $scr = [SgMsg]::GetSystemMetrics(0) -bor ([SgMsg]::GetSystemMetrics(1) -shl 16)
    # A setting (WM_SETTINGCHANGE), the theme (WM_THEMECHANGED), the accent colour (WM_DWMCOLORIZATIONCOLORCHANGED),
    # the wallpaper (SPI_SETDESKWALLPAPER), the display (WM_DISPLAYCHANGE), the work area (SPI_SETWORKAREA), a new
    # taskbar, the time (WM_TIMECHANGE); the clipboard changes for real. Sent as Windows sends a broadcast (a
    # WM_SETTINGCHANGE cannot be posted); the new taskbar's message is posted, as Explorer does.
    $sent = 0; $res = [IntPtr]::Zero
    foreach ($m in @(@(0x1A, 0, 0), @(0x31A, 0, 0), @(0x320, 0, 0), @(0x1A, 0x14, 0), @(0x7E, 32, $scr), @(0x1A, 0x2F, 0), @(0x1E, 0, 0))) {
      if ([G]::SendMessageTimeoutW($h, [uint32]$m[0], [IntPtr][int]$m[1], [IntPtr][int]$m[2], 2, 5000, [ref]$res) -ne [IntPtr]::Zero) { $sent++ }
      Start-Sleep -Milliseconds 30
    }
    if ([SgMsg]::PostMessageW($h, [uint32]$created, [IntPtr]::Zero, [IntPtr]::Zero)) { $sent++ }
    Set-Clipboard -Value "sg $stage"
    Start-Sleep -Milliseconds 300
    $stillWaiting = @((SgLog) -match 'startup done ms=').Count -eq 0
    $done = SgDone
    Start-Sleep -Seconds 4
    $r = SgCliEnd (SgCli 'm' @('fence', 'list'))
    $log = SgLog
    $errs = @($log | Where-Object { $_ -cmatch ' ERROR |panicked|CRASH' })
    $own = if ("$done" -match ' ms=(\d+)') { [int]$Matches[1] } else { -1 }
    $stalls = SgStalls
    $longest = 0.0; foreach ($l in $log) { if ($l -match 'slow message ms=([\d.]+)') { $v = [double]$Matches[1]; if ($v -gt $longest) { $longest = $v } } }
    $tray = @($log -match 'TaskbarCreated: adding the tray icon again').Count
    $fontsLater = @($log -match "fonts: a change during the start's wait is taken up when the fence windows are made").Count
    # The display change: left alone while the start waits, carried out once the fence windows are made.
    $displayHeld = @($log -match 'start: a display or work area change came before the fence windows are made').Count
    $iDone = -1; $iDisplay = -1
    for ($i = 0; $i -lt $log.Count; $i++) { if ($iDone -lt 0 -and $log[$i] -match 'startup done ms=') { $iDone = $i }; if ($iDisplay -lt 0 -and $log[$i] -match 'pecofence::app::fences: display changed') { $iDisplay = $i } }
    $display = @($log -match 'pecofence::app::fences: display changed').Count
    $old = SgItems $SgFiles
    $sw = [SgMsg]::GetSystemMetrics(0); $sh = [SgMsg]::GetSystemMetrics(1)
    $wins = @([W]::Tops('PecoFence.Fence') | Where-Object { [G]::IsWindowVisible($_) })
    $out = @($wins | Where-Object { $q = Rect $_; $q.L -lt -8 -or $q.T -lt -8 -or $q.R -gt $sw + 8 -or $q.B -gt $sh + 8 }).Count
    $row = "M $stage (hold: $(SgHold $b)) | $sent of 8 messages sent, in the wait after the last: $stillWaiting | start's own time $own ms, longest message $([int]$longest) ms, hang records $(if ($stalls.Count) { $stalls -join ', ' } else { 'none' }), error lines $($errs.Count) | tray icon added again: $tray; fonts left for the start: $fontsLater; display change held in the wait: $displayHeld, carried out $display time(s), $(if ($iDisplay -gt $iDone -and $iDone -ge 0) { 'after' } else { 'BEFORE' }) the fence windows were made | fences shown: $($wins.Count), outside the screen: $out | fence list: exit $($r.code) after $($r.ms) ms | files: $($old -join ', ')"
    Log $row; $script:SgRows += $row
    Check "M $stage the messages were sent while the start was in the wait" ($b.inWait -and $stillWaiting -and $sent -eq 8) "in the wait: $($b.inWait), still after the last: $stillWaiting; sent: $sent"
    Check "M $stage the UI thread answered throughout, the start's own time is under 1 s, no error line" ($stalls.Count -eq 0 -and $longest -lt 300 -and $own -ge 0 -and $own -lt 1000 -and $errs.Count -eq 0) "own $own ms; longest message $([int]$longest) ms; hang records: $($stalls -join ', '); errors: $($errs -join ' / ')"
    Check "M $stage the tray icon is added again once, and the fonts are set by the start (not in the wait)" ($tray -eq 1 -and $fontsLater -ge 1) "added again: $tray; fonts left for the start: $fontsLater"
    Check "M $stage the display change is carried out once, after the fence windows are made" ($display -eq 1 -and $iDone -ge 0 -and $iDisplay -gt $iDone) "held in the wait: $displayHeld; carried out: $display; log line $iDisplay, 'startup done' at line $iDone"
    Check "M $stage the fences are there on the screen, every desktop file has one item, the command line answers" ($wins.Count -ge 3 -and $out -eq 0 -and @($old | Where-Object { $_ -match ' x\d' -or $_ -match '=$' }).Count -eq 0 -and $r.code -eq 0) "fences: $($wins.Count), outside: $out; files: $($old -join ', '); fence list: exit $($r.code)"
    PfQuit
  }
}
if ($Part -match 'R') {
  Case 'R a right-click on the tray icon while the start waits for the desktop'
  $b = SgBegin 'desktop' ([Math]::Max($HoldMs, 6000)) 'r'
  $at = TrayIconRect
  $clicked = $false
  if ($at) { [G]::RClick([int]($at.X + $at.Width / 2), [int]($at.Y + $at.Height / 2)); $clicked = $true }
  Start-Sleep -Milliseconds 400
  $stillWaiting = @((SgLog) -match 'startup done ms=').Count -eq 0
  $early = @([W]::Tops('#32768')).Count
  $done = SgDone
  $menu = MenuWin 5
  $texts = if ($menu -ne [IntPtr]::Zero) { MenuTexts $menu } else { '' }
  Start-Sleep -Milliseconds 500
  $menus = @([W]::Tops('#32768')).Count
  [G]::Press(0x1B); Start-Sleep -Milliseconds 800
  $after = @([W]::Tops('#32768')).Count
  $kept = @((SgLog) -match 'start: a command, a hotkey or a click on the tray icon came before').Count
  $row = "R desktop (hold: $(SgHold $b)) | icon found and clicked: $clicked, in the wait then: $stillWaiting | menus open during the wait: $early, after the start: $menus ($texts), after Esc: $after | kept: $kept messages"
  Log $row; $script:SgRows += $row
  Check 'R the icon was clicked while the start was in the wait' ($clicked -and $b.inWait -and $stillWaiting -and $kept -ge 1) "clicked: $clicked; in the wait: $($b.inWait), still: $stillWaiting; kept lines: $kept"
  Check 'R the tray menu opens once, when the windows are made' ($early -eq 0 -and $menus -eq 1 -and $after -eq 0) "during the wait: $early; after the start: $menus ($texts); after Esc: $after"
  PfQuit
}
if ($Part -match 'T') {
  Case 'T a command line call that gives up before the wait is over'
  $b = SgBegin 'desktop' 6000 't'
  $c = SgCli 't' @('--timeout', '1000', 'fence', 'create', '--title', 'SgT', '--rect', '100,500,300,200')
  $r = SgCliEnd $c
  $stillWaiting = @((SgLog) -match 'startup done ms=').Count -eq 0
  $done = SgDone
  Start-Sleep -Seconds 3
  $nT = @(@(PfJson fence list) | Where-Object { $_.title -eq 'SgT' }).Count
  $dropped = @((SgLog) -match 'request expired before it could run; dropped').Count
  $row = "T desktop (hold: $(SgHold $b)) | pecofence-cli --timeout 1000 fence create: exit $($r.code) after $($r.ms) ms, it printed: $($r.short) | in the wait when it gave up: $stillWaiting | fence SgT afterwards: x$nT | requests dropped unexecuted: $dropped"
  Log $row; $script:SgRows += $row
  Check 'T the call gives up with exit 4 and says so' ($r.code -eq 4 -and $r.text -match 'no reply' -and $stillWaiting) "exit $($r.code) after $($r.ms) ms: $($r.short)"
  Check 'T the request it gave up on is not carried out later' ($nT -eq 0 -and $dropped -ge 1) "SgT x$nT; dropped lines: $dropped"
  PfQuit
}
if ($Part -match 'I') {
  Case 'I a second start while the first waits for the desktop'
  $b = SgBegin 'desktop' $HoldMs 'i'
  $second = Start-Process "$PfApp\pecofence.exe" -ArgumentList '--portable' -WorkingDirectory $PfApp -PassThru
  $secondGone = $second.WaitForExit(15000); $secondMs = [int]((Get-Date) - $second.StartTime).TotalMilliseconds
  $stillWaiting = @((SgLog) -match 'startup done ms=').Count -eq 0
  $early = [G]::FindWindowW('PecoFence.Settings', [NullString]::Value) -ne [IntPtr]::Zero
  $done = SgDone
  $win = WaitWin 'PecoFence.Settings' 4
  Start-Sleep -Seconds 2
  $count = @(Get-Process pecofence -ErrorAction SilentlyContinue).Count
  $wins = @([W]::Tops('PecoFence.Settings')).Count
  $items = SgItems $SgFiles
  $row = "I desktop (hold: $(SgHold $b)) | the second copy ended: $secondGone, $secondMs ms after it began; the first was in the wait then: $stillWaiting | Settings open during the wait: $early, after the start: $($win -ne [IntPtr]::Zero) ($wins window) | pecofence processes: $count | files: $($items -join ', ')"
  Log $row; $script:SgRows += $row
  Check 'I the second copy ends by itself and one PecoFence runs' ($secondGone -and $count -eq 1) "second ended: $secondGone after $secondMs ms; processes: $count"
  # A copy that finds the running one less than 30 s old asks it for nothing (two startup entries race at a sign-in).
  Check 'I the first start goes on undisturbed: it was in the wait, and no Settings window opens' ($b.inWait -and $stillWaiting -and -not $early -and $wins -eq 0) "in the wait: $($b.inWait), still when the second copy had ended: $stillWaiting; Settings during the wait: $early; after: $wins"
  Check 'I every desktop file has one item' (@($items | Where-Object { $_ -match ' x\d' }).Count -eq 0) ($items -join ', ')
  PfQuit
}
if ($Part -match 'B') {
  foreach ($n in 1200, 2000) {
    Case "B a start with $n files on the desktop"
    if (PfAlive) { PfQuit }
    Remove-Item -Recurse -Force "$PfApp\config" -ErrorAction SilentlyContinue
    SgClean
    foreach ($i in 1..$n) { [IO.File]::WriteAllText(("$PfDesk\sg-big{0:D4}.txt" -f $i), 'b') }
    $sh = New-Object -ComObject WScript.Shell
    foreach ($i in 1..20) { $s = $sh.CreateShortcut(("$PfDesk\sg-biglnk{0:D2}.lnk" -f $i)); $s.TargetPath = "$env:WINDIR\System32\mspaint.exe"; $s.Save() }
    Start-Sleep -Seconds 8
    $rows = @()
    foreach ($round in 'first start', 'second start') {
      $t = [Diagnostics.Stopwatch]::StartNew()
      PfStart -Lang ''
      $done = SgDone 60
      $own = if ("$done" -match ' ms=(\d+)') { [int]$Matches[1] } else { -1 }
      $waited = if ("$done" -match ' waited_ms=(\d+)') { [int]$Matches[1] } else { 0 }
      Start-Sleep -Seconds 6
      $stalls = SgStalls
      $have = @(@(PfJson item list) | Where-Object { $_ -and "$($_.fileName)" -like 'sg-big*' }).Count
      $rows += "$($round): own $own ms, waited $waited ms, hang records $(if ($stalls.Count) { $stalls -join ', ' } else { 'none' }), items $have of $($n + 20)"
      Check "B $n files, $($round): every file has its item" ($have -eq $n + 20) "items $have of $($n + 20); own $own ms, waited $waited ms; hang records: $($stalls -join ', ')"
      PfQuit
    }
    $row = "B $n files | $($rows -join ' | ')"
    Log $row; $script:SgRows += $row
    SgClean
  }
}
if ($Part -match 'N') {
  Case 'N a start with a folder fence on a share that does not answer'
  if (PfAlive) { PfQuit }
  Remove-Item -Recurse -Force "$PfApp\config" -ErrorAction SilentlyContinue
  SgClean
  $local = "$PfRun\sg-folder"; New-Item -ItemType Directory -Force $local | Out-Null
  foreach ($i in 1..3) { [IO.File]::WriteAllText("$local\sg-in$i.txt", 'f') }
  PfStart -Lang ''
  Pf fence create --portal $local --title SgShare --rect '300,300,400,250' | Out-Null
  Start-Sleep -Seconds 3
  PfQuit
  # The fence's folder becomes one on a server that answers nothing (no host has this address).
  $cfg = "$PfApp\config\config.json"
  $text = [IO.File]::ReadAllText($cfg)
  $from = ($local | ConvertTo-Json).Trim('"'); $to = '\\\\10.255.255.1\\sgshare'
  $swapped = $text.Contains($from)
  [IO.File]::WriteAllText($cfg, $text.Replace($from, $to), (New-Object Text.UTF8Encoding($false)))
  Remove-Item "$cfg.bak" -ErrorAction SilentlyContinue
  $t = [Diagnostics.Stopwatch]::StartNew()
  PfStart -Lang ''
  $done = SgDone 60
  $c = SgCli 'n' @('fence', 'list'); $r = SgCliEnd $c
  $own = if ("$done" -match ' ms=(\d+)') { [int]$Matches[1] } else { -1 }
  Start-Sleep -Seconds 8
  $stalls = SgStalls
  $log = SgLog
  $later = @($log -match 'folders on a share are read after the start').Count
  $fence = @(@(PfJson fence list) | Where-Object { $_.title -eq 'SgShare' }).Count
  $row = "N | the folder was changed in the configuration: $swapped | start's own time $own ms, hang records $(if ($stalls.Count) { $stalls -join ', ' } else { 'none' }) | fence list right after the start: exit $($r.code) after $($r.ms) ms | the log says the share is read after the start: $later | fence SgShare there: $fence"
  Log $row; $script:SgRows += $row
  Check 'N the fence is on the share that does not answer' ($swapped -and $fence -eq 1 -and $later -ge 1) "changed: $swapped; fence: $fence; read after the start: $later"
  Check 'N the start does not wait for the share and the fences answer' ($own -ge 0 -and $own -lt 1000 -and $stalls.Count -eq 0 -and $r.code -eq 0 -and $r.ms -lt 2000) "own $own ms; hang records: $($stalls -join ', '); fence list: exit $($r.code) after $($r.ms) ms"
  PfQuit
  Remove-Item -Recurse -Force $local -ErrorAction SilentlyContinue
}
SgClean
[IO.File]::WriteAllLines("$PfRun\start-stages.txt", [string[]]$script:SgRows)
Copy-Item "$PfRun\start-stages.txt" "$PfShots\start-stages.txt" -ErrorAction SilentlyContinue
