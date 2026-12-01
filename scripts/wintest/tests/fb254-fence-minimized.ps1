# Feedback #254: a program that puts every window away minimized the fences too. A fence has no
# minimize box and no taskbar button, so each one stayed a title-sized stub in the lower left
# corner of the desktop until PecoFence was restarted (Windows' own Show desktop and Win+M leave
# a tool window alone; which program it was on the reporter's PC is not known). A fence that
# another program minimizes restores itself at once: same place, same size, no foreground taken.
#   A  ShowWindow 7 (minimized, not activated), ShowWindow 6 (minimized) and a posted
#      WM_SYSCOMMAND SC_MINIMIZE: a second later no fence is minimized, every fence has its
#      rectangle, no fence took the foreground, the log has one line per fence
#   B  a rolled-up fence comes back rolled up, and fences, items and rules are what they were
#   C  Win+D afterwards still floats the fences over the raised desktop
. C:\pf\kit\zorder.ps1
Add-Type @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
public static class Fb254 {
  delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc f, IntPtr l);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern bool ShowWindowAsync(IntPtr h, int c);
  [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [StructLayout(LayoutKind.Sequential)] struct RECT { public int L, T, R, B; }
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
  // The visible fence windows.
  public static IntPtr[] Fences() {
    var l = new List<IntPtr>();
    EnumProc cb = (h, p) => { var s = new StringBuilder(64); GetClassNameW(h, s, 64); if (s.ToString() == "PecoFence.Fence" && IsWindowVisible(h)) l.Add(h); return true; };
    EnumWindows(cb, IntPtr.Zero); GC.KeepAlive(cb);
    return l.ToArray();
  }
  public static int Minimized(IntPtr[] hs) { int n = 0; foreach (var h in hs) if (IsIconic(h)) n++; return n; }
  // "x,y wxh" of each window; a minimized or hidden one says so.
  public static string Rects(IntPtr[] hs) {
    var sb = new StringBuilder();
    foreach (var h in hs) { RECT r; GetWindowRect(h, out r); sb.Append(r.L + "," + r.T + " " + (r.R - r.L) + "x" + (r.B - r.T) + (IsIconic(h) ? " minimized" : "") + (IsWindowVisible(h) ? "" : " hidden") + "; "); }
    return sb.ToString();
  }
}
'@
function Fb254Lines() { return @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'fence minimized by another program' -and $_ -match 'restored=true' }).Count }
# Minimizes every fence the given way, as another program would, and checks a second later.
function Fb254Way($how, $hs, $before) {
  $lines0 = Fb254Lines
  foreach ($h in $hs) {
    switch ($how) {
      'ShowWindow 7' { [void][Fb254]::ShowWindowAsync($h, 7) }
      'ShowWindow 6' { [void][Fb254]::ShowWindowAsync($h, 6) }
      'SC_MINIMIZE'  { [void][Fb254]::PostMessageW($h, 0x112, [IntPtr]0xF020, [IntPtr]::Zero) }
    }
  }
  Start-Sleep -Milliseconds 1000
  $min = [Fb254]::Minimized($hs)
  $now = [Fb254]::Rects($hs)
  Check "$($how): a second later no fence is minimized" ($min -eq 0) "minimized=$min of $($hs.Count); $now"
  Check "$($how): every fence is where it was, at its size" ($now -eq $before) "now $now before $before"
  Check "$($how): no fence took the foreground" ((Fg) -notmatch '^PecoFence') "foreground $(Fg)"
  $lines = (Fb254Lines) - $lines0
  Check "$($how): the log has a line for each fence it restored" ($lines -eq $hs.Count) "lines=$lines fences=$($hs.Count)"
}

Case 'A another program minimizes every fence'
PfStart
Start-Sleep -Seconds 4
Start-Process notepad.exe
Start-Sleep -Seconds 2
ParkMouse
$hs = [Fb254]::Fences()
$before = [Fb254]::Rects($hs)
Check 'the fences are up' ($hs.Count -ge 2 -and [Fb254]::Minimized($hs) -eq 0) "fences=$($hs.Count) $before"
foreach ($how in 'ShowWindow 7', 'ShowWindow 6', 'SC_MINIMIZE') { Fb254Way $how $hs $before }
Shot 'A-after-three-ways'

Case 'B a rolled-up fence, and what the fences hold'
$one = @(@(PfJson fence list) | Where-Object { $_ -and $_.title -and $_.kind -ne 'inbox' }) | Select-Object -First 1
Pf fence roll $one.id | Out-Null
Start-Sleep -Milliseconds 1200
ParkMouse
$state = (StateText) -join ' | '
$hs = [Fb254]::Fences()
$before = [Fb254]::Rects($hs)
Fb254Way 'ShowWindow 7' $hs $before
Check 'the rolled-up fence is still rolled up' ((FenceGet $one.id).rolledUp -eq $true) "rolledUp=$((FenceGet $one.id).rolledUp)"
$stateNow = (StateText) -join ' | '
Check 'fences, items and rules are what they were' ($stateNow -eq $state) "now $($stateNow.Length) characters, before $($state.Length)"
Pf fence unroll $one.id | Out-Null
Start-Sleep -Milliseconds 800

Case 'C show desktop afterwards'
Chord 0x5B 0x44
$sw = [Diagnostics.Stopwatch]::StartNew()
do { $sig = [Zs]::Sig(); if ($sig -cmatch '^F') { break }; Start-Sleep -Milliseconds 50 } while ($sw.Elapsed.TotalSeconds -lt 3)
Check 'Win+D: the fences float over the raised desktop' ($sig -cmatch '^F\d* ') $sig
Check 'Win+D: no fence is minimized' ([Fb254]::Minimized([Fb254]::Fences()) -eq 0 -and @([Fb254]::Fences()).Count -eq $hs.Count) "visible=$(@([Fb254]::Fences()).Count) of $($hs.Count)"
# Win+D again ends show desktop: left on, the desktop stays raised for the next job on the box.
Chord 0x5B 0x44
Start-Sleep -Milliseconds 1500
Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force
