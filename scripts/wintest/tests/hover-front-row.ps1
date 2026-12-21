# 「悬停展开时显示在窗口前面」 in 栅栏选项 (设置 › 栅栏): the row is there for every fence (until 0.5.6
# only for one docked at the top of its screen), under 停靠到屏幕顶部; its switch sets the chosen
# fence and the row stays when the fence is rolled up or docked. Debug build (the settings page
# over CDP), Chinese interface, 1600x900 at 100 %.
function FWin($t) { return [G]::FindWindowW('PecoFence.Fence', $t) }
function SaveCrop($name, $x, $y, $w, $h) { $b = Crop $name $x $y $w $h; $b.Dispose() }
function WinCrop($name, $h) { $r = Rect $h; SaveCrop $name $r.L $r.T ($r.R - $r.L) ($r.B - $r.T) }
function Pick($title) {
  $id = Js "(() => { const s = document.getElementById('fenceSel'); const o = [...s.options].find(o => o.textContent.includes('$title')); if (!o) return null; s.value = o.value; s.dispatchEvent(new Event('change')); return o.value; })()"
  Start-Sleep -Milliseconds 900
  return $id
}
function RowShown() { return [bool](Js "(() => { const c = document.getElementById('fenceRaiseOnHover'); return !!c && !c.hidden && c.getBoundingClientRect().height > 20; })()") }
function WaitRow($want, $sec = 4) { for ($i = 0; $i -lt $sec * 5; $i++) { if ((RowShown) -eq $want) { return $true }; Start-Sleep -Milliseconds 200 }; return $false }
function KeyOn($title) { return ("$((Pf fence get $title) -replace '\s+', ' ')" -match '"raiseOnHover": ?true') }
function ShowRow() { Js "(() => { document.getElementById('fenceDock').closest('.card').scrollIntoView({ block: 'center', behavior: 'instant' }); return 1; })()" | Out-Null; Start-Sleep -Milliseconds 700 }
trap { PfTrap $_; continue }

Case 'setup'
CloseWindows
[G]::SystemParametersInfoW(0x25, 1, [NullString]::Value, 3) | Out-Null
GreyWallpaper
$env:PECOFENCE_WEBVIEW_ARGS = '--remote-debugging-port=9352'
PfStart -Lang 'zh-CN'
Start-Sleep -Seconds 3
Pf settings set theme light | Out-Null
ClearFences | Out-Null
Pf fence set inbox desktopLayout false | Out-Null
Pf fence move inbox --x 40 --y 640 | Out-Null
Pf fence resize inbox --w 300 --h 200 | Out-Null
Pf fence create --title 抽屉 --rect '40,300,320,240' | Out-Null
Pf fence create --title 工作 --rect '400,300,320,220' | Out-Null
Start-Sleep -Seconds 1
Pf fence dock-top 抽屉 | Out-Null; Start-Sleep -Milliseconds 1500
ParkMouse 600 860
$ok = PfSettings
Check 'settings open' $ok ''
$s = [G]::FindWindowW('PecoFence.Settings', [NullString]::Value)
[L]::MoveWindow($s, 760, 30, 830, 830, $true) | Out-Null; Start-Sleep -Milliseconds 700
Js "document.querySelector('[data-page=fences]').click()" | Out-Null; Start-Sleep -Milliseconds 900

Case 'every fence has the row'
Pick '抽屉' | Out-Null; ShowRow
$sw = Js "document.querySelector('[data-fence=raiseOnHover]').getAttribute('aria-checked')"
Check 'docked at the top (抽屉): the row is there under 停靠到屏幕顶部, its switch is off' ((RowShown) -and $sw -eq 'false') "shown=$(RowShown) switch=$sw"
WinCrop 'hover-row-docked' $s
Pick '工作' | Out-Null; ShowRow
$sw = Js "document.querySelector('[data-fence=raiseOnHover]').getAttribute('aria-checked')"
Check 'not docked, open (工作): the row is there, its switch is off' ((RowShown) -and $sw -eq 'false') "shown=$(RowShown) switch=$sw"
WinCrop 'hover-row-not-docked' $s
Pick '桌面' | Out-Null; ShowRow
Check '桌面: the row is there' (RowShown) "shown=$(RowShown)"

Case 'the switch sets the fence that is chosen, and the row stays when the fence is rolled or moved'
Pick '工作' | Out-Null; ShowRow
PageClick '[data-fence=raiseOnHover]'; Start-Sleep -Milliseconds 800
Check 'the switch turns the option of 工作 on, 抽屉 keeps its own' ((KeyOn '工作') -and -not (KeyOn '抽屉')) "raiseOnHover 工作=$(KeyOn '工作') 抽屉=$(KeyOn '抽屉')"
Pf fence roll 工作 | Out-Null; Start-Sleep -Milliseconds 1200
$on = Js "document.querySelector('[data-fence=raiseOnHover]').getAttribute('aria-checked')"
Check '工作 rolled up: the row is there, its switch is on' ((RowShown) -and $on -eq 'true') "shown=$(RowShown) switch=$on"
PageClick '#fenceDock'; Start-Sleep -Milliseconds 1500
Check '工作 docked with the page''s 停靠: the row is there, the value stays' ((RowShown) -and (KeyOn '工作')) "shown=$(RowShown) raiseOnHover on=$(KeyOn '工作'); 工作 at top $((Rect (FWin '工作')).T)"

Case 'end'
$reply = [IntPtr]::Zero; [G]::SendMessageTimeoutW($s, 0x10, [IntPtr]::Zero, [IntPtr]::Zero, 2, 3000, [ref]$reply) | Out-Null
Start-Sleep -Seconds 1
if (PfAlive) { PfQuit }
