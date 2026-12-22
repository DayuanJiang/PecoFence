# Stress round 2026-11-27 (perf): many files at once must not stop the fences.
# One part per job (run.sh --var Part=D|P|R|G [--var N=...]):
#   D  「桌面」 holds more icons than the screen has cells (N=1200 files no rule files, then the start)
#   P  N=300 files copied in a folder and pasted into a plain fence (Ctrl+V)
#   R  a fence of N=1000 icons is deleted: its icons go back to 「桌面」
#   G  N=2000 icons selected in a fence and dragged to the bare desktop
#      --var Desk=shown: while Windows shows the desktop (Win+D with a window open): its window
#      is raised over every window and the fences float over it. --var Desk=left: the desktop
#      was shown and the window closed before PecoFence started (what a person, or an earlier
#      job, left). In both a window "at the bottom of all windows" is under the desktop's.
#   X  N=300 files selected in an Explorer window and dragged into a plain fence
#   L  N=20 files opened from a fence, one a second: the configuration is not saved once per file
#   S  everyday actions in a 「桌面」 of N=1200 icons: Ctrl+A, the icon menu, a drag of one icon, Delete
#      (--var Free=0: with 自由摆放 switched off)
#   B  N=40 new shortcuts to programs appear on the desktop at once (a setup, an unpacked archive);
#      a debug build makes every read of a target last 60 ms (--var Slow=...)
#   A  N=2000 files appear on the desktop at once while the app runs (another program copies them)
#   K  N=600 files appear on the desktop while the disk is slow to list it: a debug build makes
#      every listing of the desktop folders for a batch of changes last 600 ms longer (--var Slow=...)
#   C  N=2000 icons selected in a fence and cut with Ctrl+X
#   E  N=200 files of a folder fence deleted with one Delete: their icons leave together
#   N  「桌面」 with N=200 more icons than it has cells: the +N mark at its corner, its tip, a click
#      (the icons go into a new fence) and Ctrl+Z
#   F  a fence of N=500 icons: Delete on an icon, Ctrl+V of a file, an icon dragged some 200
#      places on: the other icons glide each time (frames from the log; --var Scale=150 on a
#      2400x1350 session at 150 %)
#   H  N=60 icons dragged to another fence, then into an Explorer window: the drag shield (up
#      from 20 icons, so that Windows' desktop does not see the drag) takes neither drop; with
#      Ctrl held it is out of the way, and back when Ctrl is let go
#   W  a debug build whose watchdog takes 3 s to start (--var Slow=...): the start of PecoFence
#      does not wait for it, and the Windows icons are hidden only after it
#   M  a debug build whose write of the Windows icons' marker takes 1.5 s (--var Slow=...), as on a disk that is
#      busy right after a sign-in: the fences answer meanwhile, and the icons are hidden when it is written; the
#      marker's removal takes as long when the icons are shown again (the setting off) and at the end of the
#      session: neither is waited for; the write of the notices' record takes as long too: the start does not
#      wait for it
#   T  N=30 folders shown in fences: each fence hears of a new file, and the app has a few
#      watcher threads, not one per folder
#   U  a debug build whose listing of the icons' names takes 1.5 s (--var Slow=...), as a desktop folder in
#      OneDrive or on a share that answers slowly: the first one-minute tick and a switch of Explorer's
#      文件扩展名 do not wait for the names (they come when the listing is back)
# Every check states the fixed behaviour. On df3bcdc6: D never answered within 80 s and took
# 3.3 GB; P kept the fences busy for 2 s with 200 files and 20 s with 500; R took 3 GB and 6 s
# to minutes; G 2.4 s with 1,000 icons and no end with 2,000.
if (-not $Part) { $Part = 'D' }
# An RDP session starts with Windows' animations off, and then no icon glides or fades. Every
# part runs with them on, as on a user's PC (the test before may have left them either way).
$SpAnimWas = [Anim]::Get(); [Anim]::Set($true)
function SpFiles($pre, $from, $to, $dir) { for ($i = $from; $i -le $to; $i++) { [IO.File]::WriteAllText(("$dir\$pre-{0:D4}.zzq" -f $i), 'x') } }
function SpClean() { Get-ChildItem -LiteralPath $PfDesk -Filter 'sp?-*.zzq' -ErrorAction SilentlyContinue | Remove-Item -Force -ErrorAction SilentlyContinue }
function SpPrivMb() { $p = Get-Process pecofence -ErrorAction SilentlyContinue | Select-Object -First 1; if (-not $p) { return -1 }; $p.Refresh(); return [int]($p.PrivateMemorySize64 / 1MB) }
function SpLogLen() { $p = PfLogPath; if (-not (Test-Path $p)) { return 0 }; $fs = [IO.File]::Open($p, 'Open', 'Read', 'ReadWrite'); $n = $fs.Length; $fs.Close(); return $n }
function SpLogFrom($pos) {
  $p = PfLogPath; if (-not (Test-Path $p)) { return '' }
  $fs = [IO.File]::Open($p, 'Open', 'Read', 'ReadWrite')
  try { if ($pos -gt 0 -and $pos -le $fs.Length) { $fs.Position = $pos }; return (New-Object IO.StreamReader($fs, [Text.Encoding]::UTF8)).ReadToEnd() } finally { $fs.Close() }
}
# The longest window message and the longest draw of a fence the app logged from $pos on, and
# its stalls: hang = the hang watch's records the UI thread guard does not let pass (the number
# the checks want to be 0), records = all of them.
function SpLogStalls($pos) { $s = SpStallsOf (SpLogFrom $pos); $s.records = $s.hang; $s.hang = SpGuardStalls $pos $s.records; return $s }
# The stalls a check counts: the hang watch's records from byte $pos of the log on that the UI
# thread guard does not let pass. The guard's own function judges them (GuardFindings in
# guard.ps1, the one the job's last check runs), so a check here and the guard cannot disagree:
# the test boxes' software renderer building its code at the first draw of hundreds of icons
# (once in a process, d3d10warp.dll on the stack), a start's own time and whatever else the
# guard has a rule for is no stall for a check either, and a stall the guard fails the job for
# fails the check. The guard reads the whole log and the log before $pos; what the whole log
# has more came from $pos on. $records: the records from $pos on (none: nothing to judge).
function SpGuardStalls($pos, $records) {
  if ($records -le 0) { return 0 }
  $p = PfLogPath; if (-not (Test-Path $p)) { return $records }
  $fs = [IO.File]::Open($p, 'Open', 'Read', 'ReadWrite')
  try {
    $bytes = New-Object byte[] $fs.Length; $got = 0
    while ($got -lt $bytes.Length) { $n = $fs.Read($bytes, $got, $bytes.Length - $got); if ($n -le 0) { break }; $got += $n }
  } finally { $fs.Close() }
  $cut = [int][Math]::Min([Math]::Max([long]$pos, 0), $got)
  # The guard reads its lines through PfLogAll: here it gets the lines of the text handed in.
  $count = {
    param($SpGuardText)
    function PfLogAll() { return @($SpGuardText -split '\r?\n') }
    return @(GuardFindings | Where-Object { $_ -match '^stall of |^the icon menu''s build took ' }).Count
  }
  $waits = $script:GuardWaits
  $whole = & $count ([Text.Encoding]::UTF8.GetString($bytes, 0, $got))
  $before = if ($cut -gt 0) { & $count ([Text.Encoding]::UTF8.GetString($bytes, 0, $cut)) } else { 0 }
  $script:GuardWaits = $waits
  return [Math]::Max(0, $whole - $before)
}
function SpStallsOf($t) {
  $msg = 0.0; foreach ($m in [regex]::Matches($t, 'slow message ms=([\d.]+)')) { $v = [double]$m.Groups[1].Value; if ($v -gt $msg) { $msg = $v } }
  # The draws of the fence with the most icons: the middle one's time, the most icons in one.
  $draws = @(); $drawn = 0; $most = 0
  $all = [regex]::Matches($t, 'content draw fence=\S+ items=(\d+) drawn=(\d+) scroll=-?[\d.]+ ms=([\d.]+)')
  foreach ($m in $all) { if ([int]$m.Groups[1].Value -gt $most) { $most = [int]$m.Groups[1].Value } }
  foreach ($m in $all) { if ([int]$m.Groups[1].Value -eq $most) { $draws += [double]$m.Groups[3].Value; if ([int]$m.Groups[2].Value -gt $drawn) { $drawn = [int]$m.Groups[2].Value } } }
  $draws = @($draws | Sort-Object); $draw = 0.0; if ($draws.Count) { $draw = $draws[[int][math]::Floor(($draws.Count - 1) / 2)] }
  $hang = [regex]::Matches($t, 'UI thread (still )?not responding').Count
  $moves = [regex]::Matches($t, 'replace_items ').Count
  return @{ msg = [int]$msg; draw = [math]::Round($draw, 1); drawn = $drawn; hang = $hang; lists = $moves }
}
# Asks the app's UI thread again and again until $done holds and it has answered quickly for
# 1.5 s: the longest it took to answer, when $done first held, the highest private memory.
function SpWatch([scriptblock]$done, [int]$max = 60000) {
  $ctl = [G]::FindWindowW('PecoFence.Control', [NullString]::Value)
  $sw = [Diagnostics.Stopwatch]::StartNew(); $worst = 0; $calm = 0; $doneAt = -1; $peak = 0
  while ($sw.ElapsedMilliseconds -lt $max) {
    $p = [Th]::MaxPing($ctl, 300); if ($p -gt $worst) { $worst = $p }
    $mb = SpPrivMb; if ($mb -gt $peak) { $peak = $mb }
    if ($doneAt -lt 0 -and (& $done)) { $doneAt = [int]$sw.ElapsedMilliseconds }
    if ($doneAt -ge 0 -and $p -lt 60) { $calm++ } else { $calm = 0 }
    if ($calm -ge 5) { break }
  }
  return @{ worst = $worst; total = [int]$sw.ElapsedMilliseconds; doneAt = $doneAt; peak = $peak }
}
function SpInFence($title) { return @(@(PfJson item list --fence $title) | Where-Object { $_ -and $_.id }).Count }
# A plain fence with $n icons: the files come to the desktop a hundred at a time and go on into
# the fence, so 「桌面」 never holds more than a hundred of them.
function SpFill($title, $rect, $pre, $n) {
  Pf fence create --title $title --rect $rect | Out-Null
  for ($a = 1; $a -le $n; $a += 100) {
    $b = [math]::Min($a + 99, $n)
    SpFiles $pre $a $b $PfDesk
    for ($w = 0; $w -lt 40 -and @(PfJson item list | Where-Object { $_ -and $_.fileName -like "$pre-*" }).Count -lt $b; $w++) { Start-Sleep -Milliseconds 250 }
    $files = @($a..$b | ForEach-Object { "$PfDesk\$pre-{0:D4}.zzq" -f $_ })
    for ($i = 0; $i -lt $files.Count; $i += 50) { Pf item move @($files[$i..([math]::Min($i + 49, $files.Count - 1))]) --to $title | Out-Null }
  }
  Start-Sleep -Seconds 2
  return (SpInFence $title)
}
function SpClipCopy([string[]]$paths) {
  $d = New-Object Windows.Forms.DataObject
  $sc = New-Object Collections.Specialized.StringCollection; $sc.AddRange([string[]]$paths)
  $d.SetFileDropList($sc)
  $ms = New-Object IO.MemoryStream(, [byte[]](5, 0, 0, 0)); $d.SetData('Preferred DropEffect', $ms)
  [Windows.Forms.Clipboard]::SetDataObject($d, $true)
}

if ($Part -eq 'D') {
  if (-not $N) { $N = 1200 }
  $N = [int]$N
  Case "D: 桌面 with $N icons, more than the screen has cells"
  CloseWindows
  SpClean
  SpFiles 'spd' 1 $N $PfDesk
  # Started without the kit's waits: on a build that stands still the command line never answers.
  if (-not (Test-Path "$PfApp\pecofence.exe")) { Copy-Item "$PfBin\*" $PfApp -Force }
  $env:PECOFENCE_INSTANCE = $PfInst
  $env:RUST_LOG = 'pecofence=debug'
  [IO.File]::WriteAllLines("$PfRun\script.txt", @('sleep 3600000'), (New-Object Text.UTF8Encoding($false)))
  $sw = [Diagnostics.Stopwatch]::StartNew()
  Start-Process "$PfApp\pecofence.exe" -ArgumentList '--portable', '--test-script', "$PfRun\script.txt" -WorkingDirectory $PfApp
  $ctl = WaitWin 'PecoFence.Control' 30 -Hidden
  $shown = -1
  while ($sw.ElapsedMilliseconds -lt 40000) { if ((VisFences) -gt 0) { $shown = [int]$sw.ElapsedMilliseconds; break }; Start-Sleep -Milliseconds 50 }
  $r = SpWatch { $true } 20000
  Start-Sleep -Seconds 3
  $mb = SpPrivMb
  $s = SpLogStalls 0
  # D1 is for the fault this part was written on: with more icons than the screen has cells
  # PecoFence gave no answer for 80 s after its start. It wants the fences on screen within
  # 10 s, an answer of the UI thread within a second from then on, and no stall line of the hang
  # watch after the start. A stall inside the start (before "startup done") is the start's own
  # time: the watch looks from 0.05 s into the start and writes a line at 0.3 s, and the UI
  # thread guard judges the start by its own limit. So D1 counts the lines after that line.
  $all = SpLogFrom 0; $k = $all.IndexOf('startup done ms=')
  $late = if ($k -ge 0) { [regex]::Matches($all.Substring($k), 'UI thread (still )?not responding').Count } else { $s.hang }
  Shot "D-$N"
  $d = "first fence after $shown ms; the UI thread's longest answer in the next $($r.total) ms: $($r.worst) ms; private memory $mb MB (peak $($r.peak) MB); the middle draw of 桌面 $($s.draw) ms, most icons in one draw $($s.drawn); hang watch lines after the start $late, inside it $($s.hang - $late)"
  Check "D1 the fences are on screen within 10 s of the start and answer (before: no answer in 80 s)" ($shown -ge 0 -and $shown -lt 10000 -and $r.worst -lt 1000 -and $late -eq 0) $d
  # With Windows' animations on (every part, as on a user's PC) the fences fade in at the start,
  # and on a box that draws without a graphics card the peak is 200 to 370 MB for a moment
  # (seven starts; 181 to 244 MB with the animations off, as this part ran at first). A moment
  # later it is 27 to 30 MB either way.
  Check "D2 private memory stays under 500 MB at the peak and under 300 MB after it (before: 3.3 GB)" ($mb -ge 0 -and $mb -lt 300 -and $r.peak -lt 500) $d
  Check "D3 a draw of 「桌面」 draws the icons on the screen only, in under 50 ms (before: all $N in 0.6 s)" ($s.drawn -gt 0 -and $s.drawn -lt 400 -and $s.draw -lt 50) $d
  $inbox = @(PfJson fence list) | ForEach-Object { $_ } | Where-Object { $_ -and $_.kind -eq 'inbox' } | Select-Object -First 1
  $wr = (FenceGet $inbox.id).windowRect
  $wa = [Windows.Forms.Screen]::PrimaryScreen.WorkingArea
  Check "D4 the window of 「桌面」 ends at the screen's edge (before: 12,000 px wide)" ($wr -and $wr.w -le $wa.Width + 8 -and $inbox.itemCount -ge $N) "window $($wr.x),$($wr.y),$($wr.w),$($wr.h); work area $($wa.Width)x$($wa.Height); icons $($inbox.itemCount)"
  PfQuit
  SpClean
}

if ($Part -eq 'P') {
  if (-not $N) { $N = 300 }
  $N = [int]$N
  Case "P: $N files pasted into a fence"
  CloseWindows
  SpClean
  $src = "$PfRun\spsrc"; New-Item -ItemType Directory -Force $src | Out-Null
  SpFiles 'spp' 1 $N $src
  PfStart
  Start-Sleep -Seconds 2
  $null = ClearFences
  Pf settings set featureTips false | Out-Null
  Pf fence create --title 'SP 粘贴' --rect '300,140,880,500' | Out-Null
  Start-Sleep -Seconds 1
  $w = (FenceGet 'SP 粘贴').windowRect
  SpClipCopy @(Get-ChildItem -LiteralPath $src -Filter 'spp-*' | ForEach-Object { $_.FullName })
  [G]::Click($w.x + $w.w - 40, $w.y + $w.h - 30); Start-Sleep -Milliseconds 500
  $pos = SpLogLen
  [G]::KeyDown(0x11); Start-Sleep -Milliseconds 30; [G]::Press(0x56); Start-Sleep -Milliseconds 30; [G]::KeyUp(0x11)
  $r = SpWatch { @(Get-ChildItem -LiteralPath $PfDesk -Filter 'spp-*').Count -eq $N } 90000
  $s = SpLogStalls $pos
  $in = SpInFence 'SP 粘贴'
  Shot "P-$N"
  $d = "files on the desktop after $($r.doneAt) ms, calm after $($r.total) ms; the UI thread's longest answer $($r.worst) ms; the app's longest window message $($s.msg) ms; the fences' lists changed $($s.lists) times; private memory at the peak $($r.peak) MB; in the fence: $in"
  Check "P1 all $N pasted files are in the fence" ($in -eq $N) $d
  Check "P2 the fences never stand still for more than 500 ms during the paste (before: 2 s with 200 files, 20 s with 500)" ($r.worst -lt 500 -and $s.msg -lt 500 -and $s.hang -eq 0) $d
  Check "P3 the pasted files go to the fence in a few moves, not one by one (before: two lists changed per file)" ($s.lists -lt $N / 2) $d
  Check "P4 private memory stays under 300 MB (before: up to 3 GB)" ($r.peak -lt 300) $d
  PfQuit
  SpClean
}

if ($Part -eq 'R') {
  if (-not $N) { $N = 1000 }
  $N = [int]$N
  Case "R: a fence of $N icons deleted, its icons go back to 桌面"
  CloseWindows
  SpClean
  PfStart
  Start-Sleep -Seconds 2
  $null = ClearFences
  Pf settings set featureTips false | Out-Null
  $have = SpFill 'SP 大' '300,140,880,500' 'spr' $N
  Check "R setup: the fence holds $N icons" ($have -eq $N) "icons: $have"
  $pos = SpLogLen
  $mb0 = SpPrivMb
  $o = Pf fence delete 'SP 大'
  $r = SpWatch { $true } 60000
  $s = SpLogStalls $pos
  Start-Sleep -Seconds 3
  $mb3 = SpPrivMb
  Shot "R-$N"
  $d = "the UI thread's longest answer $($r.worst) ms (watched $($r.total) ms); the app's longest window message $($s.msg) ms; middle draw $($s.draw) ms; stalls the guard does not let pass $($s.hang) of $($s.records) hang watch records; private memory $mb0 MB before, $($r.peak) MB at the peak, $mb3 MB three seconds after the fences were calm"
  Check "R1 the fences answer within a second after the delete (before: 6 s, or not at all)" ($r.worst -lt 1000 -and $s.msg -lt 1000 -and $s.hang -eq 0) $d
  # The peak lasts a moment and moves from run to run (24 runs on two boxes, three builds:
  # 118 to 259 MB, one run in four over 180 MB, the same on 592699f3 as on ff32b6a5); what
  # perf-21 was about is memory that stayed, so that is asked for: three seconds after the
  # fences are calm it is 34 to 36 MB.
  Check "R2 private memory is under 100 MB three seconds after and stays under 400 MB at the peak (df3bcdc6: 807 MB with 1,000 icons, 3.1 GB with 2,000; 214 to 428 MB kept for half a minute while every frame of the icons' glide was drawn over an update not yet committed)" ($r.peak -lt 400 -and $mb3 -ge 0 -and $mb3 -lt 100) $d
  PfQuit
  SpClean
}

if ($Part -eq 'G') {
  if (-not $N) { $N = 2000 }
  $N = [int]$N
  Case "G: $N icons dragged from a fence to the bare desktop"
  # --var Rec=before|after: the screen is recorded from the drag on (agents' before / after clips).
  if ($Rec) { . C:\pf\kit\rec.ps1 }
  CloseWindows
  SpClean
  [G]::SystemParametersInfoW(0x25, 1, [NullString]::Value, 3) | Out-Null
  function GNotepad() { Start-Process notepad.exe; for ($i = 0; $i -lt 60 -and -not (@([W]::Tops('Notepad')).Count); $i++) { Start-Sleep -Milliseconds 250 }; Start-Sleep -Seconds 1 }
  if ($Desk -eq 'left') {
    GNotepad; Chord 0x5B 0x44; Start-Sleep -Seconds 2
    Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep -Seconds 1
  }
  PfStart
  Start-Sleep -Seconds 2
  $null = ClearFences
  Pf settings set featureTips false | Out-Null
  $have = SpFill 'SP 大' '300,140,880,500' 'spg' $N
  Check "G setup: the fence holds $N icons" ($have -eq $N) "icons: $have"
  # With --var Desk or One the drag itself is what is measured: Windows' desktop first takes in
  # the $N files that were just made (its window does not answer meanwhile, for a minute with
  # 2,000), and the drag waits until it answers again.
  function GDeskAnswers([int]$max = 300) {
    $sw = [Diagnostics.Stopwatch]::StartNew(); $calm = 0
    while ($sw.Elapsed.TotalSeconds -lt $max -and $calm -lt 8) { if ([Th]::MaxPing([W]::DesktopWindow(), 250) -lt 100) { $calm++ } else { $calm = 0 }; Start-Sleep -Milliseconds 250 }
    return [int]$sw.ElapsedMilliseconds
  }
  if ($Desk -or $One -or $Hold) { Log "G: Windows' desktop answered again after $(GDeskAnswers) ms" }
  if ($Desk -eq 'shown') {
    GNotepad; Chord 0x5B 0x44
    # The desktop gets the foreground with it; in a session driven by sent keys the window
    # that was minimized may keep it: then the bare desktop is clicked, as a person's hand
    # would be there.
    if (-not (PfWaitLog 'show desktop: floating the fences above the raised desktop' 4)) { DeskClick 1320 700 | Out-Null; $null = PfWaitLog 'show desktop: floating the fences above the raised desktop' 4 }
    Start-Sleep -Seconds 1
  }
  if ($Desk) {
    $floats = @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'show desktop: floating the fences above the raised desktop' }).Count
    Check "G0 the desktop is ${Desk}: a window sent to the bottom of all windows stands under the desktop's window" (-not [W]::BottomIsAboveDesktop()) "windows below the desktop's, of them on screen: $([W]::BelowDesktop()); PecoFence's log says that its fences float over the raised desktop: $floats time(s); in front: $([W]::Info([G]::GetForegroundWindow()))"
  }
  $p = CellPt 'SP 大' 1
  [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 400
  # --var One=1: one icon of the $N is dragged (no Ctrl+A).
  if (-not $One) { [G]::KeyDown(0x11); Start-Sleep -Milliseconds 30; [G]::Press(0x41); Start-Sleep -Milliseconds 30; [G]::KeyUp(0x11); Start-Sleep -Milliseconds 600 }
  $to = FreeSpot 1320 700
  # Windows' desktop may be busy with the 2,000 files that just passed over it (its window is
  # then a ghost, not the desktop): wait for it.
  for ($k = 0; $k -lt 90 -and -not $to; $k++) { Start-Sleep -Seconds 1; $to = FreeSpot 1320 700 }
  if ($Desk -or $One -or $Hold) { Log "G: before the drag Windows' desktop answered after $(GDeskAnswers) ms" }
  # --var Hold=ms (8000 with --var Desk): Windows' desktop does not answer for that long from
  # the press on, as while it takes in new files: a drag that reaches its window waits for it.
  if ($Desk -and -not $Hold) { $Hold = 8000 }
  if ($Hold) { $held = [Th]::FreezeFor([Th]::UiThread([W]::DesktopWindow()), [int]$Hold); Log "G: Windows' desktop is held for $Hold ms: $held" }
  $pos = SpLogLen
  if ($Rec) { RecStart "G-$Rec" -X 0 -Y 0 -W 1600 -H 900 -Fps 6; RecMark "全选 $N 个图标，拖到桌面空白处" }
  [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 200
  MDown; Start-Sleep -Milliseconds 200
  Glide $p[0] $p[1] ($p[0] + 14) ($p[1] + 14) 3 30
  if (-not $Steps) { $Steps = 14 }
  Glide ($p[0] + 14) ($p[1] + 14) $to[0] $to[1] ([int]$Steps) 35
  Start-Sleep -Milliseconds 400
  MUp
  if ($Rec) { RecMark '松开鼠标，等图标落到桌面上' }
  # The drag ends once the release has been handled (it used to wait for Windows' desktop,
  # seconds for a thousand files).
  $swd = [Diagnostics.Stopwatch]::StartNew()
  $ended = PfWaitLog 'drag-out finished' 120
  $dragEnd = $swd.ElapsedMilliseconds
  if ($Rec) { Start-Sleep -Seconds 3; RecMetric ([math]::Round($dragEnd / 1000.0, 1)); RecStop }
  $r = SpWatch { $true } 60000
  $t = SpLogFrom $pos
  # From the line after the drag's own window message on (the whole drag runs inside one).
  $cut = $t.IndexOf('drag-out finished')
  if ($cut -ge 0) { $own = $t.IndexOf('msg=0x0200', $cut); if ($own -ge 0) { $cut = $own } }
  $s = SpStallsOf $(if ($cut -ge 0) { $t.Substring($cut) } else { $t })
  $left = SpInFence 'SP 大'
  Shot "G-$N"
  $d = "the drag ended: $([bool]$ended), $dragEnd ms after the release ($Steps moves over the desktop); after it the UI thread's longest answer $($r.worst) ms (watched $($r.total) ms); the app's longest window message $($s.msg) ms; stalls the guard does not let pass $($s.hang) of $($s.records) hang watch records; private memory at the peak $($r.peak) MB; icons left in the fence: $left"
  # The desktop has about 150 cells: that many icons go there, the others stay in their fence
  # (dndin-06), none is left without a cell.
  $outG = [regex]::Matches($(if ($cut -ge 0) { $t.Substring($cut) } else { $t }), 'past_the_edge=').Count
  Check "G1 as many icons as the desktop has free cells left the fence, the others stayed in it, none stands past the screen's edge" ($left -gt 0 -and $left -lt $N -and ($N - $left) -le 160 -and $outG -eq 0) "$d; icons past the edge: $outG"
  Check "G2 once the drop is taken the fences answer within half a second (before: 3.9 s and then no end with 2,000 icons)" ($ended -and $r.worst -lt 500 -and $s.msg -lt 500 -and $s.hang -eq 0) $d
  Check "G3 private memory stays under 300 MB" ($r.peak -lt 300) $d
  $shield = [regex]::Matches($t, 'drag shield raised').Count
  $aboveDesk = ([regex]::Matches($t, 'drag shield raised[^\r\n]*above_desktop=(\w+)') | ForEach-Object { $_.Groups[1].Value }) -join ','
  $carried = ([regex]::Matches($t, 'drag out begins[^\r\n]*icons=(\d+)') | ForEach-Object { $_.Groups[1].Value }) -join ','
  Check "G4 the drag ends within 3 s of the release (before: Windows' desktop looked at every file first, 15 to 70 s)" ($ended -and $dragEnd -lt 3000) "the drag of $carried icon(s) ended $dragEnd ms after the release$(if ($Hold) { " (Windows' desktop held $Hold ms from the press on)" }); drag shield raised: $shield; above the desktop's window: $aboveDesk; icons that left the fence: $($N - $left) of $N, now in '$((@(PfJson item list) | Where-Object { $_ -and $_.fileName -like 'spg-*' -and $_.fenceTitle -ne 'SP 大' } | Group-Object fenceTitle | ForEach-Object { "$($_.Name): $($_.Count)" }) -join ', ')'"
  PfQuit
  if ($Desk) { DesktopBack 'at the end of stress-perf G' | Out-Null }
  SpClean
}

if ($Part -eq 'X') {
  if (-not $N) { $N = 300 }
  $N = [int]$N
  Case "X: $N files dragged from an Explorer window into a fence"
  Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
  CloseWindows
  SpClean
  [G]::SystemParametersInfoW(0x25, 1, [NullString]::Value, 3) | Out-Null
  $src = "$PfRun\spsrc"; New-Item -ItemType Directory -Force $src | Out-Null
  SpFiles 'spx' 1 $N $src
  PfStart
  Start-Sleep -Seconds 2
  $null = ClearFences
  Pf settings set featureTips false | Out-Null
  Pf fence create --title 'SP 拖入' --rect '40,140,700,500' | Out-Null
  Start-Process explorer.exe ('"' + $src + '"')
  $hw = [IntPtr]::Zero
  for ($i = 0; $i -lt 60 -and $hw -eq [IntPtr]::Zero; $i++) {
    foreach ($win in @((New-Object -ComObject Shell.Application).Windows())) { $pp = try { $win.Document.Folder.Self.Path } catch { '' }; if ($pp -eq $src) { $hw = [IntPtr]$win.HWND } }
    Start-Sleep -Milliseconds 250
  }
  [L]::MoveWindow($hw, 800, 120, 640, 520, $true) | Out-Null
  Start-Sleep -Milliseconds 1500
  $isItem = New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::ControlTypeProperty, [Windows.Automation.ControlType]::ListItem)
  $el = $null
  for ($k = 0; $k -lt 12 -and -not $el; $k++) { $el = [Windows.Automation.AutomationElement]::FromHandle($hw).FindFirst([Windows.Automation.TreeScope]::Descendants, $isItem); if (-not $el) { Start-Sleep -Milliseconds 250 } }
  $b = $el.Current.BoundingRectangle
  $p = @([int]($b.Left + 40), [int](($b.Top + $b.Bottom) / 2))
  [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 400
  [G]::KeyDown(0x11); Start-Sleep -Milliseconds 30; [G]::Press(0x41); Start-Sleep -Milliseconds 30; [G]::KeyUp(0x11); Start-Sleep -Milliseconds 700
  $w = (FenceGet 'SP 拖入').windowRect
  $to = @(($w.x + 350), ($w.y + 300))
  $mb0 = SpPrivMb
  $pos = SpLogLen
  [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 200
  MDown; Start-Sleep -Milliseconds 200
  Glide $p[0] $p[1] ($p[0] + 14) ($p[1] + 14) 3 30
  Glide ($p[0] + 14) ($p[1] + 14) $to[0] $to[1] 14 35
  Start-Sleep -Milliseconds 500
  MUp
  $r = SpWatch { @(Get-ChildItem -LiteralPath $PfDesk -Filter 'spx-*').Count -eq $N } 90000
  $s = SpLogStalls $pos
  $in = SpInFence 'SP 拖入'
  Shot "X-$N"
  $d = "files on the desktop after $($r.doneAt) ms, calm after $($r.total) ms; the UI thread's longest answer $($r.worst) ms; the app's longest window message $($s.msg) ms; the fences' lists changed $($s.lists) times; stalls the guard does not let pass $($s.hang) of $($s.records) hang watch records; private memory at the peak $($r.peak) MB; in the fence: $in"
  Check "X1 all $N dragged files are in the fence" ($in -eq $N) $d
  Check "X2 the fences never stand still for more than 500 ms (before: 5.8 s with 200 files, 19 s and 22 s with 500)" ($r.worst -lt 500 -and $s.msg -lt 500 -and $s.hang -eq 0) $d
  Check "X3 private memory stays under 300 MB (before: 3.2 GB with 500 files)" ($r.peak -lt 300) $d
  # The files leave again (moved back to their folder), then a rest: the memory the drop took
  # is handed back (dndout-12: it stayed at four times the start).
  Get-ChildItem -LiteralPath $PfDesk -Filter 'spx-*' | Move-Item -Destination $src -Force
  $r2 = SpWatch { (SpInFence 'SP 拖入') -eq 0 } 60000
  Start-Sleep -Seconds 45
  $mb2 = SpPrivMb
  Check "X4 after the files left again and a rest the memory is back within 15 MB of the start (before: four times the start)" ($mb2 -le $mb0 + 15) "private memory $mb0 MB before the drop, $($r.peak) MB at the peak, $mb2 MB 45 s after the files left; icons left in the fence: $(SpInFence 'SP 拖入')"
  foreach ($win in @((New-Object -ComObject Shell.Application).Windows())) { $pp = try { $win.Document.Folder.Self.Path } catch { '' }; if ($pp -eq $src) { try { $win.Quit() } catch { } } }
  PfQuit
  SpClean
}

if ($Part -eq 'L') {
  if (-not $N) { $N = 20 }
  $N = [int]$N
  Case "L: $N files opened from a fence, one a second"
  CloseWindows
  $vbs = "$PfRun\launch.vbs"
  Set-Content -LiteralPath $vbs -Encoding ASCII -Value @('Set f = CreateObject("Scripting.FileSystemObject").OpenTextFile("C:\pf\run\launch.txt", 8, True)', 'f.WriteLine "x"', 'f.Close')
  $lnk = Join-Path $PfDesk 'spl-open.lnk'
  $s = (New-Object -ComObject WScript.Shell).CreateShortcut($lnk); $s.TargetPath = "$env:WINDIR\System32\wscript.exe"; $s.Arguments = '//B "' + $vbs + '"'; $s.Save()
  PfStart
  Start-Sleep -Seconds 2
  $null = ClearFences
  Pf settings set featureTips false | Out-Null
  Pf fence create --title 'SP 打开' --rect '300,140,300,220' | Out-Null
  for ($w = 0; $w -lt 40 -and @(PfJson item list | Where-Object { $_ -and $_.fileName -eq 'spl-open.lnk' }).Count -lt 1; $w++) { Start-Sleep -Milliseconds 250 }
  Pf item move $lnk --to 'SP 打开' | Out-Null
  Start-Sleep -Seconds 3
  $p = CellPt 'SP 打开' 0
  $pos = SpLogLen
  $sw = [Diagnostics.Stopwatch]::StartNew()
  foreach ($k in 1..$N) { DblClick $p[0] $p[1]; Start-Sleep -Milliseconds 900 }
  Start-Sleep -Seconds 2
  $sec = [math]::Round($sw.Elapsed.TotalSeconds, 1)
  $ran = @(Get-Content "$PfRun\launch.txt" -ErrorAction SilentlyContinue).Count
  $saves = [regex]::Matches((SpLogFrom $pos), 'config handed to the saver thread').Count
  Check "L1 every double-click opened the file" ($ran -eq $N) "opened $ran of $N"
  Check "L2 the configuration is saved at most twice while $N files are opened (before: once per file)" ($saves -le 2) "saves: $saves in $sec s"
  PfQuit
  $cfg = Get-Content "$PfApp\config\config.json" -Raw -Encoding UTF8
  $count = -1; foreach ($m in [regex]::Matches($cfg, '"openCount"\s*:\s*(\d+)')) { if ([int]$m.Groups[1].Value -gt $count) { $count = [int]$m.Groups[1].Value } }
  Check "L3 the number of times it was opened is in the saved configuration after the exit" ($count -eq $N) "openCount in config.json: $count"
  Remove-Item -LiteralPath $lnk -Force -ErrorAction SilentlyContinue
}

if ($Part -eq 'S') {
  if (-not $N) { $N = 1200 }
  $N = [int]$N
  Case "S: everyday actions in 桌面 with $N icons"
  CloseWindows
  SpClean
  [G]::SystemParametersInfoW(0x25, 1, [NullString]::Value, 3) | Out-Null
  SpFiles 'sps' 1 $N $PfDesk
  if (-not (Test-Path "$PfApp\pecofence.exe")) { Copy-Item "$PfBin\*" $PfApp -Force }
  $env:PECOFENCE_INSTANCE = $PfInst
  $env:RUST_LOG = 'pecofence=debug'
  [IO.File]::WriteAllLines("$PfRun\script.txt", @('sleep 3600000'), (New-Object Text.UTF8Encoding($false)))
  Start-Process "$PfApp\pecofence.exe" -ArgumentList '--portable', '--test-script', "$PfRun\script.txt" -WorkingDirectory $PfApp
  $ctl = WaitWin 'PecoFence.Control' 30 -Hidden
  for ($w = 0; $w -lt 400 -and (VisFences) -eq 0; $w++) { Start-Sleep -Milliseconds 50 }
  $r0 = SpWatch { $true } 20000
  Start-Sleep -Seconds 2
  # Cells of 「桌面」: 80 x 96 px from 4 px inside the work area's corner (100 % scale).
  $cell = { param($c, $r) @((4 + $c * 80 + 40), (4 + $r * 96 + 32)) }
  $a = & $cell 2 2
  $out = @()
  # --var Free=0: the same with 自由摆放 switched off (the icons stand down the columns in their order).
  if ("$Free" -eq '0') {
    $o = "$(Pf fence set inbox freePlacement false)"
    Start-Sleep -Seconds 2
    $r = SpWatch { $true } 20000
    $out += "free placement off (changed: $($o -match '"changed":true')): longest answer $($r.worst) ms"
  }
  # Ctrl+A
  [G]::Click($a[0], $a[1]); Start-Sleep -Milliseconds 500
  $pos = SpLogLen
  [G]::KeyDown(0x11); Start-Sleep -Milliseconds 30; [G]::Press(0x41); Start-Sleep -Milliseconds 30; [G]::KeyUp(0x11)
  $r = SpWatch { $true } 8000; $s = SpLogStalls $pos
  $out += "Ctrl+A: longest answer $($r.worst) ms, longest window message $($s.msg) ms"
  $worst = [math]::Max($r.worst, $s.msg)
  # The menu of one icon (the click selects it alone again).
  [G]::Click($a[0], $a[1]); Start-Sleep -Milliseconds 500
  $pos = SpLogLen
  [G]::RClick($a[0], $a[1])
  $menu = MenuWin 6
  $r = SpWatch { $true } 5000; $s = SpLogStalls $pos
  [G]::Press(0x1B); Start-Sleep -Milliseconds 500
  $out += "icon menu: shown $($menu -ne [IntPtr]::Zero), longest answer $($r.worst) ms, longest window message $($s.msg) ms"
  $worst = [math]::Max($worst, [math]::Max($r.worst, $s.msg))
  # One icon dragged to another cell of 「桌面」.
  $b = & $cell 6 5
  [G]::MoveTo($a[0], $a[1]); Start-Sleep -Milliseconds 300
  MDown; Start-Sleep -Milliseconds 200
  Glide $a[0] $a[1] ($a[0] + 14) ($a[1] + 14) 3 30
  Glide ($a[0] + 14) ($a[1] + 14) $b[0] $b[1] 12 35
  Start-Sleep -Milliseconds 400
  MUp
  $r = SpWatch { $true } 8000
  $out += "one icon dragged to another cell: longest answer after the release $($r.worst) ms"
  $worst = [math]::Max($worst, $r.worst)
  # Delete of one icon. (The drag above may have ended on the Recycle Bin's cell, which deletes that file:
  # the count is taken again here.)
  Start-Sleep -Seconds 2
  $had = @(Get-ChildItem -LiteralPath $PfDesk -Filter 'sps-*').Count
  $c = & $cell 3 2
  [G]::Click($c[0], $c[1]); Start-Sleep -Milliseconds 500
  $pos = SpLogLen
  [G]::Press(0x2E)
  $r = SpWatch { @(Get-ChildItem -LiteralPath $PfDesk -Filter 'sps-*').Count -lt $had } 15000; $s = SpLogStalls $pos
  $left = @(Get-ChildItem -LiteralPath $PfDesk -Filter 'sps-*').Count
  $out += "Delete: files left $left of $had, longest answer $($r.worst) ms, longest window message $($s.msg) ms"
  $worst = [math]::Max($worst, [math]::Max($r.worst, $s.msg))
  $mb = SpPrivMb
  Shot "S-$N"
  # As D1: a stall inside the start (before "startup done") is the start's own time, judged by
  # the UI thread guard's limit for the start. On the test boxes the software renderer builds
  # its code there (0.35 to 1.0 s in starts after a restart; none on a PC with a graphics card),
  # and S1 failed by that line once in three runs. S1 counts the lines after the start.
  $all = SpLogStalls 0
  $whole = SpLogFrom 0; $k = $whole.IndexOf('startup done ms=')
  $late = if ($k -ge 0) { [regex]::Matches($whole.Substring($k), 'UI thread (still )?not responding').Count } else { $all.hang }
  Check "S1 Ctrl+A, the icon menu, a drag of one icon and Delete in a 「桌面」 of $N icons each keep the fences answering within half a second" ($worst -lt 500 -and $late -eq 0 -and $menu -ne [IntPtr]::Zero -and $left -eq $had - 1) "$($out -join '; '); start: longest answer $($r0.worst) ms; private memory $mb MB; hang watch lines after the start $late, inside it $($all.hang - $late)"
  PfQuit
  SpClean
}

if ($Part -eq 'B') {
  if (-not $N) { $N = 40 }
  $N = [int]$N
  Case "B: $N new shortcuts on the desktop at once"
  CloseWindows
  SpClean
  Get-ChildItem -LiteralPath $PfDesk -Filter 'spb-*.lnk' -ErrorAction SilentlyContinue | Remove-Item -Force -ErrorAction SilentlyContinue
  # A debug build takes this: every read of a shortcut's target lasts $Slow ms, as for programs
  # Windows has not looked at since it started (a release build reads them as fast as it can).
  if (-not $Slow) { $Slow = 60 }
  $env:PECOFENCE_TEST_SLOW_LNK_MS = "$Slow"
  PfStart
  Remove-Item Env:\PECOFENCE_TEST_SLOW_LNK_MS
  Start-Sleep -Seconds 2
  $null = ClearFences
  Pf settings set featureTips false | Out-Null
  Pf fence create --title '程序' --rect '800,90,700,400' | Out-Null
  Pf rule add --name '程序' --type programs --to '程序' | Out-Null
  # Programs Windows has not looked at yet, as after a setup: copies of the biggest programs of
  # System32 with a few bytes of their own at the end. Reading a shortcut to one waits for
  # Windows Defender to look at the program first.
  $dir = "$PfRun\spb"
  if (Test-Path $dir) { Get-ChildItem -LiteralPath $dir | Remove-Item -Force -ErrorAction SilentlyContinue }
  New-Item -ItemType Directory -Force $dir | Out-Null
  $exes = @(Get-ChildItem "$env:WINDIR\System32\*.exe" | Sort-Object Length -Descending | Select-Object -First $N)
  $rnd = New-Object Random
  $targets = @()
  foreach ($i in 1..$N) {
    $to = "$dir\spb-$i-$([guid]::NewGuid().ToString('N').Substring(0, 8)).exe"
    Copy-Item -LiteralPath $exes[($i - 1) % $exes.Count].FullName -Destination $to
    $b = New-Object byte[] 64; $rnd.NextBytes($b)
    $fs = [IO.File]::Open($to, 'Append'); $fs.Write($b, 0, 64); $fs.Close()
    $targets += $to
  }
  $sh = New-Object -ComObject WScript.Shell; $tmp = Join-Path $PfRun 'spb.lnk'
  $pos = SpLogLen
  $sw = [Diagnostics.Stopwatch]::StartNew()
  foreach ($i in 1..$N) {
    $s = $sh.CreateShortcut($tmp); $s.TargetPath = $targets[$i - 1]; $s.Save()
    Move-Item -LiteralPath $tmp -Destination ("$PfDesk\spb-{0:D4}.lnk" -f $i) -Force
  }
  $made = $sw.ElapsedMilliseconds
  $r = SpWatch { (SpInFence '程序') -ge $N } 40000
  Start-Sleep -Seconds 1
  $text = SpLogFrom $pos
  $s = SpStallsOf $text
  $in = SpInFence '程序'
  $inbox = @(@(PfJson item list --fence inbox) | Where-Object { $_ -and $_.name -like 'spb-*' }).Count
  $onUi = [regex]::Matches($text, "a shortcut's target took long to read on the UI thread").Count
  $waited = [regex]::Matches($text, 'new shortcuts stay out of the sync').Count
  Shot "B-$N"
  $d = "$N shortcuts made in $made ms; all in 「程序」 after $($r.doneAt) ms; the UI thread's longest answer $($r.worst) ms; the app's longest window message $($s.msg) ms; stalls the guard does not let pass $($s.hang) of $($s.records) hang watch records; in 「程序」: $in, left in 「桌面」: $inbox; syncs that waited for targets: $waited; slow reads on the UI thread: $onUi"
  Check "B1 all $N shortcuts are in the fence of the rule for programs" ($in -eq $N -and $inbox -eq 0) $d
  Check "B2 the fences never stand still for more than 300 ms while the shortcuts come (before: 1.4 to 3.5 s)" ($r.worst -lt 300 -and $s.msg -lt 300 -and $s.hang -eq 0) $d
  Check "B3 the targets of the new shortcuts are read off the UI thread (before: the sync read them itself)" ($waited -ge 1 -and $onUi -eq 0) $d
  PfQuit
  Get-ChildItem -LiteralPath $PfDesk -Filter 'spb-*.lnk' -ErrorAction SilentlyContinue | Remove-Item -Force -ErrorAction SilentlyContinue
  Get-ChildItem -LiteralPath $dir -ErrorAction SilentlyContinue | Remove-Item -Force -ErrorAction SilentlyContinue
  SpClean
}

if ($Part -eq 'T') {
  if (-not $N) { $N = 30 }
  $N = [int]$N
  Case "T: $N folders shown in fences"
  CloseWindows
  SpClean
  $root = "$PfRun\spt"
  if (Test-Path $root) { Get-ChildItem -LiteralPath $root -Recurse -File | Remove-Item -Force -ErrorAction SilentlyContinue }
  foreach ($i in 1..$N) { New-Item -ItemType Directory -Force "$root\d$i" | Out-Null; foreach ($k in 1..5) { [IO.File]::WriteAllText("$root\d$i\spt-$k.zzq", 'x') } }
  PfStart
  Start-Sleep -Seconds 2
  $null = ClearFences
  Pf settings set featureTips false | Out-Null
  $t0 = @(Get-Process pecofence | Select-Object -First 1)[0].Threads.Count
  foreach ($i in 1..$N) {
    $x = 20 + (($i - 1) % 6) * 255; $y = 20 + [int][math]::Floor(($i - 1) / 6) * 160
    Pf fence create --portal "$root\d$i" --rect "$x,$y,245,150" | Out-Null
  }
  Start-Sleep -Seconds 5
  $t1 = @(Get-Process pecofence | Select-Object -First 1)[0].Threads.Count
  # Every fence hears of a new file in its folder.
  foreach ($i in 1..$N) { [IO.File]::WriteAllText("$root\d$i\spt-new.zzq", 'x') }
  $r = SpWatch { @(1..$N | Where-Object { (SpInFence "d$_") -ne 6 }).Count -eq 0 } 30000
  $short = @(1..$N | Where-Object { (SpInFence "d$_") -ne 6 })
  # A folder taken away ends its watch, and the others go on.
  Remove-Item -LiteralPath "$root\d1" -Recurse -Force
  [IO.File]::WriteAllText("$root\d2\spt-late.zzq", 'x')
  Start-Sleep -Seconds 3
  $late = SpInFence 'd2'
  $log = SpLogFrom 0
  $hubs = [regex]::Matches($log, 'folder watcher thread started').Count
  Shot "T-$N"
  $d = "threads of the app: $t0 with no folder fence, $t1 with $N; watcher threads started: $hubs; fences that do not show their new file: $($short.Count) ($($short -join ' ')); the fences answered after $($r.doneAt) ms; d2 after another new file: $late icons"
  Check "T1 a new file in each of the $N folders shows in its fence, also after one of the folders is deleted" ($short.Count -eq 0 -and $late -eq 7) $d
  Check "T2 the folders are watched by a few threads, not one each (before: $N more threads)" ($t1 - $t0 -lt 10) $d
  PfQuit
  if (Test-Path $root) { Get-ChildItem -LiteralPath $root -Recurse -File | Remove-Item -Force -ErrorAction SilentlyContinue }
  SpClean
}

if ($Part -eq 'A') {
  if (-not $N) { $N = 2000 }
  $N = [int]$N
  Case "A: $N files appear on the desktop at once while the app runs"
  CloseWindows
  SpClean
  PfStart
  Start-Sleep -Seconds 2
  $null = ClearFences
  Pf settings set featureTips false | Out-Null
  $pos = SpLogLen
  $mb0 = SpPrivMb
  $sw = [Diagnostics.Stopwatch]::StartNew()
  SpFiles 'spa' 1 $N $PfDesk
  $made = $sw.ElapsedMilliseconds
  # The command line gets no answer while the app stands still: that counts as not there yet.
  $r = SpWatch { try { (SpInFence 'inbox') -ge $N } catch { $false } } 120000
  $s = SpLogStalls $pos
  $in = -1; try { $in = SpInFence 'inbox' } catch { }
  Shot "A-$N"
  # A1 is for the fault this part was written on: PecoFence gave no answer for two and a half
  # minutes when 2,000 files came at once. It wants every file in the fence, an answer of the UI
  # thread within a second all the time, and no stall of PecoFence's own from the moment the
  # files are written. What counts as such a stall is the UI thread guard's to say (SpGuardStalls):
  # the software renderer's 356 ms at the first draw of the 2,000 icons (2026-12-07) is the
  # guard's rule, and A1 passes with it, as the job does.
  $d = "$N files written in $made ms; all in 「桌面」 after $($r.doneAt) ms; the UI thread's longest answer $($r.worst) ms; the app's longest window message $($s.msg) ms; stalls the guard does not let pass $($s.hang) of $($s.records) hang watch records; private memory $mb0 MB before, $($r.peak) MB at the peak; in 「桌面」: $in"
  Check "A1 every file is in 「桌面」 and the fences answered within a second all the time (before: no answer for two and a half minutes)" ($in -ge $N -and $r.worst -lt 1000 -and $s.msg -lt 1000 -and $s.hang -eq 0) $d
  Check "A2 private memory stays under 600 MB (before: 3.7 GB)" ($r.peak -lt 600) $d
  PfQuit
  SpClean
}

if ($Part -eq 'K') {
  if (-not $N) { $N = 600 }
  $N = [int]$N
  if (-not $Slow) { $Slow = 600 }
  Case "K: $N files appear on the desktop while its listing takes $Slow ms"
  CloseWindows
  SpClean
  Get-ChildItem -LiteralPath $PfDesk -Filter 'spk-*' -ErrorAction SilentlyContinue | Remove-Item -Force -ErrorAction SilentlyContinue
  # A debug build takes this: every listing of the desktop folders for a batch of changes lasts
  # $Slow ms longer, as on a disk that is at work on the same folder (a release build lists as
  # fast as the disk answers).
  $env:PECOFENCE_TEST_SLOW_DESKTOP_LIST_MS = "$Slow"
  PfStart
  Remove-Item Env:\PECOFENCE_TEST_SLOW_DESKTOP_LIST_MS
  Start-Sleep -Seconds 2
  $null = ClearFences
  Pf settings set featureTips false | Out-Null
  $sh = New-Object -ComObject WScript.Shell; $tmp = Join-Path $PfRun 'spk.lnk'
  $s0 = $sh.CreateShortcut($tmp); $s0.TargetPath = "$env:WINDIR\notepad.exe"; $s0.Save()
  # Where Windows draws by software (the log's device is Microsoft's Basic Render Driver, 0x1414 0x008c, or WARP:
  # the test boxes, a PC without a graphics card, a virtual machine, a remote
  # session), one refresh that shows 150 and more new names on 「桌面」 takes 0.1 to 0.3 s: a shadow bitmap is made
  # for every new name, and the copy of one into the page they share can wait for the frame in flight (112 to
  # 138 ms in 8 runs, 170 to 310 ms in 5; on a graphics card about 20 ms for 100 names, measured 2026-12-08; two
  # remedies are parked on the branch fix-shadow-batch2). K2's limit there is 450 ms, read from the longest
  # window message; the hang watch's records of that stretch are expected. A listing on the UI thread, which K2
  # is for, is $Slow ms and more a batch and over either limit.
  $soft = [bool](@(Get-Content (PfLogPath) -Encoding UTF8 -ErrorAction SilentlyContinue) -match 'composition stack ready .*(warp=true|gpu_vendor="?0x1414"? gpu_device="?0x008c)').Count
  $limit = if ($soft) { 450 } else { 300 }
  if ($soft) { PfStallBegin 'software rendering: a refresh with 150 and more new names on the desktop fence takes 0.1 to 0.3 s (a shadow bitmap a name); K2 judges the stretch by the longest window message' }
  $pos = SpLogLen
  $sw = [Diagnostics.Stopwatch]::StartNew()
  # Six lots, as from a copy that takes a while. Every tenth file is a shortcut: Explorer shows
  # its name without ".lnk", and a shortcut that showed with it had its raw file name.
  $raw = 0; $looks = 0; $lot = [int][math]::Ceiling($N / 6)
  for ($a = 1; $a -le $N; $a += $lot) {
    foreach ($k in $a..([math]::Min($a + $lot - 1, $N))) {
      if ($k % 10 -eq 0) { Copy-Item -LiteralPath $tmp -Destination ("$PfDesk\spk-{0:D4}.lnk" -f $k) -Force }
      else { [IO.File]::WriteAllText(("$PfDesk\spk-{0:D4}.zzq" -f $k), 'x') }
    }
    foreach ($look in 1..3) {
      $now = @(@(PfJson item list) | Where-Object { $_ -and $_.fileName -like 'spk-*.lnk' })
      $raw += @($now | Where-Object { $_.name -like '*.lnk' }).Count; $looks++
      Start-Sleep -Milliseconds 120
    }
  }
  $made = $sw.ElapsedMilliseconds
  $r = SpWatch { try { @(@(PfJson item list) | Where-Object { $_ -and $_.fileName -like 'spk-*' }).Count -ge $N } catch { $false } } 90000
  Start-Sleep -Seconds 1
  if ($soft) { PfStallEnd }
  $text = SpLogFrom $pos
  $s = SpStallsOf $text
  $items = @(@(PfJson item list) | Where-Object { $_ -and $_.fileName -like 'spk-*' })
  $links = @($items | Where-Object { $_.fileName -like '*.lnk' })
  $rawEnd = @($links | Where-Object { $_.name -like '*.lnk' }).Count
  $off = [regex]::Matches($text, 'desktop folders listed off the UI thread for a batch of changes').Count
  $named = [regex]::Matches($text, 'desktop folders listed off the UI thread for a batch of changes [^\r\n]*names=true').Count
  $onUi = [regex]::Matches($text, 'no thread to list the desktop folders').Count
  Shot "K-$N"
  $d = "$N files written in $made ms; all in the fences after $($r.doneAt) ms; the UI thread's longest answer $($r.worst) ms; the app's longest window message $($s.msg) ms; stalls the guard does not let pass $($s.hang) of $($s.records) hang watch records; listings off the UI thread: $off ($named with the names), on it for want of a thread: $onUi; items: $($items.Count), shortcuts: $($links.Count); a shortcut seen under its file name: $raw in $looks looks while they came, $rawEnd at the end"
  Check "K1 every file is in the fences" ($items.Count -ge $N) $d
  Check "K2 the fences never stand still for more than $limit ms while the files come (before: $Slow ms and more for every batch)" ($r.worst -lt $limit -and $s.msg -lt $limit -and ($soft -or $s.hang -eq 0)) "$d; drawn by software: $soft"
  Check "K3 the desktop folders are listed off the UI thread, the names with them (before: the UI thread listed them and asked for the names)" ($off -ge 1 -and $named -ge 1 -and $onUi -eq 0) $d
  Check "K4 no shortcut shows under its file name, neither while the files come nor after" ($links.Count -ge [int][math]::Floor($N / 10) -and $raw -eq 0 -and $rawEnd -eq 0) $d
  PfQuit
  Get-ChildItem -LiteralPath $PfDesk -Filter 'spk-*' -ErrorAction SilentlyContinue | Remove-Item -Force -ErrorAction SilentlyContinue
  SpClean
}

if ($Part -eq 'C') {
  if (-not $N) { $N = 2000 }
  $N = [int]$N
  Case "C: $N icons selected in a fence, then Ctrl+X"
  CloseWindows
  SpClean
  PfStart
  Start-Sleep -Seconds 2
  $null = ClearFences
  Pf settings set featureTips false | Out-Null
  $have = SpFill 'SP 剪' '300,140,880,500' 'spc' $N
  [G]::Click(700, 600); Start-Sleep -Milliseconds 500
  [G]::KeyDown(0x11); Start-Sleep -Milliseconds 30; [G]::Press(0x41); Start-Sleep -Milliseconds 30; [G]::KeyUp(0x11)
  Start-Sleep -Milliseconds 800
  $pos = SpLogLen
  [G]::KeyDown(0x11); Start-Sleep -Milliseconds 30; [G]::Press(0x58); Start-Sleep -Milliseconds 30; [G]::KeyUp(0x11)
  $r = SpWatch { $true } 30000
  $s = SpLogStalls $pos
  $clip = -1; try { $clip = [Windows.Forms.Clipboard]::GetFileDropList().Count } catch { }
  $took = [regex]::Match((SpLogFrom $pos), 'shell id lists of many files paths=(\d+) found=(\d+) by_name=(\d+) ms=([\d.]+)')
  # Esc takes the cut back, so nothing is moved by a later paste.
  [G]::Press(0x1B); Start-Sleep -Milliseconds 300
  [Windows.Forms.Clipboard]::Clear()
  $d = "icons in the fence: $have; files on the clipboard: $clip; the UI thread's longest answer $($r.worst) ms; the app's longest window message $($s.msg) ms; stalls the guard does not let pass $($s.hang) of $($s.records) hang watch records; id lists: $($took.Value)"
  Check "C1 all $N files are on the clipboard" ($have -eq $N -and $clip -eq $N) $d
  Check "C2 the fences answer within half a second after Ctrl+X (before: 1.6 s)" ($r.worst -lt 500 -and $s.msg -lt 500 -and $s.hang -eq 0) $d
  PfQuit
  SpClean
}

if ($Part -eq 'H') {
  if (-not $N) { $N = 60 }
  $N = [int]$N
  Case "H: $N icons dragged to another fence and into an Explorer window (the drag shield is up)"
  CloseWindows
  SpClean
  [G]::SystemParametersInfoW(0x25, 1, [NullString]::Value, 3) | Out-Null
  $dst = "$PfRun\sph"
  if (Test-Path $dst) { Get-ChildItem -LiteralPath $dst -File | Remove-Item -Force -ErrorAction SilentlyContinue }
  New-Item -ItemType Directory -Force $dst | Out-Null
  PfStart
  Start-Sleep -Seconds 2
  $null = ClearFences
  Pf settings set featureTips false | Out-Null
  $have = SpFill 'SP 甲' '40,140,420,400' 'sph' $N
  Pf fence create --title 'SP 乙' --rect '480,140,300,400' | Out-Null
  Start-Process explorer.exe ('"' + $dst + '"')
  $hw = [IntPtr]::Zero
  for ($i = 0; $i -lt 60 -and $hw -eq [IntPtr]::Zero; $i++) {
    foreach ($win in @((New-Object -ComObject Shell.Application).Windows())) { $pp = try { $win.Document.Folder.Self.Path } catch { '' }; if ($pp -eq $dst) { $hw = [IntPtr]$win.HWND } }
    Start-Sleep -Milliseconds 250
  }
  [L]::MoveWindow($hw, 900, 120, 640, 520, $true) | Out-Null
  Start-Sleep -Milliseconds 1500
  $drag = {
    param($fence, $tx, $ty)
    $p = CellPt $fence 1
    [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 400
    [G]::KeyDown(0x11); Start-Sleep -Milliseconds 30; [G]::Press(0x41); Start-Sleep -Milliseconds 30; [G]::KeyUp(0x11); Start-Sleep -Milliseconds 600
    [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 200
    MDown; Start-Sleep -Milliseconds 200
    Glide $p[0] $p[1] ($p[0] + 14) ($p[1] + 14) 3 30
    Glide ($p[0] + 14) ($p[1] + 14) $tx $ty 14 35
    Start-Sleep -Milliseconds 500
    MUp
  }
  # With Ctrl held to the bare desktop: copies, as Explorer's desktop makes them; the icons stay.
  $spot = FreeSpot 1250 760
  for ($k = 0; $k -lt 30 -and -not $spot; $k++) { Start-Sleep -Seconds 1; $spot = FreeSpot 1250 760 }
  $p = CellPt 'SP 甲' 1
  [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 400
  [G]::KeyDown(0x11); Start-Sleep -Milliseconds 30; [G]::Press(0x41); Start-Sleep -Milliseconds 30; [G]::KeyUp(0x11); Start-Sleep -Milliseconds 600
  [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 200
  MDown; Start-Sleep -Milliseconds 200
  Glide $p[0] $p[1] ($p[0] + 14) ($p[1] + 14) 3 30
  [G]::KeyDown(0x11); Start-Sleep -Milliseconds 100
  Glide ($p[0] + 14) ($p[1] + 14) $spot[0] $spot[1] 14 35
  Start-Sleep -Milliseconds 600
  MUp
  Start-Sleep -Milliseconds 200
  [G]::KeyUp(0x11)
  $rc = SpWatch { @(Get-ChildItem -LiteralPath $PfDesk -Filter 'sph-*').Count -ge 2 * $N } 30000
  $onDesk = @(Get-ChildItem -LiteralPath $PfDesk -Filter 'sph-*').Count
  $inA = SpInFence 'SP 甲'
  Check "H0 Ctrl held, $N icons dragged to the bare desktop: Windows makes the copies and the icons stay in their fence (the shield stood in the way: no copy, the icons moved)" ($onDesk -eq 2 * $N -and $inA -eq $N) "files named sph-* on the desktop: $onDesk (twice $N with the copies); icons still in the fence: $inA"
  Get-ChildItem -LiteralPath $PfDesk -Filter 'sph-*' | Where-Object { $_.Name -notmatch '^sph-\d{4}\.zzq$' } | Remove-Item -Force -ErrorAction SilentlyContinue
  Start-Sleep -Seconds 2
  $pos = SpLogLen
  # To the other fence.
  $w = (FenceGet 'SP 乙').windowRect
  & $drag 'SP 甲' ($w.x + 150) ($w.y + 250)
  $r1 = SpWatch { (SpInFence 'SP 乙') -ge $N } 20000
  $inB = SpInFence 'SP 乙'
  # From there into the Explorer window.
  & $drag 'SP 乙' 1220 520
  $r2 = SpWatch { @(Get-ChildItem -LiteralPath $dst -Filter 'sph-*').Count -ge $N } 30000
  $inDst = @(Get-ChildItem -LiteralPath $dst -Filter 'sph-*').Count
  $t = SpLogFrom $pos
  $shield = [regex]::Matches($t, 'drag shield raised').Count
  $toShield = [regex]::Matches($t, 'drag shield: a drop came to it').Count
  Shot "H-$N"
  $d = "icons at the start: $have; in the other fence after the first drag: $inB; files in the Explorer window's folder after the second: $inDst; drag shield raised: $shield times, drops that came to it: $toShield"
  Check "H1 the icons dragged to another fence are in it" ($have -eq $N -and $inB -eq $N) $d
  Check "H2 the icons dragged into the Explorer window are in its folder" ($inDst -eq $N) $d
  Check "H3 the shield was up for both drags and took no drop" ($shield -eq 2 -and $toShield -eq 0) $d
  # Ctrl touched and let go while the icons are over the bare desktop: the shield goes out of
  # the way and comes back, and the release is PecoFence's own move of the icons.
  $have4 = SpFill 'SP 丙' '40,560,420,280' 'spi' 30
  $spot = FreeSpot 1250 760
  for ($k = 0; $k -lt 30 -and -not $spot; $k++) { Start-Sleep -Seconds 1; $spot = FreeSpot 1250 760 }
  $p = CellPt 'SP 丙' 1
  [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 400
  [G]::KeyDown(0x11); Start-Sleep -Milliseconds 30; [G]::Press(0x41); Start-Sleep -Milliseconds 30; [G]::KeyUp(0x11); Start-Sleep -Milliseconds 600
  $pos = SpLogLen
  [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 200
  MDown; Start-Sleep -Milliseconds 200
  Glide $p[0] $p[1] ($p[0] + 14) ($p[1] + 14) 3 30
  Glide ($p[0] + 14) ($p[1] + 14) $spot[0] $spot[1] 14 35
  Start-Sleep -Milliseconds 400
  [G]::KeyDown(0x11); Start-Sleep -Milliseconds 100
  Glide $spot[0] $spot[1] ($spot[0] + 6) ($spot[1] + 4) 3 40
  Start-Sleep -Milliseconds 300
  [G]::KeyUp(0x11); Start-Sleep -Milliseconds 500
  Glide ($spot[0] + 6) ($spot[1] + 4) ($spot[0] + 20) ($spot[1] + 10) 4 40
  Start-Sleep -Milliseconds 400
  MUp
  $r4 = SpWatch { (SpInFence 'SP 丙') -lt $have4 } 15000
  $t = SpLogFrom $pos
  $aside = [regex]::Matches($t, 'it goes out of the way').Count
  $back = [regex]::Matches($t, 'it is back under the drag').Count
  $ours = $t -match 'drag-out finished[^\r\n]*on_desktop=true[^\r\n]*class=PecoFence\.DragShield'
  $left4 = SpInFence 'SP 丙'
  Check "H4 Ctrl touched and let go during the drag: the shield is back and the release is PecoFence's own move (it stayed away for the rest of the drag: Windows' desktop took the drop)" ($have4 -eq 30 -and $aside -ge 1 -and $back -ge 1 -and $ours) "icons at the start: $have4, in the fence after the drop: $left4; the shield went out of the way $aside times and came back $back times; the release came to the shield: $ours"
  foreach ($win in @((New-Object -ComObject Shell.Application).Windows())) { $pp = try { $win.Document.Folder.Self.Path } catch { '' }; if ($pp -eq $dst) { try { $win.Quit() } catch { } } }
  PfQuit
  Get-ChildItem -LiteralPath $dst -File -ErrorAction SilentlyContinue | Remove-Item -Force -ErrorAction SilentlyContinue
  SpClean
}

if ($Part -eq 'E') {
  if (-not $N) { $N = 200 }
  $N = [int]$N
  Case "E: $N files of a folder fence deleted with one Delete"
  CloseWindows
  SpClean
  [G]::SystemParametersInfoW(0x25, 1, [NullString]::Value, 3) | Out-Null
  $dir = "$PfRun\spe"
  if (Test-Path $dir) { Get-ChildItem -LiteralPath $dir -File | Remove-Item -Force -ErrorAction SilentlyContinue }
  New-Item -ItemType Directory -Force $dir | Out-Null
  SpFiles 'spe' 1 $N $dir
  PfStart
  Start-Sleep -Seconds 2
  $null = ClearFences
  Pf settings set featureTips false | Out-Null
  Pf fence create --portal $dir --rect '300,140,880,500' | Out-Null
  Start-Sleep -Seconds 2
  $have = SpInFence 'spe'
  if ($Rec) { . C:\pf\kit\rec.ps1 }
  $p = CellPt 'spe' 1
  [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 400
  [G]::KeyDown(0x11); Start-Sleep -Milliseconds 30; [G]::Press(0x41); Start-Sleep -Milliseconds 30; [G]::KeyUp(0x11); Start-Sleep -Milliseconds 700
  $pos = SpLogLen
  if ($Rec) { RecStart "E-$Rec" -X 280 -Y 120 -W 920 -H 540 -Fps 15; RecMark "全选 $N 个文件，按 Delete" }
  $sw = [Diagnostics.Stopwatch]::StartNew()
  [G]::Press(0x2E)
  if ($Rec) { Start-Sleep -Milliseconds 600; RecMark '按键后 0.6 秒'; Start-Sleep -Milliseconds 500; RecMark '按键后 1.1 秒' }
  $r = SpWatch { @(Get-ChildItem -LiteralPath $dir -File).Count -eq 0 -and (SpInFence 'spe') -eq 0 } 60000
  if ($Rec) { RecStop }
  Start-Sleep -Milliseconds 500
  $t = SpLogFrom $pos
  $s = SpStallsOf $t
  # The times the fence's list got shorter: one per lump of icons that left.
  $steps = @([regex]::Matches($t, 'replace_items animate=\w+ ole_drag=\w+ old_len=(\d+) new_len=(\d+)') | Where-Object { [int]$_.Groups[1].Value -ge 20 -and [int]$_.Groups[2].Value -lt [int]$_.Groups[1].Value } | ForEach-Object { "$($_.Groups[1].Value) to $($_.Groups[2].Value)" })
  $held = [regex]::Matches($t, 'desktop change batch held').Count
  $took = [regex]::Match($t, 'shell delete finished count=\d+[^\r\n]*? ms=([\d.]+)').Groups[1].Value
  $left = @(Get-ChildItem -LiteralPath $dir -File).Count
  Shot "E-$N"
  $d = "icons at the start: $have; files left in the folder: $left; icons left in the fence: $(SpInFence 'spe'); the fence was empty $($r.doneAt) ms after the key; Windows' delete took $took ms; the fence's list got shorter $($steps.Count) times ($($steps -join ', ')); batches held: $held; the UI thread's longest answer $($r.worst) ms; the app's longest window message $($s.msg) ms"
  Check "E1 all $N files are gone and the fence is empty" ($have -eq $N -and $left -eq 0 -and $r.doneAt -ge 0) $d
  Check "E2 the icons of one delete leave the fence together (before: in three lumps)" ($steps.Count -eq 1) $d
  Check "E3 the fences answer within half a second meanwhile" ($r.worst -lt 500 -and $s.msg -lt 500 -and $s.hang -eq 0) $d
  PfQuit
  SpClean
}

if ($Part -eq 'N') {
  if (-not $N) { $N = 200 }
  $N = [int]$N
  Case "N: the +N mark of a 「桌面」 with more icons than cells"
  Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
  CloseWindows
  SpClean
  [G]::SystemParametersInfoW(0x25, 1, [NullString]::Value, 3) | Out-Null
  SpFiles 'spn' 1 $N $PfDesk
  PfStart
  Start-Sleep -Seconds 2
  $null = ClearFences
  Pf settings set featureTips false | Out-Null
  Start-Sleep -Seconds 2
  if ($Rec) { . C:\pf\kit\rec.ps1 }
  $wa = [Windows.Forms.Screen]::PrimaryScreen.WorkingArea
  $all = SpInFence 'inbox'
  $out0 = 0; foreach ($m in [regex]::Matches((SpLogFrom 0), 'past_the_edge=(\d+)')) { $out0 = [int]$m.Groups[1].Value }
  # The mark: a capsule 20 px high, 8 px inside the work area's bottom right corner.
  $mx = $wa.Right - 8 - 16; $my = $wa.Bottom - 8 - 10
  ParkMouse 800 700
  $mean1 = MeanRgb (Crop 'N-mark-before' ($wa.Right - 8 - 30) ($wa.Bottom - 8 - 19) 26 18)
  if ($Rec) { RecStart "N-$Rec" -X 800 -Y 450 -W 800 -H 450 -Fps 10; RecMark "桌面上有 $($N + 4) 个图标，屏幕只有 152 格" }
  [G]::MoveTo($mx, $my); Start-Sleep -Milliseconds 1800
  $tip = (@(ProcTops 'tooltips_class32' 'pecofence') | ForEach-Object { try { [Windows.Automation.AutomationElement]::FromHandle($_).Current.Name } catch { '?' } }) -join ' / '
  Shot "N-tip"
  $d1 = "icons in 「桌面」: $all; left out (log): $out0; the tip over the mark: [$tip]; colour at the mark: $($mean1 -join ',')"
  Check "N1 a 「桌面」 with icons that find no cell shows the +N mark, and its tip says how many (before: nothing told of them)" ($out0 -gt 0 -and $tip -match "\b$out0\b") $d1
  # A click: the icons go into a new fence, whose name box opens.
  $pos = SpLogLen
  if ($Rec) { RecMark '点一下右下角的 +N' }
  [G]::Click($mx, $my)
  $line = PfWaitLog 'icons without a cell on the desktop put into a new fence' 10
  $box = WaitWin 'PecoFence.Rename' 4
  Start-Sleep -Milliseconds 600
  if ($Rec) { Start-Sleep -Seconds 1; RecMark '新栅栏装下了放不下的图标' }
  [G]::Press(0x1B); Start-Sleep -Milliseconds 800
  $asked = -1; $under = -1; $moved = -1
  if ("$line" -match 'asked=(\d+) under=(\d+) moved=(\d+)') { $asked = [int]$Matches[1]; $under = [int]$Matches[2]; $moved = [int]$Matches[3] }
  $new = @(@(PfJson fence list) | Where-Object { $_ -and $_.id -and $_.kind -ne 'inbox' -and $_.title -ne 'Desktop' })
  $inNew = if ($new.Count -eq 1) { SpInFence $new[0].id } else { -1 }
  $inbox1 = SpInFence 'inbox'
  $t = SpLogFrom $pos
  $cut = $t.IndexOf('put into a new fence'); $after = if ($cut -ge 0) { $t.Substring($cut) } else { $t }
  $stillOut = [regex]::Matches($after, 'past_the_edge=').Count
  Shot "N-fence"
  $d2 = "asked $asked, under the new fence $under, moved $moved; fences besides 「桌面」: $($new.Count), icons in it: $inNew; icons in 「桌面」: $inbox1 of $all; name box opened: $($box -ne [IntPtr]::Zero); lines about icons past the edge after it: $stillOut"
  Check "N2 a click on the mark puts those icons into a new fence (with the icons it stands on), and its name box opens" ($asked -eq $out0 -and $moved -eq $asked + $under -and $inNew -eq $moved -and $inbox1 -eq $all - $moved -and $stillOut -eq 0 -and $box -ne [IntPtr]::Zero) $d2
  # One Ctrl+Z: everything is back.
  if ($new.Count -eq 1) { $w = (FenceGet $new[0].id).windowRect; [G]::Click($w.x + 60, $w.y + 14); Start-Sleep -Milliseconds 400 }
  $pos = SpLogLen
  if ($Rec) { RecMark '按 Ctrl+Z' }
  Chord 0x11 0x5A
  $undone = PfWaitLog 'fence for icons without a cell undone' 10
  Start-Sleep -Seconds 2
  if ($Rec) { RecStop }
  $left = @(@(PfJson fence list) | Where-Object { $_ -and $_.id -and $_.kind -ne 'inbox' -and $_.title -ne 'Desktop' }).Count
  $inbox2 = SpInFence 'inbox'
  $out2 = 0; foreach ($m in [regex]::Matches((SpLogFrom $pos), 'past_the_edge=(\d+)')) { $out2 = [int]$m.Groups[1].Value }
  Shot "N-undone"
  Check "N3 one Ctrl+Z takes the fence away and puts the icons back into 「桌面」, with the mark" ([bool]$undone -and $left -eq 0 -and $inbox2 -eq $all -and $out2 -eq $out0) "undone: $([bool]$undone); fences besides 「桌面」: $left; icons in 「桌面」: $inbox2 of $all; left out again: $out2 (before: $out0)"
  PfQuit
  SpClean
}

if ($Part -eq 'F') {
  if (-not $N) { $N = 500 }
  $N = [int]$N
  # --var Scale=150 on a 2400x1350 session at 150 %: the same fence in DIPs.
  $k = if ($Scale) { [double]$Scale / 100 } else { 1.0 }
  $rect = "20,20,$([int](1280 * $k)),$([int](760 * $k))"
  Case "F: a fence of $N icons keeps its motion after Delete, Ctrl+V and a drag to another place"
  CloseWindows
  SpClean
  [G]::SystemParametersInfoW(0x25, 1, [NullString]::Value, 3) | Out-Null
  $dir = "$PfRun\spf"
  if (Test-Path $dir) { Get-ChildItem -LiteralPath $dir -File | Remove-Item -Force -ErrorAction SilentlyContinue }
  New-Item -ItemType Directory -Force $dir | Out-Null
  SpFiles 'spf' 1 $N $dir
  PfStart
  Start-Sleep -Seconds 2
  $null = ClearFences
  Pf settings set featureTips false | Out-Null
  Pf fence create --portal $dir --rect $rect | Out-Null
  Start-Sleep -Seconds 4
  ParkMouse ([int](1450 * $k)) ([int](800 * $k))
  # The frames of the longest animation run the app logged from $pos on, and whether the
  # bound on icons that move at once dropped the motion.
  function SpRun($pos) {
    $t = SpLogFrom $pos
    $frames = 0; foreach ($m in [regex]::Matches($t, 'animation run[^\r\n]*? frames=(\d+)')) { if ([int]$m.Groups[1].Value -gt $frames) { $frames = [int]$m.Groups[1].Value } }
    return @{ frames = $frames; dropped = [regex]::Matches($t, 'take their places without the motion').Count }
  }
  # The second icon is deleted with the Delete key: the icons after it close the gap.
  $wp = (FenceGet 'spf').windowRect
  [G]::Click([int]($wp.x + 120 * $k), [int]($wp.y + 76 * $k)); Start-Sleep -Milliseconds 500
  ParkMouse ([int](1450 * $k)) ([int](800 * $k))
  if ($Rec) { . C:\pf\kit\rec.ps1; RecStart "F-$Rec" -X 10 -Y 10 -W 1300 -H 420 -Fps 30; Start-Sleep -Milliseconds 500; RecMark '选中第二个图标，按 Delete' }
  $pos = SpLogLen
  [G]::Press(0x2E)
  if ($Rec) { Start-Sleep -Milliseconds 120; RecMark '按键后 0.1 秒'; Start-Sleep -Milliseconds 100; RecMark '按键后 0.2 秒'; Start-Sleep -Milliseconds 400; RecMark '按键后 0.6 秒'; Start-Sleep -Milliseconds 600; RecStop }
  Start-Sleep -Seconds 4
  $a = SpRun $pos
  $afterDelete = SpInFence 'spf'
  # A file copied in another folder is pasted with Ctrl+V: it comes in near the top, the
  # others make room.
  $src = "$PfRun\spfsrc"; New-Item -ItemType Directory -Force $src | Out-Null
  [IO.File]::WriteAllText("$src\spf-0002a.zzq", 'x')
  SpClipCopy @("$src\spf-0002a.zzq")
  [G]::Click([int]($wp.x + 40 * $k), [int]($wp.y + 76 * $k)); Start-Sleep -Milliseconds 500
  ParkMouse ([int](1450 * $k)) ([int](800 * $k))
  $pos = SpLogLen
  [G]::KeyDown(0x11); Start-Sleep -Milliseconds 30; [G]::Press(0x56); Start-Sleep -Milliseconds 30; [G]::KeyUp(0x11)
  Start-Sleep -Seconds 4
  $b = SpRun $pos
  $inPortal = SpInFence 'spf'
  Remove-Item -LiteralPath $src -Recurse -ErrorAction SilentlyContinue
  # A fence in the user's own order: the first icon is dragged to the lower edge, the fence
  # scrolls under it for two seconds, and it is let go some 200 places on: every icon between
  # moves one place up.
  Pf fence delete 'spf' | Out-Null
  $have = SpFill 'SP 序' $rect 'spo' $N
  Start-Sleep -Seconds 3
  $wr = (FenceGet 'SP 序').windowRect
  $from = @([int]($wr.x + 120 * $k), [int]($wr.y + 76 * $k))
  $mid = [int]($wr.x + $wr.w / 2); $low = [int]($wr.y + $wr.h - 12 * $k)
  # First a short move in the first row: the icon is let go five places on, where it lands
  # under the pointer. No info tip comes while the pointer rests there (Windows' desktop
  # shows none after a drop); it comes after the pointer has moved.
  $pitch = $wr.w / [math]::Max(1, [int](FenceGet 'SP 序').fit.columns)
  $to4 = @([int]($wr.x + $pitch * 5.92), $from[1])
  [G]::MoveTo($from[0], $from[1]); Start-Sleep -Milliseconds 300
  MDown; Start-Sleep -Milliseconds 200
  Glide $from[0] $from[1] ($from[0] + 14) ($from[1] + 14) 3 30
  Glide ($from[0] + 14) ($from[1] + 14) $to4[0] $to4[1] 12 30
  Start-Sleep -Milliseconds 450
  MUp
  Start-Sleep -Milliseconds 1500
  $tipRest = @([W]::Tops('tooltips_class32')).Count
  Glide $to4[0] $to4[1] ($to4[0] + 5) ($to4[1] + 3) 2 30
  Start-Sleep -Milliseconds 1500
  $tipMoved = @([W]::Tops('tooltips_class32')).Count
  ParkMouse ([int](1450 * $k)) ([int](800 * $k)); Start-Sleep -Milliseconds 800
  [G]::MoveTo($from[0], $from[1]); Start-Sleep -Milliseconds 300
  MDown; Start-Sleep -Milliseconds 200
  Glide $from[0] $from[1] ($from[0] + 14) ($from[1] + 14) 3 30
  Glide ($from[0] + 14) ($from[1] + 14) $mid $low 12 35
  Start-Sleep -Milliseconds 2500
  Glide $mid $low ($mid - 10) ([int]($low - 78 * $k)) 6 30
  Start-Sleep -Milliseconds 500
  $pos = SpLogLen
  MUp
  Start-Sleep -Seconds 3
  $c = SpRun $pos
  Shot "F-$N"
  $d = "frames of the longest animation run: $($a.frames) after Delete, $($b.frames) after Ctrl+V, $($c.frames) after an icon was let go some 200 places on; motion dropped by the bound: $($a.dropped), $($b.dropped), $($c.dropped) times; icons in the folder fence $afterDelete after Delete and $inPortal after Ctrl+V, in the other fence ${have}; fence $($wr.w) x $($wr.h) px, scale $k"
  # A glide lasts 250 ms (167 ms after a drop): 8 frames at the box's 31 ms a frame. After the
  # drop the box draws its second frame late, so 3 are asked for there.
  Check "F1 Delete on an icon of a fence of $N icons: the others glide to close the gap (the bound on icons moving at once had dropped the motion)" ($afterDelete -eq $N - 1 -and $a.frames -ge 8 -and $a.dropped -eq 0) $d
  Check "F2 Ctrl+V of a file: the others glide to make room" ($inPortal -eq $N -and $b.frames -ge 8 -and $b.dropped -eq 0) $d
  Check "F4 an icon let go at another place with the pointer resting on it: no info tip until the pointer moves (it came 0.4 s after the release)" ($tipRest -eq 0 -and $tipMoved -ge 1) "tip windows on screen 1.5 s after the release: $tipRest; 1.5 s after a move of 5 px: $tipMoved"
  Check "F3 an icon dragged to another place: the others glide" ($have -eq $N -and $c.frames -ge 3 -and $c.dropped -eq 0) $d
  PfQuit
  if (Test-Path $dir) { Get-ChildItem -LiteralPath $dir -File | Remove-Item -Force -ErrorAction SilentlyContinue }
  SpClean
}
if ($Part -eq 'W') {
  if (-not $Slow) { $Slow = 3000 }
  $Slow = [int]$Slow
  Case "W: the start of PecoFence does not wait for a watchdog start that takes $Slow ms"
  CloseWindows
  SpClean
  $env:PECOFENCE_TEST_SLOW_WATCHDOG_MS = "$Slow"
  PfStart
  Remove-Item Env:\PECOFENCE_TEST_SLOW_WATCHDOG_MS
  Start-Sleep -Milliseconds ($Slow + 3000)
  $t = SpLogFrom 0
  $done = if ($t -match 'startup done ms=(\d+)') { [int]$Matches[1] } else { -1 }
  $iw = $t.IndexOf('watchdog started')
  $m = [regex]::Match($t, 'desktop icons hidden \(0x7402\)|desktop icons hidden under our marker')
  $ih = if ($m.Success) { $m.Index } else { -1 }
  $waited = [regex]::Matches($t, 'the icons wait for it').Count
  $vis = [W]::IconsVisible()
  $d = "startup done after $done ms; in the log the watchdog's start stands at $iw and the hiding of the Windows icons at $ih; the icons waited $waited times for the watchdog; Windows icons visible in the end: $vis"
  Check "W1 the start is done within 2 s (the watchdog's start ran on the thread that owns the windows: fences on screen, no answer for $Slow ms)" ($done -ge 0 -and $done -lt 2000) $d
  Check "W2 the Windows desktop icons are hidden only after the watchdog has started, and are hidden in the end" ($iw -ge 0 -and $ih -gt $iw -and -not $vis) $d
  PfQuit
  SpClean
}
if ($Part -eq 'M') {
  if (-not $Slow) { $Slow = 1500 }
  $Slow = [int]$Slow
  Case "M: the fences answer while the write of the Windows icons' marker takes $Slow ms"
  CloseWindows
  SpClean
  $env:PECOFENCE_TEST_SLOW_MARKER_MS = "$Slow"
  # The record of the notices (a first start writes it before its fences show) takes as long.
  $env:PECOFENCE_TEST_SLOW_NOTICES_MS = "$Slow"
  PfStart
  Remove-Item Env:\PECOFENCE_TEST_SLOW_MARKER_MS
  Remove-Item Env:\PECOFENCE_TEST_SLOW_NOTICES_MS
  Start-Sleep -Milliseconds ($Slow + 3000)
  $t = SpLogFrom 0
  $stalls = @([regex]::Matches($t, 'UI thread responding again ms=(\d+)') | ForEach-Object { [int]$_.Groups[1].Value })
  $longest = 0.0; foreach ($x in [regex]::Matches($t, 'slow message ms=([\d.]+)')) { $v = [double]$x.Groups[1].Value; if ($v -gt $longest) { $longest = $v } }
  $iWait = $t.IndexOf('desktop icons hide waits: its marker is not written yet')
  $iWritten = $t.IndexOf('desktop icons marker written on its own thread')
  $took = if ($t -match 'desktop icons marker written on its own thread ms=(\d+)') { [int]$Matches[1] } else { -1 }
  $m = [regex]::Match($t, 'desktop icons hidden \(0x7402\)|desktop icons hidden under our marker')
  $ih = if ($m.Success) { $m.Index } else { -1 }
  $vis = [W]::IconsVisible()
  $d = "the UI thread's longest message: $([int]$longest) ms; records of a UI thread that did not answer: $($stalls.Count) ($($stalls -join ', ') ms); in the log the hide's wait stands at $iWait, the marker's write at $iWritten ($took ms) and the hiding of the Windows icons at $ih; Windows icons visible in the end: $vis"
  Log "M | $d"
  $done = if ($t -match 'startup done ms=(\d+)') { [int]$Matches[1] } else { -1 }
  $noticeMs = if ($t -match 'notice state saved on its own thread ms=(\d+)') { [int]$Matches[1] } else { -1 }
  $nf = Join-Path (Split-Path ((TJson paths).config)) 'notices.json'
  $n = "startup done after $done ms; the notices' record written on its own thread in $noticeMs ms; notices.json is there: $(Test-Path -LiteralPath $nf)"
  Log "M notices | $n"
  Check "M0 a first start does not wait for the write of the notices' record (it ran on the UI thread before the fences showed)" ($done -ge 0 -and $done -lt 1000 -and $noticeMs -ge $Slow -and (Test-Path -LiteralPath $nf)) $n
  Check "M1 the write of the marker does not keep the UI thread (it ran on it: fences on screen, no answer for $Slow ms)" ($stalls.Count -eq 0 -and $longest -lt 300) $d
  Check 'M2 the Windows desktop icons are hidden when the marker is written, and are hidden in the end' ($iWait -ge 0 -and $iWritten -gt $iWait -and $ih -gt $iWritten -and $took -ge $Slow -and -not $vis) $d
  # The hide was asked and only waits for its marker: the log says that, and keeps its warning for a desktop
  # that is not ready (the warning came here too, and start-before-shell takes it for such a desktop).
  $way = [regex]::Matches($t, 'desktop icons hide is on its way').Count; $warned = [regex]::Matches($t, 'desktop icons not hidden yet').Count
  Check 'M2b a hide that only waits for its marker says so, without the warning of a desktop that is not ready' ($way -ge 1 -and $warned -eq 0) "lines 'hide is on its way': $way; warnings 'not hidden yet': $warned"
  # The icons shown again: the marker's removal takes $Slow ms as well.
  $marker = Join-Path $env:LOCALAPPDATA "PecoFence\icons-hidden.$PfInst.marker"
  $had = Test-Path -LiteralPath $marker
  $pos = (Get-Item (PfLogPath)).Length
  Pf settings set hideRealIcons false | Out-Null
  $sw = [Diagnostics.Stopwatch]::StartNew()
  while ($sw.ElapsedMilliseconds -lt 5000 -and -not [W]::IconsVisible()) { Start-Sleep -Milliseconds 50 }
  $shownMs = $sw.ElapsedMilliseconds
  Start-Sleep -Milliseconds ($Slow + 1500)
  $t = SpLogFrom $pos
  $stalls = @([regex]::Matches($t, 'UI thread responding again ms=(\d+)') | ForEach-Object { [int]$_.Groups[1].Value })
  $longest = 0.0; foreach ($x in [regex]::Matches($t, 'slow message ms=([\d.]+)')) { $v = [double]$x.Groups[1].Value; if ($v -gt $longest) { $longest = $v } }
  $took = if ($t -match 'desktop icons marker removed on its own thread ms=(\d+)') { [int]$Matches[1] } else { -1 }
  $left = Test-Path -LiteralPath $marker
  $d = "the marker was there while the icons were hidden: $had; Windows icons visible $shownMs ms after the setting; the UI thread's longest message: $([int]$longest) ms; records of a UI thread that did not answer: $($stalls.Count) ($($stalls -join ', ') ms); the removal took $took ms; the marker is there afterwards: $left"
  Log "M shown again | $d"
  Check "M3 the icons shown again: the removal of the marker does not keep the UI thread (it ran on it), and the marker is gone" ($had -and $stalls.Count -eq 0 -and $longest -lt 300 -and $took -ge $Slow -and -not $left -and [W]::IconsVisible()) $d
  # Hidden again, then the end of the session: it is answered without the removal, and the watchdog removes the
  # marker the process left when it finds the icons shown.
  Pf settings set hideRealIcons true | Out-Null
  $sw = [Diagnostics.Stopwatch]::StartNew()
  while ($sw.ElapsedMilliseconds -lt ($Slow + 5000) -and [W]::IconsVisible()) { Start-Sleep -Milliseconds 100 }
  $hiddenAgain = -not [W]::IconsVisible()
  Start-Sleep -Milliseconds 500
  $h = [G]::FindWindowW('PecoFence.Control', [NullString]::Value)
  $r = [IntPtr]::Zero
  $sw = [Diagnostics.Stopwatch]::StartNew()
  [G]::SendMessageTimeoutW($h, 0x11, [IntPtr]0, [IntPtr]1, 2, 8000, [ref]$r) | Out-Null
  [G]::SendMessageTimeoutW($h, 0x16, [IntPtr]1, [IntPtr]1, 2, 8000, [ref]$r) | Out-Null
  $endMs = $sw.ElapsedMilliseconds
  for ($i = 0; $i -lt 50 -and (Get-Process pecofence -ErrorAction SilentlyContinue); $i++) { Start-Sleep -Milliseconds 100 }
  $goneMs = $sw.ElapsedMilliseconds
  $vis = [W]::IconsVisible()
  Start-Sleep -Seconds 3
  $left = Test-Path -LiteralPath $marker
  $d = "hidden again before the end: $hiddenAgain; the end of the session answered after $endMs ms, the process gone after $goneMs ms; Windows icons visible then: $vis; the marker is there 3 s later: $left"
  Log "M session end | $d"
  Check "M4 the end of the session does not wait for the marker's removal (it waited $Slow ms on the UI thread), the icons show again and the marker is gone 3 s later" ($hiddenAgain -and $endMs -lt 1000 -and $vis -and -not $left) $d
  PfQuit
  SpClean
}
if ($Part -eq 'U') {
  if (-not $Slow) { $Slow = 1500 }
  $Slow = [int]$Slow
  Add-Type @'
using System; using System.Runtime.InteropServices;
public static class SpTold {
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr SendMessageTimeoutW(IntPtr h, uint m, IntPtr w, string l, uint f, uint t, out IntPtr r);
  [DllImport("shell32.dll")] static extern void SHGetSetSettings(byte[] s, uint mask, bool set);
  // Explorer's 文件扩展名, read and set as Explorer's folder options do (SSF_SHOWEXTENSIONS), and every program told.
  public static bool Shown() { var s = new byte[64]; SHGetSetSettings(s, 2, false); return (s[0] & 2) != 0; }
  public static void Show(bool on) {
    var s = new byte[64]; SHGetSetSettings(s, 2, false);
    s[0] = on ? (byte)(s[0] | 2) : (byte)(s[0] & ~2);
    SHGetSetSettings(s, 2, true);
    IntPtr r; SendMessageTimeoutW((IntPtr)0xffff, 0x1A, IntPtr.Zero, "ShellState", 2, 3000, out r);
  }
}
'@
  $shownWas = [SpTold]::Shown()
  [SpTold]::Show($false)
  CloseWindows
  SpClean
  $file = Join-Path $PfDesk 'spu-name.txt'; Set-Content -LiteralPath $file -Value 'x' -Encoding ASCII
  Start-Sleep -Seconds 2
  Case "U: the first one-minute tick while the shell's listing of the icons' names takes $Slow ms"
  $env:PECOFENCE_TEST_SLOW_NAMES_MS = "$Slow"
  PfStart -Script @('sleep 9000', 'housekeeping', 'sleep 3600000')
  Remove-Item Env:\PECOFENCE_TEST_SLOW_NAMES_MS
  Pf settings set featureTips false | Out-Null
  $null = PfWaitLog 'names were listed: the changed ones are taken' ([int](14 + $Slow / 1000))
  Start-Sleep -Milliseconds 500
  $t = SpLogFrom 0
  $stalls = @([regex]::Matches($t, 'UI thread responding again ms=(\d+)') | ForEach-Object { [int]$_.Groups[1].Value })
  $tick = if ($t -match '(?s)>> housekeeping.*?slow command ms=([\d.]+) command="?TestScript') { [double]$Matches[1] } else { 0 }
  $longest = 0.0; foreach ($x in [regex]::Matches(($t -replace '(?s)^.*?>> housekeeping', ''), 'slow message ms=([\d.]+)')) { $v = [double]$x.Groups[1].Value; if ($v -gt $longest) { $longest = $v } }
  $listMs = if ($t -match 'names were listed: the changed ones are taken[^\r\n]*? ms=(\d+)') { [int]$Matches[1] } else { -1 }
  $d = "the UI thread's longest message from the tick on: $([int]$longest) ms (the tick's own command: $([int]$tick) ms); records of a UI thread that did not answer: $($stalls.Count) ($($stalls -join ', ') ms); the listing took $listMs ms on its thread"
  Log "U names | $d"
  Check "U1 the first one-minute tick does not wait for the shell's listing of the icons' names (it ran on the UI thread: no answer for $Slow ms)" ($stalls.Count -eq 0 -and $longest -lt 300 -and $listMs -ge $Slow) $d
  # Explorer's 文件扩展名 switched while PecoFence runs: the names follow when the listing is back.
  $name0 = "$(@(PfJson item list) | Where-Object { $_.fileName -eq 'spu-name.txt' } | ForEach-Object { $_.name } | Select-Object -First 1)"
  $pos = SpLogLen
  [SpTold]::Show($true)
  $sw = [Diagnostics.Stopwatch]::StartNew(); $name1 = $name0
  while ($sw.ElapsedMilliseconds -lt $Slow + 6000 -and $name1 -eq $name0) { Start-Sleep -Milliseconds 150; $name1 = "$(@(PfJson item list) | Where-Object { $_.fileName -eq 'spu-name.txt' } | ForEach-Object { $_.name } | Select-Object -First 1)" }
  $after = $sw.ElapsedMilliseconds
  Start-Sleep -Milliseconds 500
  $t = SpLogFrom $pos
  $stalls = @([regex]::Matches($t, 'UI thread responding again ms=(\d+)') | ForEach-Object { [int]$_.Groups[1].Value })
  $longest = 0.0; foreach ($x in [regex]::Matches($t, 'slow message ms=([\d.]+)')) { $v = [double]$x.Groups[1].Value; if ($v -gt $longest) { $longest = $v } }
  $d = "the name was '$name0' and is '$name1' $after ms after the switch; the UI thread's longest message meanwhile: $([int]$longest) ms; records of a UI thread that did not answer: $($stalls.Count)"
  Log "U switch | $d"
  Check "U2 with 文件扩展名 switched on, the icon's name gets its extension when the listing is back, and the fences answer meanwhile" ($name0 -eq 'spu-name' -and $name1 -eq 'spu-name.txt' -and $after -ge $Slow - 200 -and $stalls.Count -eq 0 -and $longest -lt 300) $d
  PfQuit
  [SpTold]::Show($shownWas)
  Remove-Item -LiteralPath $file -Force -ErrorAction SilentlyContinue
  SpClean
}
[Anim]::Set($SpAnimWas)
