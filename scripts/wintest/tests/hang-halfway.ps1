# The hang watch's record of a stall has the UI thread's stack halfway to the limit beside the one at the
# limit (round 2026-12-07: a stall that ends just over the limit is over when the stack at the limit is taken,
# and its record named what ran after it). A debug build: the test script's "stall 450" keeps the UI thread
# 450 ms; the record has both stacks, and both name the program.
trap { PfTrap $_; continue }
Case 'a stall of 450 ms: both stacks in the record'
CloseWindows
PfStallBegin 'the test script stalls the UI thread 450 ms'
PfStart -Lang en -Script @('sleep 5000', 'stall 450', 'sleep 3600000')
Start-Sleep -Seconds 9
PfStallEnd
$log = @(Get-Content (PfLogPath) -Encoding UTF8)
$i = [array]::IndexOf($log, @($log -match 'UI thread not responding')[0])
$rec = if ($i -ge 0) { @($log[$i..([math]::Min($i + 400, $log.Count - 1))]) } else { @() }
$end = @($rec -match 'UI thread responding again ms=(\d+)')[0]
$h = [array]::IndexOf($rec, @($rec -match 'UI thread stack halfway to the limit')[0])
$a = [array]::IndexOf($rec, @($rec -match 'hangwatch: UI thread stack stack=')[0])
$count = { param($from) $n = 0; for ($k = $from; $k -ge 0 -and $k -lt $rec.Count; $k++) { if ($k -gt $from -and $rec[$k] -match '^\d{4}-') { break }; if ($rec[$k] -match 'pecofence\.exe\+0x') { $n++ } }; $n }
$atLimit = & $count $a; $half = & $count $h
$said = "record found: $($i -ge 0); '$("$end" -replace '^.*hangwatch: ', '')'; frames of pecofence.exe in the stack at the limit: $atLimit, in the stack halfway: $half; the halfway line: '$("$($rec[[math]::Max($h, 0)])" -replace '^.*hangwatch: ', '' -replace 'stack=.*$', '')'"
Log "RESULT $said"
Check 'the stall has a record with the stack at the limit' ($i -ge 0 -and $atLimit -ge 1) $said
Check 'the record has the stack halfway to the limit too, taken after half the limit' ($h -gt 0 -and $half -ge 1 -and "$($rec[$h])" -match "at_ms=$([int]($GuardMs / 2))\b") $said
Case 'end'
PfQuit
