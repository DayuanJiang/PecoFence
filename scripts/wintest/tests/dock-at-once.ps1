# Two commands about a docked fence in one breath (停靠到屏幕两侧) give the same as with a pause between
# them: `fence set <fence> dock` sends the fence on its way for a tenth of a second, and what is asked of it
# then came to a window that was still, or already, a strip. A restored layout left the window at the edge
# while the layout had it elsewhere, and so did every restore after it.
#   run.sh tests/dock-at-once.ps1                  3 min: docked and no longer docked, then eight commands
#   run.sh --var All=1 --timeout 2400 tests/dock-at-once.ps1     25 min: five states, three docks, 19 commands
if (-not (Get-Variable All -ErrorAction SilentlyContinue)) { $All = '' }
function FWin($t) { return [G]::FindWindowW('PecoFence.Fence', $t) }
function At($t) { $w = Rect (FWin $t); return "$($w.L),$($w.T),$($w.R - $w.L),$($w.B - $w.T)" }
function Shown($class) { return (@([W]::Tops($class)) | Where-Object { [G]::IsWindowVisible($_) } | ForEach-Object { $z = Rect $_; "$($z.L),$($z.T),$($z.R - $z.L),$($z.B - $z.T)" }) -join ' ' }
function Look() {
  $j = FenceGet 工作
  # (The strip of an open docked fence, and what notices the pointer at the edge.)
  $rest = "strip '$(Shown 'PecoFence.DockStrip')' edge '$(Shown 'PecoFence.EdgeStrip')'"
  if (FWin 照片) { $rest += " 照片 $(At 照片)" }
  if (-not (FWin 工作)) { return "no window, dock=$($j.dock) rolled=$($j.rolledUp) $rest" }
  return "window $(At 工作) dock=$($j.dock) rolled=$($j.rolledUp) saved $($j.rect.x),$($j.rect.y),$($j.rect.w),$($j.rect.h) $rest"
}
trap { PfTrap $_; continue }

Case 'setup'
CloseWindows
$AnimWas = [Anim]::Get(); [Anim]::Set($true)
PfStart -Script (DumpScript) -Lang 'zh-CN'; Start-Sleep -Seconds 3
Pf settings set snapping.sizeToCells false | Out-Null
ClearFences | Out-Null
Pf fence create --title 工作 --rect '500,160,340,260' | Out-Null
# (It lies where 工作 opens when it is no longer docked at the right: one of the two gives way.)
Pf fence create --title 照片 --rect '1200,200,260,200' | Out-Null
$names = '季度报告.docx', '预算表.xlsx', '会议记录.txt'
foreach ($n in $names) { DeskFile $n | Out-Null }; Start-Sleep -Seconds 2
foreach ($n in $names) { Pf item move $n --to 工作 2>$null | Out-Null }
ParkMouse 800 830; Start-Sleep -Seconds 1
$ids = @{}
function Keep($n) { $ids[$n] = (PfJson snapshot save $n).snapshot.id }
Keep open
Pf fence roll 工作 | Out-Null; Start-Sleep -Milliseconds 900; Keep rolled
Pf fence unroll 工作 | Out-Null; Start-Sleep -Milliseconds 900; Pf fence set 工作 dock left | Out-Null; Start-Sleep -Milliseconds 1500; Keep left
Pf fence set 工作 dock right | Out-Null; Start-Sleep -Milliseconds 1500; Keep right
Pf fence unroll 工作 | Out-Null; Start-Sleep -Milliseconds 1200; Keep rightOpen
Check 'five layouts are saved: open, rolled up, docked left and right, docked and open' ($ids.Count -eq 5 -and -not ($ids.Values -contains $null)) "$($ids.Values -join ' ')"
$then = [ordered]@{
  'restore open' = { Pf snapshot restore $ids.open }; 'restore rolled' = { Pf snapshot restore $ids.rolled }
  'move' = { Pf fence move 工作 --x 600 --y 300 }; 'resize' = { Pf fence resize 工作 --w 400 --h 300 }
  'roll' = { Pf fence roll 工作 }; 'unroll' = { Pf fence unroll 工作 }; 'icon size' = { Pf fence set 工作 iconSize 64 }
  'locked' = { Pf fence set 工作 locked true }
}
if ($All) {
  $then += [ordered]@{
    'restore left' = { Pf snapshot restore $ids.left }; 'restore right' = { Pf snapshot restore $ids.right }; 'restore rightOpen' = { Pf snapshot restore $ids.rightOpen }
    'autoHeight' = { Pf fence set 工作 autoHeight true }; 'fit' = { Pf fence fit 工作 }; 'dock top' = { Pf fence dock-top 工作 }
    'takes a tab' = { Pf fence merge 照片 --into 工作 }; 'tint' = { Pf fence set 工作 tint '"#2b88d8"' }
    'dock none' = { Pf fence set 工作 dock none }; 'dock left' = { Pf fence set 工作 dock left }; 'dock right' = { Pf fence set 工作 dock right }
  }
}
$pairs = @(@('open', 'left'), @('right', 'none'))
if ($All) { $pairs = @(foreach ($s in 'open', 'rolled', 'left', 'right', 'rightOpen') { foreach ($d in 'none', 'left', 'right') { if (-not (($d -eq 'none' -and $s -in 'open', 'rolled') -or $s -like "$d*")) { , @($s, $d) } } }) }
foreach ($p in $pairs) {
  Case "from $($p[0]), dock $($p[1])"
  $other = @()
  foreach ($c in $then.Keys) {
    $got = foreach ($pause in 1500, 0) {
      Pf snapshot restore $ids[$p[0]] | Out-Null; Start-Sleep -Milliseconds 1300
      Pf fence set 工作 dock $p[1] | Out-Null
      if ($pause) { Start-Sleep -Milliseconds $pause }
      & $then[$c] | Out-Null; Start-Sleep -Milliseconds 1500
      Look
    }
    $same = $got[0] -eq $got[1]
    if (-not $same) { $other += $c }
    Log "$(if ($same) { 'same' } else { 'OTHER' }) $c | with a pause: $($got[0])$(if (-not $same) { " | at once: $($got[1])" })"
  }
  Check "from $($p[0]), dock $($p[1]): the next command gives at once what it gives after a pause" (-not $other.Count) "$($then.Count) commands, other: $($other -join ', ')"
}

Case 'end'
Check 'no errors in the log' (@(PfLogErrors).Count -eq 0) ((PfLogErrors) -join ' | ')
PfQuit; [Anim]::Set($AnimWas)
foreach ($n in $names) { Remove-Item -LiteralPath (Join-Path $PfDesk $n) -Force -ErrorAction SilentlyContinue }
