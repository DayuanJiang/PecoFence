# GitHub #298 (feedback #304): the rolled-up row of a fence whose opacity is 全透明 is transparent
# too. At rest the title, the item count and the arrow stand on the wallpaper; the glass comes
# when the pointer is on the row, also with 鼠标移入时保持透明; a fence of another opacity keeps
# its glass rolled up. On 0.5.6 the rolled row always had its glass (five checks fail
# there). --var Side=before|after names the pictures (pic-*.png in shots).
Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @'
using System; using System.Drawing; using System.Drawing.Imaging; using System.Runtime.InteropServices;
public static class Rc {
  static int[] Pixels(Bitmap b) {
    var d = b.LockBits(new Rectangle(0, 0, b.Width, b.Height), ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
    var a = new int[b.Width * b.Height]; Marshal.Copy(d.Scan0, a, 0, a.Length); b.UnlockBits(d); return a;
  }
  // How many pixels of two grabs of one region differ by more than 24 (R + G + B).
  public static int Diff(Bitmap a, Bitmap b) {
    var pa = Pixels(a); var pb = Pixels(b); int n = 0;
    for (int i = 0; i < pa.Length && i < pb.Length; i++) {
      int x = pa[i], y = pb[i];
      int d = Math.Abs(((x >> 16) & 255) - ((y >> 16) & 255)) + Math.Abs(((x >> 8) & 255) - ((y >> 8) & 255)) + Math.Abs((x & 255) - (y & 255));
      if (d > 24) n++;
    }
    return n;
  }
}
'@
if (-not (Get-Variable Side -ErrorAction SilentlyContinue) -or -not $Side) { $Side = 'after' }
# The fence stands at 300,160, 420 wide; its title row is 36 high. Mid: the part of the row
# between the title's text and the count, where a transparent row shows the wallpaper alone.
function Row() { return [Px]::Grab(300, 160, 420, 36) }
function Mid() { return [Px]::Grab(460, 164, 150, 28) }
function Pic($name) { $b = [Px]::Grab(240, 120, 560, 150); $b.Save("$PfShots\pic-$name-$Side.png"); $b.Dispose() }
function Rest() { ParkMouse 1300 700; Start-Sleep -Milliseconds 900 }
function OnRow() { [G]::MoveTo(500, 178); Start-Sleep -Milliseconds 200; [G]::MoveTo(510, 178); Start-Sleep -Milliseconds 900 }
Case 'setup'
CloseWindows
[Anim]::Set($true)
$files = @('报告.txt', '预算.txt', '会议记录.txt' | ForEach-Object { DeskFile $_ })
PfStart -Lang zh-CN
ClearFences | Out-Null
Rest
$bareRow = Row; $bareMid = Mid
Pf fence create --title 工作文档 --rect '300,160,420,260' | Out-Null
Start-Sleep -Seconds 2
foreach ($f in $files) { Pf item move $f --to 工作文档 | Out-Null }
Pf fence set 工作文档 opacity transparent | Out-Null
Start-Sleep -Seconds 2
Rest
$openMid = Mid
Check 'open and fully transparent, the title row shows the wallpaper at rest' ([Rc]::Diff($bareMid, $openMid) -lt 20) "$([Rc]::Diff($bareMid, $openMid)) of 4200 px of the middle of the row differ from the wallpaper"
Pic 'open'

Case 'A rolled up at rest: the title on the wallpaper, no glass'
Pf fence roll 工作文档 | Out-Null; Start-Sleep -Milliseconds 1800
Rest
$mid = [Rc]::Diff($bareMid, (Mid)); $row = [Rc]::Diff($bareRow, (Row))
Pic 'rolled-rest'
Check 'A the middle of the rolled row is the wallpaper' ($mid -lt 20) "$mid of 4200 px differ from the wallpaper"
Check 'A the title, the count and the arrow are there' ($row -gt 60 -and $row -lt 3000) "$row of 15120 px of the row differ from the wallpaper"

Case 'B under the pointer the glass comes, and goes again'
OnRow
$mid = [Rc]::Diff($bareMid, (Mid))
Pic 'rolled-pointer'
Check 'B the pointer on the rolled row brings the glass' ($mid -gt 2000) "$mid of 4200 px differ from the wallpaper"
Rest
$mid = [Rc]::Diff($bareMid, (Mid))
Check 'B the pointer gone, the row is the wallpaper again' ($mid -lt 20) "$mid of 4200 px differ"

Case 'C 鼠标移入时保持透明 does not hide a rolled row from the pointer'
Pf fence set 工作文档 transparentOnHover true | Out-Null; Start-Sleep -Milliseconds 1000
Rest
$rest = [Rc]::Diff($bareMid, (Mid))
OnRow
$mid = [Rc]::Diff($bareMid, (Mid))
Check 'C at rest the row is the wallpaper, under the pointer it has its glass' ($rest -lt 20 -and $mid -gt 2000) "at rest $rest, under the pointer $mid of 4200 px differ"
Rest
Pf fence unroll 工作文档 | Out-Null; Start-Sleep -Milliseconds 1800
[G]::MoveTo(500, 300); Start-Sleep -Milliseconds 200; [G]::MoveTo(510, 300); Start-Sleep -Milliseconds 900
$mid = [Rc]::Diff($bareMid, (Mid))
Check 'C the open fence stays clear under the pointer, as the switch says' ($mid -lt 20) "$mid of 4200 px of the title row differ with the pointer in the fence"
Pf fence set 工作文档 transparentOnHover false | Out-Null; Start-Sleep -Milliseconds 800

Case 'D another opacity keeps its glass rolled up'
Pf fence set 工作文档 opacity default | Out-Null; Start-Sleep -Milliseconds 1200
Pf fence roll 工作文档 | Out-Null; Start-Sleep -Milliseconds 1800
Rest
$mid = [Rc]::Diff($bareMid, (Mid))
Check 'D at 默认 the rolled row has its glass at rest' ($mid -gt 2000) "$mid of 4200 px differ from the wallpaper"
Pf fence unroll 工作文档 | Out-Null; Start-Sleep -Milliseconds 1500
Pf fence set 工作文档 opacity transparent | Out-Null; Start-Sleep -Milliseconds 1200

Case 'E rolled by a double-click on its title, with the pointer on it'
DoubleClick 500 178; Start-Sleep -Milliseconds 1800
$rolled = (FenceGet 工作文档).rolledUp
$mid = [Rc]::Diff($bareMid, (Mid))
Rest
$gone = [Rc]::Diff($bareMid, (Mid))
Check 'E the glass shows while the pointer is still on the row and fades when it leaves' ($rolled -and $mid -gt 2000 -and $gone -lt 20) "rolled=$rolled, with the pointer $mid, after it left $gone of 4200 px differ"
Check 'no error in the log' (@(PfLogErrors).Count -eq 0) "$(@(PfLogErrors).Count)"
[Anim]::Set($false)
