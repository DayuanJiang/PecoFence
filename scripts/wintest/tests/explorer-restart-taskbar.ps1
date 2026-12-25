# Explorer is started again while PecoFence runs (found with the docking tests of 2026-12-23): its new
# taskbar can leave another work area than the old one did, and Windows sends no word of that.
# PecoFence looks at the work areas 1 s and 5 s after the new taskbar's message (TaskbarCreated).
#   P  nothing changed, three restarts: no fence moves at any time (their places are read every 15 ms)
#      and nothing is laid out again
#   H  the new taskbar hides itself, and after one more restart it does not: the fences follow each time
#   S  the new taskbar stands at the left, and then at the bottom again. Only on the Windows 10 kind
#      (Windows Server 2022); Windows 11 has no taskbar at a side. There by --var Part=PHS
# Before that PecoFence followed only when some other message came: H failed on both kinds of Windows,
# and S took up to a minute.
if (-not $Part) { $Part = 'PH' }
Add-Type @'
using System; using System.Collections.Generic; using System.Runtime.InteropServices; using System.Threading;
public static class Rd {
  [StructLayout(LayoutKind.Sequential)] public struct RC { public int L, T, R, B; }
  [StructLayout(LayoutKind.Sequential)] struct MI { public int cb; public RC rc, work; public int flags; }
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RC r);
  [DllImport("user32.dll")] static extern IntPtr MonitorFromPoint(long pt, uint f);
  [DllImport("user32.dll")] static extern bool GetMonitorInfoW(IntPtr h, ref MI mi);
  public static List<string> Seen = new List<string>(); static volatile bool on; static Thread t;
  public static string Work() { var m = new MI(); m.cb = Marshal.SizeOf(typeof(MI)); GetMonitorInfoW(MonitorFromPoint(0, 1), ref m); return m.work.L + "," + m.work.T + "," + m.work.R + "," + m.work.B; }
  // Every change of the work area ("w") and of a window's place ("0", "1", ...), with the time of day.
  public static void Start(IntPtr[] hs) {
    Seen.Clear(); on = true;
    t = new Thread(() => {
      var last = new string[hs.Length + 1];
      while (on) {
        for (int i = 0; i <= hs.Length; i++) {
          string s; if (i == hs.Length) s = Work(); else { RC r; if (!GetWindowRect(hs[i], out r)) continue; s = r.L + "," + r.T + "," + r.R + "," + r.B; }
          if (s != last[i]) { Seen.Add(DateTime.UtcNow.ToString("HH:mm:ss.fff") + " " + (i == hs.Length ? "w" : "" + i) + " " + s); last[i] = s; }
        }
        Thread.Sleep(15);
      }
    }); t.IsBackground = true; t.Start();
  }
  public static string[] Stop() { on = false; t.Join(); return Seen.ToArray(); }
}
'@
trap { PfTrap $_; continue }
$Names = '右下', '工作', '照片', '收起'
$key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\StuckRects3'
function Places() { return (@($Names | ForEach-Object { $w = (FenceGet $_).windowRect; "$($w.x),$($w.y),$($w.w),$($w.h)" }) -join ' ') }
# Explorer ends, and Windows starts it again. The registry's taskbar place (byte 8: 3 hides itself, 2 does
# not; byte 12: 0 left, 3 bottom) is read by the new one. Returns what moved and the log lines since.
function Again([int]$byte8 = -1, [int]$byte12 = -1) {
  $v = (Get-ItemProperty $key).Settings
  if ($byte8 -ge 0) { $v[8] = [byte](($v[8] -band 0xFE) -bor $byte8) }
  if ($byte12 -ge 0) { $v[12] = [byte]$byte12 }
  $pos = StepPos
  $hs = [IntPtr[]]@($Names | ForEach-Object { [G]::FindWindowW('PecoFence.Fence', $_) })
  [Rd]::Start($hs)
  if ($byte8 -ge 0 -or $byte12 -ge 0) { Set-ItemProperty $key Settings $v }
  $me = (Get-Process -Id $PID).SessionId
  Get-Process explorer -ErrorAction SilentlyContinue | Where-Object { $_.SessionId -eq $me } | Stop-Process -Force
  for ($i = 0; $i -lt 40 -and -not (Get-Process explorer -ErrorAction SilentlyContinue | Where-Object { $_.SessionId -eq $me }); $i++) { Start-Sleep -Milliseconds 250 }
  if (-not (Get-Process explorer -ErrorAction SilentlyContinue | Where-Object { $_.SessionId -eq $me })) { Start-Process explorer.exe }
  function New-Lines() { $fs = [IO.File]::Open((PfLogPath), 'Open', 'Read', 'ReadWrite'); try { $fs.Position = $pos; return (New-Object IO.StreamReader($fs, [Text.Encoding]::UTF8)).ReadToEnd() -split "\r?\n" } finally { $fs.Close() } }
  for ($i = 0; $i -lt 60 -and -not (New-Lines | Where-Object { $_ -match 'TaskbarCreated: adding' }); $i++) { Start-Sleep -Milliseconds 250 }
  Start-Sleep -Seconds 9
  $seen = [Rd]::Stop(); $lines = @(New-Lines | Where-Object { $_ -match 'TaskbarCreated: adding|re-laying out|display changed|fence placed on display change' })
  Log "changes: $($seen -join ' | ')"
  $lines | ForEach-Object { Log ('log: ' + ($_ -replace '^(\S+)\s+\w+\s+', '$1 ').Substring(0, [math]::Min(190, ($_ -replace '^(\S+)\s+\w+\s+', '$1 ').Length))) }
  return [pscustomobject]@{ moved = @($seen | Where-Object { $_ -match ' \d ' }).Count - $hs.Count; laid = @($lines | Where-Object { $_ -match 're-laying out|display changed' }).Count; came = @($lines | Where-Object { $_ -match 'TaskbarCreated' }).Count }
}
# PecoFence's work area, and where the four fences belong in it.
function Agrees($gap) {
  $k = (PfJson monitor list)[0].workArea; $w = [Rd]::Work() -split ','
  $p = (Places) -split ' '; $low = $p[0] -split ','; $l = $p[1] -split ','; $r = $p[2] -split ','
  $ok = "$($k.x),$($k.y),$($k.x + $k.w),$($k.y + $k.h)" -eq ($w -join ',') -and ([int]$w[2] - [int]$low[0] - [int]$low[2]) -eq $gap[0] -and ([int]$w[3] - [int]$low[1] - [int]$low[3]) -eq $gap[1] -and $l[0] -eq $w[0] -and ([int]$r[0] + [int]$r[2]) -eq [int]$w[2]
  return [pscustomobject]@{ ok = $ok; said = "Windows $($w -join ','), PecoFence $($k.x),$($k.y),$($k.x + $k.w),$($k.y + $k.h); fences $($p -join ' ')" }
}
Case 'setup'
CloseWindows
$PfAllowLogErrors = $true
$was = (Get-ItemProperty $key).Settings
PfStart -Lang 'zh-CN'; Start-Sleep -Seconds 3
ClearFences | Out-Null
$wa = [Rd]::Work() -split ','
Pf fence create --title 右下 --rect "$([int]$wa[2] - 340 - 16),$([int]$wa[3] - 200 - 16),340,200" | Out-Null
Pf fence create --title 工作 --rect '500,160,340,260' | Out-Null
Pf fence create --title 照片 --rect '900,160,340,260' | Out-Null
Pf fence create --title 收起 --rect '500,460,340,200' | Out-Null
Start-Sleep -Seconds 1
Pf fence set 工作 dock left | Out-Null; Pf fence set 照片 dock right | Out-Null; Pf fence roll 收起 | Out-Null; Start-Sleep -Seconds 2
ParkMouse 800 320; Start-Sleep -Seconds 1
$gap = @(16, 16); $start = Places
Check 'before: every fence is where it belongs' (Agrees $gap).ok (Agrees $gap).said
if ($Part -match 'P') {
  foreach ($n in 1, 2, 3) {
    Case "P Explorer again, nothing changed ($n)"
    $r = Again
    Check "P $($n): no fence moved and nothing was laid out again" ($r.came -ge 1 -and $r.moved -eq 0 -and $r.laid -eq 0 -and (Places) -eq $start) "taskbar messages $($r.came), moves $($r.moved), layouts $($r.laid); $(Places)"
  }
}
if ($Part -match 'H') {
  foreach ($h in 1, 0) {
    Case "H the new taskbar $(if ($h) { 'hides itself' } else { 'stays in sight' })"
    $before = [Rd]::Work(); $r = Again $h; $a = Agrees $gap
    Check "H hiding=$($h): Windows' work area is another one now" ([Rd]::Work() -ne $before) "$before, now $([Rd]::Work())"
    Check "H hiding=$($h): PecoFence knows it and the fences follow" ($a.ok -and $r.laid -ge 1) "layouts $($r.laid); $($a.said)"
  }
  Check 'H and everything is where it was' ((Places) -eq $start) "$(Places), was $start"
}
if ($Part -match 'S') {
  foreach ($s in @(0, 'left'), @(3, 'bottom')) {
    Case "S the new taskbar at the $($s[1])"
    $before = [Rd]::Work(); $r = Again -1 $s[0]; $a = Agrees $gap
    Check "S $($s[1]): Windows' work area is another one now" ([Rd]::Work() -ne $before) "$before, now $([Rd]::Work())"
    Check "S $($s[1]): PecoFence knows it and the fences follow" ($a.ok -and $r.laid -ge 1) "layouts $($r.laid); $($a.said)"
  }
  Check 'S and everything is where it was' ((Places) -eq $start) "$(Places), was $start"
}
Case 'end'
if (PfAlive) { PfQuit }
$now = (Get-ItemProperty $key).Settings
if ("$now" -ne "$was") { Log "the taskbar's record is put back"; Again $($was[8] -band 1) $was[12] | Out-Null }
