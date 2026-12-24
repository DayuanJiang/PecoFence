# What the shadows of white texts hold when nothing is drawn (2026-12-25). 0.5.7 before this: the names of a
# scroll kept their shadows, up to 1024 of them, and a clock with seconds kept two bitmaps of 1 MB each.
trap { PfTrap $_; continue }
Case 'the shadows of a long scroll go at rest'
CloseWindows
$dir = "$PfRun\archive"; New-Item -ItemType Directory -Force $dir | Out-Null
1..300 | ForEach-Object { [IO.File]::WriteAllText("$dir\Report $_ of the year.txt", 'x') }
# The pixels of the fence on the screen, as one text to compare.
function Seen($name) {
  $b = New-Object Drawing.Bitmap 880, 540; $g = [Drawing.Graphics]::FromImage($b); $g.CopyFromScreen(210, 110, 0, 0, $b.Size); $g.Dispose()
  $b.Save("$PfShots\$name.png"); $m = New-Object IO.MemoryStream; $b.Save($m, [Drawing.Imaging.ImageFormat]::Bmp); $b.Dispose()
  return [BitConverter]::ToString([Security.Cryptography.MD5]::Create().ComputeHash($m.ToArray()))
}
PfStart
Pf settings set themeStyle liquidGlass | Out-Null
Pf fence create --portal $dir --rect '200,60,900,600' | Out-Null
Start-Sleep -Seconds 6
$before = LogCount 'caption shadow masks made'
1..45 | ForEach-Object { Wheel 650 400 -1; Start-Sleep -Milliseconds 120 }
ParkMouse
Start-Sleep -Milliseconds 1500
$seen = Seen 'scrolled'
Start-Sleep -Seconds 5
$made = LogCount 'caption shadow masks made'
$last = @(PfLogAll | ForEach-Object { if ($_ -match 'caption shadows no fence shows any more dropped kept=(\d+) dropped=(\d+)') { "$($Matches[1]) $($Matches[2])" } })
$kept = 0; $dropped = 0; foreach ($l in $last) { $k, $d = $l.Split(' '); $kept = [int]$k; $dropped += [int]$d }
Check 'the names have shadows here (white text), and the scroll made new ones' ($made -gt $before + 5) "$before, then $made drawings"
Check 'at rest the shadows of the names scrolled away are gone' ($dropped -ge 150 -and $kept -gt 0 -and $kept -le 140) "kept $kept, dropped $dropped"
# The names in view are drawn again with their shadows as before.
[G]::MoveTo(650, 300); Start-Sleep -Milliseconds 700; ParkMouse; Start-Sleep -Milliseconds 1500
Check 'the fence drawn again looks the same' ((Seen 'again') -eq $seen) ''
PfQuit
