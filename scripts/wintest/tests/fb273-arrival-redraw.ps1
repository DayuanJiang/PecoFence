# Round of 2026-12-02 (found beside feedback #273): a fence sorted by date that stands scrolled
# down gets a new first file. reveal_arrived scrolls the fence to it; with Windows' animations
# off the scroll was set at once and nothing drew the fence, so it went on showing its last rows
# until something else drew it (on 0.5.4: five seconds later still). With animations on the
# glide's frames draw. Both are run here; the screen is read (the words under the icons).
Add-Type -AssemblyName System.Drawing
function Png($name) { $bm = New-Object Drawing.Bitmap 96, 96; $gr = [Drawing.Graphics]::FromImage($bm); $gr.Clear([Drawing.Color]::FromArgb(70, 130, 200)); $gr.Dispose(); $bm.Save((Join-Path $PfDesk $name), [Drawing.Imaging.ImageFormat]::Png); $bm.Dispose() }
function FenceWords($shot) { $r = (FenceGet 'Pics').windowRect; return "$(OcrText $r.x $r.y $r.w $r.h $shot)" }
function LastArrival() { return "$(@(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'new icon in a fence' }) | Select-Object -Last 1)" -replace '^.*? (INFO|DEBUG) ', '' }
# The fence scrolled to its end, the pointer away from it; then a new file, which sorts first.
function Arrival($name, $when, $tag) {
  $r = (FenceGet 'Pics').windowRect
  [G]::MoveTo($r.x + 200, $r.y + 150); Start-Sleep -Milliseconds 600
  for ($k = 0; $k -lt 12; $k++) { Wheel ($r.x + 200) ($r.y + 150) -3; Start-Sleep -Milliseconds 150 }
  Start-Sleep -Seconds 1
  ParkMouse 200 700
  Start-Sleep -Seconds 1
  $before = FenceWords "$tag-before"
  Png "$name.png"
  Start-Sleep -Seconds 3
  $after = FenceWords "$tag-after"
  $line = LastArrival
  Check "$when the fence stood at its end and the new file is its first icon" (($before -replace '[^A-Za-z0-9]', '') -notmatch $name -and $line -match 'index=0 ' -and $line -match 'to=0(\.0)?\b') "before: $before // log: $line"
  # Windows' OCR puts a hyphen or a space into a name now and then: letters and digits only.
  $seen = ($after -replace '[^A-Za-z0-9]', '') -match $name
  $still = @([regex]::Matches($before, 'pic-\d\d') | ForEach-Object { $_.Value } | Where-Object { $after -match $_ }).Count
  Check "$when the fence shows its first row with the new file" ($seen -and $still -eq 0) "words in the fence 3 s after the file came: $after // names of the rows it stood at that still show: $still"
}

Case 'setup: a fence of 40 pictures sorted by date, filled by a rule'
CloseWindows
$anim = [Anim]::Get()
PfStart
Start-Sleep -Seconds 3
ClearFences | Out-Null
Pf fence create --title Pics --rect '900,120,430,270' | Out-Null
Pf rule add --name Pics --type images --to Pics --index 0 | Out-Null
for ($i = 1; $i -le 40; $i++) { Png ("pic-{0:00}.png" -f $i) }
Start-Sleep -Seconds 6
Pf fence set Pics sort date | Out-Null
Start-Sleep -Seconds 2
$n = @(@(PfJson item list --fence Pics) | Where-Object { $_.name -match '^pic-' }).Count
Check 'the rule put the 40 pictures into the fence' ($n -eq 40) "items $n"

Case 'Windows animations off'
[Anim]::Set($false); Start-Sleep -Seconds 1
Arrival 'NEWFILE' 'animations off:' 'off'

Case 'Windows animations on'
[Anim]::Set($true); Start-Sleep -Seconds 1
Arrival 'LATEST' 'animations on:' 'on'

Case 'cleanup'
[Anim]::Set($anim)
PfQuit
Get-ChildItem $PfDesk -Filter 'pic-*.png' | Remove-Item -Force
Remove-Item -LiteralPath (Join-Path $PfDesk 'NEWFILE.png'), (Join-Path $PfDesk 'LATEST.png') -Force -ErrorAction SilentlyContinue
Check 'the pictures are gone and the animations are as they were' ((-not (Test-Path (Join-Path $PfDesk 'NEWFILE.png'))) -and [Anim]::Get() -eq $anim) "animations $([Anim]::Get())"
