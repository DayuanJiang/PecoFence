# PecoFence quits while scripts still run: every window of it goes at once, a script that keeps
# running gets its input closed when the quit begins and has a second to end by itself (this one
# removes the file it keeps only while it runs, which takes 0.7 s), and nothing is left behind: not
# a script that never reads its input, not a timed script's run and what it started, not the
# program of a plugin (pf.run).
# Before (up to 0.5.6): the thread of the windows slept for that second. The fences had gone, but a
# Settings window that was open stood there and answered nothing.
#   --var How=session,logoff,tray,settings   the ways to ask (default: all of them)
#     session: what an installer, a package update or Windows' Restart Manager sends
#     logoff: what Windows sends at the end of a session;  tray: 退出 in the icon's menu
#     settings: the tray's 退出 with the Settings window open
#   --var Part=quit,tidy,again   (default: all) tidy: only the script that tidies up runs, and the
#     process ends as soon as that has ended;  again: PecoFence is started again while the scripts
#     of the one before still tidy up
if (-not $How) { $How = 'session,logoff,tray,settings' }
if (-not $Part) { $Part = 'quit,tidy,again' }
Add-Type -TypeDefinition @'
using System; using System.Collections.Generic; using System.Runtime.InteropServices; using System.Text; using System.Threading;
// When each window of a process was seen last: a thread of its own looks every 5 ms.
public static class Seen {
  delegate bool Each(IntPtr h, IntPtr l);
  [StructLayout(LayoutKind.Sequential)] struct RC { public int L, T, R, B; }
  [DllImport("user32.dll")] static extern bool EnumWindows(Each f, IntPtr l);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RC r);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
  [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr h, int a, out int v, int n);
  static Dictionary<string, DateTime> last = new Dictionary<string, DateTime>();
  static volatile bool on; static Thread t; static int looks;
  public static void Begin(int pid) {
    last.Clear(); on = true; looks = 0;
    t = new Thread(() => {
      while (on) {
        var now = DateTime.UtcNow;
        EnumWindows((h, l) => {
          uint p; GetWindowThreadProcessId(h, out p);
          if (p != pid || !IsWindowVisible(h)) return true;
          RC r; GetWindowRect(h, out r); if (r.R - r.L < 3 || r.B - r.T < 3) return true;
          int c; if (DwmGetWindowAttribute(h, 14, out c, 4) == 0 && c != 0) return true;
          var s = new StringBuilder(100); GetClassNameW(h, s, 100);
          lock (last) last[s.ToString()] = now;
          return true;
        }, IntPtr.Zero);
        looks++; Thread.Sleep(5);
      }
    });
    t.IsBackground = true; t.Start();
  }
  public static void End() { on = false; t.Join(); }
  public static int Looks { get { return looks; } }
  // "class ms" for each class: how long after `from` one of its windows was seen last.
  public static string[] After(DateTime from) {
    var o = new List<string>();
    lock (last) foreach (var k in last) o.Add(k.Key + " " + (int)(k.Value - from).TotalMilliseconds);
    return o.ToArray();
  }
}
'@
$Dir = 'C:\pf\run\qs'
$Scripts = 'C:\pf\kit\assets\quit-scripts'
New-Item -ItemType Directory -Force $Dir | Out-Null
function QsPings() { return @(Get-Process ping -ErrorAction SilentlyContinue) }
# The scripts of this file that still run, by the process numbers they wrote.
function QsLeft() {
  $left = @(QsPings | ForEach-Object { "ping $($_.Id)" })
  foreach ($n in 'tidy', 'deaf', 'timed') {
    $p = "$(Get-Content "$Dir\$n.pid" -ErrorAction SilentlyContinue)"
    if ($p -and (Get-Process -Id $p -ErrorAction SilentlyContinue | Where-Object { $_.Name -eq 'powershell' })) { $left += "$n $p" }
  }
  return $left
}
# PecoFence with the fences of $which, their scripts running.
function QsStart($which) {
  Remove-Item "$Dir\*.pid", "$Dir\tidy.open", "$Dir\tidy.asked" -ErrorAction SilentlyContinue
  # The fences of the case before do not run their scripts once more.
  Remove-Item -Recurse "$PfApp\config" -ErrorAction SilentlyContinue
  PfPlacePlugin 'C:\pf\kit\assets\plugin-run-long' 'plugin-run-long'
  PfStart -Lang zh-CN
  Pf settings set tools.enabled true | Out-Null
  Pf settings set tools.allowSystem true | Out-Null
  Pf settings set featureTips false | Out-Null
  ClearFences | Out-Null
  ClearPfNotices
  $x = 40
  foreach ($n in $which) {
    if ($n -eq 'plugin') { PfPluginFence 'plugin' "$x,60,300,160" 'plugin-run-long' | Out-Null }
    elseif ($n -ne 'timed') { Pf fence create --script "$Scripts\$n.ps1" --title $n --rect "$x,60,300,160" | Out-Null }
    $x += 320
  }
  # Last: a run on a timer is ended after 10 s.
  if ($which -contains 'timed') { Start-Sleep -Seconds 3; Pf fence create --script "$Scripts\timed.ps1" --title timed --rect "$x,60,300,160" | Out-Null }
  for ($i = 0; $i -lt 80; $i++) {
    $up = @(@($which | Where-Object { $_ -ne 'plugin' }) | Where-Object { Test-Path "$Dir\$_.pid" }).Count
    $want = @($which | Where-Object { $_ -ne 'plugin' }).Count
    $pings = @($which | Where-Object { @('plugin', 'timed') -contains $_ }).Count
    if ($up -eq $want -and (QsPings).Count -ge $pings) { break }
    Start-Sleep -Milliseconds 100
  }
  Start-Sleep -Milliseconds 500
  return ((QsLeft) -join ', ')
}
# Asks PecoFence to quit and follows it: what the log and the screen say, times from the log's
# line of the request.
function QsQuit($how) {
  $proc = Get-Process pecofence | Select-Object -First 1; $null = $proc.Handle
  [Seen]::Begin($proc.Id)
  Start-Sleep -Milliseconds 200
  $line = ': session ending: quitting'
  if (@('tray', 'settings') -contains $how) {
    $line = ': quitting '
    $m = TrayMenu; Start-Sleep -Milliseconds 300
    MenuPick '^退出' $m | Out-Null
  } else {
    $l = if ($how -eq 'logoff') { [IntPtr]2147483648 } else { [IntPtr]1 }
    $h = [G]::FindWindowW('PecoFence.Control', [NullString]::Value); $r = [IntPtr]::Zero
    [G]::SendMessageTimeoutW($h, 0x11, [IntPtr]0, $l, 2, 5000, [ref]$r) | Out-Null
    [G]::SendMessageTimeoutW($h, 0x16, [IntPtr]1, $l, 2, 5000, [ref]$r) | Out-Null
  }
  $ended = $proc.WaitForExit(8000)
  $end = [DateTime]::UtcNow
  Start-Sleep -Milliseconds 150
  $left = @(QsLeft)
  [Seen]::End()
  $log = @(Get-Content (PfLogPath) -Encoding UTF8)
  $asked = GuardTime "$($log | Where-Object { $_ -match $line } | Select-Object -Last 1)"
  $o = [pscustomobject]@{ ended = $ended; code = ''; ms = -1; windows = @(); gone = -1; left = $left; stalls = @(); wait = ''; tidied = (-not (Test-Path "$Dir\tidy.open")); scriptAsked = $null; asked = $asked }
  if ($ended) { $o.code = '0x{0:X8}' -f $proc.ExitCode }
  if ($asked) {
    $o.ms = [int]($end - $asked).TotalMilliseconds
    $o.windows = @([Seen]::After($asked))
    $o.gone = [int](@($o.windows | ForEach-Object { [int]($_ -split ' ')[-1] }) | Measure-Object -Maximum).Maximum
    if (Test-Path "$Dir\tidy.asked") { $o.scriptAsked = [int]([datetime]::Parse((Get-Content "$Dir\tidy.asked")).ToUniversalTime() - $asked).TotalMilliseconds }
  }
  $o.stalls = @($log | Where-Object { $_ -match 'UI thread not responding' })
  $o.wait = "$($log | Where-Object { $_ -match ': quit: streaming scripts asked to end' } | Select-Object -Last 1)" -replace '^.*are ended now ', ''
  Log "$($how): looks $([Seen]::Looks), windows [$($o.windows -join '; ')], process ended $($o.ms) ms, script asked $($o.scriptAsked) ms, wait [$($o.wait)], left [$($left -join ', ')]"
  return $o
}
# What every quit has to show.
function QsChecks($name, $q) {
  # A tray quit fades the fences out first (0.2 s); 0.4 s more when File Explorer's icons come back.
  Check "$($name): every window has gone within 0.7 s" ($q.windows.Count -and $q.gone -le 700) "last seen after the request, ms: $($q.windows -join '; ')"
  Check "$($name): the thread of the windows never stood still" (-not $q.stalls.Count) "$($q.stalls -join ' | ')"
  Check "$($name): the script heard of the quit at once and removed its file" ($q.tidied -and $null -ne $q.scriptAsked -and $q.scriptAsked -le 200) "file gone: $($q.tidied); its input closed $($q.scriptAsked) ms after the request"
  Check "$($name): no script and no program of one is left" (-not $q.left.Count) "$($q.left -join ', ')"
}
CloseWindows
# A person's PC: the fences fade out at the tray's 退出.
$AnimWas = [Anim]::Get(); [Anim]::Set($true)
if ($Part -match 'quit') {
  foreach ($w in ($How -split ',')) {
    Case "quit ($w) with four kinds of scripts running"
    $up = QsStart @('tidy', 'deaf', 'plugin', 'timed')
    Check "$($w): the scripts run" ($up -match 'tidy' -and $up -match 'deaf' -and $up -match 'timed' -and ($up -split 'ping ').Count -ge 3) "$up"
    if ($w -eq 'settings') { Pf settings open-ui | Out-Null; WaitWin 'PecoFence.Settings' 15 | Out-Null; Start-Sleep -Seconds 3 }
    Shot "before-$w"
    $q = QsQuit $w
    QsChecks $w $q
    Check "$($w): the process ended within 1.5 s, exit code 0" ($q.ended -and $q.code -eq '0x00000000' -and $q.ms -le 1500) "$($q.ms) ms, $($q.code); $($q.wait)"
    if (-not $q.ended) { PfQuit }
  }
}
if ($Part -match 'tidy') {
  Case 'quit with only the script that tidies up'
  $up = QsStart @('tidy')
  Check 'only tidy: it runs' ($up -match '^tidy \d+$') $up
  $q = QsQuit 'session'
  QsChecks 'only tidy' $q
  Check 'only tidy: the process ends when the script has ended, before its second is over' ($q.ended -and $q.ms -ge 650 -and $q.ms -le 1050) "$($q.ms) ms; $($q.wait)"
  Case 'quit without a script'
  QsStart @() | Out-Null
  $q = QsQuit 'session'
  Check 'no script: nothing is waited for' ($q.ended -and $q.ms -le 600 -and -not $q.wait) "$($q.ms) ms; windows $($q.windows -join '; ')"
}
if ($Part -match 'again') {
  Case 'PecoFence is started again while the scripts of the one before still tidy up'
  QsStart @('tidy', 'deaf') | Out-Null
  $old = (Get-Process pecofence | Select-Object -First 1).Id
  $h = [G]::FindWindowW('PecoFence.Control', [NullString]::Value); $r = [IntPtr]::Zero
  [G]::SendMessageTimeoutW($h, 0x11, [IntPtr]0, [IntPtr]1, 2, 5000, [ref]$r) | Out-Null
  [G]::SendMessageTimeoutW($h, 0x16, [IntPtr]1, [IntPtr]1, 2, 5000, [ref]$r) | Out-Null
  Start-Sleep -Milliseconds 250
  $still = [bool](Get-Process -Id $old -ErrorAction SilentlyContinue)
  # Without an argument, as a person starts it.
  Start-Process "$PfApp\pecofence.exe" -WorkingDirectory $PfApp
  $h = [IntPtr]::Zero
  for ($i = 0; $i -lt 60 -and $h -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 100; $h = @([W]::Tops('PecoFence.Fence')) | Select-Object -First 1; if (-not $h) { $h = [IntPtr]::Zero } }
  $new = @(Get-Process pecofence -ErrorAction SilentlyContinue | Where-Object { $_.Id -ne $old }).Count
  Check 'again: the fences are back' ($new -eq 1 -and $h -ne [IntPtr]::Zero) "the one before still ran at the start: $still; PecoFence runs now: $new; a fence came after $($i * 100) ms"
  Shot 'again'
}
[Anim]::Set($AnimWas)
