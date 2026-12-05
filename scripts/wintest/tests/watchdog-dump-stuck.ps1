# The watchdog ends a PecoFence whose crash dump never finishes (owner round 2026-12-06). The dump is
# written inside the crashing process: its writer stops the other threads and can then wait for good
# for a lock one of them holds (seen in the shell helper: 24 of 400 crashes), and nothing in the
# process can end it then. The crash filter sets one event before the dump and one after it; the
# watchdog ends PecoFence when the second has not come 15 s after the first, and starts it again
# as after a crash. Debug builds: PECOFENCE_TEST_DUMP_STUCK keeps the dump from returning.
# The crash is a thread started in PecoFence at an address that is no code: an access violation
# of the process itself, in a run without a test script (the watchdog does not restart those).
# run.sh with the debug build. About 2 minutes.
$PfAllowLogErrors = $true
$stamp = "$env:LOCALAPPDATA\PecoFence\icons-hidden.$PfInst.restarted"
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class DsRt {
  [DllImport("kernel32.dll", SetLastError=true)] static extern IntPtr OpenProcess(uint access, bool inherit, uint pid);
  [DllImport("kernel32.dll", SetLastError=true)] static extern IntPtr CreateRemoteThread(IntPtr p, IntPtr sa, UIntPtr stack, IntPtr start, IntPtr param, uint flags, out uint id);
  [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
  public static string Crash(uint pid) {
    IntPtr p = OpenProcess(0x043A, false, pid); if (p == IntPtr.Zero) return "open failed " + Marshal.GetLastWin32Error();
    uint id; IntPtr t = CreateRemoteThread(p, IntPtr.Zero, UIntPtr.Zero, (IntPtr)16, IntPtr.Zero, 0, out id); int e = Marshal.GetLastWin32Error();
    CloseHandle(p); if (t == IntPtr.Zero) return "thread failed " + e; CloseHandle(t); return "ok";
  }
}
"@
function DsStart([bool]$stuck) {
  $env:PECOFENCE_INSTANCE = $PfInst
  $env:RUST_LOG = 'pecofence=debug'
  if ($stuck) { $env:PECOFENCE_TEST_DUMP_STUCK = '1' } else { Remove-Item Env:\PECOFENCE_TEST_DUMP_STUCK -ErrorAction SilentlyContinue }
  Start-Process "$PfApp\pecofence.exe" -ArgumentList '--portable' -WorkingDirectory $PfApp
  $null = WaitWin 'PecoFence.Control' 20 -Hidden
}
# Crashes the running PecoFence after $wait seconds and follows it: when it ended and with which
# code, when another one came, and whether Windows' own icons showed meanwhile.
function DsCrash([int]$wait) {
  Start-Sleep -Seconds $wait
  $p1 = Get-Process pecofence | Select-Object -First 1; $null = $p1.Handle
  $hidden = -not [W]::IconsVisible()
  $t0 = Get-Date; $how = [DsRt]::Crash([uint32]$p1.Id)
  $ended = $null; $p2 = $null; $icons = $null; $ms = 0
  for ($i = 0; $i -lt 160; $i++) {
    Start-Sleep -Milliseconds 250
    $ms = [int]((Get-Date) - $t0).TotalMilliseconds
    if ($null -eq $ended -and $p1.HasExited) { $ended = $ms }
    if ($null -eq $icons -and [W]::IconsVisible()) { $icons = $ms }
    # Only after its end: while Windows Error Reporting looks at a crashed process, a copy of it
    # with the same name is there for a moment.
    if ($null -ne $ended) { $p2 = Get-Process pecofence -ErrorAction SilentlyContinue | Where-Object { $_.Id -ne $p1.Id } | Select-Object -First 1 }
    if ($p2 -or ($null -ne $ended -and $ms -gt $ended + 14000)) { break }
  }
  $code = if ($p1.HasExited) { '{0:X8}' -f $p1.ExitCode } else { 'still running' }
  Log "crash of $($p1.Id) ($how): ended after $ended ms with $code; another PecoFence: $([bool]$p2) after $ms ms; icons hidden before=$hidden, Windows' icons seen after $icons ms"
  return @{ how = $how; ended = $ended; code = $code; again = [bool]$p2; after = $ms; icons = $icons; hidden = $hidden }
}
function DsFirstLine() { return (Get-Content (PfLogPath) -Encoding UTF8 -TotalCount 5 | Where-Object { $_ -match 'process started' } | Select-Object -First 1) }
function DsEnd() {
  if (Get-Process pecofence -ErrorAction SilentlyContinue) { PfQuit }
  Get-Process pecofence, pecofence-watchdog -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  Start-Sleep -Seconds 3
  if (-not [W]::IconsVisible()) { [W]::ToggleIcons(); Start-Sleep -Seconds 1 }
  Remove-Item $stamp, "$env:LOCALAPPDATA\PecoFence\crash-*.dmp" -ErrorAction SilentlyContinue
}
trap { PfTrap $_; continue }

Case 'A a crash whose dump never finishes'
# A first run makes the config, so the runs below are plain starts.
PfStart
PfQuit
DsEnd
DsStart $true
$r = DsCrash 15
Check 'A the watchdog ends PecoFence 15 s after its dump began' ($r.how -eq 'ok' -and $r.ended -ge 14500 -and $r.ended -le 18000 -and $r.code -eq 'CFFFFFFE') "ended after $($r.ended) ms with exit code $($r.code)"
Check 'A PecoFence is back, as soon as after any crash' ($r.again -and ($r.after - $r.ended) -le 2000) "another PecoFence $($r.after - $r.ended) ms after the end"
Start-Sleep -Milliseconds 2500
Check 'A Windows'' own icons did not show between the crash and the restart' ($r.hidden -and $null -eq $r.icons -and -not [W]::IconsVisible()) "hidden before=$($r.hidden); seen after $($r.icons) ms (empty = never); hidden 2.5 s after the restart=$(-not [W]::IconsVisible())"
Start-Sleep -Seconds 3
$line = DsFirstLine
Check 'A the restarted run''s first line says that a dump did not finish' ($line -match 'restarted_after_crash="?0xCFFFFFFE after \d+ s: its crash dump did not finish in 15 s, the watchdog ended it') "$(if ($line -match '(restarted_after_crash=.*)$') { $Matches[1] })"

Case 'B a second stuck dump right after: the rule for a start that keeps crashing'
# The restarted run has the test's environment too. It ran under a minute and the watchdog
# restarted PecoFence less than ten minutes ago: it is ended, and nothing is started.
$r = DsCrash 8
Check 'B it is ended after 15 s too, and not started again' ($r.how -eq 'ok' -and $r.ended -ge 14500 -and $r.ended -le 18000 -and $r.code -eq 'CFFFFFFE' -and -not $r.again) "ended after $($r.ended) ms with $($r.code); another PecoFence: $($r.again)"
Check 'B nothing was started, so Windows'' own icons are shown again' ($null -ne $r.icons) "icons back after $($r.icons) ms"
DsEnd

Case 'C an ordinary crash: the dump is written whole, and the watchdog leaves the end to Windows'
DsStart $false
$r = DsCrash 15
$dumps = @(Get-ChildItem "$env:LOCALAPPDATA\PecoFence\crash-*.dmp" -ErrorAction SilentlyContinue)
$whole = @($dumps | Where-Object { $_.Length -gt 100000 -and [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($_.FullName), 0, 4) -eq 'MDMP' }).Count
Check 'C PecoFence ends by itself with the exception''s code, well before the 15 s' ($r.how -eq 'ok' -and $r.code -eq 'C0000005' -and $r.ended -lt 12000) "ended after $($r.ended) ms with $($r.code)"
Check 'C its dump is written whole' ($dumps.Count -eq 1 -and $whole -eq 1) "dumps: $(($dumps | ForEach-Object { "$($_.Name) $($_.Length) bytes" }) -join ', '); with a minidump's first bytes: $whole"
Start-Sleep -Seconds 5
$line = DsFirstLine
Check 'C PecoFence is back, and its first line names the crash alone' ($r.again -and $line -match 'restarted_after_crash="?0xC0000005 after \d+ s"?( |$)') "$(if ($line -match '(restarted_after_crash=.*)$') { $Matches[1] })"

Case 'cleanup'
DsEnd
Remove-Item Env:\PECOFENCE_TEST_DUMP_STUCK -ErrorAction SilentlyContinue