# Owner round 2026-11-12, package glass-looks: three looks found on a PC with a GPU.
# Parts (run.sh --var Part=...):
#   R  a name box goes with the colour mode, light with dark text or dark with light text: an
#      item's box and the fence's title box, both modes over a light and a dark wallpaper, both
#      styles, 文字颜色 白色 / 黑色. The text keeps the colour of the name where that reads on the
#      field. (0.4.0 to 0.5.6: the field went with the colour of the name. The names in Liquid
#      Glass are white in light mode too since, and the box was a black block there.) The note
#      editor is only read and logged.
#   H  Liquid Glass with dark text (a bright plate): the hover fill shows, and a selected item
#      still looks different from a hovered one. Its white fill showed nothing on a bright plate.
#   S  the expanded scrollbar ends before the fence's rounded corner (Liquid Glass: 16 DIPs;
#      its lower arrow was cut by the corner).
# Default: all. The box draws Liquid Glass without a GPU, so H and S read the same fills and
# geometry here; how they look through the real lens is checked on a PC with a GPU.
if (-not $Part) { $Part = 'RHS' }
trap { PfTrap $_; continue }

Add-Type -ReferencedAssemblies System.Drawing @'
using System; using System.Collections.Generic; using System.Drawing; using System.Drawing.Imaging; using System.Runtime.InteropServices;
public static class GLook {
  static int[] Px(Bitmap b) {
    var d = b.LockBits(new Rectangle(0, 0, b.Width, b.Height), ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
    var px = new int[b.Width * b.Height]; Marshal.Copy(d.Scan0, px, 0, px.Length); b.UnlockBits(d);
    return px;
  }
  static int Lum(int c) { return (((c >> 16) & 255) * 299 + ((c >> 8) & 255) * 587 + (c & 255) * 114) / 1000; }
  static string Rgb(int c) { return ((c >> 16) & 255) + "," + ((c >> 8) & 255) + "," + (c & 255); }
  // A crop of text on a plate: the plate is the pixel of median brightness, the text the pixel
  // farthest from it; for text known to be white or black (side 1 or -1) the one farthest on that
  // side, because its edge can be farther on the other. "plate rgb|text rgb|plate brightness|text brightness".
  public static string Text(Bitmap b, int side) {
    var px = Px(b); var lum = new int[px.Length];
    for (int i = 0; i < px.Length; i++) lum[i] = Lum(px[i]);
    var sorted = (int[])lum.Clone(); Array.Sort(sorted);
    int med = sorted[sorted.Length / 2], plate = 0, ink = 0, near = 999, far = -1;
    for (int i = 0; i < px.Length; i++) {
      int diff = Math.Abs(lum[i] - med), to = side == 0 ? diff : side * (lum[i] - med);
      if (diff < near) { near = diff; plate = i; }
      if (to > far) { far = to; ink = i; }
    }
    return Rgb(px[plate]) + "|" + Rgb(px[ink]) + "|" + lum[plate] + "|" + lum[ink];
  }
  // A text box: its field is the most frequent colour, its text the pixel farthest from the
  // field. The caret is the field's colour inverted and counts as neither. Same format.
  public static string Box(Bitmap b) {
    var px = Px(b); var count = new Dictionary<int, int>();
    int field = 0, most = 0;
    foreach (int p in px) { int c = p & 0xFFFFFF, n; count.TryGetValue(c, out n); count[c] = ++n; if (n > most) { most = n; field = c; } }
    int fl = Lum(field), far = -1, text = field, caret = ~field & 0xFFFFFF;
    foreach (int p in px) { int c = p & 0xFFFFFF; if (c == caret) continue; int d = Math.Abs(Lum(c) - fl); if (d > far) { far = d; text = c; } }
    return Rgb(field) + "|" + Rgb(text) + "|" + fl + "|" + Lum(text);
  }
  // The lowest row (0 = top) where two crops differ by more than `thr` levels of brightness in
  // any pixel, or -1.
  public static int LastChangedRow(Bitmap a, Bitmap b, int thr) {
    var pa = Px(a); var pb = Px(b); int w = a.Width;
    for (int y = a.Height - 1; y >= 0; y--)
      for (int x = 0; x < w; x++)
        if (Math.Abs(Lum(pa[y * w + x]) - Lum(pb[y * w + x])) > thr) return y;
    return -1;
  }
}
'@

$GlWall = ''
function GlWallpaper($name) {
  if ($script:GlWall -eq $name) { return }
  $rgb = if ($name -eq 'light') { 236, 239, 243 } else { 18, 20, 26 }
  $bm = New-Object Drawing.Bitmap 32, 32; $gr = [Drawing.Graphics]::FromImage($bm); $gr.Clear([Drawing.Color]::FromArgb($rgb[0], $rgb[1], $rgb[2])); $gr.Dispose()
  $p = "$PfRun\wall-$name.bmp"; $bm.Save($p, [Drawing.Imaging.ImageFormat]::Bmp); $bm.Dispose()
  [G]::SystemParametersInfoW(0x14, 0, $p, 3) | Out-Null
  $script:GlWall = $name
  # PecoFence looks at the wallpaper every 5 seconds.
  Start-Sleep -Seconds 8
}
function GlRead($kind, $x, $y, $w, $h, $side = 0) {
  $b = [Px]::Grab([int]$x, [int]$y, [int]$w, [int]$h)
  $r = if ($kind -eq 'box') { [GLook]::Box($b) } else { [GLook]::Text($b, $side) }
  $b.Dispose()
  $p = $r -split '\|'
  return [pscustomobject]@{ Back = $p[0]; Ink = $p[1]; BackLum = [int]$p[2]; InkLum = [int]$p[3]; DarkText = ([int]$p[3] -lt [int]$p[2]); Text = "text $($p[1]) on $($p[0])" }
}
# The largest difference between two "r,g,b" colours in one channel.
function GlApart($a, $b) {
  $x = @($a -split ',' | ForEach-Object { [int]$_ }); $y = @($b -split ',' | ForEach-Object { [int]$_ })
  return [math]::Max([math]::Max([math]::Abs($x[0] - $y[0]), [math]::Abs($x[1] - $y[1])), [math]::Abs($x[2] - $y[2]))
}
function GlPark() { ParkMouse 1540 780; Start-Sleep -Milliseconds 500 }
function GlWin($t) { return (FenceGet $t).windowRect }
$GlDocs = '季度报告 2026.docx', '笔记.txt', 'a1 新年活动安排与分工.txt', 'README.md'
$GlScroll = @(1..14 | ForEach-Object { '滚动 {0:D2} 文件.txt' -f $_ })
$GlAll = $GlDocs + $GlScroll
function GlClean() { foreach ($n in $GlAll) { Remove-Item -LiteralPath (Join-Path $PfDesk $n) -Force -ErrorAction SilentlyContinue } }
# The name box that is open now, read with nothing selected in it (End).
function GlOpenBox($tag, $inset, $bottom) {
  $box = WaitWin 'PecoFence.Rename' 4
  if ($box -eq [IntPtr]::Zero) { return $null }
  Start-Sleep -Milliseconds 300
  [G]::Press(0x23); Start-Sleep -Milliseconds 400
  $r = Rect $box
  $q = GlRead 'box' ($r.L + $inset) ($r.T + $inset) ($r.R - $r.L - 2 * $inset) ($r.B - $r.T - $inset - $bottom)
  "$tag`t$($q.Text)`tbox $($r.L),$($r.T) $($r.R - $r.L)x$($r.B - $r.T)" | Add-Content "$PfShots\boxes.tsv" -Encoding UTF8
  return $q
}

Case 'setup'
CloseWindows
GlClean
$AnimWas = [Anim]::Get(); [Anim]::Set($true)
foreach ($n in $GlAll) { Set-Content -LiteralPath (Join-Path $PfDesk $n) -Value "glass looks $n" -Encoding UTF8 }
GlWallpaper 'light'
PfStart -Script @('sleep 3600000') -Lang 'zh-CN'
Start-Sleep -Seconds 2
ClearFences | Out-Null
Pf settings set featureTips false | Out-Null
Pf settings set themeStyle fluent | Out-Null
Pf fence create --title 文档 --rect '200,100,360,240' | Out-Null
Pf item move @($GlDocs | ForEach-Object { Join-Path $PfDesk $_ }) --to 文档 | Out-Null
Pf fence set 文档 sort name | Out-Null
Pf fence create --tool note --title 便签 --text "今天要做的事`n给安娜打电话" --rect '640,100,300,170' | Out-Null
Pf fence create --title 滚动 --rect '200,420,360,236' | Out-Null
Pf item move @($GlScroll | ForEach-Object { Join-Path $PfDesk $_ }) --to 滚动 | Out-Null
Pf fence set 滚动 sort name | Out-Null
Start-Sleep -Seconds 3
GlPark
Check 'the fences are there' (@(PfJson fence list | Where-Object { $_ -and $_.id }).Count -ge 4) "fences=$(@(PfJson fence list).Count)"

if ($Part -match 'R') {
  # One look: the item's name box, then the fence's title box, each against the text it covers.
  function GlBoxes($style, $mode, $wall, $label, [switch]$Note) {
    trap { PfTrap $_; continue }
    $tag = "$style-$mode-$wall-$label"
    Case "name boxes: $style style, $mode mode, $wall wallpaper, text colour $label"
    Pf settings set themeStyle $style | Out-Null
    Pf settings set theme $mode | Out-Null
    Pf settings set labelColor $label | Out-Null
    GlWallpaper $wall
    Start-Sleep -Milliseconds 1500
    $w = GlWin '文档'; $c = CellPt '文档' 1
    # Nothing selected: a click on the fence's empty lower part.
    [G]::Click(($w.x + $w.w - 40), ($w.y + $w.h - 30)); GlPark
    # (Liquid Glass writes white names on every wallpaper.)
    $known = @{ white = 1; black = -1 }[$label]; if ($style -eq 'liquidGlass' -and $label -eq 'auto') { $known = 1 }
    $name = GlRead 'text' ($c[0] - 36) ($c[1] + 28) 72 30 ([int]$known)
    $title = GlRead 'text' ($w.x + 12) ($w.y + 8) 120 22 ([int]$known)
    "$tag/name`t$($name.Text)" | Add-Content "$PfShots\boxes.tsv" -Encoding UTF8
    "$tag/title`t$($title.Text)" | Add-Content "$PfShots\boxes.tsv" -Encoding UTF8
    # The item's box (F2 on the selected item).
    [G]::Click($c[0], $c[1]); Start-Sleep -Milliseconds 400; GlPark
    [G]::Press(0x71)
    $q = GlOpenBox "$tag/item box" 3 6
    Crop "R-$tag-item" $w.x $w.y $w.w $w.h | Out-Null
    $dark = $mode -eq 'light'; $side = if ($dark) { 'dark' } else { 'light' }
    Check "the item's name box has $side text in $mode mode" ($q -and $q.DarkText -eq $dark) "name: $($name.Text); box: $(if ($q) { $q.Text } else { 'did not open' })"
    # The same colour as the name: a text colour with some transparency (Fluent's dark text) is
    # blended over the box's field there and over the plate here, hence the 32 levels of room.
    if ($name.DarkText -eq $dark) { Check "the item's name box has the name's own text colour" ($q -and (GlApart $q.Ink $name.Ink) -le 32) "name text $($name.Ink), box text $(if ($q) { $q.Ink } else { 'did not open' })" }
    Check "the item's name box has a field that $side text reads on" ($q -and (($q.BackLum -ge 128) -eq $dark) -and [math]::Abs($q.BackLum - $q.InkLum) -ge 120) "box: $(if ($q) { "$($q.Text), brightness $($q.InkLum) on $($q.BackLum)" } else { 'did not open' })"
    [G]::Press(0x1B); Start-Sleep -Milliseconds 500
    # The title's box (the fence menu's 重命名).
    [G]::RClick([int]($w.x + $w.w / 2), ($w.y + 14)); Start-Sleep -Milliseconds 700
    MenuPick '^重命名' (MenuWin 5) | Out-Null
    $q = GlOpenBox "$tag/title box" 2 2
    Crop "R-$tag-title" $w.x $w.y $w.w $w.h | Out-Null
    Check "the title's name box has $side text in $mode mode" ($q -and $q.DarkText -eq $dark) "title: $($title.Text); box: $(if ($q) { $q.Text } else { 'did not open' })"
    if ($title.DarkText -eq $dark) { Check "the title's name box has the title's own text colour" ($q -and (GlApart $q.Ink $title.Ink) -le 32) "title text $($title.Ink), box text $(if ($q) { $q.Ink } else { 'did not open' })" }
    Check "the title's name box has a field that $side text reads on" ($q -and (($q.BackLum -ge 128) -eq $dark) -and [math]::Abs($q.BackLum - $q.InkLum) -ge 120) "box: $(if ($q) { "$($q.Text), brightness $($q.InkLum) on $($q.BackLum)" } else { 'did not open' })"
    [G]::Press(0x1B); Start-Sleep -Milliseconds 500
    if ($Note) {
      # The note editor: read only (its look belongs to another change).
      $n = GlWin '便签'
      $text = GlRead 'text' ($n.x + 14) ($n.y + 42) 220 44
      [G]::Click(($n.x + 150), ($n.y + 120)); Start-Sleep -Milliseconds 300
      $ed = WaitWin 'PecoFence.NoteEdit' 4
      Start-Sleep -Milliseconds 500
      if ($ed -ne [IntPtr]::Zero) {
        $r = Rect $ed
        $q = GlRead 'box' ($r.L + 2) ($r.T + 2) ($r.R - $r.L - 24) ($r.B - $r.T - 4)
        Crop "R-$tag-note" $n.x $n.y $n.w $n.h | Out-Null
        "$tag/note editor`t$($q.Text)`tnote text before: $($text.Text)" | Add-Content "$PfShots\boxes.tsv" -Encoding UTF8
        Log "note editor, ${tag}: $($q.Text); the note's text before: $($text.Text)"
        [G]::Press(0x1B); Start-Sleep -Milliseconds 500
      }
    }
    GlPark
  }
  GlBoxes fluent dark light auto -Note
  GlBoxes fluent light light auto
  GlBoxes fluent light light white
  GlBoxes liquidGlass dark light auto
  GlBoxes fluent light dark auto -Note
  GlBoxes fluent dark dark auto
  GlBoxes fluent dark dark black
  GlBoxes liquidGlass light dark auto
  Pf settings set labelColor auto | Out-Null
}

if ($Part -match 'H') {
  function GlFill($tag, $p) {
    $b = [Px]::Grab(($p[0] - 33), ($p[1] - 27), 5, 5); $m = MeanRgb $b; $b.Dispose()
    Log "fill $tag = $($m -join ',')"
    "fill/$tag`t$($m -join ',')" | Add-Content "$PfShots\boxes.tsv" -Encoding UTF8
    return $m
  }
  function GlDelta($a, $b) { return [math]::Max([math]::Max([math]::Abs($a[0] - $b[0]), [math]::Abs($a[1] - $b[1])), [math]::Abs($a[2] - $b[2])) }
  function GlHover($mode, $wall) {
    trap { PfTrap $_; continue }
    Case "hover fill: Liquid Glass, $mode mode, $wall wallpaper"
    Pf settings set labelColor auto | Out-Null
    Pf settings set themeStyle liquidGlass | Out-Null
    Pf settings set theme $mode | Out-Null
    GlWallpaper $wall
    Start-Sleep -Milliseconds 1500
    $w = GlWin '文档'
    # Nothing selected: a click on the fence's empty lower part.
    [G]::Click(($w.x + $w.w - 40), ($w.y + $w.h - 30)); GlPark
    $p = CellPt '文档' 1
    $rest = GlFill "$mode/$wall rest" $p
    [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 700
    $hover = GlFill "$mode/$wall hover" $p
    Crop "H-$mode-$wall-hover" $w.x $w.y $w.w $w.h | Out-Null
    [G]::Click($p[0], $p[1]); GlPark
    $sel = GlFill "$mode/$wall selected" $p
    Crop "H-$mode-$wall-selected" $w.x $w.y $w.w $w.h | Out-Null
    # Another program's window in front: the selection takes its neutral look, a fill and a
    # ring. The ring is the pixel of a short row across the plate's left edge that is
    # farthest from the bare plate.
    $had = @(Get-Process notepad -ErrorAction SilentlyContinue | ForEach-Object { $_.Id })
    Start-Process notepad; Start-Sleep -Seconds 2
    $np = @(Get-Process notepad -ErrorAction SilentlyContinue | Where-Object { $had -notcontains $_.Id })
    foreach ($q in $np) { if ($q.MainWindowHandle -ne [IntPtr]::Zero) { [L]::MoveWindow($q.MainWindowHandle, 900, 470, 520, 300, $true) | Out-Null } }
    Start-Sleep -Milliseconds 900
    $idle = GlFill "$mode/$wall selected, another program in front" $p
    $row = [Px]::Grab(($p[0] - 46), $p[1], 14, 1); $ring = $idle; $far = -1
    foreach ($c in [Px]::Pixels($row)) {
      $rgb = @((($c -shr 16) -band 255), (($c -shr 8) -band 255), ($c -band 255)); $d = GlDelta $rgb $rest
      if ($d -gt $far) { $far = $d; $ring = $rgb }
    }
    $row.Dispose()
    "fill/$mode/$wall ring of that selection`t$($ring -join ',')" | Add-Content "$PfShots\boxes.tsv" -Encoding UTF8
    Crop "H-$mode-$wall-inactive" $w.x $w.y $w.w $w.h | Out-Null
    foreach ($q in $np) { Stop-Process -Id $q.Id -Force -ErrorAction SilentlyContinue }
    Start-Sleep -Milliseconds 500
    [G]::Click(($w.x + $w.w - 40), ($w.y + $w.h - 30)); GlPark
    Check "$mode mode over a $wall wallpaper: the hover fill shows (8 levels or more)" ((GlDelta $rest $hover) -ge 8) "rest $($rest -join ','), hover $($hover -join ','), difference $(GlDelta $rest $hover)"
    Check "$mode mode over a $wall wallpaper: a selected item differs from a hovered one" ((GlDelta $hover $sel) -ge 8) "hover $($hover -join ','), selected $($sel -join ','), difference $(GlDelta $hover $sel)"
    Check "$mode mode over a $wall wallpaper: a selected item differs from a hovered one while another program is in front (by its fill or its ring)" ([math]::Max((GlDelta $hover $idle), (GlDelta $hover $ring)) -ge 8) "hover $($hover -join ','), selected fill $($idle -join ',') (difference $(GlDelta $hover $idle)), its ring $($ring -join ',') (difference $(GlDelta $hover $ring))"
  }
  GlHover light light
  GlHover dark light
  GlHover dark dark
}

if ($Part -match 'S') {
  # The lowest row the expanded bar draws on, counted from the window's bottom edge: the rows
  # of the fence's bottom right corner that change when the pointer rests on the strip.
  function GlBarEnd($style, $need) {
    trap { PfTrap $_; continue }
    Case "scrollbar end: $style style"
    Pf settings set themeStyle $style | Out-Null
    # The style's own corners, 16 px in Liquid Glass (every fence has 8 px without a choice).
    Pf settings set fenceCorners followTheme | Out-Null
    # Dark mode over a light wallpaper: the bar's dark track shows clearly on the light plate.
    Pf settings set theme dark | Out-Null
    GlWallpaper 'light'
    Start-Sleep -Milliseconds 1500; GlPark
    Start-Sleep -Seconds 3
    $w = GlWin '滚动'
    $x = $w.x + $w.w - 16; $y = $w.y + $w.h - 60
    $rest = [Px]::Grab($x, $y, 16, 60)
    [G]::MoveTo(($w.x + $w.w - 6), ($w.y + 110)); Start-Sleep -Milliseconds 1500
    $wide = [Px]::Grab($x, $y, 16, 60)
    Crop "S-$style-corner" ($w.x + $w.w - 60) ($w.y + $w.h - 80) 70 90 | Out-Null
    $row = [GLook]::LastChangedRow($rest, $wide, 4)
    $gap = 59 - $row
    $rest.Dispose(); $wide.Dispose()
    "bar/$style`tlowest row of the bar $gap px above the fence's last row" | Add-Content "$PfShots\boxes.tsv" -Encoding UTF8
    Check "$style style: the expanded scrollbar ends $need px or more above the fence's bottom edge" ($row -ge 0 -and $gap -ge $need) "the bar's lowest row is $gap px above the fence's last row (corner radius $(if ($style -eq 'fluent') { 8 } else { 16 }) px)"
    GlPark
  }
  GlBarEnd liquidGlass 9
  GlBarEnd fluent 2
}

Case 'cleanup'
PfQuit
GlClean
GreyWallpaper
[Anim]::Set($AnimWas)
