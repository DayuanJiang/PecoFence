# 栅栏间距 0.5 px (GitHub #269 point 5, #310 point 3): one screen pixel on every screen, where a
# gap of 1 is two pixels from 150 % on.
#   A  snapping.gapPx 0.5 by the command line: the file keeps gapPx 1 beside onePixelGap true
#   B  a fence dragged beside another, one dragged under it and one to the screen's edge stand
#      one pixel apart; so does one made with --right-of
#   C  a restart keeps the gap and the places; a rolled fence under them opens and pushes with it
#   D  a gap of 1 ends it: the pixels of 1 DIP at this scale
#   --var Part=O  the setting in the released 0.5.6 (manual: run.sh --extra <folder with the files
#      of the 0.5.6 portable zip>): it reads the file, as a gap of 1; a file with gapPx 0.5 it refuses
# On a build before it A1 on fail (the value is refused). Works at 100 % and 150 %.
trap { PfTrap $_; continue }
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class OgScr {
  [StructLayout(LayoutKind.Sequential)] public struct PT { public int X, Y; }
  [DllImport("user32.dll")] static extern IntPtr MonitorFromPoint(PT p, uint f);
  [DllImport("shcore.dll")] static extern int GetDpiForMonitor(IntPtr m, int t, out uint x, out uint y);
  // The primary monitor's scale now, as a factor (1.5 at 150 %).
  public static double K() { uint x, y; GetDpiForMonitor(MonitorFromPoint(new PT(), 1), 0, out x, out y); return x / 96.0; }
}
'@
# Under tests/free-placement.sh, --var Scale=150 asks for a session of 2400x1350 at 150 % first
# (OgScaleBack at the end asks for 1600x900 at 100 % again). Every length below is in DIPs times the
# scale the monitor has.
if (-not (Get-Variable Scale -ErrorAction SilentlyContinue)) { $Scale = 100 }
if ([int]$Scale -ne 100) {
  Set-Content C:\pf\resize-want.txt "$([int](1600 * [int]$Scale / 100))x$([int](900 * [int]$Scale / 100))@$Scale" -Encoding ASCII
  for ($k = 0; $k -lt 150 -and (Test-Path C:\pf\resize-want.txt); $k++) { Start-Sleep -Seconds 1 }
  Start-Sleep -Seconds 6
}
function OgScaleBack() {
  if ([int]$Scale -eq 100) { return }
  Set-Content C:\pf\resize-want.txt '1600x900' -Encoding ASCII
  for ($k = 0; $k -lt 150 -and (Test-Path C:\pf\resize-want.txt); $k++) { Start-Sleep -Seconds 1 }
}
$K = [OgScr]::K()
function D($v) { return [int][math]::Round($v * $K) }

if (-not (Get-Variable Part -ErrorAction SilentlyContinue)) { $Part = 'A' }
function WR($t) { return (FenceGet $t).windowRect }
function RS($t) { $r = WR $t; return "$t $($r.x),$($r.y) $($r.w)x$($r.h)" }
function Park() { ParkMouse (D 1450) (D 780); Start-Sleep -Milliseconds 400 }
# Drags fence $t by its title row so that its top-left corner is let go at ($x, $y).
function DragFence($t, $x, $y) { $r = WR $t; $g = D 60; $v = D 16; DragTo ($r.x + $g) ($r.y + $v) ($x + $g) ($y + $v) 20; Park }
function Config() { return (Get-Content "$PfApp\config\config.json" -Raw -Encoding UTF8 | ConvertFrom-Json) }

Case 'setup'
CloseWindows
[G]::SystemParametersInfoW(0x25, 1, [NullString]::Value, 3) | Out-Null
PfStart
Pf settings set featureTips false | Out-Null
ClearFences | Out-Null
foreach ($f in @(@('Alpha', 300, 160), @('Beta', 900, 160), @('Gamma', 900, 480))) { Pf fence create --title $f[0] --rect "$(D $f[1]),$(D $f[2]),$(D 300),$(D 200)" | Out-Null }
Start-Sleep -Seconds 2
Park

if ($Part -eq 'A') {
Case 'A the setting'
Pf settings set snapping.gapPx 0.5 | Out-Null; Start-Sleep -Seconds 3
$s = PfJson settings get snapping
Check 'A1 0.5 is taken' ($s.onePixelGap -eq $true -and $s.gapPx -eq 1) ($s | ConvertTo-Json -Compress)
$raw = Get-Content "$PfApp\config\config.json" -Raw -Encoding UTF8
Check 'A2 the file has no fraction' ($raw -match '"gapPx":\s*1\s*,' -and $raw -match '"onePixelGap":\s*true') "$([regex]::Match($raw, '"gapPx"[^}]{0,60}').Value)"

Case 'B fences that snap'
$a = WR Alpha
DragFence Beta ($a.x + $a.w + (D 5)) ($a.y + (D 3))
$b = WR Beta
Check 'B1 beside another one: one pixel' ($b.x - ($a.x + $a.w) -eq 1 -and $b.y -eq $a.y) "$(RS Alpha); $(RS Beta)"
DragFence Gamma ($a.x + (D 3)) ($a.y + $a.h + (D 5))
$g = WR Gamma
Check 'B2 under another one: one pixel' ($g.y - ($a.y + $a.h) -eq 1 -and $g.x -eq $a.x) "$(RS Alpha); $(RS Gamma)"
Shot 'b-three-fences'
Crop 'b-gap' ($a.x + $a.w - 30) ($a.y + $a.h - 30) 60 60 | Out-Null
$wa = [Windows.Forms.Screen]::PrimaryScreen.WorkingArea
Pf fence create --title Edge --rect "$(D 60),$(D 560),$(D 200),$(D 160)" | Out-Null; Start-Sleep -Seconds 1
DragFence Edge ($wa.Left + (D 4)) (D 600)
Check 'B3 at the edge of the screen: one pixel' ((WR Edge).x - $wa.Left -eq 1) (RS Edge)
Pf fence create --title Right --right-of Beta | Out-Null; Start-Sleep -Seconds 1
$b = WR Beta; $r = WR Right
Check 'B4 made beside another one: one pixel' ($r.x - ($b.x + $b.w) -eq 1) "$(RS Beta); $(RS Right)"

Case 'C a restart, and a fence that opens over another'
$before = "$(RS Alpha); $(RS Beta); $(RS Gamma)"
PfQuit; PfStart; Start-Sleep -Seconds 3
$after = "$(RS Alpha); $(RS Beta); $(RS Gamma)"
Check 'C1 every fence stands where it stood' ($before -eq $after) "$before | $after"
Pf fence roll Alpha | Out-Null; Start-Sleep -Seconds 1
$row = WR Alpha
Pf fence move Gamma --y ($row.y + $row.h + 1) | Out-Null; Start-Sleep -Seconds 1
Pf fence unroll Alpha | Out-Null; Start-Sleep -Seconds 1
$a = WR Alpha; $g = WR Gamma
Check 'C2 the fence it pushes down is one pixel under it' ($g.y - ($a.y + $a.h) -eq 1) "$(RS Alpha); $(RS Gamma)"

Case 'D a gap of 1'
Pf settings set snapping.gapPx 1 | Out-Null; Start-Sleep -Milliseconds 800
$s = PfJson settings get snapping
Check 'D1 any other gap ends it' ($s.onePixelGap -eq $false -and $s.gapPx -eq 1) ($s | ConvertTo-Json -Compress)
Pf fence delete Right | Out-Null
$a = WR Alpha
DragFence Beta ($a.x + $a.w + (D 40)) ($a.y + (D 40))
DragFence Beta ($a.x + $a.w + (D 5)) ($a.y + (D 3))
$b = WR Beta
Check 'D2 the pixels of 1 DIP at this scale' ($b.x - ($a.x + $a.w) -eq (D 1)) "$(RS Alpha); $(RS Beta); 1 DIP is $(D 1) px"
$e = "$(Pf settings set snapping.gapPx 1.5)"
Check 'D3 another fraction is refused' ((PfJson settings get snapping).gapPx -eq 1) $e
Check 'no error in the log' (@(PfLogErrors).Count -eq 0) "$(@(PfLogErrors) | Select-Object -First 3)"
}

if ($Part -eq 'O') {
Case 'O the setting in 0.5.6'
Check 'O1 the files of the 0.5.6 portable zip are beside the kit (--extra)' (Test-Path "$PfExtra\pecofence.exe") "$PfExtra"
Pf settings set snapping.gapPx 0.5 | Out-Null
$now = @((PfJson fence list) | ForEach-Object { "$($_.title)" }) -join ','
PfQuit
Copy-Item "$PfExtra\*.exe" $PfApp -Force
Copy-Item "$PfApp\config\config.json" "$PfRun\half.json"
PfStart; Start-Sleep -Seconds 4
$then = @((PfJson fence list) | ForEach-Object { "$($_.title)" }) -join ','
Check 'O2 0.5.6 reads the file: every fence, a gap of 1' ($then -eq $now -and "$(Pf settings get snapping.gapPx)".Trim() -eq '1') "$now ; $then ; gap $(Pf settings get snapping.gapPx)"
PfQuit
# What a fraction in gapPx would have done there.
(Get-Content "$PfRun\half.json" -Raw -Encoding UTF8) -replace '"gapPx":\s*1', '"gapPx": 0.5' | Set-Content "$PfRun\fraction.json" -Encoding UTF8
$e = "$(Pf config check "$PfRun\fraction.json")"
Check 'O3 a file with gapPx 0.5 it refuses' ($e -match 'invalid type|floating point|expected i32') $e
}
PfQuit
OgScaleBack
