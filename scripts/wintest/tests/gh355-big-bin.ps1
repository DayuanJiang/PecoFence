# GitHub #355 (0.5.6): 清空回收站 with thirty thousand entries in the bin was cut off. Windows reads every entry before
# its progress comes on screen, longer than 10 s after its question, and PecoFence ended the helper process that does
# it 10 s after the question had gone: the files stayed in the bin and a notice said that the operation was not
# finished. The wait now goes on while the helper works with files (Windows' own count, GetProcessIoCounters).
#   B  the bin with $Tops entries of its own and $Many small files in folders: emptied from its menu in a fence
#      also: whether the bin holds something is known from its folder, where Windows counted all entries for seconds
#   D  a folder of $Many small files deleted for good (Shift+Delete)
# Every 0.2 s the helper's windows and its count of file operations are read: the longest time without a window,
# and the longest without a window and without a file operation, go to the log.
#   run.sh [--var Tops=30000] [--var Many=20000] gh355-big-bin.ps1
trap { PfTrap $_; continue }
if (-not $Part) { $Part = 'BD' }
if (-not $Many) { $Many = 20000 }; $Many = [int]$Many
if (-not $Tops) { $Tops = 30000 }; $Tops = [int]$Tops
Add-Type -TypeDefinition @'
using System; using System.IO; using System.Threading.Tasks; using System.Runtime.InteropServices;
public static class Big {
  [StructLayout(LayoutKind.Sequential)] struct Io { public ulong ro, wo, oo, rb, wb, ob; }
  [DllImport("kernel32.dll")] static extern IntPtr OpenProcess(uint a, bool i, int pid);
  [DllImport("kernel32.dll")] static extern bool GetProcessIoCounters(IntPtr h, out Io io);
  [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
  // File operations of the process so far; -1 when it is gone.
  public static long Ops(int pid) {
    IntPtr h = OpenProcess(0x1000, false, pid); if (h == IntPtr.Zero) return -1;
    Io io; bool ok = GetProcessIoCounters(h, out io); CloseHandle(h);
    return ok ? (long)(io.ro + io.wo + io.oo) : -1;
  }
  public static void Make(string dir, int n) {
    int dirs = Math.Max(1, n / 2000);
    Parallel.For(0, dirs, new ParallelOptions { MaxDegreeOfParallelism = 8 }, d => {
      string sub = Path.Combine(dir, "d" + d); Directory.CreateDirectory(sub);
      byte[] b = new byte[600];
      for (int i = 0; i < n / dirs; i++) File.WriteAllBytes(Path.Combine(sub, "f" + i + ".o"), b);
    });
  }
  // `n` deleted files as Windows keeps them in the bin's folder: $R… is the file, $I… its size, its time and its old path.
  public static void Bin(string bin, int n) {
    const string abc = "ABCDEFGHIJKLMNOPQRSTUVWXYZ012345";
    Parallel.For(0, n, new ParallelOptions { MaxDegreeOfParallelism = 8 }, i => {
      char[] id = new char[6]; int v = i; for (int k = 5; k >= 0; k--) { id[k] = abc[v & 31]; v >>= 5; }
      string name = new string(id) + ".o", old = "C:\\build\\t" + i + ".o\0";
      using (var w = new BinaryWriter(File.Create(Path.Combine(bin, "$I" + name)))) {
        w.Write(2L); w.Write(600L); w.Write(DateTime.Now.ToFileTime()); w.Write(old.Length); w.Write(System.Text.Encoding.Unicode.GetBytes(old));
      }
      File.WriteAllBytes(Path.Combine(bin, "$R" + name), new byte[600]);
    });
  }
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] struct Op { public IntPtr hwnd; public uint func; public string from, to; public ushort flags; public bool aborted; public IntPtr map; public string title; }
  [DllImport("shell32.dll", CharSet = CharSet.Unicode)] static extern int SHFileOperationW(ref Op op);
  // Everything in the folder goes into the Recycle Bin, each entry on its own.
  public static int Recycle(string dir) {
    var o = new Op { func = 3, from = dir + "\\*\0\0", flags = 0x40 | 0x10 | 0x4 | 0x400 };
    return SHFileOperationW(ref o);
  }
}
'@
Add-Type -AssemblyName Microsoft.VisualBasic
function BinItems() { return (New-Object -ComObject Shell.Application).NameSpace(10).Items().Count }
function HelperPid() { $p = @(Get-CimInstance Win32_Process -Filter "Name='pecofence-shell.exe'" | Where-Object { $_.CommandLine -match '--verb files' }) | Select-Object -Last 1; if ($p) { return [int]$p.ProcessId }; return 0 }
# Watches the helper until the log has its answer or the word that it was ended: how long the operation took, the
# longest time without a window, the longest without a window and without a file operation.
function Watch($ln, $sec) {
  $helper = 0; $ops = -1; $sw = [Diagnostics.Stopwatch]::StartNew()
  $window = 0.0; $busy = 0.0; $noWindow = 0.0; $still = 0.0; $end = ''
  while ($sw.Elapsed.TotalSeconds -lt $sec -and -not $end) {
    Start-Sleep -Milliseconds 200
    if (-not $helper) { $helper = HelperPid }
    $now = $sw.Elapsed.TotalSeconds
    $on = $false
    foreach ($cls in '#32770', 'OperationStatusWindow') { foreach ($h in @([W]::Tops($cls))) { if ([G]::IsWindowVisible($h) -and (WinPid $h) -eq $helper) { $on = $true } } }
    $n = [Big]::Ops($helper)
    if ($on) { $window = $now; $busy = $now }
    if ($n -ne $ops) { $busy = $now; $ops = $n }
    $noWindow = [Math]::Max($noWindow, $now - $window); $still = [Math]::Max($still, $now - $busy)
    if ([int]($now * 5) % 5 -eq 0) {
      $new = @(Get-Content (PfLogPath) -Encoding UTF8 | Select-Object -Skip $ln)
      $end = @($new | Where-Object { $_ -match "files: the helper's answer|single-shot process is ended|the helper ended without its answer" }) | Select-Object -First 1
    }
  }
  $said = "$end" -replace '^\S+\s+\S+\s+', ''
  Log ('{0} s; longest without a window {1:n1} s, without a window and a file operation {2:n1} s; file operations {3}; the log: {4}' -f [int]$sw.Elapsed.TotalSeconds, $noWindow, $still, $ops, $said)
  return $said
}
# The question of Windows is on screen: it reads the whole bin before it asks.
function WaitQuestion($sec) {
  for ($i = 0; $i -lt $sec * 5; $i++) {
    foreach ($h in @([W]::Tops('#32770'))) { if ([G]::IsWindowVisible($h) -and (WinPid $h) -eq (HelperPid)) { Start-Sleep -Milliseconds 700; return $true } }
    Start-Sleep -Milliseconds 200
  }
  return $false
}
function WinPid($h) { $p = 0; [void][Pid355]::GetWindowThreadProcessId($h, [ref]$p); return [int]$p }
Add-Type 'using System; using System.Runtime.InteropServices; public static class Pid355 { [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid); }'
function LogN() { return @(Get-Content (PfLogPath) -Encoding UTF8).Count }
$Src = "$PfRun\big"
New-Item -ItemType Directory -Force $Src | Out-Null
$PfAllowLogErrors = $true
CloseWindows
Set-Culture en-US
PfStart
Pf settings set featureTips false | Out-Null
ClearFences | Out-Null
$inbox = "$((@(PfJson fence list) | Where-Object { $_ -and $_.kind -eq 'inbox' } | Select-Object -First 1).title)"
$null = PfWaitLog 'shell menu prewarmed|shell menu prewarm failed|shell menu not prewarmed' 60

if ($Part -match 'B') {
  Case 'B: a bin of many small files emptied from its menu in the fence'
  $sw = [Diagnostics.Stopwatch]::StartNew()
  [Big]::Make($Src, $Many)
  $rc = [Big]::Recycle($Src)
  $bin = "C:\`$Recycle.Bin\$([Security.Principal.WindowsIdentity]::GetCurrent().User.Value)"
  [Big]::Bin($bin, $Tops)
  $had = BinItems
  Log "the bin made in $([int]$sw.Elapsed.TotalSeconds) s (rc $rc); entries in it: $had"
  $ln = LogN
  $m = RClickItem $inbox 'Recycle Bin'
  $picked = ($m -ne [IntPtr]::Zero) -and (MenuPick '^Empty Recycle Bin' $m)
  $asked = WaitQuestion 90
  Shot 'question'
  [G]::Press(0x59)
  $said = Watch $ln 420
  Start-Sleep -Seconds 2
  $left = BinItems
  Shot 'after'
  Check 'B the bin is emptied: the helper answers and is not ended on the way' ($picked -and $asked -and $said -match "the helper's answer.*outcome=.?done") "picked=$picked asked=$asked; $said"
  Check 'B nothing is left in the bin' ($had -ge $Tops -and $left -eq 0) "before $had, after $left"
  # Windows counts every entry when it is asked whether the bin holds something: 3 to 69 s with 30,000 of them.
  $took = @(PfLogAll | ForEach-Object { if ($_ -match 'recycle bin asked.*answer=Some\(true\).*took_ms=([\d.]+)') { [double]$Matches[1] } })
  $most = ($took | Measure-Object -Maximum).Maximum
  Check 'B PecoFence knows that the bin is full without having it counted' ($took.Count -ge 1 -and $most -lt 1000) "$($took.Count) asks, the longest $([int]$most) ms"
  Check 'B no notice that the operation was not finished' ((LogCount 'its helper process ended without the answer') -eq 0) "lines: $(LogCount 'its helper process ended without the answer')"
}

if ($Part -match 'D') {
  Case 'D: a folder of many small files deleted for good'
  [Big]::Make("$PfDesk\big folder", $Many)
  Start-Sleep -Seconds 3
  $ln = LogN
  $p = ItemPt $inbox 'big folder'
  if ($p) { [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 500 }
  [G]::KeyDown(0x10); [G]::Press(0x2E); [G]::KeyUp(0x10)
  [void](WaitQuestion 60)
  Shot 'delete-question'
  [G]::Press(0x59)
  $said = Watch $ln 420
  Start-Sleep -Seconds 1
  Check 'D the folder is deleted: the helper answers and is not ended on the way' ($said -match "the helper's answer.*outcome=.?done" -and -not (Test-Path "$PfDesk\big folder")) $said
}
Case 'end'
if (PfAlive) { PfQuit }
