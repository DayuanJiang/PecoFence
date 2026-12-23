# Local web plugins (pull request #300 in its small form): 设置 › 小工具 has 加载本地插件…
# under the store's cards, in 自己写的. The page (nothing above the store, the button under it), a folder
# loaded (the dialog's title, the question with 未经官方审查 and the declared permissions, the
# fence, config.json's plugins.local, the approval file, nothing written into the source), an edit
# of the source (runs after a restart with no new question), a permission added to plugin.json
# (stops until it is loaded again, then the fence has its page at once), what is refused and in
# which words, a plugin that asks for much, a registration that only the configuration lists, 移除,
# a folder put into the plugins folder by hand. With --extra <dir with main-bin\> also: going back
# to 0.5.5 and forward again. Debug build (CDP on the settings page and on the plugins' pages),
# Chinese interface.
#   run.sh --bin target/wintest-bin-debug [--extra <dir>] tests/plugin-local-load.ps1
$Kit = 'C:\pf\kit\assets'
$Lp = 'C:\pf\run\lp'

function PickIn($dlg, $path) {
  [G]::SetForegroundWindow($dlg) | Out-Null; Start-Sleep -Milliseconds 300
  Chord 0x11 0x41; Start-Sleep -Milliseconds 80
  [G]::Type($path); Start-Sleep -Milliseconds 200
  [G]::Press(0x0D); Start-Sleep -Milliseconds 1200
  $b = @(([W]::Buttons($dlg) -split "`n") | Where-Object { $_ -match "`tSelect Folder`t" }) | Select-Object -First 1
  Log "folder picker: $path, button $b"
  if ($b) { $r = ($b -split "`t")[3] -split ','; [G]::Click([int](([int]$r[0] + [int]$r[2]) / 2), [int](([int]$r[1] + [int]$r[3]) / 2)) }
  Start-Sleep -Milliseconds 800
}
function ToolsPage() { $script:Cdp = $null; $ok = PfSettings; PageClick 'nav a[data-page=tools]'; Start-Sleep -Seconds 2; return $ok }
function Cfg() { return (Get-Content "$script:Config\config.json" -Raw -Encoding UTF8 | ConvertFrom-Json) }
function Local($id) { $c = Cfg; if ($c.plugins -and $c.plugins.local) { return $c.plugins.local."$id" }; return $null }
# The question the page shows (the dialog of 安装 / 加载 / 移除), or null.
function Back() {
  return Js "(() => { const g = (i) => document.getElementById(i); if (g('plBack').hidden) return null; return { title: g('plTitle').textContent, by: g('plBy').textContent, does: g('plDoesBox').hidden ? [] : [...document.querySelectorAll('#plDoes li')].map(l => l.textContent), ok: g('plOk').textContent, review: !g('plDoesBox').hidden && !g('plStoreReview').hidden, system: g('plSystem').hidden ? '' : g('plSystemText').textContent }; })()"
}
function WaitBack($sec = 12) { for ($i = 0; $i -lt $sec * 3; $i++) { $b = Back; if ($b) { return $b }; Start-Sleep -Milliseconds 330 }; return $null }
function ToastText($sec = 6) { for ($i = 0; $i -lt $sec * 4; $i++) { $t = PageToast; if ($t.on) { return "$($t.text)" }; Start-Sleep -Milliseconds 250 }; return '' }
function LoadFolder([string]$path) {
  PageClick '#plFolder'
  $dlg = WaitWin '#32770' 8
  if ($dlg -eq [IntPtr]::Zero) { return 'no dialog' }
  $title = [L]::Text($dlg)
  PickIn $dlg $path
  WaitGoneWin '#32770' 5 | Out-Null
  return $title
}
# What the page of plugin $id shows ('no page' when none runs); the settings page is connected again.
function PageOf([string]$id, $sec = 15) {
  $ok = CdpOpen -Url "pecofence-plugin://$id/*" -sec $sec
  $t = 'no page'
  if ($ok) { $t = JsWait "document.getElementById('who') && document.getElementById('who').textContent && (document.getElementById('what').textContent + ' | ' + document.getElementById('who').textContent)" 8 }
  if ([G]::FindWindowW('PecoFence.Settings', [NullString]::Value) -ne [IntPtr]::Zero) { CdpOpen | Out-Null } else { $script:Cdp = $null }
  Log "page of $($id): $t"
  return "$t"
}
function Source([string]$id, [string]$from, [string]$title) {
  $to = "$Lp\$id"
  New-Item -ItemType Directory -Force $to | Out-Null
  Copy-Item "$from\*" $to -Force
  $j = "$to\plugin.json"
  $t = [IO.File]::ReadAllText($j) -replace '"id": "[a-z0-9-]+"', """id"": ""$id"""
  [IO.File]::WriteAllText($j, $t)
  if ($title) { [IO.File]::WriteAllText("$to\index.html", ([IO.File]::ReadAllText("$to\index.html") -replace 'Team dashboard v1', $title)) }
  return $to
}
function Row([string]$id) { return Js "(() => { const r = document.querySelector('.pl-row[data-plugin=""$id""]'); return r ? { text: r.textContent, where: r.parentElement.id } : null; })()" }
function LocalListText() { return "$(Js "document.getElementById('plLocalList') ? document.getElementById('plLocalList').textContent : 'no local list'")" }

Case 'setup'
CloseWindows
if (-not $PfDebugBuild) { Check 'a debug build (CDP on the page)' $false $PfBin; return }
New-Item -ItemType Directory -Force $Lp | Out-Null
$script:Config = "$PfApp\config"
$dash = Source 'teamdash' "$Kit\local-load\teamdash" ''
$greedy = Source 'greedy' "$Kit\local-load\greedy" ''
$light = "$Lp\lightp"; New-Item -ItemType Directory -Force $light | Out-Null; Copy-Item "$Kit\local-load\lightp\*" $light -Force
# A plugin as the store leaves it on disk (the kit's stand-in for an installed store plugin).
PfPlacePlugin "$Kit\webdemo" 'webdemo'
$clash = Source 'webdemo' "$Kit\local-load\teamdash" 'Same id as an installed one'
$env:PECOFENCE_WEBVIEW_ARGS = '--remote-debugging-port=9352'
PfStart -Lang zh-CN
Log "version under test: $((PfJson status).version)"

Case 'the 小工具 page'
$ok = ToolsPage
Js "document.getElementById('plugins').scrollIntoView({ block: 'start' })" | Out-Null
Start-Sleep -Seconds 1
Shot 'small-tools-page'
$lay = Js "(() => { const b = document.getElementById('plFolder'), s = document.getElementById('pluginList'), p = document.getElementById('pluginsPart'); return { text: b.textContent, under: !!(s.compareDocumentPosition(b) & 4), first: p.querySelector('.pl-grid').id, buttons: p.querySelectorAll('#ownMade .card:first-child button:not(#pluginGuide)').length, own: !!document.getElementById('ownScripts'), path: !!document.getElementById('plDefaultPath'), lede: p.querySelector('.page-lede').textContent }; })()"
Log "page: $(ConvertTo-Json $lay -Compress)"
Check 'one button 加载本地插件… stands under the store''s cards, in 自己写的, and nothing above them' ($lay.text -eq '加载本地插件…' -and $lay.under -and $lay.first -eq 'pluginList' -and $lay.buttons -eq 1) (ConvertTo-Json $lay -Compress)
Check 'the page has no list of own scripts and no default path' (-not $lay.own -and -not $lay.path) ''
Check 'the sentence under 插件 says that a local plugin is not reviewed' ("$($lay.lede)" -eq '插件只能做它列出的事。商店插件每个版本都经过检查和审查，本地插件没有。点卡片看详情。') "$($lay.lede)"
$row = Row 'webdemo'
Check 'a plugin in the plugins folder shows among the store''s cards' ($row -and $row.where -eq 'pluginList') (ConvertTo-Json $row -Compress)

Case 'load a local plugin'
# 加载本地插件… opens Windows' folder dialog, which a process of the shell helper shows: the UI thread
# only waits for its answer with its messages handled (inside pecofence.exe the first open on
# a box kept that thread 0.3 to 0.4 s).
$files0 = @(Get-ChildItem $dash -Recurse -Force).Count
$title = LoadFolder $dash
$b = WaitBack
Shot 'small-question'
Log "question: $(ConvertTo-Json $b -Compress -Depth 4)"
Check 'the folder dialog is titled 选择插件所在的文件夹' ("$title" -eq '选择插件所在的文件夹') "$title"
Check 'the question names the plugin, its folder and says it was not reviewed' ($b -and $b.title -eq '加载“Team dashboard”？' -and $b.by -match [regex]::Escape($dash) -and $b.by -match '未经官方审查') "$($b.title) / $($b.by)"
Check 'the question lists what the plugin does and does not claim a review' ($b -and @($b.does).Count -ge 1 -and "$($b.does)" -match 'example\.org' -and -not $b.review) "$($b.does) review=$($b.review)"
PageClick '#plOk'
Start-Sleep -Seconds 4
$text = PageOf 'teamdash'
Shot 'folder-loaded'
Check 'its fence is there and the page runs from the folder' ("$text" -eq 'Team dashboard v1 | teamdash runs' -and @(PluginFences 'teamdash').Count -eq 1) "$text"
$reg = Local 'teamdash'
Check 'config.json has it under plugins.local with its path' ($reg -and $reg.path -eq $dash) (ConvertTo-Json $reg -Compress)
Check 'the approval is kept beside the configuration' (Test-Path "$script:Config\local-plugin-approvals\teamdash.json") "$(Get-Content "$script:Config\local-plugin-approvals\teamdash.json" -Raw -ErrorAction SilentlyContinue)"
Check 'nothing was written into the source folder or copied into plugins' (@(Get-ChildItem $dash -Recurse -Force).Count -eq $files0 -and -not (Test-Path "$script:Config\plugins\teamdash")) ''
$row = Row 'teamdash'
Check 'its card stands in the list under the button' ($row -and $row.where -eq 'plLocalList') (ConvertTo-Json $row -Compress)
Js "document.getElementById('plFolder').scrollIntoView({ block: 'center' })" | Out-Null
Start-Sleep -Seconds 1
Shot 'small-loaded'

Case 'the source is edited: no new question'
[IO.File]::WriteAllText("$dash\index.html", ([IO.File]::ReadAllText("$dash\index.html") -replace 'v1', 'v2 (edited after the approval)'))
[IO.File]::WriteAllText("$dash\app.js", ([IO.File]::ReadAllText("$dash\app.js") -replace ' runs', ' runs new code'))
PfQuit
PfStart -Lang zh-CN
Start-Sleep -Seconds 3
$text = PageOf 'teamdash' 25
Check 'after a restart the edited page and script run, with no question' ("$text" -eq 'Team dashboard v2 (edited after the approval) | teamdash runs new code') "$text"

Case 'a permission is added to plugin.json'
[IO.File]::WriteAllText("$dash\plugin.json", ([IO.File]::ReadAllText("$dash\plugin.json") -replace '"network"', '"clipboard": "read", "network"'))
PfQuit
PfStart -Lang zh-CN
Start-Sleep -Seconds 4
$text = PageOf 'teamdash' 8
Check 'after a restart the plugin does not run' ("$text" -eq 'no page') "$text"
$ok = ToolsPage
Js "document.getElementById('plugins').scrollIntoView({ block: 'start' })" | Out-Null
Start-Sleep -Seconds 1
$ll = LocalListText
Shot 'permission-changed'
Check 'the page asks to choose its folder again' ("$ll" -match '请重新选择本地插件 teamdash 的文件夹') "$ll"
$title = LoadFolder $dash
$b = WaitBack
Shot 'permission-question'
Check 'loading it again asks with the new permission in the list' ($b -and "$($b.does)" -match '剪贴板') "$($b.does)"
PageClick '#plOk'
Start-Sleep -Seconds 4
$text = PageOf 'teamdash'
Check 'and it runs again in the same fence' ("$text" -like 'Team dashboard v2*' -and @(PluginFences 'teamdash').Count -eq 1) "$text fences=$(@(PluginFences 'teamdash').Count)"

Case 'what is refused'
# (A light plugin loads since 0.5.7: tests\plugin-local-light.ps1. Here its folder asks for a PecoFence
# that does not exist yet.)
[IO.File]::WriteAllText("$light\plugin.json", ([IO.File]::ReadAllText("$light\plugin.json") -replace '"minPecoFence": "0.4.0"', '"minPecoFence": "99.0.0"'))
LoadFolder $light | Out-Null
$t1 = ToastText
Shot 'refused-newer'
Check 'a plugin that needs a newer PecoFence is refused with a message' ("$t1" -ne '' -and -not (WaitBack 1)) "$t1"
Check 'that message is in the interface language (Chinese) and names the version it needs' ("$t1" -notmatch 'Select a WebView plugin' -and "$t1" -match '这个插件需要 PecoFence 99\.0\.0 或更新的版本') "$t1"
Start-Sleep -Seconds 4
LoadFolder $clash | Out-Null
$t2 = ToastText
Check 'a folder with the id of an installed store plugin is refused' ("$t2" -ne '' -and -not (WaitBack 1)) "$t2"
Start-Sleep -Seconds 4
LoadFolder 'C:\pf\run' | Out-Null
$t3 = ToastText
Check 'a folder without a plugin.json is refused' ("$t3" -ne '' -and -not (WaitBack 1)) "$t3"
Start-Sleep -Seconds 4
# A folder with a plugin.json and its page but no README.md: the notice names the file, where it had only
# Windows' words for a file that is not found.
$nr = "$Lp\noreadme"
New-Item -ItemType Directory -Force $nr | Out-Null
Copy-Item "$Kit\webdemo\plugin.json", "$Kit\webdemo\index.html" $nr
LoadFolder $nr | Out-Null
$t4 = ToastText
Check 'a folder without a README.md is refused and the notice names the file' ("$t4" -match 'README\.md' -and -not (WaitBack 1)) "$t4"
Start-Sleep -Seconds 4
# Feedback #375: the log of a problem report said "local plugin not loaded why=<omitted>". The shareable log
# now has the reason of each refusal.
$said = @(Get-Content ((PfLogPath) -replace '\.log$', '.share.log') -Encoding UTF8 | Where-Object { $_ -match 'plugins: local plugin not loaded' } | Select-Object -Last 4 | ForEach-Object { if ($_ -match 'reason=(.*?) why=') { $Matches[1] } else { '?' } })
$want = @('the plugin needs a newer PecoFence', 'a store plugin of this id is installed', 'the folder has no plugin.json', 'README.md is missing or cannot be read')
Check 'the shareable log names the reason of each of the four refusals' (($said -join ' | ') -eq ($want -join ' | ')) ($said -join ' | ')

Case 'a plugin that asks for much'
LoadFolder $greedy | Out-Null
$b = WaitBack
Shot 'greedy-question'
Log "greedy: $(ConvertTo-Json $b -Compress -Depth 4)"
# A question with this many rows was higher than the page of the Settings window at its first size
# (0.5.5 too): its title stood over the top edge and its buttons over the bottom edge, where the
# mouse met the window's frame. It is as high as the page now and its list scrolls.
$fit = Js "(() => { const r = (i) => document.getElementById(i).getBoundingClientRect(), l = document.getElementById('plDoes'); return { title: r('plTitle').top, cancel: r('plCancel').bottom, ok: r('plOk').bottom, page: innerHeight, list: l.clientHeight, rows: l.scrollHeight }; })()"
Check 'the question is inside the window with its title and both buttons, and its list scrolls' ($fit -and $fit.title -ge 0 -and $fit.cancel -le $fit.page -and $fit.ok -le $fit.page -and $fit.rows -gt $fit.list) (ConvertTo-Json $fit -Compress)
Check 'the question lists programs, any file, the screen, the camera' ($b -and "$($b.system)" -match 'calc\.exe' -and "$($b.does)" -match '屏幕' -and "$($b.does)" -match '摄像头') "$($b.does) / $($b.system)"
PageClick '#plCancel'
Start-Sleep -Seconds 1
Check 'a click on 取消 closes the question' (-not (Back)) ''
Check 'cancelled: nothing is registered' (-not (Local 'greedy') -and -not (Test-Path "$script:Config\local-plugin-approvals\greedy.json")) ''


Case 'a configuration from another computer'
PfQuit
$ghost = Source 'ghost' "$Kit\local-load\teamdash" 'Listed by an imported configuration'
$c = Get-Content "$script:Config\config.json" -Raw -Encoding UTF8 | ConvertFrom-Json
$c.plugins.local | Add-Member -NotePropertyName 'ghost' -NotePropertyValue ([pscustomobject]@{ path = $ghost })
[IO.File]::WriteAllText("$script:Config\config.json", ($c | ConvertTo-Json -Depth 40))
PfStart -Lang zh-CN
Start-Sleep -Seconds 4
$gf = PfPluginFence 'ghost' '900,120,320,200' 'ghost'
Start-Sleep -Seconds 4
$text = PageOf 'ghost' 8
Check 'a local plugin that only the configuration lists does not run' ("$text" -eq 'no page') "$text"
$text = PageOf 'teamdash' 15
Check 'the one that was approved here runs after the restart' ("$text" -like 'Team dashboard v2*') "$text"
$ok = ToolsPage
Js "document.getElementById('plFolder').scrollIntoView({ block: 'center' })" | Out-Null
Start-Sleep -Seconds 1
Shot 'listed-without-approval'
$ll = LocalListText
Check 'the page asks to choose its folder again' ("$ll" -match '请重新选择本地插件 ghost 的文件夹') "$ll"
Pf fence delete $gf | Out-Null

Case 'remove'
New-Item -ItemType Directory -Force "$script:Config\plugins-data\teamdash" | Out-Null
Set-Content "$script:Config\plugins-data\teamdash\kept.txt" 'data'
Js "(() => { const r = document.querySelector('.pl-row[data-plugin=""teamdash""] .t'); if (r) r.click(); return !!r; })()" | Out-Null
Start-Sleep -Seconds 2
Js "(() => { const b = [...document.querySelectorAll('.pl-detail[data-plugin=""teamdash""] .actions button')].find(x => x.textContent === '移除'); if (b) { b.scrollIntoView({ block: 'center' }); b.click(); } return !!b; })()" | Out-Null
$b = WaitBack 5
Shot 'remove-question'
Check 'the question says the fences and data go and the source folder stays' ($b -and $b.title -eq '移除' -and $b.by -match '源文件夹会保留') "$($b.title) / $($b.by)"
PageClick '#plOk'
Start-Sleep -Seconds 3
Check 'its fence is gone, the registration and the approval too, its data folder too' (@(PluginFences 'teamdash').Count -eq 0 -and -not (Local 'teamdash') -and -not (Test-Path "$script:Config\local-plugin-approvals\teamdash.json") -and -not (Test-Path "$script:Config\plugins-data\teamdash")) "fences=$(@(PluginFences 'teamdash').Count) local=$(ConvertTo-Json (Local 'teamdash') -Compress)"
Check 'the source folder is as it was' ((Test-Path "$dash\index.html") -and @(Get-ChildItem $dash -Recurse -Force).Count -eq $files0) ''

Case 'a folder put into the plugins folder by hand'
PfQuit
PfPlacePlugin "$Kit\local-load\teamdash" 'byhand'
[IO.File]::WriteAllText("$script:Config\plugins\byhand\1.0.0\index.html", ([IO.File]::ReadAllText("$script:Config\plugins\byhand\1.0.0\index.html") -replace 'Team dashboard v1', 'Put there by hand'))
PfStart -Lang zh-CN
Start-Sleep -Seconds 4
PfPluginFence 'byhand' '60,120,320,200' 'byhand' | Out-Null
Start-Sleep -Seconds 4
$t1 = PageOf 'byhand' 10
$ok = ToolsPage
$r1 = Row 'byhand'
$c = Cfg
Check 'a folder put into plugins by hand runs with no question (as on main) and stands among the store''s cards' ("$t1" -eq 'Put there by hand | byhand runs' -and $r1.where -eq 'pluginList') "$t1 / $($r1.where)"
Check 'config.json lists no store plugins' (-not $c.plugins -or -not $c.plugins.official) (ConvertTo-Json $c.plugins -Compress)

Case 'the configuration schema of the website'
cmd /c """$PfApp\pecofence-cli.exe"" describe --schema Config --compact > C:\pf\run\shots\schema-config.json 2>&1" | Out-Null
$mine = [IO.File]::ReadAllText('C:\pf\run\shots\schema-config.json').Trim()
if (Test-Path "$PfExtra\schema-config.json") {
  $shipped = [IO.File]::ReadAllText("$PfExtra\schema-config.json").Trim()
  Check 'site/schema/config.json of the branch is what pecofence-cli describe --schema Config --compact prints' ($mine -eq $shipped -and $mine.Length -gt 40000) "cli $($mine.Length) chars, file $($shipped.Length) chars"
} else { Log "schema: $($mine.Length) chars written to the shots folder (no file to compare with in --extra)" }

if (Test-Path "$PfExtra\main-bin\pecofence.exe") {
  Case 'going back to 0.5.5 and forward again'
  # A local plugin for the trip (teamdash was removed above).
  $ok = ToolsPage
  LoadFolder $dash | Out-Null
  $b = WaitBack
  if ($b) { PageClick '#plOk'; Start-Sleep -Seconds 4 }
  $text = PageOf 'teamdash'
  Check 'loaded again for the trip' ("$text" -like 'Team dashboard v2*') "$text"
  New-Item -ItemType Directory -Force "$script:Config\plugins-data\teamdash" | Out-Null
  Set-Content "$script:Config\plugins-data\teamdash\kept.txt" 'data of the local plugin'
  $fencesBefore = @(PluginFences 'teamdash').Count
  PfQuit
  Copy-Item "$PfExtra\main-bin\*" $PfApp -Force
  PfStart -Lang zh-CN
  Start-Sleep -Seconds 4
  $text = PageOf 'teamdash' 8
  Pf settings set snapping.gapPx 12 | Out-Null
  Start-Sleep -Seconds 3
  Shot 'downgraded'
  $mid = Cfg
  Check 'main (0.5.5) does not run the local plugin, keeps its fence and saves config.json without plugins' ("$text" -eq 'no page' -and @(PluginFences 'teamdash').Count -eq $fencesBefore -and -not $mid.plugins) "$text fences=$(@(PluginFences 'teamdash').Count) plugins=$([bool]$mid.plugins)"
  PfQuit
  Copy-Item "$PfBin\*" $PfApp -Force
  PfStart -Lang zh-CN
  Start-Sleep -Seconds 5
  $text = PageOf 'teamdash' 10
  Check 'back on the new version the fence is there and empty, the data folder and the approval file are kept' ("$text" -eq 'no page' -and @(PluginFences 'teamdash').Count -eq $fencesBefore -and (Test-Path "$script:Config\plugins-data\teamdash\kept.txt") -and (Test-Path "$script:Config\local-plugin-approvals\teamdash.json")) "$text"
  $ok = ToolsPage
  LoadFolder $dash | Out-Null
  $b = WaitBack
  if ($b) { PageClick '#plOk'; Start-Sleep -Seconds 4 }
  $text = PageOf 'teamdash'
  Check 'loaded once more it runs in the same fence' ("$text" -like 'Team dashboard v2*' -and @(PluginFences 'teamdash').Count -eq $fencesBefore) "$text fences=$(@(PluginFences 'teamdash').Count)"
} else { Log 'going back to 0.5.5: not run (no main-bin in --extra)' }

# A plugin that may write into folders (greedy) gets its approval when the configuration without
# its old folder permissions is in the file, and a thread of its own waits for that save. The
# same plugin loaded twice while the save is being written (a debug build keeps every save 10 s
# with PECOFENCE_TEST_SLOW_SAVE_MS, as a busy disk does), and a load whose save fails (this
# process holds config.json open).
Case 'the same plugin loaded twice while the save is being written; a load whose save fails'
$PfAllowLogErrors = $true
PfQuit
$env:PECOFENCE_TEST_SLOW_SAVE_MS = '10000'
PfStart -Lang zh-CN
$ok = ToolsPage
LoadFolder $greedy | Out-Null
$b1 = WaitBack
# A save under way when 加载 is clicked: a fence made by the command line.
$busy = Start-Process "$PfApp\pecofence-cli.exe" -ArgumentList 'fence', 'create', '--title', 'Saving', '--rect', '300,480,300,200' -PassThru -WindowStyle Hidden
Start-Sleep -Milliseconds 800
# With the real mouse, as a person does: the question of a plugin that asks for this much fits the
# window (it stood over its edges, and a click at the button's place met the window's frame).
if ($b1) { PageClick '#plOk' }
LoadFolder $greedy | Out-Null
$b2 = WaitBack
$early = @(PluginFences 'greedy').Count
if ($b2) { PageClick '#plOk' }
$t2 = ToastText 20
Start-Sleep -Seconds 3
Check 'twice: the second question comes while the first load waits for the save' ($ok -and $b1 -and $b2 -and $early -eq 0) "page: $ok; questions: $($b1.title) / $($b2.title); plugin fences when the second showed: $early"
Check 'twice: the plugin is there once, and the second load is refused' (@(PluginFences 'greedy').Count -eq 1 -and (Row 'greedy') -and "$t2" -match '已安装的版本在确认之后变了' -and (Test-Path "$script:Config\local-plugin-approvals\greedy.json")) "plugin fences: $(@(PluginFences 'greedy').Count); notice: $t2"
$busy.WaitForExit(30000) | Out-Null
Start-Sleep -Seconds 12
PfQuit
$env:PECOFENCE_TEST_SLOW_SAVE_MS = $null
$reg = Local 'greedy'
Check 'twice: config.json lists it once PecoFence has quit' ($reg -and $reg.path -eq $greedy) (ConvertTo-Json $reg -Compress)
$greedy2 = Source 'greedytwo' "$Kit\local-load\greedy" ''
PfStart -Lang zh-CN
$ok = ToolsPage
LoadFolder $greedy2 | Out-Null
$b = WaitBack
$held = [IO.File]::Open("$script:Config\config.json", 'Open', 'ReadWrite', 'None')
# A change that cannot be saved: the configuration has unsaved changes when 加载 is clicked.
$unsaved = "$(Pf fence create --title 'Unsaved' --rect '640,480,300,200')"
if ($b) { PageClick '#plOk' }
$t = ToastText 8
Start-Sleep -Seconds 1
Check 'the save fails: the page says that the folder permissions could not be saved' ($ok -and $b -and $unsaved -match 'applied but not saved' -and "$t" -match '文件夹的访问权限没能保存') "fence: $($unsaved -replace '^.*("warning".*)$', '$1'); notice: $t"
Check 'the save fails: the plugin is not listed, has no fence and no approval' (-not (Row 'greedytwo') -and @(PluginFences 'greedytwo').Count -eq 0 -and -not (Test-Path "$script:Config\local-plugin-approvals\greedytwo.json")) "row: $(ConvertTo-Json (Row 'greedytwo') -Compress)"
PfQuit
$gone = -not (PfAlive)
$held.Close()
Check 'the save fails: PecoFence quits, and config.json does not list the plugin' ($gone -and -not (Local 'greedytwo')) "quit: $gone"
