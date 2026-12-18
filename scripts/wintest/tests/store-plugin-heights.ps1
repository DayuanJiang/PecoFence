trap { PfTrap $_; continue }
# How tall the content of every light plugin of the store is in a fence 360 px wide, measured the
# same way on any build: the rule is that a plugin made for an earlier PecoFence is no taller in the
# same fence on a later one (a to-do list would scroll sooner, a row would no longer fit). A plugin
# that says minPecoFence 0.5.6 or less keeps 0.5.6's sizes (ScriptScroll::old_sizes).
# Manual: it needs the store's light plugins as --extra (the folders of PecoFence-plugins'
# plugins/ whose plugin.json says "layer": "light", home-assistant and ollama left out: they need a
# device), the network (github, recipes, translator, weather) and, to compare, the file
# heights.tsv of a run on the released version, put into the same folder as heights-before.tsv.
# The fence is 820 tall, so that the content ends inside it; over a wallpaper of one grey the plate
# is one colour, and the content's end is the lowest row of pixels that differs from the plate.
# Written to heights.tsv in the run's shots folder: plugin, content height in px, whether the
# content reaches the fence's bottom (then it scrolls and the number says nothing), and the
# build's own number (script_rows_end of the dump, 0.5.7 on). With heights-before.tsv: a check
# for each plugin that it is no taller. 4 px are allowed: the content's end is read from the
# pixels, and the quiet plate of a command cell in the last row (the tree to-do's 全部, the
# translator's Switch engine) reaches 2 px under its text, inside the cell's bounds, where the
# plate under the pointer always reached 3; the rows themselves end where they did (the build's
# own number is the same). A box or a to-do row that grew would be 5 px or more. github and
# recipes show what the network gives at that moment, which differs from run to run: they are
# listed, not checked.
# Measured 2026-12-18, 0.5.6 against this build: calculator 148 and 148, daily-log 162 and 162,
# tally 114 and 113, todo 126 and 126, translator 332 and 332, tree-todo 251 and 251 (the build
# before the rule: 156, 171, 121, 162, 350, 260); ten others the same on all three.
#   run.sh --bin <build> --extra <the plugins' folders> [--var Only=todo,tally] tests/store-plugin-heights.ps1
function PCells($title) {
  $w = DumpOf $title 6
  $v = DumpVal $w 'script_cells'
  if (-not $v -or $v -eq '-') { return @() }
  return @($v -split ';' | ForEach-Object { $pair = $_ -split ':'; $n = $pair[1] -split ','
    [pscustomobject]@{ i = [int]$pair[0]; l = [double]$n[0]; t = [double]$n[1]; r = [double]$n[2]; b = [double]$n[3] } })
}
function PList($title) { return ((PCells $title | Sort-Object i | ForEach-Object { "$($_.i):$([int]$_.l),$([int]$_.t),$([int]$_.r),$([int]$_.b)" }) -join ' ') }
function PPt($title, [int]$i, $fx = 0.5, $fy = 0.5) {
  $w = DumpOf $title 6
  $c = @(PCells $title | Where-Object { $_.i -eq $i }) | Select-Object -First 1
  if (-not $c) { throw "no part $i in $title" }
  return @([int]($w.l + [double](DumpVal $w 'content_x') + $c.l + ($c.r - $c.l) * $fx), [int]($w.t + [double](DumpVal $w 'content_y') + $c.t + ($c.b - $c.t) * $fy))
}
function CPt($title, $x, $y) {
  $w = DumpOf $title 6
  return @([int]($w.l + [double](DumpVal $w 'content_x') + $x), [int]($w.t + [double](DumpVal $w 'content_y') + $y))
}
$script:At = @(1500, 300)
function Go($p, $ms = 400) {
  $n = [math]::Max(8, [int]($ms / 22))
  Glide $script:At[0] $script:At[1] $p[0] $p[1] $n 22
  $script:At = @($p[0], $p[1]); Start-Sleep -Milliseconds 200
}
function Tap($p) { Go $p; MDown; Start-Sleep -Milliseconds 70; MUp; Start-Sleep -Milliseconds 450 }
function Away() { Go @(1500, 300) 300 }
function Keys([string]$s, $ms = 45) { foreach ($c in $s.ToCharArray()) { [G]::Type("$c"); Start-Sleep -Milliseconds $ms } }
function Key($vk, $ms = 350) { [G]::Press($vk); Start-Sleep -Milliseconds $ms }
function Info($name, $detail) { Check $name $true $detail }
function Out1([string]$fid) { return ("$(FenceOut $fid)" -replace "\r?\n", ' / ') }
function Pic([string]$fid, [string]$name) {
  $r = (FenceGet $fid).windowRect; Start-Sleep -Milliseconds 600
  (Crop $name ($r.x - 12) ($r.y - 12) ($r.w + 24) ($r.h + 24)).Dispose()
}
function Config() { return Get-Content "$PfApp\config\config.json" -Raw -Encoding UTF8 | ConvertFrom-Json }
function SetProp($o, $name, $value) { if ($o.PSObject.Properties[$name]) { $o.$name = $value } else { $o | Add-Member -NotePropertyName $name -NotePropertyValue $value } }
# The plugins: id, the fence's title, its height (360 wide), and what its fence's settings hold
# (written into the configuration while PecoFence is not running).
$Demo = 'C:\pf\run\demo'
$Plugins = @(
  @('calculator', '计算器', 300, $null),
  @('calendar', '月历', 300, $null),
  @('clipboard-history', '剪贴板历史', 320, $null),
  @('clock', '时钟', 160, $null),
  @('countdown', '倒数日', 220, @{ dates = '2027-01-01 元旦; 2027-02-06 春节; 25 发工资; 2027-03-12 妈妈生日; 2026-12-01 搬家' }),
  @('daily-log', '每日记录', 300, @{ __folders = @("$Demo\日志") }),
  @('github', 'GitHub 仓库动态', 380, @{ repo = 'microsoft/PowerToys' }),
  @('launcher', '启动器', 220, @{ __launch = @(
      @{ id = '1'; path = 'C:\Windows\System32\notepad.exe'; name = '记事本' }, @{ id = '2'; path = 'C:\Windows\System32\calc.exe'; name = '计算器' },
      @{ id = '3'; path = 'C:\Windows\System32\mspaint.exe'; name = '画图' }, @{ id = '4'; path = "$Demo\项目资料"; name = '项目资料' }, @{ id = '5'; path = "$Demo\报销单.xlsx"; name = '报销单.xlsx' }) }),
  @('notes', '便签', 220, @{}),
  @('now-playing', '正在播放', 200, $null),
  @('pc-status', '电脑状态', 240, $null),
  @('pomodoro', '番茄钟', 240, $null),
  @('recipes', '菜谱', 400, $null),
  @('tally', '计数器', 240, $null),
  @('todo', '待办', 260, $null),
  @('translator', '翻译', 380, $null),
  @('tree-todo', '多层级待办', 320, $null),
  @('weather', '天气', 200, @{ city = '上海' })
)
if (-not (Get-Variable Only -ErrorAction SilentlyContinue) -or -not $Only) { $Only = '' }
if ($Only) { $want = $Only -split ','; $Plugins = @($Plugins | Where-Object { $want -contains $_[0] }) }
$Spot = '620,40'
$Tall = 820
# Where the fences with settings wait for the new start: six places beside and under the pictures' place.
$Parks = '10,10', '10,440', '1230,10', '1230,440', '420,470', '800,470'
$Fid = @{}
function GreyWall() {
  $bm = New-Object Drawing.Bitmap 32, 32; $gr = [Drawing.Graphics]::FromImage($bm); $gr.Clear([Drawing.Color]::FromArgb(196, 200, 206)); $gr.Dispose()
  $p = "$PfRun\wall-grey.bmp"; $bm.Save($p, [Drawing.Imaging.ImageFormat]::Bmp); $bm.Dispose()
  [G]::SystemParametersInfoW(0x14, 0, $p, 3) | Out-Null
}
# The content of the fence $fid: its height in px from the content's top to the lowest row of
# pixels that differs from the plate (the row 10 px over the fence's bottom edge is the plate),
# and whether that row is within 14 px of the fence's bottom (the content reaches it).
function ContentEnd([string]$fid, [string]$title, [string]$name) {
  $r = (FenceGet $fid).windowRect; $w = DumpOf $title 6
  $top = [int][double](DumpVal $w 'content_y')
  $x0 = $r.x + 14; $wide = $r.w - 28; $high = $r.h - $top - 10
  $b = Crop $name $x0 ($r.y + $top) $wide ($high + 1)
  $px = [Px]::Pixels($b); $b.Dispose()
  $ref = $high * $wide; $end = 0
  for ($y = $high - 1; $y -ge 0 -and -not $end; $y--) {
    $row = $y * $wide
    for ($x = 0; $x -lt $wide; $x++) {
      $a = $px[$row + $x]; $p = $px[$ref + $x]
      if ([math]::Abs((($a -shr 16) -band 255) - (($p -shr 16) -band 255)) -gt 14 -or [math]::Abs((($a -shr 8) -band 255) - (($p -shr 8) -band 255)) -gt 14 -or [math]::Abs(($a -band 255) - ($p -band 255)) -gt 14) { $end = $y + 1; break }
    }
  }
  $own = DumpVal $w 'script_rows_end'
  return @($end, [int]($high - $end -lt 14), "$own")
}
# The input row of a view: its widest part that is as tall as a box.
function BoxPart($title) { return (PCells $title | Where-Object { ($_.r - $_.l) -gt 250 -and ($_.b - $_.t) -ge 24 } | Sort-Object t | Select-Object -Last 1).i }

# What is done in each fence before its pictures.
$Act = @{
  'calculator' = {
    foreach ($e in '1280*0.85', 'ans/12', 'sqrt(2)*100') { Tap (PPt '计算器' 0 0.4); Start-Sleep -Milliseconds 300; Keys $e; Key 0x0D 700 }
  }
  'clipboard-history' = {
    foreach ($t in '订单号 20261218-0457', '周五 14:00 三楼会议室，带上季度报表', 'https://example.com/docs/release-notes') { Set-Clipboard -Value $t; Start-Sleep -Milliseconds 1500 }
  }
  'pomodoro' = { Tap (PPt '番茄钟' 200); Start-Sleep -Seconds 2 }
  'tally' = {
    foreach ($n in '喝水', '俯卧撑') { Tap (PPt '计数器' (BoxPart '计数器') 0.3); Start-Sleep -Milliseconds 300; Keys $n; Key 0x0D 800 }
    # The + of each counter: the parts in the fourth cell of a row.
    $plus = @(PCells '计数器' | Where-Object { $_.i % 100 -eq 3 } | Sort-Object t)
    $times = 2, 6, 15
    for ($k = 0; $k -lt $plus.Count -and $k -lt 3; $k++) { $p = PPt '计数器' $plus[$k].i; Go $p; foreach ($n in 1..$times[$k]) { MDown; Start-Sleep -Milliseconds 50; MUp; Start-Sleep -Milliseconds 220 } }
  }
  'todo' = {
    foreach ($t in '给客户回邮件', '订周五的会议室', '整理上个月的发票', '取快递') { Tap (PPt '待办' 0 0.4); Start-Sleep -Milliseconds 300; Keys $t; Key 0x0D 800 }
    $rows = @(PCells '待办' | Where-Object { $_.i -ge 100 } | Sort-Object t)
    if ($rows.Count -ge 2) { Tap (PPt '待办' $rows[1].i 0.03) }
  }
  'translator' = {
    # Into English: the language button at the right turns the view into a list, whose first language it is.
    Tap (PPt '翻译' 2); Start-Sleep -Milliseconds 900
    Info 'translator: the list of languages' (PList '翻译')
    Tap (PPt '翻译' 100 0.2); Start-Sleep -Milliseconds 900
    Tap (PPt '翻译' 100 0.4 0.3); Start-Sleep -Milliseconds 400
    Keys '下周三下午两点开会，请提前把材料发给我。'
    Chord 0x11 0x0D; Start-Sleep -Seconds 7
  }
  'tree-todo' = {
    foreach ($t in '写周报', '>收集数据', '>画图表', '订周五的会议室', '给客户回电话') { Tap (PPt '多层级待办' (BoxPart '多层级待办') 0.4); Start-Sleep -Milliseconds 300; Keys $t; Key 0x0D 900 }
  }
}

Case 'setup'
CloseWindows
[Anim]::Set($true)
New-Item -ItemType Directory -Force "$Demo\日志", "$Demo\项目资料" | Out-Null
Set-Content "$Demo\报销单.xlsx" 'x'
# Today's lines of the daily log, as the plugin writes them.
$month = Get-Date -Format 'yyyy-MM'; $day = Get-Date -Format 'yyyy-MM-dd'
New-Item -ItemType Directory -Force "$Demo\日志\$month" | Out-Null
[IO.File]::WriteAllText("$Demo\日志\$month\$day.md", "# $day`n`n- 09:12 回复了客户的邮件`n- 10:30 项目周会，确认了下周的发布日期`n- 14:05 整理报销单`n", (New-Object Text.UTF8Encoding($false)))
Get-ChildItem $PfExtra -Directory | ForEach-Object { PfPlacePlugin $_.FullName $_.Name }
Set-Culture zh-CN
GreyWall
PfStart -Lang zh-CN -Script (DumpScript 400 60 3000) -LogLevel 'pecofence=debug'
Pf settings set tools.enabled true | Out-Null
Pf settings set theme light | Out-Null
ClearFences | Out-Null
[G]::MoveTo(1500, 300)
Info 'the program' "$(Pf --version)"

Case 'the fences with settings: made, then their settings written while PecoFence is not running'
$n = 0
foreach ($p in $Plugins) { if ($null -ne $p[3]) { $Fid[$p[0]] = PfPluginFence $p[1] "$($Parks[$n % 6]),360,$($p[2])" $p[0]; $n++; Start-Sleep -Milliseconds 900 } }
if ($n) {
  Start-Sleep -Seconds 3
  PfQuit
  $c = Config
  foreach ($p in $Plugins) {
    if ($null -eq $p[3]) { continue }
    $f = $Fid[$p[0]]; $s = $c.scripts.$f
    if (-not $s.settings) { SetProp $s 'settings' ([pscustomobject]@{}) }
    foreach ($k in $p[3].Keys) { SetProp $s.settings $k $p[3][$k] }
    if ($p[0] -eq 'notes') {
      if (-not $c.notes) { SetProp $c 'notes' ([pscustomobject]@{}) }
      SetProp $c.notes $f "周末要做的事`n[x] 订餐厅`n[ ] 给车加油`n[ ] 取快递"
    }
    if ($p[0] -eq 'daily-log') {
      # The plugin keeps its fence's folder in a data file of its own.
      New-Item -ItemType Directory -Force "$PfApp\config\plugins-data\daily-log" | Out-Null
      [IO.File]::WriteAllText("$PfApp\config\plugins-data\daily-log\$f-folder.txt", "$Demo\日志", (New-Object Text.UTF8Encoding($false)))
    }
  }
  [IO.File]::WriteAllText("$PfApp\config\config.json", ($c | ConvertTo-Json -Depth 30))
  PfStart -Lang zh-CN -Script (DumpScript 400 60 3000) -LogLevel 'pecofence=debug'
  Start-Sleep -Seconds 12
}

$Lines = @()
foreach ($p in $Plugins) {
  $id = $p[0]; $title = $p[1]
  Case "$id"
  if ($Fid[$id]) { $f = $Fid[$id]; Pf fence move $f --rect "$Spot,360,$Tall" | Out-Null; Start-Sleep -Seconds 3 }
  else { $f = PfPluginFence $title "$Spot,360,$Tall" $id; Start-Sleep -Seconds 5 }
  if ($Act[$id]) { & $Act[$id] }
  Away
  Start-Sleep -Milliseconds 1200
  $e = ContentEnd $f $title "A-$id"
  $Lines += "$id" + [char]9 + $e[0] + [char]9 + $e[1] + [char]9 + $e[2]
  Info "$id content" "height $($e[0]) px, reaches the bottom $($e[1]), the build's number $($e[2]) | $(Out1 $f)"
  Pf fence delete $f | Out-Null; Start-Sleep -Seconds 1
}
[IO.File]::WriteAllLines("$PfShots\heights.tsv", $Lines)

Case 'against the heights of the version before'
$beforeFile = "$PfExtra\heights-before.tsv"
if (Test-Path $beforeFile) {
  $before = @{}; Get-Content $beforeFile | ForEach-Object { $c = $_ -split [char]9; if ($c.Count -ge 3) { $before[$c[0]] = $c } }
  foreach ($line in $Lines) {
    $c = $line -split [char]9; $b = $before[$c[0]]
    if (-not $b) { Info "$($c[0]): not in the file of the version before" ''; continue }
    if ('github', 'recipes' -contains $c[0] -or $c[2] -eq '1' -or $b[2] -eq '1') { Info "$($c[0]): listed, not compared" "before $($b[1]) px, now $($c[1]) px$(if ($c[2] -eq '1' -or $b[2] -eq '1') { ' (the content reaches the fence''s bottom)' })"; continue }
    Check "$($c[0]) is no taller than on the version before" ([int]$c[1] -le [int]$b[1] + 4) "before $($b[1]) px, now $($c[1]) px"
  }
} else { Info 'no heights-before.tsv in the extra folder: nothing compared' '' }
Check 'errors in the log' (@(PfLogErrors).Count -eq 0) ((PfLogErrors) -join ' | ')
Set-Culture en-US
[Anim]::Set($false)
