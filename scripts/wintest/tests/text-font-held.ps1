# The start while Windows keeps the open of a font's file waiting, as an antivirus or a busy disk does right
# after a sign-in. The first time a process shapes a text with a font, DirectWrite opens that font's file
# itself (for the tables its shaping library asks for); PecoFence did that inside the first fence's title, on the
# UI thread: 0.9 s on a Windows 10 PC that had just signed in. A thread lays the fences' titles out now (and the
# icons' names after them), the fonts' files are opened there, and the start goes on to the fences when the
# titles are laid out, with the message loop running meanwhile, or after 2 s without them. What a person sees is
# the same: the fences come when the font is there.
# The steps set PecoFence's font (设置 → 外观 → 字体) to a font of Windows that no program has open as a rule,
# quit, hold the next open of that font's file with an oplock (assets\hold-open.ps1) and start PecoFence again.
#   Part=short  the open held 1.5 s (--var HoldMs=...): the UI thread does not wait, the start waits for the titles
#   Part=long   the open held 10 s (--var LongMs=...): the start waits its limit of 2 s and goes on; the first
#               drawing then opens the file itself, as it did before the thread (the stall of that stretch is
#               marked as expected), and the fences are there when the file opens
#   Part=other  a debug build, PecoFence's own fonts: the texts' thread lays one more text out in the held font
#               (PECOFENCE_TEST_TEXT_FONT), which no fence draws with: the fences come as on any start and the
#               UI thread's texts do not wait for that thread
# One row a part in text-font-held.txt and the job's log.
#   run.sh text-font-held.ps1 [--var Part=short,long] [--var HoldMs=1500] [--var LongMs=10000]
trap { PfTrap $_; continue }
if (-not $Part) { $Part = 'short,long' }
if (-not (Get-Variable HoldMs -ErrorAction SilentlyContinue)) { $HoldMs = '1500' }
if (-not (Get-Variable LongMs -ErrorAction SilentlyContinue)) { $LongMs = '10000' }
$HoldMs = [int]$HoldMs; $LongMs = [int]$LongMs
$script:TfRows = @()
$fonts = @(
  @{ family = 'Gabriola'; file = 'Gabriola.ttf' },
  @{ family = 'Ink Free'; file = 'Inkfree.ttf' },
  @{ family = 'Javanese Text'; file = 'javatext.ttf' },
  @{ family = 'Bahnschrift'; file = 'bahnschrift.ttf' })
$font = $fonts | Where-Object { Test-Path "$env:WINDIR\Fonts\$($_.file)" } | Select-Object -First 1
function TfRow([string]$row) { Log $row; $script:TfRows += $row }
# The start with the font's file held $ms: what the log says of it.
function TfStart([int]$ms, [string]$why) {
  $held = "$env:WINDIR\Fonts\$($font.file)"
  $out = "$PfRun\hold-font.txt"
  Remove-Item $out -ErrorAction SilentlyContinue
  Start-Process powershell -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', 'C:\pf\kit\assets\hold-open.ps1', '-Path', $held, '-HoldMs', "$ms", '-WaitSec', '40', '-Out', $out -WindowStyle Hidden
  for ($i = 0; $i -lt 150 -and -not (Test-Path $out); $i++) { Start-Sleep -Milliseconds 100 }
  $armed = "$(Get-Content $out -ErrorAction SilentlyContinue | Select-Object -First 1)"
  if ($why) { PfStallBegin $why }
  PfStart -Lang ''
  $null = PfWaitLog 'startup done ms=' ([int]($ms / 1000) + 30)
  Start-Sleep -Milliseconds ($ms + 3000)
  if ($why) { PfStallEnd }
  $t = (Get-Content (PfLogPath) -Encoding UTF8 -ErrorAction SilentlyContinue) -join "`n"
  $r = @{ armed = $armed }
  $r.hold = @(Get-Content $out -ErrorAction SilentlyContinue | ForEach-Object { ($_ -replace '^\S+\s+', '') -replace ':.*', '' }) -join ', '
  $r.stalls = @([regex]::Matches($t, 'UI thread responding again ms=(\d+)') | ForEach-Object { [int]$_.Groups[1].Value })
  $r.longest = 0.0; foreach ($x in [regex]::Matches($t, 'slow message ms=([\d.]+)')) { $v = [double]$x.Groups[1].Value; if ($v -gt $r.longest) { $r.longest = $v } }
  $r.done = if ($t -match 'startup done ms=(\d+) waited_ms=(\d+)') { [int]$Matches[1] } else { -1 }
  $r.waited = if ($t -match 'startup done ms=\d+ waited_ms=(\d+)') { [int]$Matches[1] } else { -1 }
  $r.titles = if ($t -match "the fences' titles laid out on a thread of their own texts=(\d+) ms=([\d.]+)") { "$($Matches[1]) titles in $([int][double]$Matches[2]) ms" } else { 'no line' }
  $r.went = if ($t -match 'start: the texts are laid out, the start goes on since_asked_ms=(\d+)') { [int]$Matches[1] } else { -1 }
  $r.limit = if ($t -match 'start: the texts are not laid out within the limit; the start goes on.* since_asked_ms=(\d+)|since_asked_ms=(\d+) .*start: the texts are not laid out within the limit') { [int]"$($Matches[1])$($Matches[2])" } else { -1 }
  $r.other = if ($t -match "the test's font laid out on the texts' thread") { if ($t -match "family=\S+ ms=([\d.]+) .*the test's font|the test's font laid out on the texts' thread.* ms=([\d.]+)") { [int][double]"$($Matches[1])$($Matches[2])" } else { 0 } } else { -1 }
  $r.fences = @([W]::Tops('PecoFence.Fence') | Where-Object { [G]::IsWindowVisible($_) }).Count
  $r.text = "the hold: $armed; then: $($r.hold) | the UI thread's longest message: $([int]$r.longest) ms; records of a UI thread that did not answer: $($r.stalls.Count) ($($r.stalls -join ', ') ms) | the start's own time $($r.done) ms, waited $($r.waited) ms with the message loop running | the thread laid out $($r.titles); the start went on $($r.went) ms after it first asked (at the limit: $($r.limit)) | fences on screen: $($r.fences)"
  return $r
}
if (-not $font) {
  TfRow 'skipped: this Windows has none of the fonts the steps know (Gabriola, Ink Free, Javanese Text, Bahnschrift)'
} else {
  Get-ChildItem -LiteralPath $PfDesk -Filter 'tf-*' -ErrorAction SilentlyContinue | Remove-Item -Force -ErrorAction SilentlyContinue
  foreach ($i in 1..4) { [IO.File]::WriteAllText("$PfDesk\tf-doc$i.txt", "x $i") }
  if ($Part -match 'short|long') {
    Case "PecoFence's font is $($font.family)"
    PfStart -Lang ''
    $null = PfWaitLog 'startup done ms=' 30
    Start-Sleep -Seconds 2
    Pf settings set font $font.family | Out-Null
    Start-Sleep -Seconds 2
    $set = "$((PfJson settings get).font)"
    Check 'the font is set' ($set -eq $font.family) "set: '$set'"
    PfQuit
    Start-Sleep -Seconds 2
  }
  if ($Part -match 'short') {
    Case "the start while the open of the fences' font file is held $HoldMs ms"
    $r = TfStart $HoldMs ''
    TfRow "short, $($font.file) held $HoldMs ms | $($r.text)"
    Check 'the hold was armed and broken by an open of the font file' ($r.armed -match 'armed' -and $r.hold -match 'broke' -and $r.hold -match 'released after') "$($r.armed); $($r.hold)"
    Check "the UI thread does not wait for the font's file (it stood the held time inside the first fence's title)" ($r.stalls.Count -eq 0 -and $r.longest -lt 300) "longest message $([int]$r.longest) ms; records: $($r.stalls -join ', ')"
    Check 'the start waits for the titles with the message loop running, and the fences are there' ($r.done -ge 0 -and $r.done -lt 1000 -and $r.waited -ge ($HoldMs * 0.7) -and $r.went -ge ($HoldMs * 0.7) -and $r.fences -gt 0) "the start's own time $($r.done) ms, waited $($r.waited) ms; went on after $($r.went) ms; fences $($r.fences)"
    PfQuit
    Start-Sleep -Seconds 2
  }
  if ($Part -match 'long') {
    Case "the start while the open of the fences' font file is held $LongMs ms: the start goes on at its limit"
    $r = TfStart $LongMs "the font's file is held $LongMs ms: after the start's limit the first drawing opens it itself, as before the texts' thread"
    TfRow "long, $($font.file) held $LongMs ms | $($r.text)"
    Check 'the hold was armed and broken by an open of the font file' ($r.armed -match 'armed' -and $r.hold -match 'broke' -and $r.hold -match 'released after') "$($r.armed); $($r.hold)"
    Check 'the start waits its limit with the message loop running and goes on without the titles' ($r.limit -ge 1900 -and $r.limit -le 3000 -and $r.waited -ge 1900 -and $r.waited -le 3000) "went on at the limit after $($r.limit) ms; waited $($r.waited) ms"
    Check 'the fences are there when the file is open, as before the thread' ($r.fences -gt 0 -and $r.done -ge 0 -and ($r.done + $r.waited) -ge ($LongMs * 0.8) -and ($r.done + $r.waited) -le ($LongMs + 3000)) "the start's own time $($r.done) ms after waiting $($r.waited) ms; fences $($r.fences); the UI thread stood $($r.stalls -join ', ') ms"
    PfQuit
    Start-Sleep -Seconds 2
  }
  if ($Part -match 'short|long') {
    PfStart -Lang ''
    $null = PfWaitLog 'startup done ms=' 30
    Pf settings set font null | Out-Null
    Start-Sleep -Seconds 1
    PfQuit
  }
  if ($Part -match 'other') {
    Case "a font no fence draws with is held $LongMs ms on the texts' thread"
    if (PfAlive) { PfQuit }
    $env:PECOFENCE_TEST_TEXT_FONT = $font.family
    $r = TfStart $LongMs ''
    Remove-Item Env:\PECOFENCE_TEST_TEXT_FONT
    TfRow "other, $($font.file) held $LongMs ms on the texts' thread | $($r.text) | the thread's text in that font took $($r.other) ms"
    Check "the hold was armed and broken by the texts' thread" ($r.armed -match 'armed' -and $r.hold -match 'broke' -and $r.other -ge ($LongMs * 0.8)) "$($r.armed); $($r.hold); the thread's text in that font: $($r.other) ms"
    Check "the fences come as on any start: neither the start nor the UI thread's texts wait for that thread" ($r.stalls.Count -eq 0 -and $r.longest -lt 300 -and $r.done -ge 0 -and $r.done -lt 1000 -and $r.waited -lt 500 -and $r.fences -gt 0) "longest message $([int]$r.longest) ms; records: $($r.stalls -join ', '); the start's own time $($r.done) ms, waited $($r.waited) ms; fences $($r.fences)"
    PfQuit
  }
  Get-ChildItem -LiteralPath $PfDesk -Filter 'tf-*' -ErrorAction SilentlyContinue | Remove-Item -Force -ErrorAction SilentlyContinue
}
[IO.File]::WriteAllLines("$PfRun\text-font-held.txt", [string[]]$script:TfRows)
Copy-Item "$PfRun\text-font-held.txt" "$PfShots\text-font-held.txt" -ErrorAction SilentlyContinue
