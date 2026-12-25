# 菜单样式 (asked by the owner after feedback #258): Settings › 常规 › 外观 has a row under 菜单颜色 with
# 紧凑 (the default since 2026-12-02: the item menu is Windows' own, so all three menus look alike) and
# Windows 11 (the default of 0.5.4). With 紧凑 the fence menu and the tray menu are the menus Windows
# draws, as up to 0.5.1; before, only the environment variable PECOFENCE_CLASSIC_MENUS did that.
#   the command line sets it, and the next menu that opens has the other look (no restart)
#   the settings page has the row, saves the choice, and the next menu follows
#   the choice is kept over a restart
#   PECOFENCE_CLASSIC_MENUS still makes the menus classic whatever the setting says: the log says so
#   (forced=true) and the row on the page is off with the reason under its title (the only time the row
#   has a line of text there: what the two choices are is behind the row's info mark)
# A debug build (the page is read over CDP):
#   run.sh --bin target/wintest-bin-debug scripts/wintest/tests/menu-style-switch.ps1     (about 2 minutes)
# On a release build the page checks are left out. On 0.5.4 the default is windows11: the first checks fail there.
$env:PECOFENCE_WEBVIEW_ARGS = '--remote-debugging-port=9352'
trap { PfTrap $_; continue }
Add-Type 'using System; using System.Runtime.InteropServices; public static class Mss { [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l); [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h); }'
function MsEsc() { for ($i = 0; $i -lt 5 -and @([W]::Tops('#32768')).Count -gt 0; $i++) { [G]::Press(0x1B); Start-Sleep -Milliseconds 300 } }
function MsSetting() { return "$(Pf settings get menuStyle)".Trim().Trim('"') }
function MsLog($what) { return "$(@(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match $what }) | Select-Object -Last 1)" -replace '^.*? INFO ', '' }
# An open menu: how far apart its first two rows are, in DIPs, and the log's line about its look.
function MsRead($m) {
  if ($m -eq [IntPtr]::Zero) { return [pscustomobject]@{ dip = 0; look = 'no menu' } }
  Start-Sleep -Milliseconds 600
  $rows = @(MenuRows $m | Where-Object { $_.text })
  $dip = [math]::Round(($rows[1].T - $rows[0].T) * 96.0 / [Mss]::GetDpiForWindow($m), 1)
  $look = MsLog 'popup menu look'
  MsEsc
  return [pscustomobject]@{ dip = $dip; look = $look }
}
# The tray menu, asked for as a right-click on the tray icon asks for it (the icon's message to
# PecoFence's own window: the icon itself is under 「显示隐藏的图标」 on some boxes).
function MsTray() {
  $wa = [Windows.Forms.Screen]::PrimaryScreen.WorkingArea
  $x = $wa.Right - 120; $y = $wa.Bottom - 4
  [G]::MoveTo($x - 700, $y - 300); Start-Sleep -Milliseconds 300
  $ctl = [G]::FindWindowW('PecoFence.Control', [NullString]::Value)
  $null = [Mss]::PostMessageW($ctl, 0x8003, [IntPtr]($x -bor ($y -shl 16)), [IntPtr](0x7B -bor (1 -shl 16)))
  return (MsRead (MenuWin 6))
}
function MsFence() {
  $f = @(@(PfJson fence list) | Where-Object { $_ -and $_.title -and $_.windowRect -and $_.windowRect.w -ge 200 })[0]
  $x = $f.windowRect.x + [int]($f.windowRect.w / 2); $y = $f.windowRect.y + 14
  [G]::MoveTo($x, $y); Start-Sleep -Milliseconds 500; [G]::RClick($x, $y)
  return (MsRead (MenuWin 8))
}
function MsIsW11($r) { return ($r.dip -eq 32 -and $r.look -match 'look="windows 11"') }
# Windows' own rows: 22 DIPs at 100 %, within a pixel's rounding at other scales.
function MsIsClassic($r) { return ($r.dip -ge 21 -and $r.dip -le 23.5 -and $r.look -match 'look="classic"') }

Case 'the command line sets 菜单样式, and the next menu follows'
PfStart -Lang 'zh-CN'
Start-Sleep -Seconds 5
Check 'the default is compact' ((MsSetting) -eq 'compact') (MsSetting)
$t = MsTray; $f = MsFence
Check '紧凑 by default: the tray menu and the fence menu are Windows'' classic menus' ((MsIsClassic $t) -and (MsIsClassic $f)) "tray $($t.dip) DIPs, fence $($f.dip) DIPs; $($f.look)"
Check '紧凑: the log says the setting made them so' ($f.look -match 'reason="?the setting menuStyle is compact' -and $f.look -match 'forced=false') $f.look
$out = "$(Pf settings set menuStyle windows11 2>&1)"
Check 'the command line takes menuStyle windows11' ((MsSetting) -eq 'windows11') $out
$t = MsTray; $f = MsFence
Check 'Windows 11: the next tray menu and fence menu have rows 32 DIPs apart in the look of Windows 11''s menus, without a restart' ((MsIsW11 $t) -and (MsIsW11 $f)) "tray $($t.dip) DIPs, fence $($f.dip) DIPs; $($f.look)"
$set = MsLog 'menu style set'
Check 'the log has the change of the setting' ($set -match 'style=Windows11') $set
Pf settings set menuStyle compact | Out-Null
$t = MsTray
Check '紧凑 again: the next tray menu is the classic one' (MsIsClassic $t) "tray $($t.dip) DIPs; $($t.look)"

if ($PfDebugBuild) {
  Case 'the settings page has the row and saves the choice'
  Check 'settings open over CDP' (PfSettings)
  $card = Js "(() => { const s = document.querySelector('[data-bind=menuStyle]'); if (!s) return null; const c = s.closest('.card'); const mark = c.querySelector('.info'); return { title: c.querySelector('.t').textContent, line: c.querySelector('.s').offsetHeight ? c.querySelector('.s').textContent : '', mark: !!(mark && mark.offsetWidth), info: c.querySelector('.s').textContent, above: !!(c.previousElementSibling && c.previousElementSibling.querySelector('[data-bind=menuColor]')), options: [...s.options].map(o => o.value + '=' + o.textContent).join(' | '), value: s.value, off: s.disabled }; })()"
  Check 'the row 菜单样式 is right under 菜单颜色, with 紧凑 and Windows 11, 紧凑 chosen, no line of text under its title' ($card -and $card.title -eq '菜单样式' -and $card.line -eq '' -and $card.above -and $card.options -eq 'compact=紧凑 | windows11=Windows 11' -and $card.value -eq 'compact' -and -not $card.off) "$($card | ConvertTo-Json -Compress)"
  Check 'an info mark after the title holds what the two choices are' ($card -and $card.mark -and $card.info -match '“紧凑”是 Windows 的经典样子') "$($card | ConvertTo-Json -Compress)"
  $r = PageRect '[data-bind=menuStyle]'
  if ($r) { Crop 'page-menu-style' ($r.x - 560) ($r.y - 110) 760 220 | Out-Null }
  Js "(() => { const s = document.querySelector('[data-bind=menuStyle]'); s.value = 'windows11'; s.dispatchEvent(new Event('change')); return true; })()" | Out-Null
  Start-Sleep -Milliseconds 900
  Check 'choosing Windows 11 on the page saves it' ((MsSetting) -eq 'windows11') (MsSetting)
  $t = MsTray
  Check 'after the page: the next tray menu is in the Windows 11 look' (MsIsW11 $t) "tray $($t.dip) DIPs; $($t.look)"
  [Mss]::PostMessageW([G]::FindWindowW('PecoFence.Settings', [NullString]::Value), 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
  Start-Sleep -Seconds 1
}

Case 'the choice is kept over a restart'
Pf settings set menuStyle windows11 | Out-Null
Start-Sleep -Seconds 2
PfQuit
PfStart -Lang 'zh-CN'
Start-Sleep -Seconds 5
$t = MsTray
Check 'after a restart the setting is windows11 and the tray menu is in the Windows 11 look' ((MsSetting) -eq 'windows11' -and (MsIsW11 $t)) "setting $(MsSetting), tray $($t.dip) DIPs; $($t.look)"
$from = MsLog 'menu style at start'
Check 'the log of the start says the value is the one chosen' ($from -match 'style=Windows11' -and $from -match 'source=Chosen') $from

Case 'PECOFENCE_CLASSIC_MENUS makes the menus classic whatever the setting says'
Pf settings set menuStyle windows11 | Out-Null
PfQuit
$env:PECOFENCE_CLASSIC_MENUS = '1'
PfStart -Lang 'zh-CN'
Remove-Item Env:\PECOFENCE_CLASSIC_MENUS
Start-Sleep -Seconds 5
$t = MsTray
Check 'with the variable set and the setting on Windows 11 the tray menu is the classic one' ((MsSetting) -eq 'windows11' -and (MsIsClassic $t)) "setting $(MsSetting), tray $($t.dip) DIPs"
Check 'the log names the variable and says the setting had no say' ($t.look -match 'PECOFENCE_CLASSIC_MENUS is set' -and $t.look -match 'forced=true') $t.look
if ($PfDebugBuild) {
  Check 'settings open over CDP' (PfSettings)
  $card = Js "(() => { const s = document.querySelector('[data-bind=menuStyle]'); const c = s.closest('.card'); const mark = c.querySelector('.info'); return { line: c.querySelector('.s').offsetHeight ? c.querySelector('.s').textContent : '', mark: !!(mark && mark.offsetWidth), off: s.disabled, grey: c.classList.contains('disabled') }; })()"
  Check 'the row is off, and the line under its title says why (no info mark then)' ($card.off -and $card.grey -and -not $card.mark -and $card.line -eq '设置了环境变量 PECOFENCE_CLASSIC_MENUS，菜单都是紧凑样式') "$($card | ConvertTo-Json -Compress)"
  $r = PageRect '[data-bind=menuStyle]'
  if ($r) { Crop 'page-menu-style-forced' ($r.x - 560) ($r.y - 110) 760 220 | Out-Null }
  [Mss]::PostMessageW([G]::FindWindowW('PecoFence.Settings', [NullString]::Value), 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
  Start-Sleep -Seconds 1
}

Case 'end'
MsEsc
PfQuit
