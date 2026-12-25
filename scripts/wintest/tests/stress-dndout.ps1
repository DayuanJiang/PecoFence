# Stress round 2026-11-27, drags between PecoFence and other programs (findings dndout-NN in the
# round's report): one check per fix that fails on df3bcdc6 and passes with the fix.
#   --var Part=A   dndout-02 / 13 files from Explorer land where they are let go, selected, in view;
#                  dndout-03 Shift on the Recycle Bin says Delete; dndout-07 the right-drag menu's
#                  order; dndout-05 a replaced file shows in the fence dropped on
#   --var Part=B   dndout-10 a picture dragged out of Edge is the picture; dndout-08 a link from a
#                  copy-and-move source hears Copy; dndout-15 Ctrl+Z after 300 files were deleted
#   --var Part=C   dndout-11 the fences answer while File Explorer asks about a file dragged out of a
#                  fence; dndout-06 (part) a copy or a shortcut dragged out of a fence onto the
#                  bare desktop lands in the cell where it was let go; dndout-16 so does a file
#                  dragged there with the right button after a slow pick from the menu
#   --var Part=D   dndout-04 files dropped on a zip file in a fence go into the zip
#   --var Only=02,05   only these findings; --var Rec=before|after records the clips' frames
# 1600x900 at 100 %, English Windows (the badge texts are read by OCR).

# ---- dndout common helpers (stress round 2026-11-27)
$Dn = "$PfRun\dn"
$Recv = "$Dn\recv.txt"
function Row { ($args -join "`t") | Add-Content "$PfRun\rows.tsv" -Encoding UTF8; Log ("ROW " + ($args -join ' | ')) }
Add-Type -AssemblyName System.IO.Compression.FileSystem
Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @'
using System; using System.Collections.Generic; using System.Drawing; using System.Drawing.Imaging; using System.Runtime.InteropServices;
public static class Cur {
  [StructLayout(LayoutKind.Sequential)] struct POINT { public int X, Y; }
  [StructLayout(LayoutKind.Sequential)] struct CURSORINFO { public int cbSize, flags; public IntPtr hCursor; public POINT pt; }
  [DllImport("user32.dll")] static extern bool GetCursorInfo(ref CURSORINFO ci);
  [DllImport("user32.dll")] static extern bool DrawIconEx(IntPtr hdc, int x, int y, IntPtr h, int cx, int cy, int step, IntPtr br, int flags);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr LoadCursorW(IntPtr hinst, IntPtr name);
  [DllImport("kernel32.dll", CharSet = CharSet.Unicode)] static extern IntPtr LoadLibraryW(string n);
  [DllImport("user32.dll")] public static extern uint GetGuiResources(IntPtr hProcess, uint flags);
  static Dictionary<string, string> known;
  static Bitmap Render(IntPtr h) {
    var b = new Bitmap(48, 48, PixelFormat.Format32bppArgb);
    using (var g = Graphics.FromImage(b)) { g.Clear(Color.FromArgb(255, 150, 150, 150)); var dc = g.GetHdc(); DrawIconEx(dc, 0, 0, h, 0, 0, 0, IntPtr.Zero, 3); g.ReleaseHdc(dc); }
    return b;
  }
  static string Sig(Bitmap b) {
    unchecked { ulong hsh = 1469598103934665603UL; for (int y = 0; y < b.Height; y++) for (int x = 0; x < b.Width; x++) { hsh ^= (uint)b.GetPixel(x, y).ToArgb(); hsh *= 1099511628211UL; } return hsh.ToString("X16"); }
  }
  static void Init(string dir) {
    known = new Dictionary<string, string>();
    var ole = LoadLibraryW("ole32.dll");
    string[] on = { "", "ole-nodrop", "ole-move", "ole-copy", "ole-link" };
    for (int i = 1; i <= 4; i++) { var h = LoadCursorW(ole, (IntPtr)i); if (h == IntPtr.Zero) continue; var b = Render(h); if (!string.IsNullOrEmpty(dir)) b.Save(dir + "\\known-" + on[i] + ".png"); known[Sig(b)] = on[i]; }
    int[] ids = { 32512, 32513, 32514, 32515, 32648, 32649, 32646 }; string[] nm = { "arrow", "ibeam", "wait", "cross", "no", "hand", "sizeall" };
    for (int i = 0; i < ids.Length; i++) { var h = LoadCursorW(IntPtr.Zero, (IntPtr)ids[i]); if (h == IntPtr.Zero) continue; var b = Render(h); var s = Sig(b); if (!known.ContainsKey(s)) known[s] = nm[i]; }
  }
  public static string Kind(string save, string dir) {
    if (known == null) Init(dir);
    var ci = new CURSORINFO(); ci.cbSize = Marshal.SizeOf(typeof(CURSORINFO));
    if (!GetCursorInfo(ref ci)) return "?";
    if ((ci.flags & 1) == 0) return "hidden";
    var bmp = Render(ci.hCursor); if (!string.IsNullOrEmpty(save)) bmp.Save(save);
    string sig = Sig(bmp); string k; return known.TryGetValue(sig, out k) ? k : "other:" + sig.Substring(0, 6);
  }
}
'@
function MakeCap($path) {
  $cs = @"
using System; using System.IO; using System.Text;
public static class DnCap {
  public static void Main(string[] args) {
    var sb = new StringBuilder();
    foreach (var a in args) sb.Append("arg=" + a + "\n");
    File.AppendAllText(@"$Recv", sb.ToString() + "--\n", new UTF8Encoding(false));
  }
}
"@
  Add-Type -TypeDefinition $cs -OutputAssembly $path -OutputType WindowsApplication
}
function NewLink($path, $target, $arguments = '') {
  $s = (New-Object -ComObject WScript.Shell).CreateShortcut($path)
  $s.TargetPath = $target
  if ($arguments) { $s.Arguments = $arguments }
  $s.Save()
}
function ExOpen($path, $x, $y, $w, $h, [switch]$Icons) {
  Start-Process explorer.exe "`"$path`""
  for ($i = 0; $i -lt 60; $i++) {
    foreach ($win in @((New-Object -ComObject Shell.Application).Windows())) {
      $p = try { $win.Document.Folder.Self.Path } catch { '' }
      if ($p -eq $path) {
        $hw = [IntPtr]$win.HWND
        [L]::MoveWindow($hw, $x, $y, $w, $h, $true) | Out-Null
        if ($Icons) { try { $win.Document.CurrentViewMode = 1; $win.Document.IconSize = 48 } catch { Log "ExOpen: view mode: $_" } }
        Start-Sleep -Milliseconds 1200
        return $hw
      }
    }
    Start-Sleep -Milliseconds 250
  }
  Log "ExOpen: no window for $path"
  return [IntPtr]::Zero
}
function ExItem($hw, $leaf, $tries = 20) {
  $root = [Windows.Automation.AutomationElement]::FromHandle($hw)
  $isItem = New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::ControlTypeProperty, [Windows.Automation.ControlType]::ListItem)
  for ($k = 0; $k -lt $tries; $k++) {
    foreach ($n in @($leaf, [IO.Path]::GetFileNameWithoutExtension($leaf))) {
      $byName = New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::NameProperty, $n)
      $el = $root.FindFirst([Windows.Automation.TreeScope]::Descendants, (New-Object Windows.Automation.AndCondition($isItem, $byName)))
      if ($el) { return $el }
    }
    Start-Sleep -Milliseconds 250
  }
  Log "ExItem: '$leaf' not in the window"
  return $null
}
function ExPt($el) { $r = $el.Current.BoundingRectangle; return @([int]($r.Left + 40), [int](($r.Top + $r.Bottom) / 2)) }
function ExSelect($hw, $leaves) {
  $first = $null
  foreach ($leaf in $leaves) {
    $el = ExItem $hw $leaf
    if (-not $el) { return $null }
    $sel = $el.GetCurrentPattern([Windows.Automation.SelectionItemPattern]::Pattern)
    if (-not $first) { $sel.Select(); $first = $el } else { $sel.AddToSelection() }
    Start-Sleep -Milliseconds 120
  }
  return (ExPt $first)
}
# Any element of a window by name and control type name ('TreeItem', '' = any), as a point.
function ExNamed($hw, $name, $type = '', $maxTop = 0) {
  $root = [Windows.Automation.AutomationElement]::FromHandle($hw)
  $byName = New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::NameProperty, $name)
  $wr = Rect $hw
  foreach ($el in @($root.FindAll([Windows.Automation.TreeScope]::Descendants, $byName))) {
    $ct = $el.Current.ControlType.ProgrammaticName
    $r = $el.Current.BoundingRectangle
    if ($r.Width -le 0) { continue }
    if ($type -and $ct -notlike "*$type") { continue }
    if ($maxTop -gt 0 -and ($r.Top - $wr.T) -gt $maxTop) { continue }
    Log "ExNamed '$name' $ct at $([int]$r.Left),$([int]$r.Top) $([int]$r.Width)x$([int]$r.Height)"
    return @([int]($r.Left + [math]::Min(30, $r.Width / 2)), [int](($r.Top + $r.Bottom) / 2))
  }
  Log "ExNamed: '$name' ($type) not found"
  return $null
}
function Dialogs() {
  $o = @()
  foreach ($c in '#32770', 'OperationStatusWindow') { foreach ($h in @([W]::Tops($c))) { $o += "$c $([W]::Info($h)) [$([W]::Buttons($h))] {$(([W]::Statics($h) -replace '\s+', ' '))}" } }
  return ($o -join ' || ')
}
function CloseDialogs() {
  for ($i = 0; $i -lt 4; $i++) {
    $any = $false
    foreach ($h in @([W]::Tops('OperationStatusWindow'))) { $any = $true; [void][WinMsg]::PostMessageW($h, 0x10, [IntPtr]::Zero, [IntPtr]::Zero); Start-Sleep -Milliseconds 500 }
    foreach ($h in @([W]::Tops('#32770'))) {
      $any = $true
      $t = [W]::Title($h)
      $btns = [W]::Buttons($h)
      $want = if ($t -match 'cancel all transfers') { 'Yes' } elseif ($btns -match "`tNo`t") { 'No' } elseif ($btns -match "`tCancel`t") { 'Cancel' } else { 'OK' }
      $line = @($btns -split "`n" | Where-Object { $_ -match "`t$want`t" })[0]
      if ($line) { $rc = ($line -split "`t")[3] -split ','; [G]::Click([int](([int]$rc[0] + [int]$rc[2]) / 2), [int](([int]$rc[1] + [int]$rc[3]) / 2)) } else { [G]::SetForegroundWindow($h) | Out-Null; Start-Sleep -Milliseconds 150; [G]::Press(0x1B) }
      Start-Sleep -Milliseconds 500
    }
    if (-not $any) { return }
  }
}
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class WinMsg {
  [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
}
'@
$Mods = [ordered]@{ 'plain' = @(); 'Ctrl' = @(0x11); 'Shift' = @(0x10); 'Alt' = @(0x12); 'Ctrl+Shift' = @(0x11, 0x10) }
# A drag from one point to another; holds at the end, reads the cursor and the badge text, then
# drops ('drop'), presses Esc ('esc') or keeps the button down ('hold').
function DragProbe($x1, $y1, $x2, $y2, $keys = @(), [switch]$Right, $name = '', $end = 'drop', $hold = 600, $steps = 16) {
  $down = 2; $up = 4
  if ($Right) { $down = 8; $up = 0x10 }
  [G]::MoveTo($x1, $y1); Start-Sleep -Milliseconds 200
  [G]::mouse_event($down, 0, 0, 0, [UIntPtr]::Zero); Nap 220
  Glide $x1 $y1 ($x1 + 14) ($y1 + 14) 3 30
  foreach ($k in $keys) { [G]::KeyDown($k); Nap 40 }
  Glide ($x1 + 14) ($y1 + 14) $x2 $y2 $steps 30
  Nap 250
  [G]::MoveTo($x2 + 1, $y2 + 1); Nap $hold
  $r = @{ badge = ''; cursor = '' }
  $save = ''; if ($name) { $save = "$PfShots\$name-cur.png" }
  $r.cursor = [Cur]::Kind($save, $PfShots)
  if ($name) { $r.badge = ((OcrText ([math]::Max(0, $x2 - 60)) ([math]::Max(0, $y2 - 30)) 460 170 $name) -replace '\s+', ' ').Trim() }
  if ($end -eq 'esc') { [G]::Press(0x1B); Nap 350; [G]::mouse_event($up, 0, 0, 0, [UIntPtr]::Zero) }
  elseif ($end -eq 'drop') { [G]::mouse_event($up, 0, 0, 0, [UIntPtr]::Zero) }
  Nap 300
  if ($end -ne 'hold') { foreach ($k in $keys) { [G]::KeyUp($k); Nap 30 } }
  Nap 500
  return $r
}
function LogPos() { $p = PfLogPath; if (-not (Test-Path $p)) { return 0 }; $fs = [IO.File]::Open($p, 'Open', 'Read', 'ReadWrite'); $n = $fs.Length; $fs.Close(); return $n }
function LogSince($pos, $regex) {
  $p = PfLogPath; if (-not (Test-Path $p)) { return @() }
  $fs = [IO.File]::Open($p, 'Open', 'Read', 'ReadWrite'); $fs.Position = $pos
  $sr = New-Object IO.StreamReader($fs, [Text.Encoding]::UTF8); $buf = $sr.ReadToEnd(); $sr.Close()
  return @($buf -split "`n" | Where-Object { $_ -match $regex })
}
# Process numbers of the instance under test: handles, GDI, USER, threads, private MB.
function PfNums() {
  $p = Get-Process pecofence -ErrorAction SilentlyContinue | Sort-Object StartTime | Select-Object -Last 1
  if (-not $p) { return 'no process' }
  $p.Refresh()
  return "handles=$($p.HandleCount) gdi=$([Cur]::GetGuiResources($p.Handle, 0)) user=$([Cur]::GetGuiResources($p.Handle, 1)) threads=$($p.Threads.Count) privateMB=$([math]::Round($p.PrivateMemorySize64 / 1MB, 1))"
}

# Closes a popup menu by its Cancel row (Esc goes to the foreground window, which may be another one).
function MenuCancel($m) {
  $row = @(MenuRows $m) | Where-Object { $_.text -match '^(Cancel|取消)$' } | Select-Object -First 1
  if ($row) { [G]::Click([int](($row.L + $row.R) / 2), [int](($row.T + $row.B) / 2)) } else { [G]::Press(0x1B) }
  Start-Sleep -Milliseconds 500
  CloseMenus
}


# ---- the checks of the stress round 2026-11-27, drags between PecoFence and other programs
function Order($t) { return @(@(PfJson item list --fence $t) | Where-Object { $_ -and $_.name } | ForEach-Object { $_.name }) }
function FR($t) { return (FenceGet $t).windowRect }
function DumpText($t) { $w = DumpOf $t 4; if (-not $w) { return 'no dump' }; return "items=$(DumpVal $w 'items') selected=$(DumpVal $w 'selected') focused=$(DumpVal $w 'focused') scroll=$(DumpVal $w 'scroll')" }
function DumpNum($t, $name) { $w = DumpOf $t 4; if (-not $w) { return -1 }; return [double](DumpVal $w $name) }
function Setup0([string[]]$Script = @('sleep 3600000')) {
  CloseMenus; CloseDialogs; CloseWindows
  Start-Sleep -Milliseconds 800
  Remove-Item -Recurse -Force $Dn -ErrorAction SilentlyContinue
  New-Item -ItemType Directory -Force "$Dn\src" | Out-Null
  [G]::SystemParametersInfoW(0x25, 1, [NullString]::Value, 3) | Out-Null
  PfStart -Script $Script
  ClearFences | Out-Null
}
function Fill($title, $prefix, $n) {
  for ($i = 1; $i -le $n; $i++) { [IO.File]::WriteAllText((Join-Path $PfDesk ('{0}{1:D3} 文件.txt' -f $prefix, $i)), "x $i") }
  Start-Sleep -Seconds $(if ($n -gt 100) { 6 } else { 3 })
  Pf item move --glob "$prefix*" --to $title | Out-Null
  Start-Sleep -Seconds 1
}
# Recordings for the before / after clips: only with --var Rec=before or after.
. C:\pf\kit\rec.ps1
if (-not (Get-Variable Rec -ErrorAction SilentlyContinue)) { $Rec = '' }
function RecGo($id, $x, $y, $w, $h, $fps = 15) { if ($Rec) { RecStart "$id-$Rec" -X $x -Y $y -W $w -H $h -Fps $fps; Start-Sleep -Milliseconds 400 } }
function RecM($text) { if ($Rec) { RecMark $text } }
function RecEnd() { if ($Rec) { Start-Sleep -Milliseconds 600; RecStop } }
# Press on a point, glide to another and rest there with the button down.
function Carry($x1, $y1, $x2, $y2, $keys = @(), [switch]$Right, $rest = 900) {
  $down = 2; if ($Right) { $down = 8 }
  [G]::MoveTo($x1, $y1); Start-Sleep -Milliseconds 250
  [G]::mouse_event($down, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 220
  Glide $x1 $y1 ($x1 + 14) ($y1 + 14) 3 30
  foreach ($k in $keys) { [G]::KeyDown($k); Start-Sleep -Milliseconds 40 }
  Glide ($x1 + 14) ($y1 + 14) $x2 $y2 26 30
  [G]::MoveTo($x2 + 1, $y2 + 1); Start-Sleep -Milliseconds $rest
}
function LetGo($keys = @(), [switch]$Right) {
  $up = 4; if ($Right) { $up = 0x10 }
  [G]::mouse_event($up, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 300
  foreach ($k in $keys) { [G]::KeyUp($k); Start-Sleep -Milliseconds 30 }
}

function P02() {
  trap { PfTrap $_; continue }
  Case '02 setup'
  Setup0 (DumpScript 250 12)
  [Anim]::Set($true)
  Pf fence create --title Docs --rect '700,60,340,300' | Out-Null
  Pf fence create --title Sorted --rect '1050,60,340,300' | Out-Null
  Fill 'Docs' 'a' 30
  Fill 'Sorted' 'b' 30
  Pf fence set Sorted sort name | Out-Null
  New-Item -ItemType Directory -Force "$Dn\portal" | Out-Null
  for ($i = 1; $i -le 30; $i++) { [IO.File]::WriteAllText("$Dn\portal\" + ('c{0:D3} 文件.txt' -f $i), 'x') }
  Pf fence create --portal "$Dn\portal" --rect '700,400,340,300' | Out-Null
  $script:ExSrc = ExOpen "$Dn\src" 10 60 640 420 -Icons
  foreach ($n in 'm1 新文件.txt', 'n1 三个.txt', 'n2 三个.txt', 'n3 三个.txt', 'zz 末尾.txt', 'zy 末尾.txt') { Set-Content -LiteralPath "$Dn\src\$n" 'x' }
  Start-Sleep -Seconds 2

  Case '02 one file from Explorer let go between the first two icons of a 手动 fence'
  $c1 = CellPt 'Docs' 1
  $pos = LogPos
  $p = ExSelect $script:ExSrc @('m1 新文件.txt')
  RecGo 'dndout-02' 0 30 1060 470
  RecM '从资源管理器把文件拖到栅栏第一、二个图标之间'
  Carry $p[0] $p[1] ($c1[0] - 40) $c1[1]
  Shot '02-hover'
  RecM '松开鼠标'
  LetGo
  Start-Sleep -Seconds 2
  RecM '结果'
  Start-Sleep -Milliseconds 1500
  RecEnd
  $o = Order 'Docs'
  $i = [array]::IndexOf($o, 'm1 新文件')
  Check 'dndout-02 the file lands where it was let go (second place)' ($i -eq 1) "index $i of $($o.Count)"
  Check 'dndout-02 the dropped file is selected' ((DumpNum 'Docs' 'selected') -eq 1) (DumpText 'Docs')
  $fg = Fg
  [G]::Press(0x71); Start-Sleep -Milliseconds 900
  $box = WaitWin 'PecoFence.Rename' 2
  [G]::Press(0x1B); Start-Sleep -Milliseconds 500
  Check 'dndout-02 the fence has the keyboard after the drop: F2 opens the name box of the dropped file' ($fg -match 'PecoFence\.Fence' -and $box -ne [IntPtr]::Zero) "foreground after the drop: $fg; name box $box"
  $at = @(LogSince $pos 'files of another program let go on a fence') | Select-Object -Last 1
  Check 'dndout-02 the insertion place was shown and logged' ("$at" -match 'index=1 ') "$at"
  $glide = @(LogSince $pos 'routed icon lands where it was let go') | Select-Object -Last 1
  Check 'dndout-13 the icon glides in from the pointer' ("$glide" -match 'glide=true') "$glide"
  $settle = @(LogSince $pos "layout motion after the user's own drop") | Select-Object -Last 1
  Check 'dndout-13 the other icons make room in the time the dropped file takes to arrive (167 ms, as for icons of our own)' ("$settle" -match 'slide_ms=167') "$settle"

  Case '02 three files between the icons'
  $c1 = CellPt 'Docs' 5
  $p = ExSelect $script:ExSrc @('n1 三个.txt', 'n2 三个.txt', 'n3 三个.txt')
  Carry $p[0] $p[1] ($c1[0] - 40) $c1[1]
  LetGo
  Start-Sleep -Seconds 3
  $o = Order 'Docs'
  $ix = @('n1 三个', 'n2 三个', 'n3 三个' | ForEach-Object { [array]::IndexOf($o, $_) })
  Check 'dndout-02 three files take three places in a row there' ((($ix | Sort-Object) -join ',') -eq '5,6,7') "indices $($ix -join ',') of $($o.Count)"
  Check 'dndout-02 all three are selected' ((DumpNum 'Docs' 'selected') -eq 3) (DumpText 'Docs')

  Case '02 a file that sorts last in a sorted fence'
  $f = FR 'Sorted'
  $p = ExSelect $script:ExSrc @('zz 末尾.txt')
  Carry $p[0] $p[1] ($f.x + 170) ($f.y + 150)
  LetGo
  Start-Sleep -Seconds 3
  Shot '02-sorted-after'
  Check 'dndout-02 a sorted fence scrolls to the dropped file and selects it' ((DumpNum 'Sorted' 'scroll') -gt 0 -and (DumpNum 'Sorted' 'selected') -eq 1) (DumpText 'Sorted')

  Case '02 a file that sorts last in a folder fence'
  $f = FR 'portal'
  $p = ExSelect $script:ExSrc @('zy 末尾.txt')
  Carry $p[0] $p[1] ($f.x + 170) ($f.y + 150)
  LetGo
  Start-Sleep -Seconds 3
  Check 'dndout-02 a folder fence scrolls to the dropped file and selects it' ((DumpNum 'portal' 'scroll') -gt 0 -and (DumpNum 'portal' 'selected') -eq 1) (DumpText 'portal')

  Case '02 the wheel scrolls the fence under a file dragged from File Explorer (as under icons of our own, dndin-08)'
  Set-Content -LiteralPath "$Dn\src\w1 滚轮.txt" 'x'
  Start-Sleep -Seconds 2
  $f = FR 'Docs'
  $p = ExSelect $script:ExSrc @('w1 滚轮.txt')
  Carry $p[0] $p[1] ($f.x + 170) ($f.y + 170) @() -rest 600
  [CW]::Wheel(6); Start-Sleep -Milliseconds 1200
  $up = DumpNum 'Docs' 'scroll'
  [CW]::Wheel(-3); Start-Sleep -Milliseconds 1200
  $down = DumpNum 'Docs' 'scroll'
  [G]::Press(0x1B); Start-Sleep -Milliseconds 300
  LetGo
  Start-Sleep -Milliseconds 500
  Check 'dndout-02 three wheel notches scroll the fence while a file of File Explorer is held over it' ($up -eq 0 -and $down -ge 96) "scroll after six notches up $up, after three notches down $down"

  Case '02 a file of File Explorer dropped into a fence during a Peek: the keys go to that fence (review, as R10)'
  # The Peek key is pressed while the file is held: the fences come over the windows, and the
  # dimmer, which has the keyboard, has been told of no fence yet. No search box comes with this
  # Peek (打开速览时显示搜索框 on, as by default): it could lie over the fence the file goes to.
  Pf settings set peek.showSearch true | Out-Null
  Pf fence create --title Peeked --rect '1050,400,340,300' | Out-Null
  Fill 'Peeked' 'p' 3
  Set-Content -LiteralPath "$Dn\src\k1 速览.txt" 'x'
  Start-Sleep -Seconds 2
  $f = FR 'Peeked'
  $p = ExSelect $script:ExSrc @('k1 速览.txt')
  [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 200
  [G]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 220
  Glide $p[0] $p[1] ($p[0] + 60) ($p[1] + 60) 8 25
  Start-Sleep -Milliseconds 300
  PeekKey; Start-Sleep -Milliseconds 1200
  $dim = [G]::FindWindowW('PecoFence.PeekDimmer', [NullString]::Value)
  $peek = [G]::IsWindowVisible($dim)
  Check 'no search box comes with a Peek opened while a file is held' ($peek -and $null -eq [M]::BoxText()) "Peek on $peek, box '$([M]::BoxText())'"
  Glide ($p[0] + 60) ($p[1] + 60) ($f.x + 170) ($f.y + 200) 14 25
  Start-Sleep -Milliseconds 700
  [G]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
  Start-Sleep -Seconds 3
  $one = DumpNum 'Peeked' 'selected'
  $fg = Fg
  Chord 0x11 0x41; Start-Sleep -Milliseconds 800
  $all = DumpNum 'Peeked' 'selected'
  $still = [G]::IsWindowVisible($dim)
  if ($still) { [G]::Press(0x1B); Start-Sleep -Milliseconds 800 }
  Pf settings set peek.showSearch false | Out-Null
  Check 'R10 for a file of File Explorer: Ctrl+A right after the drop selects every icon of the fence it was dropped into' ($peek -and (ItemFence 'k1 速览.txt') -eq 'Peeked' -and $one -eq 1 -and $all -eq 4) "Peek on at the drop $peek, still on after it $still; foreground $fg; selected after the drop $one, after Ctrl+A $all of 4"
  [Anim]::Set($false)
}

function P03() {
  trap { PfTrap $_; continue }
  Case '03 Shift on the Recycle Bin'
  Setup0
  Pf fence create --title Src --rect '260,60,300,200' | Out-Null
  Set-Content -LiteralPath (Join-Path $PfDesk 's1 删除.txt') 'x'; Start-Sleep -Seconds 3
  Pf item move (Join-Path $PfDesk 's1 删除.txt') --to Src | Out-Null; Start-Sleep -Seconds 1
  $bin = ItemPt inbox 'Recycle Bin'
  $p = CellPt 'Src' 0
  RecGo 'dndout-03' 0 0 600 300
  RecM '按住 Shift 把文件拖到回收站上'
  Carry $p[0] $p[1] ($bin[0] + 6) ($bin[1] + 6) @(0x10)
  RecM '看指针旁的文字'
  Start-Sleep -Milliseconds 1200
  $badge = ((OcrText ([math]::Max(0, $bin[0] - 120)) ([math]::Max(0, $bin[1] - 100)) 460 220 '03-badge') -replace '\s+', ' ').Trim()
  RecEnd
  [G]::Press(0x1B); Start-Sleep -Milliseconds 300
  LetGo @(0x10)
  Start-Sleep -Milliseconds 600
  CloseDialogs
  Check 'dndout-03 with Shift the badge on the Recycle Bin says Delete' ($badge -match 'Delete' -and $badge -notmatch 'Move to') "badge '$badge'"
}

function P07() {
  trap { PfTrap $_; continue }
  Case '07 the right-button drag menu'
  Setup0
  Pf fence create --title Menu --rect '700,60,320,260' | Out-Null
  $script:ExSrc = ExOpen "$Dn\src" 10 60 640 420 -Icons
  Set-Content -LiteralPath "$Dn\src\r1 右键.txt" 'x'; Start-Sleep -Seconds 2
  $f = FR 'Menu'
  $p = ExSelect $script:ExSrc @('r1 右键.txt')
  RecGo 'dndout-07' 560 40 620 380
  RecM '用右键把文件从资源管理器拖进栅栏'
  Carry $p[0] $p[1] ($f.x + 110) ($f.y + 110) -Right
  RecM '松开，看菜单的顺序'
  LetGo -Right
  $m = MenuWin 3
  $texts = if ($m -ne [IntPtr]::Zero) { ((@(MenuRows $m) | Where-Object { $_.text } | ForEach-Object { $_.text }) -join ' | ') } else { 'no menu' }
  Start-Sleep -Milliseconds 1800
  RecEnd
  if ($m -ne [IntPtr]::Zero) { MenuCancel $m }
  Check 'dndout-07 the menu rows come in File Explorer''s order' ($texts -eq 'Copy here | Move here | Create shortcuts here | Cancel') $texts
}

function P05() {
  trap { PfTrap $_; continue }
  Case '05 a dropped file replaces one of its name in another fence'
  Setup0 (DumpScript 250 12)
  Pf fence create --title Docs --rect '700,60,300,260' | Out-Null
  Pf fence create --title Other --rect '1020,60,300,260' | Out-Null
  $script:ExSrc = ExOpen "$Dn\src" 10 60 640 420 -Icons
  $leaf = 'dup 报告.txt'
  Set-Content -LiteralPath (Join-Path $PfDesk $leaf) 'old on the desktop'
  Start-Sleep -Seconds 3
  Pf item move (Join-Path $PfDesk $leaf) --to Other | Out-Null
  Set-Content -LiteralPath "$Dn\src\$leaf" 'new from the folder, longer'
  Start-Sleep -Seconds 1
  $f = FR 'Docs'
  $p = ExSelect $script:ExSrc @($leaf)
  RecGo 'dndout-05' 0 30 1340 500 12
  RecM '另一个栅栏里已有同名文件，把文件拖进左边的栅栏'
  Carry $p[0] $p[1] ($f.x + 150) ($f.y + 150)
  LetGo
  Start-Sleep -Seconds 2
  RecM '选“替换目标中的文件”'
  $ok = OcrClick 'Replace the file'
  Start-Sleep -Seconds 3
  RecM '结果'
  Start-Sleep -Milliseconds 1500
  RecEnd
  CloseDialogs
  $now = ItemFence $leaf
  Check 'dndout-05 the replaced file shows in the fence it was dropped on' ($ok -and $now -eq 'Docs') "clicked Replace $ok; the file is in '$now'; content '$(Get-Content -LiteralPath (Join-Path $PfDesk $leaf) -ErrorAction SilentlyContinue)'"
  Case '05 a skipped file stays where it is'
  $leaf = 'dup 跳过.txt'
  Set-Content -LiteralPath (Join-Path $PfDesk $leaf) 'old on the desktop'
  Start-Sleep -Seconds 3
  Pf item move (Join-Path $PfDesk $leaf) --to Other | Out-Null
  Set-Content -LiteralPath "$Dn\src\$leaf" 'new from the folder, longer'
  Start-Sleep -Seconds 1
  $p = ExSelect $script:ExSrc @($leaf)
  Carry $p[0] $p[1] ($f.x + 150) ($f.y + 150)
  LetGo
  Start-Sleep -Seconds 2
  $ok = OcrClick 'Skip this file'
  Start-Sleep -Seconds 3
  CloseDialogs
  Check 'dndout-05 a file the user skips stays in its own fence' ((ItemFence $leaf) -eq 'Other' -and (Test-Path -LiteralPath "$Dn\src\$leaf")) "clicked Skip $ok; the file is in '$(ItemFence $leaf)'"

  # Review of the merged round (R8, R9): what Windows wrote decides, item by item.
  function DropAnswer($leaf, $fence, $answer) {
    $f = FR $fence
    $p = ExSelect $script:ExSrc @($leaf)
    Carry $p[0] $p[1] ($f.x + 150) ($f.y + 190)
    LetGo
    Start-Sleep -Seconds 2
    $ok = OcrClick $answer
    Start-Sleep -Seconds 3
    CloseDialogs
    return $ok
  }
  Case '05 a file replaced although it has the size and the time of the dropped one (R8)'
  $leaf = 'dup 同样.txt'
  Set-Content -LiteralPath (Join-Path $PfDesk $leaf) 'same size, on the desktop'
  Start-Sleep -Seconds 3
  Pf item move (Join-Path $PfDesk $leaf) --to Other | Out-Null
  Set-Content -LiteralPath "$Dn\src\$leaf" 'same size, from a folder!'
  $when = [datetime]'2026-01-02 10:00:00'
  (Get-Item -LiteralPath (Join-Path $PfDesk $leaf)).LastWriteTime = $when
  (Get-Item -LiteralPath "$Dn\src\$leaf").LastWriteTime = $when
  Start-Sleep -Seconds 2
  $ok = DropAnswer $leaf 'Docs' 'Replace the file'
  Check 'R8 a replaced file of the same size and time goes into the fence it was dropped on' ($ok -and (ItemFence $leaf) -eq 'Docs' -and (Get-Content -LiteralPath (Join-Path $PfDesk $leaf)) -match 'from a folder') "clicked Replace $ok; the file is in '$(ItemFence $leaf)'; content '$(Get-Content -LiteralPath (Join-Path $PfDesk $leaf) -ErrorAction SilentlyContinue)'"

  Case '05 a skipped file of a name the fence itself holds is not selected (R9)'
  $leaf = 'dup 自己.txt'
  Set-Content -LiteralPath (Join-Path $PfDesk $leaf) 'old in the fence'
  Start-Sleep -Seconds 3
  Pf item move (Join-Path $PfDesk $leaf) --to Docs | Out-Null
  Set-Content -LiteralPath "$Dn\src\$leaf" 'new from the folder, longer'
  Start-Sleep -Seconds 1
  [G]::Click((FR 'Other').x + 150, (FR 'Other').y + 200); Start-Sleep -Milliseconds 400
  $ok = DropAnswer $leaf 'Docs' 'Skip this file'
  Check 'R9 after Skip the file that was in the fence before is not selected' ($ok -and (DumpNum 'Docs' 'selected') -eq 0 -and (Get-Content -LiteralPath (Join-Path $PfDesk $leaf)) -match 'old in the fence') "clicked Skip $ok; $(DumpText 'Docs'); content '$(Get-Content -LiteralPath (Join-Path $PfDesk $leaf))'"
  $ok = DropAnswer $leaf 'Docs' 'Replace the file'
  Check 'R9 after Replace the dropped file is selected' ($ok -and (DumpNum 'Docs' 'selected') -eq 1 -and (Get-Content -LiteralPath (Join-Path $PfDesk $leaf)) -match 'new from the folder') "clicked Replace $ok; $(DumpText 'Docs')"

  Case '05 the same in a folder fence (R9)'
  New-Item -ItemType Directory -Force "$Dn\pf" | Out-Null
  $leaf = 'dup 文件夹.txt'
  Set-Content -LiteralPath "$Dn\pf\$leaf" 'old in the folder'
  Set-Content -LiteralPath "$Dn\pf\other 文件.txt" 'x'
  Pf fence create --portal "$Dn\pf" --rect '700,340,300,260' | Out-Null
  Set-Content -LiteralPath "$Dn\src\$leaf" 'new from the folder, longer'
  Start-Sleep -Seconds 2
  $ok = DropAnswer $leaf 'pf' 'Skip this file'
  Check 'R9 folder fence: after Skip the file that was in the folder before is not selected' ($ok -and (DumpNum 'pf' 'selected') -eq 0 -and (Get-Content -LiteralPath "$Dn\pf\$leaf") -match 'old in the folder') "clicked Skip $ok; $(DumpText 'pf')"
  $ok = DropAnswer $leaf 'pf' 'Replace the file'
  Check 'R9 folder fence: after Replace the dropped file is selected' ($ok -and (DumpNum 'pf' 'selected') -eq 1 -and (Get-Content -LiteralPath "$Dn\pf\$leaf") -match 'new from the folder') "clicked Replace $ok; $(DumpText 'pf')"
}

function P10() {
  trap { PfTrap $_; continue }
  Case '10 a picture dragged out of Edge'
  Setup0 (DumpScript 250 12)
  Pf fence create --title Web --rect '700,60,420,300' | Out-Null
  Fill 'Web' 'w' 3
  $bmp = New-Object Drawing.Bitmap 160, 120; $g = [Drawing.Graphics]::FromImage($bmp); $g.Clear([Drawing.Color]::OrangeRed); $g.FillEllipse([Drawing.Brushes]::White, 40, 20, 80, 80); $g.Dispose()
  $bmp.Save("$Dn\pic.png", [Drawing.Imaging.ImageFormat]::Png); $bmp.Dispose()
  $html = '<!doctype html><html><head><meta charset="utf-8"><title>DNPAGE ready</title><style>body{margin:0;font-family:Segoe UI}a{font-size:44px;display:inline-block;margin:10px 20px}img{margin:6px 20px;width:160px;height:120px}</style></head><body><a href="https://example.com/some/page?x=1">LINKHERE</a><br><img id="pic" src="pic.png" alt="pic"></body></html>'
  [IO.File]::WriteAllText("$Dn\page.html", $html, (New-Object Text.UTF8Encoding($false)))
  $edge = Join-Path ([Environment]::GetFolderPath('ProgramFilesX86')) 'Microsoft\Edge\Application\msedge.exe'
  Start-Process $edge -ArgumentList '--no-first-run', '--no-default-browser-check', '--hide-crash-restore-bubble', "--user-data-dir=$Dn\edgeprofile", '--new-window', "file:///$(("$Dn\page.html") -replace '\\', '/')"
  $ew = [IntPtr]::Zero
  for ($i = 0; $i -lt 60; $i++) { foreach ($h in @([W]::Tops('Chrome_WidgetWin_1'))) { if ([W]::Title($h) -match 'DNPAGE') { $ew = $h } }; if ($ew -ne [IntPtr]::Zero) { break }; Start-Sleep -Milliseconds 500 }
  [L]::MoveWindow($ew, 10, 60, 640, 520, $true) | Out-Null
  [G]::MoveTo(1300, 760); Start-Sleep -Seconds 3
  $er = Rect $ew
  $link = OcrFind 'LINKHERE' $er.L $er.T ($er.R - $er.L) ($er.B - $er.T)
  if (-not $link) { Check 'dndout-10 the page shows' $false "window $ew '$([W]::Title($ew))'"; return }
  $pic = @(($link[0]), ($link[1] + 110))
  $f = FR 'Web'
  $before = @(Get-ChildItem -LiteralPath $PfDesk | ForEach-Object { $_.Name })
  RecGo 'dndout-10' 0 30 1140 560 12
  # between the first and the second icon of the fence
  $c1 = CellPt 'Web' 1
  $drop = @(($c1[0] - 40), $c1[1])
  RecM '把网页里的图片拖进栅栏'
  Carry $pic[0] $pic[1] $drop[0] $drop[1]
  RecM '松开鼠标'
  LetGo
  Start-Sleep -Seconds 3
  RecM '结果：栅栏里多出的文件'
  Start-Sleep -Milliseconds 1500
  RecEnd
  $new = @(Get-ChildItem -LiteralPath $PfDesk | Where-Object { $before -notcontains $_.Name })
  $desc = ($new | ForEach-Object { "$($_.Name) ($($_.Length) bytes) in '$(ItemFence $_.Name)'" }) -join '; '
  Check 'dndout-10 the picture arrives as the picture, in the fence' ($new.Count -eq 1 -and $new[0].Name -eq 'pic.png' -and $new[0].Length -gt 500 -and (ItemFence 'pic.png') -eq 'Web') $desc
  $o = Order 'Web'
  Check 'dndout-02 the picture lands where it was let go and is selected' ([array]::IndexOf($o, 'pic') -eq 1 -and (DumpNum 'Web' 'selected') -eq 1) "order $($o -join ', '); $(DumpText 'Web')"
  foreach ($n in $new) { Remove-Item -LiteralPath $n.FullName -Force -ErrorAction SilentlyContinue }
  Start-Sleep -Seconds 1
  $before = @(Get-ChildItem -LiteralPath $PfDesk | ForEach-Object { $_.Name })
  Carry $link[0] $link[1] $drop[0] $drop[1]
  LetGo
  Start-Sleep -Seconds 3
  $new = @(Get-ChildItem -LiteralPath $PfDesk | Where-Object { $before -notcontains $_.Name })
  Check 'dndout-10 a link of the page is still an Internet shortcut' ($new.Count -eq 1 -and $new[0].Name -eq 'LINKHERE.url') (($new | ForEach-Object { $_.Name }) -join '; ')
  $o = Order 'Web'
  Check 'dndout-02 the link lands where it was let go and is selected' ([array]::IndexOf($o, 'LINKHERE') -eq 1 -and (DumpNum 'Web' 'selected') -eq 1) "order $($o -join ', '); $(DumpText 'Web')"
  Get-Process msedge -ErrorAction SilentlyContinue | Where-Object { $_.Path -and $_.StartTime -ge $PfJobStart } | Stop-Process -Force -ErrorAction SilentlyContinue
}

function P08() {
  trap { PfTrap $_; continue }
  Case '08 a link from a source that offers copy and move'
  Setup0
  $src = @'
param([int]$x, [int]$y, $text)
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class DsShow { [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int cmd); }
"@
$f = New-Object Windows.Forms.Form
$f.Text = 'dragsrc url'; $f.StartPosition = 'Manual'; $f.Location = New-Object Drawing.Point($x, $y); $f.Size = New-Object Drawing.Size(240, 120)
$l = New-Object Windows.Forms.Label; $l.Dock = 'Fill'; $l.Text = "link $text"; $f.Controls.Add($l)
$l.Add_MouseDown({
  $d = New-Object Windows.Forms.DataObject
  $ms = New-Object IO.MemoryStream; $b = [Text.Encoding]::Unicode.GetBytes($text + [char]0); $ms.Write($b, 0, $b.Length); $d.SetData('UniformResourceLocatorW', $ms)
  $d.SetData([Windows.Forms.DataFormats]::UnicodeText, $text)
  # DragDropEffects.All is Copy | Move | Scroll: no Link.
  $eff = $l.DoDragDrop($d, [Windows.Forms.DragDropEffects]::All)
  Add-Content "$PSScriptRoot\dragsrc.log" "effect=$eff"
})
$f.Show()
[void][DsShow]::ShowWindow($f.Handle, 1)
[void][DsShow]::ShowWindow($f.Handle, 5)
$f.TopMost = $true
[Windows.Forms.Application]::Run($f)
'@
  [IO.File]::WriteAllText("$PfRun\dragsrc.ps1", $src, (New-Object Text.UTF8Encoding($true)))
  Pf fence create --title Links --rect '700,60,420,300' | Out-Null
  Start-Sleep -Seconds 1
  $proc = Start-Process powershell -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "$PfRun\dragsrc.ps1", '-x', '60', '-y', '500', '-text', 'https://example.com/docs' -WindowStyle Hidden -PassThru
  for ($i = 0; $i -lt 50; $i++) { if ([G]::FindWindowW([NullString]::Value, 'dragsrc url') -ne [IntPtr]::Zero) { break }; Start-Sleep -Milliseconds 200 }
  Start-Sleep -Milliseconds 800
  $f = FR 'Links'
  $before = @(Get-ChildItem -LiteralPath $PfDesk | ForEach-Object { $_.Name })
  Carry 150 570 ($f.x + 200) ($f.y + 150)
  LetGo
  Start-Sleep -Seconds 2
  $said = "$(Get-Content "$PfRun\dragsrc.log" -Tail 1 -ErrorAction SilentlyContinue)"
  $made = @(Get-ChildItem -LiteralPath $PfDesk -Filter '*.url' | Where-Object { $before -notcontains $_.Name })
  Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
  Check 'dndout-08 the source of the link hears Copy, the .url is made' ($said -eq 'effect=Copy' -and $made.Count -eq 1) "source: '$said'; made: $(($made | ForEach-Object { $_.Name }) -join ', ')"
  $made | Remove-Item -Force -ErrorAction SilentlyContinue
}

function P15() {
  trap { PfTrap $_; continue }
  Case '15 Ctrl+Z after 300 icons went to the Recycle Bin'
  Setup0
  Clear-RecycleBin -Force -ErrorAction SilentlyContinue
  Pf fence create --title Many --rect '700,40,880,500' | Out-Null
  Fill 'Many' 'y' 300
  Start-Sleep -Seconds 2
  $inbox0 = @(PfJson item list --fence inbox).Count
  $bin = ItemPt inbox 'Recycle Bin'
  $f = FR 'Many'
  $c0 = CellPt 'Many' 0
  RecGo 'dndout-15' 0 0 1600 860 6
  RecM '全选栅栏里的 300 个文件，拖进回收站'
  [G]::Click($c0[0], $c0[1]); Start-Sleep -Milliseconds 300
  Chord 0x11 0x41; Start-Sleep -Milliseconds 600
  Carry $c0[0] $c0[1] ($bin[0] + 6) ($bin[1] + 6)
  LetGo
  $sw = [Diagnostics.Stopwatch]::StartNew()
  while ($sw.Elapsed.TotalSeconds -lt 60) { $c = -1; try { $c = (FenceGet 'Many').itemCount } catch { }; if ($c -eq 0) { break }; Start-Sleep -Milliseconds 300 }
  Start-Sleep -Seconds 2
  CloseDialogs
  RecM '点一下栅栏，按 Ctrl+Z'
  [G]::Click($f.x + 300, $f.y + 14); Start-Sleep -Milliseconds 400
  Chord 0x11 0x5A
  $sw = [Diagnostics.Stopwatch]::StartNew(); $last = -1; $same = 0
  while ($sw.Elapsed.TotalSeconds -lt 60) {
    $c = -1; try { $c = (FenceGet 'Many').itemCount } catch { }
    if ($c -ge 300) { break }
    if ($c -eq $last -and $c -gt 0) { $same++ } else { $same = 0 }
    if ($same -ge 20) { break }
    $last = $c; Start-Sleep -Milliseconds 300
  }
  Start-Sleep -Seconds 2
  RecM '结果'
  Start-Sleep -Seconds 2
  RecEnd
  Shot '15-after'
  $inFence = (FenceGet 'Many').itemCount
  $loose = @(PfJson item list --fence inbox).Count - $inbox0
  Check 'dndout-15 all 300 files are back in their fence, none loose on the desktop' ($inFence -eq 300 -and $loose -eq 0) "in the fence $inFence, loose in 「桌面」 $loose, on the desktop $(@(Get-ChildItem -LiteralPath $PfDesk -Filter 'y*').Count)"
  $kept = @(PfLogAll | Where-Object { $_ -match 'records of deleted desktop items dropped' }) | Select-Object -Last 1
  Log "orphans: $kept"
}


function P04() {
  trap { PfTrap $_; continue }
  Case '04 files dropped on a zip file in a fence'
  Setup0
  Pf fence create --title Tg --rect '900,60,420,240' | Out-Null
  Pf fence create --title Src --rect '900,340,420,220' | Out-Null
  $zip = Join-Path $PfDesk 'z1 archive.zip'
  Set-Content -LiteralPath "$Dn\seed.txt" 'seed'
  Compress-Archive -Path "$Dn\seed.txt" -DestinationPath $zip
  Set-Content -LiteralPath (Join-Path $PfDesk 'z2 from a fence.txt') 'x'
  Start-Sleep -Seconds 3
  Pf item move $zip --to Tg | Out-Null
  Pf item move (Join-Path $PfDesk 'z2 from a fence.txt') --to Src | Out-Null
  $script:ExSrc = ExOpen "$Dn\src" 10 60 640 420 -Icons
  Set-Content -LiteralPath "$Dn\src\z3 from explorer.txt" 'x'
  Start-Sleep -Seconds 2
  function InZip($name) { try { $z = [IO.Compression.ZipFile]::OpenRead($zip); $n = @($z.Entries | Where-Object { $_.Name -eq $name }).Count; $z.Dispose(); return ($n -gt 0) } catch { return $false } }
  $q = ItemPt 'Tg' 'z1 archive'
  $p = ExSelect $script:ExSrc @('z3 from explorer.txt')
  RecGo 'dndout-04' 0 30 1340 560 12
  RecM '把文件从资源管理器拖到栅栏里的压缩包图标上'
  Carry $p[0] $p[1] $q[0] $q[1]
  $badge = ((OcrText ($q[0] - 60) ($q[1] - 30) 460 170 '04-badge') -replace '\s+', ' ').Trim()
  RecM '松开鼠标'
  LetGo
  Start-Sleep -Seconds 3
  RecM '结果'
  Start-Sleep -Milliseconds 1500
  RecEnd
  $dl = Dialogs; if ($dl) { Shot '04-dialog'; CloseDialogs }
  Check 'dndout-04 a file dropped from File Explorer on a zip file goes into the zip' ((InZip 'z3 from explorer.txt') -and (Test-Path -LiteralPath "$Dn\src\z3 from explorer.txt") -and -not (Test-Path -LiteralPath (Join-Path $PfDesk 'z3 from explorer.txt'))) "badge '$badge'; in the zip $(InZip 'z3 from explorer.txt'); still in the folder $(Test-Path -LiteralPath "$Dn\src\z3 from explorer.txt"); on the desktop $(Test-Path -LiteralPath (Join-Path $PfDesk 'z3 from explorer.txt')); dialogs: $dl"
  Check 'dndout-04 the badge names the zip file' ($badge -match 'Copy to z\S archive') "badge '$badge'"
  $p = ItemPt 'Src' 'z2 from a fence'
  Carry $p[0] $p[1] $q[0] $q[1]
  LetGo
  Start-Sleep -Seconds 3
  $dl = Dialogs; if ($dl) { CloseDialogs }
  Check 'dndout-04 an icon of another fence dropped on the zip file is added to it and stays in its fence' ((InZip 'z2 from a fence.txt') -and (ItemFence 'z2 from a fence.txt') -eq 'Src') "in the zip $(InZip 'z2 from a fence.txt'); fence '$(ItemFence 'z2 from a fence.txt')'; dialogs: $dl"
  # a large file: do the fences answer while Windows compresses it?
  $big = "$Dn\src\z4 big.bin"
  $rnd = New-Object Random 7; $buf = New-Object byte[] (4MB); $fs = [IO.File]::Create($big); foreach ($k in 1..40) { $rnd.NextBytes($buf); $fs.Write($buf, 0, $buf.Length) }; $fs.Close()
  Start-Sleep -Seconds 2
  $h = @([W]::Tops('PecoFence.Fence') | Where-Object { [W]::Title($_) -eq 'Src' })[0]
  $p = ExSelect $script:ExSrc @('z4 big.bin')
  Carry $p[0] $p[1] $q[0] $q[1]
  LetGo
  $sw = [Diagnostics.Stopwatch]::StartNew()
  $ping = [Th]::MaxPing($h, 2500)
  $dlb = Dialogs
  $done = -1
  while ($sw.Elapsed.TotalSeconds -lt 90) { if (InZip 'z4 big.bin') { $done = $sw.ElapsedMilliseconds; break }; Start-Sleep -Milliseconds 500 }
  Check 'dndout-04 the fences answer while a 160 MB file is added to the zip' ($ping -lt 500 -and $done -gt 0) "longest wait for an answer in the first 2.5 s: $ping ms; in the zip after $done ms; windows then: $($dlb.Substring(0, [math]::Min(90, $dlb.Length)))"
  CloseDialogs
}

# Second review of the merged round: S9 (what arrived before an operation was cancelled).
function P17() {
  trap { PfTrap $_; continue }
  Case 'S9 an operation cancelled after some of its files arrived'
  # Windows moves the first file, then stops at one that is open in another program: 取消
  # there ends the operation, and the file that arrived stays in the fence (it did before the
  # review too: this guards the change of S9). A replaced file followed by a cancel, S9
  # itself, could not be made on the test box: Windows asks about taken names last, and a copy
  # of 1.6 GB is over in 0.6 s.
  Setup0 (DumpScript 250 12)
  Pf fence create --title Docs --rect '700,60,300,260' | Out-Null
  $script:ExSrc = ExOpen "$Dn\src" 10 60 640 420 -Icons
  Set-Content -LiteralPath "$Dn\src\r0 新来.txt" 'new name'
  Set-Content -LiteralPath "$Dn\src\r2 占用.txt" 'in use'
  Start-Sleep -Seconds 2
  $lock = [IO.File]::Open("$Dn\src\r2 占用.txt", 'Open', 'Read', 'None')
  $f = FR 'Docs'
  $p = ExSelect $script:ExSrc @('r0 新来.txt', 'r2 占用.txt')
  $pos = LogPos
  Carry $p[0] $p[1] ($f.x + 150) ($f.y + 190)
  LetGo
  Start-Sleep -Seconds 3
  $d1 = Dialogs
  $ok = OcrClick 'Cancel'
  Start-Sleep -Seconds 3
  $lock.Close()
  CloseDialogs
  $cancelled = @(LogSince $pos 'move to desktop cancelled by user').Count -eq 1
  $arrived = Test-Path -LiteralPath (Join-Path $PfDesk 'r0 新来.txt')
  Check 'S9 the test made the case: the first file arrived, then the operation was cancelled at the file in use' ($ok -and $cancelled -and $arrived -and (Test-Path -LiteralPath "$Dn\src\r2 占用.txt") -and $d1 -match 'File In Use') "clicked Cancel $ok; cancelled $cancelled; the first file is on the desktop $arrived; window: $($d1.Substring(0, [math]::Min(80, $d1.Length)))"
  Check 'S9 the file that arrived before the cancel is in the fence it was dropped on' ((ItemFence 'r0 新来.txt') -eq 'Docs') "the file is in '$(ItemFence 'r0 新来.txt')'"
  CloseWindows
}

function P11() {
  trap { PfTrap $_; continue }
  Case '11 the fences while File Explorer asks about a file dragged out of a fence'
  Setup0
  Pf fence create --title Work --rect '1100,60,420,280' | Out-Null
  Pf fence create --title Side --rect '1100,380,420,280' | Out-Null
  foreach ($n in 'dup 重名.txt', 'u2 其他.txt', 'u3 其他.txt') { Set-Content -LiteralPath (Join-Path $PfDesk $n) 'from the fence' }
  Start-Sleep -Seconds 3
  Pf item move (Join-Path $PfDesk 'dup 重名.txt') --to Work | Out-Null
  Pf item move (Join-Path $PfDesk 'u2 其他.txt') (Join-Path $PfDesk 'u3 其他.txt') --to Side | Out-Null
  Set-Content -LiteralPath "$Dn\src\dup 重名.txt" 'in the folder'
  $script:ExSrc = ExOpen "$Dn\src" 10 60 640 420 -Icons
  $rs = Rect $script:ExSrc
  $side = @([W]::Tops('PecoFence.Fence') | Where-Object { [W]::Title($_) -eq 'Side' })[0]
  $p = CellPt 'Work' 0
  RecGo 'dndout-11' 0 30 1560 660 10
  RecM '把文件从栅栏拖进资源管理器，那里已有同名文件'
  Carry $p[0] $p[1] ($rs.L + 420) ($rs.B - 70)
  LetGo
  Start-Sleep -Seconds 2
  $dl = Dialogs
  $h0 = (Rect $side).B - (Rect $side).T
  RecM '资源管理器在提问，这时双击另一个栅栏的标题'
  $sr = Rect $side
  DblClick ($sr.L + 200) ($sr.T + 14); Start-Sleep -Milliseconds 1800
  $h1 = (Rect $side).B - (Rect $side).T
  RecM '结果'
  Start-Sleep -Milliseconds 1500
  RecEnd
  Check 'dndout-11 another fence rolls up on a double-click while Explorer asks Replace or Skip' ($dl -match 'Replace or Skip' -and $h0 -gt 200 -and $h1 -lt 100) "dialog: $($dl.Substring(0, [math]::Min(80, $dl.Length))); height of the other fence $h0 before, $h1 after the double-click"
  $ok = OcrClick 'Replace the file'
  Start-Sleep -Seconds 3
  CloseDialogs
  $inFolder = "$(Get-Content -LiteralPath "$Dn\src\dup 重名.txt" -ErrorAction SilentlyContinue)"
  Check 'dndout-11 the move goes through after the answer' ($ok -and $inFolder -eq 'from the fence' -and -not (Test-Path -LiteralPath (Join-Path $PfDesk 'dup 重名.txt')) -and (FenceGet 'Work').itemCount -eq 0) "clicked Replace $ok; the folder's file says '$inFolder'; Work has $((FenceGet 'Work').itemCount) icons"
  # Review R7: the answer Skip. The effect of the drag was taken from the keys (a move) when
  # File Explorer went on in the background; the icon must stay in its fence all the same.
  Set-Content -LiteralPath (Join-Path $PfDesk 'dup 不动.txt') 'from the fence'
  Set-Content -LiteralPath "$Dn\src\dup 不动.txt" 'in the folder'
  Start-Sleep -Seconds 3
  Pf item move (Join-Path $PfDesk 'dup 不动.txt') --to Work | Out-Null
  Start-Sleep -Seconds 1
  $p = ItemPt 'Work' 'dup 不动'
  Carry $p[0] $p[1] ($rs.L + 420) ($rs.B - 70)
  LetGo
  Start-Sleep -Seconds 2
  $ok = OcrClick 'Skip this file'
  Start-Sleep -Seconds 3
  CloseDialogs
  $stayed = (ItemFence 'dup 不动.txt') -eq 'Work' -and (Test-Path -LiteralPath (Join-Path $PfDesk 'dup 不动.txt')) -and "$(Get-Content -LiteralPath "$Dn\src\dup 不动.txt")" -eq 'in the folder'
  Check 'R7 after Skip in File Explorer''s question the icon is still in its fence and both files are as they were' ($ok -and $stayed) "clicked Skip $ok; the file is in '$(ItemFence 'dup 不动.txt')'; the folder's file says '$(Get-Content -LiteralPath "$Dn\src\dup 不动.txt" -ErrorAction SilentlyContinue)'"
  # a move without a question, a copy with Ctrl: the files and the icons end where they should
  foreach ($n in 'm1 移动.txt', 'c1 复制.txt') { Set-Content -LiteralPath (Join-Path $PfDesk $n) 'x' }
  Start-Sleep -Seconds 3
  Pf item move (Join-Path $PfDesk 'm1 移动.txt') (Join-Path $PfDesk 'c1 复制.txt') --to Work | Out-Null
  Pf fence set Work sort name | Out-Null
  Start-Sleep -Seconds 1
  $p = ItemPt 'Work' 'm1 移动'
  Carry $p[0] $p[1] ($rs.L + 420) ($rs.B - 70)
  LetGo
  Start-Sleep -Seconds 2
  $p = ItemPt 'Work' 'c1 复制'
  Carry $p[0] $p[1] ($rs.L + 420) ($rs.B - 70) @(0x11)
  LetGo @(0x11)
  Start-Sleep -Seconds 2
  $moved = (Test-Path -LiteralPath "$Dn\src\m1 移动.txt") -and -not (Test-Path -LiteralPath (Join-Path $PfDesk 'm1 移动.txt'))
  $copied = (Test-Path -LiteralPath "$Dn\src\c1 复制.txt") -and (ItemFence 'c1 复制.txt') -eq 'Work'
  $fin = @(PfLogAll | Where-Object { $_ -match 'drag-out finished' }) | Select-Object -Last 2 | ForEach-Object { if ($_ -match 'outcome=(\S+ \S+)') { $Matches[1] } }
  Check 'dndout-11 a plain move and a Ctrl copy out of the fence still end as before' ($moved -and $copied) "moved $moved, copied $copied; outcomes $($fin -join ' ')"
}

function P06() {
  trap { PfTrap $_; continue }
  Case '06 a copy dragged out of a fence onto the bare desktop'
  Setup0 (DumpScript 250 12)
  Pf fence create --title Work --rect '900,60,420,300' | Out-Null
  foreach ($n in 'k1 复制.txt', 'k2 链接.txt') { Set-Content -LiteralPath (Join-Path $PfDesk $n) 'x' }
  Start-Sleep -Seconds 3
  Pf item move (Join-Path $PfDesk 'k1 复制.txt') (Join-Path $PfDesk 'k2 链接.txt') --to Work | Out-Null
  Pf fence set Work sort name | Out-Null
  Start-Sleep -Seconds 1
  function CellOf($file) {
    $g = FenceGet inbox
    $id = (@(PfJson item list --fence inbox) | Where-Object { $_.fileName -eq $file } | Select-Object -First 1).id
    if ($id -and $g.desktopCells) { return (($g.desktopCells."$id") -join ',') }
    return "not in the desktop fence ('$(ItemFence $file)')"
  }
  $spot = FreeSpot 500 500
  $want = "$([math]::Floor(($spot[0] - 4) / 80)),$([math]::Floor(($spot[1] - 4) / 96))"
  $p = ItemPt 'Work' 'k1 复制'
  RecGo 'dndout-06' 0 0 1340 860 12
  RecM '按住 Ctrl 把图标从栅栏拖到桌面空白处'
  Carry $p[0] $p[1] $spot[0] $spot[1] @(0x11)
  RecM '松开鼠标'
  LetGo @(0x11)
  [G]::MoveTo($spot[0] + 200, $spot[1] - 140)
  Start-Sleep -Seconds 3
  RecM '结果：副本出现的位置'
  Start-Sleep -Milliseconds 1500
  RecEnd
  $cell = CellOf 'k1 复制 - Copy.txt'
  Check 'dndout-06 the copy made with Ctrl lands in the cell where it was let go' ($cell -eq $want) "let go at $($spot -join ','), cell $want; the copy is in cell $cell"
  $spot2 = FreeSpot 500 300
  $want2 = "$([math]::Floor(($spot2[0] - 4) / 80)),$([math]::Floor(($spot2[1] - 4) / 96))"
  $p = ItemPt 'Work' 'k2 链接'
  Carry $p[0] $p[1] $spot2[0] $spot2[1] @(0x12)
  LetGo @(0x12)
  Start-Sleep -Seconds 3
  $cell = CellOf 'k2 链接 - Shortcut.lnk'
  Check 'dndout-06 the shortcut made with Alt lands in the cell where it was let go' ($cell -eq $want2) "let go at $($spot2 -join ','), cell $want2; the shortcut is in cell $cell"

  Case '06 files dragged from File Explorer onto the bare desktop'
  $script:ExSrc = ExOpen "$Dn\src" 10 60 640 380 -Icons
  foreach ($n in 'e1 图片.png', 'e2 图片.png', 'e3 图片.png', 'e4 图片.png') { Set-Content -LiteralPath "$Dn\src\$n" 'x' }
  Start-Sleep -Seconds 2
  $spot3 = FreeSpot 700 640
  $want3 = "$([math]::Floor(($spot3[0] - 4) / 80)),$([math]::Floor(($spot3[1] - 4) / 96))"
  $p = ExSelect $script:ExSrc @('e1 图片.png')
  RecGo 'dndout-06b' 0 0 1340 860 12
  RecM '把文件从资源管理器拖到桌面空白处'
  Carry $p[0] $p[1] $spot3[0] $spot3[1]
  RecM '松开鼠标'
  LetGo
  [G]::MoveTo($spot3[0] + 200, $spot3[1] - 140)
  Start-Sleep -Seconds 3
  RecM '结果：文件出现的位置'
  Start-Sleep -Milliseconds 1500
  RecEnd
  $cell = CellOf 'e1 图片.png'
  Check 'dndout-06 a file dragged from File Explorer onto the bare desktop lands in the cell where it was let go' ($cell -eq $want3) "let go at $($spot3 -join ','), cell $want3; the file is in cell $cell"
  $spot4 = FreeSpot 760 520
  $c4 = @([math]::Floor(($spot4[0] - 4) / 80), [math]::Floor(($spot4[1] - 4) / 96))
  $p = ExSelect $script:ExSrc @('e2 图片.png', 'e3 图片.png', 'e4 图片.png')
  Carry $p[0] $p[1] $spot4[0] $spot4[1]
  LetGo
  [G]::MoveTo($spot4[0] + 200, $spot4[1] - 140)
  Start-Sleep -Seconds 4
  $cells = @('e2 图片.png', 'e3 图片.png', 'e4 图片.png' | ForEach-Object { CellOf $_ })
  $near = @($cells | Where-Object { $xy = $_ -split ','; $xy.Count -eq 2 -and [math]::Abs([int]$xy[0] - $c4[0]) -le 2 -and [math]::Abs([int]$xy[1] - $c4[1]) -le 2 }).Count
  Check 'dndout-06 three files dragged there land around that place' ($near -eq 3) "let go at cell $($c4 -join ','); the files are in cells $($cells -join ' ')"
  # no drag: a new file while the pointer rests on the bare desktop goes to the first free cell
  Start-Sleep -Seconds 2
  $rest = FreeSpot 600 760
  [G]::MoveTo($rest[0], $rest[1]); Start-Sleep -Seconds 1
  Set-Content -LiteralPath (Join-Path $PfDesk 'n1 新文件.png') 'x'
  Start-Sleep -Seconds 3
  $cell = CellOf 'n1 新文件.png'
  $under = "$([math]::Floor(($rest[0] - 4) / 80)),$([math]::Floor(($rest[1] - 4) / 96))"
  Check 'dndout-06 a file that appears without a drag still goes to the first free cell' ($cell -match '^[01],' -and $cell -ne $under) "pointer at cell $under; the new file is in cell $cell"

  Case '16 a right-button drag from File Explorer onto the bare desktop, a slow pick from the menu'
  Set-Content -LiteralPath "$Dn\src\e5 右键.png" 'x'
  Start-Sleep -Seconds 2
  $spot5 = FreeSpot 420 700
  $want5 = "$([math]::Floor(($spot5[0] - 4) / 80)),$([math]::Floor(($spot5[1] - 4) / 96))"
  $p = ExSelect $script:ExSrc @('e5 右键.png')
  $pos = LogPos
  RecGo 'dndout-16' 0 0 1340 860 12
  RecM '用右键把文件从资源管理器拖到桌面空白处'
  Carry $p[0] $p[1] $spot5[0] $spot5[1] -Right
  RecM '松开鼠标，菜单出现，停五秒'
  LetGo -Right
  $m = MenuWin 3
  Start-Sleep -Seconds 5
  RecM '点 Copy here（复制到当前位置）'
  $row = @(MenuRows $m) | Where-Object { $_.text -match '^Copy here' } | Select-Object -First 1
  if ($row) { [G]::Click([int](($row.L + $row.R) / 2), [int](($row.T + $row.B) / 2)) } else { CloseMenus }
  [G]::MoveTo($spot5[0] + 200, $spot5[1] - 140)
  Start-Sleep -Seconds 3
  RecM '结果：文件出现的位置'
  Start-Sleep -Milliseconds 1500
  RecEnd
  $cell = CellOf 'e5 右键.png'
  $line = @(LogSince $pos 'a menu that opened with a release over the bare desktop closed') | Select-Object -Last 1
  Check 'dndout-16 a file dragged with the right button onto the bare desktop lands where it was let go, however long the menu stood' ($row -and $cell -eq $want5) "let go at $($spot5 -join ','), cell $want5; five seconds on the menu; the file is in cell $cell; $line"

  Case '06 files let go on the bare desktop a few pixels beside a fence (as icons of our own, dndin-03)'
  Set-Content -LiteralPath "$Dn\src\e6 缝隙.png" 'x'
  Start-Sleep -Seconds 2
  $f = FR 'Work'
  $gx = $f.x - 4; $gy = $f.y + 150
  $p = ExSelect $script:ExSrc @('e6 缝隙.png')
  $pos = LogPos
  Carry $p[0] $p[1] $gx $gy
  # what is under the pointer while the file is held (the fence's grab frame is away then)
  $under = [W]::RootClassAt($gx, $gy)
  LetGo
  [G]::MoveTo($gx - 120, $gy + 330)
  Start-Sleep -Seconds 4
  $in = ItemFence 'e6 缝隙.png'
  $line = @(LogSince $pos 'new desktop files after a drop beside a fence') | Select-Object -Last 1
  Check 'dndout-06 a file from File Explorer let go 4 px beside a fence goes into that fence, selected' ($under -match 'Progman|WorkerW' -and $in -eq 'Work' -and (DumpNum 'Work' 'selected') -eq 1) "under the pointer: $under; the file is in '$in'; $(DumpText 'Work'); $line"
  # Windows gave the desktop the foreground when it took the drop: the fence claims it, and the
  # keys act on the dropped file as after a drop on the fence itself.
  $fgB = Fg
  [G]::Press(0x71); Start-Sleep -Milliseconds 900
  $boxB = WaitWin 'PecoFence.Rename' 2
  [G]::Press(0x1B); Start-Sleep -Milliseconds 500
  Check 'after a file is let go beside a fence that fence has the keyboard: F2 opens the name box of the dropped file' ($fgB -match "PecoFence\.Fence 'Work'" -and $boxB -ne [IntPtr]::Zero) "foreground after the drop: $fgB; name box $boxB"
  $p = ItemPt 'Work' 'k2 链接'
  Carry $p[0] $p[1] $gx ($gy + 40) @(0x11)
  LetGo @(0x11)
  [G]::MoveTo($gx - 120, $gy + 330)
  Start-Sleep -Seconds 4
  $in2 = ItemFence 'k2 链接 - Copy.txt'
  Check 'dndout-06 a copy dragged out of a fence with Ctrl and let go 4 px beside a fence goes into that fence' ($in2 -eq 'Work' -and (ItemFence 'k2 链接.txt') -eq 'Work') "the copy is in '$in2'; the original in '$(ItemFence 'k2 链接.txt')'"

  Case '06 a drop of several files: the ones that come later belong to it too (review R6)'
  # A copy writes its files one after another: the second one is made here 1.5 s after the drop.
  Set-Content -LiteralPath "$Dn\src\e7 一批.png" 'x'
  Start-Sleep -Seconds 2
  $p = ExSelect $script:ExSrc @('e7 一批.png')
  Carry $p[0] $p[1] $gx ($gy + 80)
  LetGo
  [G]::MoveTo($gx - 120, $gy + 330)
  Start-Sleep -Milliseconds 1500
  Set-Content -LiteralPath (Join-Path $PfDesk 'e8 一批.png') 'x'
  Start-Sleep -Seconds 4
  Check 'R6 beside a fence: the file that comes 1.5 s after the first goes into the fence too, both selected' ((ItemFence 'e7 一批.png') -eq 'Work' -and (ItemFence 'e8 一批.png') -eq 'Work' -and (DumpNum 'Work' 'selected') -eq 2) "first in '$(ItemFence 'e7 一批.png')', second in '$(ItemFence 'e8 一批.png')'; $(DumpText 'Work')"
  Set-Content -LiteralPath "$Dn\src\e9 一批.png" 'x'
  Start-Sleep -Seconds 2
  $spot6 = FreeSpot 300 560
  $c6 = @([math]::Floor(($spot6[0] - 4) / 80), [math]::Floor(($spot6[1] - 4) / 96))
  $p = ExSelect $script:ExSrc @('e9 一批.png')
  Carry $p[0] $p[1] $spot6[0] $spot6[1]
  LetGo
  [G]::MoveTo($spot6[0] + 200, $spot6[1] - 100)
  Start-Sleep -Milliseconds 1500
  Set-Content -LiteralPath (Join-Path $PfDesk 'e10 一批.png') 'x'
  Start-Sleep -Seconds 4
  $cells = @('e9 一批.png', 'e10 一批.png' | ForEach-Object { CellOf $_ })
  $near = @($cells | Where-Object { $xy = $_ -split ','; $xy.Count -eq 2 -and [math]::Abs([int]$xy[0] - $c6[0]) -le 1 -and [math]::Abs([int]$xy[1] - $c6[1]) -le 1 }).Count
  Check 'R6 on the bare desktop: the file that comes 1.5 s after the first lands beside it' ($near -eq 2) "let go at cell $($c6 -join ','); the files are in cells $($cells -join ' ')"

  Case '06 a release that is no drag places nothing (review R5)'
  Start-Sleep -Seconds 4
  Set-Content -LiteralPath "$Dn\note.txt" (@('line of text') * 30)
  $np = Start-Process notepad.exe "$Dn\note.txt" -PassThru
  Start-Sleep -Seconds 3
  $h = [W]::Tops('Notepad') | Select-Object -First 1
  if ($h) { [L]::MoveWindow($h, 60, 460, 420, 300, $true) | Out-Null }
  Start-Sleep -Seconds 1
  $spot7 = FreeSpot 700 520
  $pos = LogPos
  [G]::MoveTo(200, 600); Start-Sleep -Milliseconds 200
  [G]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 200
  Glide 200 600 $spot7[0] $spot7[1] 12 30
  $under = [W]::RootClassAt($spot7[0], $spot7[1])
  [G]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 600
  Set-Content -LiteralPath (Join-Path $PfDesk 'n2 无关.png') 'x'
  Start-Sleep -Seconds 3
  $cell = CellOf 'n2 无关.png'
  $at = "$([math]::Floor(($spot7[0] - 4) / 80)),$([math]::Floor(($spot7[1] - 4) / 96))"
  $heard = @(LogSince $pos 'ended over the bare desktop|let go of the mouse over the bare desktop').Count
  Stop-Process -Id $np.Id -Force -ErrorAction SilentlyContinue
  Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  Check 'R5 a text selection that ends over the bare desktop is no drop: a file that is new right after goes to the first free cell' ($under -match 'Progman|WorkerW' -and $heard -eq 0 -and $cell -ne $at -and $cell -match '^[0-2],') "released over $under at cell $at; taken for a drop $heard times; the new file is in cell $cell"

  Case '06 a drop beside a fence: later files leave the selection alone, and a drop elsewhere ends it (review 2, S8)'
  Start-Sleep -Seconds 4
  Set-Content -LiteralPath "$Dn\src\e11 先.png" 'x'; Set-Content -LiteralPath "$Dn\src\e12 后.png" 'x'
  Start-Sleep -Seconds 2
  $p = ExSelect $script:ExSrc @('e11 先.png')
  Carry $p[0] $p[1] $gx ($gy + 100) @() -rest 300
  LetGo
  Start-Sleep -Milliseconds 900
  # the user selects another icon of the fence, then a later file of the "same drop" arrives
  $mine = ItemPt 'Work' 'k1 复制'
  [G]::Click($mine[0], $mine[1]); Start-Sleep -Milliseconds 500
  Set-Content -LiteralPath (Join-Path $PfDesk 'e13 晚到.png') 'x'
  Start-Sleep -Seconds 3
  Check 'S8 a later file of a drop beside a fence goes into the fence and leaves the user''s selection alone' ((ItemFence 'e13 晚到.png') -eq 'Work' -and (DumpNum 'Work' 'selected') -eq 1 -and (DumpText 'Work') -match 'focused=Some\("k1') "the later file is in '$(ItemFence 'e13 晚到.png')'; $(DumpText 'Work')"
  Start-Sleep -Seconds 4
  # a copy let go beside the fence, and within three seconds another file let go far from it
  Set-Content -LiteralPath "$Dn\src\e14 旁边.png" 'x'
  Start-Sleep -Seconds 2
  $spot8 = FreeSpot 300 640
  $far = ExItem $script:ExSrc 'e12 后.png'
  $pFar = ExPt $far
  $p = ExSelect $script:ExSrc @('e14 旁边.png')
  Carry $p[0] $p[1] $gx ($gy + 100) @(0x11) -rest 200
  LetGo @(0x11)
  Carry $pFar[0] $pFar[1] $spot8[0] $spot8[1] @() -rest 200
  LetGo
  [G]::MoveTo($spot8[0] + 200, $spot8[1] - 100)
  Start-Sleep -Seconds 4
  Check 'S8 a file let go elsewhere on the bare desktop right after a drop beside a fence stays on the desktop' ((ItemFence 'e14 旁边.png') -eq 'Work' -and (ItemFence 'e12 后.png') -ne 'Work' -and -not (Test-Path -LiteralPath "$Dn\src\e12 后.png")) "the first file is in '$(ItemFence 'e14 旁边.png')', the second in '$(ItemFence 'e12 后.png')', cell $(CellOf 'e12 后.png')"

  Case '06 the frame outside a fence''s edges is away while a drag is on and back when it has ended'
  # st-marquee's frame (a press up to 4 DIPs outside an edge resizes the fence) takes no drop:
  # during a drag the strip must be the bare desktop, after it the frame again.
  Start-Sleep -Seconds 4
  Set-Content -LiteralPath "$Dn\src\e15 边缘.png" 'x'
  Start-Sleep -Seconds 2
  $ex = $f.x - 2; $ey = $f.y + 150
  $rest = FreeSpot 420 560
  $c0 = [W]::RootClassAt($ex, $ey)
  $p = ExSelect $script:ExSrc @('e15 边缘.png')
  Carry $p[0] $p[1] $rest[0] $rest[1] @() -rest 500
  $held = [W]::RootClassAt($ex, $ey)
  [G]::Press(0x1B); Start-Sleep -Milliseconds 200
  LetGo
  Start-Sleep -Milliseconds 300
  $afterEsc = [W]::RootClassAt($ex, $ey)
  $p = ExSelect $script:ExSrc @('e15 边缘.png')
  Carry $p[0] $p[1] $rest[0] $rest[1] @() -rest 300
  LetGo
  Start-Sleep -Milliseconds 300
  $afterDrop = [W]::RootClassAt($ex, $ey)
  $p = ItemPt 'Work' 'k1 复制'
  Carry $p[0] $p[1] ($rest[0] + 160) $rest[1] @() -rest 500
  $own = [W]::RootClassAt($ex, $ey)
  [G]::Press(0x1B); Start-Sleep -Milliseconds 200
  LetGo
  Start-Sleep -Milliseconds 300
  $ownAfter = [W]::RootClassAt($ex, $ey)
  Check 'the frame stands 2 px outside the fence before a drag, and 0.3 s after a drag of File Explorer ended with Esc, after one that was dropped, and after a drag of our own' ($c0 -eq 'PecoFence.GrabEdge' -and $afterEsc -eq 'PecoFence.GrabEdge' -and $afterDrop -eq 'PecoFence.GrabEdge' -and $ownAfter -eq 'PecoFence.GrabEdge') "before $c0; after Esc $afterEsc; after the drop $afterDrop; after our own drag $ownAfter"
  Check 'while a file of File Explorer or an icon of a fence is held, that strip is the bare desktop' ($held -match 'Progman|WorkerW' -and $own -match 'Progman|WorkerW') "File Explorer's drag: $held; our own: $own"
  # and it works: a press there right after the drag resizes the fence
  $w0 = FR 'Work'
  [G]::MoveTo($ex, $ey); Start-Sleep -Milliseconds 150
  [G]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 150
  Glide $ex $ey ($ex - 30) $ey 6 30
  [G]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 700
  $w1 = FR 'Work'
  Check 'a press 2 px outside the fence''s left edge right after a drag resizes the fence' ($w1.x -le $w0.x - 25 -and $w1.x -ge $w0.x - 35) "left edge at $($w0.x) before, $($w1.x) after a drag of 30 px"

  Case '06 a drag whose program ends while the button is held: the frames come back (review 3, T7)'
  $src = @'
param([int]$x, [int]$y)
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class DsShow2 { [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int cmd); }
"@
$f = New-Object Windows.Forms.Form
$f.Text = 'dragsrc gone'; $f.StartPosition = 'Manual'; $f.Location = New-Object Drawing.Point($x, $y); $f.Size = New-Object Drawing.Size(240, 120)
$l = New-Object Windows.Forms.Label; $l.Dock = 'Fill'; $l.Text = 'drag me'; $f.Controls.Add($l)
$l.Add_MouseDown({
  $d = New-Object Windows.Forms.DataObject
  $d.SetData([Windows.Forms.DataFormats]::UnicodeText, 'text')
  [void]$l.DoDragDrop($d, [Windows.Forms.DragDropEffects]::Copy)
})
$f.Show()
[void][DsShow2]::ShowWindow($f.Handle, 1)
[void][DsShow2]::ShowWindow($f.Handle, 5)
$f.TopMost = $true
[Windows.Forms.Application]::Run($f)
'@
  [IO.File]::WriteAllText("$PfRun\dragsrc2.ps1", $src, (New-Object Text.UTF8Encoding($true)))
  $f = FR 'Work'
  $ex = $f.x - 2; $ey = $f.y + 150
  $proc = Start-Process powershell -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "$PfRun\dragsrc2.ps1", '-x', '60', '-y', '500' -WindowStyle Hidden -PassThru
  for ($i = 0; $i -lt 50; $i++) { if ([G]::FindWindowW([NullString]::Value, 'dragsrc gone') -ne [IntPtr]::Zero) { break }; Start-Sleep -Milliseconds 200 }
  Start-Sleep -Milliseconds 800
  $c0 = [W]::RootClassAt($ex, $ey)
  [G]::MoveTo(150, 570); Start-Sleep -Milliseconds 200
  [G]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 220
  Glide 150 570 330 620 10 30
  Start-Sleep -Milliseconds 600
  $held = [W]::RootClassAt($ex, $ey)
  Stop-Process -Id $proc.Id -Force
  Start-Sleep -Milliseconds 500
  [G]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
  Start-Sleep -Milliseconds 1300
  $after = [W]::RootClassAt($ex, $ey)
  Check 'T7 the frames went for the drag and are back 1.3 s after the button came up, although the program that dragged had ended' ($held -match 'Progman|WorkerW' -and $after -eq 'PecoFence.GrabEdge') "before the drag $c0; while it was held $held; after the program ended and the button came up $after"
  # whatever the outcome, a drag that ends normally puts things right for what follows
  $p = ExSelect $script:ExSrc @('e15 边缘.png')
  if ($p) { Carry $p[0] $p[1] ($p[0] + 60) ($p[1] + 40) @() -rest 200; [G]::Press(0x1B); Start-Sleep -Milliseconds 200; LetGo }

  Case '06 a paste into the fence while a drop beside it still brings files (review 3, T15)'
  Start-Sleep -Seconds 4
  Set-Content -LiteralPath "$Dn\src\e16 先到.png" 'x'
  Set-Content -LiteralPath "$Dn\clip 粘贴.txt" 'pasted'
  Set-Clipboard -Path "$Dn\clip 粘贴.txt"
  Start-Sleep -Seconds 2
  $f = FR 'Work'
  $p = ExSelect $script:ExSrc @('e16 先到.png')
  Carry $p[0] $p[1] ($f.x - 6) ($f.y + 200) @() -rest 300
  LetGo
  Start-Sleep -Milliseconds 700
  # the paste goes where the keyboard is: a click on the fence's title (Windows gave the
  # desktop the foreground when it took the drop)
  [G]::Click($f.x + 200, $f.y + 14); Start-Sleep -Milliseconds 300
  $fg = Fg
  Chord 0x11 0x56; Start-Sleep -Milliseconds 800
  Set-Content -LiteralPath (Join-Path $PfDesk 'e17 晚到.png') 'x'
  Start-Sleep -Seconds 3
  Check 'T15 a later file of the drop beside the fence goes into the fence and is not added to what the paste selected' ((ItemFence 'e16 先到.png') -eq 'Work' -and (ItemFence 'clip 粘贴.txt') -eq 'Work' -and (ItemFence 'e17 晚到.png') -eq 'Work' -and (DumpNum 'Work' 'selected') -eq 1 -and (DumpText 'Work') -match 'focused=Some\("clip') "dropped file in '$(ItemFence 'e16 先到.png')', pasted file in '$(ItemFence 'clip 粘贴.txt')', later file in '$(ItemFence 'e17 晚到.png')'; foreground at the paste $fg; $(DumpText 'Work')"
}

if (-not (Get-Variable Part -ErrorAction SilentlyContinue)) { $Part = 'ABCD' }
if (-not (Get-Variable Only -ErrorAction SilentlyContinue)) { $Only = '' }
function Wanted($id) { return (-not $Only) -or (($Only -split ',') -contains $id) }
if ($Part -match 'A') {
  if (Wanted '02') { P02 }
  if (Wanted '03') { P03 }
  if (Wanted '07') { P07 }
  if (Wanted '05') { P05 }
}
if ($Part -match 'B') {
  if (Wanted '10') { P10 }
  if (Wanted '08') { P08 }
  if (Wanted '15') { P15 }
}
if ($Part -match 'D') {
  if (Wanted '04') { P04 }
  if (Wanted '17') { P17 }
}
if ($Part -match 'C') {
  if (Wanted '11') { P11 }
  if (Wanted '06') { P06 }
}
Case 'cleanup'
CloseMenus
CloseDialogs
CloseWindows
Clear-RecycleBin -Force -ErrorAction SilentlyContinue
