# Windows' own boxes that PecoFence's helper shows are dark in dark mode, as File Explorer's are
# (GitHub #359, 0.5.6): the helper's process had not said that it may be dark, and the newer
# Windows 11 drew a dark title over a light box. Server 2025 has the dark boxes but keeps them
# switched off, so the steps read what every Windows shows: the menu of the box's own window
# (Alt+Space) is drawn in the mode of the process. And title and box have one tone, which fails
# on a Windows that draws dark boxes.
#   a folder deleted for good, a folder that is there already pasted, the bin emptied (--verb files),
#   属性 (properties), the folder picker (dialog), a file out of a zip pasted (drop)
# The mode is Windows' mode for apps, also when it changes while PecoFence runs and when
# PecoFence itself is dark (Windows' own mode dark, the one for apps light).
trap { PfTrap $_; continue }
Add-Type -AssemblyName System.Drawing
Add-Type -ReferencedAssemblies System.Drawing @'
using System; using System.Drawing; using System.Runtime.InteropServices;
public static class Dd {
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr SendMessageTimeoutW(IntPtr h, uint m, IntPtr w, string l, uint f, uint ms, out IntPtr r);
  public static void Said() { IntPtr r; SendMessageTimeoutW((IntPtr)0xffff, 0x1A, IntPtr.Zero, "ImmersiveColorSet", 2, 3000, out r); }
  // The mean brightness (0 to 255) of the rows from y0 to y1.
  public static int Lum(Bitmap b, int y0, int y1) { long n = 0, s = 0; for (int y = y0; y < y1; y += 2) for (int x = 8; x < b.Width - 8; x += 3) { var p = b.GetPixel(x, y); s += (p.R * 3 + p.G * 6 + p.B) / 10; n++; } return n == 0 ? -1 : (int)(s / n); }
}
'@
$DdKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize'
function DdWindows([int]$appsLight, [int]$windowsLight) {
  Set-ItemProperty $DdKey AppsUseLightTheme $appsLight -Type DWord; Set-ItemProperty $DdKey SystemUsesLightTheme $windowsLight -Type DWord
  [Dd]::Said(); Start-Sleep -Seconds 2
}
function DdBoxes() { return @(@([W]::Tops('#32770')) + @([W]::Tops('OperationStatusWindow')) | Where-Object { [W]::ProcOf($_) -eq 'pecofence-shell' -and [G]::IsWindowVisible($_) }) }
function DdBox($what, $dark, [scriptblock]$ask) {
  & $ask | Out-Null
  $h = [IntPtr]::Zero
  for ($k = 0; $k -lt 80 -and $h -eq [IntPtr]::Zero; $k++) { Start-Sleep -Milliseconds 100; $n = @(DdBoxes); if ($n.Count) { $h = $n[0] } }
  if ($h -eq [IntPtr]::Zero) { Check "$($what): the box comes" $false "in front: $(Fg)"; [G]::Press(0x1B); return }
  Start-Sleep -Milliseconds 900
  $r = Rect $h; $b = Crop ($what -replace '[^\w]+', '-') $r.L $r.T ($r.R - $r.L) ($r.B - $r.T)
  $title = [Dd]::Lum($b, 6, 28); $body = [Dd]::Lum($b, 40, ($b.Height - 8)); $b.Dispose()
  [G]::SetForegroundWindow($h) | Out-Null; Start-Sleep -Milliseconds 200; Chord 0x12 0x20; $m = MenuWin 3; $menu = -1
  if ($m -ne [IntPtr]::Zero) { Start-Sleep -Milliseconds 400; $r = Rect $m; $b = Crop "$($what -replace '[^\w]+', '-')-menu" $r.L $r.T ($r.R - $r.L) ($r.B - $r.T); $menu = [Dd]::Lum($b, 8, ($b.Height - 8)); $b.Dispose(); CloseMenus }
  $mode = if ($dark) { 'dark' } else { 'light' }
  Check "$($what): the box is $mode, as Windows' mode for apps" ($menu -ge 0 -and ($menu -lt 128) -eq $dark -and [Math]::Abs($title - $body) -lt 100) "'$([W]::Title($h))'; brightness of its window menu $menu, title $title, box $body"
  for ($k = 0; $k -lt 6 -and @(DdBoxes).Count; $k++) { [G]::SetForegroundWindow($h) | Out-Null; [G]::Press(0x1B); Start-Sleep -Milliseconds 700 }
}
$sh = New-Object -ComObject Shell.Application
$DdSrc = "$PfRun\src"
CloseWindows
New-Item -ItemType Directory -Force "$DdSrc\dd folder", "$PfDesk\dd folder" | Out-Null
Set-Content "$DdSrc\dd folder\in.txt" 'another text'; Set-Content "$PfDesk\dd folder\in.txt" 'x'; Set-Content -LiteralPath "$PfDesk\dd file.txt" 'x'
New-Item -ItemType Directory -Force "$PfRun\zip" | Out-Null; Set-Content "$PfRun\zip\dd file.txt" 'a text out of a zip'; Compress-Archive "$PfRun\zip\dd file.txt" "$DdSrc\dd.zip"
Set-Content -LiteralPath "$PfDesk\dd bin.txt" 'x'; Start-Sleep -Seconds 1; $sh.NameSpace($PfDesk).ParseName('dd bin.txt').InvokeVerb('delete')

Case 'dark mode'
DdWindows 0 0
PfStart; CloseNotice | Out-Null; Pf settings set featureTips false | Out-Null
ClearFences | Out-Null; foreach ($r in @(Rules)) { Pf rule remove $r.id | Out-Null }
Pf fence create --title DD --rect '300,160,420,300' | Out-Null
Pf item move "$PfDesk\dd file.txt" "$PfDesk\dd folder" --to DD | Out-Null; Start-Sleep -Seconds 1
$inbox = "$((@(PfJson fence list) | Where-Object { $_ -and $_.kind -eq 'inbox' } | Select-Object -First 1).title)"
function DdSelect($name) { $p = ItemPt 'DD' $name; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 500 }
function DdFence() { $r = (PfFence 'DD').windowRect; [G]::Click($r.x + 60, $r.y + 14); Start-Sleep -Milliseconds 500 }
$DdDelete = { DdSelect 'dd folder'; [G]::KeyDown(0x10); [G]::Press(0x2E); [G]::KeyUp(0x10) }
DdBox 'a folder deleted for good' $true $DdDelete
DdBox 'a folder pasted that is there already' $true { Set-Clipboard -Path "$DdSrc\dd folder"; DdFence; Chord 0x11 0x56 }
DdBox 'the bin emptied' $true { $m = RClickItem $inbox 'Recycle Bin'; MenuPick '^Empty Recycle Bin' $m }
DdBox 'properties' $true { DdSelect 'dd file'; Chord 0x12 0x0D }
DdBox 'the folder picker' $true {
  $r = (PfFence 'DD').windowRect; [G]::RClick($r.x + 60, $r.y + 14); $m = MenuWin 6
  foreach ($row in @('Add to desktop', 'Show a folder on the desktop'), @('Show a folder on the desktop', 'Choose another folder')) {
    $p = MenuPoint $m $row[0]; [G]::MoveTo($p[0] - 20, $p[1]); Start-Sleep -Milliseconds 150; [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 1000
    $m = @([W]::Tops('#32768') | Where-Object { (MenuTexts $_) -match $row[1] })[0]
  }
  MenuPick 'Choose another folder' $m
}
DdBox 'a file out of a zip pasted' $true { $sh.NameSpace("$DdSrc\dd.zip").Items().Item(0).InvokeVerb('copy'); Start-Sleep -Milliseconds 700; DdFence; Chord 0x11 0x56 }

Case 'the mode changes while PecoFence runs'
DdWindows 1 1
DdBox 'light mode a folder deleted for good' $false $DdDelete
DdWindows 0 0
DdBox 'dark mode again a folder deleted for good' $true $DdDelete

Case 'Windows dark, its apps light: PecoFence is dark, the box is not'
DdWindows 1 0
DdBox 'apps light a folder deleted for good' $false $DdDelete
PfQuit
DdWindows 1 1
Get-ChildItem $PfDesk -Filter 'dd *' | Remove-Item -Recurse -ErrorAction SilentlyContinue
