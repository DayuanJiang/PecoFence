# Stress round 2026-11-27, motion pass on the merged build (st-motion): one part per fix, each with a
# check that fails on a2d7ddd3 and a short recording (shots\rec-motion-NN, for scripts/wintest/mkanim.py).
#   W  motion-01  after a wheel notch the hover highlight goes at once to the icon the glide brings
#                 under the pointer (it stayed on the icon that scrolls away until the glide had ended)
# run.sh [--bin <build>] scripts/wintest/tests/stress-motion.ps1 [--var Part=W]   (default: all, under a minute)
if (-not $Part) { $Part = 'W' }
. C:\pf\kit\rec.ps1
trap { PfTrap $_; continue }
function SmOn($p) { return ($Part -match $p) }
# The app's log lines written after byte $pos, each with its time of day in ms.
function SmLogFrom($pos) {
  $fs = [IO.File]::Open((PfLogPath), 'Open', 'Read', 'ReadWrite'); $fs.Position = $pos
  $sr = New-Object IO.StreamReader($fs, [Text.Encoding]::UTF8); $buf = $sr.ReadToEnd(); $sr.Close()
  $out = @()
  foreach ($l in ($buf -split "`n")) {
    if ($l -match '^\d{4}-\d\d-\d\dT(\d\d):(\d\d):(\d\d\.\d+)Z\s+\w+\s+(.*)$') {
      $out += [pscustomobject]@{ ms = ([int]$Matches[1] * 3600 + [int]$Matches[2] * 60 + [double]$Matches[3]) * 1000.0; text = $Matches[4] }
    }
  }
  return $out
}
function SmLogPos() { return (Get-Item (PfLogPath)).Length }

Case 'setup'
CloseWindows
[Anim]::Set($true)
$SmF = '滚动'
$names = @(1..40 | ForEach-Object { "动{0:D2} 文件.txt" -f $_ })
foreach ($n in $names) { Set-Content -LiteralPath (Join-Path $PfDesk $n) -Value 'motion' -Encoding ASCII }
PfStart -Lang 'zh-CN'
Start-Sleep -Seconds 2
ClearFences
Pf fence create --title $SmF --rect '300,140,430,300' | Out-Null
Start-Sleep -Seconds 1
$paths = @($names | ForEach-Object { Join-Path $PfDesk $_ })
Pf item move @paths --to $SmF | Out-Null
Start-Sleep -Seconds 4
$in = @(@(PfJson item list --fence $SmF) | Where-Object { $_ -and $_.name })
Check 'setup: forty files in a fence that scrolls' ($in.Count -eq 40) "items: $($in.Count)"
$w = (FenceGet $SmF).windowRect

if (SmOn 'W') {
  Case 'W the hover highlight answers a wheel notch at once (motion-01)'
  # The pointer rests on the third icon of the second row; a notch brings the icon below it under the pointer.
  $p = CellPt $SmF 7
  [G]::MoveTo(1250, 720); Start-Sleep -Milliseconds 500
  [G]::MoveTo($p[0] - 3, $p[1] + 2); Start-Sleep -Milliseconds 200; [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 1500
  RecStart 'motion-01' -X ($w.x - 10) -Y ($w.y - 10) -W ($w.w + 20) -H ($w.h + 20) -Fps 30
  Start-Sleep -Milliseconds 500
  $pos = SmLogPos
  RecMark '指针停在图标上不动，滚轮向下滚一格'
  [CW]::Wheel(-1); Start-Sleep -Milliseconds 110
  # The step above ends in the middle of the glide: that frame is the one the clip's sheet shows.
  RecMark '滚动停下'
  Start-Sleep -Milliseconds 1400
  $log = @(SmLogFrom $pos)
  RecStop
  # From the log: when the glide's first frame was drawn, when the hover's fade began, when the glide ended.
  $glide = @($log | Where-Object { $_.text -match 'content draw .* scroll=([0-9.]+)' -and [double]$Matches[1] -gt 0.5 })
  $fade = @($log | Where-Object { $_.text -match 'fill drawn hover=' })
  $end = @($log | Where-Object { $_.text -match 'content draw .* scroll=96\.0' }) | Select-Object -First 1
  $said = @($log | Where-Object { $_.text -match 'wheel: the hover goes to the icon the glide brings under the pointer' }) | Select-Object -First 1
  $t0 = if ($glide.Count) { $glide[0].ms } else { -1 }
  $after = if ($fade.Count -and $t0 -ge 0) { [int]($fade[0].ms - $t0) } else { -1 }
  $took = if ($end -and $t0 -ge 0) { [int]($end.ms - $t0) } else { -1 }
  Check 'W the hover starts to move over with the first frames of the glide' ($after -ge -20 -and $after -lt 60 -and $took -gt 150) "the hover's fade began $after ms after the glide's first frame; the glide took $took ms; log: $(if ($said) { $said.text -replace '^.*wheel: ', '' } else { 'no line about the hover at the wheel' })"
  [G]::MoveTo(1250, 720); Start-Sleep -Milliseconds 400
}

Case 'end'
PfQuit
