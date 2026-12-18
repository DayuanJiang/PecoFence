# The UI thread guard: every job's app logs are read for stalls of the thread that owns the
# fences. PecoFence writes "UI thread not responding" with the thread's stack when it does not
# answer for PECOFENCE_HANG_MS (5 s for users; $GuardMs here), and "slow command" with the time
# a command took. A job fails on either, so a call that waits for a disk, a share or another
# program on the UI thread shows in the suite the day it is written.
#   run.sh --var GuardMs=500 ...    another threshold;  --var GuardMs=0   no guard
# PecoFence's own start is judged by its line "startup done ms=N" against $GuardStartMs (1 s; a
# start takes 0.2 to 0.45 s, the first one on a box fresh from its image more): the hang watch
# runs from 0.05 s into the start, and a start slower than $GuardMs is no frozen window.
# A start that waits for a disk or for Explorer does so with the message loop running and goes on
# in a later message: the line's ms= is the start's own time on the UI thread, every stretch of it,
# and a hang record that ends before the line is one of those stretches.
# A steps file that stalls the UI thread on purpose marks the stretch in which it does: PfStallBegin
# 'why' before the steps that crash, hang or hold something the UI thread waits for, PfStallEnd
# after them. A stall or a slow command that begins inside a marked stretch is logged with the
# stretch's reason and is no finding; whatever lies outside the marks is judged as in every job
# (the start, the steps before and after, the quit). One whose own test program makes a command
# slow names the commands in $PfAllowSlowCommands (a regex, with
# the reason in a comment beside it): those commands may take long, a stall still fails the job.
# The end of the session gives the scripts that keep running a second to end by themselves
# (end_streams_at_quit). A steps file that ends with such a script running names that in
# $PfAllowEndWait: a record that begins after "session ending: quitting", holds the line
# "quit: streaming scripts asked to end" with a wait of that second and ends with the process is
# logged and is no finding. A longer wait, or one that is not at the session's end, is one.
# A start that finds its configuration files held open by another program waits for them, 10 s at
# most, and that is how it is meant (it must not take the files for missing and start with new
# fences). A steps file that locks the files across a start says so in $PfAllowLockedStart: such
# a start is judged with the time off that its line "config files held open by another program
# at load; waited" names, and it is logged. A start without that line keeps the plain limit.
if (-not (Get-Variable GuardMs -ErrorAction SilentlyContinue)) { $GuardMs = 300 }
$GuardMs = [int]$GuardMs
if (-not (Get-Variable GuardStartMs -ErrorAction SilentlyContinue)) { $GuardStartMs = 1000 }
$GuardStartMs = [int]$GuardStartMs
# The test boxes have no graphics card: Windows draws for them by software (d3d10warp.dll), and
# that renderer builds its code for a kind of drawing the first time it meets it: 0.4 to 0.6 s
# in the lines that fill a fence with 500 icons, at the first draw of them (ten seconds after
# the start there, so the rule is by the stack and not by the time since the start). A stall
# with d3d10warp.dll anywhere on its recorded stack (under a dozen frames of Direct2D at the
# first draw after a start: the top frames alone missed it) that is over within $GuardWarpMs
# (1,000 ms) is logged as the test boxes' software renderer and is no finding: the first one
# of a process only, a second one fails. On a PC with a graphics card the same drawing goes to
# the card's driver, and this module is not on the way. Measured 2026-12-07 with the same build
# and the hang watch at 300 ms: on a PC with a graphics card (RTX 4070; the log says
# "composition stack ready ... warp=false") five starts of 412 to 451 ms, no stall record, no
# window message over 100 ms, the first draws of a fence's content 0.1 to 0.5 ms; on a test box
# just restarted three starts with stalls of 352, 776 and 1,005 ms in the first drawing (the
# fences' frames, the names and their shadows), d3d10warp.dll on the stack each time, and a
# first draw of a fence's content of 70 ms.
if (-not (Get-Variable GuardWarpMs -ErrorAction SilentlyContinue)) { $GuardWarpMs = 1000 }
$GuardWarpMs = [int]$GuardWarpMs
# Microsoft Pinyin's list of candidates, the first time a process shows it: Windows makes the
# list's window on a thread of its own inside the program, and the thread that takes the key
# waits for it (the record's stack by Microsoft's public symbols: CTipProxy::OpenCandidateListUI,
# CUIManager::ShowCandidateList, CCandidateWindow::_EnsureWindow in msctfuimanager.dll, then
# SendMessageW). Measured 2026-12-18 with plugin-view as the first job on 16 new boxes and once
# more on the same boxes, a build of 12-17 and one of 12-18 on eight boxes each: the UI thread
# stood 366 to 430 ms at the first Pinyin key in 5 and in 2 of the 16 runs, both builds alike,
# and under 90 ms in the other 25. Every job is a new process, so every line that types Chinese
# met it now and then. A stall with msctfuimanager.dll on its recorded stack that is over
# within $GuardImeMs (1,000 ms) is logged as Windows' and is no finding: the first one of a
# process only, a second one fails. The input method that answers no key (10 s at each key,
# see ctl.ps1) has imm32.dll and MSCTF.dll on its stack without this module, and is longer.
if (-not (Get-Variable GuardImeMs -ErrorAction SilentlyContinue)) { $GuardImeMs = 1000 }
$GuardImeMs = [int]$GuardImeMs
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

# What the logs hold: one line per stall (how long, the command, the first frames of PecoFence's
# own code on the stack) and one per command slower than the threshold.
function GuardFindings() {
  $found = @()
  $script:GuardWaits = @()
  $lines = @(PfLogAll)
  $lockWait = 0
  $warpSeen = ''
  $imeSeen = ''
  for ($i = 0; $i -lt $lines.Count; $i++) {
    $l = $lines[$i]
    # Another process' lines begin: its first draw by software is a first one again.
    if ($l -match 'hang watch started') { $warpSeen = ''; $imeSeen = '' }
    # What the start that follows waited for its locked configuration files.
    if ($l -match ': config files held open by another program at load; waited waited_ms=(\d+)') { $lockWait = [int]$Matches[1] }
    if ($l -match 'UI thread not responding ms=\d+ command="?([^" ]+)') {
      $cmd = $Matches[1]; $frames = @(); $total = '?'; $start = -1; $mods = @(); $warp = $false; $ime = $false; $endAt = $null
      $scriptWait = -1; $exitAt = ''; $afterEnd = $false
      for ($b = $i - 1; $b -ge [Math]::Max(0, $i - 100); $b--) {
        if ($lines[$b] -match 'hang watch started|: process started ') { break }
        if ($lines[$b] -match ': session ending: quitting') { $afterEnd = $true; break }
      }
      for ($j = $i + 1; $j -lt [Math]::Min($i + 600, $lines.Count); $j++) {
        if ($lines[$j] -match '^\s+(pecofence\.exe\+0x[0-9a-f]+)' -and $frames.Count -lt 4) { $frames += $Matches[1] }
        if ($mods.Count -lt 8 -and $lines[$j] -match '(?:stack=|^)\s+([^\s+]+)\+0x[0-9a-f]+\s*$') { $mods += $Matches[1] }
        if ($lines[$j] -match '(?:stack=|^)\s+d3d10warp\.dll\+0x') { $warp = $true }
        if ($lines[$j] -match '(?:stack=|^)\s+msctfuimanager\.dll\+0x') { $ime = $true }
        if ($lines[$j] -match 'UI thread not responding|hang watch started') { break }
        if ($lines[$j] -match ': startup done ms=(\d+)') { $start = [int]$Matches[1] }
        if ($lines[$j] -match ': quit: streaming scripts asked to end; .* waited_ms=(\d+)') { $scriptWait = [int]$Matches[1] }
        if ($lines[$j] -match ': process exiting ') { $exitAt = $lines[$j]; break }
        if ($lines[$j] -match 'UI thread responding again ms=(\d+)') { $total = $Matches[1]; $endAt = GuardTime $lines[$j]; break }
      }
      # The start's last message can end right as the hang watch writes its line: the UI
      # thread's "startup done" then stands a few lines before "not responding", and the
      # record does not hold it. With a threshold under the start's own time that comes about
      # (menu-no-wait's part P at 50 ms: a start of 163 ms whose last message took 68 ms, one
      # start in five). A record that began before that line was written is the start's, whose
      # time is judged below.
      if ($start -lt 0 -and $total -ne '?' -and $endAt) {
        $beganAt = $endAt.AddMilliseconds(-[int]$total)
        for ($b = $i - 1; $b -ge [Math]::Max(0, $i - 300); $b--) {
          if ($lines[$b] -match 'hang watch started|UI thread responding again') { break }
          if ($lines[$b] -match ': startup done ms=(\d+)') {
            $doneAt = GuardTime $lines[$b]
            if ($doneAt -and $doneAt -ge $beganAt) { $start = [int]$Matches[1] }
            break
          }
        }
        if ($start -ge 0) { continue }
      }
      # The start itself: the record holds the line "startup done" and ends with the start
      # (the UI thread answers within $GuardMs of it). The start's own time is judged below.
      if ($start -ge 0 -and $total -ne '?' -and [int]$total -le $start + $GuardMs) { continue }
      # A start that has to wait for a disk or for Explorer hands the wait to the message loop and
      # goes on in a later message (the reads of the desktop and the wallpaper, Windows' icon
      # places): a record that ends before the process wrote "startup done" is a stretch of the
      # start. Every such stretch is in the time that line names (ms=: the start's own time on the
      # UI thread; waited_ms=: how long the loop ran meanwhile), which is judged below. A start
      # that never writes the line keeps its records as findings.
      if ($start -lt 0 -and $total -ne '?') {
        $inStart = $false
        for ($b = $i - 1; $b -ge [Math]::Max(0, $i - 4000); $b--) {
          if ($lines[$b] -match ': startup done ms=') { break }
          if ($lines[$b] -match 'hang watch started') { $inStart = $true; break }
        }
        $doneLater = $false
        # ($q: $j stays the record's last line, which the icon menu's rule below reads to.)
        for ($q = $i + 1; $inStart -and $q -lt [Math]::Min($i + 4000, $lines.Count); $q++) {
          if ($lines[$q] -match 'hang watch started') { break }
          if ($lines[$q] -match ': startup done ms=') { $doneLater = $true; break }
        }
        if ($doneLater) { continue }
      }
      # The test boxes' software renderer right after a start (see the head of this file).
      if ($total -ne '?' -and [int]$total -le $GuardWarpMs -and $warp) {
        $key = "$(("$l" -split '\.')[0]) $total"
        if ($warpSeen -eq '' -or $warpSeen -eq $key) {
          $warpSeen = $key
          $script:GuardWaits += "the test box draws by software (d3d10warp.dll on the stack): $total ms while the renderer builds its code (limit $GuardWarpMs ms, the first time in a process); no stall of a PC with a graphics card"
          continue
        }
      }
      # Microsoft Pinyin's list of candidates, the first time in a process (see the head of this file).
      if ($total -ne '?' -and [int]$total -le $GuardImeMs -and $ime) {
        $key = "$(("$l" -split '\.')[0]) $total"
        if ($imeSeen -eq '' -or $imeSeen -eq $key) {
          $imeSeen = $key
          $script:GuardWaits += "Windows makes the window of Microsoft Pinyin's candidates (msctfuimanager.dll on the stack): $total ms while the thread that took the key waits for it (limit $GuardImeMs ms, the first time in a process); the same wait in every program"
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
      # A stall that began inside a stretch the steps marked: the watch's line comes after the
      # time it says (ms=) without an answer.
      $said = if ($l -match ' not responding ms=(\d+)') { [double]$Matches[1] } else { [double]$GuardMs }
      $why = GuardExpected $l $said
      if ($why) {
        $script:GuardWaits += "stall of $total ms in command $cmd, in a stretch the steps marked: $why"
        continue
      }
      $found += "stall of $total ms in command $cmd at $($frames -join ' < ')"
    } elseif ($l -match 'slow command ms=([\d.]+) command="?(\w+)' -and [double]$Matches[1] -ge $GuardMs -and -not ($PfAllowSlowCommands -and $Matches[2] -match $PfAllowSlowCommands)) {
      $took = [double]$Matches[1]; $name = $Matches[2]
      $why = GuardExpected $l $took $true
      if ($why) {
        $script:GuardWaits += "command $name took $([math]::Round($took)) ms, in a stretch the steps marked: $why"
      } else {
        $found += "command $name took $([math]::Round($took)) ms"
      }
    } elseif ($l -match ': startup done ms=(\d+)') {
      $took = [int]$Matches[1]; $waited = $lockWait; $lockWait = 0
      $why = if ($took -ge $GuardStartMs) { GuardExpected $l $took $true } else { '' }
      if ($why) {
        $script:GuardWaits += "a start took $took ms, in a stretch the steps marked: $why"
      } elseif ($PfAllowLockedStart -and $waited -gt 0 -and $took -ge $GuardStartMs -and $took - $waited -lt $GuardStartMs) {
        $script:GuardWaits += "a start took $took ms, of which it waited $waited ms for its locked configuration files: a wait by design, no slow start; $PfAllowLockedStart"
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
