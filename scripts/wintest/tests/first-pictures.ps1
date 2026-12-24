# No wrong picture between two right ones: what is drawn for a single frame while something
# changes. Each change is made $Times times and every picture of the screen is looked at.
#   N  a fence gets a new name in its name box, by Enter and by a click elsewhere: after the box
#      the new name shows, never the old one again; the same for an icon's name
#   M  a menu comes up whole: the fence menu, a submenu of it and an icon's menu, with Windows'
#      menu animation on and off; never its frame around the picture of what lies under it
#   S  (debug build) Settings › 栅栏: a fence ticked or unticked in the list, and another one
#      picked: the settings beside the list are never empty
# run.sh --var Part=N --var Times=20 ...; --var Menus=compact: the menus in that look alone
if (-not $Part) { $Part = 'NM' + $(if (IsDebugBuild) { 'S' }) }
if (-not $Times) { $Times = 3 }
$Times = [int]$Times
trap { PfTrap $_; continue }
Add-Type -ReferencedAssemblies System.Drawing @'
using System; using System.Drawing; using System.Drawing.Imaging; using System.Collections.Generic; using System.Runtime.InteropServices;
public static class Fp {
  static byte[] Raw(Bitmap b) { var d = b.LockBits(new Rectangle(0, 0, b.Width, b.Height), ImageLockMode.ReadOnly, PixelFormat.Format32bppRgb); var a = new byte[d.Stride * b.Height]; Marshal.Copy(d.Scan0, a, 0, a.Length); b.UnlockBits(d); return a; }
  // How far the part x, y, w, h of f has come from a to z: 0 it is a, 1 it is z (the sum of the colour differences).
  public static double Way(Bitmap f, Bitmap a, Bitmap z, int x, int y, int w, int h) {
    byte[] pf = Raw(f), pa = Raw(a), pz = Raw(z); double all = 0, way = 0; int s = f.Width * 4;
    for (int j = Math.Max(0, y); j < Math.Min(f.Height, y + h); j++) for (int i = Math.Max(0, x) * 4; i < Math.Min(f.Width, x + w) * 4; i++) { if (i % 4 == 3) continue; int k = j * s + i; int d = pz[k] - pa[k]; if (Math.Abs(d) < 9) continue; all += Math.Abs(d); way += Math.Min(Math.Abs(d), Math.Max(0, Math.Sign(d) * (pf[k] - pa[k]))); }
    return all == 0 ? -1 : way / all;
  }
  // Pictures of a part of the screen, one after the other, on a thread of its own until Stop: what the steps do meanwhile is in them.
  public static List<Bitmap> Frames = new List<Bitmap>(); public static List<long> Times = new List<long>();
  static System.Threading.Thread worker; static volatile bool on; static System.Diagnostics.Stopwatch clock;
  public static void Start(int x, int y, int w, int h) {
    foreach (var f in Frames) f.Dispose(); Frames.Clear(); Times.Clear(); clock = System.Diagnostics.Stopwatch.StartNew(); on = true;
    worker = new System.Threading.Thread(() => { while (on) { var b = new Bitmap(w, h, PixelFormat.Format32bppRgb); using (var g = Graphics.FromImage(b)) g.CopyFromScreen(x, y, 0, 0, new Size(w, h)); long t = clock.ElapsedMilliseconds; Frames.Add(b); Times.Add(t); } });
    worker.Priority = System.Threading.ThreadPriority.AboveNormal; worker.Start(); while (Frames.Count < 2) System.Threading.Thread.Sleep(1);
  }
  [DllImport("user32.dll")] static extern bool SystemParametersInfoW(uint a, uint b, IntPtr v, uint f); [DllImport("user32.dll")] static extern bool SystemParametersInfoW(uint a, uint b, ref int v, uint f);
  // Windows' UI effects, menu animation and menu fade as a program reads them; Menus sets them for this session.
  public static string Effects() { string s = ""; foreach (uint a in new uint[] { 0x103E, 0x1002, 0x1012 }) { int v = 0; SystemParametersInfoW(a, 0, ref v, 0); s += (s == "" ? "" : ",") + (v != 0 ? 1 : 0); } return s; }
  public static void Menus(string want) { var w = want.Split(','); uint[] a = { 0x103F, 0x1003, 0x1013 }; for (int i = 0; i < 3; i++) SystemParametersInfoW(a[i], 0, (IntPtr)(w[i] == "1" ? 1 : 0), 0); }
  public static void Stop() { on = false; worker.Join(); }
  // The mean colour difference of two pictures.
  public static double Off(Bitmap a, Bitmap b) { byte[] p = Raw(a), q = Raw(b); double s = 0; for (int i = 0; i < p.Length; i++) if (i % 4 != 3) s += Math.Abs(p[i] - q[i]); return s / (p.Length * 0.75); }
  // The spread of the brightness of a part: near 0 where nothing is drawn.
  public static double Spread(Bitmap b) { byte[] p = Raw(b); double s = 0, t = 0; int n = p.Length / 4; for (int i = 0; i < p.Length; i += 4) { double v = (p[i] + p[i + 1] + p[i + 2]) / 3.0; s += v; t += v * v; } return Math.Sqrt(Math.Max(0, t / n - s / n * s / n)); }
}
'@
function RenameWin() { $h = [G]::FindWindowW('PecoFence.Rename', [NullString]::Value); if ($h -ne [IntPtr]::Zero -and [G]::IsWindowVisible($h)) { return $h }; return [IntPtr]::Zero }
function WaitRename() { for ($i = 0; $i -lt 60; $i++) { $h = RenameWin; if ($h -ne [IntPtr]::Zero) { return $h }; Start-Sleep -Milliseconds 50 }; return [IntPtr]::Zero }
# The pictures of a part of the screen from RecStart to RecStop, in $Fr with their times in $Ti (ms since RecStart):
# those that Windows showed (desktop duplication, [Shown] in pixels.ps1). With --var Reader=bitblt the screen is
# read again and again in place of that. Each such read has Windows take over what has changed by then, so it can
# split one change into two pictures that nobody at the screen sees.
if (-not $Reader) { $Reader = 'shown' }
function RecStart($x, $y, $w, $h) { if ($Reader -eq 'bitblt') { [Fp]::Start($x, $y, $w, $h) } else { [Shown]::Start($x, $y, $w, $h) }; $script:RecClock = [Diagnostics.Stopwatch]::StartNew() }
function RecStop() { if ($Reader -eq 'bitblt') { [Fp]::Stop(); $script:Fr = [Fp]::Frames; $script:Ti = [Fp]::Times } else { [Shown]::Stop(); $script:Fr = [Shown]::Got; $script:Ti = [Shown]::Times } }
# The pictures of the burst as runs of what they show: "box 3 old 2 new 40".
function Runs($names) { $o = @(); $last = ''; $n = 0; foreach ($x in $names) { if ($x -eq $last) { $n++ } else { if ($n) { $o += "$last $n" }; $last = $x; $n = 1 } }; if ($n) { $o += "$last $n" }; return $o -join ', ' }
function ShowFrames($name, $idx) { $k = 0; foreach ($i in $idx) { if ($k -lt 4) { $Fr[$i].Save("$PfShots\$name-$i.png") }; $k++ } }

# Lengths are in DIPs times the scale of the monitor.
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class FpScr {
  [StructLayout(LayoutKind.Sequential)] public struct PT { public int X, Y; }
  [DllImport("user32.dll")] static extern IntPtr MonitorFromPoint(PT p, uint f);
  [DllImport("shcore.dll")] static extern int GetDpiForMonitor(IntPtr m, int t, out uint x, out uint y);
  public static double K() { uint x, y; GetDpiForMonitor(MonitorFromPoint(new PT(), 1), 0, out x, out y); return x / 96.0; }
}
'@
$Dip = [FpScr]::K()
function D($v) { return [int][math]::Round($v * $Dip) }
# Liquid Glass takes longest to draw a fence with a new name.
if (-not $Style) { $Style = 'liquidGlass' }

Case 'setup'
CloseWindows
$AnimWas = [Anim]::Get(); [Anim]::Set($true)
# A box over a remote desktop has Windows' UI effects off, and no menu animation with them.
[Anim]::UiEffectsOn()
Log "animations: $([Anim]::All())"
foreach ($n in 'alpha.txt', 'beta.txt', 'gamma.txt') { DeskFile $n | Out-Null }
# A dark ground, on which a menu's light frame is seen.
$b = New-Object Drawing.Bitmap 32, 32; $g = [Drawing.Graphics]::FromImage($b); $g.Clear([Drawing.Color]::FromArgb(38, 58, 84)); $g.Dispose(); $b.Save("$PfRun\dark.bmp", [Drawing.Imaging.ImageFormat]::Bmp); $b.Dispose()
[G]::SystemParametersInfoW(0x14, 0, "$PfRun\dark.bmp", 3) | Out-Null
$env:PECOFENCE_WEBVIEW_ARGS = '--remote-debugging-port=9352'
PfStart -Script @('sleep 3600000') -Lang 'zh-CN'
Start-Sleep -Seconds 4
ClearFences | Out-Null; ClearPfNotices
Pf settings set featureTips false | Out-Null
Pf settings set themeStyle $Style | Out-Null
Log "scale $Dip, style $Style"
Pf fence create --title Alpha --rect "$(D 300),$(D 120),$(D 420),$(D 300)" | Out-Null
Pf fence create --title Other --rect "$(D 300),$(D 460),$(D 420),$(D 160)" | Out-Null
Pf item move (Join-Path $PfDesk 'alpha.txt') (Join-Path $PfDesk 'beta.txt') (Join-Path $PfDesk 'gamma.txt') --to Alpha | Out-Null
ParkMouse; Start-Sleep -Seconds 3

if ($Part -match 'N') {
  foreach ($how in 'Enter', 'click') {
    Case "N a fence's name, $how"
    $now = 'Alpha'; $bad = @(); $seen = 0
    for ($i = 1; $i -le $Times; $i++) {
      # A name never drawn before: what the fence has to make for it takes longest.
      $next = "$(('Week', 'Trip', 'Budget', 'Garden', 'Letters')[$i % 5]) $how $i"
      $r = (FenceGet $now).windowRect; $x = $r.x + (D 8); $y = $r.y + (D 4); $w = D 220; $h = D 28
      ParkMouse; Start-Sleep -Milliseconds 400
      $old = [Px]::Grab($x, $y, $w, $h)
      [G]::RClick($r.x + (D 200), $r.y + (D 14)); $null = MenuPick '^重命名'
      $box = WaitRename; ParkMouse; Start-Sleep -Milliseconds 300
      [G]::Type($next); Start-Sleep -Milliseconds 250; $boxPic = [Px]::Grab($x, $y, $w, $h)
      RecStart $x $y $w $h; if ($how -eq 'Enter') { [G]::Press(0x0D) } else { [G]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); [G]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero) }; Start-Sleep -Milliseconds 600; RecStop
      Start-Sleep -Milliseconds 700
      $new = [Px]::Grab($x, $y, $w, $h)
      $kinds = @(); $odd = @(); $k = 0
      foreach ($f in $Fr) {
        $a = [Fp]::Off($f, $old); $b = [Fp]::Off($f, $new)
        # The nearest of the three (the box without its caret is the box too).
        $c = [Fp]::Off($f, $boxPic); $kind = if ([math]::Min($a, [math]::Min($b, $c)) -gt 6) { 'other' } elseif ($b -le $a -and $b -le $c) { 'new' } elseif ($c -le $a) { 'box' } else { 'old' }
        if ($kind -in 'old', 'other') { $odd += $k }; $kinds += $kind; $k++
      }
      $to = if ($kinds -contains 'new') { $Ti[$kinds.IndexOf('new')] } else { -1 }
      if ($box -ne [IntPtr]::Zero -and (FenceGet $next)) { $seen++ }
      if ($odd.Count) { $bad += "$i ($($Ti[$odd[0]]) to $to ms)"; if ($bad.Count -le 2) { ShowFrames "n-$how-$i" $odd } }
      Log "N $how $i $now -> $($next): $(Runs $kinds); new at $to ms"
      $now = $next
    }
    if ($now -ne 'Alpha') { Pf fence rename $now Alpha | Out-Null }
    Check "N $($how): after the name box the fence shows its new name at once" ($seen -eq $Times -and $bad.Count -eq 0) "$seen of $Times names taken; another picture between the box and the new name in $($bad.Count): $($bad -join '; ')"
  }
  # A fence drawn on the desktop: its name box opens by itself.
  Case "N a new fence's name"
  $bad = @(); $seen = 0; $front = 0
  for ($i = 1; $i -le $Times; $i++) {
    $x0 = D 820; $y0 = D 300; ParkMouse
    DragTo $x0 $y0 ($x0 + (D 320)) ($y0 + (D 200)) 12
    $offer = [IntPtr]::Zero; for ($k = 0; $k -lt 40 -and $offer -eq [IntPtr]::Zero; $k++) { $q = [G]::FindWindowW('PecoFence.MarqueeOffer', [NullString]::Value); if ($q -ne [IntPtr]::Zero -and [G]::IsWindowVisible($q)) { $offer = $q } else { Start-Sleep -Milliseconds 100 } }
    $o = Rect $offer; [G]::Click($o.R - (D 30), [int](($o.T + $o.B) / 2)); $box = WaitRename; ParkMouse; Start-Sleep -Milliseconds 500
    $r = (FenceGet '新栅栏').windowRect; $x = $r.x + (D 8); $y = $r.y + (D 4); $w = D 220; $h = D 28
    [G]::Type("Bills of $i"); Start-Sleep -Milliseconds 250; $boxPic = [Px]::Grab($x, $y, $w, $h)
    RecStart $x $y $w $h; [G]::Press(0x0D); Start-Sleep -Milliseconds 700; RecStop
    if ([G]::GetForegroundWindow() -eq [G]::FindWindowW('PecoFence.Fence', "Bills of $i")) { $front++ }
    $f = $Fr; $new = [Px]::Grab($x, $y, $w, $h); $kinds = @(); $odd = @()
    for ($k = 0; $k -lt $f.Count; $k++) { $b = [Fp]::Off($f[$k], $new); $c = [Fp]::Off($f[$k], $boxPic); $kind = if ([math]::Min($b, $c) -gt 1.5 -and $b -lt $c -or [math]::Min($b, $c) -gt 6) { 'other' } elseif ($b -le $c) { 'new' } else { 'box' }; if ($kind -eq 'other') { $odd += $k }; $kinds += $kind }
    if ($box -ne [IntPtr]::Zero -and (FenceGet "Bills of $i")) { $seen++ }
    if ($odd.Count) { $bad += $i; if ($bad.Count -le 2) { ShowFrames "n-new-$i" $odd } }
    Log "N new fence $i $(Runs $kinds)"
    Pf fence delete "Bills of $i" | Out-Null; Start-Sleep -Milliseconds 700
  }
  Check "N a new fence shows its name right after the name box" ($seen -eq $Times -and $bad.Count -eq 0) "$seen of $Times names taken; another picture in between in $($bad.Count): $($bad -join ', ')"
  Check 'N the new fence has the keyboard after Enter' ($front -eq $Times) "in front after $front of $Times"
  Case "N an icon's name"
  $now = 'alpha'; $bad = @(); $seen = 0
  for ($i = 1; $i -le $Times; $i++) {
    $next = if ($now -eq 'alpha') { 'zebra' } else { 'alpha' }
    $order = @(@(PfJson item list --fence Alpha) | ForEach-Object { $_.name }); $p = CellPt 'Alpha' ([array]::IndexOf($order, $now))
    [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 400; ParkMouse; Start-Sleep -Milliseconds 400
    # The box is opened once to see where it stands, and shut again.
    [G]::Press(0x71); $q = Rect (WaitRename); [G]::Press(0x1B); Start-Sleep -Milliseconds 600
    $x = $q.L; $y = $q.T; $w = $q.R - $q.L; $h = $q.B - $q.T
    $old = [Px]::Grab($x, $y, $w, $h)
    [G]::Press(0x71); $box = WaitRename; Start-Sleep -Milliseconds 400
    [G]::Type($next); Start-Sleep -Milliseconds 250; $boxPic = [Px]::Grab($x, $y, $w, $h)
    RecStart $x $y $w $h; [G]::Press(0x0D); Start-Sleep -Milliseconds 800; RecStop
    $kinds = @(); $odd = @(); $k = 0
    foreach ($f in $Fr) { $a = [Fp]::Off($f, $old); $kind = if ($a -lt 1.5) { 'old' } elseif ([Fp]::Off($f, $boxPic) -lt 1.5) { 'box' } else { 'else' }; if ($kind -eq 'old') { $odd += $k }; $kinds += $kind; $k++ }
    Start-Sleep -Milliseconds 600
    $have = @(@(PfJson item list --fence Alpha) | ForEach-Object { $_.name }); if ($have -contains $next) { $seen++ }
    if ($odd.Count) { $bad += "$i ($($Ti[$odd[0]]) ms)"; if ($bad.Count -le 2) { ShowFrames "n-icon-$i" $odd } }
    Log "N icon $i $now -> $($next): $(Runs $kinds)"
    $now = $next
  }
  Check "N an icon's old name does not come back after the name box" ($seen -eq $Times -and $bad.Count -eq 0) "$seen of $Times names taken; the old name again in $($bad.Count): $($bad -join '; ')"
}

if ($Part -match 'M') {
  function HeldLines() { return @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'popup menu window: held back' }).Count }
  # One opening: the pictures from the press on, how far the frame and how far the inside of the menu have come in each.
  function Opening($what, $i, $press, $rect) {
    $m = 8; $x = $rect.L - $m; $y = $rect.T - $m; $w = $rect.R - $rect.L + 2 * $m; $h = $rect.B - $rect.T + 2 * $m
    RecStart $x $y $w $h; & $press; Start-Sleep -Milliseconds 700; RecStop
    $f = $Fr; $a = $script:Before; $z = [Px]::Grab($x, $y, $w, $h); $o = @(); $odd = @()
    for ($k = 0; $k -lt $f.Count; $k++) {
      $in = [Fp]::Way($f[$k], $a, $z, $m + 6, $m + 6, $w - 2 * $m - 12, $h - 2 * $m - 12)
      $rim = [Fp]::Way($f[$k], $a, $z, $m - 2, $m + 12, 5, $h - 2 * $m - 24)
      if ($in -lt 0.995 -and ($rim -gt 0.02 -or $in -gt 0.02)) { $o += "$($Ti[$k])ms rim $([math]::Round($rim, 2)) in $([math]::Round($in, 2))" }
      if ($rim -gt 0.25 -and $in -lt 0.05) { $odd += $k }
    }
    Log "M $what $($i): $($f.Count) pictures; on the way: $(($o | Select-Object -First 8) -join ' | ')"
    $script:Whole += $(for ($k = 0; $k -lt $f.Count; $k++) { if ([Fp]::Way($f[$k], $a, $z, $m + 6, $m + 6, $w - 2 * $m - 12, $h - 2 * $m - 12) -gt 0.97) { $Ti[$k]; break } })
    if ($odd.Count) { ShowFrames "m-$($what -replace '\W', '-')-$i" $odd }
    return $odd.Count
  }
  $effects = [Fp]::Effects()
  foreach ($look in $(if ($Menus) { $Menus } else { 'windows11', 'compact' })) { foreach ($anim in $true, $false) {
    Pf settings set menuStyle $look | Out-Null
    [Fp]::Menus($(if ($anim) { '1,1,1' } else { '1,0,0' })); Start-Sleep -Milliseconds 900
    $an = "$look $(if ($anim) { 'fading in' } else { 'at once' })"
    Case "M menus, $an"
    Log "UI effects, menu animation, menu fade: $([Fp]::Effects())"
    $r = (FenceGet 'Alpha').windowRect; $order = @(@(PfJson item list --fence Alpha) | ForEach-Object { $_.name }); $ic = CellPt 'Alpha' ([array]::IndexOf($order, 'beta'))
    foreach ($what in 'fence menu', 'submenu', 'icon menu') {
      $px = if ($what -eq 'icon menu') { $ic[0] } else { $r.x + (D 230) }; $py = if ($what -eq 'icon menu') { $ic[1] } else { $r.y + (D 14) }
      $bad = @(); $opened = 0; $rect = $null; $script:Whole = @(); $held = HeldLines
      for ($i = 0; $i -le $Times; $i++) {
        [G]::MoveTo($px, $py); Start-Sleep -Milliseconds 700
        if ($what -eq 'submenu') {
          [G]::RClick($px, $py); $menu = MenuWin 5; Start-Sleep -Milliseconds 500; $s = MenuPoint $menu '^排序方式'
          $script:Before = if ($rect) { [Px]::Grab($rect.L - 8, $rect.T - 8, $rect.R - $rect.L + 16, $rect.B - $rect.T + 16) }
          $press = { [G]::MoveTo($s[0], $s[1]); Start-Sleep -Milliseconds 30; [G]::MoveTo($s[0] + 3, $s[1]) }
        } else {
          $script:Before = if ($rect) { [Px]::Grab($rect.L - 8, $rect.T - 8, $rect.R - $rect.L + 16, $rect.B - $rect.T + 16) }
          $press = { [G]::RClick($px, $py) }
        }
        if (-not $rect) {
          # The first time: where it opens.
          & $press; $null = MenuWin 5; Start-Sleep -Milliseconds 1500
          $all = @([W]::Tops('#32768') | Where-Object { [G]::IsWindowVisible($_) }); $menuNow = if ($what -eq 'submenu') { $all | Where-Object { $_ -ne $menu } | Select-Object -First 1 } else { $all | Select-Object -First 1 }
          if ($menuNow) { $rect = Rect $menuNow; Log "M $what opens at $($rect.L),$($rect.T),$($rect.R),$($rect.B)" } else { Log "M $what did not open"; break }
        } else {
          if ((Opening "$an $what" $i $press $rect)) { $bad += $i }
          if (@([W]::Tops('#32768')).Count) { $opened++ }
        }
        CloseMenus; Start-Sleep -Milliseconds 300
      }
      Check "M $($what), $($an): never its frame without what is in it" ($opened -eq $Times -and $bad.Count -eq 0) "opened $opened of $Times; the frame alone in $($bad.Count): $($bad -join ', '); whole after $(($script:Whole | Sort-Object)[[int][math]::Floor($script:Whole.Count / 2)]) ms in the middle"
      # Seen on a PC with a graphics card; on a test box, where Windows draws no border around the menu, the log says that it waited.
      if (-not $anim -and [Environment]::OSVersion.Version.Build -ge 22000) { $held = (HeldLines) - $held; Check "M $($what), $($an): its window waited until it was drawn" ($held -ge $Times) "$held windows for $($Times + 1) openings" }
    }
  } }
  [Fp]::Menus($effects); Pf settings set menuStyle compact | Out-Null
}

if ($Part -match 'S') {
  Case 'S the settings beside the list'
  Pf fence create --title Third --rect "$(D 760),$(D 120),$(D 300),$(D 200)" | Out-Null; Start-Sleep -Milliseconds 800
  $ok = PfSettings
  Js "document.querySelector('[data-page=fences]').click()" | Out-Null; Start-Sleep -Milliseconds 900
  $ids = @{}; foreach ($f in @(PfJson fence list)) { if ($f) { $ids[$f.title] = $f.id } }
  function RowAt($t, $part) { return PageRect "#fenceList .fence-row[data-id=""$($ids[$t])""] $part" }
  $b = PageRect '#fenceBody'; $sw = Rect ([G]::FindWindowW($script:PageClass, [NullString]::Value)); $x = $b.x + (D 10); $y = $sw.T + (D 150); $w = [math]::Min($b.w - (D 20), $sw.R - $b.x - (D 40)); $h = $sw.B - $y - (D 40)
  $n = RowAt 'Alpha' '.name'; [G]::Click($n.cx, $n.cy); Start-Sleep -Milliseconds 900
  foreach ($what in 'a fence ticked and unticked', 'another fence picked') {
    $bad = @(); $least = 1e9
    for ($i = 1; $i -le $Times; $i++) {
      $p = if ($what -match 'ticked') { RowAt 'Other' '.box' } elseif ($i % 2) { RowAt 'Third' '.name' } else { RowAt 'Alpha' '.name' }
      [G]::MoveTo($p.cx, $p.cy); Start-Sleep -Milliseconds 500; $still = [Fp]::Spread([Px]::Grab($x, $y, $w, $h))
      RecStart $x $y $w $h; [G]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); [G]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 600; RecStop
      $f = $Fr; $spread = @($f | ForEach-Object { [math]::Round([Fp]::Spread($_), 1) }); $rest = [math]::Round([math]::Min($still, [Fp]::Spread([Px]::Grab($x, $y, $w, $h))), 1)
      $odd = @(for ($k = 0; $k -lt $f.Count; $k++) { if ($spread[$k] -lt $rest * 0.25) { $k } })
      $low = ($spread | Measure-Object -Minimum).Minimum; $least = [math]::Min($least, $low / $rest)
      Log "S $what $($i): $($f.Count) pictures, spread at rest $rest, least $low; empty at $((@($odd | ForEach-Object { $($Ti[$_]) }) -join ', ')) ms"
      if ($i -eq 1) { ShowFrames "s-$($what -replace '\W', '-')-first" @(0, [array]::IndexOf($spread, $low)) }
      if ($odd.Count) { $bad += $i; if ($bad.Count -le 2) { ShowFrames "s-$($what -replace '\W', '-')-$i" $odd } }
      Start-Sleep -Milliseconds 300
    }
    Check "S $($what): the settings are never empty" ($ok -and $bad.Count -eq 0) "empty or nearly so in $($bad.Count) of $($Times): $($bad -join ', '); the least that showed: $([math]::Round($least * 100)) % of the rest"
  }
}

Case 'cleanup'
[Anim]::Set($AnimWas)
PfQuit
