# 插件的媒体接口 with a stand-in player (assets/media-standin.ps1: a window that publishes a media
# session of its own, with chosen texts or with nothing published). A player that is the current
# session and has published nothing (foobar2000 before its first song) shows as a player without
# texts, with its buttons, as in Windows' media flyout, and the song of the session before does
# not stay, also after that session has ended (0.5.0 to 0.5.6: every read failed, once a second,
# and the fence kept the old song for good). Then a song with an artist and no title, a title, a
# pause, and the stand-in ends. The now-playing plugin of assets/now-playing. Either build.
#   run.sh scripts/wintest/tests/plugin-media-standin.ps1
$Kit = 'C:\pf\kit\assets'
$Page = "$PfRun\media-page"
$EdgeExe = "${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe"
function Rows() { return @((FenceOut $script:Now) -split "`n") }
function WaitOut($pattern, $sec = 10) {
  for ($k = 0; $k -lt $sec * 4; $k++) { if ((FenceOut $script:Now) -match $pattern) { return $true }; Start-Sleep -Milliseconds 250 }
  return $false
}
# The fence no longer shows `pattern`, within `sec` seconds.
function WaitGone($pattern, $sec = 10) {
  for ($k = 0; $k -lt $sec * 4; $k++) { if ((FenceOut $script:Now) -notmatch $pattern) { return $true }; Start-Sleep -Milliseconds 250 }
  return $false
}
# What the stand-in publishes from now on; true once it has.
function StandIn($json) {
  Remove-Item "$PfRun\standin.ready" -ErrorAction SilentlyContinue
  Set-Content "$PfRun\standin.json" $json -Encoding UTF8
  for ($k = 0; $k -lt 60 -and -not (Test-Path "$PfRun\standin.ready"); $k++) { Start-Sleep -Milliseconds 250 }
  return (Test-Path "$PfRun\standin.ready")
}
function CellRects($w) {
  $v = DumpVal $w 'script_cells'
  if (-not $v -or $v -eq '-') { return @() }
  return @($v -split ';' | ForEach-Object {
    $pair = $_ -split ':'; $n = $pair[1] -split ','
    [pscustomobject]@{ i = [int]$pair[0]; l = [double]$n[0]; t = [double]$n[1]; r = [double]$n[2]; b = [double]$n[3] }
  })
}
# Clicks button `cell` (0 previous, 1 play or pause, 2 next) of the fence as drawn now.
function ClickButton($cell) {
  $w = DumpOf 'Now playing' 5
  $r = @(CellRects $w | Where-Object { $_.i % 100 -eq $cell }) | Select-Object -Last 1
  if (-not $r) { Log "no cell $cell in $(DumpVal $w 'script_cells')"; return $false }
  $sc = [double](DumpVal $w 'content_y') / 36.0
  $x = [int]($w.l + [double](DumpVal $w 'content_x') + ($r.l + $r.r) / 2 * $sc)
  $y = [int]($w.t + [double](DumpVal $w 'content_y') + ($r.t + $r.b) / 2 * $sc)
  [G]::Click($x, $y); Start-Sleep -Milliseconds 600; ParkMouse
  return $true
}
function FenceShot($name) {
  $w = DumpOf 'Now playing' 5
  if (-not $w) { return }
  ParkMouse; Start-Sleep -Milliseconds 500
  (Crop $name ($w.l - 10) ($w.t - 10) ($w.r - $w.l + 20) ($w.b - $w.t + 20)).Dispose()
}
function Buttons() { return @(CellRects (DumpOf 'Now playing' 5)).Count }

Case 'setup: the plugin in a fence, nothing playing'
CloseWindows
Get-Process msedge -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
PfPlacePlugin "$Kit\now-playing" 'now-playing'
PfStart -Lang en -Script (DumpScript 400 30 3000)
ClearFences | Out-Null
$script:Now = PfPluginFence 'Now playing' '80,60,300,440' 'now-playing'
Check 'the fence shows Nothing is playing' (WaitOut '^Nothing is playing' 15) (FenceOut $script:Now)

Case 'Edge''s song, paused; then a player that has published nothing is in front'
New-Item -ItemType Directory -Force $Page | Out-Null
Copy-Item "$Kit\media-page\*" $Page -Force
# Three minutes of silence (16-bit mono, 8 kHz).
$rate = 8000; $n = $rate * 180 * 2; $wav = New-Object byte[] (44 + $n)
$parts = @(@(0, [Text.Encoding]::ASCII.GetBytes('RIFF')), @(4, [BitConverter]::GetBytes([int](36 + $n))), @(8, [Text.Encoding]::ASCII.GetBytes('WAVEfmt ')),
  @(16, [BitConverter]::GetBytes([int]16)), @(20, [BitConverter]::GetBytes([int16]1)), @(22, [BitConverter]::GetBytes([int16]1)),
  @(24, [BitConverter]::GetBytes([int]$rate)), @(28, [BitConverter]::GetBytes([int]($rate * 2))), @(32, [BitConverter]::GetBytes([int16]2)),
  @(34, [BitConverter]::GetBytes([int16]16)), @(36, [Text.Encoding]::ASCII.GetBytes('data')), @(40, [BitConverter]::GetBytes([int]$n)))
foreach ($p in $parts) { [Array]::Copy($p[1], 0, $wav, $p[0], $p[1].Length) }
[IO.File]::WriteAllBytes("$Page\tone.wav", $wav)
$url = 'file:///' + ($Page -replace '\\', '/') + '/play.html'
Start-Process $EdgeExe -ArgumentList @('--no-first-run', '--no-default-browser-check', "--user-data-dir=$PfRun\edge-media", '--autoplay-policy=no-user-gesture-required', '--window-position=760,60', '--window-size=640,420', $url) | Out-Null
Check 'the fence shows what Edge plays' (WaitOut 'PecoFence test tone' 30) (FenceOut $script:Now)
# Paused, so that the stand-in, which plays, is the session Windows names (the one that plays).
$clicked = ClickButton 1
Check 'the fence''s button pauses Edge' ($clicked -and (WaitOut '(?m)^Paused · ' 8)) (FenceOut $script:Now)
FenceShot 'edge-song-paused'
Remove-Item "$PfRun\standin.stop", "$PfRun\standin.ready" -ErrorAction SilentlyContinue
Set-Content "$PfRun\standin.json" '{ "noprops": true }' -Encoding UTF8
$script:Player = Start-Process powershell -ArgumentList @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-STA', '-File', "$Kit\media-standin.ps1") -WindowStyle Hidden -PassThru
for ($k = 0; $k -lt 80 -and -not (Test-Path "$PfRun\standin.ready"); $k++) { Start-Sleep -Milliseconds 250 }
Check 'the stand-in has its session, nothing published' (Test-Path "$PfRun\standin.ready") "$(Get-Content "$PfRun\standin-errors.txt" -Raw -ErrorAction SilentlyContinue)"
$gone = WaitGone 'PecoFence test tone' 10
Check 'the fence leaves Edge''s song for the player in front' $gone ((Rows) -join ' / ')
$r = Rows
Check 'that player shows without texts and with the three buttons' ($gone -and $r[0] -eq '…' -and (Buttons) -eq 3) "rows=$($r -join ' / ') buttons=$(Buttons)"
FenceShot 'player-without-texts'
Get-Process msedge -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Seconds 4
Check 'Edge has ended: its song is not in the fence' ((FenceOut $script:Now) -notmatch 'PecoFence test tone') ((Rows) -join ' / ')
$said = @(Get-Content (PfLogPath) | Where-Object { $_ -match 'INFO.*media session: the current player''s media properties cannot be read' })
$failed = @(Get-Content (PfLogPath) | Where-Object { $_ -match 'media session not read this time' })
Check 'the log says it once, and no read failed' ($said.Count -eq 1 -and $failed.Count -eq 0) "said=$($said.Count) failed reads=$($failed.Count)"

Case 'an artist and no title, a title, a pause'
$ok = StandIn '{ "title": "", "artist": "Stand-in artist", "album": "Stand-in album" }'
Check 'the artist and the album show' ($ok -and (WaitOut '(?m)^Stand-in artist · Stand-in album$' 8)) ((Rows) -join ' / ')
Check 'the log says the properties are read again' ([bool](PfWaitLog 'media session: the current player''s media properties can be read again' 5)) ''
FenceShot 'artist-no-title'
$ok = StandIn '{ "title": "Stand-in song", "artist": "Stand-in artist" }'
Check 'the title shows' ($ok -and (WaitOut '(?m)^Stand-in song$' 8)) ((Rows) -join ' / ')
$ok = StandIn '{ "title": "Stand-in song", "artist": "Stand-in artist", "status": "Paused" }'
Check 'paused: the fence says so' ($ok -and (WaitOut '(?m)^Paused$' 8)) ((Rows) -join ' / ')

Case 'the stand-in ends: nothing plays'
Set-Content "$PfRun\standin.stop" '1'
if ($script:Player -and -not $script:Player.WaitForExit(8000)) { Stop-Process -Id $script:Player.Id -Force -ErrorAction SilentlyContinue }
Check 'Nothing is playing again' (WaitOut '^Nothing is playing' 15) (FenceOut $script:Now)
Check 'no error in the log' ((PfLogErrors).Count -eq 0) ((PfLogErrors) -join ' | ')
