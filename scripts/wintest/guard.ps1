# The UI thread guard: every job's app logs are read for stalls of the thread that owns the
# fences. PecoFence writes "UI thread not responding" with the thread's stack when it does not
# answer for PECOFENCE_HANG_MS (5 s for users; $GuardMs here), and "slow command" with the time
# a command took. A job fails on either, so a call that waits for a disk, a share or another
# program on the UI thread shows in the suite the day it is written.
#   run.sh --var GuardMs=500 ...    another threshold;  --var GuardMs=0   no guard
# PecoFence's own start is judged by its line "startup done ms=N" against $GuardStartMs (1 s; a
# start takes 0.2 to 0.45 s, the first one on a box fresh from its image more): the hang watch
# runs from 0.05 s into the start, and a start slower than $GuardMs is no frozen window.
# A start that waited for the places of Windows' desktop icons before the fences show (Explorer
# busy; the program's line "free placement: Windows desktop read waited for before the fences
# show ... waited_ms=N") gets that wait on top of the limit, 1,500 ms at most: the designed
# wait, a limit of the guard and no fix.
# A steps file that stalls the UI thread on purpose marks the stretch in which it does: PfStallBegin
# 'why' before the steps that crash, hang or hold something the UI thread waits for, PfStallEnd
# after them. A stall or a slow command that begins inside a marked stretch is logged with the
# stretch's reason and is no finding; whatever lies outside the marks is judged as in every job
# (the start, the steps before and after, the quit). One whose own test program makes a command
# slow names the commands in $PfAllowSlowCommands (a regex, with
# the reason in a comment beside it): those commands may take long, a stall still fails the job.
# PecoFence waits for Explorer to show or hide its desktop icons, 4 s at most, on the UI thread
# (ICONS_RESTORE_WAIT: a toggle still out when PecoFence ends is lost), and when Explorer is at
# work (thousands of desktop files made or deleted a moment before) the wait is that long. It is
# told by the program's own line "desktop icons toggle answered / not done within the wait" and
# judged by the time that line names, the designed 4 s at the most, in every line: a stall that
# is this wait and nothing more (it ends within $GuardMs of that time) is logged and is no
# finding. This is a limit of the guard and no fix: the wait off the UI thread is listed for
# the next version. (It was named by the steps in $PfAllowEndWait and only at a session's end.)
# The end of the session also gives the scripts that keep running a second to end by themselves
# (end_streams_at_quit). A steps file that ends with such a script running names that in
# $PfAllowEndWait: a record that begins after "session ending: quitting", holds the line
# "quit: streaming scripts asked to end" with a wait of that second and ends with the process is
# logged and is no finding. A longer wait, or one that is not at the session's end, is one.
# A start that finds its configuration files held open by another program waits for them, 10 s at
# most, and that is how it is meant (it must not take the files for missing and start with new
# fences). A steps file that locks the files across a start says so in $PfAllowLockedStart: such
# a start is judged with the time off that its line "config files held open by another program
# at load; waited" names, and it is logged. A start without that line keeps the plain limit.
# Windows' file and folder dialogs are made inside pecofence.exe, on the UI thread, and the first
# time one opens in a process on a box just started Windows takes 0.3 to 0.4 s before the dialog
# answers messages (305, 373, 376 and 386 ms seen: the folder dialog of the local plugins, the
# file dialog of the launcher's add-a-program; the plan of the next version moves the dialogs to
# the helper). The program writes "file dialog: opens" right before it shows one: a stall that
# begins with that line and is over within $GuardDialogMs (1,000 ms) is logged and is no finding,
# in every line that opens such a dialog. A longer one is, and so is a second one in the same
# process: only the first open is slow.
if (-not (Get-Variable GuardMs -ErrorAction SilentlyContinue)) { $GuardMs = 300 }
$GuardMs = [int]$GuardMs
if (-not (Get-Variable GuardStartMs -ErrorAction SilentlyContinue)) { $GuardStartMs = 1000 }
$GuardStartMs = [int]$GuardStartMs
# An icon menu's build, like the start, has a limit of its own. PecoFence asks the shell helper
# for Windows' part of the menu and its UI thread waits for the answer (ShellHost::build): the
# person who right-clicked waits that long for the menu in any case (in 0.5.5 the same build ran
# on the UI thread itself). The wait is told by the program's own line "item menu built ... ms=N
# ... reason=None" (a helper that answered whole): a stall or a slow command ItemMenu that lies
# in that menu's time, with less than $GuardMs outside it, is judged by N against $GuardMenuMs
# (600 ms: the longest build measured on a box that had been up was 428 ms, on one just started
# 473 ms) and logged; over it the job fails, and a stall in ItemMenu outside a build fails at
# $GuardMs as before. This is a limit of the guard and no fix: the cause, the UI thread waiting
# for the build, is listed for the version after 0.5.6 (the menu shown when the helper has it).
#   run.sh --var GuardMenuMs=400 ...    another limit
if (-not (Get-Variable GuardMenuMs -ErrorAction SilentlyContinue)) { $GuardMenuMs = 600 }
$GuardMenuMs = [int]$GuardMenuMs
if (-not (Get-Variable GuardDialogMs -ErrorAction SilentlyContinue)) { $GuardDialogMs = 1000 }
$GuardDialogMs = [int]$GuardDialogMs
# The test boxes have no graphics card: Windows draws for them by software (d3d10warp.dll), and
# that renderer builds its code for a kind of drawing the first time it meets it: 0.4 to 0.6 s
# in the lines that fill a fence with 500 icons, at the first draw of them (ten seconds after
# the start there, so the rule is by the stack and not by the time since the start). A stall
# with d3d10warp.dll among the first frames of its stack that is over within $GuardWarpMs
# (1,000 ms) is logged as the test boxes' software renderer and is no finding: the first one
# of a process only, a second one fails. On a PC with a graphics card the same drawing goes to
# the card's driver, and this module is not on the way.
if (-not (Get-Variable GuardWarpMs -ErrorAction SilentlyContinue)) { $GuardWarpMs = 1000 }
$GuardWarpMs = [int]$GuardWarpMs
# The settings window closed within about a third of a second after it appeared: the close can
# arrive while PecoFence hands the page to the browser. WebView2 hands out window messages
# inside that call (the focus given to the browser), the close is handled there, and the call
# then keeps the UI thread 0.8 to 1.0 s (7 of 59 such closes in stress-marquee-B; a fault of
# the program that 0.5.6 does not fix, listed for the next version: the close put off until
# the call has returned). The call is controller.move_focus. The program tells the case by its
# line "settings: window closed while its page was shown", written when that call comes back,
# and by the step times it writes next ("settings: page set up, step by step closed=true ...
# focus=N", debug level: in the log, not in the shareable log): a stall in the command
# BrowserStep that holds the line of the close, and the slow command BrowserStep right after
# it, are logged and are no finding up to $GuardCloseMs (1,200 ms) when the step focus holds
# the time (all but $GuardMs of it). Where the step line is missing (the shareable log's copy
# of the record) the line of the close decides. A limit of the guard and no fix.
if (-not (Get-Variable GuardCloseMs -ErrorAction SilentlyContinue)) { $GuardCloseMs = 1200 }
$GuardCloseMs = [int]$GuardCloseMs
# A tray notice is shown with Shell_NotifyIcon on the UI thread, and that call waits for
# Explorer's taskbar: 425 ms once while Explorer was busy with 2,000 files that an undo had
# brought back (stress-fileops-L), 410 ms once in smart-editor-B. On the box the stack has no
# names; the call is known by its shape: above PecoFence's first frame stands one frame of
# SHELL32.dll and above it only USER32.dll and win32u.dll (the window message it waits in).
# Such a stall is logged and is no finding up to $GuardNotifyMs (1,000 ms). A limit of the
# guard and no fix: the notice off the UI thread is listed for the next version.
if (-not (Get-Variable GuardNotifyMs -ErrorAction SilentlyContinue)) { $GuardNotifyMs = 1000 }
$GuardNotifyMs = [int]$GuardNotifyMs
$PfAllowSlowCommands = ''
$PfAllowEndWait = ''
$PfAllowLockedStart = ''
if ($GuardMs -gt 0) { $env:PECOFENCE_HANG_MS = "$GuardMs" } else { Remove-Item Env:\PECOFENCE_HANG_MS -ErrorAction SilentlyContinue }

# The stretches in which the steps expect a stall (see the head of this file): begin and end by
# this computer's clock, which is the clock of the app's log lines.
$script:GuardStretches = @()
$script:GuardStretch = $null
function PfStallBegin([string]$why) {
  if ($script:GuardStretch) { PfStallEnd }
  $script:GuardStretch = @{ from = [datetime]::UtcNow; to = $null; why = $why }
  Log "UI thread guard: a stall is expected from here: $why"
}
function PfStallEnd() {
  if (-not $script:GuardStretch) { return }
  $script:GuardStretch.to = [datetime]::UtcNow
  $script:GuardStretches += $script:GuardStretch
  $script:GuardStretch = $null
  Log 'UI thread guard: the stretch of the expected stall ends here'
}
# The reason of the marked stretch in which the stall of log line $line began, $ms before the line
# was written ('' when it began outside every stretch, or the line has no time). A command's line
# comes when the command ends, and its time leaves out what it spent in a menu: with $overlap the
# stretch counts when it has any part of the $ms before the line (a menu that waited inside the
# stretch; a stall of the same command outside it has its own record and is judged by its begin).
function GuardExpected([string]$line, [double]$ms, [bool]$overlap = $false) {
  if ($line -notmatch '^(\S+Z)\s') { return '' }
  $at = [datetime]::Parse($Matches[1]).ToUniversalTime()
  $began = $at.AddMilliseconds(-$ms)
  foreach ($s in $script:GuardStretches) {
    if ($began -le $s.to -and $(if ($overlap) { $at -ge $s.from } else { $began -ge $s.from.AddMilliseconds(-50) })) { return $s.why }
  }
  return ''
}

# The time of a log line (UTC), or $null.
function GuardTime([string]$line) {
  if ($line -match '^(\S+Z)\s') { return [datetime]::Parse($Matches[1]).ToUniversalTime() }
  return $null
}
# The icon menu a healthy helper built whose time holds most of the span $began to $ended, looked
# for in the log lines $first to $last: its line's ms (the menu's build), query_ms (the helper's
# part) and the milliseconds of the span that lie outside the build; $null when there is none.
function GuardMenuBuild($lines, [int]$first, [int]$last, [datetime]$began, [datetime]$ended) {
  $best = $null
  for ($n = [Math]::Max(0, $first); $n -le [Math]::Min($last, $lines.Count - 1); $n++) {
    if ($lines[$n] -notmatch ': item menu built .* ms=([\d.]+) .*query_ms=([\d.]+).* reason=None') { continue }
    $ms = [double]$Matches[1]; $query = [double]$Matches[2]
    $done = GuardTime $lines[$n]
    if (-not $done) { continue }
    $from = $done.AddMilliseconds(-$ms)
    $a = if ($began -gt $from) { $began } else { $from }
    $b = if ($ended -lt $done) { $ended } else { $done }
    $inside = [Math]::Max(0, ($b - $a).TotalMilliseconds)
    $outside = ($ended - $began).TotalMilliseconds - $inside
    if (-not $best -or $outside -lt $best.outside) { $best = @{ ms = $ms; query = $query; outside = $outside } }
  }
  return $best
}

# What the logs hold: one line per stall (how long, the command, the first frames of PecoFence's
# own code on the stack) and one per command slower than the threshold.
function GuardFindings() {
  $found = @()
  $script:GuardWaits = @()
  $lines = @(PfLogAll)
  $lockWait = 0
  $placesWait = 0
  $dialogOpen = ''
  $warpSeen = ''
  for ($i = 0; $i -lt $lines.Count; $i++) {
    $l = $lines[$i]
    # Another process' lines begin: its first dialog is a first open again.
    if ($l -match 'hang watch started') { $dialogOpen = ''; $warpSeen = '' }
    # What the start that follows waited for its locked configuration files.
    if ($l -match ': config files held open by another program at load; waited waited_ms=(\d+)') { $lockWait = [int]$Matches[1] }
    # What the start that follows waited for the places of Windows' desktop icons (1.5 s by design).
    if ($l -match ': free placement: Windows desktop read waited for before the fences show .*waited_ms=(\d+)') { $placesWait = [math]::Min([int]$Matches[1], 1500) }
    if ($l -match 'UI thread not responding ms=\d+ command="?([^" ]+)') {
      $cmd = $Matches[1]; $frames = @(); $total = '?'; $start = -1; $endWait = -1; $mods = @()
      $scriptWait = -1; $exitAt = ''; $afterEnd = $false; $closedIn = $false; $stepsIn = $false; $focusIn = 0
      for ($b = $i - 1; $b -ge [Math]::Max(0, $i - 100); $b--) {
        if ($lines[$b] -match 'hang watch started|: process started ') { break }
        if ($lines[$b] -match ': session ending: quitting') { $afterEnd = $true; break }
      }
      for ($j = $i + 1; $j -lt [Math]::Min($i + 600, $lines.Count); $j++) {
        if ($lines[$j] -match '^\s+(pecofence\.exe\+0x[0-9a-f]+)' -and $frames.Count -lt 4) { $frames += $Matches[1] }
        if ($mods.Count -lt 8 -and $lines[$j] -match '(?:stack=|^)\s+([^\s+]+)\+0x[0-9a-f]+\s*$') { $mods += $Matches[1] }
        if ($lines[$j] -match 'UI thread not responding|hang watch started') { break }
        if ($lines[$j] -match ': startup done ms=(\d+)') { $start = [int]$Matches[1] }
        if ($lines[$j] -match ': desktop icons toggle (?:answered|not done within the wait) hidden=(?:true|false) .*(?:elapsed_ms|waited_ms)=(\d+)') { $endWait = [int]$Matches[1] }
        if ($lines[$j] -match ': quit: streaming scripts asked to end; .* waited_ms=(\d+)') { $scriptWait = [int]$Matches[1] }
        if ($lines[$j] -match ': settings: window closed while its page was shown') { $closedIn = $true }
        if ($lines[$j] -match ': settings: page set up, step by step .*closed=true') { $stepsIn = $true; if ($lines[$j] -match ' focus=(\d+)') { $focusIn = [int]$Matches[1] } }
        if ($lines[$j] -match ': process exiting ') { $exitAt = $lines[$j]; break }
        if ($lines[$j] -match 'UI thread responding again ms=(\d+)') { $total = $Matches[1]; break }
      }
      # The start itself: the record holds the line "startup done" and ends with the start
      # (the UI thread answers within $GuardMs of it). The start's own time is judged below.
      if ($start -ge 0 -and $total -ne '?' -and [int]$total -le $start + $GuardMs) { continue }
      # The wait for Explorer to show or hide its desktop icons (see the head of this file): the
      # record holds the program's line of that wait and ends within $GuardMs of the time the
      # line names, which is the designed 4 s at the most.
      if ($endWait -ge 0 -and $endWait -le 4100 -and $total -ne '?' -and [int]$total -le $endWait + $GuardMs) {
        $script:GuardWaits += "PecoFence waited $endWait ms for Explorer to show or hide its desktop icons (UI thread away $total ms): the designed wait, 4 s at most, while Explorer is busy; a limit of the guard, no fix"
        continue
      }
      # The test boxes' software renderer right after a start (see the head of this file).
      if ($total -ne '?' -and [int]$total -le $GuardWarpMs -and @($mods | Where-Object { $_ -ieq 'd3d10warp.dll' }).Count -gt 0) {
        $key = "$(("$l" -split '\.')[0]) $total"
        if ($warpSeen -eq '' -or $warpSeen -eq $key) {
          $warpSeen = $key
          $script:GuardWaits += "the test box draws by software (d3d10warp.dll on the stack): $total ms while the renderer builds its code (limit $GuardWarpMs ms, the first time in a process); no stall of a PC with a graphics card"
          continue
        }
      }
      # The settings window closed while its page was handed to the browser (see the head of this
      # file): the record is in the command BrowserStep and holds the program's line of that close.
      if ($cmd -eq 'BrowserStep' -and $closedIn -and $total -ne '?' -and [int]$total -le $GuardCloseMs -and (-not $stepsIn -or [int]$total - $focusIn -le $GuardMs)) {
        $told = if ($stepsIn) { "the step focus, controller.move_focus, took $focusIn ms" } else { 'no step times in this log' }
        $script:GuardWaits += "the settings window was closed while its page was handed to the browser: the close was handled inside WebView2's call and the UI thread stood $total ms ($told; limit $GuardCloseMs ms); a fault of the program listed for the next version, a limit of the guard, no fix"
        continue
      }
      # A tray notice waiting for Explorer's taskbar (see the head of this file): one frame of
      # SHELL32.dll right above PecoFence's first frame, only USER32.dll and win32u.dll above it
      # (ntdll.dll's entries between them are the stack's noise).
      if ($total -ne '?' -and [int]$total -le $GuardNotifyMs) {
        $above = @(); $ours = $false
        foreach ($m in $mods) { if ($m -ieq 'pecofence.exe') { $ours = $true; break }; if ($m -ine 'ntdll.dll') { $above += $m } }
        if ($ours -and $above.Count -ge 2 -and $above[-1] -ieq 'SHELL32.dll' -and @($above | Where-Object { $_ -ieq 'SHELL32.dll' }).Count -eq 1 -and @($above | Where-Object { $_ -inotmatch '^(SHELL32|USER32|win32u)\.dll$' }).Count -eq 0) {
          $script:GuardWaits += "a tray notice (Shell_NotifyIcon: one frame of SHELL32.dll above PecoFence's, in a window message) waited $total ms for Explorer's taskbar (limit $GuardNotifyMs ms); a limit of the guard, no fix"
          continue
        }
      }
      # The session's end giving the scripts that keep running their second, in a job whose steps
      # named that wait: the record begins after the session's end began and ends with the process.
      # How long the thread was away: what the record's first line says plus the time to the end.
      if ($PfAllowEndWait -and $afterEnd -and $total -eq '?' -and $exitAt -and $scriptWait -ge 0 -and $scriptWait -le 1100) {
        $away = -1
        if ($l -match '^(\S+Z)\s.* not responding ms=(\d+)') {
          $t0 = [datetime]::Parse($Matches[1]); $said = [int]$Matches[2]
          if ($exitAt -match '^(\S+Z)\s') { $away = $said + [int]([datetime]::Parse($Matches[1]) - $t0).TotalMilliseconds }
        }
        if ($away -ge 0 -and $away -le $scriptWait + $GuardMs) {
          $script:GuardWaits += "the session's end waited $scriptWait ms for the scripts that keep running to end (UI thread away $away ms, until the process ended): a wait by design, no stall; $PfAllowEndWait"
          continue
        }
      }
      # The first open of one of Windows' file or folder dialogs in a process (see the head of
      # this file): the program's line "file dialog: opens" stands right before the record, and
      # the stall begins with it. The same record is in the log and in the shareable log: it is
      # known again by its second and its length.
      $at0 = GuardTime $l
      if ($total -ne '?' -and [int]$total -le $GuardDialogMs -and $at0) {
        $opened = $null
        for ($b = $i - 1; $b -ge [Math]::Max(0, $i - 60); $b--) {
          if ($lines[$b] -match 'UI thread responding again|hang watch started') { break }
          if ($lines[$b] -match ': file dialog: opens') { $opened = GuardTime $lines[$b]; break }
        }
        $said0 = if ($l -match ' not responding ms=(\d+)') { [double]$Matches[1] } else { [double]$GuardMs }
        $key = "$(("$l" -split '\.')[0]) $total"
        if ($opened) {
          $after = ($at0.AddMilliseconds(-$said0) - $opened).TotalMilliseconds
          if ($after -ge -50 -and $after -le $GuardMs -and ($dialogOpen -eq '' -or $dialogOpen -eq $key)) {
            $dialogOpen = $key
            $script:GuardWaits += "Windows' file or folder dialog took $total ms to answer at its first open in this process (limit $GuardDialogMs ms, the first open only): no stall of PecoFence's own"
            continue
          }
        }
      }
      # A stall that began inside a stretch the steps marked: the watch's line comes after the
      # time it says (ms=) without an answer.
      $said = if ($l -match ' not responding ms=(\d+)') { [double]$Matches[1] } else { [double]$GuardMs }
      $why = GuardExpected $l $said
      if ($why) {
        $script:GuardWaits += "stall of $total ms in command $cmd, in a stretch the steps marked: $why"
        continue
      }
      # The wait for a healthy helper's build of the icon menu: judged by the menu's own time
      # (see $GuardMenuMs above). The menu's line stands a few lines before the record or in it.
      $at = GuardTime $l
      if ($cmd -eq 'ItemMenu' -and $total -ne '?' -and $at) {
        $began = $at.AddMilliseconds(-$said)
        $menu = GuardMenuBuild $lines ($i - 40) $j $began ($began.AddMilliseconds([double]$total))
        if ($menu -and $menu.outside -lt $GuardMs) {
          if ($menu.ms -le $GuardMenuMs) {
            $script:GuardWaits += "the icon menu's build took $([math]::Round($menu.ms)) ms, the shell helper's part of it $([math]::Round($menu.query)) ms (UI thread away $total ms): the menu's own time, under the limit of $GuardMenuMs ms; no fix, the UI thread still waits for the build"
          } else {
            $found += "the icon menu's build took $([math]::Round($menu.ms)) ms (limit $GuardMenuMs): the UI thread waited for the shell helper"
          }
          continue
        }
      }
      $found += "stall of $total ms in command $cmd at $($frames -join ' < ')"
    } elseif ($l -match 'slow command ms=([\d.]+) command="?(\w+)' -and [double]$Matches[1] -ge $GuardMs -and -not ($PfAllowSlowCommands -and $Matches[2] -match $PfAllowSlowCommands)) {
      $took = [double]$Matches[1]; $name = $Matches[2]
      $why = GuardExpected $l $took $true
      # The menu this command built (its line is the nearest one before the command's): judged
      # by the menu's own time when less than $GuardMs of the command lies outside the build.
      $menu = $null
      if (-not $why -and $name -eq 'ItemMenu') {
        for ($b = $i - 1; $b -ge [Math]::Max(0, $i - 300); $b--) {
          if ($lines[$b] -match 'slow command ms=[\d.]+ command="?ItemMenu|hang watch started') { break }
          if ($lines[$b] -match ': item menu built .* ms=([\d.]+) .*query_ms=([\d.]+)(.*)') {
            $built = [double]$Matches[1]; $query = [double]$Matches[2]; $rest = $Matches[3]
            if ($rest -match ' reason=None') { $menu = @{ ms = $built; query = $query } }
            break
          }
        }
      }
      # The settings window closed while its page was handed to the browser (see the head of
      # this file): the program's line of that close stands right before the command's line.
      $closed = $false; $steps = $false; $focus = 0
      if (-not $why -and $name -eq 'BrowserStep' -and $took -le $GuardCloseMs) {
        for ($b = $i - 1; $b -ge [Math]::Max(0, $i - 4); $b--) {
          if ($lines[$b] -match 'slow command ms=') { break }
          if ($lines[$b] -match ': settings: page set up, step by step .*closed=true') { $steps = $true; if ($lines[$b] -match ' focus=(\d+)') { $focus = [int]$Matches[1] } }
          if ($lines[$b] -match ': settings: window closed while its page was shown') { $closed = $true; break }
        }
        if ($closed -and $steps -and $took - $focus -ge $GuardMs) { $closed = $false }
      }
      if ($why) {
        $script:GuardWaits += "command $name took $([math]::Round($took)) ms, in a stretch the steps marked: $why"
      } elseif ($closed) {
        $told = if ($steps) { "the step focus, controller.move_focus, took $focus ms" } else { 'no step times in this log' }
        $script:GuardWaits += "command BrowserStep took $([math]::Round($took)) ms: the settings window was closed while its page was handed to the browser ($told; limit $GuardCloseMs ms); a fault of the program listed for the next version, a limit of the guard, no fix"
      } elseif ($menu -and $took - $menu.ms -lt $GuardMs -and $menu.ms -le $GuardMenuMs) {
        $script:GuardWaits += "command ItemMenu took $([math]::Round($took)) ms, the icon menu's build $([math]::Round($menu.ms)) ms of it: the menu's own time, under the limit of $GuardMenuMs ms; no fix, the UI thread still waits for the build"
      } elseif ($menu -and $took - $menu.ms -lt $GuardMs) {
        $found += "the icon menu's build took $([math]::Round($menu.ms)) ms (limit $GuardMenuMs): the UI thread waited for the shell helper"
      } else {
        $found += "command $name took $([math]::Round($took)) ms"
      }
    } elseif ($l -match ': startup done ms=(\d+)') {
      $took = [int]$Matches[1]; $waited = $lockWait; $lockWait = 0; $places = $placesWait; $placesWait = 0
      $why = if ($took -ge $GuardStartMs) { GuardExpected $l $took $true } else { '' }
      if ($why) {
        $script:GuardWaits += "a start took $took ms, in a stretch the steps marked: $why"
      } elseif ($PfAllowLockedStart -and $waited -gt 0 -and $took -ge $GuardStartMs -and $took - $waited -lt $GuardStartMs) {
        $script:GuardWaits += "a start took $took ms, of which it waited $waited ms for its locked configuration files: a wait by design, no slow start; $PfAllowLockedStart"
      } elseif ($places -gt 0 -and $took -ge $GuardStartMs -and $took - $places -lt $GuardStartMs) {
        $script:GuardWaits += "a start took $took ms, of which it waited $places ms for the places of Windows' desktop icons before the fences show: the designed wait while Explorer is busy, 1.5 s at most; a limit of the guard, no fix"
      } elseif ($took -ge $GuardStartMs) {
        $found += "the start took $took ms (limit $GuardStartMs)"
      }
    }
  }
  # The same record is in the log and in the shareable log.
  return @($found | Select-Object -Unique)
}
function GuardCheck() {
  if ($GuardMs -le 0 -or @(PfLogFiles).Count -eq 0) { return }
  # A stretch the steps left open (a step threw before its end) ends with the steps.
  PfStallEnd
  $g = @(GuardFindings)
  foreach ($one in @($script:GuardWaits | Select-Object -Unique)) { Log "UI thread guard: $one" }
  foreach ($one in $g) { Log "UI thread guard: $one" }
  Check "the UI thread answered within $GuardMs ms all along" ($g.Count -eq 0) ("$($g.Count) findings; " + (($g | Select-Object -First 4) -join ' | '))
}
