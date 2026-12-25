# PecoFence ends with a web plugin's page and Settings open and starts again at once, while its browser is still
# there (suspended for a second, as on a busy PC): the new PecoFence waits for that browser's end before it asks for
# its own, and both pages come. WebView2 refuses a browser for a data folder whose browser runs with other options
# (0x8007139F): after the update from 0.5.6 a web plugin's fence and Settings stayed without a page in 5 of 12
# starts with the old browser held (2026-12-25, two boxes); with the wait in none of 18.
# With the same build before and after, as here, only the wait is checked. The refusal itself needs an older release:
#   scripts/wintest/last-release.sh v0.5.6
#   run.sh --extra target/wintest-shellext --var Old=C:\pf\extra\last-release tests/browser-of-before.ps1
#   --var Rounds=3  --var Hold=1000 (ms)
if (-not $Rounds) { $Rounds = 3 }; if (-not $Hold) { $Hold = 1000 }
trap { PfTrap $_; continue }
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Held {
  [DllImport("kernel32.dll")] static extern IntPtr OpenProcess(uint access, bool inherit, int pid);
  [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
  [DllImport("ntdll.dll")] static extern int NtSuspendProcess(IntPtr h);
  [DllImport("ntdll.dll")] static extern int NtResumeProcess(IntPtr h);
  public static IntPtr Suspend(int pid) { var h = OpenProcess(0x0800, false, pid); if (h != IntPtr.Zero) NtSuspendProcess(h); return h; }
  public static void Resume(IntPtr h) { if (h != IntPtr.Zero) { NtResumeProcess(h); CloseHandle(h); } }
}
'@
$Pages = 'web plugin: page loading', 'settings: page drawn'
# The log of the run of process $id; '' while the file is still another run's.
function RunLog($p) {
  try { $fs = [IO.File]::Open((PfLogPath), 'Open', 'Read', 'ReadWrite') } catch { return '' }
  try { $t = (New-Object IO.StreamReader($fs, [Text.Encoding]::UTF8)).ReadToEnd() } finally { $fs.Close() }
  if ($t -match '^\S*?(\d{4}-\d\d-\d\dT[\d:.]+Z)' -and [DateTime]::Parse($Matches[1]).ToUniversalTime() -ge $p.StartTime.ToUniversalTime()) { return $t }
  return ''
}
function Begin([string]$dir) { return Start-Process "$dir\pecofence.exe" -ArgumentList '--portable', '--test-script', "$PfRun\script.txt" -WorkingDirectory $dir -PassThru }
# Settings is asked for as soon as PecoFence listens; true when both pages are there.
function BothPages($p, [string]$dir) {
  $sw = [Diagnostics.Stopwatch]::StartNew(); $asked = $false
  while ($sw.ElapsedMilliseconds -lt 12000) {
    $t = RunLog $p
    if (-not $asked -and $t -match 'listening pipe=') { $asked = $true; Start-Process "$dir\pecofence-cli.exe" -ArgumentList 'settings', 'open-ui' -WindowStyle Hidden }
    if (-not @($Pages | Where-Object { $t -notmatch $_ }).Count) { return $true }
    Start-Sleep -Milliseconds 50
  }
  return $false
}
Case 'setup'
PfPlacePlugin 'C:\pf\kit\assets\webdemo' 'webbefore'
PfStart -Lang ''
PfPluginFence 'Web' '700,300,420,300' 'webbefore' | Out-Null
Start-Sleep -Seconds 4
PfQuit
$before = 'C:\pf\run\app-before'; Copy-Item $PfApp $before -Recurse
if ($Old) { Copy-Item "$Old\*" $before -Recurse -Force }
Log "before: $((Get-Item "$before\pecofence.exe").VersionInfo.FileVersion), after: $((Get-Item "$PfApp\pecofence.exe").VersionInfo.FileVersion)"
foreach ($n in 1..[int]$Rounds) {
  Case "$n started again, the browser of before is there for $Hold ms more"
  $p = Begin $before
  $had = BothPages $p $before
  $b = @(Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe' and ParentProcessId=$($p.Id)")[0]
  Start-Sleep -Seconds 1
  $h = [Held]::Suspend([int]$b.ProcessId)
  PfQuit
  $q = Begin $PfApp
  Start-Sleep -Milliseconds ([int]$Hold)
  $there = [bool](Get-Process -Id ([int]$b.ProcessId) -ErrorAction SilentlyContinue)
  [Held]::Resume($h)
  $both = BothPages $q $PfApp
  $t = RunLog $q
  $waited = if ($t -match 'the browser of the PecoFence before was still there.*?\bms=(\d+) there=(\w+)') { "$($Matches[1]) ms, there=$($Matches[2])" } else { '' }
  Check 'the new PecoFence waited for the end of that browser' ($had -and $there -and $waited -match 'there=false') "both pages before: $had; the browser of before there after $($Hold) ms: $there; waited: $waited"
  Check 'the page of the plugin and Settings came' ($both -and $t -notmatch '0x8007139F') "both pages: $both; refused: $([bool]($t -match '0x8007139F'))"
  PfQuit; Start-Sleep -Seconds 1
}
