# Shared by the steps of the boxes a fence types in itself (plugin-editor.ps1,
# plugin-editor-keys.ps1): the open box as the fence's debug dump tells it, the rows'
# rectangles, keys and the pointer. $script:BoxFence is the fence's title.
if (-not $script:BoxFence) { $script:BoxFence = 'Ime' }
Add-Type @'
using System; using System.Text; using System.Collections.Generic; using System.Runtime.InteropServices;
public static class Bx {
  [StructLayout(LayoutKind.Sequential)] public struct R { public int l, t, r, b; }
  [StructLayout(LayoutKind.Sequential)] public struct P { public int x, y; }
  [StructLayout(LayoutKind.Sequential)] public struct GTI { public int size, flags; public IntPtr active, focus, capture, menu, movesize, caret; public R rc; }
  [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] static extern IntPtr GetKeyboardLayout(uint tid);
  [DllImport("user32.dll")] static extern bool GetGUIThreadInfo(uint tid, ref GTI g);
  [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr h, ref P p);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern IntPtr FindWindowExW(IntPtr parent, IntPtr after, IntPtr cls, IntPtr title);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out R r);
  [DllImport("user32.dll")] static extern void mouse_event(uint f, int dx, int dy, uint data, UIntPtr extra);
  [StructLayout(LayoutKind.Sequential)] struct CI { public int size, flags; public IntPtr cursor; public P at; }
  [DllImport("user32.dll")] static extern bool GetCursorInfo(ref CI c);
  [DllImport("user32.dll")] static extern IntPtr LoadCursorW(IntPtr inst, IntPtr name);
  // The left button goes down or up where the pointer is; a second press right after the first.
  public static void Button(bool down) { mouse_event(down ? 2u : 4u, 0, 0, 0, UIntPtr.Zero); }
  public static void Wheel(int notches) { mouse_event(0x0800, 0, 0, (uint)(notches * 120), UIntPtr.Zero); }
  public static void Twice() { Button(true); Button(false); System.Threading.Thread.Sleep(60); Button(true); Button(false); }
  public static void Thrice() { Twice(); System.Threading.Thread.Sleep(60); Button(true); Button(false); }
  // Whether the pointer shows the I-beam.
  public static bool IBeam() { var c = new CI(); c.size = Marshal.SizeOf(typeof(CI)); return GetCursorInfo(ref c) && c.cursor == LoadCursorW(IntPtr.Zero, (IntPtr)32513); }
  public static string Layout() { uint pid; uint tid = GetWindowThreadProcessId(GetForegroundWindow(), out pid); return ((long)GetKeyboardLayout(tid) & 0xFFFF).ToString("x4"); }
  public static string FgClass() { var s = new StringBuilder(256); GetClassNameW(GetForegroundWindow(), s, 256); return s.ToString(); }
  // The system caret of the window in front, in screen px: "x,y,height", or "-".
  public static string Caret() {
    uint pid; uint tid = GetWindowThreadProcessId(GetForegroundWindow(), out pid);
    var g = new GTI(); g.size = Marshal.SizeOf(typeof(GTI));
    if (!GetGUIThreadInfo(tid, ref g) || g.caret == IntPtr.Zero) return "-";
    var p = new P { x = g.rc.l, y = g.rc.t }; ClientToScreen(g.caret, ref p);
    return p.x + "," + p.y + "," + (g.rc.b - g.rc.t);
  }
  // Every visible top-level window, the shell's bands included: "class | rect".
  public static string[] Tops() {
    var list = new List<string>(); IntPtr h = IntPtr.Zero;
    while ((h = FindWindowExW(IntPtr.Zero, h, IntPtr.Zero, IntPtr.Zero)) != IntPtr.Zero) {
      if (!IsWindowVisible(h)) continue;
      var c = new StringBuilder(256); GetClassNameW(h, c, 256); R r; GetWindowRect(h, out r);
      if (r.r - r.l <= 0 || r.b - r.t <= 0) continue;
      list.Add(c + " | " + r.l + "," + r.t + "," + r.r + "," + r.b);
    }
    return list.ToArray();
  }
}
'@
function Ev([string]$fid) { return "$(@((FenceOut $fid) -split [char]10 | Where-Object { $_ -like 'event:*' })[0])".TrimEnd() }
function Field([string]$name) { if ((Ev $script:F) -match " $name=(\S*) ") { return $Matches[1] }; return '?' }
function WaitEv($pattern, $sec = 6) {
  for ($n = 0; $n -lt $sec * 5; $n++) { if ((Ev $script:F) -match $pattern) { return $true }; Start-Sleep -Milliseconds 200 }
  return $false
}
function CellRects($w) {
  $v = DumpVal $w 'script_cells'
  if (-not $v -or $v -eq '-') { return @() }
  return @($v -split ';' | ForEach-Object { $pair = $_ -split ':'; $n = $pair[1] -split ','
    [pscustomobject]@{ i = [int]$pair[0]; l = [double]$n[0]; t = [double]$n[1]; r = [double]$n[2]; b = [double]$n[3] } })
}
function Hit($row, $cell = 0) { $w = DumpOf $script:BoxFence 5; return @(CellRects $w | Where-Object { $_.i -eq $row * 100 + $cell }) | Select-Object -First 1 }
function Mid($r, $fx = 0.5) {
  $w = DumpOf $script:BoxFence 5
  return @([int]($w.l + [double](DumpVal $w 'content_x') + ($r.l + ($r.r - $r.l) * $fx)), [int]($w.t + [double](DumpVal $w 'content_y') + ($r.t + $r.b) / 2))
}
function ClickAt($r, $fx = 0.5) { $p = Mid $r $fx; [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 300; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 700 }
function Keys([string]$letters, [int]$gap = 60) { foreach ($ch in $letters.ToUpper().ToCharArray()) { [G]::Press([uint16][int]$ch); Start-Sleep -Milliseconds $gap } }
# The open box as the fence's dump tells it: "row text sel comp caret" ('-' for none), 'closed'.
function Box() {
  Start-Sleep -Milliseconds 500
  $w = DumpOf $script:BoxFence 5
  $row = DumpVal $w 'box'
  if (-not $row) { return 'closed' }
  return "$row $(DumpVal $w 'box_text') $(DumpVal $w 'box_sel') $(DumpVal $w 'box_comp') $(DumpVal $w 'box_caret')"
}
# More of the open box: "scrollx,scrolly undo,redo".
function BoxMore() { $w = DumpOf $script:BoxFence 5; return "$(DumpVal $w 'box_scroll') $(DumpVal $w 'box_steps')" }
# A point of a row's rectangle in screen px: fx and fy as parts of its width and height.
function At($r, $fx = 0.5, $fy = 0.5) {
  $w = DumpOf $script:BoxFence 5
  return @([int]($w.l + [double](DumpVal $w 'content_x') + ($r.l + ($r.r - $r.l) * $fx)), [int]($w.t + [double](DumpVal $w 'content_y') + ($r.t + ($r.b - $r.t) * $fy)))
}
# Shift, Ctrl or both held around one key.
function With([int[]]$mods, [int]$vk) { foreach ($m in $mods) { [G]::KeyDown($m) }; Start-Sleep -Milliseconds 30; [G]::Press($vk); Start-Sleep -Milliseconds 30; foreach ($m in $mods) { [G]::KeyUp($m) }; Start-Sleep -Milliseconds 80 }
function LayoutTo([string]$want) {
  for ($i = 0; $i -lt 6 -and [Bx]::Layout() -ne $want; $i++) { [G]::KeyDown(0x5B); [G]::Press(0x20); [G]::KeyUp(0x5B); Start-Sleep -Milliseconds 1300 }
  return [Bx]::Layout()
}
# Types the syllables until the input method composes them (the box's composition is not '-');
# letters that arrive as text mean Pinyin's letter mode: taken back, a Shift tap, once more.
function Compose([string]$letters) {
  foreach ($try in 1..3) {
    Keys $letters
    # The input method's first letters in a process can take seconds: the word is waited for.
    foreach ($wait in 1..10) {
      $b = Box
      $comp = ($b -split ' ')[3]
      if ($comp -match '^(\d+)\.\.(\d+)$' -and ([int]$Matches[2] - [int]$Matches[1]) -ge $letters.Length) { return $b }
      if ($comp -eq '-' -and $wait -ge 2) { break }
    }
    if ($comp -ne '-') { return $b }
    Chord 0x11 0x41; [G]::Press(0x08); Start-Sleep -Milliseconds 300; [G]::Press(0x10); Start-Sleep -Milliseconds 800
  }
  return (Box)
}
