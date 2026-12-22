# A drag that rests on the pill of a tab that is not shown brings that tab up (feedback #321, #213
# and #286 point 6: 「拖动文件时栅栏页面从 A 跳转 B」). Until 0.5.5 the tab stayed; a drop on the pill
# landed in it, but no place in it could be aimed at (a program or a folder there, a spot between
# its icons). The wait is the hover delay of 「展开快慢」 (0.4 s), as for a rolled-up fence under a
# drag; the tab shows at once, without the swap's fade.
#   A  from another fence: the tab shows 0.4 s after the drag came to rest on its pill, and the icon
#      let go on a folder of that tab is moved into the folder
#   B  a drag that only passes over the pill switches nothing
#   C  from a tab of the same fence: the other tab shows, the icon lands among its icons
#   D  Esc after the switch: the icon stays where it was, the tab that came up stays
#   E  a drop on the pill right away lands in that tab, as before
#   F  a file dragged out of another program (a window of the steps that starts a drag of a file,
#      as File Explorer does): the tab comes up and the file lands in it
#   G  a rolled-up fence with tabs: it opens under the drag, and the drag resting on the pill of
#      the other tab then brings that tab up
#   M  (only with --var Mon2=X,Y, the top left corner of a second monitor in screen pixels, on a
#      box or guest that has one) the fence with the tabs stands on the second monitor and the icon
#      comes from the first: the tab comes up, and the icon let go in the middle of it lands there
# The tabs' places and the tab shown come from the test script's dump lines.
trap { PfTrap $_; continue }
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class DtMouse {
  [DllImport("user32.dll")] static extern void mouse_event(uint f, int dx, int dy, uint d, UIntPtr e);
  public static void Down() { mouse_event(2, 0, 0, 0, UIntPtr.Zero); }
  public static void Up() { mouse_event(4, 0, 0, 0, UIntPtr.Zero); }
}
'@
function Creep($x0, $y0, $x1, $y1, $step = 6) { $d = [math]::Max([math]::Abs($x1 - $x0), [math]::Abs($y1 - $y0)); $n = [math]::Max(1, [int]($d / $step)); for ($i = 1; $i -le $n; $i++) { [G]::MoveTo([int]($x0 + ($x1 - $x0) * $i / $n), [int]($y0 + ($y1 - $y0) * $i / $n)); Start-Sleep -Milliseconds 8 } }
function Names($t) { return ((@(PfJson item list --fence $t) | Where-Object { $_ -and $_.name } | ForEach-Object { $_.name } | Sort-Object) -join ', ') }
function Shown() { $d = DumpOf 'TabA'; return "$($script:IdTitle[$d.active])" }
# The middle of a tab's pill on screen.
function Pill($name) { $d = DumpOf 'TabA'; $i = [array]::IndexOf(@($d.tabs), $name); return @([int]($d.l + $d.ox + $d.rects[$i][0] + $d.rects[$i][1] / 2), [int]($d.t + $d.oy + 18)) }
function Show($name) { $p = Pill $name; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 700; ParkMouse 300 500; Start-Sleep -Milliseconds 500 }
# The place of icon number $i (from 0) of the tab shown in the tabs' window.
function TabCell($i) { $wr = (FenceGet 'TabA').windowRect; $cols = [math]::Max(1, [math]::Floor($wr.w / 80)); $pitch = $wr.w / $cols; return @([int]($wr.x + ($i % $cols) * $pitch + $pitch / 2), [int]($wr.y + 36 + 8 + [math]::Floor($i / $cols) * 96 + 32)) }
# How long after the pointer came to rest the tab $name showed (ms; -1: not within $ms).
function WaitShown($name, $ms = 3000) { $sw = [Diagnostics.Stopwatch]::StartNew(); while ($sw.ElapsedMilliseconds -lt $ms) { if ((Shown) -eq $name) { return [int]$sw.ElapsedMilliseconds }; Start-Sleep -Milliseconds 40 }; return -1 }
function Grab($fence, $name) { $p = ItemPt $fence $name; [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 250; [DtMouse]::Down(); Start-Sleep -Milliseconds 200; return $p }

Case 'setup'
CloseWindows
Set-Culture en-US
foreach ($n in 'dt one.txt', 'dt two.txt', 'dt three.txt', 'ta 1.txt', 'tb 1.txt') { DeskFile $n | Out-Null }
New-Item -ItemType Directory -Force "$PfDesk\tb folder" | Out-Null
PfStart -Script (DumpScript 250) -Lang en
Pf settings set featureTips false | Out-Null
ClearFences | Out-Null
Pf fence create --title Src --rect '120,120,320,220' | Out-Null
Pf fence create --title TabA --rect '520,120,340,240' | Out-Null
Pf fence create --title TabB --rect '520,420,340,240' | Out-Null
Start-Sleep -Seconds 1
Pf item move "$PfDesk\dt one.txt" "$PfDesk\dt two.txt" "$PfDesk\dt three.txt" --to Src | Out-Null
Pf item move "$PfDesk\ta 1.txt" --to TabA | Out-Null
Pf item move "$PfDesk\tb 1.txt" "$PfDesk\tb folder" --to TabB | Out-Null
Pf fence merge TabB --into TabA | Out-Null
Start-Sleep -Seconds 2
FenceIds
Show 'TabA'
Check 'two tabs in one fence, TabA shown' ((Shown) -eq 'TabA' -and @((DumpOf 'TabA').tabs).Count -eq 2) "shown: $(Shown)"

Case 'A from another fence: the tab comes up and the icon goes into its folder'
$p = Grab 'Src' 'dt one'; $to = Pill 'TabB'
Creep $p[0] $p[1] $to[0] $to[1]
$ms = WaitShown 'TabB'
Shot 'a-tab-up-under-the-drag'
Check 'A a drag resting on the pill of TabB brings TabB up after the hover delay' ($ms -ge 0 -and $ms -le 1200) "TabB shown $ms ms after the pointer came to rest (-1: not within 3 s); shown: $(Shown)"
# tb folder is the second icon of TabB (tb 1, tb folder).
$f = TabCell 1
Creep $to[0] $to[1] $f[0] $f[1]; Start-Sleep -Milliseconds 600
[DtMouse]::Up(); Start-Sleep -Milliseconds 1800
Check 'A let go on the folder of that tab, the icon is moved into the folder' ((Test-Path "$PfDesk\tb folder\dt one.txt") -and (Names 'Src') -eq 'dt three, dt two') "in the folder: $(Test-Path "$PfDesk\tb folder\dt one.txt"); Src: $(Names 'Src'); TabA: $(Names 'TabA'); TabB: $(Names 'TabB')"

Case 'B a drag that passes over the pill switches nothing'
Show 'TabA'
$p = Grab 'Src' 'dt two'; $to = Pill 'TabB'
Creep $p[0] $p[1] $to[0] $to[1] 12
Creep $to[0] $to[1] ($to[0] + 420) ($to[1] - 40) 12
Start-Sleep -Milliseconds 900
$shown = Shown
[G]::Press(0x1B); Start-Sleep -Milliseconds 300; [DtMouse]::Up(); Start-Sleep -Milliseconds 900
Check 'B the tab shown is still TabA, and Esc left the icon in its fence' ($shown -eq 'TabA' -and (Names 'Src') -eq 'dt three, dt two') "shown: $shown; Src: $(Names 'Src')"

Case 'C from a tab of the same fence'
Show 'TabA'
$c = TabCell 0; $to = Pill 'TabB'
[G]::MoveTo($c[0], $c[1]); Start-Sleep -Milliseconds 250; [DtMouse]::Down(); Start-Sleep -Milliseconds 200
Creep $c[0] $c[1] $to[0] $to[1]
$ms = WaitShown 'TabB'
# An empty place of TabB: its third cell.
$e = TabCell 2
Creep $to[0] $to[1] $e[0] $e[1]; Start-Sleep -Milliseconds 600
[DtMouse]::Up(); Start-Sleep -Milliseconds 1800
Check 'C an icon of TabA dragged to the pill of TabB: TabB comes up, and the icon lands among its icons' ($ms -ge 0 -and (Names 'TabB') -match 'ta 1' -and (Names 'TabA') -eq '') "TabB shown after $ms ms; TabA: $(Names 'TabA'); TabB: $(Names 'TabB'); shown: $(Shown)"

Case 'D Esc after the switch'
$p = Grab 'Src' 'dt two'; $to = Pill 'TabA'
Creep $p[0] $p[1] $to[0] $to[1]
$ms = WaitShown 'TabA'
[G]::Press(0x1B); Start-Sleep -Milliseconds 300; [DtMouse]::Up(); Start-Sleep -Milliseconds 900
Check 'D Esc after the tab came up: the icon stays in its fence and the tab that came up stays' ($ms -ge 0 -and (Names 'Src') -eq 'dt three, dt two' -and (Shown) -eq 'TabA') "TabA shown after $ms ms; Src: $(Names 'Src'); shown: $(Shown)"

Case 'E a drop on the pill right away lands in that tab'
$p = Grab 'Src' 'dt three'; $to = Pill 'TabB'
Creep $p[0] $p[1] $to[0] $to[1] 14
Start-Sleep -Milliseconds 120
[DtMouse]::Up(); Start-Sleep -Milliseconds 1500
Check 'E let go on the pill of TabB before the wait is over, the icon is in TabB' ((Names 'TabB') -match 'dt three' -and (Names 'Src') -eq 'dt two') "Src: $(Names 'Src'); TabB: $(Names 'TabB'); shown: $(Shown)"

Case 'F a file dragged out of another program'
Show 'TabA'
New-Item -ItemType Directory -Force C:\pf\run\dtsrc | Out-Null
Set-Content 'C:\pf\run\dtsrc\ext one.txt' 'x'
# Another process with a window that starts a drag of that file at a press, as a file manager does.
Set-Content C:\pf\run\dtsrc\source.ps1 -Encoding UTF8 -Value @'
Add-Type -AssemblyName System.Windows.Forms
$f = New-Object Windows.Forms.Form
$f.Text = 'PfDragSource'; $f.StartPosition = 'Manual'; $f.Location = New-Object Drawing.Point(120, 420); $f.Size = New-Object Drawing.Size(240, 150); $f.TopMost = $true
$f.Add_MouseDown({
  $d = New-Object Windows.Forms.DataObject; $c = New-Object Collections.Specialized.StringCollection
  [void]$c.Add('C:\pf\run\dtsrc\ext one.txt'); $d.SetFileDropList($c)
  [void]$f.DoDragDrop($d, [Windows.Forms.DragDropEffects]'Copy, Move')
})
[Windows.Forms.Application]::Run($f)
'@
$sp = Start-Process powershell.exe -ArgumentList '-NoProfile', '-STA', '-WindowStyle', 'Hidden', '-File', 'C:\pf\run\dtsrc\source.ps1' -PassThru
$sw = $null; for ($i = 0; $i -lt 60 -and -not $sw; $i++) { Start-Sleep -Milliseconds 250; $h = [G]::FindWindowW([NullString]::Value, 'PfDragSource'); if ($h -ne [IntPtr]::Zero) { $sw = $h } }
$to = Pill 'TabB'
[G]::MoveTo(240, 510); Start-Sleep -Milliseconds 300; [DtMouse]::Down(); Start-Sleep -Milliseconds 300
Creep 240 510 $to[0] $to[1]
$ms = WaitShown 'TabB'
$e = TabCell 3
Creep $to[0] $to[1] $e[0] $e[1]; Start-Sleep -Milliseconds 600
[DtMouse]::Up(); Start-Sleep -Milliseconds 2500
Check 'F a file dragged out of another program''s window: TabB comes up under it, and the file lands in TabB' ([bool]$sw -and $ms -ge 0 -and (Names 'TabB') -match 'ext one') "the source's window: $([bool]$sw); TabB shown after $ms ms; TabB: $(Names 'TabB'); shown: $(Shown)"
if ($sp) { Stop-Process -Id $sp.Id -Force -ErrorAction SilentlyContinue }

Case 'G a rolled-up fence with tabs'
Show 'TabA'
Pf fence roll TabA | Out-Null; Start-Sleep -Milliseconds 1500
ParkMouse 300 500; Start-Sleep -Milliseconds 600
$d0 = DumpOf 'TabA'; $h0 = $d0.b - $d0.t
$p = Grab 'Src' 'dt two'; $to = Pill 'TabB'
Creep $p[0] $p[1] $to[0] $to[1]
# It opens first (the hover delay), then the tab comes up (the hover delay again).
$sw = [Diagnostics.Stopwatch]::StartNew(); $opened = -1
while ($sw.ElapsedMilliseconds -lt 3000 -and $opened -lt 0) { $d = DumpOf 'TabA'; if (($d.b - $d.t) -gt $h0 + 40) { $opened = [int]$sw.ElapsedMilliseconds }; Start-Sleep -Milliseconds 40 }
$ms = WaitShown 'TabB' 4000
Shot 'g-rolled-open-tab-up'
$e = TabCell 4
Creep $to[0] $to[1] $e[0] $e[1]; Start-Sleep -Milliseconds 600
[DtMouse]::Up(); Start-Sleep -Milliseconds 1800
Check 'G a rolled-up fence opens under the drag, and the drag resting on the pill of TabB brings TabB up' ($opened -ge 0 -and $ms -ge 0 -and (Names 'TabB') -match 'dt two') "rolled height $h0; opened $opened ms after the pointer came to rest; TabB shown $ms ms after that; TabB: $(Names 'TabB'); Src: $(Names 'Src')"
Pf fence unroll TabA | Out-Null; Start-Sleep -Milliseconds 800
$lines = LogCount 'a drag rested on another tab for the hover delay'
Check 'the log has a line for each tab that came up under a drag' ($lines -ge 5) "lines: $lines"

if (Get-Variable Mon2 -ErrorAction SilentlyContinue) {
Case 'M from the first monitor to a fence with tabs on the second'
$mx, $my = "$Mon2" -split ',' | ForEach-Object { [int]$_ }
foreach ($n in 'dm one.txt', 'ma 1.txt', 'mb 1.txt') { DeskFile $n | Out-Null }
Start-Sleep -Milliseconds 1500
Pf fence create --title MonA --rect "$($mx + 120),$($my + 120),340,240" | Out-Null
Pf fence create --title MonB --rect "$($mx + 120),$($my + 420),340,240" | Out-Null
Start-Sleep -Seconds 1
Pf item move "$PfDesk\dm one.txt" --to Src | Out-Null
Pf item move "$PfDesk\ma 1.txt" --to MonA | Out-Null
Pf item move "$PfDesk\mb 1.txt" --to MonB | Out-Null
Pf fence merge MonB --into MonA | Out-Null
Start-Sleep -Seconds 2
FenceIds
function MonShown() { $d = DumpOf 'MonA'; return "$($script:IdTitle[$d.active])" }
function MonPill($name) { $d = DumpOf 'MonA'; $i = [array]::IndexOf(@($d.tabs), $name); $s = ($d.r - $d.l) / [math]::Max(1, $d.cw); return @([int]($d.l + $d.ox + ($d.rects[$i][0] + $d.rects[$i][1] / 2) * $s), [int]($d.t + $d.oy + 18 * $s)) }
$d = DumpOf 'MonA'
$hidden = if ((MonShown) -eq 'MonA') { 'MonB' } else { 'MonA' }
$to = MonPill $hidden
Log "M the fence on the second monitor: window $($d.l),$($d.t),$($d.r),$($d.b), chrome $($d.cw) px wide; tab not shown: $hidden, its pill at $($to -join ',')"
$p = Grab 'Src' 'dm one'
Creep $p[0] $p[1] $to[0] $to[1]
$sw = [Diagnostics.Stopwatch]::StartNew(); $ms = -1
while ($sw.ElapsedMilliseconds -lt 3000 -and $ms -lt 0) { if ((MonShown) -eq $hidden) { $ms = [int]$sw.ElapsedMilliseconds }; Start-Sleep -Milliseconds 40 }
Shot 'm-second-monitor-tab-up'
$mid = @([int](($d.l + $d.r) / 2), [int](($d.t + $d.b) / 2 + 30))
Creep $to[0] $to[1] $mid[0] $mid[1]; Start-Sleep -Milliseconds 600
[DtMouse]::Up(); Start-Sleep -Milliseconds 1800
Check 'M a drag from the first monitor resting on the pill of a tab on the second brings that tab up, and the icon lands in it' ($ms -ge 0 -and (Names $hidden) -match 'dm one') "$hidden shown after $ms ms; $($hidden): $(Names $hidden); Src: $(Names 'Src'); shown: $(MonShown)"
foreach ($n in 'dm one.txt', 'ma 1.txt', 'mb 1.txt') { Remove-Item "$PfDesk\$n" -ErrorAction SilentlyContinue }
}
foreach ($n in 'dt one.txt', 'dt two.txt', 'dt three.txt', 'ta 1.txt', 'tb 1.txt') { Remove-Item "$PfDesk\$n" -ErrorAction SilentlyContinue }
Remove-Item "$PfDesk\tb folder" -Recurse -Force -ErrorAction SilentlyContinue
Remove-Item "$PfDesk\ext one.txt" -ErrorAction SilentlyContinue
Remove-Item C:\pf\run\dtsrc -Recurse -Force -ErrorAction SilentlyContinue
