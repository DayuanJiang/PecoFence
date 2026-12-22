# A starter that gives PecoFence a pipe for stderr and does not read it (a launcher that keeps
# the output of the programs it starts, a script with a redirection nobody reads): PecoFence
# starts and works. Until 0.5.5 every log line was also written to stderr by the thread that
# logged it, under the log's lock: with the pipe unread the start stopped after the first 4 KB
# of lines (28 lines at this log level) and no fence came until someone read the pipe.
# A program started by Explorer, from a terminal or by PfStart has no stderr (the handle is 0).
$PfAllowLogErrors = $true
Case 'stderr is a pipe nobody reads'
if (Get-Process pecofence -ErrorAction SilentlyContinue) { PfQuit }
if (-not (Test-Path "$PfApp\pecofence.exe")) { Copy-Item "$PfBin\*" $PfApp -Force }
[IO.File]::WriteAllLines("$PfRun\script.txt", @('sleep 3600000'), (New-Object Text.UTF8Encoding($false)))
$env:PECOFENCE_INSTANCE = $PfInst; $env:RUST_LOG = 'pecofence=debug'
$psi = New-Object System.Diagnostics.ProcessStartInfo "$PfApp\pecofence.exe", "--portable --test-script $PfRun\script.txt"
$psi.UseShellExecute = $false; $psi.RedirectStandardError = $true; $psi.WorkingDirectory = $PfApp
$pr = [System.Diagnostics.Process]::Start($psi)
$ctl = WaitWin 'PecoFence.Control' 20 -Hidden
Start-Sleep -Seconds 8
$lines = @(Get-Content (PfLogPath) -Encoding UTF8 -ErrorAction SilentlyContinue)
Check 'the start is over with the pipe unread' ($ctl -and [bool]($lines -match ': startup done')) "control window '$ctl', log lines $($lines.Count), last: $("$($lines[-1])".Substring(0, [math]::Min(120, "$($lines[-1])".Length)))"
$said = @($lines -match 'stderr of the starter')[0]
Check 'the log says that the starter gave a stderr and that nothing goes there' ($said -match 'given=true') "$said"
$sw = [Diagnostics.Stopwatch]::StartNew()
$made = Pf fence create --title Unread --rect '100,100,300,200'
$list = @(PfJson fence list | Where-Object { $_.title -eq 'Unread' })
Check 'a command is answered and the fence is there' ($list.Count -eq 1 -and $sw.ElapsedMilliseconds -lt 5000) "fences named Unread: $($list.Count), $($sw.ElapsedMilliseconds) ms"
$more = @(Get-Content (PfLogPath) -Encoding UTF8).Count
Check 'the log went on' ($more -gt $lines.Count) "lines $($lines.Count) -> $more"
PfQuit
