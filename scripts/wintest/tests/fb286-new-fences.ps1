# 新栅栏也用这些设置 (feedback #286 point 1, #293, #279 point 2): the 外观 and 布局 of one fence
# are kept for the fences made later. A debug build: the page is read over CDP.
#   A  the row on Settings › 栅栏: nothing kept, 用于新栅栏, what the row says on this fence, on
#      another one and for a note; the fences that exist keep their settings
#   B  every way a fence is made takes them: a rectangle on the desktop, the tray menu, a fence's
#      menu, a new tab, the command line, a folder, a smart fence, a note, a plugin, 快速添加
#   C  a tab torn off a group is no new fence: it keeps its own settings
#   D  默认图标大小 moved with them and can be changed alone; a restart, an export and an import
#      keep them; the fence they came from can change without them
#   E  several fences edited together: the row is gone; 恢复默认: the next fence is a plain one
#      and 默认图标大小 is what it was
#   --var Part=O  the kept settings in the released 0.5.6 and back (manual: run.sh --extra <folder
#      with the files of the 0.5.6 portable zip>)
# On a build before it A2 on fail (no such row). Works at 100 % and 150 %.
trap { PfTrap $_; continue }
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class NfScr {
  [StructLayout(LayoutKind.Sequential)] public struct PT { public int X, Y; }
  [DllImport("user32.dll")] static extern IntPtr MonitorFromPoint(PT p, uint f);
  [DllImport("shcore.dll")] static extern int GetDpiForMonitor(IntPtr m, int t, out uint x, out uint y);
  // The primary monitor's scale now, as a factor (1.5 at 150 %).
  public static double K() { uint x, y; GetDpiForMonitor(MonitorFromPoint(new PT(), 1), 0, out x, out y); return x / 96.0; }
}
'@
# Under tests/free-placement.sh, --var Scale=150 asks for a session of 2400x1350 at 150 % first
# (NfScaleBack at the end asks for 1600x900 at 100 % again). Every length below is in DIPs times the
# scale the monitor has.
if (-not (Get-Variable Scale -ErrorAction SilentlyContinue)) { $Scale = 100 }
if ([int]$Scale -ne 100) {
  Set-Content C:\pf\resize-want.txt "$([int](1600 * [int]$Scale / 100))x$([int](900 * [int]$Scale / 100))@$Scale" -Encoding ASCII
  for ($k = 0; $k -lt 150 -and (Test-Path C:\pf\resize-want.txt); $k++) { Start-Sleep -Seconds 1 }
  Start-Sleep -Seconds 6
}
function NfScaleBack() {
  if ([int]$Scale -eq 100) { return }
  Set-Content C:\pf\resize-want.txt '1600x900' -Encoding ASCII
  for ($k = 0; $k -lt 150 -and (Test-Path C:\pf\resize-want.txt); $k++) { Start-Sleep -Seconds 1 }
}
$K = [NfScr]::K()
function D($v) { return [int][math]::Round($v * $K) }

if (-not (Get-Variable Part -ErrorAction SilentlyContinue)) { $Part = 'A' }
$Kept = '64 16 clear #0078D4 large name'
# The kept settings a fence has, in one line.
function Look($f) { if (-not $f) { return 'no fence' }; return "$($f.iconSize) $($f.spacingPx) $($f.opacity) $($f.tint) $($f.titleSize) $($f.sort)" }
function LookOf($t) { return (Look (FenceGet $t)) }
function Ids() { return @((PfJson fence list) | Where-Object { $_ -and $_.id } | ForEach-Object { "$($_.id)" }) }
# The one fence that was not there before.
function NewOne($before) { for ($i = 0; $i -lt 20; $i++) { $n = @(Ids | Where-Object { $before -notcontains $_ }); if ($n.Count) { return (FenceGet $n[0]) }; Start-Sleep -Milliseconds 250 }; return $null }
function RowText() { return "$(Js "document.querySelector('#fenceNew .s').textContent")" }
function Button($id) { return "$(Js "(() => { const b = document.getElementById('$id'); return b && !b.hidden && b.getClientRects().length ? b.textContent : ''; })()")" }
function RowSeen() { return [bool](Js "(() => { const e = document.getElementById('fenceNew'); return !!e && e.getClientRects().length > 0; })()") }
function Pick($t) { FenceIds; PageClick "#fenceList .fence-row[data-id=""$($script:Id[$t])""] .name"; Start-Sleep -Milliseconds 700 }
function MenuWith($regex) {
  for ($i = 0; $i -lt 40; $i++) { foreach ($m in @([W]::Tops('#32768'))) { if ((MenuTexts $m) -match $regex) { return $m } }; Start-Sleep -Milliseconds 100 }
  return [IntPtr]::Zero
}
# A row of a submenu of the menu of fence $t.
function SubPick($t, $parent, $row) {
  $r = (FenceGet $t).windowRect
  [G]::RClick([int]($r.x + (D 60)), [int]($r.y + (D 16))); $m = MenuWin 6
  $p = MenuPoint $m $parent
  if (-not $p) { Log "no '$parent' in: $(MenuTexts $m)"; CloseMenus; return $null }
  [G]::MoveTo($p[0] - 20, $p[1]); Start-Sleep -Milliseconds 150; [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 900
  $t = MenuPick $row (MenuWith $row)
  if (-not $t) { CloseMenus; Esc }
  return $t
}
function CloseSettings() { foreach ($h in @([W]::Tops('PecoFence.Settings'))) { [L]::PostMessageW($h, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null }; Start-Sleep -Seconds 1 }
function Esc() { [G]::Press(0x1B); Start-Sleep -Milliseconds 700 }
function Tune($t) {
  foreach ($p in @(@('iconSize', '64'), @('spacingPx', '16'), @('opacity', 'clear'), @('tint', '0078D4'), @('titleSize', 'large'), @('sort', 'name'))) { Pf fence set $t $p[0] $p[1] | Out-Null }
}

Case 'setup'
CloseWindows
$env:PECOFENCE_WEBVIEW_ARGS = '--remote-debugging-port=9352'
foreach ($n in '周报.txt', '预算.txt', '照片.txt') { DeskFile $n | Out-Null }
[G]::SystemParametersInfoW(0x25, 1, [NullString]::Value, 3) | Out-Null
PfPlacePlugin 'C:\pf\kit\assets\tab-probe' 'tab-probe'
PfStart -Lang zh-CN -Script (DumpScript 400 30)
Start-Sleep -Seconds 2
Pf settings set featureTips false | Out-Null
Pf settings set tools.enabled true | Out-Null
ClearFences | Out-Null
Pf fence create --title 工作 --rect "$(D 1180),$(D 40),$(D 380),$(D 240)" | Out-Null
Pf fence create --title 资料 --rect "$(D 1180),$(D 300),$(D 380),$(D 200)" | Out-Null
Pf fence create --tool note --title 便签 --text '买票' --rect "$(D 1180),$(D 520),$(D 300),$(D 180)" | Out-Null
Pf item move "$PfDesk\周报.txt" --to 工作 | Out-Null
Pf item move "$PfDesk\预算.txt" --to 资料 | Out-Null
Tune 工作
Start-Sleep -Seconds 2
FenceIds
$plain = LookOf 资料
Log "tuned: $(LookOf 工作); the other: $plain; note: $(LookOf 便签)"

if ($Part -eq 'A') {
Case 'A the row'
Check 'A1 settings open over CDP' (PfSettings)
PageClick 'nav a[data-page=fences]'; Start-Sleep -Milliseconds 800
Pick 工作
Check 'A2 nothing is kept: one button, 用于新栅栏' ((Button 'fenceNewUse') -eq '用于新栅栏' -and (Button 'fenceNewClear') -eq '') "'$(Button 'fenceNewUse')' '$(Button 'fenceNewClear')' $(RowText)"
Js "document.getElementById('fenceNew').scrollIntoView({ block: 'center' })" | Out-Null; Start-Sleep -Milliseconds 400
Shot 'a2-nothing-kept'
PageClick '#fenceNewUse'; Start-Sleep -Milliseconds 1200
Check 'A3 the row says new fences are like this one, and 恢复默认 is there' ((RowText) -eq '以后新建的栅栏和这个栅栏的外观、布局一样' -and (Button 'fenceNewUse') -eq '' -and (Button 'fenceNewClear') -eq '恢复默认') "$(RowText) '$(Button 'fenceNewUse')' '$(Button 'fenceNewClear')'"
Shot 'a3-kept'
Pick 资料
Check 'A4 on another fence it names the fence they came from' ((RowText) -eq '以后新建的栅栏用的是从“工作”保存的外观和布局' -and (Button 'fenceNewUse') -eq '改用这些设置') "$(RowText) '$(Button 'fenceNewUse')'"
Js "document.getElementById('fenceNew').scrollIntoView({ block: 'center' })" | Out-Null; Start-Sleep -Milliseconds 400
Shot 'a4-another-fence'
Pick 便签
Check 'A5 a note has no such row' (-not (RowSeen)) ''
Check 'A6 the fences that exist keep their settings' ((LookOf 资料) -eq $plain -and (LookOf 工作) -eq $Kept) "$(LookOf 资料) ; $(LookOf 工作)"
$j = PfJson settings get newFences
Check 'A7 the configuration names the fence' ($j.from -eq '工作' -and $j.view.iconSize -eq 64) ($j | ConvertTo-Json -Depth 5 -Compress)

Case 'B every way a fence is made'
CloseSettings
$b = Ids
$r = FreeRect (D 260) (D 200) (D 80) (D 80)
DragTo $r[0] $r[1] ($r[0] + (D 220)) ($r[1] + (D 160)) 12
$o = WaitWin 'PecoFence.MarqueeOffer' 4
if ($o -ne [IntPtr]::Zero) { $q = Rect $o; [G]::Click([int]($q.R - (D 30)), [int](($q.T + $q.B) / 2)) }
Start-Sleep -Milliseconds 900; Esc
$f = NewOne $b
Check 'B1 a rectangle on the desktop' ((Look $f) -eq $Kept) (Look $f)
$b = Ids; $p = TrayPick '^新建栅栏'; Start-Sleep -Milliseconds 900; Esc
$f = NewOne $b
$w = $f.windowRect.w
# Three columns of 64 + 32 + 16 DIPs.
Check 'B2 the tray menu, three columns of the kept icons wide' ((Look $f) -eq $Kept -and [math]::Abs($w - (D 336)) -le 2) "picked $p; $(Look $f); width $w, three columns $(D 336)"
$b = Ids; $p = SubPick 资料 '^添加到桌面' '^新建栅栏$'; Start-Sleep -Milliseconds 900; Esc
$f = NewOne $b
Check 'B3 the menu of a fence' ((Look $f) -eq $Kept) "picked $p; $(Look $f)"
$b = Ids; $p = SubPick 资料 '^新建' '^标签页$'; Start-Sleep -Milliseconds 1200; Esc
$f = NewOne $b
Check 'B4 a new tab: its own icon size, spacing and title size; the plate is the window''s' ($f.iconSize -eq 64 -and $f.spacingPx -eq 16 -and $f.titleSize -eq 'large' -and $f.opacity -eq 'default') "picked $p; $(Look $f)"
$tab = "$($f.id)"
Pf fence create --title 命令行 --rect "$(D 60),$(D 560),$(D 300),$(D 180)" | Out-Null
Check 'B5 the command line' ((LookOf 命令行) -eq $Kept) (LookOf 命令行)
New-Item -ItemType Directory -Force "$PfRun\项目" | Out-Null; Set-Content "$PfRun\项目\a.txt" 'a'
Pf fence create --portal "$PfRun\项目" | Out-Null; Start-Sleep -Milliseconds 700
Check 'B6 a folder' ((LookOf 项目) -eq $Kept) (LookOf 项目)
Pf fence create --smart downloads | Out-Null; Start-Sleep -Milliseconds 700
$f = @((PfJson fence list) | Where-Object { $_.smart })[0]; $f = FenceGet "$($f.id)"
Check 'B7 a smart fence, the newest first' ((Look $f) -eq ($Kept -replace 'name$', 'date') -and -not $f.reverse) (Look $f)
Pf fence create --tool note --title 新便签 --text '一' | Out-Null; Start-Sleep -Milliseconds 700
$f = FenceGet 新便签
Check 'B8 a note takes the look' ($f.opacity -eq 'clear' -and $f.tint -eq '#0078D4' -and $f.titleSize -eq 'large') (Look $f)
$probe = PfPluginFence '插件' "$(D 420),$(D 560),$(D 300),$(D 160)" 'tab-probe'
$f = FenceGet $probe
Check 'B9 a plugin takes the look' ($f.opacity -eq 'clear' -and $f.tint -eq '#0078D4' -and $f.titleSize -eq 'large') (Look $f)
$b = Ids
Check 'B10 the settings page again' (PfSettings)
Js "chrome.webview.postMessage({ type: 'action', name: 'addTemplate', template: 'music' })" | Out-Null; Start-Sleep -Seconds 2
$f = NewOne $b
Check 'B11 快速添加' ((Look $f) -eq $Kept) (Look $f)
Shot 'b-all-ways'

Case 'C a tab torn off is no new fence'
Pf fence set 资料 iconSize 32 | Out-Null
Pf fence merge 资料 --into 命令行 | Out-Null; Start-Sleep -Seconds 1
Pf fence detach 资料 | Out-Null; Start-Sleep -Seconds 1
$f = FenceGet 资料
Check 'C1 it keeps its own settings' ($f.iconSize -eq 32 -and $f.spacingPx -eq 0 -and $f.titleSize -eq 'normal' -and $f.opacity -eq 'default') (Look $f)

Case 'D the icon size, a restart, an export and an import'
Check 'D1 默认图标大小 is the kept size' ("$(Pf settings get iconSize)".Trim() -eq '64') "$(Pf settings get iconSize)"
Pf settings set iconSize 96 | Out-Null
Pf fence create --title 大图标 --rect "$(D 60),$(D 300),$(D 300),$(D 180)" | Out-Null
Check 'D2 changed alone, a new fence takes it with the rest as kept' ((LookOf 大图标) -eq ($Kept -replace '^64', '96')) (LookOf 大图标)
Pf settings set iconSize 64 | Out-Null
Pf fence set 工作 opacity solid | Out-Null
Pf config export "$PfRun\kept.json" | Out-Null
PfQuit; PfStart -Lang zh-CN -Script (DumpScript 400 20); Start-Sleep -Seconds 3
Pf fence create --title 重启后 --rect "$(D 60),$(D 60),$(D 300),$(D 180)" | Out-Null
Check 'D3 after a restart, and with the fence they came from changed since' ((LookOf 重启后) -eq $Kept) (LookOf 重启后)
Pf settings set newFences null | Out-Null
Pf fence create --title 清掉后 --rect "$(D 400),$(D 60),$(D 300),$(D 180)" | Out-Null
Check 'D4 cleared by the command line, 默认图标大小 with it' ((LookOf 清掉后) -eq '48 0 default  normal manual') (LookOf 清掉后)
Pf config import "$PfRun\kept.json" | Out-Null; Start-Sleep -Seconds 4
Pf fence create --title 导入后 --rect "$(D 400),$(D 60),$(D 300),$(D 180)" | Out-Null
Check 'D5 an imported configuration brings them' ((LookOf 导入后) -eq $Kept) (LookOf 导入后)

Case 'E several fences, and back to the default'
Check 'E1 settings open' (PfSettings)
PageClick 'nav a[data-page=fences]'; Start-Sleep -Milliseconds 800
Pick 工作
FenceIds
PageClick "#fenceList .fence-row[data-id=""$($script:Id['导入后'])""] .box"; Start-Sleep -Milliseconds 700
Check 'E2 no such row while several fences are edited' (-not (RowSeen)) ''
Pick 工作
PageClick '#fenceNewClear'; Start-Sleep -Milliseconds 1200
Check 'E3 恢复默认: nothing is kept' ((Button 'fenceNewUse') -eq '用于新栅栏' -and (Button 'fenceNewClear') -eq '' -and "$(Pf settings get newFences)".Trim() -eq 'null') "$(RowText)"
Pf fence create --title 默认 --rect "$(D 400),$(D 300),$(D 300),$(D 180)" | Out-Null
Check 'E4 the next fence is a plain one' ((LookOf 默认) -eq '48 0 default  normal manual' -and "$(Pf settings get iconSize)".Trim() -eq '48') "$(LookOf 默认); 默认图标大小 $(Pf settings get iconSize)"
Check 'no error in the log' (@(PfLogErrors).Count -eq 0) "$(@(PfLogErrors) | Select-Object -First 3)"
}

if ($Part -eq 'O') {
Case 'O the kept settings in 0.5.6 and back'
$old = "$PfExtra\pecofence.exe"
Check 'O1 the files of the 0.5.6 portable zip are beside the kit (--extra)' (Test-Path $old) $old
Check 'O2 settings open' (PfSettings)
PageClick 'nav a[data-page=fences]'; Start-Sleep -Milliseconds 800
Pick 工作
PageClick '#fenceNewUse'; Start-Sleep -Milliseconds 1200
Pf fence create --title 新的 --rect "$(D 60),$(D 60),$(D 300),$(D 180)" | Out-Null
$now = @((PfJson fence list) | ForEach-Object { "$($_.title)" }) -join ','
New-Item -ItemType Directory -Force "$PfRun\this" | Out-Null; Copy-Item "$PfApp\*.exe" "$PfRun\this" -Force
PfQuit
Copy-Item "$PfExtra\*.exe" $PfApp -Force
PfStart -Lang zh-CN; Start-Sleep -Seconds 4
$then = @((PfJson fence list) | ForEach-Object { "$($_.title)" }) -join ','
Check 'O3 0.5.6 reads the configuration: every fence, with the look it has' ($then -eq $now -and (LookOf 新的) -eq $Kept) "$now ; $then ; $(LookOf 新的)"
Pf fence create --title 旧版新建 --rect "$(D 400),$(D 60),$(D 300),$(D 180)" | Out-Null
Check 'O4 a fence made there is a plain one, with the icon size' ((LookOf 旧版新建) -eq '64 0 default  normal manual') (LookOf 旧版新建)
PfQuit
Copy-Item "$PfRun\this\*.exe" $PfApp -Force
PfStart -Lang zh-CN; Start-Sleep -Seconds 4
Check 'O5 back in this build: every fence is there, nothing is kept' ((LookOf 新的) -eq $Kept -and "$(Pf settings get newFences)".Trim() -eq 'null') "$(LookOf 新的); $(Pf settings get newFences)"
}
PfQuit
NfScaleBack