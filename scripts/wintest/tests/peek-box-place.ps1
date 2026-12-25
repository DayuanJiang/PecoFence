# Where the search box stands that opens with every Peek (打开速览时显示搜索框, on by default; linux.do 3135080): it
# covers no fence wherever the screen has room for it, and stands at its usual place, the upper middle, on a screen
# full of fences. Five desktops of Chinese fences:
#   N  a column of fences at each side: the usual place
#   U  the same and a fence in the upper middle: under that fence
#   R  a row of four fences along the top and two under it at the left: the free part at the right
#   F  fences side by side over the whole screen: the usual place, over them; Esc ends the Peek
#   L  「桌面」 arranged like the desktop, its loose icons reach the middle: beside them
# In each the free room is looked for by the steps themselves (every place on a grid of 6 px): where there is some
# beside the fences and the loose icons the box may cover nothing, else no fence where there is some beside those.
# Then a word is typed: the box stays on the screen and the list opens.
#   --var Part=NURFL               picks some
#   --var Size=1920x1080@150       another screen, run by tests/free-placement.sh --part NURFL --steps peek-box-place.ps1
#   --var Old=1                    a build without the setting: pictures only
if (-not $Part) { $Part = 'NURFL' }
$PeekBox = 1
trap { PfTrap $_; continue }
Add-Type @'
public static class Pb {
  // The first place where a box w x h, with room px from its top on the screen, stays gap px away from every one of
  // the rectangles (left, top, right, bottom each); null when there is none.
  public static int[] Free(int[] r, int l, int t, int right, int bottom, int w, int h, int room, int gap) {
    for (int y = t; y + room <= bottom; y += 6) for (int x = l; x + w <= right; x += 6) if (Covered(r, x - gap, y - gap, w + 2 * gap, h + 2 * gap) == 0) return new int[] { x, y };
    return null;
  }
  public static int Covered(int[] r, int x, int y, int w, int h) {
    int n = 0;
    for (int i = 0; i < r.Length; i += 4) if (x < r[i + 2] && r[i] < x + w && y < r[i + 3] && r[i + 1] < y + h) n++;
    return n;
  }
}
'@
$Q = 1.0
if ($Size) {
  Case "the desktop at $Size"
  if ($Size -match '@(\d+)') { $Q = [int]$Matches[1] / 100 }
  Set-Content C:\pf\resize-want.txt $Size -Encoding ASCII
  for ($k = 0; $k -lt 150 -and (Test-Path C:\pf\resize-want.txt); $k++) { Start-Sleep -Seconds 1 }
  Start-Sleep -Seconds 6
}
Add-Type -AssemblyName System.Windows.Forms
$wa = [Windows.Forms.Screen]::PrimaryScreen.WorkingArea
$DipW = [int]($wa.Width / $Q); $DipH = [int]($wa.Height / $Q)
$tag = "$($wa.Width)x$([Windows.Forms.Screen]::PrimaryScreen.Bounds.Height)@$([int]($Q * 100))"
function S($v) { return [int][math]::Round($v * $Q) }

Case 'setup'
CloseWindows
[G]::SystemParametersInfoW(0x14, 0, 'C:\Windows\Web\Wallpaper\Windows\img0.jpg', 3) | Out-Null
$made = New-Object Collections.Generic.List[string]
function Thing($n) {
  $p = Join-Path $PfDesk $n
  if ($n -like '*.lnk') {
    $exe = @{ '画图' = 'mspaint.exe'; '记事本' = 'notepad.exe'; '任务管理器' = 'taskmgr.exe'; '写字板' = 'write.exe'; '截图工具' = 'SnippingTool.exe'; '计算器' = 'calc.exe' }[[IO.Path]::GetFileNameWithoutExtension($n)]
    # Under a plain name first: the shell object writes no Chinese name on an English Windows.
    $s = (New-Object -ComObject WScript.Shell).CreateShortcut("$env:TEMP\pb.lnk"); $s.TargetPath = "$env:WINDIR\System32\$exe"; $s.Save()
    Move-Item -LiteralPath "$env:TEMP\pb.lnk" $p -Force
  } elseif ($n -match '\.') { Set-Content -LiteralPath $p $n -Encoding UTF8 } else { New-Item -ItemType Directory -Force $p | Out-Null }
  $made.Add($p); return $p
}
$groups = [ordered]@{
  '工作文档' = @('第四季度预算表.txt', '会议纪要.txt', '项目周报.txt', '客户名单.txt', '合同扫描件', '出差报销.txt')
  '常用软件' = @('画图.lnk', '记事本.lnk', '任务管理器.lnk', '计算器.lnk', '写字板.lnk')
  '学习资料' = @('英语单词.txt', '读书笔记.txt', '课程表.txt', '公开课视频', '考试大纲.txt')
  '照片' = @('旅行照片', '家庭聚会', '证件照', '壁纸收藏')
  '合同与发票' = @('租房合同.txt', '十一月发票.txt', '采购合同.txt', '付款记录.txt')
  '项目资料' = @('需求说明.txt', '设计稿', '测试数据', '上线清单.txt')
  '待办事项' = @('本周待办.txt', '购物清单.txt', '体检预约.txt')
  '下载' = @('安装包', '电子书', '字体文件')
}
if (PfAlive) { PfQuit }
Get-ChildItem -LiteralPath $PfDesk -ErrorAction SilentlyContinue | Where-Object { $_.Name -match '^零散文件 ' } | Remove-Item -Force -ErrorAction SilentlyContinue
PfStart -Lang 'zh-CN'
Pf settings set featureTips false | Out-Null
Start-Sleep -Seconds 3
Pf fence set 桌面 desktopLayout true | Out-Null
Pf fence set 桌面 freePlacement true | Out-Null
$on = "$(Pf settings get peek.showSearch)".Trim()
if (-not $Old) { Check 'the box comes with a Peek on a fresh configuration' ($on -match 'true') "peek.showSearch=$on" }

# The fences of one desktop: title, x, y, width, height in DIPs, each with its files. The ones of the desktop before go.
function Desk($fences) {
  ClearFences | Out-Null
  $titles = @($fences | ForEach-Object { $_[0] })
  foreach ($g in $groups.Keys) {
    foreach ($n in $groups[$g]) { if ($titles -contains $g) { Thing $n | Out-Null } else { Remove-Item -LiteralPath (Join-Path $PfDesk $n) -Recurse -Force -ErrorAction SilentlyContinue } }
  }
  Start-Sleep -Seconds 3
  foreach ($f in $fences) {
    Pf fence create --title $f[0] --rect "$($wa.X + (S $f[1])),$($wa.Y + (S $f[2])),$(S $f[3]),$(S $f[4])" | Out-Null
    Pf item move @($groups[$f[0]] | ForEach-Object { Join-Path $PfDesk $_ }) --to $f[0] | Out-Null
  }
  Start-Sleep -Seconds 2
}
$letter = "$env:TEMP\给王经理的说明.txt"
function BoxRect() { $h = [G]::FindWindowW('PecoFence.PeekSearch', [NullString]::Value); if ($h -eq [IntPtr]::Zero -or -not [G]::IsWindowVisible($h)) { return $null }; return (Rect $h) }
function Peeking() { $h = [G]::FindWindowW('PecoFence.PeekDimmer', [NullString]::Value); return ($h -ne [IntPtr]::Zero -and [G]::IsWindowVisible($h)) }
function Letter() {
  Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep -Milliseconds 300
  $t = $letter
  Set-Content -LiteralPath $t @('王经理：', '', '附件是第四季度的预算表和会议纪要，请您过目。', '合同的扫描件我已经放进“合同扫描件”文件夹。', '', '如果时间方便，周四下午三点开会讨论。') -Encoding UTF8
  Start-Process notepad.exe -ArgumentList ('"' + $t + '"'); Start-Sleep -Seconds 2
  $n = [G]::FindWindowW('Notepad', [NullString]::Value)
  [L]::MoveWindow($n, $wa.X + (S ($DipW * 0.12)), $wa.Y + (S ($DipH * 0.1)), (S ($DipW * 0.76)), (S ($DipH * 0.72)), $true) | Out-Null; Start-Sleep -Milliseconds 400
  $r = Rect $n; [G]::Click([int](($r.L + $r.R) / 2), $r.T + (S 14)); Start-Sleep -Milliseconds 500
}
# The cells of 「桌面」's loose icons, 80 x 96 DIPs from the top left.
function Icons() {
  $r = @(); $cells = (FenceGet 桌面).desktopCells; $here = @(PfJson item list --fence 桌面 | ForEach-Object { $_.id })
  # (It keeps the cell of an icon that went into a fence, too.)
  if ($cells) { foreach ($p in @($cells.PSObject.Properties | Where-Object { $here -contains $_.Name })) { $x = $wa.X + (S (4 + 80 * $p.Value[0])); $y = $wa.Y + (S (4 + 96 * $p.Value[1])); $r += @($x, $y, ($x + (S 80)), ($y + (S 96))) } }
  return ,[int[]]$r
}
function Look($what, $name, $rects) {
  Case "$name $what, $tag"
  Letter
  PeekKey; Start-Sleep -Milliseconds 1500
  $p = @(($wa.Right - (S 30)), ($wa.Bottom - (S 12))); [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 700
  Crop "$name-$tag" 0 0 $wa.Width $wa.Bottom | Out-Null
  if ($Old) { [G]::Press(0x1B); Start-Sleep -Milliseconds 900; return }
  $b = BoxRect
  $bw = $b.R - $b.L; $bh = S 94
  $icons = Icons; $gap = [int][math]::Ceiling(4 * $Q)
  $covered = [Pb]::Covered($rects, $b.L, $b.T, $bw, $bh); $over = [Pb]::Covered($icons, $b.L, $b.T, $bw, $bh)
  $free = [Pb]::Free(($rects + $icons), $wa.X, $wa.Y, $wa.Right, $wa.Bottom, $bw, $bh, (S 298), $gap)
  $beside = [Pb]::Free($rects, $wa.X, $wa.Y, $wa.Right, $wa.Bottom, $bw, $bh, (S 298), $gap)
  $off = [int](($b.L + $b.R) / 2 - ($wa.Left + $wa.Right) / 2); $mid = [math]::Abs($off) -le 2
  $inside = $b.L -ge $wa.Left -and $b.R -le $wa.Right -and $b.T -ge $wa.Top -and $b.T + $bh -le $wa.Bottom
  $where = "box at $($b.L),$($b.T) $($bw)x$bh, covers $covered of $($rects.Count / 4) fences and $over of $($icons.Count / 4) loose icons; room beside all of them at $(if ($free) { $free -join ',' } else { 'no place' }), beside the fences at $(if ($beside) { $beside -join ',' } else { 'no place' }); $off px from the middle"
  if ($free) { Check 'the empty box covers nothing: there is room for it' ($inside -and $covered -eq 0 -and $over -eq 0) $where }
  elseif ($beside) { Check 'the empty box covers no fence: there is room beside them' ($inside -and $covered -eq 0) $where }
  else { Check 'no room anywhere: the box stands in the upper middle' ($inside -and $mid -and $b.T -lt $wa.Y + 0.4 * $wa.Height) $where }
  if ($name -eq 'N') { Check 'no fence in the way: the box stands in the middle, or less than an icon beside it' ([math]::Abs($off) -le (S 80)) $where }
  Pf peek start --search 合同 | Out-Null; Start-Sleep -Milliseconds 1200
  $b2 = BoxRect; $txt = [M]::BoxText()
  Crop "$name-$tag-typed" 0 0 $wa.Width $wa.Bottom | Out-Null
  Check 'with a word typed the box and its list are on the screen' ($txt -eq '合同' -and $b2.L -ge $wa.Left -and $b2.R -le $wa.Right -and $b2.B -le $wa.Bottom) "'$txt' at $($b2.L),$($b2.T) to $($b2.R),$($b2.B)"
  [G]::Press(0x1B); Start-Sleep -Milliseconds 900
  Check 'Esc ends the Peek' (-not (Peeking)) "peek=$(Peeking)"
}
function Plates($titles) { $r = @(); foreach ($t in $titles) { $w = (FenceGet $t).windowRect; $r += @($w.x, $w.y, ($w.x + $w.w), ($w.y + $w.h)) }; return ,[int[]]$r }

# Two columns at the sides; the middle of the desktop is free.
$c = 300; $half = [int](($DipH - 48) / 2)
$sides = @(@('工作文档', 16, 16, $c, $half), @('学习资料', 16, (32 + $half), $c, $half), @('常用软件', ($DipW - 16 - $c), 16, $c, $half), @('照片', ($DipW - 16 - $c), (32 + $half), $c, $half))
if ($Part -match 'N') { Desk $sides; Look 'a column of fences at each side' 'N' (Plates @($sides | ForEach-Object { $_[0] })) }
if ($Part -match 'U') {
  $mw = [math]::Min(560, $DipW - 2 * $c - 64)
  $d = $sides + , @('合同与发票', [int](($DipW - $mw) / 2), [int]($DipH * 0.17), $mw, 190)
  Desk $d; Look 'a fence in the upper middle' 'U' (Plates @($d | ForEach-Object { $_[0] }))
}
if ($Part -match 'R') {
  $q4 = [int](($DipW - 80) / 4); $h1 = [int]($DipH * 0.33)
  $d = @(); $i = 0
  foreach ($g in '工作文档', '常用软件', '学习资料', '照片') { $d += , @($g, (16 + $i * ($q4 + 16)), 16, $q4, $h1); $i++ }
  $d += , @('合同与发票', 16, (32 + $h1), $q4, $h1); $d += , @('项目资料', (32 + $q4), (32 + $h1), $q4, $h1)
  Desk $d; Look 'a row along the top and two under it' 'R' (Plates @($d | ForEach-Object { $_[0] }))
}
if ($Part -match 'F') {
  $q4 = [int](($DipW - 80) / 4)
  $d = @(); $i = 0
  foreach ($g in $groups.Keys) { $d += , @($g, (16 + ($i % 4) * ($q4 + 16)), (16 + [math]::Floor($i / 4) * ($half + 16)), $q4, $half); $i++ }
  Desk $d; Look 'fences over the whole screen' 'F' (Plates @($d | ForEach-Object { $_[0] }))
}
if ($Part -match 'L') {
  # As many loose files as reach into the middle: columns of 80 x 96 DIPs down from the top left.
  $rows = [int][math]::Floor(($DipH - 4) / 96); $cols = [int][math]::Ceiling(($DipW / 2 - 100) / 80)
  Desk @(, @('常用软件', ($DipW - 16 - $c), 16, $c, $half))
  $have = @(PfJson item list --fence 桌面).Count
  for ($i = $have; $i -lt $rows * $cols; $i++) { Thing ('零散文件 {0:00}.txt' -f $i) | Out-Null }
  Start-Sleep -Seconds 5
  Look "$(@(PfJson item list --fence 桌面).Count) loose icons down to the middle" 'L' (Plates @('常用软件'))
}

Case 'end'
Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force
Check 'no error in the log' (@(PfLogErrors).Count -eq 0) "$(@(PfLogErrors) | Select-Object -First 3)"
PfQuit
$made.Add($letter)
foreach ($p in $made) { Remove-Item -LiteralPath $p -Recurse -Force -ErrorAction SilentlyContinue }