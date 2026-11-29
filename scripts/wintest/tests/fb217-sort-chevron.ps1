# Feedback #217: in the details view the sort chevron of 修改日期 and 大小 pointed the other way
# than File Explorer's. A first click on those headers shows the newest / the largest first in
# both programs; Explorer marks that order with a chevron that points down, PecoFence showed
# one that points up (and the other way round after the second click). 名称 and 类型 were right.
# These steps put the same three files into an Explorer window and into a folder fence, both in
# details view, click each header once and once more in both, and compare: the order of the
# files and where the chevron points (read from the pixels above the header captions).
#   run.sh tests/fb217-sort-chevron.ps1        about 2 minutes, release build
Add-Type -ReferencedAssemblies System.Drawing @'
using System; using System.Drawing; using System.Drawing.Imaging; using System.Runtime.InteropServices;
public static class Chev217 {
  static int Lum(int c) { return (((c >> 16) & 255) * 299 + ((c >> 8) & 255) * 587 + (c & 255) * 114) / 1000; }
  // Where the small chevron in this strip of a header points: "up", "down" or "none", with the
  // box of its ink. Ink: pixels thr or more away from their row's median brightness. A chevron
  // that points up has its tip in the top row of the box and its two ends in the bottom row.
  public static string Dir(Bitmap b, int thr) {
    var d = b.LockBits(new Rectangle(0, 0, b.Width, b.Height), ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
    var px = new int[b.Width * b.Height]; Marshal.Copy(d.Scan0, px, 0, px.Length); b.UnlockBits(d);
    int w = b.Width, h = b.Height; var ink = new bool[w * h];
    int l = w, t = h, r = -1, bt = -1;
    for (int y = 0; y < h; y++) {
      var row = new int[w]; for (int x = 0; x < w; x++) row[x] = Lum(px[y * w + x]);
      var s = (int[])row.Clone(); Array.Sort(s); int med = s[w / 2];
      for (int x = 0; x < w; x++) if (Math.Abs(row[x] - med) >= thr) { ink[y * w + x] = true; if (x < l) l = x; if (x > r) r = x; if (y < t) t = y; if (y > bt) bt = y; }
    }
    if (r < 0 || r - l < 4 || r - l > 16 || bt - t < 2) return "none box=" + l + "," + t + "," + r + "," + bt;
    // Spread of the ink (leftmost to rightmost) in the top and the bottom row of the box.
    Func<int, int> spread = y => { int a = -1, z = -1; for (int x = l; x <= r; x++) if (ink[y * w + x]) { if (a < 0) a = x; z = x; } return a < 0 ? 0 : z - a + 1; };
    int top = spread(t), bottom = spread(bt);
    return (top < bottom ? "up" : top > bottom ? "down" : "none") + " box=" + l + "," + t + "," + r + "," + bt + " top=" + top + " bottom=" + bottom;
  }
}
'@
function ChevronAt($name, $x, $y, $w, $h, $thr) {
  $b = [Px]::Grab($x, $y, $w, $h); $b.Save("$PfShots\$name.png")
  $d = [Chev217]::Dir($b, $thr); $b.Dispose()
  Log "chevron $name at $x,$y $w x $h : $d"
  return ($d -split ' ')[0]
}

Case 'setup'
CloseWindows
GreyWallpaper
$Dir = 'C:\pf\sort217'
Remove-Item $Dir -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $Dir | Out-Null
# name, bytes, date: by name a b c, newest first c a b, largest first b a c. By type a b c in
# both programs: Explorer sorts the type's name (Configuration settings, Text Document, Text
# Document, then the file name), PecoFence the extension (ini, log, txt).
foreach ($f in @(@('a-mid.ini', 2000, '2023-05-01'), @('b-big.log', 90000, '2021-03-01'), @('c-small.txt', 10, '2025-08-01'))) {
  $p = Join-Path $Dir $f[0]
  [IO.File]::WriteAllBytes($p, (New-Object byte[] $f[1]))
  (Get-Item $p).LastWriteTime = [datetime]$f[2]
}
$Files = @('a-mid', 'b-big', 'c-small')
$Cols = @(@('Date', '\bDate\b'), @('Size', '\bSize\b'), @('Type', '\bType\b'), @('Name', '\bName\b'))

# ---- File Explorer: the reference
Case 'File Explorer'
Start-Process explorer.exe $Dir
$ew = $null
for ($k = 0; $k -lt 40 -and -not $ew; $k++) { Start-Sleep -Milliseconds 300; $ew = @((New-Object -ComObject Shell.Application).Windows()) | Where-Object { try { $_.Document.Folder.Self.Path -eq $Dir } catch { $false } } | Select-Object -First 1 }
Check 'the Explorer window opened' ($null -ne $ew) "window=$($ew.HWND)"
[L]::MoveWindow([IntPtr]$ew.HWND, 40, 60, 1000, 420, $true) | Out-Null
$ew.Document.CurrentViewMode = 4
$ew.Document.SortColumns = 'prop:System.ItemNameDisplay;'
Start-Sleep -Seconds 3
# The files in the order the window shows them (UI Automation list items, top to bottom).
function ExplorerOrder() {
  $li = New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::ControlTypeProperty, [Windows.Automation.ControlType]::ListItem)
  $rows = @([Windows.Automation.AutomationElement]::FromHandle([IntPtr]$ew.HWND).FindAll([Windows.Automation.TreeScope]::Descendants, $li))
  $named = @($rows | Where-Object { $n = $_.Current.Name; @($Files | Where-Object { $n -like "$_*" }).Count -gt 0 } | Sort-Object { $_.Current.BoundingRectangle.Y })
  return (@($named | ForEach-Object { ($_.Current.Name -split '\.')[0] }) -join ' ')
}
$Ref = @{}
$namePt = OcrFind '\bName\b' 200 100 840 160
$ex0 = if ($namePt) { $namePt[0] - 30 } else { 300 }
foreach ($c in $Cols) {
  foreach ($click in 1, 2) {
    $key = "$($c[0])$click"
    $pt = OcrFind $c[1] $ex0 100 (1040 - $ex0) 160
    if (-not $pt) { Check "Explorer: the $($c[0]) header was found" $false ''; continue }
    [G]::Click($pt[0], $pt[1]); Start-Sleep -Milliseconds 1200
    [G]::MoveTo(700, 440); Start-Sleep -Milliseconds 600
    $sc = "$($ew.Document.SortColumns)"
    $dirWord = if ($sc -match 'prop:-') { 'down' } else { 'up' }
    # The chevron sits at the top of the header cell, above the caption: its whole row.
    $seen = ChevronAt "explorer-$key" $ex0 ($pt[1] - 17) (1020 - $ex0) 10 30
    $Ref[$key] = @{ order = (ExplorerOrder); chevron = $dirWord }
    Log "Explorer $key SortColumns=$sc order=$($Ref[$key].order) chevron seen=$seen"
    Check "Explorer, $($c[0]) clicked $click time(s): its chevron points $dirWord (ascending is up)" ($seen -eq $dirWord) "SortColumns=$sc seen=$seen order=$($Ref[$key].order)"
  }
}
Shot 'explorer'
$ew.Quit(); Start-Sleep -Seconds 1

# ---- PecoFence
Case 'PecoFence'
PfStart
Start-Sleep -Seconds 6
ClearFences | Out-Null
Pf fence create --portal $Dir --title 'Sort217' --rect '300,150,640,260' | Out-Null
Pf fence set Sort217 layout details | Out-Null
Pf fence set Sort217 sort name | Out-Null
Start-Sleep -Seconds 3
$wr = (FenceGet 'Sort217').windowRect
function FenceOrder() { return (@(@(PfJson item list --fence Sort217) | Where-Object { $_ -and $_.name } | ForEach-Object { ($_.name -split '\.')[0] }) -join ' ') }
foreach ($c in $Cols) {
  foreach ($click in 1, 2) {
    $key = "$($c[0])$click"
    $pt = OcrFind $c[1] $wr.x ($wr.y + 30) $wr.w 40
    if (-not $pt) { Check "PecoFence: the $($c[0]) header was found" $false ''; continue }
    [G]::Click($pt[0], $pt[1]); Start-Sleep -Milliseconds 1200
    [G]::MoveTo($wr.x + 300, $wr.y + $wr.h + 60); Start-Sleep -Milliseconds 800
    $f = FenceGet 'Sort217'
    # The 8 px chevron sits flush with the top of the 28 px header, under the 36 px title row:
    # its first 6 rows hold nothing else (the captions and the dividers start lower).
    $seen = ChevronAt "pecofence-$key" ($wr.x + 4) ($wr.y + 36) ($wr.w - 8) 6 14
    $order = FenceOrder
    $want = $Ref[$key]
    Check "$($c[0]) clicked $click time(s): the files are in Explorer's order" ($order -eq $want.order) "PecoFence '$order' Explorer '$($want.order)' sort=$($f.sort) reverse=$($f.reverse)"
    Check "$($c[0]) clicked $click time(s): the chevron points $($want.chevron) as in Explorer" ($seen -eq $want.chevron) "PecoFence $seen Explorer $($want.chevron)"
  }
}
Shot 'pecofence'
Pf fence delete Sort217 | Out-Null
PfQuit
Remove-Item $Dir -Recurse -Force -ErrorAction SilentlyContinue
