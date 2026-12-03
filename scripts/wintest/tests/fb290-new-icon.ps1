# Feedback #290 (0.5.4): "I reinstalled an application (or installed a new version of it), and
# that new version has a different desktop shortcut icon, but PecoFence keeps showing the older
# icon." Windows hands a program's icon out of each process's own copy of its icon list, which
# is made when the process starts and keeps its pictures until the process ends: the fence showed
# the old icon after the program file was replaced, also when the shortcut was written again, after
# F5 and after the notice that makes Explorer's desktop read its icons again (SHCNE_ASSOCCHANGED,
# which installers send); only a restart of PecoFence brought the new one.
# Stand-ins: small programs built here with an icon of one colour (red, then lime), replaced as
# an installer replaces them, each with a shortcut on the desktop:
#   A the program file replaced, the shortcut untouched       B the shortcut written again too
#   C uninstalled (shortcut and program gone), installed again
#   D the shortcut names an .ico file, which is replaced      F a program on the desktop itself
#   E never replaced (its picture must not be read again)
# Windows' own desktop icons are shown beside the fence and compared at each step.
. C:\pf\kit\deskicons.ps1
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Shn {
  [DllImport("shell32.dll")] public static extern void SHChangeNotify(int e, uint flags, IntPtr a, IntPtr b);
  [DllImport("shell32.dll", CharSet=CharSet.Unicode, EntryPoint="SHChangeNotify")] public static extern void SHChangeNotifyPath(int e, uint flags, string a, IntPtr b);
  public static void AssocChanged() { SHChangeNotify(0x08000000, 0x1000, IntPtr.Zero, IntPtr.Zero); }
  public static void UpdateItem(string path) { SHChangeNotifyPath(0x00002000, 0x1005, path, IntPtr.Zero); }
}
'@
# An .ico of one colour: 16, 32 and 48 px as bitmaps, 256 px as a PNG.
function IcoBytes([Drawing.Color]$c) {
  $imgs = New-Object Collections.ArrayList
  $sizes = 16, 32, 48, 256
  foreach ($s in $sizes) {
    if ($s -eq 256) {
      $b = New-Object Drawing.Bitmap 256, 256; $g = [Drawing.Graphics]::FromImage($b); $g.Clear($c); $g.Dispose()
      $p = New-Object IO.MemoryStream; $b.Save($p, [Drawing.Imaging.ImageFormat]::Png); $b.Dispose(); [void]$imgs.Add($p.ToArray())
    } else {
      $m = New-Object IO.MemoryStream; $w = New-Object IO.BinaryWriter $m
      $w.Write([int]40); $w.Write([int]$s); $w.Write([int]($s * 2)); $w.Write([int16]1); $w.Write([int16]32)
      $w.Write([int]0); $w.Write([int]($s * $s * 4)); $w.Write([int]0); $w.Write([int]0); $w.Write([int]0); $w.Write([int]0)
      $px = New-Object byte[] ($s * $s * 4)
      for ($i = 0; $i -lt $s * $s; $i++) { $px[$i * 4] = $c.B; $px[$i * 4 + 1] = $c.G; $px[$i * 4 + 2] = $c.R; $px[$i * 4 + 3] = 255 }
      $w.Write($px, 0, $px.Length)
      $mask = New-Object byte[] ([int]([math]::Ceiling($s / 32.0)) * 4 * $s); $w.Write($mask, 0, $mask.Length)
      [void]$imgs.Add($m.ToArray())
    }
  }
  $ms = New-Object IO.MemoryStream; $bw = New-Object IO.BinaryWriter $ms
  $bw.Write([int16]0); $bw.Write([int16]1); $bw.Write([int16]$sizes.Count)
  $off = 6 + 16 * $sizes.Count
  for ($k = 0; $k -lt $sizes.Count; $k++) {
    $s = $sizes[$k]; $d = [byte[]]$imgs[$k]
    $bw.Write([byte]($s % 256)); $bw.Write([byte]($s % 256)); $bw.Write([byte]0); $bw.Write([byte]0); $bw.Write([int16]1); $bw.Write([int16]32); $bw.Write([int]$d.Length); $bw.Write([int]$off); $off += $d.Length
  }
  foreach ($d in $imgs) { $x = [byte[]]$d; $bw.Write($x, 0, $x.Length) }
  return , $ms.ToArray()
}
# A small program with an icon of that colour, built once per colour and copied to $exe (as an installer replaces a program).
function PutApp($exe, $colour) {
  $tmp = "$PfRun\build-$colour.exe"
  if (-not (Test-Path $tmp)) {
    $ico = "$PfRun\$colour.ico"; [IO.File]::WriteAllBytes($ico, (IcoBytes ([Drawing.Color]::FromName($colour))))
    $cp = New-Object CodeDom.Compiler.CompilerParameters; $cp.GenerateExecutable = $true; $cp.OutputAssembly = $tmp
    $cp.CompilerOptions = "/target:winexe /win32icon:" + [char]34 + $ico + [char]34
    Add-Type -TypeDefinition "public static class P290$colour { public static void Main() { System.Threading.Thread.Sleep(1); } }" -CompilerParameters $cp
    Log "built ${tmp}: $(Test-Path $tmp)"
  }
  New-Item -ItemType Directory -Force (Split-Path $exe) | Out-Null
  Copy-Item -LiteralPath $tmp -Destination $exe -Force
}
# What the file itself holds, read without the shell's icon cache.
function FileIcon($exe) { try { $i = [Drawing.Icon]::ExtractAssociatedIcon($exe); $b = $i.ToBitmap(); $c = $b.GetPixel(16, 16); $b.Dispose(); $i.Dispose(); return "$($c.R),$($c.G),$($c.B)" } catch { return "error $_" } }
function PutLink($lnk, $exe, $icon = '') { $s = (New-Object -ComObject WScript.Shell).CreateShortcut($lnk); $s.TargetPath = $exe; if ($icon) { $s.IconLocation = "$icon,0" }; $s.Save() }
# The colour that fills most of a screen rectangle: red, lime, blue or other.
function ColourIn($x, $y, $w, $h, $name) {
  $b = Crop $name $x $y $w $h
  $n = @{ red = 0; lime = 0; blue = 0 }
  foreach ($c in [Px]::Pixels($b)) {
    $r = ($c -shr 16) -band 255; $g = ($c -shr 8) -band 255; $bl = $c -band 255
    if ($r -gt 200 -and $g -lt 70 -and $bl -lt 70) { $n.red++ } elseif ($g -gt 200 -and $r -lt 70 -and $bl -lt 70) { $n.lime++ } elseif ($bl -gt 200 -and $r -lt 70 -and $g -lt 70) { $n.blue++ }
  }
  $best = $n.GetEnumerator() | Sort-Object Value -Descending | Select-Object -First 1
  if ($best.Value -lt 150) { return "none($($n.red)/$($n.lime)/$($n.blue))" }
  return "$($best.Key)"
}
function FenceIcon($name) { $p = ItemAt 'Apps' $name; if (-not $p) { return 'not in the fence' }; return (ColourIn ($p[0] - 30) ($p[1] - 30) 60 60 "fence-$name-$script:shot") }
function DeskIcon($file) {
  $o = [DeskIcons]::Origin().Split(',')
  $line = @([DeskIcons]::List()) | Where-Object { $_ -like "*$file*" } | Select-Object -First 1
  if (-not $line) { return 'not on the desktop' }
  $f = $line.Split('|'); $x = [int]$o[0] + [int]$f[1].Trim(); $y = [int]$o[1] + [int]$f[2].Trim()
  return (ColourIn ($x - 10) ($y - 10) 90 80 "desk-$file-$script:shot")
}

$tag = Get-Random -Maximum 99999
$dir = "$PfRun\app$tag"
$names = @{}; foreach ($a in 'A', 'B', 'C', 'D', 'E', 'F') { $names[$a] = "App$a$tag" }
function Lnk($a) { return "$PfDesk\$($names[$a]).lnk" }
function Exe($a) { return "$dir\$($names[$a])\$($names[$a]).exe" }
# The colours the fence and Windows' desktop show for the stand-ins, as "A=lime/red" (fence / Windows).
function Look([string[]]$apps, $what) {
  $script:shot++
  $t = foreach ($a in $apps) {
    $file = if ($a -eq 'F') { "$($names[$a]).exe" } else { "$($names[$a]).lnk" }
    "$a=$(FenceIcon $names[$a])/$(DeskIcon $file)"
  }
  Log "LOOK $what :: $($t -join ' ')"
  return ($t -join ' ')
}
# Waits until every one of the apps shows the colour in the fence ($where 0) or on Windows' desktop (1).
function WaitColour([string[]]$apps, $colour, $where, $sec, $what) {
  $sw = [Diagnostics.Stopwatch]::StartNew()
  do {
    $l = Look $apps $what
    $ok = $true
    foreach ($part in $l.Split(' ')) { if ($part.Split('=')[1].Split('/')[$where] -ne $colour) { $ok = $false } }
    if ($ok) { return [math]::Round($sw.Elapsed.TotalSeconds, 1) }
    Start-Sleep -Milliseconds 700
  } while ($sw.Elapsed.TotalSeconds -lt $sec)
  return -1
}
function FromFileLines() { return @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'icon read from its own file' }).Count }
$script:shot = 0

Case 'setup: six programs with a red icon, their shortcuts in a fence'
foreach ($a in 'A', 'B', 'C', 'D', 'E') { PutApp (Exe $a) 'Red' }
# The new version is built before PecoFence starts (two seconds after the old one: a file's
# icon is kept by the second it was written in): copied over the old one later, it carries times
# from before the start, as a program copied out of a download folder does.
Start-Sleep -Seconds 2
PutApp "$dir\spare\spare.exe" 'Lime'
PutApp "$PfDesk\$($names['F']).exe" 'Red'
[IO.File]::WriteAllBytes("$dir\d.ico", (IcoBytes ([Drawing.Color]::Red)))
foreach ($a in 'A', 'B', 'C', 'E') { PutLink (Lnk $a) (Exe $a) }
PutLink (Lnk 'D') (Exe 'D') "$dir\d.ico"
PfStart
Pf settings set hideRealIcons false | Out-Null
ClearFences | Out-Null
Pf fence create --title 'Apps' --rect '500,150,560,300' | Out-Null
foreach ($a in 'A', 'B', 'C', 'D', 'E') { Pf item move (Lnk $a) --to Apps | Out-Null }
Pf item move "$PfDesk\$($names['F']).exe" --to Apps | Out-Null
Start-Sleep -Seconds 4
$all = 'A', 'B', 'C', 'D', 'E', 'F'
$s0 = WaitColour $all 'red' 0 8 'start'
$w0 = WaitColour $all 'red' 1 8 'start'
Check 'the fence and the Windows desktop show the six red icons' ($s0 -ge 0 -and $w0 -ge 0) "fence after $s0 s, Windows after $w0 s: $(Look $all 'start')"
Shot 'start'

Case 'the new version is installed: the files are replaced'
PutApp (Exe 'A') 'Lime'
PutApp (Exe 'B') 'Lime'; PutLink (Lnk 'B') (Exe 'B')
Remove-Item -LiteralPath (Lnk 'C') -Force; Remove-Item -LiteralPath (Exe 'C') -Force
[IO.File]::WriteAllBytes("$dir\d.ico", (IcoBytes ([Drawing.Color]::Lime)))
PutApp "$PfDesk\$($names['F']).exe" 'Lime'
Start-Sleep -Seconds 3
PutApp (Exe 'C') 'Lime'; PutLink (Lnk 'C') (Exe 'C')
Start-Sleep -Seconds 2
Pf item move (Lnk 'C') --to Apps | Out-Null
$b = WaitColour @('B', 'C', 'F') 'lime' 0 8 'files replaced'
Check 'a shortcut written again, a program installed again and a program on the desktop show the new icon at once' ($b -ge 0) "after $b s (-1: not within 8 s): $(Look $all 'files replaced')"
Shot 'replaced'

Case 'the installer says it is done (SHCNE_ASSOCCHANGED)'
$before = FromFileLines
[Shn]::AssocChanged()
$we = WaitColour @('A', 'B', 'C', 'D', 'F') 'lime' 1 15 'after the notice'
$fe = WaitColour @('A', 'B', 'C', 'D', 'F') 'lime' 0 8 'after the notice'
Check 'Windows shows the new icons after the notice' ($we -ge 0) "after $we s"
Check 'the fence shows the new icon of each of the five when Windows does' ($fe -ge 0) "after $fe s more (-1: not within 8 s): $(Look $all 'after the notice')"
$e = Look @('E') 'the one that did not change'
Check 'the program that was not replaced keeps its icon' ($e -eq 'E=red/red') "$e"
Shot 'noticed'

Case 'only the icons whose files changed are read again'
$log = @(Get-Content (PfLogPath) -Encoding UTF8)
$asked = @($log | Where-Object { $_ -match 'icon re-check after a shell notice' })
$same = @($asked | Where-Object { $_ -match 'changed=false' })
Check 'the notice looked at every program icon and found the one of E unchanged' ($asked.Count -ge 6 -and $same.Count -ge 1) "looked at $($asked.Count), unchanged $($same.Count)"
$n1 = FromFileLines
[Shn]::AssocChanged(); Start-Sleep -Seconds 5
$n2 = FromFileLines
Check 'a second notice reads no icon again' ($n2 -eq $n1 -and $n1 -gt $before) "read from their files: before the first notice $before, after it $n1, after the second $n2"
$again = Look $all 'after the second notice'
Check 'the icons stay as they are' ($again -notmatch 'none' -and $again -match 'E=red/red' -and $again -match 'A=lime/lime') "$again"

Case 'cleanup'
PfQuit
foreach ($a in 'A', 'B', 'C', 'D', 'E') { Remove-Item -LiteralPath (Lnk $a) -Force -ErrorAction SilentlyContinue }
Remove-Item -LiteralPath "$PfDesk\$($names['F']).exe" -Force -ErrorAction SilentlyContinue
Check 'the stand-ins are gone from the desktop' (-not (Test-Path -LiteralPath (Lnk 'A'))) ''
