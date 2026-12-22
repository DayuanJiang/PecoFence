# 图标名称字号 (settings set labelSize small|normal|large|extraLarge; feedback #239, #391): the size of the
# item names in every fence. Seven fences: icons with 2, 1 and 3 name lines and a list and a details view,
# all with 自动高度, one of a fixed height, and 「桌面」 arranged like the desktop.
#   A  标准 set by hand changes no pixel; 小, 大, 特大: the names' ink gets shorter or taller, each fence with
#      自动高度 grows by its rows times its name lines times what a line grew, list and details rows by theirs,
#      the fixed one keeps its rect; back to 标准 every fence is pixel for pixel what it was; an unknown word is
#      refused; a restart keeps 特大; the name box of F2 fits the larger text and renames.
#   W  Windows' own icon font at 18 px (what 文本大小 150 % makes of it): the steps multiply it, and a theme
#      file's labelFontSize as well.
#   P  pictures only: the same fences at each step (P-<step>.png), for a before and after.
#   --var Part=...    default AW
#   --var Scale=150   at 150 %, run by tests/free-placement.sh --part A --steps name-size.ps1
if (-not $Part) { $Part = 'AW' }
trap { PfTrap $_; continue }
Add-Type -ReferencedAssemblies System.Drawing @'
using System; using System.Drawing; using System.Drawing.Imaging; using System.Runtime.InteropServices;
public static class Ns {
  static int Lum(int c) { return (((c >> 16) & 255) * 299 + ((c >> 8) & 255) * 587 + (c & 255) * 114) / 1000; }
  static int[] Px(Bitmap b) {
    var d = b.LockBits(new Rectangle(0, 0, b.Width, b.Height), ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
    var a = new int[b.Width * b.Height]; Marshal.Copy(d.Scan0, a, 0, a.Length); b.UnlockBits(d); return a;
  }
  // The last column in which a pixel departs from its row's median brightness by thr: how wide the text is.
  public static int InkWide(Bitmap b, int thr) {
    int w = b.Width, best = 0; var px = Px(b); var row = new int[w]; var s = new int[w];
    for (int y = 0; y < b.Height; y++) {
      for (int x = 0; x < w; x++) row[x] = Lum(px[y * w + x]);
      Array.Copy(row, s, w); Array.Sort(s); int med = s[w / 2];
      for (int x = w - 1; x > best; x--) if (Math.Abs(row[x] - med) >= thr) { best = x; break; }
    }
    return best;
  }
  // How many pixels differ by more than by (R + G + B). Two starts of PecoFence draw the plate's edge a
  // shade of 1 or 2 apart here and there: 12 leaves that out, text and icons differ by far more.
  public static int Diff(Bitmap a, Bitmap b, int by) {
    if (a.Width != b.Width || a.Height != b.Height) return -1;
    var x = Px(a); var y = Px(b); int n = 0;
    for (int i = 0; i < x.Length; i++) {
      int d = 0; for (int s = 0; s <= 16; s += 8) d += Math.Abs(((x[i] >> s) & 255) - ((y[i] >> s) & 255));
      if (d > by) n++;
    }
    return n;
  }
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] struct LF {
    public int h, w, esc, ori, weight; public byte italic, under, strike, charset, outp, clip, quality, pitch;
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string face;
  }
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool SystemParametersInfoW(uint a, uint n, ref LF v, uint f);
  // The height of Windows' icon font; -1 keeps it. Everybody is told of the change.
  public static int IconFont(int px) {
    var f = new LF(); SystemParametersInfoW(0x001F, (uint)Marshal.SizeOf(typeof(LF)), ref f, 0); int was = f.h;
    if (px != -1) { f.h = -px; SystemParametersInfoW(0x0022, (uint)Marshal.SizeOf(typeof(LF)), ref f, 3); }
    return -was;
  }
}
'@
if (-not $Scale) { $Scale = 100 }
$Q = [int]$Scale / 100
function S($v) { return [int]($v * $Q) }
if ($Scale -ne 100) {
  Case "the desktop at $Scale %"
  Set-Content C:\pf\resize-want.txt "$(S 1600)x$(S 900)@$Scale" -Encoding ASCII
  for ($k = 0; $k -lt 150 -and (Test-Path C:\pf\resize-want.txt); $k++) { Start-Sleep -Seconds 1 }
  Start-Sleep -Seconds 6
}

Case 'setup'
CloseWindows
GreyWallpaper
$names = '季度总结报告与下半年工作计划安排', '预算表', '会议纪要', '旅行照片合集'
function Mine() { return @(Get-ChildItem -LiteralPath $PfDesk -ErrorAction SilentlyContinue | Where-Object { $_.Name -match '^[1-7] ' }) }
Mine | Remove-Item -Force -ErrorAction SilentlyContinue
$views = [ordered]@{
  '两行名称' = @(1, 40, 40, 360, 200, 'icons', 2, $true)
  '一行名称' = @(2, 440, 40, 360, 200, 'icons', 1, $true)
  '三行名称' = @(3, 840, 40, 360, 200, 'icons', 3, $true)
  '列表' = @(4, 40, 330, 360, 220, 'list', 2, $true)
  '详细信息' = @(5, 440, 330, 480, 220, 'details', 2, $true)
  '固定高度' = @(6, 960, 330, 360, 180, 'icons', 2, $false)
}
foreach ($v in $views.Values) { foreach ($n in $names) { Set-Content -LiteralPath (Join-Path $PfDesk "$($v[0]) $n.txt") 'name size' -Encoding UTF8 } }
foreach ($n in '合同扫描件', '读书笔记') { Set-Content -LiteralPath (Join-Path $PfDesk "7 $n.txt") 'loose' -Encoding UTF8 }
PfStart -Lang 'zh-CN'
Pf settings set featureTips false | Out-Null
Start-Sleep -Seconds 3
ClearFences | Out-Null
foreach ($t in $views.Keys) {
  $v = $views[$t]
  Pf fence create --title $t --rect "$(S $v[1]),$(S $v[2]),$(S $v[3]),$(S $v[4])" | Out-Null
  Pf item move @($names | ForEach-Object { Join-Path $PfDesk "$($v[0]) $_.txt" }) --to $t | Out-Null
  Pf fence set $t sort name | Out-Null
  Pf fence set $t layout $v[5] | Out-Null
  Pf fence set $t labelLines $v[6] | Out-Null
  Pf fence set $t autoHeight "$($v[7])".ToLower() | Out-Null
}
Pf fence set 桌面 desktopLayout true | Out-Null
Start-Sleep -Seconds 2
function WR($t) { return (FenceGet $t).windowRect }
function Away() { ParkMouse 1450 800; Start-Sleep -Milliseconds 700 }
function Look($t) { $r = WR $t; return [Px]::Grab($r.x, $r.y, $r.w, $r.h) }
# How wide the longest name of the list stands (its rows start 44 px in, under the title).
function NameWide() { $r = WR '列表'; $b = [Px]::Grab($r.x + (S 44), $r.y + (S 42), $r.w - (S 60), $r.h - (S 50)); $n = [Ns]::InkWide($b, 60); $b.Dispose(); return $n }
function Size($step) { Pf settings set labelSize $step | Out-Null; Start-Sleep -Milliseconds 1500; Away }
function Heights() { $o = [ordered]@{}; foreach ($t in $views.Keys) { $o[$t] = (WR $t).h }; return $o }
function Txt($h) { return (($h.Keys | ForEach-Object { "$_ $($h[$_])" }) -join ', ') }
function FontLine() { $l = @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'fonts changed' }) | Select-Object -Last 1; if ("$l" -match 'size=([\d.]+)') { return [math]::Round([double]$Matches[1], 2) }; return 0 }
Away

if ($Part -match 'A') {
  Case 'A 标准 is what there was'
  $h0 = Heights; $wide0 = NameWide
  $was = @{}; foreach ($t in $views.Keys) { $was[$t] = Look $t }
  Check 'labelSize is normal by default' ((Pf settings get labelSize) -match 'normal') "$(Pf settings get labelSize)"
  Size 'normal'
  $d = @($views.Keys | ForEach-Object { [Ns]::Diff($was[$_], (Look $_), 0) })
  Check 'set by hand, 标准 changes no pixel of any fence' (@($d | Where-Object { $_ -ne 0 }).Count -eq 0) "pixels that differ: $($d -join ', ')"
  Shot 'ns-normal'
  $bad = Pf settings set labelSize huge
  Check 'an unknown size is refused' ("$bad" -match 'unknown variant|validation|invalid' -and (Pf settings get labelSize) -match 'normal') "$("$bad" -replace '\s+', ' ')"

  $lines = @{ '两行名称' = 2; '一行名称' = 1; '三行名称' = 3 }
    foreach ($step in 'small', 'large', 'extraLarge') {
    Case "A $step"
    Size $step
    $h = Heights; $wide = NameWide
    # What a name line grew by, from the fence with one line; its icons stand in one row.
    $grew = $h['一行名称'] - $h0['一行名称']
    $want = switch ($step) { 'small' { 0 } 'large' { S 4 } 'extraLarge' { S 8 } }
    Check "$($step): a name line is $want px taller, and each fence of icons grows by its lines" ($grew -eq $want -and @($lines.Keys | Where-Object { ($h[$_] - $h0[$_]) -ne $grew * $lines[$_] }).Count -eq 0) "before: $(Txt $h0); now: $(Txt $h)"
    $by = switch ($step) { 'small' { 10 / 12 } 'large' { 14 / 12 } 'extraLarge' { 16 / 12 } }
    Check "$($step): the names are $([math]::Round($by, 2)) times as large" ([math]::Abs($wide - $wide0 * $by) -le (S 4)) "the longest name of the list is $wide px wide, $wide0 at normal"
    $lg = $h['列表'] - $h0['列表']; $dg = $h['详细信息'] - $h0['详细信息']
    # Four rows and, in details, the header, each as much taller.
    Check "$($step): the rows of list and details grow alike" ($(if ($step -eq 'small') { $lg -eq 0 -and $dg -eq 0 } else { $lg -ge (S 8) -and [math]::Abs($dg - $lg * 5 / 4) -le 3 })) "list +$lg, details +$dg px"
    $f = FenceGet '固定高度'
    Check "$($step): a fence of a fixed height keeps its rect" ($f.windowRect.h -eq $h0['固定高度'] -and $f.windowRect.w -eq (S 360)) "$($f.windowRect.w) x $($f.windowRect.h), was $($h0['固定高度'])"
    Shot "ns-$step"
  }

  Case 'A the name box at extraLarge'
  $r = WR '两行名称'
  [G]::Click($r.x + (S 200), $r.y + (S 70)); Start-Sleep -Milliseconds 500
  [G]::Press(0x71); $box = WaitWin 'PecoFence.Rename' 3; Start-Sleep -Milliseconds 400
  $rr = Rect $box
  Shot 'ns-rename'
  Check 'F2 opens the name box over the name' ($box -ne [IntPtr]::Zero -and ($rr.B - $rr.T) -ge (S 24)) "name box $($rr.R - $rr.L) x $($rr.B - $rr.T)"
  [G]::Type('1 new name'); Start-Sleep -Milliseconds 300; [G]::Press(0x0D); Start-Sleep -Milliseconds 1200
  $there = @(PfJson item list --fence 两行名称 | Where-Object { $_.name -like '1 new name*' }).Count
  Check 'and Enter renames the icon' ($there -eq 1) "icons with the new name: $there"
  if ($there) { Get-ChildItem -LiteralPath $PfDesk | Where-Object { $_.Name -like '1 new name*' } | Rename-Item -NewName '1 会议纪要.txt'; Start-Sleep -Seconds 2 }

  Case 'A a restart'
  Away
  $big = Look '三行名称'; $hb = Heights
  PfQuit
  PfStart -Lang 'zh-CN'; Start-Sleep -Seconds 4; Away
  $d = [Ns]::Diff($big, (Look '三行名称'), 12)
  Check 'a restart keeps 特大' ($d -eq 0 -and (Txt (Heights)) -eq (Txt $hb)) "pixels that differ: $d; $(Txt (Heights))"

  Case 'A back to 标准'
  Size 'normal'
  $d = @($views.Keys | Where-Object { $_ -ne '两行名称' } | ForEach-Object { [Ns]::Diff($was[$_], (Look $_), 12) })
  Check 'every fence is what it was, pixel for pixel' (@($d | Where-Object { $_ -ne 0 }).Count -eq 0 -and (Txt (Heights)) -eq (Txt $h0)) "pixels that differ: $($d -join ', '); $(Txt (Heights))"
}

if ($Part -match 'W') {
  Case 'W Windows'' own icon font at 18 px'
  Size 'normal'
  $font = [Ns]::IconFont(18); Start-Sleep -Seconds 3
  $n = FontLine
  Check 'at 标准 the names are as large as Windows says' ($n -eq 18) "size=$n (it was $font)"
  Size 'large'; $n = FontLine
  Check '大 is 14/12 of it' ($n -eq 21) "size=$n"
  Shot 'ns-windows-18-large'
  [Ns]::IconFont($font) | Out-Null; Start-Sleep -Seconds 3
  $n = FontLine
  Check 'Windows back at its size, 大 is 14/12 of that' ($n -eq [math]::Round($font * 14 / 12, 2)) "size=$n"

  Case 'W a theme file with labelFontSize 15'
  $themes = "$PfApp\config\themes"; New-Item -ItemType Directory -Force $themes | Out-Null
  [IO.File]::WriteAllText("$themes\names.json", '{ "base": "fluent", "labelFontSize": 15 }')
  Pf settings set customTheme names | Out-Null; Start-Sleep -Seconds 2
  $n = FontLine
  Check '大 is 14/12 of the theme file''s size' ($n -eq 17.5) "size=$n"
  Size 'normal'; $n = FontLine
  Check 'and at 标准 it is the theme file''s size' ($n -eq 15) "size=$n"
  Pf settings set customTheme null | Out-Null; Start-Sleep -Seconds 2
}

if ($Part -match 'P') {
  Case 'P pictures'
  foreach ($step in 'normal', 'small', 'large', 'extraLarge') {
    Size $step
    Crop "P-$step" 0 0 (S 1600) (S 860) | Out-Null
  }
}

Case 'end'
Pf settings set labelSize normal | Out-Null
PfQuit
Mine | Remove-Item -Force -ErrorAction SilentlyContinue
