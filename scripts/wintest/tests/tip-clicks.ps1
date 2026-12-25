# The tip beside the pointer never takes the mouse (found while testing the menus of 0.5.7; 0.5.6 and earlier). A tip
# lies over the next icon and fades out for 250 ms after the pointer has gone there: in that time a click, a
# double-click, a drag or a wheel notch on that icon went to the tip's window and did nothing.
#   run.sh scripts/wintest/tests/tip-clicks.ps1
#   free-placement.sh --steps scripts/wintest/tests/tip-clicks.ps1 --var Scale=150
# Each press is made twice: on the next icon, 40 ms after the pointer went there through the first icon's tip (which is
# fading out then), and on the first icon itself while its own tip is over it. After that the window under the tips of a
# title, a tab, an icon in a docked fence, a button of the icon menu and an icon during a Peek is looked up: it must not be
# the tip. A tip still goes when the pointer leaves the fence, and the next icon still gets its own.
trap { PfTrap $_; continue }
if (-not $Scale) { $Scale = 100 }
$K = [int]$Scale / 100
function S($n) { return [int]($n * $K) }
if ($Scale -ne 100) {
  Set-Content C:\pf\resize-want.txt "$(S 1600)x$(S 900)@$Scale" -Encoding ASCII
  for ($i = 0; $i -lt 150 -and (Test-Path C:\pf\resize-want.txt); $i++) { Start-Sleep -Seconds 1 }
  Start-Sleep -Seconds 3
}
Add-Type @'
using System; using System.Runtime.InteropServices; using System.Threading;
public static class Tc {
  [StructLayout(LayoutKind.Sequential)] struct POINT { public int x, y; }
  [StructLayout(LayoutKind.Sequential)] struct RECT { public int l, t, r, b; }
  [StructLayout(LayoutKind.Sequential)] struct INFO { public uint type, id, frame, flags; public IntPtr dev, target; public POINT px, hm, pxRaw, hmRaw; public uint time, count; public int data; public uint keys; public ulong perf; public int change; }
  [StructLayout(LayoutKind.Sequential)] struct TOUCH { public INFO p; public uint flags, mask; public RECT c, cRaw; public uint orientation, pressure; }
  [DllImport("user32.dll")] static extern bool InitializeTouchInjection(uint n, uint mode);
  [DllImport("user32.dll")] static extern bool InjectTouchInput(uint n, [In] TOUCH[] c);
  [DllImport("user32.dll")] static extern int GetWindowLongW(IntPtr h, int i);
  static bool ready;
  static bool Send(int x, int y, uint flags) {
    if (!ready) { if (!InitializeTouchInjection(1, 1)) return false; ready = true; }
    var c = new TOUCH[1]; c[0].p.type = 2; c[0].p.flags = flags; c[0].p.px.x = x; c[0].p.px.y = y; c[0].mask = 7; c[0].orientation = 90; c[0].pressure = 32000;
    c[0].c.l = x - 2; c[0].c.r = x + 2; c[0].c.t = y - 2; c[0].c.b = y + 2; return InjectTouchInput(1, c);
  }
  // A finger's tap.
  public static bool Tap(int x, int y) { bool ok = Send(x, y, 0x10006); Thread.Sleep(50); ok &= Send(x, y, 0x20006); return Send(x, y, 0x40000) && ok; }
  public static bool Through(IntPtr h) { return (GetWindowLongW(h, -20) & 0x20) != 0; }
}
'@
function Tips() { return @(ProcTops 'tooltips_class32' 'pecofence' | Where-Object { [G]::IsWindowVisible($_) }) }
function TipName() { return ((Tips | ForEach-Object { try { [Windows.Automation.AutomationElement]::FromHandle($_).Current.Name -replace '\s*\n.*$' } catch { '?' } }) -join ' / ') }
function InRect($r, $p) { return ($p[0] -ge $r.L -and $p[0] -lt $r.R -and $p[1] -ge $r.T -and $p[1] -lt $r.B) }
# The window under the middle of each tip on screen.
function UnderTips($what) {
  $t = @(Tips); $bad = @()
  foreach ($h in $t) { $r = Rect $h; $c = [W]::RootClassAt([int](($r.L + $r.R) / 2), [int](($r.T + $r.B) / 2)); if ($c -eq 'tooltips_class32' -or -not [Tc]::Through($h)) { $bad += $c } }
  Check "the mouse goes through the tip of $what" ($t.Count -gt 0 -and -not $bad.Count) "tips $($t.Count) '$(TipName)' $($bad -join ' ')"
}
$anim = [Anim]::Get(); [Anim]::Set($true)
$dir = "$PfDocs\Tip clicks"; Remove-Item -Recurse -Force $dir -ErrorAction SilentlyContinue; New-Item -ItemType Directory -Force $dir | Out-Null
$names = @(1..40 | ForEach-Object { 'n{0:00}.txt' -f $_ }); foreach ($n in $names) { Set-Content (Join-Path $dir $n) $n }
$to = "$PfDocs\Tip clicks to"; Remove-Item -Recurse -Force $to -ErrorAction SilentlyContinue; New-Item -ItemType Directory -Force $to | Out-Null

Case 'setup'
PfStart
Pf settings set featureTips false | Out-Null
ClearFences | Out-Null
Pf fence create --portal $dir --title 'Icons' --rect "$(S 300),$(S 120),$(S 460),$(S 230)" | Out-Null
Pf fence create --portal $to --title 'To' --rect "$(S 900),$(S 120),$(S 300),$(S 230)" | Out-Null
Start-Sleep -Seconds 2
$id = "$((PfFence 'Icons').id)"
$f = FenceGet 'Icons'; $wr = $f.windowRect; $pitch = $wr.w / [int]$f.fit.columns
# The middle of the icon in the first row (0, 1, 2 ...).
function Icon($i) { return @([int]($wr.x + $pitch * ($i + 0.5)), [int]($wr.y + (S 76))) }
$a = Icon 1; $b = Icon 2; $bare = @((S 700), (S 700))
function ScrollNow() { return [double]("$(PfLogAll | Where-Object { $_ -match "content draw fence=$id " } | Select-Object -Last 1)" -replace '^.*scroll=([\d.]+).*$', '$1') }
# Waits for the tip of the first icon at a place where it covers $over, then puts the pointer there.
function Under($over, [switch]$Own) {
  [G]::MoveTo($bare[0], $bare[1]); Start-Sleep -Milliseconds 700
  $dx = if ($Own) { -(S 30) } else { S 30 }
  [G]::MoveTo($a[0] + $dx, $a[1] - (S 28)); Nap 60; [G]::MoveTo($a[0] + $dx + 1, $a[1] - (S 28))
  for ($i = 0; $i -lt 30 -and -not @(Tips).Count; $i++) { Nap 100 }; Nap 350
  $t = @(Tips); $ok = $t.Count -eq 1 -and (InRect (Rect $t[0]) $over)
  if (-not $ok) { Log "the tip does not cover $($over -join ','): $($t.Count) $(if ($t) { $r = Rect $t[0]; "$($r.L),$($r.T),$($r.R),$($r.B)" })" }
  $script:Covered = $ok
}
# One press on the icon $n at $p, 40 ms after the pointer came there through the tip.
function Press($how, $p, $n, [switch]$Own) {
  $what = if ($Own) { "$how on the icon under its own tip" } else { "$how on the next icon while the tip fades" }
  CloseMenus; [Windows.Forms.Clipboard]::Clear(); Under $p -Own:$Own
  if ($how -ne 'tap') { [G]::MoveTo($p[0], $p[1]); Nap 40 }
  $got = ''
  switch ($how) {
    'left click' { [G]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); Nap 30; [G]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 400; Chord 0x11 0x43; Start-Sleep -Milliseconds 700; $got = (ClipFiles | Split-Path -Leaf) -join ',' }
    'tap' { if (-not [Tc]::Tap($p[0], $p[1])) { $got = 'no touch' }; Start-Sleep -Milliseconds 700; Chord 0x11 0x43; Start-Sleep -Milliseconds 700; $got += (ClipFiles | Split-Path -Leaf) -join ',' }
    'right click' { [G]::mouse_event(8, 0, 0, 0, [UIntPtr]::Zero); Nap 30; [G]::mouse_event(16, 0, 0, 0, [UIntPtr]::Zero); $m = MenuWin 4; if ($m -ne [IntPtr]::Zero) { Start-Sleep -Milliseconds 300; MenuPick '^Copy( ~|$)' $m | Out-Null; Start-Sleep -Milliseconds 700; $got = (ClipFiles | Split-Path -Leaf) -join ',' } else { $got = 'no menu' } }
    'double-click' { foreach ($k in 1, 2) { [G]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); Nap 25; [G]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero); Nap 60 }; for ($i = 0; $i -lt 40 -and (NotepadTitles) -notmatch 'n\d'; $i++) { Start-Sleep -Milliseconds 200 }; $got = (NotepadTitles) -replace '^\*?(n\d+)(\.txt)? .*$', '$1.txt'; CloseWindows }
  }
  Check $what ($Covered -and $got -eq $n) "covered $Covered, on '$got' (want $n)"
}
foreach ($how in 'left click', 'right click', 'double-click', 'tap') {
  Case $how
  Press $how $b $names[2]
  Press $how $a $names[1] -Own
}

Case 'a drag'
Under $b; [G]::MoveTo($b[0], $b[1]); Nap 40; [G]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); Nap 60; Glide $b[0] $b[1] (S 1050) (S 260) 20 25; Nap 400; [G]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
for ($i = 0; $i -lt 20 -and -not @(Get-ChildItem $to).Count; $i++) { Start-Sleep -Milliseconds 200 }
Check 'a drag of the next icon that begins while the tip fades' ($Covered -and "$((Get-ChildItem $to).Name)" -eq $names[2]) "covered $Covered, arrived: '$((Get-ChildItem $to).Name)'"

Case 'the wheel'
$notch = [BitConverter]::ToUInt32([BitConverter]::GetBytes([int]-120), 0)
foreach ($own in $false, $true) {
  $p = if ($own) { $a } else { $b }
  Under $p -Own:$own; $s0 = ScrollNow; [G]::MoveTo($p[0], $p[1]); Nap 40; [G]::mouse_event(0x800, 0, 0, $notch, [UIntPtr]::Zero); Start-Sleep -Milliseconds 1200; $s1 = ScrollNow
  Check "a wheel notch scrolls the fence $(if ($own) { 'under a tip that stands' } else { 'while the tip fades' })" ($Covered -and $s1 -gt $s0) "covered $Covered, scroll $s0 to $s1"
  Wheel $p[0] $p[1] 20; Start-Sleep -Milliseconds 1200
}

Case 'the tip comes and goes as before'
Under $b; $t0 = TipName; [G]::MoveTo($b[0], $b[1]); Nap 60; [G]::MoveTo($b[0] + 1, $b[1]); Start-Sleep -Milliseconds 900; $t1 = TipName
Check 'the next icon has its own tip after the first one' ($t0 -match '^n02' -and $t1 -and $t1 -notmatch 'n02') "'$t0' then '$t1'"
Under $a -Own; [G]::MoveTo($a[0], $a[1]); Start-Sleep -Milliseconds 700; $t2 = TipName
Check 'a tip stays while the pointer goes over it on the same icon' ($t2 -match '^n02') "'$t2'"
[G]::MoveTo($bare[0], $bare[1]); Start-Sleep -Milliseconds 450
Check 'the tip is gone when the pointer has left the fence' (-not @(Tips).Count) "'$(TipName)'"

Case 'the other tips'
Pf fence create --title 'A title that is much too long for its narrow fence and cut short' --rect "$(S 300),$(S 420),$(S 220),$(S 160)" | Out-Null
foreach ($n in 'Second tab with a long name', 'Third tab with a long name', 'Fourth tab with a long name') { Pf fence create --title $n --rect "$(S 900),$(S 420),$(S 220),$(S 160)" | Out-Null; if ($n -match '^Second') { continue }; Pf fence merge $n --into 'Second tab with a long name' | Out-Null }
Start-Sleep -Seconds 1
function Rest($x, $y) { [G]::MoveTo($bare[0], $bare[1]); Start-Sleep -Milliseconds 700; [G]::MoveTo($x, $y); Nap 60; [G]::MoveTo($x + 1, $y); for ($i = 0; $i -lt 25 -and -not @(Tips).Count; $i++) { Nap 100 }; Nap 250 }
Rest (S 360) (S 436); UnderTips 'a title'
Rest (S 940) (S 436); UnderTips 'a tab'
Pf fence set 'To' dock left | Out-Null; [G]::MoveTo($bare[0], $bare[1]); Start-Sleep -Milliseconds 1500
[G]::MoveTo(3, (S 134)); Nap 120; [G]::MoveTo(3, (S 135)); Start-Sleep -Milliseconds 1500; $d = (FenceGet 'To').windowRect
Glide 3 (S 135) ($d.x + (S 40)) ($d.y + (S 60)) 8 20; [G]::MoveTo($d.x + (S 41), $d.y + (S 60)); for ($i = 0; $i -lt 25 -and -not @(Tips).Count; $i++) { Nap 100 }; Nap 250
UnderTips 'an icon in a docked fence'
Pf fence set 'To' dock none | Out-Null
Pf settings set menuStyle windows11 | Out-Null
[G]::MoveTo($bare[0], $bare[1]); Start-Sleep -Milliseconds 700; [G]::RClick($a[0], $a[1]); $m = MenuWin 6; $r = Rect $m; [G]::MoveTo([int]($r.L + ($r.R - $r.L) * 0.32), $r.T + (S 24)); for ($i = 0; $i -lt 25 -and -not @(Tips).Count; $i++) { Nap 100 }; Nap 250
UnderTips 'a button of the icon menu'
CloseMenus
[G]::MoveTo($bare[0], $bare[1]); PeekKey; Start-Sleep -Milliseconds 1200; Rest $a[0] $a[1]; UnderTips 'an icon during a Peek'
[G]::Press(0x1B); [G]::Press(0x1B); Start-Sleep -Milliseconds 700

Case 'end'
[Anim]::Set($anim)
PfQuit
Remove-Item -Recurse -Force $dir, $to -ErrorAction SilentlyContinue
if ($Scale -ne 100) {
  Set-Content C:\pf\resize-want.txt '1600x900' -Encoding ASCII
  for ($i = 0; $i -lt 150 -and (Test-Path C:\pf\resize-want.txt); $i++) { Start-Sleep -Seconds 1 }
}