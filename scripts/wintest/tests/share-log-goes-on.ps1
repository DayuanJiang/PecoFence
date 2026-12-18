# The shareable log of a long run (found 2026-12-19 in the reports: feedback #320 was sent 41 hours after its log
# ended, #337 nine and a half; both logs end with "size limit reached: only errors are recorded from here on").
# The log stopped for the rest of a run at 2 MB. It is now put aside as the previous one at that size and the run
# goes on in a new file, whose first line of the program says how much went before and which messages made most
# of it; the 反馈 form's log has this run's newest lines first and the part before under its own heading.
# PECOFENCE_SHARE_LOG_BYTES=20000 makes the size 20 KB for the steps (2 MB would take days of a quiet run).
trap { PfTrap $_; continue }
$env:PECOFENCE_SHARE_LOG_BYTES = '20000'
PfStart @('sleep 70000', 'feedback-info', 'sleep 3600000')
$Share = (PfLogPath) -replace '\.log$', '.share.log'
$Prev = (PfLogPath) -replace '\.log$', '.share.prev.log'
function SlCli() { & "$PfApp\pecofence-cli.exe" @args | Out-Null }

Case '1 the log is put aside at its size and the run goes on'
$before = (Get-Item $Share).Length
# Two messages in turn (a run of one message is cut short after a few lines): about 320 bytes a pair, on top
# of the 10 KB of a start: one file is filled, not two.
for ($i = 0; $i -lt 40; $i++) { SlCli settings set peek.enabled false; SlCli settings set peek.enabled true }
SlCli settings set iconSize 52
Start-Sleep -Seconds 2
$prev = Get-Item $Prev -ErrorAction SilentlyContinue
$now = @(Get-Content $Share -Encoding UTF8)
Check 'the full file is the previous log now, with its 20 KB' ($prev -and $prev.Length -ge 20000 -and $prev.Length -lt 24000 -and @(Get-Content $Prev -Encoding UTF8 | Where-Object { $_ -match 'process started' }).Count -eq 1) "share log at the start: $before bytes; previous now: $($prev.Length) bytes"
Check 'the new file says that the lines before are in the previous log, how many and which messages made most of them' ($now[0] -match '^\(the log went on in a new file' -and $now[1] -match '^\(the (19|2\d) KB before this line are in the previous log; most of them: pecofence::app::settings: settings changed \(\d+ KB\); pecofence::app::peek: peek hotkey registered \(\d+ KB\)') "$($now[0]) | $($now[1])"
Check 'the run''s newest line is in the new file, and nothing says that the log stopped' (@($now | Where-Object { $_ -match 'settings changed what=iconSize' }).Count -eq 1 -and @($now + @(Get-Content $Prev -Encoding UTF8) | Where-Object { $_ -match 'size limit reached' }).Count -eq 0) "lines in the new file: $($now.Count); last: $($now[-1])"

Case '2 a problem report has the newest lines'
$fi = FeedbackInfo 80
$log = "$($fi.log)"
$heads = @($log -split "`n" | Where-Object { $_ -match '^--- ' })
Check 'the form''s log holds the newest line' ($log -match 'settings changed what=iconSize') "$($log.Length) characters; headings: $($heads -join ' / ')"
Check 'the part before the new file stands under its own heading, not as a previous run' ($log -match '--- this run, before its log went on in a new file ---' -and $log -notmatch '--- previous run' -and $log -match 'process started') ($heads -join ' / ')
$env:PECOFENCE_SHARE_LOG_BYTES = $null
PfQuit
