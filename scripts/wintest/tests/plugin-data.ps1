# Buttons in a plugin's settings, bytes of files in its data, and a file shown in File Explorer (pull request #376), for a
# web plugin (its page runs the example of docs/PLUGIN-DATA.md) and a light one, made here from assets\plugin-data. A
# button brings the event with its key to the plugin of its fence, also while the fence is rolled up and its page
# suspended; the example copies a picture chosen in Windows' dialog byte for byte; a file is shown only right after a
# click, one for each; a file of a folder that was not picked is refused, one that is open in another program or has a
# second name is shown; a plugin that does not run: the page says so. (Debug build: the settings page is driven by CDP.)
trap { PfTrap $_; continue }
if (-not $PfDebugBuild) { Check 'a debug build' $false 'run.sh --bin target/wintest-bin-debug'; return }
$PfAllowLogErrors = $false
$Assets = 'C:\pf\kit\assets\plugin-data'; $Proj = 'C:\pf\run\proj'
function Button($key, $en) { return @{ key = $key; type = 'action'; label = @{ en = $en } } }
function Place($id, $layer, $buttons, $more, $files) {
  $from = "$PfRun\$id"; New-Item -ItemType Directory -Force $from | Out-Null
  $m = [ordered]@{ id = $id; version = '1.0.0'; api = 3; layer = $layer; name = @{ en = $id }; description = @{ en = 'A test.' }; author = 'Test'; minPecoFence = '0.6.0'; permissions = @{}; settings = @($buttons) }
  if ($layer -eq 'web') { $m.permissions = @{ folders = 'read' } }
  if ($more) { $m.settings += $more }
  [IO.File]::WriteAllText("$from\plugin.json", ($m | ConvertTo-Json -Depth 8), (New-Object Text.UTF8Encoding $false))
  foreach ($f in $files) { Copy-Item "$Assets\$f" $from }
  Set-Content "$from\README.md" "# $id" -Encoding ASCII
  PfPlacePlugin $from $id
}
function WaitOk([scriptblock]$ok, $sec = 12) { for ($k = 0; $k -lt $sec * 4; $k++) { if (& $ok) { return $true }; Start-Sleep -Milliseconds 250 }; return $false }
function DataFile($id, $name) { return "$PfApp\config\plugins-data\$id\$name" }
# The last line of what the page of the web fence wrote down.
function Said() { $p = DataFile 'pd-web' "$web-log.txt"; if (Test-Path $p) { return @(Get-Content $p -Encoding UTF8)[-1] }; return '' }
function Selected() { return (@((New-Object -ComObject Shell.Application).Windows() | ForEach-Object { try { @($_.Document.SelectedItems() | ForEach-Object { $_.Path }) } catch { } }) -join ' ; ') }
function ShownIs($path, $sec = 10) { $ok = WaitOk { (Selected) -eq $path } $sec; $script:Seen = Selected; CloseWindows; return $ok }
# The details of plugin $id in 设置 › 小工具, and button number $i of its fence's settings pressed.
function Details($id) {
  if (-not (Js "!!document.querySelector('.pl-detail[data-plugin=""$id""]')")) { Js "document.querySelector('.pl-row[data-plugin=""$id""] .t').click()" | Out-Null; Start-Sleep -Seconds 1 }
}
function PressButton($id, $i) {
  $script:Cdp = $null; PfSettings | Out-Null; PageClick 'nav a[data-page=tools]'; Start-Sleep -Milliseconds 800; Details $id
  $sel = ".pl-detail[data-plugin=""$id""] .pl-action"
  Js "document.querySelectorAll('$sel')[$i].scrollIntoView({ block: 'center' })" | Out-Null; Start-Sleep -Milliseconds 400
  PageClick $sel $i
}
# A press on button $i (from the bottom, 0 the last) of the web fence's page.
function PageButton($i) { $w = (FenceGet $web).windowRect; [G]::Click([int]($w.x + $w.w / 2), [int]($w.y + $w.h - 24 - 30 * $i)) }

Case 'setup'
CloseWindows
New-Item -ItemType Directory -Force $Proj | Out-Null
$bmp = New-Object Drawing.Bitmap 300, 200; $g = [Drawing.Graphics]::FromImage($bmp); $g.Clear([Drawing.Color]::SeaGreen); $g.Dispose(); $bmp.Save("$Proj\in.png", [Drawing.Imaging.ImageFormat]::Png); $bmp.Dispose()
[IO.File]::WriteAllText("$Proj\report.docx", 'a document')
Place 'pd-web' 'web' @((Button 'importPicture' 'Choose a picture'), (Button 'showPicture' 'Show the picture')) $null @('index.html', 'app.js')
Place 'pd-light' 'light' @((Button 'save' 'Save'), (Button 'show' 'Show')) @{ key = 'big'; type = 'switch'; label = @{ en = 'Big' }; default = $true } @('main.js')
Place 'pd-stops' 'light' @(, (Button 'save' 'Save')) $null @()
Set-Content "$PfApp\config\plugins\pd-stops\1.0.0\main.js" 'throw new Error("stops at once");' -Encoding ASCII
$env:PECOFENCE_WEBVIEW_ARGS = '--remote-debugging-port=9352'
PfStart; CloseNotice | Out-Null; Pf settings set featureTips false | Out-Null; ClearFences | Out-Null
$web = PfPluginFence 'Web' '40,60,380,260' 'pd-web'; $light = PfPluginFence 'Light' '40,360,380,120' 'pd-light'; $stops = PfPluginFence 'Stops' '40,520,380,120' 'pd-stops'
Check 'both plugins run' ((WaitOk { (Said) -eq 'ready' } 30) -and (WaitOk { (FenceOut $light) -match 'ready|timer' })) "page: $(Said); light: $(FenceOut $light)"

Case 'a web plugin: the buttons of its settings'
PressButton 'pd-web' 0
$dlg = WaitWin '#32770' 12; Start-Sleep -Milliseconds 900; Shot 'dialog'
[G]::SetForegroundWindow($dlg) | Out-Null; Start-Sleep -Milliseconds 300; [QS]::SetFileName($dlg, "$Proj\in.png"); Start-Sleep -Milliseconds 300
[L]::PostMessageW($dlg, 0x111, [IntPtr]1, [IntPtr]0) | Out-Null
$cover = DataFile 'pd-web' "$web-cover.png"
$ok = WaitOk { (Test-Path $cover) -and (Get-FileHash $cover).Hash -eq (Get-FileHash "$Proj\in.png").Hash }
Check 'the example of the guide keeps the picture that was chosen, byte for byte' $ok "$(if (Test-Path $cover) { (Get-Item $cover).Length } else { 'no file' }) bytes, chosen $((Get-Item "$Proj\in.png").Length)"
PressButton 'pd-web' 1
Check 'its other button shows the picture in File Explorer' (ShownIs $cover) "selected: $Seen; page: $(Said)"
Pf fence roll $web | Out-Null; Start-Sleep -Seconds 45
$slept = LogCount 'web plugin: hidden page suspended'
PressButton 'pd-web' 1
Check 'also while the fence is rolled up and its page suspended' (ShownIs $cover) "suspended $slept time(s); selected: $Seen; page: $(Said)"
Pf fence unroll $web | Out-Null; Start-Sleep -Seconds 2

Case 'a web plugin: a file is shown after a click'
Js 'window.close()' | Out-Null; $script:Cdp = $null; CloseWindows
$sw = [G]::FindWindowW('PecoFence.Settings', [NullString]::Value); if ($sw -ne [IntPtr]::Zero) { [L]::MoveWindow($sw, 700, 40, 880, 780, $true) | Out-Null }
PageButton 4; Check 'its own file' (ShownIs $cover) "selected: $Seen; page: $(Said)"
$held = [IO.File]::Open("$Proj\report.docx", 'Open', 'ReadWrite', 'Read')
PageButton 3; Check 'a document of the picked folder that another program has open' (ShownIs "$Proj\report.docx") "selected: $Seen; page: $(Said)"
$held.Close(); cmd /c mklink /H "$Proj\copy.docx" "$Proj\report.docx" | Out-Null
PageButton 3; Check 'and one with a second name on the disk' (ShownIs "$Proj\report.docx") "selected: $Seen; page: $(Said)"
PageButton 2; Check 'a file of a folder that was not picked is refused' ((WaitOk { (Said) -match '^other refused: .*not inside a folder' }) -and -not (Selected)) (Said)
PageButton 1; Check 'one and a half seconds after the click it is refused' ((WaitOk { (Said) -match '^late refused: .*click' }) -and -not (Selected)) (Said)
PageButton 0; $ok = ShownIs $cover; $log = @(Get-Content (DataFile 'pd-web' "$web-log.txt") -Encoding UTF8)
Check 'one click shows one file' ($ok -and $log -contains 'first shown' -and @($log -match '^second refused').Count -eq 1) "selected: $Seen; $(@($log | Select-Object -Last 2) -join ' | ')"

Case 'a light plugin'
Check 'a timer may not show a file' (WaitOk { (FenceOut $light) -match 'timer: .*click' }) (FenceOut $light)
PressButton 'pd-light' 0
$dot = DataFile 'pd-light' "$light-dot.png"
Check 'a button of its settings: the bytes are kept and come back, and no button is in pf.settings' ((WaitOk { (FenceOut $light) -eq 'saved iVBORw0KGgo= {"big":true}' }) -and ([IO.File]::ReadAllBytes($dot) -join ' ') -eq '137 80 78 71 13 10 26 10') "$(FenceOut $light); $(if (Test-Path $dot) { [IO.File]::ReadAllBytes($dot) -join ' ' })"
PressButton 'pd-light' 1; Check 'the other one shows the file' (ShownIs $dot) "selected: $Seen; $(FenceOut $light)"
$r = (FenceGet $light).windowRect; [G]::Click([int]$r.x + 60, [int]$r.y + 50); Check 'and so does a click on its row' (ShownIs $dot) "selected: $Seen; $(FenceOut $light)"

Case 'a plugin that does not run'
PressButton 'pd-stops' 0
$ok = WaitOk { (PageToast).on } 6; $t = PageToast; Shot 'stopped'
Check 'the page says that it does not run' ($ok -and "$($t.text)" -match 'Start the plugin first') "$($t.text)"
