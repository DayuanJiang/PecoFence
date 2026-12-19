# Feedback #327: 「不透明度」 set to 「全透明」 in the fence options looked like 「默认」.
# Settings › 「栅栏」 puts a ring around the fence it edits, and a ringed fence kept its plate:
# for as long as the window was open, a fully transparent fence showed the default plate at rest,
# in the very window where its opacity is chosen. Now only the desktop selection (a marquee over
# fences) holds the plate. A plain grey wallpaper, so a see-through fence's body is that grey.
# 0.5.5 and 0.5.6: the checks B2 and B4 fail.
Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @'
using System; using System.Drawing; using System.Drawing.Imaging; using System.Runtime.InteropServices;
public static class Wp {
  // Percent of a grab's pixels that are the grey wallpaper (128 each, give or take 3).
  public static int Grey(Bitmap b) {
    var d = b.LockBits(new Rectangle(0, 0, b.Width, b.Height), ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
    var a = new int[b.Width * b.Height]; Marshal.Copy(d.Scan0, a, 0, a.Length); b.UnlockBits(d);
    int n = 0;
    foreach (int p in a) if (Math.Abs(((p >> 16) & 255) - 128) <= 3 && Math.Abs(((p >> 8) & 255) - 128) <= 3 && Math.Abs((p & 255) - 128) <= 3) n++;
    return n * 100 / a.Length;
  }
}
'@
# The fence stands at 440,200, 320 x 300. Body: its lower part, under the one row of icons.
function Body() { $b = [Px]::Grab(470, 390, 260, 80); $n = [Wp]::Grey($b); $b.Dispose(); return $n }
function Pic($name) { $b = [Px]::Grab(400, 160, 400, 380); $b.Save("$PfShots\pic-$name.png"); $b.Dispose() }
function Rest() { [G]::MoveTo(200, 700); Start-Sleep -Milliseconds 150; [G]::MoveTo(206, 704); Start-Sleep -Milliseconds 1500 }
function OnFence() { [G]::MoveTo(590, 430); Start-Sleep -Milliseconds 150; [G]::MoveTo(596, 434); Start-Sleep -Milliseconds 1200 }
function SelLine() { $l = @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match '\] selection=' }) | Select-Object -Last 1; if ("$l" -match '(selection=.*?\]) (ringed=.*?\])') { return "$($Matches[1]) $($Matches[2])" }; return '' }

Case 'setup'
CloseWindows
GreyWallpaper
$files = @('报告.txt', '预算.txt', '会议.txt' | ForEach-Object { DeskFile $_ })
PfStart -Lang zh-CN -Script (DumpScript 400 12)
ClearFences | Out-Null
Pf settings set themeStyle fluent | Out-Null
Pf fence create --title 工作 --rect '440,200,320,300' | Out-Null
Start-Sleep -Seconds 2
foreach ($f in $files) { Pf item move $f --to 工作 | Out-Null }
Rest
$plate = Body
Pf fence set 工作 opacity transparent | Out-Null; Start-Sleep -Milliseconds 800
Rest
$clear = Body
Check 'A at rest: 默认 has its plate, 全透明 shows the wallpaper' ($plate -lt 20 -and $clear -ge 98) "grey wallpaper in the body: 默认 $plate %, 全透明 $clear %"
Pf fence set 工作 opacity default | Out-Null; Start-Sleep -Milliseconds 800

Case 'B the fence options open on the fence'
[G]::RClick(700, 470); Start-Sleep -Milliseconds 1200
MenuPick '栅栏选项' | Out-Null
$sw = WaitWin 'PecoFence.Settings' 15
Start-Sleep -Seconds 4
Rest
$ring = SelLine
Check 'B1 the options window is open and the fence it edits has the ring' ($sw -ne [IntPtr]::Zero -and $ring -match 'selection=\[\] ringed=\["工作"\]' -and (Body) -lt 20) "window=$sw $ring body=$(Body) % grey"
Pf fence set 工作 opacity transparent | Out-Null; Start-Sleep -Milliseconds 1200
Rest
$open = Body
Pic 'options-open-transparent'
Check 'B2 全透明 picked with the options open: the fence is see-through at rest' ($open -ge 98) "$open % of the body is the wallpaper (the window is still open: $([G]::IsWindowVisible($sw)))"
OnFence
$under = Body
Check 'B3 the pointer on the fence brings its plate' ($under -lt 20) "$under % of the body is the wallpaper under the pointer"
Rest
$left = Body
Check 'B4 the pointer gone, it is see-through again' ($left -ge 98) "$left % of the body is the wallpaper"
Pf fence set 工作 opacity clear | Out-Null; Start-Sleep -Milliseconds 1200
Rest
$thin = Body
Pf fence set 工作 opacity transparent | Out-Null; Start-Sleep -Milliseconds 1200
Check 'B5 更透明 keeps a plate with the options open' ($thin -lt 20) "$thin % of the body is the wallpaper at 更透明"
[L]::PostMessageW($sw, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
Start-Sleep -Seconds 2
Rest
Check 'B6 the window closed: see-through, no ring' ((Body) -ge 98 -and (SelLine) -match 'ringed=\[\]') "$(Body) % of the body is the wallpaper; $(SelLine)"

Case 'C a marquee on the desktop selects the fence: its plate and ring show'
DragTo 410 170 800 540 12
Start-Sleep -Milliseconds 800
Rest
$sel = SelLine; $held = Body
Pic 'selected'
Check 'C1 the fully transparent fence in the desktop selection shows its plate' ($sel -match 'selection=\["工作"\]' -and $held -lt 20) "$sel body=$held % grey"
[G]::Click(200, 600); Start-Sleep -Milliseconds 800
Rest
Check 'C2 a click on the desktop ends the selection: see-through again' ((SelLine) -match 'selection=\[\] ringed=\[\]' -and (Body) -ge 98) "$(SelLine) body=$(Body) % grey"
