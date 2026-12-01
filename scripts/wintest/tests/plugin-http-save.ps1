# pf.http.save (PR #256): a light plugin saves a picture of a service into its data folder and
# shows it in a row (assets\http-save: the test plugin, and serve.ps1, a stand-in service on
# 127.0.0.1:18731). A PNG and a JPEG are saved byte for byte, with the plugin's header; a redirect
# on the service is followed and stays a save; a redirect to a port the manifest does not declare
# is refused; an HTML page that calls itself image/png, a 404 answer and an answer over 10 MB
# leave no file; a name with a path and a host outside the manifest are refused before any
# request; pf.http.get's options cannot make it a save; the row's image shows; the log names
# each saved and each refused file. A build without pf.http.save (0.5.3 and before) fails the
# first check and all that follow.
$Kit = 'C:\pf\kit\assets\http-save'
$Hr = 'C:\pf\run\http-save'
function WaitOut($regex, $sec = 15) { for ($i = 0; $i -lt $sec * 2; $i++) { if ((FenceOut $script:Fid) -match $regex) { return $true }; Start-Sleep -Milliseconds 500 }; return $false }
function Row([string]$what) { return "$(@((FenceOut $script:Fid) -split "`n" | Where-Object { $_ -match "^$($what): " }) | Select-Object -First 1)".Trim() }
function Same([string]$a, [string]$b) { return (Test-Path $a) -and (Test-Path $b) -and ((Get-FileHash $a).Hash -eq (Get-FileHash $b).Hash) }

Case 'setup: two pictures, the stand-in service, the test plugin in a fence'
CloseWindows
New-Item -ItemType Directory -Force $Hr | Out-Null
$bmp = New-Object Drawing.Bitmap 200, 120
$gfx = [Drawing.Graphics]::FromImage($bmp); $gfx.Clear([Drawing.Color]::FromArgb(255, 0, 255)); $gfx.Dispose()
$bmp.Save("$Hr\pic.png", [Drawing.Imaging.ImageFormat]::Png); $bmp.Save("$Hr\pic.jpg", [Drawing.Imaging.ImageFormat]::Jpeg); $bmp.Dispose()
$srvLog = "$Hr\serve.log"
$srv = Start-Process powershell.exe -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "$Kit\serve.ps1", '-Port', 18731, '-Dir', $Hr, '-Log', $srvLog -WindowStyle Hidden -PassThru
for ($i = 0; $i -lt 40 -and -not (Test-Path $srvLog); $i++) { Start-Sleep -Milliseconds 250 }
Check 'the stand-in service listens' ("$(Get-Content $srvLog -ErrorAction SilentlyContinue)" -match 'listening on 127.0.0.1:18731') "$(Get-Content $srvLog -ErrorAction SilentlyContinue)"
$Data = "$PfApp\config\plugins-data\http-save"
PfPlacePlugin $Kit 'http-save'
PfStart
$script:Fid = PfPluginFence 'Saved pictures' '80,140,620,560' 'http-save'
$ran = WaitOut '(?m)^(done: yes|none: no pf.http.save)' 60
$out = FenceOut $script:Fid
Log "rows: $($out -replace "`n", ' | ')"
Check 'the plugin ran to its end and pf.http.save is there' ($ran -and $out -match '(?m)^done: yes') $out

Case 'pictures are saved byte for byte'
Check 'a PNG: status 200 with an empty body, the data file is the served file' ((Row 'png') -eq 'png: status=200 body=""' -and (Same "$Data\pic.png" "$Hr\pic.png")) (Row 'png')
Check 'the request carried the header the plugin gave' ("$(Get-Content $srvLog)" -match 'GET /pic.png x-test=1') "$(Get-Content $srvLog)"
Check 'a JPEG is saved the same way' ((Row 'jpg') -eq 'jpg: status=200 body=""' -and (Same "$Data\pic.jpg" "$Hr\pic.jpg")) (Row 'jpg')
Check 'a redirect on the service is followed and stays a save' ((Row 'moved') -eq 'moved: status=200 body=""' -and (Same "$Data\moved.png" "$Hr\pic.png")) (Row 'moved')

Case 'what is not saved'
Check 'a redirect to a port the manifest does not declare is refused' ((Row 'away') -match 'refused: .*redirect refused' -and -not (Test-Path "$Data\away.png")) (Row 'away')
Check 'an HTML page that calls itself image/png is refused, no file' ((Row 'page') -match 'refused: .*not a PNG, JPEG, GIF or WebP picture' -and -not (Test-Path "$Data\page.png")) (Row 'page')
Check 'a 404 answer gives its status and no file' ((Row 'missing') -eq 'missing: status=404 body=""' -and -not (Test-Path "$Data\missing.png")) (Row 'missing')
Check 'an answer over 10 MB is refused, no file' ((Row 'big') -match 'refused: ' -and -not (Test-Path "$Data\big.png")) (Row 'big')
Check 'a name with a path is refused before any request' ((Row 'name') -match 'refused: .*a data name' -and -not (Test-Path "$PfApp\config\plugins-data\up.png")) (Row 'name')
Check 'a host outside the manifest is refused' ((Row 'host') -match 'refused: .*example.org in permissions.network') (Row 'host')
Check 'pf.http.get with a save option stays a get: the body comes, no file' ((Row 'get') -match '^get: status=200 body="length \d+"$' -and -not (Test-Path "$Data\get.png")) (Row 'get')
Check 'the data folder holds the three saved pictures and nothing else' ((Row 'files') -eq 'files: moved.png,pic.jpg,pic.png') (Row 'files')
$left = @(Get-ChildItem $Data -Force -ErrorAction SilentlyContinue | ForEach-Object { $_.Name }) -join ','
Check 'no temporary file is left in the data folder' ($left -eq 'moved.png,pic.jpg,pic.png') $left

Case 'the saved picture shows in a row'
ParkMouse; Start-Sleep -Seconds 2
$r = (FenceGet $script:Fid).windowRect
$crop = Crop 'fence' ([int]$r.x) ([int]$r.y) ([int]$r.w) ([int]$r.h)
$pink = 0; foreach ($c in [Px]::Pixels($crop)) { if ((($c -shr 16) -band 255) -gt 200 -and (($c -shr 8) -band 255) -lt 80 -and ($c -band 255) -gt 200) { $pink++ } }
Shot 'saved-picture'
Check 'the fence shows the magenta picture (at least 5,000 of its pixels)' ($pink -ge 5000) "magenta pixels=$pink of $($r.w)x$($r.h)"

Case 'the log names what was saved and what was refused'
$log = @(Get-Content (PfLogPath) -Encoding UTF8)
$saved = @($log | Where-Object { $_ -match 'plugin: a picture saved into its data folder' })
$refused = @($log | Where-Object { $_ -match 'plugin: a downloaded file refused' })
# The kit makes the fence as a script fence and switches it to the plugin, which can start
# main.js twice: each file is counted once.
$names = @($saved | ForEach-Object { if ($_ -match 'file="?([\w.]+)') { $Matches[1] } } | Sort-Object -Unique) -join ','
$refusedNames = @($refused | ForEach-Object { if ($_ -match 'file="?([\w.]+)') { $Matches[1] } } | Sort-Object -Unique) -join ','
Check 'a saved line for each of the three files and for no other' ($names -eq 'moved.png,pic.jpg,pic.png') "saved lines=$($saved.Count) files=$names"
Check 'a refused line for page.png and for no other file' ($refusedNames -eq 'page.png') "refused lines=$($refused.Count) files=$refusedNames"
PfQuit
Stop-Process -Id $srv.Id -Force -ErrorAction SilentlyContinue
