# GitHub #270: PecoFence kept a quarter of a core busy all day on one machine, and its busy
# line could not say where the time went (`threads=` was empty). There a shell notice came
# every 0.57 s (106 a minute, each delivered twice) and the Recycle Bin held enough items to
# take 0.15 s to count; every notice had the bin counted again, on a worker that ended before
# the minute's check. The steps put 2,000 files into the Recycle Bin, send the shell a notice
# "the Recycle Bin changed" every 0.57 s for two minutes and read PecoFence's processor time
# and the line of the minute. 0.5.1: about 25 % of a core, `threads=` empty. About 4 minutes.
Add-Type @'
using System; using System.Text; using System.Diagnostics; using System.Runtime.InteropServices;
public static class Pf270 {
  [StructLayout(LayoutKind.Sequential)] struct RbInfo { public int cbSize; public long i64Size; public long i64NumItems; }
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] struct FileOp { public IntPtr hwnd; public uint func; public string from; public string to; public ushort flags; public bool aborted; public IntPtr maps; public string title; }
  [DllImport("shell32.dll")] static extern void SHChangeNotify(int eventId, uint flags, IntPtr a, IntPtr b);
  [DllImport("shell32.dll", CharSet = CharSet.Unicode)] static extern int SHParseDisplayName(string name, IntPtr bc, out IntPtr pidl, uint sfgaoIn, out uint sfgaoOut);
  [DllImport("shell32.dll", CharSet = CharSet.Unicode)] static extern int SHFileOperationW(ref FileOp op);
  [DllImport("shell32.dll", CharSet = CharSet.Unicode)] static extern int SHEmptyRecycleBinW(IntPtr hwnd, string root, uint flags);
  [DllImport("shell32.dll", CharSet = CharSet.Unicode)] static extern int SHQueryRecycleBinW(string root, ref RbInfo info);
  static System.Threading.Timer timer; static IntPtr bin; public static int Sent;
  // SHCNE_UPDATEITEM for the Recycle Bin every intervalMs, sent at once (SHCNF_FLUSHNOWAIT).
  public static void StartNotices(int intervalMs) {
    uint a; if (bin == IntPtr.Zero) SHParseDisplayName("::{645FF040-5081-101B-9F08-00AA002F954E}", IntPtr.Zero, out bin, 0, out a);
    Sent = 0;
    timer = new System.Threading.Timer(delegate { SHChangeNotify(0x2000, 0x3000, bin, IntPtr.Zero); System.Threading.Interlocked.Increment(ref Sent); }, null, intervalMs, intervalMs);
  }
  public static void StopNotices() { if (timer != null) { timer.Dispose(); timer = null; } }
  // n small files made in dir and sent to the Recycle Bin in one operation.
  public static int RecycleMany(string dir, int n) {
    System.IO.Directory.CreateDirectory(dir); var sb = new StringBuilder();
    for (int i = 0; i < n; i++) { string f = System.IO.Path.Combine(dir, "pf270-" + i + ".txt"); System.IO.File.WriteAllText(f, "x"); sb.Append(f).Append('\0'); }
    sb.Append('\0');
    var op = new FileOp { func = 3, from = sb.ToString(), flags = 0x0040 | 0x0010 | 0x0004 | 0x0400 };
    return SHFileOperationW(ref op);
  }
  public static int EmptyBin() { return SHEmptyRecycleBinW(IntPtr.Zero, null, 7); }
  // How many items the bin of C: holds and how long Windows takes to count them.
  public static long[] Count() {
    var i = new RbInfo(); i.cbSize = Marshal.SizeOf(typeof(RbInfo)); var sw = Stopwatch.StartNew();
    SHQueryRecycleBinW("C:\\", ref i); return new long[] { i.i64NumItems, sw.ElapsedMilliseconds };
  }
}
'@

Case 'a shell notice every 0.57 s with 2,000 items in the Recycle Bin'
$rc = [Pf270]::RecycleMany("$PfRun\bin270", 2000)
[Pf270]::Count() | Out-Null
$count = [Pf270]::Count()
Log "2,000 files recycled: rc=$rc; the bin holds $($count[0]) items, counted in $($count[1]) ms"
Check 'counting the bin takes 0.05 s or more (else this case tests nothing)' ($count[0] -ge 2000 -and $count[1] -ge 50) "items=$($count[0]) ms=$($count[1])"
PfStart
Start-Sleep -Seconds 20
ParkMouse
[Pf270]::StartNotices(570)
Start-Sleep -Seconds 5
$p = Get-Process pecofence | Select-Object -First 1
$c0 = $p.TotalProcessorTime.TotalMilliseconds
$sw = [Diagnostics.Stopwatch]::StartNew()
Start-Sleep -Seconds 125
$p.Refresh()
$pct = [math]::Round(($p.TotalProcessorTime.TotalMilliseconds - $c0) / $sw.ElapsedMilliseconds * 100, 1)
$batches = @(PfLogAll | Where-Object { $_ -match 'desktop change batch' }).Count
Log "notices sent: $([Pf270]::Sent); desktop change batches: $batches; PecoFence used $pct % of a core over $([math]::Round($sw.ElapsedMilliseconds / 1000)) s"
Check 'the notices reached PecoFence (else this case tests nothing)' ($batches -ge 150) "batches=$batches"
Check 'PecoFence stays under 5 % of a core' ($pct -lt 5) "$pct %"
# The line of the last whole minute under the notices: the busy line, or the same facts at
# debug level when a busy line was written less than 15 minutes ago.
# (The app's own log: the shareable one leaves the thread names out.)
$line = @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'busy: PecoFence used the processor|processor over the last minute' }) | Select-Object -Last 1
Log "line: $line"
$used = if ($line -match 'percent_of_a_core=([\d.]+)') { [double]$Matches[1] } else { -1 }
$named = 0.0
if ($line -match 'threads=(.*?) ended_threads_percent=|threads=(.*?) ui_thread_handled=') {
  foreach ($m in [regex]::Matches("$($Matches[1])$($Matches[2])", '([\d.]+) %')) { $named += [double]$m.Groups[1].Value }
}
Check 'the line names the threads that took the time (two thirds of it or more, from 2 % of a core)' ($used -ge 0 -and ($used -lt 2 -or $named -ge $used * 0.66)) "used=$used % named=$named %"
Check 'the line says how often the Recycle Bin was asked and which notices came' ($line -match 'recycle_bin_asks=[1-9]\d* ' -and $line -match 'recycle_bin_ask_ms=\d+' -and $line -match 'shell_notices="?0x2000 \d+') "$line"
# The bin's state is still followed while the notices come: emptied now, PecoFence knows within
# the worker's rest (up to 160 times the last count).
$before = @(PfLogAll | Where-Object { $_ -match 'recycle bin asked.*answer=Some\(false\)' }).Count
$rc = [Pf270]::EmptyBin()
$known = $false
for ($i = 0; $i -lt 90 -and -not $known; $i++) { Start-Sleep -Milliseconds 500; $known = @(PfLogAll | Where-Object { $_ -match 'recycle bin asked.*answer=Some\(false\)' }).Count -gt $before }
Check 'the emptied bin is known within 45 s while the notices come' $known "rc=$rc waited_ms=$($i * 500)"
[Pf270]::StopNotices()
PfQuit
[Pf270]::EmptyBin() | Out-Null
Remove-Item -Recurse -Force "$PfRun\bin270" -ErrorAction SilentlyContinue
