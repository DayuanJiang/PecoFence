# Feedback #213: how long Delete takes, from the key to the icon gone.
#   --var Part=PF   with PecoFence: an icon in a plain fence and an icon of the desktop fence, each
#                   with the Recycle Bin as it is and with many items in it (--var Bins=0,20000)
#   --var Part=WIN  Windows' own desktop icon, PecoFence not running (the time to compare with)
# Every row goes to shots\delete.tsv: case, bin items, file gone ms, icon starts to go ms, icon
# gone ms (median of the runs), ms per grab, the single runs and the app's log lines of one run.
# How the times are taken: [DL]::Watch grabs the icon's cell as fast as the box allows, presses
# Delete and notes when the file is gone from the folder (file), the first grab that differs
# from the picture before the key (first) and the last grab that differs from the grab before
# it (last). The icon deleted is the last one of its fence, so no neighbour moves into the cell.
trap { PfTrap $_; continue }
if (-not $Part) { $Part = 'PF' }
if (-not $Bins) { $Bins = '0,20000' }
if (-not $Runs) { $Runs = 4 }

Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @'
using System; using System.IO; using System.Diagnostics; using System.Drawing; using System.Drawing.Imaging;
using System.Runtime.InteropServices;
public static class DL {
  [StructLayout(LayoutKind.Sequential, Pack=8)] public struct INFO { public uint cb; public long size; public long items; }
  [DllImport("shell32.dll", CharSet=CharSet.Unicode)] static extern int SHQueryRecycleBinW(string root, ref INFO info);
  // How long Windows takes to count the Recycle Bin of a drive: "items=<n> ms=<time>".
  public static string BinCount(string root) {
    var i = new INFO(); i.cb = (uint)Marshal.SizeOf(typeof(INFO));
    var sw = Stopwatch.StartNew(); int hr = SHQueryRecycleBinW(root, ref i);
    return "hr=" + hr + " items=" + i.items + " ms=" + sw.Elapsed.TotalMilliseconds.ToString("F1");
  }
  static int[] Grab(int x, int y, int w, int h) {
    using (var b = new Bitmap(w, h, PixelFormat.Format32bppRgb)) {
      using (var g = Graphics.FromImage(b)) g.CopyFromScreen(x, y, 0, 0, new Size(w, h));
      var d = b.LockBits(new Rectangle(0, 0, w, h), ImageLockMode.ReadOnly, PixelFormat.Format32bppRgb);
      var a = new int[w * h]; Marshal.Copy(d.Scan0, a, 0, a.Length); b.UnlockBits(d); return a;
    }
  }
  static int Differ(int[] a, int[] b) {
    int n = 0;
    for (int i = 0; i < a.Length; i++) {
      int p = a[i], q = b[i]; if (p == q) continue;
      if (Math.Abs((p & 255) - (q & 255)) > 6 || Math.Abs(((p >> 8) & 255) - ((q >> 8) & 255)) > 6 || Math.Abs(((p >> 16) & 255) - ((q >> 16) & 255)) > 6) n++;
    }
    return n;
  }
  public static string Watch(int x, int y, int w, int h, string path, int ms, Action act) {
    var baseline = Grab(x, y, w, h); var prev = baseline;
    long first = -1, last = -1, gone = -1; int n = 0;
    long utc = DateTime.UtcNow.Ticks; var sw = Stopwatch.StartNew();
    act();
    while (sw.ElapsedMilliseconds < ms) {
      if (gone < 0 && !File.Exists(path)) gone = sw.ElapsedMilliseconds;
      var cur = Grab(x, y, w, h); long at = sw.ElapsedMilliseconds; n++;
      if (first < 0 && Differ(cur, baseline) >= 6) first = at;
      if (Differ(cur, prev) >= 6) last = at;
      prev = cur;
    }
    return "utc=" + utc + " file=" + gone + " first=" + first + " last=" + last + " per=" + (ms / Math.Max(1, n));
  }
}
'@

function DlMed($a) { $s = @($a | Sort-Object); if ($s.Count -eq 0) { return -1 }; return $s[[int][math]::Floor(($s.Count - 1) / 2)] }
function DlLogPos() { $p = PfLogPath; if (-not (Test-Path $p)) { return 0 }; $fs = [IO.File]::Open($p, 'Open', 'Read', 'ReadWrite'); $n = $fs.Length; $fs.Close(); return $n }
# The app's log lines after $pos that match $regex, as "+<ms after the key> text".
function DlLog($pos, $utc, $regex) {
  $p = PfLogPath; if (-not (Test-Path $p)) { return '' }
  $fs = [IO.File]::Open($p, 'Open', 'Read', 'ReadWrite'); $fs.Position = $pos
  $sr = New-Object IO.StreamReader($fs, [Text.Encoding]::UTF8); $t = $sr.ReadToEnd(); $sr.Close()
  $out = @()
  foreach ($l in @($t -split "\r?\n")) {
    if ($l -notmatch $regex) { continue }
    if ($l -match '^(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d+)Z\s+\w+\s+(.*)$') {
      $ts = [DateTime]::Parse($Matches[1] + 'Z', [Globalization.CultureInfo]::InvariantCulture, [Globalization.DateTimeStyles]::AdjustToUniversal)
      $out += "+$([int](($ts.Ticks - $utc) / 10000)) $($Matches[2] -replace '^pecofence\S* ', '')"
    }
  }
  return ($out -join ' ; ')
}
function DlVal($s, $k) { if ($s -match "\b$k=(-?\d+)") { return [int]$Matches[1] }; return -1 }
function DlClean() { Get-ChildItem -LiteralPath $PfDesk -Filter 'dl *' -ErrorAction SilentlyContinue | Remove-Item -Force -ErrorAction SilentlyContinue }
# What the measures sent to the Recycle Bin leaves it again (entries named "dl ..." only).
function DlBinClean() {
  $dir = RecycleDir
  foreach ($it in @((New-Object -ComObject Shell.Application).NameSpace(10).Items())) {
    if ($it.Name -notlike 'dl *') { continue }
    $r = "$($it.Path)"
    if ($r.StartsWith($dir, [StringComparison]::OrdinalIgnoreCase)) {
      $i = Join-Path $dir ('$I' + (Split-Path $r -Leaf).Substring(2))
      Remove-Item -LiteralPath $r, $i -Force -ErrorAction SilentlyContinue
    }
  }
}
function DlRow($case, $bin, $runs, $note) {
  $f = DlMed @($runs | ForEach-Object { DlVal $_ 'file' }); $a = DlMed @($runs | ForEach-Object { DlVal $_ 'first' }); $z = DlMed @($runs | ForEach-Object { DlVal $_ 'last' })
  $per = DlVal $runs[0] 'per'
  New-Item -ItemType Directory -Force $PfShots | Out-Null
  $tab = [char]9
  "$case$tab$bin$tab$f$tab$a$tab$z$tab$per$tab$(($runs | ForEach-Object { $_ -replace 'utc=\d+ ', '' }) -join ' | ')$tab$note" | Add-Content "$PfShots\delete.tsv" -Encoding UTF8
  Log "row: $case | bin=$bin | file=$f first=$a last=$z per=$per | $note"
  return @{ file = $f; first = $a; last = $z }
}
# One Delete of the icon at $pt whose file is $path: the icon is clicked, the pointer leaves, the
# cell is watched.
function DlOne($pt, $path) {
  [G]::Click($pt[0], $pt[1]); Start-Sleep -Milliseconds 500
  ParkMouse 1300 820; Start-Sleep -Milliseconds 500
  $r = [DL]::Watch($pt[0] - 38, $pt[1] - 34, 76, 92, $path, 3000, [Action] { [G]::Press(0x2E) })
  Log "watch $(Split-Path $path -Leaf): $r"
  Start-Sleep -Milliseconds 600
  return $r
}
# The place of a file's icon in a plain fence (the order the fence shows) or in the desktop fence.
function DlPt($fence, $file) {
  $items = @(@(PfJson item list --fence $fence) | Where-Object { $_ -and $_.fileName })
  $it = $items | Where-Object { $_.fileName -eq $file } | Select-Object -First 1
  if (-not $it) { Log "DlPt: '$file' is not in '$fence'"; return $null }
  if ($fence -eq $script:Inbox) { return (ItemPt $fence $it.name) }
  return (CellPt $fence ([array]::IndexOf(@($items | ForEach-Object { $_.fileName }), $file)))
}
function DlFill($n) {
  $dir = RecycleDir
  $had = [Th]::EmptyFill($dir)
  if ($n -gt 0) { [Th]::FillBin($dir, $PfDesk, $n) | Out-Null }
  Start-Sleep -Seconds 2
  $c = "$([DL]::BinCount('C:\')) | $([DL]::BinCount('C:\')) | $([DL]::BinCount('C:\'))"
  Log "bin filled with $n (removed $had before): Windows counts it: $c"
  return $c
}

function PartPF {
  trap { PfTrap $_; continue }
  Case 'PF setup'
  CloseWindows
  DlClean
  $bins = @($Bins -split ',' | ForEach-Object { [int]$_ })
  $per = [int]$Runs
  # Names in the order the fences show them; the last of each fence is deleted next.
  $fa = @(); $fd = @()
  foreach ($b in 0..($bins.Count - 1)) { foreach ($k in 1..$per) { $fa += ('dl a{0}{1:d2}.txt' -f $b, $k); $fd += ('dl d{0}{1:d2}.txt' -f $b, $k) } }
  foreach ($n in ($fa + $fd)) { DeskFile $n | Out-Null }
  PfStart -Lang 'zh-CN'
  Start-Sleep -Seconds 3
  ClearFences | Out-Null
  $script:Inbox = (@(PfJson fence list) | Where-Object { $_ -and $_.kind -eq 'inbox' } | Select-Object -First 1).title
  $r = FreeRect 420 330 700 80
  Pf fence create --title Alpha --rect "$($r[0]),$($r[1]),420,330" | Out-Null
  Start-Sleep -Seconds 1
  foreach ($n in $fa) { Pf item move "$PfDesk\$n" --to Alpha | Out-Null }
  Start-Sleep -Seconds 2
  $inA = @(@(PfJson item list --fence Alpha) | Where-Object { $_ -and $_.fileName -like 'dl a*' }).Count
  $inD = @(@(PfJson item list --fence $Inbox) | Where-Object { $_ -and $_.fileName -like 'dl d*' }).Count
  $f = FenceGet $Inbox
  Check 'PF the test files are in Alpha and in the desktop fence' ($inA -eq $fa.Count -and $inD -eq $fd.Count) "Alpha $inA of $($fa.Count), '$Inbox' $inD of $($fd.Count); desktopLayout=$($f.desktopLayout) freePlacement=$($f.freePlacement) icons hidden=$(-not [W]::IconsVisible())"
  Shot 'pf-setup'

  $bi = $bins.Count
  foreach ($bin in ($bins | Sort-Object -Descending)) {
    $bi--
    Case "PF Delete with $bin items in the Recycle Bin"
    $count = DlFill $bin
    foreach ($where in 'Alpha', $Inbox) {
      $runs = @(); $note = ''
      foreach ($k in $per..1) {
        $name = if ($where -eq 'Alpha') { 'dl a{0}{1:d2}.txt' -f $bi, $k } else { 'dl d{0}{1:d2}.txt' -f $bi, $k }
        $pt = DlPt $where $name
        if (-not $pt) { continue }
        $pos = DlLogPos
        $w = DlOne $pt (Join-Path $PfDesk $name)
        $runs += $w
        if (-not $note) { $note = DlLog $pos ([long]($w -replace '^utc=(\d+).*', '$1')) 'shell delete|Recycle Bin|desktop resynced|user delete' }
      }
      $case = if ($where -eq 'Alpha') { 'plain fence' } else { 'desktop fence' }
      $m = DlRow $case $bin $runs "bin count: $count ; log: $note"
      # 0.5.1 counted the Recycle Bin before the delete: 2 s with 20,000 items in it.
      Check "PF $case, $bin in the bin: the icon is gone within a second" ($m.file -ge 0 -and $m.last -ge 0 -and $m.last -le 1000) "file gone $($m.file) ms, icon starts to go $($m.first) ms, gone $($m.last) ms"
    }
  }
  Shot 'pf-end'
  Case 'PF cleanup'
  [Th]::EmptyFill((RecycleDir)) | Out-Null
  DlBinClean
  DlClean
}

function PartWIN {
  trap { PfTrap $_; continue }
  Case 'WIN setup: files on Windows own desktop'
  CloseWindows
  . C:\pf\kit\deskicons.ps1
  DlClean
  if (Get-Process pecofence -ErrorAction SilentlyContinue) { PfQuit }
  if (-not [W]::IconsVisible()) { [W]::ToggleIcons(); Start-Sleep -Seconds 2 }
  $bins = @($Bins -split ',' | ForEach-Object { [int]$_ })
  $per = [int]$Runs
  foreach ($k in 1..($per * $bins.Count)) { DeskFile ('dl w{0:d2}.txt' -f $k) | Out-Null }
  Start-Sleep -Seconds 3
  Shot 'win-setup'
  $left = $per * $bins.Count
  foreach ($bin in ($bins | Sort-Object -Descending)) {
    Case "WIN Delete with $bin items in the Recycle Bin"
    $count = DlFill $bin
    $runs = @()
    foreach ($k in 1..$per) {
      $name = 'dl w{0:d2}.txt' -f $left; $left--
      $o = [DeskIcons]::Origin() -split ','
      $pt = $null
      foreach ($l in [DeskIcons]::List()) {
        $q = $l -split '\|'; if ($q.Count -lt 3) { continue }
        if ($q[0] -match [regex]::Escape($name) -or $q[0] -match [regex]::Escape([IO.Path]::GetFileNameWithoutExtension($name)) + '\s*$') { $pt = @(([int]$o[0] + [int]$q[1].Trim() + 38), ([int]$o[1] + [int]$q[2].Trim() + 30)) }
      }
      if (-not $pt) { Log "WIN no icon for $($name): $(([DeskIcons]::List()) -join ' / ')"; continue }
      $runs += (DlOne $pt (Join-Path $PfDesk $name))
    }
    $m = DlRow 'Windows desktop' $bin $runs "bin count: $count"
    Check "WIN Windows desktop, $bin in the bin: the icon is gone" ($m.last -ge 0 -and $m.file -ge 0) "file gone $($m.file) ms, icon starts to go $($m.first) ms, gone $($m.last) ms"
  }
  Case 'WIN cleanup'
  [Th]::EmptyFill((RecycleDir)) | Out-Null
  DlBinClean
  DlClean
}

if ($Part -match 'PF') { PartPF }
if ($Part -match 'WIN') { PartWIN }
