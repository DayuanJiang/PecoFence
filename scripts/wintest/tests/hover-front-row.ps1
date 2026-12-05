# 「悬停展开时显示在窗口前面」 in 栅栏选项 (设置 › 栅栏): the row is there only for a fence docked at
# the top of its screen (rolled up, the title row on the top edge), comes in when the fence is
# docked with 停靠 or by the mouse, and goes when the fence is dragged away or opened for good; the
# value stays. Debug build (the settings page over CDP), Chinese interface, 1600x900 at 100 %.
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

Case 'a docked fence has the row, a fence that is not docked has none'
Pick '抽屉' | Out-Null; ShowRow
$sw = Js "document.querySelector('[data-fence=raiseOnHover]').getAttribute('aria-checked')"
Check 'docked (抽屉): the row is there under 停靠到屏幕顶部, its switch is off' ((RowShown) -and $sw -eq 'false') "shown=$(RowShown) switch=$sw"
WinCrop 'hover-row-docked' $s
Pick '工作' | Out-Null; ShowRow
Check 'not docked (工作): no row' (-not (RowShown)) "shown=$(RowShown)"
WinCrop 'hover-row-not-docked' $s
Pick '桌面' | Out-Null; ShowRow
Check 'not docked (桌面): no row' (-not (RowShown)) "shown=$(RowShown)"

Case 'the row comes with 停靠 and its switch sets the fence'
Pick '工作' | Out-Null; ShowRow
PageClick '#fenceDock'
Check '工作 docked with the page''s 停靠: the row comes in' (WaitRow $true) "shown=$(RowShown); 工作 at top $((Rect (FWin '工作')).T)"
Start-Sleep -Milliseconds 800; ShowRow
PageClick '[data-fence=raiseOnHover]'; Start-Sleep -Milliseconds 800
Check 'the switch turns the option of 工作 on' (KeyOn '工作') "raiseOnHover on=$(KeyOn '工作'); 抽屉 on=$(KeyOn '抽屉')"

Case 'the open page follows the mouse: dragged away, dragged back, opened for good'
$r = Rect (FWin '工作')
DragTo ($r.L + 120) ($r.T + 18) ($r.L + 120) 318
Start-Sleep -Milliseconds 1200
$r2 = Rect (FWin '工作')
Check '工作 dragged away from the top by its title: the row goes, the value stays' ((WaitRow $false) -and $r2.T -gt 100 -and (KeyOn '工作')) "shown=$(RowShown) top=$($r2.T) raiseOnHover on=$(KeyOn '工作')"
DragTo ($r2.L + 120) ($r2.T + 18) ($r2.L + 120) 12
Start-Sleep -Milliseconds 1200
$r3 = Rect (FWin '工作')
Check '工作 dragged back to the top edge: the row is back, its switch is on' ((WaitRow $true) -and $r3.T -eq 0 -and (Js "document.querySelector('[data-fence=raiseOnHover]').getAttribute('aria-checked')") -eq 'true') "shown=$(RowShown) top=$($r3.T)"
ParkMouse 600 860; Start-Sleep -Milliseconds 1200
Pf fence unroll 工作 | Out-Null; Start-Sleep -Milliseconds 800
Check '工作 opened for good (unrolled) at the top edge: the row goes' (WaitRow $false) "shown=$(RowShown) rolled=$("$((Pf fence get 工作) -replace '\s+', ' ')" -match '"rolledUp": ?true')"
# Rolled up again by a double-click on its title: docked again.
$r4 = Rect (FWin '工作')
DblClick ($r4.L + 120) ($r4.T + 18); Start-Sleep -Milliseconds 1200
ParkMouse 600 860; Start-Sleep -Milliseconds 800
Check '工作 rolled up again by a double-click on its title: the row is back' (WaitRow $true) "shown=$(RowShown)"
Log "follow lines in the log: $(LogCount 'settings page told that a fence is docked at the top, or no longer')"

Case 'end'
$reply = [IntPtr]::Zero; [G]::SendMessageTimeoutW($s, 0x10, [IntPtr]::Zero, [IntPtr]::Zero, 2, 3000, [ref]$reply) | Out-Null
Start-Sleep -Seconds 1
if (PfAlive) { PfQuit }
