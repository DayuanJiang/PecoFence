# The plugin store out of reach (feedback #237, #233, #214): what 设置 › 小工具 says and offers
# when no address answers with the plugin list, and when the list was read once and a plugin's
# files do not come. A named instance with PECOFENCE_PLUGINS_URL: a dead port for the list
# (part A), a local feed that is stopped before the install (part B). Debug build (CDP).
# Usage statistics: the store out of reach is one plugin_store offline event per start, however
# often the page is opened; the install whose files do not come is started and failed.network.
$Feed = 'C:\pf\run\pfeed'
# Nothing listens there: a test run records usage statistics, and an upload fails without harm.
$env:PECOFENCE_USAGE_URL = 'http://127.0.0.1:9'
function TrayOpen() {
  $ctl = [G]::FindWindowW('PecoFence.Control', [NullString]::Value)
  [W]::PostMessageW($ctl, 0x8003, [IntPtr](1500 -bor (830 -shl 16)), [IntPtr](0x7B -bor (1 -shl 16))) | Out-Null
  return (MenuWin 5)
}
# The popup menu whose entries match $regex (a submenu opens as a second #32768 window).
function MenuWith($regex, $sec = 4) {
  for ($i = 0; $i -lt $sec * 10; $i++) {
    foreach ($m in @([W]::Tops('#32768'))) { if ((MenuTexts $m) -match $regex) { return $m } }
    Start-Sleep -Milliseconds 100
  }
  return [IntPtr]::Zero
}
# What the plugin list shows, its lines joined by ' / ', and the texts of its buttons.
function ListText() { return [string](Js "document.getElementById('pluginList').innerText.split('\n').filter(x => x.trim()).join(' / ')") }
function ListButtons() { return [string](Js "[...document.querySelectorAll('#pluginList button')].map(b => b.textContent).join(' | ')") }
function ListClick($text) { return [bool](Js "(() => { const b = [...document.querySelectorAll('#pluginList button')].find(b => b.textContent === '$text'); if (b) b.click(); return !!b; })()") }
function NotRead() { return @(PfLogAll | Where-Object { $_ -match 'plugins: index not read' }).Count }
function PageOpen() { return ((WaitWin 'PecoFence.Settings' 15) -ne [IntPtr]::Zero -and (CdpOpen)) }
function PageClose() {
  $w = [G]::FindWindowW('PecoFence.Settings', [NullString]::Value)
  if ($w -ne [IntPtr]::Zero) { [W]::PostMessageW($w, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null; Start-Sleep -Seconds 1 }
}

if ($Part -ne 'B') {
Case 'A setup: a first run, no address answers with the plugin list'
CloseWindows
$env:PECOFENCE_PLUGINS_URL = 'http://127.0.0.1:9/index.json'
if ($PfDebugBuild) { $env:PECOFENCE_WEBVIEW_ARGS = '--remote-debugging-port=9352' }
PfStart -Lang zh-CN
Check 'A no plugin is installed' (@(PluginFences 'notes').Count -eq 0 -and [bool](PfWaitLog 'plugins: read installed=0 saved_index=false' 5)) ''

Case 'A 新建便签 in the tray menu'
MenuPick '^新建便签' (TrayOpen) | Out-Null
$ok = PageOpen
$line = PfWaitLog 'plugins: index not read' 40
Start-Sleep -Seconds 1
$t = ListText; $b = ListButtons
Shot 'a1-tray-new-note'
Log "A1 list: $t ; buttons: $b"
Check 'A1 the page opens on 小工具 and says in plain words that the store is out of reach, with 重试' ($ok -and [bool]$line -and $t -match '连不上插件商店' -and $t -match '便签' -and $b -match '重试') "list: $t ; buttons: $b"
$n0 = NotRead
$clicked = ListClick '重试'
Start-Sleep -Seconds 8
Check 'A1 重试 asks the addresses again' ($clicked -and (NotRead) -gt $n0) "clicked=$clicked not read: $n0 -> $(NotRead)"
Check 'A1 the message is there again after the retry' ((ListText) -match '连不上插件商店' -and (ListButtons) -match '重试') (ListText)
PageClose

Case 'A 新建便签 in a fence menu'
$f = @(@(PfJson fence list) | Where-Object { $_ -and $_.windowRect -and $_.kind -ne 'inbox' }) | Select-Object -First 1
$r = $f.windowRect
[G]::RClick([int]($r.x + 50), [int]($r.y + 14)); Start-Sleep -Milliseconds 700
$m = MenuWin 5
$p = MenuPoint $m '添加到桌面'
if ($p) { [G]::MoveTo($p[0] - 20, $p[1]); Start-Sleep -Milliseconds 150; [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 900 }
$sub = MenuWith '新建便签'
MenuPick '^新建便签' $sub | Out-Null
$ok = PageOpen
Start-Sleep -Seconds 8
$t = ListText; $b = ListButtons
Shot 'a2-fence-menu-new-note'
Check 'A2 the same message and 重试' ($ok -and $t -match '连不上插件商店' -and $t -match '便签' -and $b -match '重试') "list: $t ; buttons: $b"
PageClose

Case 'A 新建小工具 › 更多插件… in the tray menu'
$m = TrayOpen
$p = MenuPoint $m '新建小工具'
if ($p) { [G]::MoveTo($p[0] - 20, $p[1]); Start-Sleep -Milliseconds 150; [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 900 }
$sub = MenuWith '更多插件'
Log "A3 submenu: $(MenuTexts $sub)"
MenuPick '^更多插件' $sub | Out-Null
$ok = PageOpen
Start-Sleep -Seconds 8
$t = ListText; $b = ListButtons
Shot 'a3-more-plugins'
Check 'A3 the message and 重试' ($ok -and $t -match '连不上插件商店' -and $b -match '重试') "list: $t ; buttons: $b"
PageClose
PfQuit
$pl = @(PfUsageEvents | Where-Object { $_ -like 'plugin*' })
Check 'A usage statistics: the page opened three times and 重试 once are one plugin_store offline, and nothing else about plugins' (($pl -join ',') -eq 'plugin_store offline') ($pl -join ', ')
}

if ($Part -ne 'A') {
Case 'B setup: the list was read once, then the store goes out of reach'
CloseWindows
$seen = @(PfUsageEvents | Where-Object { $_ -like 'plugin*' }).Count
$commit = 'e27'.PadLeft(40, 'a')
$entries = foreach ($id in 'notes', 'clock') {
  $dir = "$Feed\$commit\plugins\$id"; New-Item -ItemType Directory -Force $dir | Out-Null
  Copy-Item "$(PfStandIn $id)\*" $dir
  $m = Get-Content "$dir\plugin.json" -Raw -Encoding UTF8 | ConvertFrom-Json
  $m | Add-Member files @(foreach ($x in Get-ChildItem $dir -File) { [ordered]@{ name = $x.Name; size = $x.Length; sha256 = (Get-FileHash $x.FullName -Algorithm SHA256).Hash.ToLower() } })
  $m
}
[IO.File]::WriteAllText("$Feed\index.json", ([ordered]@{ format = 1; commit = $commit; plugins = @($entries) } | ConvertTo-Json -Depth 8))
$feedProc = PfFeed 8737
$env:PECOFENCE_PLUGINS_URL = 'http://127.0.0.1:8737/index.json'
if ($PfDebugBuild) { $env:PECOFENCE_WEBVIEW_ARGS = '--remote-debugging-port=9352' }
PfStart -Lang zh-CN
MenuPick '^新建便签' (TrayOpen) | Out-Null
$ok = PageOpen
$read = PfWaitLog 'plugins: index read' 20
Start-Sleep -Seconds 2
Check 'B the list is read: 便签 and 时钟 with 安装' ($ok -and [bool]$read -and (ListText) -match '便签' -and (ListButtons) -match '安装') "list: $(ListText)"
Stop-Process -Id $feedProc.Id -Force -ErrorAction SilentlyContinue
Start-Sleep -Seconds 1

Case 'B 安装 while the files do not come'
$i = [int](Js "[...document.querySelectorAll('#pluginList .pl-row')].findIndex(r => r.textContent.startsWith('便签'))")
PageClick '#pluginList .pl-row button' $i; Start-Sleep -Milliseconds 600
PageClick '#plOk'
$fail = PfWaitLog 'plugins: install or update failed' 40
Start-Sleep -Milliseconds 600
$toast = PageToast
Shot 'b1-install-fails'
Log "B1 toast: $($toast | ConvertTo-Json -Compress) ; list: $(ListText) ; buttons: $(ListButtons)"
Check 'B1 the page says the download did not finish' ([bool]$fail -and $toast.error -and $toast.text -match '下载没有完成') "$($toast | ConvertTo-Json -Compress)"
Check 'B1 the row still offers 安装 to try again' ((ListButtons) -match '安装') (ListButtons)
$shared = @(Get-Content (ShareLog) -Encoding UTF8 -ErrorAction SilentlyContinue | Where-Object { $_ -match 'plugins: file not taken from this address' }) | Select-Object -Last 1
Check 'B1 the log sent with feedback keeps which address failed and why' ("$shared" -match 'address=1 reason=no connection status=None error=0x[0-9A-Fa-f]{8}$' -and "$shared" -match 'url=<omitted>') "$shared"

Case 'B the page opened again: the list kept, and the store out of reach'
PageClose
MenuPick '^新建便签' (TrayOpen) | Out-Null
$ok = PageOpen
$line = PfWaitLog 'plugins: index not read' 40
Start-Sleep -Seconds 1
$t = ListText; $b = ListButtons
Shot 'b2-list-kept-store-out-of-reach'
Check 'B2 the rows of the list read before stay, with the message and 重试' ($ok -and [bool]$line -and $t -match '便签' -and $t -match '连不上插件商店' -and $b -match '重试') "list: $t ; buttons: $b"
PageClose
PfQuit
$pl = @(PfUsageEvents | Where-Object { $_ -like 'plugin*' } | Select-Object -Skip $seen)
Check 'B usage statistics: the install is started and failed.network, then the store out of reach is plugin_store offline' (($pl -join ',') -eq 'plugin_install notes.started,plugin_install notes.failed.network,plugin_store offline') ($pl -join ', ')
}
Remove-Item Env:\PECOFENCE_PLUGINS_URL, Env:\PECOFENCE_WEBVIEW_ARGS, Env:\PECOFENCE_USAGE_URL -ErrorAction SilentlyContinue
