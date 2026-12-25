# The page of a web plugin fence comes within three seconds of every start. In about every eighth start it came
# 5.3 s late: WebView2 (158) waits for Edge's lists of trackers while it makes a plugin's profile, on the
# browser's main thread and for at most 5 s, and in some starts nothing reads the lists. With Settings opened in
# that time the UI thread stood up to 4.8 s (plugin-local-load, 2026-12-24). PecoFence makes its environment
# without tracking prevention since (settings_host.rs, WebEnvironment::options).
# Measured 2026-12-25 on two boxes (Server 2025): 24 of 190 starts before, 0 of 200 after. 40 starts without a
# wait would come by chance once in 200 runs with the fault there.
#   --var Rounds=40
if (-not $Rounds) { $Rounds = 40 }
trap { PfTrap $_; continue }
Case "a web plugin fence at $Rounds starts"
PfPlacePlugin 'C:\pf\kit\assets\webdemo' 'webstart'
PfStart -Lang ''
PfPluginFence 'Web' '700,300,420,300' 'webstart' | Out-Null
Start-Sleep -Seconds 6
$ms = @()
foreach ($n in 1..[int]$Rounds) {
  PfStart -Lang ''
  $t = -1
  for ($i = 0; $i -lt 40 -and $t -lt 0; $i++) {
    $l = @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'web plugin: page loading .*\bms=(\d+)' })
    if ($l.Count) { $l[0] -match '\bms=(\d+)' | Out-Null; $t = [int]$Matches[1] } else { Start-Sleep -Milliseconds 250 }
  }
  $ms += $t
}
$late = @($ms | Where-Object { $_ -lt 0 -or $_ -gt 3000 })
Check 'the page came within 3 s of its fence at every start' ($late.Count -eq 0) "$($late.Count) of $Rounds late; ms (-1: no page): $(@($ms | Sort-Object) -join ' ')"
PfQuit
