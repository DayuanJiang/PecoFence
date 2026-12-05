# 栅栏间距 in Settings (GitHub #269 item 4, PR #289 by snowyukitty): the row has 1 px and 2 px, and a gap
# that is no preset (set from the command line, 0 to 64) shows as itself where the row was empty.
#   the list is 0, 1, 2, 4, 8, 12, 16, 24, 32 px; the default is 8 px
#   a gap of 5 from the command line shows as 5 px, between 4 px and 8 px; 64 px takes its place
#   1 px and 2 px chosen on the page are saved, and the entry that was no preset is gone
#   fences dropped beside each other, and at the screen's edge, rest 1, 2 and 5 px apart
# A debug build (the page is read over CDP):
#   run.sh --bin target/wintest-bin-debug scripts/wintest/tests/settings-gap.ps1     (about a minute)
# On a release build only the last part runs. 0.5.4 fails the page checks (no 1 px, an empty row).
$env:PECOFENCE_WEBVIEW_ARGS = '--remote-debugging-port=9352'
trap { PfTrap $_; continue }
Add-Type 'using System; using System.Runtime.InteropServices; public static class Sg { [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l); }'
function SgSel() { return Js "(() => { const s = [...document.querySelectorAll('select')].find(x => x.dataset.bind === 'snapping.gapPx'); const o = s.selectedOptions[0]; return { value: s.value, shown: o ? o.textContent : '', options: [...s.options].map(x => x.textContent).join(',') }; })()" }
function SgSetting() { return "$(Pf settings get snapping.gapPx)".Trim() }
function SgPick($v) { Js "(() => { const s = [...document.querySelectorAll('select')].find(x => x.dataset.bind === 'snapping.gapPx'); s.value = '$v'; s.dispatchEvent(new Event('change', { bubbles: true })); return s.value; })()" }
function SgRect($t) { return (FenceGet $t).windowRect }

Case 'the row 栅栏间距'
CloseWindows
PfStart -Lang 'zh-CN'
Start-Sleep -Seconds 5
if ($PfDebugBuild) {
  Check 'settings open over CDP' (PfSettings)
  $g = SgSel
  Check 'the default is 8 px, and the list is 0, 1, 2, 4, 8, 12, 16, 24, 32 px' ($g.value -eq '8' -and $g.options -eq '0 px,1 px,2 px,4 px,8 px,12 px,16 px,24 px,32 px') "$($g | ConvertTo-Json -Compress)"
  Pf settings set snapping.gapPx 5 | Out-Null
  Start-Sleep -Milliseconds 1500
  $g = SgSel
  Check 'a gap of 5 from the command line shows as 5 px, between 4 px and 8 px' ($g.value -eq '5' -and $g.shown -eq '5 px' -and $g.options -match ',4 px,5 px,8 px,') "$($g | ConvertTo-Json -Compress)"
  $r = PageRect '[data-bind="snapping.gapPx"]'
  if ($r) { Crop 'page-gap-5' ([Math]::Max(0, $r.x - 560)) ([Math]::Max(0, $r.y - 110)) 760 220 | Out-Null }
  Pf settings set snapping.gapPx 64 | Out-Null
  Start-Sleep -Milliseconds 1500
  $g = SgSel
  Check 'a gap of 64 shows as 64 px at the end of the list, and 5 px is gone' ($g.value -eq '64' -and $g.options -match ',32 px,64 px$' -and $g.options -notmatch ',5 px') "$($g | ConvertTo-Json -Compress)"
  foreach ($n in 1, 2) {
    $picked = SgPick $n
    Start-Sleep -Milliseconds 1200
    $g = SgSel
    Check "$n px chosen on the page is saved" ((SgSetting) -eq "$n" -and $g.value -eq "$n") "picked '$picked', setting $(SgSetting), row '$($g.shown)'"
  }
  Check 'the entry that was no preset is gone once a preset is chosen' ((SgSel).options -notmatch '64 px') (SgSel).options
  [Sg]::PostMessageW([G]::FindWindowW('PecoFence.Settings', [NullString]::Value), 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
  Start-Sleep -Seconds 1
}

Case 'fences rest the small gaps apart'
[G]::SystemParametersInfoW(0x25, 1, [NullString]::Value, 3) | Out-Null
ClearFences | Out-Null
Pf fence create --title Work --rect '420,120,300,250' | Out-Null
Pf fence create --title Photos --rect '900,500,240,200' | Out-Null
Start-Sleep -Seconds 2
foreach ($n in 1, 2, 5) {
  Pf settings set snapping.gapPx $n | Out-Null
  $hits = 0; $rows = @()
  foreach ($pre in 4, 9) {
    Pf fence move Photos --rect '900,500,240,200' | Out-Null; Start-Sleep -Milliseconds 700
    $w = SgRect 'Work'; $ph = SgRect 'Photos'
    DragTo ($ph.x + 100) ($ph.y + 16) ($w.x + $w.w + $pre + 100) ($w.y + 5 + 16) 20
    Start-Sleep -Milliseconds 500
    $p2 = SgRect 'Photos'
    if ($p2.y -eq $w.y -and $p2.x - $w.x - $w.w -eq $n) { $hits++ }
    $rows += "let go $pre px away: gap $($p2.x - $w.x - $w.w), top offset $($p2.y - $w.y)"
  }
  Check "gap $n px: a fence dropped beside another rests $n px from it" ($hits -eq 2) "$hits of 2: $($rows -join ' | ')"
}
Pf settings set snapping.gapPx 1 | Out-Null
Pf fence move Photos --rect '300,600,240,200' | Out-Null; Start-Sleep -Milliseconds 700
$ph = SgRect 'Photos'
DragTo ($ph.x + 100) ($ph.y + 16) (6 + 100) ($ph.y + 16) 20
Start-Sleep -Milliseconds 500
Check 'gap 1 px: a fence dropped at the left edge of the screen rests 1 px from it' ((SgRect 'Photos').x -eq 1) "x $((SgRect 'Photos').x)"

Case 'end'
PfQuit
