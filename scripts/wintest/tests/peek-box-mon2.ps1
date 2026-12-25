# The search box of a Peek on two monitors with different scales (打开速览时显示搜索框, linux.do 3135080): it opens on the
# monitor the pointer is on, at that monitor's scale, in its upper middle or beside the fences there; the fences of
# the other monitor do not count.
#   A  the pointer on the second monitor, nothing in the way there, a fence in the upper middle of the first
#   B  a fence in the upper middle of the second monitor as well: the box stands beside it, on the second monitor
#   C  the pointer back on the first monitor: the box beside the fence there
# Needs a console session with two monitors side by side, the left one the primary: a box prepared with
# hyperv/vdd-prep.ps1 and hyperv/vdd-two-monitors.ps1 (an RDP session gives every monitor one scale). By hand:
#   WINTEST_NO_RDP=1 run.sh --box <console box> scripts/wintest/tests/peek-box-mon2.ps1      (about 1 minute)
$PeekBox = 1
trap { PfTrap $_; continue }
. C:\pf\kit\mon2.ps1
Add-Type @'
using System; using System.Collections.Generic; using System.Runtime.InteropServices;
public static class Pm {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [StructLayout(LayoutKind.Sequential)] struct MI { public int cbSize; public RECT rc, work; public int flags; }
  delegate bool MonProc(IntPtr h, IntPtr dc, IntPtr rc, IntPtr p);
  [DllImport("user32.dll")] static extern bool EnumDisplayMonitors(IntPtr dc, IntPtr clip, MonProc cb, IntPtr p);
  [DllImport("user32.dll")] static extern bool GetMonitorInfoW(IntPtr h, ref MI mi);
  [DllImport("shcore.dll")] static extern int GetDpiForMonitor(IntPtr h, int type, out uint x, out uint y);
  [DllImport("user32.dll")] static extern void mouse_event(uint f, int dx, int dy, uint data, UIntPtr extra);
  [DllImport("user32.dll")] static extern int GetSystemMetrics(int i);
  [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr c);
  // Work area left, top, right, bottom and dpi of each monitor, from left to right.
  public static int[][] Mons() {
    SetThreadDpiAwarenessContext(new IntPtr(-4));
    var l = new List<int[]>();
    EnumDisplayMonitors(IntPtr.Zero, IntPtr.Zero, delegate(IntPtr h, IntPtr dc, IntPtr rc, IntPtr p) {
      var mi = new MI(); mi.cbSize = Marshal.SizeOf(typeof(MI)); uint x, y; GetDpiForMonitor(h, 0, out x, out y);
      if (GetMonitorInfoW(h, ref mi)) l.Add(new int[] { mi.work.L, mi.work.T, mi.work.R, mi.work.B, (int)x });
      return true; }, IntPtr.Zero);
    l.Sort((a, b) => a[0].CompareTo(b[0]));
    return l.ToArray();
  }
  public static void Move(int x, int y) {
    int vx = GetSystemMetrics(76), vy = GetSystemMetrics(77), vw = GetSystemMetrics(78), vh = GetSystemMetrics(79);
    mouse_event(0xC001, (int)Math.Round((x - vx) * 65535.0 / (vw - 1)), (int)Math.Round((y - vy) * 65535.0 / (vh - 1)), 0, UIntPtr.Zero);
  }
}
'@
Case 'setup'
CloseWindows
GreyWallpaper
$mons = [Pm]::Mons()
$one = $mons[0]; $two = $mons[1]
Check 'two monitors with different scales' ($mons.Count -eq 2 -and $one[4] -ne $two[4]) "$(($mons | ForEach-Object { $_ -join ',' }) -join ' | ')"
PfStart -Lang 'zh-CN'
Pf settings set featureTips false | Out-Null
ClearFences | Out-Null
# A fence in the upper middle of a monitor, 560 x 240 DIPs.
function MidFence($title, $m) {
  $q = $m[4] / 96; $w = [int](560 * $q); $h = [int](240 * $q)
  Pf fence create --title $title --rect "$([int](($m[0] + $m[2] - $w) / 2)),$([int]($m[1] + ($m[3] - $m[1]) * 0.2)),$w,$h" | Out-Null
}
function BoxRect() { $h = [G]::FindWindowW('PecoFence.PeekSearch', [NullString]::Value); if ($h -eq [IntPtr]::Zero -or -not [G]::IsWindowVisible($h)) { return $null }; return (Rect $h) }
function Look($m, $title, $name) {
  [Pm]::Move([int]($m[0] + ($m[2] - $m[0]) * 0.9), [int]($m[3] - 40)); Start-Sleep -Milliseconds 400
  PeekKey; Start-Sleep -Milliseconds 1600
  $b = BoxRect; $q = $m[4] / 96; ShotAll $name
  if (-not $b) { Check 'the box shows' $false ''; return }
  $w = $b.R - $b.L; $deep = [int](94 * $q)
  $in = $b.L -ge $m[0] -and $b.R -le $m[2] -and $b.T -ge $m[1] -and $b.T + $deep -le $m[3]
  $where = "box at $($b.L),$($b.T), $w wide; monitor $($m -join ',')"
  Check 'the box is on the monitor of the pointer, at its scale' ($in -and [math]::Abs($w - 640 * $q) -le 2) $where
  if ($title) {
    $f = (FenceGet $title).windowRect
    $clear = $b.R -le $f.x -or $b.L -ge $f.x + $f.w -or $b.T + $deep -le $f.y -or $b.T -ge $f.y + $f.h
    Check 'it covers no part of the fence there' $clear "$where; fence $($f.x),$($f.y) $($f.w)x$($f.h)"
  } else {
    Check 'it stands in the middle of that monitor' ([math]::Abs(($b.L + $b.R) - ($m[0] + $m[2])) -le 4) $where
  }
  [G]::Press(0x1B); Start-Sleep -Milliseconds 900
}
Case 'A the second monitor, nothing in the way'
MidFence '第一块屏幕' $one; Start-Sleep -Seconds 1
Look $two $null 'A'
Case 'B a fence in its upper middle'
MidFence '第二块屏幕' $two; Start-Sleep -Seconds 1
Look $two '第二块屏幕' 'B'
Case 'C the first monitor'
Look $one '第一块屏幕' 'C'
Case 'end'
Check 'no error in the log' (@(PfLogErrors).Count -eq 0) "$(@(PfLogErrors) | Select-Object -First 3)"
PfQuit
