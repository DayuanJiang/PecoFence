# Local web plugins (pull request #300): 设置 › 小工具 › 本地插件. Part A: the page (本地插件 above
# 插件商店, the list of own scripts), 从文件夹加载… (the question, the fence, config.json's
# plugins.local, the approval file, nothing written into the source), an edit of the source (runs
# with no new question), a permission added to plugin.json (stops until it is loaded again, then
# the fence has its page at once), what is refused and in which words, a plugin that asks for
# much, 移除, 移除 of an own script. Part B: archives (.zip, .7z, .tar, .tar.gz by Windows' tar.exe,
# the pull request's .rar sample, a ZIP named .7z, a cancelled question), a local plugin that only
# the configuration lists, a folder put into the plugins folder by hand. Debug build (CDP on the
# settings page and on the plugins' pages), Chinese interface.
#   run.sh --bin target/wintest-bin-debug --var Part=A|B tests/plugin-local-load.ps1
if (-not (Get-Variable Part -ErrorAction SilentlyContinue)) { $Part = 'A' }
$Kit = 'C:\pf\kit\assets'
$Lp = 'C:\pf\run\lp'
$Tar = "$env:SystemRoot\System32\tar.exe"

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
  return Js "(() => { const g = (i) => document.getElementById(i); if (g('plBack').hidden) return null; return { title: g('plTitle').textContent, by: g('plBy').textContent, does: g('plDoesBox').hidden ? [] : [...document.querySelectorAll('#plDoes li')].map(l => l.textContent), dest: g('plArchiveTarget').hidden ? '' : g('plDestination').textContent, ok: g('plOk').textContent, review: !g('plDoesBox').hidden && !g('plStoreReview').hidden, system: g('plSystem').hidden ? '' : g('plSystemText').textContent }; })()"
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
function LoadArchive([string]$path) {
  PageClick '#plArchive'
  $dlg = WaitWin '#32770' 8
  if ($dlg -eq [IntPtr]::Zero) { return 'no dialog' }
  $title = [L]::Text($dlg)
  Start-Sleep -Milliseconds 600
  [QS]::SetFileName($dlg, $path); Start-Sleep -Milliseconds 300; [L]::PostMessageW($dlg, 0x111, [IntPtr]1, [IntPtr]::Zero) | Out-Null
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
Set-Content 'C:\pf\run\hello.cmd' "@echo off`r`necho hello from my script" -Encoding ASCII
$env:PECOFENCE_WEBVIEW_ARGS = '--remote-debugging-port=9352'
PfStart -Lang zh-CN
Log "version under test: $((PfJson status).version)"

if ($Part -eq 'A') {
  Case 'the 小工具 page'
  $sf = PfJson fence create --title 'My script' --script 'C:\pf\run\hello.cmd' --rect '60,560,300,120'
  $script:ScriptFence = "$(if ($sf.fence) { $sf.fence.id } else { $sf.id })"
  Start-Sleep -Seconds 2
  $ok = ToolsPage
  Js "document.getElementById('plugins').scrollIntoView({ block: 'start' })" | Out-Null
  Start-Sleep -Seconds 1
  Shot 'tools-page'
  $heads = Js "[...document.querySelectorAll('#pluginsPart h4')].map(h => h.textContent).join(' / ')"
  Check 'the page has 本地插件 above 插件商店' ("$heads" -eq '本地插件 / 插件商店') "$heads"
  $own = Js "[...document.querySelectorAll('#ownScripts .own-script')].map(r => r.textContent).join(' / ')"
  Check 'the own script is listed with its full path and 移除' ("$own" -match 'hello\.cmd' -and "$own" -match 'C:\\pf\\run\\hello\.cmd' -and "$own" -match '移除') "$own"
  $row = Row 'webdemo'
  Check 'a plugin in the plugins folder shows under 插件商店' ($row -and $row.where -eq 'pluginList') (ConvertTo-Json $row -Compress)

  Case 'load from a folder'
  $files0 = @(Get-ChildItem $dash -Recurse -Force).Count
  $title = LoadFolder $dash
  $b = WaitBack
  Shot 'folder-question'
  Log "question: $(ConvertTo-Json $b -Compress -Depth 4)"
  Check 'the folder dialog is titled 从文件夹加载…' ("$title" -eq '从文件夹加载…') "$title"
  Check 'the question names the plugin, its folder and says it was not reviewed' ($b -and $b.title -eq '加载“Team dashboard”？' -and $b.by -match [regex]::Escape($dash) -and $b.by -match '未经官方审查') "$($b.title) / $($b.by)"
  Check 'the question lists what the plugin does and does not claim a review' ($b -and @($b.does).Count -ge 1 -and "$($b.does)" -match 'example\.org' -and -not $b.review) "$($b.does) review=$($b.review)"
  PageClick '#plOk'
  Start-Sleep -Seconds 4
  $text = PageOf 'teamdash'
  Shot 'folder-loaded'
  Check 'its fence is there and the page runs from the folder' ("$text" -eq 'Team dashboard v1 | teamdash runs' -and @(PluginFences 'teamdash').Count -eq 1) "$text"
  $reg = Local 'teamdash'
  Check 'config.json has it under plugins.local with its source and path' ($reg -and $reg.source -eq 'dir' -and $reg.path -eq $dash) (ConvertTo-Json $reg -Compress)
  Check 'the approval is kept beside the configuration' (Test-Path "$script:Config\local-plugin-approvals\teamdash.json") "$(Get-Content "$script:Config\local-plugin-approvals\teamdash.json" -Raw -ErrorAction SilentlyContinue)"
  Check 'nothing was written into the source folder or copied into plugins' (@(Get-ChildItem $dash -Recurse -Force).Count -eq $files0 -and -not (Test-Path "$script:Config\plugins\teamdash")) ''
  $row = Row 'teamdash'
  Check 'its card stands under 本地插件' ($row -and $row.where -eq 'plLocalList') (ConvertTo-Json $row -Compress)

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
  LoadFolder $light | Out-Null
  $t1 = ToastText
  Shot 'refused-light'
  Check 'a light plugin (main.js only) is refused with a message' ("$t1" -ne '' -and -not (WaitBack 1)) "$t1"
  Check 'that message is in the interface language (Chinese)' ("$t1" -notmatch 'Select a WebView plugin') "$t1"
  Start-Sleep -Seconds 4
  LoadFolder $clash | Out-Null
  $t2 = ToastText
  Check 'a folder with the id of an installed store plugin is refused' ("$t2" -ne '' -and -not (WaitBack 1)) "$t2"
  Start-Sleep -Seconds 4
  LoadFolder 'C:\pf\run' | Out-Null
  $t3 = ToastText
  Check 'a folder without a plugin.json is refused' ("$t3" -ne '' -and -not (WaitBack 1)) "$t3"
  Start-Sleep -Seconds 4

  Case 'a plugin that asks for much'
  LoadFolder $greedy | Out-Null
  $b = WaitBack
  Shot 'greedy-question'
  Log "greedy: $(ConvertTo-Json $b -Compress -Depth 4)"
  Check 'the question lists programs, any file, the screen, the camera' ($b -and "$($b.system)" -match 'calc\.exe' -and "$($b.does)" -match '屏幕' -and "$($b.does)" -match '摄像头') "$($b.does) / $($b.system)"
  PageClick '#plCancel'
  Start-Sleep -Seconds 1
  Check 'cancelled: nothing is registered' (-not (Local 'greedy') -and -not (Test-Path "$script:Config\local-plugin-approvals\greedy.json")) ''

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

  Case 'own scripts: 移除'
  $n0 = @(@(PfJson fence list) | Where-Object { $_ -and $_.script }).Count
  Js "document.getElementById('ownScripts').scrollIntoView({ block: 'center' })" | Out-Null
  Start-Sleep -Milliseconds 600
  Shot 'own-scripts'
  PageClick '#ownScripts .own-script button'
  Start-Sleep -Seconds 2
  $asked = [G]::FindWindowW('#32770', [NullString]::Value)
  Shot 'own-script-removed'
  $n1 = @(@(PfJson fence list) | Where-Object { $_ -and $_.script }).Count
  Log "own script remove: fences with a script $n0 -> $n1, a box asked: $($asked -ne [IntPtr]::Zero)"
  Check 'one click on 移除 deletes the script fence; the script file stays' ($n1 -eq $n0 - 1 -and (Test-Path 'C:\pf\run\hello.cmd')) "$n0 -> $n1"
}

if ($Part -eq 'B') {
  Case 'archives'
  $docs = [Environment]::GetFolderPath('MyDocuments')
  $ok = ToolsPage
  $made = @{}
  foreach ($f in @(@('azip', 'zip', 'zip', ''), @('a7z', '7z', '7zip', ''), @('atar', 'tar', 'ustar', ''), @('atgz', 'tar.gz', 'ustar', '-z'))) {
    $id = $f[0]
    $src = Source $id "$Kit\local-load\teamdash" "Archive $($f[1])"
    $file = "$Lp\$id.$($f[1])"
    $a = @('-cf', $file, '--format', $f[2]); if ($f[3]) { $a += $f[3] }; $a += @('-C', $src, '.')
    & $Tar @a 2>&1 | Out-Null
    Remove-Item $src -Recurse -Force
    Remove-Item "$docs\$id" -Recurse -Force -ErrorAction SilentlyContinue
    $title = LoadArchive $file
    $b = WaitBack
    if ($id -eq 'azip') { Shot 'archive-question'; Check 'the file dialog is titled 从压缩包加载… and the question says where it is unpacked' ("$title" -eq '从压缩包加载…' -and $b -and $b.dest -eq "$docs\$id") "$title / $($b.dest)" }
    if ($b) { PageClick '#plOk'; Start-Sleep -Seconds 4 }
    $text = PageOf $id
    $made[$id] = "$text"
    Check "a .$($f[1]) archive is unpacked into Documents\$id and its page runs" ("$text" -eq "Archive $($f[1]) | $id runs" -and (Test-Path "$docs\$id\plugin.json") -and (Local $id).source -eq 'archive') "$text / toast=$(ToastText 1)"
  }
  Shot 'archives-loaded'
  $rar = "$Kit\local-plugin-test-sample.rar"
  if (Test-Path $rar) {
    $title = LoadArchive $rar
    $b = WaitBack
    Log "rar: $(ConvertTo-Json $b -Compress -Depth 3) toast=$(ToastText 1)"
    Check 'the .rar sample of the pull request gets its question' ([bool]$b) ''
    if ($b) { PageClick '#plCancel'; Start-Sleep -Seconds 1 }
  }
  Copy-Item "$Lp\azip.zip" "$Lp\fake.7z"
  LoadArchive "$Lp\fake.7z" | Out-Null
  $t = ToastText
  Shot 'archive-refused'
  Check 'a ZIP named .7z is refused with a message' ("$t" -match '压缩档内容与扩展名不符' -and -not (WaitBack 1)) "$t"
  Start-Sleep -Seconds 4
  # A question that is cancelled leaves nothing behind.
  Remove-Item "$docs\azip2" -Recurse -Force -ErrorAction SilentlyContinue
  $src = Source 'azip2' "$Kit\local-load\teamdash" 'Archive cancelled'
  & $Tar -cf "$Lp\azip2.zip" --format zip -C $src . 2>&1 | Out-Null
  LoadArchive "$Lp\azip2.zip" | Out-Null
  $b = WaitBack
  if ($b) { PageClick '#plCancel'; Start-Sleep -Seconds 1 }
  Check 'a cancelled question unpacks nothing' ($b -and -not (Test-Path "$docs\azip2")) ''

  Case 'a configuration from another computer'
  PfQuit
  $ghost = Source 'ghost' "$Kit\local-load\teamdash" 'Listed by an imported configuration'
  $c = Get-Content "$script:Config\config.json" -Raw -Encoding UTF8 | ConvertFrom-Json
  $c.plugins.local | Add-Member -NotePropertyName 'ghost' -NotePropertyValue ([pscustomobject]@{ source = 'dir'; path = $ghost })
  [IO.File]::WriteAllText("$script:Config\config.json", ($c | ConvertTo-Json -Depth 40))
  PfStart -Lang zh-CN
  Start-Sleep -Seconds 4
  $gf = PfPluginFence 'ghost' '900,120,320,200' 'ghost'
  Start-Sleep -Seconds 4
  $text = PageOf 'ghost' 8
  Check 'a local plugin that only the configuration lists does not run' ("$text" -eq 'no page') "$text"
  $ok = ToolsPage
  Js "document.getElementById('plugins').scrollIntoView({ block: 'start' })" | Out-Null
  Start-Sleep -Seconds 1
  Shot 'listed-without-approval'
  $ll = LocalListText
  Check 'the page asks to choose its folder again' ("$ll" -match '请重新选择本地插件 ghost 的文件夹') "$ll"

  Case 'a folder put into the plugins folder by hand'
  PfQuit
  PfPlacePlugin "$Kit\local-load\teamdash" 'byhand'
  [IO.File]::WriteAllText("$script:Config\plugins\byhand\1.0.0\index.html", ([IO.File]::ReadAllText("$script:Config\plugins\byhand\1.0.0\index.html") -replace 'Team dashboard v1', 'Put there by hand'))
  PfPlacePlugin "$Kit\local-load\teamdash" 'marked'
  [IO.File]::WriteAllText("$script:Config\plugins\marked\1.0.0\index.html", ([IO.File]::ReadAllText("$script:Config\plugins\marked\1.0.0\index.html") -replace 'Team dashboard v1', 'Put there by hand with the mark'))
  Set-Content "$script:Config\plugins\marked\1.0.0\.local-source" '' -Encoding ASCII
  PfStart -Lang zh-CN
  Start-Sleep -Seconds 4
  PfPluginFence 'byhand' '60,120,320,200' 'byhand' | Out-Null
  PfPluginFence 'marked' '60,360,320,200' 'marked' | Out-Null
  Start-Sleep -Seconds 4
  $t1 = PageOf 'byhand' 10
  $t2 = PageOf 'marked' 10
  $ok = ToolsPage
  $r1 = Row 'byhand'; $r2 = Row 'marked'
  Js "document.getElementById('plugins').scrollIntoView({ block: 'start' })" | Out-Null
  Start-Sleep -Seconds 1
  Shot 'by-hand'
  $c = Cfg
  Log "by hand: '$t1' in $($r1.where); marked: '$t2' in $($r2.where); official=$(ConvertTo-Json $c.plugins.official -Compress) local.marked=$(ConvertTo-Json $c.plugins.local.marked -Compress) approval=$(Test-Path "$script:Config\local-plugin-approvals\marked.json")"
  Check 'a folder put into plugins by hand runs with no question (as on main)' ("$t1" -eq 'Put there by hand | byhand runs') "$t1"
  Check 'it is listed under 插件商店 and written into plugins.official' ($r1.where -eq 'pluginList' -and $c.plugins.official.byhand.version -eq '1.0.0') "$($r1.where)"
  Check 'the same with a .local-source file runs with no question and is listed under 本地插件' ("$t2" -eq 'Put there by hand with the mark | marked runs' -and $r2.where -eq 'plLocalList') "$t2 / $($r2.where)"
}
