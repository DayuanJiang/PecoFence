# 菜单样式 is 紧凑 by default (the owner's decision of 2026-12-02, after his question why the menu of an icon
# and the menu of a fence look different): the menu of an icon is Windows' classic menu, and with 紧凑 the
# fence menu and the tray menu are Windows' classic menus too, so by default the three look alike.
#   D  a first start: the setting is compact, the log's start line says source=Default, the fence menu and
#      the tray menu are Windows' classic menus and have the rows of the icon's menu (crops of the three:
#      shots\menu-default-fence, -tray, -icon)
#   M  a configuration that 0.5.4 saved with windows11 (0.5.4 wrote its default into every file at its first
#      save, so that value there is no choice) is read as compact, once (source=MigratedOnce); the file is this
#      version's after the next save, and Windows 11 picked afterwards holds over a restart (source=Chosen).
#      A build numbered before 0.5.5 (a development build of 0.5.4) saves files as 0.5.4, so it migrates
#      nothing: there the check says that the file is left alone.
#   K  紧凑 that 0.5.4 saved stays (source=Chosen); a file of 0.5.3, without the key, has the default (source=Default)
# run.sh [--bin <build>] scripts/wintest/tests/menu-default.ps1     (about 3 minutes; D fails on 0.5.4)
trap { PfTrap $_; continue }
Add-Type 'using System; using System.Runtime.InteropServices; public static class Mdf { [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l); [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h); }'
$MdF = '菜单'
function MdEsc() { for ($i = 0; $i -lt 5 -and @([W]::Tops('#32768')).Count -gt 0; $i++) { [G]::Press(0x1B); Start-Sleep -Milliseconds 300 } }
function MdSetting() { return "$(Pf settings get menuStyle)".Trim().Trim('"') }
function MdLog($what) { return "$(@(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match $what }) | Select-Object -Last 1)" -replace '^.*? INFO ', '' }
# An open menu: how far apart its rows of text are at the least, in DIPs, and the log's line about its
# look (the fence menu and the tray menu have one). With a name: a crop of the menu, the pointer on
# its second row.
function MdRead($m, $crop, $wait = 600) {
  if ($m -eq [IntPtr]::Zero) { return [pscustomobject]@{ dip = 0; look = 'no menu' } }
  Start-Sleep -Milliseconds $wait
  $rows = @(MenuRows $m | Where-Object { $_.text })
  $gap = 1000
  for ($i = 1; $i -lt $rows.Count; $i++) { $d = $rows[$i].T - $rows[$i - 1].T; if ($d -gt 0 -and $d -lt $gap) { $gap = $d } }
  $dip = [math]::Round($gap * 96.0 / [Mdf]::GetDpiForWindow($m), 1)
  if ($crop -and $rows.Count -gt 1) {
    [G]::MoveTo([int](($rows[1].L + $rows[1].R) / 2), [int](($rows[1].T + $rows[1].B) / 2)); Start-Sleep -Milliseconds 500
    $r = Rect $m
    $null = Crop $crop ([math]::Max(0, $r.L - 12)) ([math]::Max(0, $r.T - 12)) ($r.R - $r.L + 24) ($r.B - $r.T + 24)
  }
  $look = MdLog 'popup menu look'
  MdEsc
  return [pscustomobject]@{ dip = $dip; look = $look }
}
# The tray menu, asked for as a right-click on the tray icon asks for it (the icon's message to
# PecoFence's own window: the icon itself is under 「显示隐藏的图标」 on some boxes).
function MdTray($crop) {
  $wa = [Windows.Forms.Screen]::PrimaryScreen.WorkingArea
  $x = $wa.Right - 120; $y = $wa.Bottom - 4
  [G]::MoveTo($x - 700, $y - 300); Start-Sleep -Milliseconds 300
  $ctl = [G]::FindWindowW('PecoFence.Control', [NullString]::Value)
  $null = [Mdf]::PostMessageW($ctl, 0x8003, [IntPtr]($x -bor ($y -shl 16)), [IntPtr](0x7B -bor (1 -shl 16)))
  return (MdRead (MenuWin 6) $crop)
}
function MdFence($crop) {
  $w = (FenceGet $MdF).windowRect
  $x = $w.x + [int]($w.w / 2); $y = $w.y + 14
  [G]::MoveTo($x, $y); Start-Sleep -Milliseconds 500; [G]::RClick($x, $y)
  return (MdRead (MenuWin 8) $crop)
}
# The menu of the fence's first icon: Windows fills in its own entries, so it is read a little later.
function MdIcon($crop) {
  $p = CellPt $MdF 0
  [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 500; [G]::RClick($p[0], $p[1])
  return (MdRead (MenuWin 8) $crop 1800)
}
function MdIsW11($r) { return ($r.dip -eq 32 -and $r.look -match 'look="windows 11"') }
# Windows' own rows: 22 DIPs at 100 %, within a pixel's rounding at other scales.
function MdIsClassic($r) { return ($r.dip -ge 21 -and $r.dip -le 23.5 -and $r.look -match 'look="classic"') }
# config.json as version $by saved it, with menuStyle $style ('' = no such key, as 0.5.3 and earlier).
$MdCfg = "$PfApp\config\config.json"
function MdSeed($by, $style) {
  $j = Get-Content $MdCfg -Raw -Encoding UTF8
  $j = [regex]::Replace($j, '"savedBy": "[^"]*"', ('"savedBy": "' + $by + '"'))
  if ($style) { $j = [regex]::Replace($j, '"menuStyle": "[^"]*"', ('"menuStyle": "' + $style + '"')) }
  else { $j = [regex]::Replace($j, '"menuStyle": "[^"]*",\s*', '') }
  [IO.File]::WriteAllText($MdCfg, $j, (New-Object Text.UTF8Encoding($false)))
  $now = Get-Content $MdCfg -Raw -Encoding UTF8
  return "savedBy=$([regex]::Match($now, '"savedBy": "([^"]*)"').Groups[1].Value) menuStyle=$([regex]::Match($now, '"menuStyle": "([^"]*)"').Groups[1].Value)"
}
function MdFile() {
  $now = Get-Content $MdCfg -Raw -Encoding UTF8
  return "savedBy=$([regex]::Match($now, '"savedBy": "([^"]*)"').Groups[1].Value) menuStyle=$([regex]::Match($now, '"menuStyle": "([^"]*)"').Groups[1].Value)"
}

Case 'D a first start: 紧凑, and the three menus look alike'
Set-Content -LiteralPath "$PfDesk\菜单样式.txt" -Value 'menu' -Encoding ASCII
PfStart -Lang 'zh-CN'
Start-Sleep -Seconds 5
$from = MdLog 'menu style at start'
Check 'D a first start has menuStyle compact' ((MdSetting) -eq 'compact') (MdSetting)
Check 'D the log of the start says the value is the default' ($from -match 'style=Compact' -and $from -match 'source=Default') $from
ClearFences
Pf fence create --title $MdF --rect '300,140,520,240' | Out-Null
Start-Sleep -Seconds 1
Pf item move (Join-Path $PfDesk '菜单样式.txt') --to $MdF | Out-Null
Start-Sleep -Seconds 2
$null = DeskClick 1300 700
$f = MdFence 'menu-default-fence'
$t = MdTray 'menu-default-tray'
$i = MdIcon 'menu-default-icon'
Check 'D the fence menu and the tray menu are Windows'' classic menus' ((MdIsClassic $f) -and (MdIsClassic $t)) "fence $($f.dip) DIPs, tray $($t.dip) DIPs; $($f.look)"
Check 'D the menu of an icon has the same rows: the three menus look alike' ($i.dip -gt 0 -and [math]::Abs($i.dip - $f.dip) -le 1 -and [math]::Abs($i.dip - $t.dip) -le 1) "icon $($i.dip) DIPs, fence $($f.dip) DIPs, tray $($t.dip) DIPs"
Start-Sleep -Seconds 2
PfQuit
$file = MdFile
$ours = [regex]::Match($file, 'savedBy=(\S+)').Groups[1].Value
$new = $false; try { $new = ([version]($ours -replace '[-+].*$', '')) -ge ([version]'0.5.5') } catch { }
Check 'D the saved file has this version''s name and menuStyle compact' ($ours -and $file -match 'menuStyle=compact') $file
Log "this build saves as '$ours'; it migrates what 0.5.4 saved: $new"

Case 'M a configuration 0.5.4 saved with windows11'
$seed = MdSeed '0.5.4' 'windows11'
Check 'M setup: config.json says 0.5.4 saved it with menuStyle windows11' ($seed -eq 'savedBy=0.5.4 menuStyle=windows11') $seed
PfStart -Lang 'zh-CN'
Start-Sleep -Seconds 5
$from = MdLog 'menu style at start'
if ($new) {
  Check 'M it is read as compact' ((MdSetting) -eq 'compact') (MdSetting)
  Check 'M the log of the start says the value was migrated, and which version saved the file' ($from -match 'style=Compact' -and $from -match 'source=MigratedOnce' -and $from -match 'saved_by="?0\.5\.4') $from
  $t = MdTray ''
  Check 'M the tray menu is the classic one' (MdIsClassic $t) "tray $($t.dip) DIPs; $($t.look)"
  $out = "$(Pf settings set menuStyle windows11 2>&1)"
  Start-Sleep -Seconds 2
  PfQuit
  $file = MdFile
  Check 'M Windows 11 picked afterwards is saved in a file of this version' ($file -eq "savedBy=$ours menuStyle=windows11") "$file; $out"
  PfStart -Lang 'zh-CN'
  Start-Sleep -Seconds 5
  $from = MdLog 'menu style at start'
  $t = MdTray ''
  Check 'M the pick holds over a restart: the setting, the log of the start and the tray menu' ((MdSetting) -eq 'windows11' -and $from -match 'source=Chosen' -and (MdIsW11 $t)) "setting $(MdSetting); $from; tray $($t.dip) DIPs"
} else {
  Check 'M a build numbered before 0.5.5 saves as 0.5.4 itself and leaves the file alone' ((MdSetting) -eq 'windows11' -and $from -match 'style=Windows11' -and $from -match 'source=Chosen') "setting $(MdSetting); $from"
}
Start-Sleep -Seconds 1
PfQuit

Case 'K 紧凑 saved by 0.5.4 stays, and a file of 0.5.3 has the default'
$seed = MdSeed '0.5.4' 'compact'
PfStart -Lang 'zh-CN'
Start-Sleep -Seconds 5
$from = MdLog 'menu style at start'
Check 'K 紧凑 that 0.5.4 saved was chosen there: it stays, and the log says so' ($seed -eq 'savedBy=0.5.4 menuStyle=compact' -and (MdSetting) -eq 'compact' -and $from -match 'source=Chosen') "$seed; setting $(MdSetting); $from"
Start-Sleep -Seconds 1
PfQuit
$seed = MdSeed '0.5.3' ''
PfStart -Lang 'zh-CN'
Start-Sleep -Seconds 5
$from = MdLog 'menu style at start'
$t = MdTray ''
Check 'K a file of 0.5.3 has no menuStyle: the default, 紧凑, and the tray menu is the classic one' ($seed -eq 'savedBy=0.5.3 menuStyle=' -and (MdSetting) -eq 'compact' -and $from -match 'source=Default' -and (MdIsClassic $t)) "$seed; setting $(MdSetting); $from; tray $($t.dip) DIPs"

Case 'end'
MdEsc
PfQuit
Remove-Item -LiteralPath "$PfDesk\菜单样式.txt" -Force -ErrorAction SilentlyContinue
