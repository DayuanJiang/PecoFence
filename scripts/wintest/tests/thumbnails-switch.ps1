# "Always show icons, never thumbnails" (File Explorer's folder options, View) switched while PecoFence
# runs: the pictures in the fences follow, the ones already shown as well as the ones that come
# later. Before the fix the pictures already shown kept their kind until PecoFence started again,
# so thumbnails and type icons stood side by side.
# Blue pictures: two on the desktop (in a fence), two in a folder shown as a folder fence; one more
# is added after each switch. A blue icon is the picture's thumbnail, anything else its type icon.
# The setting is switched in the folder options window itself (a click on its first box and on OK,
# at their places in a session at 100 %), twice, so the box ends with the setting it had.
trap { PfTrap $_; continue }
Add-Type -AssemblyName System.Drawing
$adv = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced'
function TgSetting() { return [int](Get-ItemProperty $adv -Name IconsOnly -ErrorAction SilentlyContinue).IconsOnly }
function TgPic($path, $fmt) { $b = New-Object Drawing.Bitmap 400, 300; $g = [Drawing.Graphics]::FromImage($b); $g.Clear([Drawing.Color]::FromArgb(40, 160, 220)); $g.Dispose(); $b.Save($path, $fmt); $b.Dispose() }
function TgSwitch() {
  Start-Process rundll32.exe 'shell32.dll,Options_RunDLL 7'
  $h = [IntPtr]::Zero
  for ($i = 0; $i -lt 40 -and $h -eq [IntPtr]::Zero; $i++) {
    Start-Sleep -Milliseconds 250
    foreach ($t in 'File Explorer Options', 'Folder Options') { $w = [G]::FindWindowW('#32770', $t); if ($w -ne [IntPtr]::Zero) { $h = $w } }
  }
  if ($h -eq [IntPtr]::Zero) { Log 'TG no folder options window'; return $false }
  Start-Sleep -Milliseconds 800
  $was = TgSetting
  # The box of the first entry, "Always show icons, never thumbnails", then OK.
  $r = Rect $h
  [G]::Click($r.L + 56, $r.T + 215); Start-Sleep -Milliseconds 500
  [G]::Click($r.L + 174, $r.T + 455)
  for ($i = 0; $i -lt 20 -and ([G]::FindWindowW('#32770', 'File Explorer Options') -ne [IntPtr]::Zero); $i++) { Start-Sleep -Milliseconds 250 }
  Get-Process rundll32 -ErrorAction SilentlyContinue | Stop-Process -Force
  if ((TgSetting) -eq $was) { Log "TG the setting did not change (IconsOnly=$was)"; return $false }
  return $true
}
function TgLook($fence, $name) {
  $p = ItemPt $fence $name
  if (-not $p) { return '?' }
  $b = [Px]::Grab($p[0] - 14, $p[1] - 14, 28, 28); $m = MeanRgb $b; $b.Dispose()
  if ($m[2] -gt $m[0] + 90 -and $m[2] -gt 170) { return 'thumbnail' }
  return 'icon'
}
function TgRow() {
  $t = @()
  foreach ($n in $script:desk) { $t += "$n=$(TgLook 'Box' $n)" }
  foreach ($n in $script:inside) { $t += "$n=$(TgLook 'tg Group' $n)" }
  return ($t -join ' ')
}
# Watches for $sec seconds and logs every change of the row with its time. Returns the last row
# and when it was first seen.
function TgWatch($what, $sec) {
  $sw = [Diagnostics.Stopwatch]::StartNew(); $last = ''; $at = 0.0
  while ($sw.Elapsed.TotalSeconds -lt $sec) {
    $r = TgRow
    if ($r -ne $last) { $at = $sw.Elapsed.TotalSeconds; Log ("TG {0} | {1:N1} s | {2}" -f $what, $at, $r); $last = $r }
    Start-Sleep -Milliseconds 300
  }
  return ("{0} (since {1:N1} s)" -f $last, $at)
}
# Every picture is of the kind the setting asks for: type icons with 1, thumbnails with 0.
function TgFollows($row, $iconsOnly) {
  if ($row -match '=\?') { return $false }
  if ($iconsOnly -eq 1) { return $row -notmatch '=thumbnail' }
  return $row -notmatch '=icon'
}
Case 'thumbnails switched while PecoFence runs'
CloseWindows
Get-Process rundll32 -ErrorAction SilentlyContinue | Stop-Process -Force
$before = TgSetting; $other = 1 - $before
$png = [Drawing.Imaging.ImageFormat]::Png; $jpg = [Drawing.Imaging.ImageFormat]::Jpeg
$dir = "$PfDesk\tg Group"; New-Item -ItemType Directory -Force $dir | Out-Null
TgPic "$PfDesk\tg one.png" $png; TgPic "$PfDesk\tg two.jpg" $jpg; TgPic "$dir\tg three.png" $png; TgPic "$dir\tg four.jpg" $jpg
$script:desk = @('tg one', 'tg two'); $script:inside = @('tg three', 'tg four')
PfStart
Pf settings set featureTips false | Out-Null
ClearFences
Pf fence create --title Box --rect '760,60,560,300' | Out-Null
Pf item move "$PfDesk\tg one.png" "$PfDesk\tg two.jpg" $dir --to Box | Out-Null
Pf fence create --portal $dir --rect '760,400,560,300' | Out-Null
Start-Sleep -Seconds 6
ParkMouse 500 830
Log "TG setting at the start: IconsOnly=$before"
$r0 = TgWatch 'start' 4
# 1. Switched in the folder options.
$done1 = TgSwitch
$r1 = TgWatch "switched to IconsOnly=$other" 12
# A picture that comes after the switch.
TgPic "$PfDesk\tg five.png" $png; Start-Sleep -Seconds 2; Pf item move "$PfDesk\tg five.png" --to Box | Out-Null
$script:desk += 'tg five'
$r1b = TgWatch "IconsOnly=$other, a new picture" 8
Shot 'tg-1-switched'
# 2. Switched back.
$done2 = TgSwitch
$r2 = TgWatch "switched back to IconsOnly=$before" 12
TgPic "$PfDesk\tg six.png" $png; Start-Sleep -Seconds 2; Pf item move "$PfDesk\tg six.png" --to Box | Out-Null
$script:desk += 'tg six'
$r2b = TgWatch "IconsOnly=$before, a new picture" 8
Shot 'tg-2-switched-back'
$said = @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'always show icons, never thumbnails setting changed' }).Count
# 3. After a restart of PecoFence.
PfQuit; Start-Sleep -Seconds 2; PfStart; Start-Sleep -Seconds 8; ParkMouse 500 830
$r3 = TgWatch 'after a restart' 4
PfQuit
if ((TgSetting) -ne $before) { Log "TG the setting is $(TgSetting), was $($before): switched back"; TgSwitch | Out-Null }
Remove-Item "$PfDesk\tg *" -Recurse -Force -ErrorAction SilentlyContinue
Check 'at the start every picture is of the kind the setting asks for' (TgFollows $r0 $before) "IconsOnly=$($before): $r0"
Check 'the folder options window switched the setting, both times' ($done1 -and $done2) "$done1 $done2"
Check 'switched: every picture shown follows' (TgFollows $r1 $other) "IconsOnly=$($other): $r1"
Check 'a picture that comes then is of the same kind' (TgFollows $r1b $other) $r1b
Check 'switched back: every picture shown follows' (TgFollows $r2 $before) "IconsOnly=$($before): $r2"
Check 'a picture that comes then is of the same kind' (TgFollows $r2b $before) $r2b
Check 'the log says so at each switch' ($said -ge 2) "lines: $said"
Check 'after a restart every picture is of the kind the setting asks for' (TgFollows $r3 $before) $r3
