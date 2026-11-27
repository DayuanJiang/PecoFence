# Feedback #230: a shortcut to a folder made with Windows' own menus shows up in a fence, on
# screen, while PecoFence hides the Windows desktop icons (the reporter saw it only after
# showing the Windows icons again). From a first-run layout:
#   S1 发送到 › 桌面快捷方式 from a folder (the SendTo entry's drop target, what the menu calls)
#   S2 the desktop menu's 新建 › 快捷方式 (the empty New shortcut.lnk plus Windows' wizard)
#   S3 the same as S1 once the fence the rules send shortcuts to holds 40 more and scrolls
#   S4 the same as S1 while that fence is rolled up (it stays rolled up: only logged)
# "Shows": the item is in a fence, the fence is not rolled up, and the place of its icon (where
# the fence is scrolled to) is inside the fence's window on screen. The first-run fence for
# programs and shortcuts is as tall as the icons the desktop had: on a box whose desktop has
# three shortcuts, the fourth is in a second row that 0.5.1 left below the fence's edge.
trap { PfTrap $_; continue }
Add-Type @'
using System; using System.Runtime.InteropServices;
[ComImport, Guid("43826d1e-e718-42ee-bc55-a1e261c37bfe"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface IShellItemQ { [PreserveSig] int BindToHandler(IntPtr pbc, [In] ref Guid bhid, [In] ref Guid riid, out IntPtr ppv); }
[StructLayout(LayoutKind.Sequential)] public struct PTQ { public int x; public int y; }
[ComImport, Guid("00000122-0000-0000-C000-000000000046"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface IDropTargetQ {
  [PreserveSig] int DragEnter(IntPtr pDataObj, uint keys, PTQ pt, ref uint effect);
  [PreserveSig] int DragOver(uint keys, PTQ pt, ref uint effect);
  [PreserveSig] int DragLeave();
  [PreserveSig] int Drop(IntPtr pDataObj, uint keys, PTQ pt, ref uint effect);
}
public static class SendToQ {
  [DllImport("shell32.dll", CharSet=CharSet.Unicode, PreserveSig=false)]
  static extern void SHCreateItemFromParsingName(string path, IntPtr pbc, [In] ref Guid riid, [MarshalAs(UnmanagedType.Interface)] out IShellItemQ item);
  // What Explorer's Send to menu does: the SendTo entry's drop target takes the item's data object.
  public static string Drop(string target, string src) {
    var iid = typeof(IShellItemQ).GUID; IShellItemQ t, s;
    SHCreateItemFromParsingName(target, IntPtr.Zero, ref iid, out t);
    SHCreateItemFromParsingName(src, IntPtr.Zero, ref iid, out s);
    Guid sfui = new Guid("3981e225-f559-11d3-8e3a-00c04f6837d5"), dob = new Guid("b8c0bd9f-ed24-455c-83e6-d5390c4fe8c4");
    Guid iidDt = new Guid("00000122-0000-0000-C000-000000000046"), iidDo = new Guid("0000010e-0000-0000-C000-000000000046");
    IntPtr pdt, pdo;
    int h1 = t.BindToHandler(IntPtr.Zero, ref sfui, ref iidDt, out pdt);
    int h2 = s.BindToHandler(IntPtr.Zero, ref dob, ref iidDo, out pdo);
    if (h1 != 0 || h2 != 0) return "bind failed " + h1.ToString("X") + " " + h2.ToString("X");
    var dt = (IDropTargetQ)Marshal.GetObjectForIUnknown(pdt);
    uint eff = 7; var pt = new PTQ();
    dt.DragEnter(pdo, 1, pt, ref eff); eff = 7;
    int h4 = dt.Drop(pdo, 1, pt, ref eff);
    return "drop=" + h4.ToString("X") + " eff=" + eff;
  }
}
'@
$ShSrc = "$PfRun\fb230"
$DeskLink = @(Get-ChildItem -LiteralPath "$env:APPDATA\Microsoft\Windows\SendTo" -Force -ErrorAction SilentlyContinue | Where-Object { $_.Extension -eq '.DeskLink' } | Select-Object -First 1)
function ShClean() { Get-ChildItem -LiteralPath $PfDesk -Force -ErrorAction SilentlyContinue | Where-Object { $_.Name -like 'Zq*' -or $_.Name -like 'New shortcut*' } | Remove-Item -Force -ErrorAction SilentlyContinue }
function ShNew($before) { return @(Get-ChildItem -LiteralPath $PfDesk -Force | Where-Object { $before -notcontains $_.Name -and $_.Extension -eq '.lnk' } | ForEach-Object { $_.Name }) | Select-Object -First 1 }
function ShNames() { return @(Get-ChildItem -LiteralPath $PfDesk -Force | ForEach-Object { $_.Name }) }
# Where a desktop file's icon is and whether it is on screen.
function ShSeen($leaf) {
  $it = @(PfJson item list) | Where-Object { $_ -and $_.fileName -eq $leaf } | Select-Object -First 1
  if (-not $it -or -not $it.fenceTitle) { return @{ seen = $false; why = "'$leaf' is in no fence" } }
  $f = FenceGet $it.fenceTitle
  $wr = $f.windowRect
  $where = "in '$($it.fenceTitle)' (by $($it.assignedBy), rule '$($it.rule)')"
  if ($f.rolledUp) { return @{ seen = $false; why = "$where, which is rolled up"; fence = $it.fenceTitle } }
  if (-not $wr) { return @{ seen = $false; why = "$where, which has no window on screen"; fence = $it.fenceTitle } }
  $scroll = 0
  if ($f.desktopLayout) { $pt = ItemPt $it.fenceTitle $it.name }
  else {
    $order = @(@(PfJson item list --fence $it.fenceTitle) | Where-Object { $_ -and $_.fileName } | ForEach-Object { $_.fileName })
    $pt = CellPt $it.fenceTitle ([array]::IndexOf($order, $leaf))
    # Where the fence is scrolled to (its dump line), once the glide is over.
    Start-Sleep -Milliseconds 900
    $scroll = [int][double](DumpVal (DumpOf $it.fenceTitle 3) 'scroll')
    $pt = @($pt[0], ($pt[1] - $scroll))
  }
  $where = "$where, scrolled by $scroll"
  $inside = $pt -and $pt[0] -ge $wr.x -and $pt[0] -le $wr.x + $wr.w -and $pt[1] - 20 -ge $wr.y + 36 -and $pt[1] + 20 -le $wr.y + $wr.h
  $cls = if ($pt) { [W]::RootClassAt($pt[0], $pt[1]) } else { '' }
  return @{ seen = ($inside -and $cls -eq 'PecoFence.Fence'); fence = $it.fenceTitle; why = "$where, icon at $($pt -join ',') in the window $($wr.x),$($wr.y) $($wr.w)x$($wr.h) (window there: $cls)" }
}
function ShSendTo($folder) {
  $before = ShNames
  $r = [SendToQ]::Drop($DeskLink.FullName, $folder)
  $leaf = $null
  for ($k = 0; $k -lt 32 -and -not $leaf; $k++) { Start-Sleep -Milliseconds 250; $leaf = ShNew $before }
  Start-Sleep -Milliseconds 1500
  Log "send to: $r -> '$leaf'"
  return $leaf
}
function ShLayout() { return ((@(PfJson fence list) | Where-Object { $_ -and $_.id } | ForEach-Object { "$($_.title) [$($_.kind)] $($_.windowRect.x),$($_.windowRect.y) $($_.windowRect.w)x$($_.windowRect.h) items=$(@($_.items).Count) rolled=$($_.rolledUp)" }) -join ' | ') }

Case 'setup: a first run'
CloseWindows
ShClean
Remove-Item -Recurse -Force $ShSrc -ErrorAction SilentlyContinue
foreach ($d in 'Zq 文件夹一', 'Zq 文件夹二', 'Zq 文件夹三', 'Zq 文件夹四') { New-Item -ItemType Directory -Force "$ShSrc\$d" | Out-Null }
PfStart -Script (DumpScript 300 14) -Lang 'zh-CN'
Start-Sleep -Seconds 4
ParkMouse 700 700
Log "first-run fences: $(ShLayout)"
Log "rules: $((@((PfJson rule list).list) | ForEach-Object { "$($_.name) -> $($_.target)" }) -join '; ')"
Check 'Windows has the Send to entry and its icons are hidden' ($DeskLink.Count -eq 1 -and -not [W]::IconsVisible()) "entry: $($DeskLink.Name); Windows icons shown=$([W]::IconsVisible())"

Case 'S1 发送到 › 桌面快捷方式 from a folder'
$l1 = ShSendTo "$ShSrc\Zq 文件夹一"
$s = ShSeen $l1
Shot 'S1'
Check 'S1 the shortcut shows in a fence' ($l1 -and $s.seen) "'$l1' $($s.why)"
$target = $s.fence

Case 'S2 the desktop menu''s 新建 › 快捷方式'
$before = ShNames
$empty = Join-Path $PfDesk 'New shortcut.lnk'
[IO.File]::WriteAllBytes($empty, (New-Object byte[] 0))
Start-Process rundll32.exe -ArgumentList "appwiz.cpl,NewLinkHere $empty"
$wiz = [IntPtr]::Zero
# The wizard's first start on a box takes up to 20 s.
for ($k = 0; $k -lt 120 -and $wiz -eq [IntPtr]::Zero; $k++) {
  Start-Sleep -Milliseconds 250
  foreach ($h in [W]::Tops('NativeHWNDHost')) { if ([W]::Title($h) -match 'Create Shortcut|创建快捷方式') { $wiz = $h } }
}
if ($wiz -ne [IntPtr]::Zero) {
  Start-Sleep -Milliseconds 800
  [G]::Type("$ShSrc\Zq 文件夹二"); Start-Sleep -Milliseconds 500
  [G]::Press(0x0D); Start-Sleep -Milliseconds 1500
  [G]::Press(0x0D); Start-Sleep -Milliseconds 2500
}
$l2 = @(Get-ChildItem -LiteralPath $PfDesk -Force | Where-Object { $before -notcontains $_.Name -and $_.Extension -eq '.lnk' -and $_.Length -gt 0 } | ForEach-Object { $_.Name }) | Select-Object -First 1
$s = if ($l2) { ShSeen $l2 } else { @{ seen = $false; why = "no shortcut was made (wizard window $wiz; desktop: $((ShNames) -join ', '))" } }
Shot 'S2'
Check 'S2 the shortcut shows in a fence' ($l2 -and $s.seen) "'$l2' $($s.why)"
Get-Process rundll32 -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowTitle -match 'Create Shortcut|创建快捷方式' } | Stop-Process -Force
ParkMouse 700 700

Case 'S3 发送到 › 桌面快捷方式 while the fence the rules send it to is full'
# Program shortcuts until the fence scrolls.
$sh = New-Object -ComObject WScript.Shell
$exes = @(Get-ChildItem "$env:WINDIR\System32\*.exe" | Select-Object -First 40)
$i = 0
foreach ($e in $exes) { $i++; $lnk = $sh.CreateShortcut((Join-Path $PfDesk ('Zq prog {0:d2}.lnk' -f $i))); $lnk.TargetPath = $e.FullName; $lnk.Save() }
Start-Sleep -Seconds 4
$f = FenceGet $target
Log "S3 '$target' now: items=$(@(@(PfJson item list --fence $target) | Where-Object { $_ -and $_.fileName }).Count) window $($f.windowRect.w)x$($f.windowRect.h) fit=$($f.fit | ConvertTo-Json -Compress) autoHeight=$($f.autoHeight)"
$l3 = ShSendTo "$ShSrc\Zq 文件夹三"
$s = ShSeen $l3
Shot 'S3'
Check 'S3 the shortcut shows in a fence' ($l3 -and $s.seen) "'$l3' $($s.why); fence overflow=$((FenceGet $target).fit.overflow)"

Case 'S4 发送到 › 桌面快捷方式 while that fence is rolled up'
Pf fence roll $target | Out-Null
Start-Sleep -Seconds 2
$l4 = ShSendTo "$ShSrc\Zq 文件夹四"
$s = ShSeen $l4
Shot 'S4'
Log "S4 '$l4' $($s.why)"
Check 'S4 the shortcut is in that fence, which stays rolled up' ($l4 -and $s.fence -eq $target -and (FenceGet $target).rolledUp) "'$l4' $($s.why)"
Pf fence unroll $target | Out-Null

Case 'cleanup'
ShClean
Remove-Item -Recurse -Force $ShSrc -ErrorAction SilentlyContinue
