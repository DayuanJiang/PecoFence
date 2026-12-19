# A light plugin from a local folder (0.5.7): 设置 › 小工具 › 加载本地插件… takes a folder whose plugin.json says
# layer light, with the question, the approval file and the mark of a local web plugin; main.js is read from
# the folder at every start; a saved main.js or plugin.json starts the plugin again within about a second (a
# plugin.json that asks for more stops it until it is loaded again); what the plugin says and why it stopped
# is in one text file, local-plugin-logs\<id>.log, which 打开插件日志 in the fence's menu opens.
#   L  load: the question, the fence, the row among the local plugins, the approval, the log's first lines
#   E  main.js saved: the fence shows the new view, no question
#   N  a save by rename, as many editors and agents' file tools save: main.js.tmp written beside it and
#      moved over main.js; and a new file put in its place with a backup of the old one
#   B  a broken main.js: the fence and the log say why; the next save runs again; console, an error that
#      escaped a timer and a field left out are in the log
#   J  plugin.json saved with another version: taken at once
#   P  plugin.json asks for more: the plugin stops, the fence and Settings say where to load it again,
#      the question lists the new permission
#   M  the fence menu's 打开插件日志 (Notepad), which a store plugin's fence does not have
#   R  restore at the start of PecoFence, and a save after it
#   S  the same id as a plugin of the plugins folder: the local folder is refused; put into the plugins
#      folder later, the store's one runs and the local registration is dropped
#   X  移除: the fence, the registration, the approval and the log go, the folder stays
# Debug build (CDP on the settings page), Chinese interface.
#   run.sh --bin target/wintest-bin-debug tests/plugin-local-light.ps1
trap { PfTrap $_; continue }
$Kit = 'C:\pf\kit\assets'
$Src = 'C:\pf\run\ll\local-light'

function PickIn($dlg, $path) {
  [G]::SetForegroundWindow($dlg) | Out-Null; Start-Sleep -Milliseconds 300
  Chord 0x11 0x41; Start-Sleep -Milliseconds 80
  [G]::Type($path); Start-Sleep -Milliseconds 200
  [G]::Press(0x0D); Start-Sleep -Milliseconds 1200
  $b = @(([W]::Buttons($dlg) -split "`n") | Where-Object { $_ -match "`tSelect Folder`t" }) | Select-Object -First 1
  if ($b) { $r = ($b -split "`t")[3] -split ','; [G]::Click([int](([int]$r[0] + [int]$r[2]) / 2), [int](([int]$r[1] + [int]$r[3]) / 2)) }
  Start-Sleep -Milliseconds 800
}
function ToolsPage() { $script:Cdp = $null; $ok = PfSettings; PageClick 'nav a[data-page=tools]'; Start-Sleep -Seconds 2; Js "document.getElementById('plugins').scrollIntoView({ block: 'start' })" | Out-Null; return $ok }
function Local($id) { $c = Get-Content "$Config\config.json" -Raw -Encoding UTF8 | ConvertFrom-Json; if ($c.plugins -and $c.plugins.local) { return $c.plugins.local."$id" }; return $null }
function Back() { return Js "(() => { const g = (i) => document.getElementById(i); if (g('plBack').hidden) return null; return { title: g('plTitle').textContent, by: g('plBy').textContent, does: g('plDoesBox').hidden ? [] : [...document.querySelectorAll('#plDoes li')].map(l => l.textContent) }; })()" }
function WaitBack($sec = 12) { for ($i = 0; $i -lt $sec * 3; $i++) { $b = Back; if ($b) { return $b }; Start-Sleep -Milliseconds 330 }; return $null }
# Clicks the question's button once its place holds. On a box with Windows' animations on the question rose
# 24 px while it faded in (the page's fault, put right with these steps' second change: it fades in place
# now), and a click at the place read at its first frame missed the button: case X on one box of a whole
# run, twice, 24 px under it, and the question stayed. The wait stays as the kit's way to a settled place.
function ClickOk() {
  $at = $null
  for ($i = 0; $i -lt 20; $i++) {
    $r = PageRect '#plOk'
    if ($r -and $at -and $r.cx -eq $at.cx -and $r.cy -eq $at.cy) { break }
    $at = $r; Start-Sleep -Milliseconds 200
  }
  PageClick '#plOk'
}
function ToastText($sec = 6) { for ($i = 0; $i -lt $sec * 4; $i++) { $t = PageToast; if ($t.on) { return "$($t.text)" }; Start-Sleep -Milliseconds 250 }; return '' }
function LoadFolder([string]$path) {
  PageClick '#plFolder'
  $dlg = WaitWin '#32770' 8
  if ($dlg -eq [IntPtr]::Zero) { return $false }
  PickIn $dlg $path
  return (WaitGoneWin '#32770' 5)
}
function Row([string]$id) { return Js "(() => { const r = document.querySelector('.pl-row[data-plugin=""$id""]'); return r ? { text: r.textContent, where: r.parentElement.id } : null; })()" }
function Fid() { return "$(@(PluginFences 'local-light') | Select-Object -First 1 | ForEach-Object { $_.id })" }
function Shows() { $f = Fid; if ($f) { return ((FenceOut $f) -replace "`r?`n", ' / ') }; return 'no fence' }
# Waits until the fence shows $regex; the ms it took, or -1.
function WaitShows([string]$regex, $sec = 8) {
  $t = [Diagnostics.Stopwatch]::StartNew()
  while ($t.ElapsedMilliseconds -lt $sec * 1000) { if ((Shows) -match $regex) { return [int]$t.ElapsedMilliseconds }; Start-Sleep -Milliseconds 100 }
  return -1
}
function LogText() { if (Test-Path $LogFile) { return [IO.File]::ReadAllText($LogFile) }; return '' }
function LogTail($n = 6) { return ((LogText) -split "`n" | Select-Object -Last $n | Out-String) }
function Main([string]$word, [string]$more = '') {
  [IO.File]::WriteAllText("$Src\main.js", "const word = `"$word`";`npf.on(`"start`", () => {`n  console.log(`"started with`", { word });`n  pf.show({ rows: [{ text: `"local light `" + word }] });`n$more});`n")
}
function Manifest([scriptblock]$change) {
  $m = Get-Content "$Src\plugin.json" -Raw -Encoding UTF8 | ConvertFrom-Json
  & $change $m
  [IO.File]::WriteAllText("$Src\plugin.json", ($m | ConvertTo-Json -Depth 6))
}

Case 'setup'
CloseWindows
if (-not $PfDebugBuild) { Check 'a debug build (CDP on the page)' $false $PfBin; return }
$Config = "$PfApp\config"
$LogFile = "$Config\local-plugin-logs\local-light.log"
New-Item -ItemType Directory -Force $Src | Out-Null
Copy-Item "$Kit\local-light\*" $Src -Force
# The stand-in for a plugin the store installed (case S), and a store plugin's fence for case M.
PfPlacePlugin "$Kit\clock-sample" 'clock-sample'
$env:PECOFENCE_WEBVIEW_ARGS = '--remote-debugging-port=9352'
PfStart -Lang zh-CN
Pf settings set tools.enabled true | Out-Null
ClearFences | Out-Null

Case 'L load a light plugin from its folder'
$ok = ToolsPage
$picked = LoadFolder $Src
$b = WaitBack
Log "question: $(ConvertTo-Json $b -Compress -Depth 4)"
Check 'L the question names the plugin, its folder and says it was not reviewed' ($ok -and $picked -and $b -and $b.title -eq '加载“本地轻量”？' -and $b.by -match [regex]::Escape($Src) -and $b.by -match '未经官方审查') "$($b.title) / $($b.by)"
ClickOk
$ms = WaitShows 'local light one' 10
Check 'L its fence is there and runs main.js from the folder' ($ms -ge 0 -and @(PluginFences 'local-light').Count -eq 1) "$(Shows) after $ms ms"
$row = Row 'local-light'
Check 'L its row stands among the local plugins, under 加载本地插件…' ($row -and $row.where -eq 'plLocalList' -and $row.text -match '本地轻量') (ConvertTo-Json $row -Compress)
# (The configuration is written a moment after the load.)
$reg = $null; for ($i = 0; $i -lt 40 -and -not $reg; $i++) { $reg = Local 'local-light'; if (-not $reg) { Start-Sleep -Milliseconds 250 } }
Check 'L the folder is registered where it is, with its approval, and nothing was copied into the plugins folder' ($reg -and "$($reg.path)" -eq $Src -and (Test-Path "$Config\local-plugin-approvals\local-light.json") -and -not (Test-Path "$Config\plugins\local-light")) (ConvertTo-Json $reg -Compress)
Start-Sleep -Seconds 1
$log = LogText
Check 'L the log file has the start and what console.log said, an object as JSON' ($log -match 'info the plugin started' -and $log -match 'log started with \{"word":"one"\}') $log

Case 'E main.js is saved: the fence shows the new view'
Main 'two'
$ms = WaitShows 'local light two' 8
Check 'E the fence shows the saved main.js within three seconds, with no question' ($ms -ge 0 -and $ms -lt 3000 -and -not (Back)) "$(Shows) after $ms ms"
Check 'E the log says that the plugin started again for the save' ((LogText) -match 'main\.js was saved: the plugin starts again') (LogTail)

Case 'N a save by rename'
# The folder's watch takes a new name as it takes a write: the file main.js is new, whatever it was called.
$text = [IO.File]::ReadAllText("$Src\main.js") -replace '"two"', '"two-renamed"'
[IO.File]::WriteAllText("$Src\main.js.tmp", $text)
Move-Item "$Src\main.js.tmp" "$Src\main.js" -Force
$ms = WaitShows 'local light two-renamed' 8
Check 'N a main.js.tmp moved over main.js shows in the fence within three seconds' ($ms -ge 0 -and $ms -lt 3000 -and -not (Test-Path "$Src\main.js.tmp")) "$(Shows) after $ms ms"
$text = $text -replace '"two-renamed"', '"two-replaced"'
[IO.File]::WriteAllText("$Src\main.js.new", $text)
[IO.File]::Replace("$Src\main.js.new", "$Src\main.js", "$Src\main.js.bak")
$ms = WaitShows 'local light two-replaced' 8
Check 'N so does a new file put in its place with a backup of the old one' ($ms -ge 0 -and $ms -lt 3000 -and (Test-Path "$Src\main.js.bak")) "$(Shows) after $ms ms"
Remove-Item "$Src\main.js.bak" -Force -ErrorAction SilentlyContinue
Start-Sleep -Seconds 1

Case 'B a broken main.js, and what the log tells'
[IO.File]::WriteAllText("$Src\main.js", "pf.on(`"start`", () => {`n  pf.show({ rows: [{ text: `"never`" }] });`n});`nthis is not javascript (`n")
$ms = WaitShows '插件停止了' 8
$stopped = Shows
Check 'B the fence says that the plugin stopped and why' ($ms -ge 0 -and $stopped -match 'SyntaxError|expecting|unexpected') "$stopped after $ms ms"
Check 'B the log has the stop with the error' ((LogText) -match 'error stopped by PecoFence in [^\r\n]*(SyntaxError|expecting|unexpected)') (LogTail 4)
# The next save runs at once, whatever the stops before: console.warn, a field of the wrong type, an error
# that escapes a timer.
Main 'three' "  console.warn(`"careful`", 3, [1, 2]);`n  pf.show({ rows: [{ text: `"local light `" + word, bold: `"yes`" }] });`n  pf.after(0.3, () => { throw new Error(`"boom from a timer`"); });`n"
$ms = WaitShows 'local light three' 8
Check 'B the next save starts the plugin again at once' ($ms -ge 0 -and $ms -lt 3000) "$(Shows) after $ms ms"
Start-Sleep -Seconds 2
$log = LogText
Check 'B console.warn is in the log, its arguments joined' ($log -match 'warn careful 3 \[1,2\]') (LogTail 8)
Check 'B a field of a view that was left out is named' ($log -match 'warn pf\.show: [^\r\n]*bold[^\r\n]* has the wrong type and is left out') (LogTail 8)
Check 'B an error that escaped a timer is there with its message, and the plugin went on' ($log -match 'error an error escaped [^\r\n]*boom from a timer' -and (Shows) -match 'local light three') (LogTail 8)

Case 'J plugin.json is saved with another version and no more permissions'
Manifest { param($m) $m.version = '1.0.1' }
$took = -1; for ($i = 0; $i -lt 60 -and $took -lt 0; $i++) { if ("$(Get-Content "$Config\local-plugin-approvals\local-light.json" -Raw)" -match '1\.0\.1') { $took = $i * 100 } else { Start-Sleep -Milliseconds 100 } }
Start-Sleep -Seconds 1
Check 'J the new version is taken with its approval, with no question, and the fence runs' ($took -ge 0 -and -not (Back) -and (WaitShows 'local light three' 5) -ge 0 -and (LogText) -match 'plugin\.json was saved and asks for no more') "approval after $took ms; $(Shows)"

Case 'P plugin.json asks for more'
Manifest { param($m) $m.permissions = [pscustomobject]@{ clipboard = 'read' } }
$ms = WaitShows '这个本地插件没有运行' 8
Check 'P the plugin stops and its fence says why and where to load it again' ($ms -ge 0 -and (Shows) -match '加载本地插件') "$(Shows) after $ms ms"
$list = "$(Js "document.getElementById('plLocalList') ? document.getElementById('plLocalList').textContent : 'no local list'")"
Check 'P Settings asks for the folder again' ($list -match '请重新选择本地插件 local-light 的文件夹') $list
Check 'P the log names what it asks for' ((LogText) -match 'plugin\.json asks for more than was approved \(clipboard\)') (LogTail 3)
$picked = LoadFolder $Src
$b = WaitBack
Check 'P loading it again asks with the new permission in the list' ($picked -and $b -and "$($b.does)" -match '剪贴板') "$($b.does)"
ClickOk
$ms = WaitShows 'local light three' 10
Check 'P and it runs again in the same fence' ($ms -ge 0 -and @(PluginFences 'local-light').Count -eq 1) "$(Shows) after $ms ms"

Case 'M the fence menu opens the log'
CloseWindows
$wr = (FenceGet (Fid)).windowRect
[G]::RClick($wr.x + 120, $wr.y + 14); $menu = MenuWin 5
$texts = MenuTexts $menu
MenuPick '^打开插件日志$' $menu | Out-Null
for ($i = 0; $i -lt 60 -and -not ((NotepadTitles) -match 'local-light'); $i++) { Start-Sleep -Milliseconds 200 }
$titles = NotepadTitles
Check 'M 打开插件日志 is in the local plugin''s fence menu and opens the file in Notepad' ($texts -match '打开插件日志' -and $titles -match 'local-light') "$texts // $titles"
Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force
$store = PfPluginFence 'Store' '60,420,300,160' 'clock-sample'; Start-Sleep -Seconds 2
$wr = (FenceGet $store).windowRect
[G]::RClick($wr.x + 120, $wr.y + 14); $menu = MenuWin 5
$texts2 = MenuTexts $menu; CloseMenus
Check 'M a store plugin''s fence menu has no such entry' ($texts2 -match '重新启动插件' -and $texts2 -notmatch '打开插件日志') $texts2
Pf fence delete $store | Out-Null

Case 'R restore at the start of PecoFence, and a save after it'
PfQuit
Main 'four'
PfStart -Lang zh-CN
$ms = WaitShows 'local light four' 15
Check 'R after a restart the plugin runs what the folder holds now, with no question' ($ms -ge 0) "$(Shows) after $ms ms"
Main 'five'
$ms = WaitShows 'local light five' 8
Check 'R a save after the restart starts it again' ($ms -ge 0 -and $ms -lt 3000) "$(Shows) after $ms ms"

Case 'S the same id as a plugin of the plugins folder'
# A local folder with the id of an installed store plugin is refused (the rule of local web plugins).
$clash = 'C:\pf\run\ll\clash'
New-Item -ItemType Directory -Force $clash | Out-Null; Copy-Item "$Src\*" $clash -Force
[IO.File]::WriteAllText("$clash\plugin.json", ([IO.File]::ReadAllText("$clash\plugin.json") -replace '"id":\s*"local-light"', '"id": "clock-sample"'))
$ok = ToolsPage
LoadFolder $clash | Out-Null
$t = ToastText
Check 'S a local light plugin with the id of an installed store plugin is refused' ("$t" -match 'clock-sample' -and -not (WaitBack 1) -and -not (Local 'clock-sample')) "$t"
# The other way round: the id of the running local plugin comes into the plugins folder. The store's one
# runs from the next start on and the local registration is dropped; the two never run side by side.
PfQuit
PfPlacePlugin "$Kit\clock-sample" 'local-light'
PfStart -Lang zh-CN
Start-Sleep -Seconds 5
$ok = ToolsPage
$row = Row 'local-light'
$out = Shows
Check 'S with that id in the plugins folder the store''s plugin runs in the fence and the local one is not registered any more' ($row -and $row.where -eq 'pluginList' -and -not (Local 'local-light') -and $out -notmatch 'local light' -and @(PluginFences 'local-light').Count -eq 1) "row in $($row.where); local=$(ConvertTo-Json (Local 'local-light') -Compress); fence: $out"
Main 'six'
Start-Sleep -Seconds 3
Check 'S and a save in the local folder starts nothing' ((Shows) -notmatch 'local light') (Shows)
# Back to the local one for the last case: the store's copy goes, the folder is loaded again.
PfQuit
Remove-Item "$Config\plugins\local-light" -Recurse -Force
PfStart -Lang zh-CN
$ok = ToolsPage
LoadFolder $Src | Out-Null
$b = WaitBack
ClickOk
$ms = WaitShows 'local light six' 10
Check 'S loaded again from its folder it runs in the fence it had' ($b -and $ms -ge 0 -and @(PluginFences 'local-light').Count -eq 1) "$(Shows) after $ms ms"

Case 'X remove'
$files0 = @(Get-ChildItem $Src -Recurse -Force).Count
Js "(() => { const r = document.querySelector('.pl-row[data-plugin=""local-light""] .t'); if (r) r.click(); return !!r; })()" | Out-Null
Start-Sleep -Seconds 2
Js "(() => { const b = [...document.querySelectorAll('.pl-detail[data-plugin=""local-light""] .actions button')].find(x => x.textContent === '移除'); if (b) { b.scrollIntoView({ block: 'center' }); b.click(); } return !!b; })()" | Out-Null
$b = WaitBack 5
ClickOk
Start-Sleep -Seconds 3
Check 'X its fence, the registration, the approval and the log file are gone' ($b -and @(PluginFences 'local-light').Count -eq 0 -and -not (Local 'local-light') -and -not (Test-Path "$Config\local-plugin-approvals\local-light.json") -and -not (Test-Path $LogFile)) "fences=$(@(PluginFences 'local-light').Count) log=$(Test-Path $LogFile)"
Check 'X the folder is as it was' ((Test-Path "$Src\main.js") -and @(Get-ChildItem $Src -Recurse -Force).Count -eq $files0) ''
Main 'seven'
Start-Sleep -Seconds 2
Check 'X a save in the folder after that starts nothing' (@(PluginFences 'local-light').Count -eq 0 -and -not (Test-Path $LogFile)) ''
CloseWindows