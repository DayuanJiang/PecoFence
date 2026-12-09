# The window Windows' menu object names to the menu extensions has the scale of the monitor the
# menu opens on (2026-12-08, with the missing row of Microsoft Defender's extension, which loads
# its icon for the scale of that window: in the last release it was the fence that was
# right-clicked, in the shell helper it is the helper's hidden window, put at the menu's point
# before the menu is built). Two monitors at different scales, a fence with one file on each:
# the test extension's row (needs-window.txt: tests/menu-rows.ps1) carries the scale of the
# window it found, and it is the monitor's, in the last release and in this build alike.
# Manual: the box needs two monitors at different scales (an EC2 box on its console session with
# the virtual display driver: hyperv/vdd-prep.ps1 and hyperv/vdd-two-monitors.ps1, the kit's
# box.sh with WINTEST_NO_RDP=1), the test extension and the last release (last-release.sh):
#   run.sh --extra target/wintest-shellext scripts/wintest/tests/menu-window-scale.ps1
#   run.sh --extra target/wintest-shellext --var Keys=1 scripts/wintest/tests/menu-window-scale.ps1
# (Keys=1: the menus are opened with the Menu key on the selected icon.)
$PfAllowSlowCommands = '^ItemMenu$'
$PfAllowModules = 'the last release builds the icon menu inside pecofence.exe and loads the test extension there'
trap { PfTrap $_; continue }
. C:\pf\kit\mon2.ps1
Add-Type @'
using System; using System.Collections.Generic; using System.Runtime.InteropServices;
public static class MwMon {
  [StructLayout(LayoutKind.Sequential)] struct RECT { public int l, t, r, b; }
  delegate bool MonProc(IntPtr h, IntPtr dc, IntPtr rc, IntPtr p);
  [DllImport("user32.dll")] static extern bool EnumDisplayMonitors(IntPtr dc, IntPtr clip, MonProc cb, IntPtr p);
  [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr ctx);
  [DllImport("shcore.dll")] static extern int GetDpiForMonitor(IntPtr mon, int type, out uint x, out uint y);
  // "left,top,right,bottom,dpi" per monitor, physical px.
  public static string All() {
    SetThreadDpiAwarenessContext(new IntPtr(-4));
    var l = new List<string>();
    EnumDisplayMonitors(IntPtr.Zero, IntPtr.Zero, delegate(IntPtr h, IntPtr dc, IntPtr rc, IntPtr p) {
      var r = (RECT)Marshal.PtrToStructure(rc, typeof(RECT)); uint x, y; GetDpiForMonitor(h, 0, out x, out y);
      l.Add(r.l + "," + r.t + "," + r.r + "," + r.b + "," + x); return true; }, IntPtr.Zero);
    return string.Join(" ", l.ToArray());
  }
}
'@
if (-not $Old) { $Old = "$PfExtra\last-release" }
$ExtDir = "$PfRun\ext"
$ExtClsid = '{7C0F1E5A-51B6-4E0C-9C55-70F5C0F3A167}'
$ExtKey = 'HKCU:\Software\Classes\*\shellex\ContextMenuHandlers\PfFaultTest'
# The test extension's row in the menu of the one file of a fence: "site 144", "active 96", or
# what the menu held instead.
function MwRow($fence, $scale) {
  CloseMenus
  $f = FenceGet $fence
  $x = [int]($f.windowRect.x + 50 * $scale); $y = [int]($f.windowRect.y + 80 * $scale)
  [Mon2]::Click($x, $y, $false); Start-Sleep -Milliseconds 300
  # --var Keys=1: the menu comes by the Menu key on the selected icon, not by a right-click.
  if ("$Keys" -eq '1') { [G]::Press(0x5D) } else { [Mon2]::Click($x, $y, $true) }
  $m = MenuWin 15; Start-Sleep -Milliseconds 900
  if ($m -eq [IntPtr]::Zero) { return "no menu after a right-click at $x,$y" }
  $t = MenuTexts $m
  CloseMenus; Start-Sleep -Milliseconds 400
  if ($t -match 'PF window test \((\w+ \d+)\)') { return $Matches[1] }
  return "no row of the test extension at $x,$y among: $t"
}
function MwBuild($build, $from) {
  if (Get-Process pecofence -ErrorAction SilentlyContinue) { PfQuit }
  Get-ChildItem -LiteralPath $PfApp -Force -ErrorAction SilentlyContinue | Remove-Item -Recurse -Force -ErrorAction SilentlyContinue
  Copy-Item "$from\*" $PfApp -Recurse -Force
  PfStart
  Pf settings set featureTips false | Out-Null
  ClearFences | Out-Null
  $out = @{}
  foreach ($m in $script:Mons) {
    Pf fence create --title $m.fence --rect "$($m.l + 300),$($m.t + 150),500,300" | Out-Null
  }
  Start-Sleep -Seconds 2
  foreach ($m in $script:Mons) { Pf item move $m.file --to $m.fence | Out-Null }
  $null = PfWaitLog 'shell menu prewarmed|shell menu prewarm failed|shell menu not prewarmed' 60
  Start-Sleep -Seconds 2
  foreach ($m in $script:Mons) {
    $f = FenceGet $m.fence
    $first = MwRow $m.fence ($m.dpi / 96)
    $out[$m.fence] = MwRow $m.fence ($m.dpi / 96)
    Log "build '$build' fence '$($m.fence)' on the monitor at $($m.l),$($m.t) with dpi $($m.dpi): window $($f.windowRect.x),$($f.windowRect.y) $($f.windowRect.w)x$($f.windowRect.h); the row: first '$first', then '$($out[$m.fence])'"
  }
  if ($build -eq 'new') { foreach ($l in @(PfLogAll | Where-Object { $_ -match 'build: answered' } | Select-Object -Last 4)) { Log "helper: $($l -replace '^.*build: answered', 'build: answered')" } }
  return $out
}

Case 'setup'
CloseWindows
$mons = @(([MwMon]::All()) -split ' ' | ForEach-Object { $p = $_ -split ','; [pscustomobject]@{ l = [int]$p[0]; t = [int]$p[1]; r = [int]$p[2]; b = [int]$p[3]; dpi = [int]$p[4] } } | Sort-Object l)
Log "monitors: $(($mons | ForEach-Object { "$($_.l),$($_.t) $($_.r - $_.l)x$($_.b - $_.t) dpi $($_.dpi)" }) -join ' | ')"
$two = $mons.Count -ge 2 -and $mons[0].dpi -ne $mons[1].dpi
Check 'the box has two monitors at different scales' $two "$($mons.Count) monitors"
$ready = (Test-Path "$Old\pecofence.exe") -and (Test-Path "$PfExtra\pf_shellext_fault.dll")
Check 'the last release and the test extension are there (last-release.sh, --extra target/wintest-shellext)' $ready
if ($two -and $ready) {
  $i = 0
  $script:Mons = @($mons | Select-Object -First 2 | ForEach-Object { $i++; [pscustomobject]@{ l = $_.l; t = $_.t; dpi = $_.dpi; fence = "MW$i"; file = (DeskFile "mw file $i.txt") } })
  New-Item -ItemType Directory -Force $ExtDir | Out-Null
  Copy-Item "$PfExtra\pf_shellext_fault.dll" $ExtDir -Force
  Set-Content "$ExtDir\needs-window.txt" '1' -Encoding ASCII
  New-Item -Path "HKCU:\Software\Classes\CLSID\$ExtClsid\InprocServer32" -Force | Out-Null
  Set-ItemProperty -Path "HKCU:\Software\Classes\CLSID\$ExtClsid\InprocServer32" -Name '(default)' -Value "$ExtDir\pf_shellext_fault.dll"
  Set-ItemProperty -Path "HKCU:\Software\Classes\CLSID\$ExtClsid\InprocServer32" -Name 'ThreadingModel' -Value 'Apartment'
  New-Item -Path $ExtKey -Force | Out-Null; Set-ItemProperty -LiteralPath $ExtKey -Name '(default)' -Value $ExtClsid

  Case 'the last release'
  $old = MwBuild 'old' $Old
  PfQuit
  Case 'this build'
  $new = MwBuild 'new' $PfBin
  foreach ($m in $script:Mons) {
    Check "the last release: the window the extension finds has the scale of its monitor (dpi $($m.dpi))" ($old[$m.fence] -eq "active $($m.dpi)") "$($m.fence): $($old[$m.fence])"
    Check "this build: the window the menu names has the scale of the menu's monitor (dpi $($m.dpi))" ($new[$m.fence] -eq "site $($m.dpi)") "$($m.fence): $($new[$m.fence])"
  }
  Case 'cleanup'
  PfQuit
  Remove-Item -LiteralPath $ExtKey -Force -ErrorAction SilentlyContinue
  Remove-Item -Path "HKCU:\Software\Classes\CLSID\$ExtClsid" -Recurse -Force -ErrorAction SilentlyContinue
  foreach ($m in $script:Mons) { Remove-Item -LiteralPath $m.file -Force -ErrorAction SilentlyContinue }
  Check 'the test extension is no longer registered' (-not (Test-Path -LiteralPath $ExtKey))
}
