# Makes the next open of one file wait: for steps that show what PecoFence does while Windows keeps a file's open
# waiting, as an antivirus or a busy disk does (tests/device-held.ps1, tests/first-text-held.ps1). The file is
# opened here with an exclusive oplock (FSCTL_REQUEST_OPLOCK_LEVEL_1); when another program opens it, Windows
# keeps that open waiting until this handle is closed, which happens HoldMs later. The oplock is given only
# while nobody else has the file open (a running program's own exe file can be had). The states go to -Out, one
# line each: armed, broke, released (or failed with Windows' error number; 300 = somebody has the file open).
#   Start-Process powershell -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', 'C:\pf\kit\assets\hold-open.ps1',
#     '-Path', $file, '-HoldMs', '1500', '-Out', "$PfRun\hold.txt" -WindowStyle Hidden
# -Probe: right after the break this script opens the file a second time, as one more program would, and
# says when that open came through. It comes through when Windows lets opens of the file through: at the
# release as a rule. Once in four elevated runs in a Windows 11 guest (2026-12-08, dialogs-helper part W) the
# program under test had the file 21.8 s into a hold of 33 s; the states could not say whether Windows had let
# every open through early or only that one, so the break's level and this second open are written down.
param([string]$Path, [int]$HoldMs = 2000, [int]$WaitSec = 60, [string]$Out = 'C:\pf\run\hold.txt', [switch]$Probe)
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Hold {
  [DllImport("kernel32.dll", CharSet=CharSet.Unicode, SetLastError=true)] static extern IntPtr CreateFileW(string n, uint access, uint share, IntPtr sa, uint disp, uint flags, IntPtr t);
  [DllImport("kernel32.dll", SetLastError=true)] static extern bool DeviceIoControl(IntPtr h, uint code, IntPtr i, uint il, IntPtr o, uint ol, IntPtr ret, IntPtr ov);
  [DllImport("kernel32.dll", CharSet=CharSet.Unicode)] static extern IntPtr CreateEventW(IntPtr sa, bool manual, bool init, string name);
  [DllImport("kernel32.dll")] static extern uint WaitForSingleObject(IntPtr h, uint ms);
  [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
  static IntPtr file, ev, ov;
  public static int Arm(string path) {
    file = CreateFileW(path, 0x80000000, 7, IntPtr.Zero, 3, 0x40000000, IntPtr.Zero);
    if (file == (IntPtr)(-1)) return Marshal.GetLastWin32Error();
    ev = CreateEventW(IntPtr.Zero, true, false, null);
    ov = Marshal.AllocHGlobal(32); for (int i = 0; i < 32; i++) Marshal.WriteByte(ov, i, 0);
    Marshal.WriteIntPtr(ov, 24, ev);
    bool ok = DeviceIoControl(file, 0x00090000, IntPtr.Zero, 0, IntPtr.Zero, 0, IntPtr.Zero, ov);
    int err = Marshal.GetLastWin32Error();
    if (!ok && err == 997) return 0;
    CloseHandle(file); return err == 0 ? -1 : err;
  }
  public static bool WaitBreak(int ms) { return WaitForSingleObject(ev, (uint)ms) == 0; }
  // How the oplock broke: the status and the information of the request that held it (7: to level 2, 8: to none).
  public static string BreakInfo() {
    long st = Marshal.ReadIntPtr(ov, 0).ToInt64(), info = Marshal.ReadIntPtr(ov, IntPtr.Size).ToInt64();
    return "status 0x" + st.ToString("x") + ", " + (info == 7 ? "to level 2" : info == 8 ? "to none" : "information " + info);
  }
  // A second open of the file on a thread of its own: ProbeMs is how long it waited (-1: refused, -2: still waiting).
  public static long ProbeMs = -2;
  public static void Probe(string path) {
    var sw = System.Diagnostics.Stopwatch.StartNew();
    var t = new System.Threading.Thread(() => {
      IntPtr h = CreateFileW(path, 0x80000000, 7, IntPtr.Zero, 3, 0, IntPtr.Zero);
      if (h == (IntPtr)(-1)) { ProbeMs = -1; } else { ProbeMs = sw.ElapsedMilliseconds; CloseHandle(h); }
    });
    t.IsBackground = true; t.Start();
  }
  public static void Release() { CloseHandle(file); }
}
'@
function Say([string]$s) { [IO.File]::AppendAllText($Out, "$((Get-Date).ToUniversalTime().ToString('HH:mm:ss.fff')) $s`r`n") }
$e = [Hold]::Arm($Path)
if ($e -ne 0) { Say "failed: the oplock on $Path was not given (error $e)"; exit 1 }
Say "armed $Path"
if ([Hold]::WaitBreak($WaitSec * 1000)) {
  Say "broke: another program opens the file and waits ($([Hold]::BreakInfo()))"
  if ($Probe) { [Hold]::Probe($Path) }
  Start-Sleep -Milliseconds $HoldMs
  $early = [Hold]::ProbeMs
  [Hold]::Release()
  if ($Probe) {
    for ($i = 0; $i -lt 20 -and [Hold]::ProbeMs -eq -2; $i++) { Start-Sleep -Milliseconds 100 }
    Say "released after $HoldMs ms; a second open of the file, asked at the break, $(if ($early -ge 0) { "had come through $early ms after it, BEFORE the release" } elseif ([Hold]::ProbeMs -ge 0) { "came through $([Hold]::ProbeMs) ms after it" } else { "did not come through ($([Hold]::ProbeMs))" })"
  } else { Say "released after $HoldMs ms" }
} else { [Hold]::Release(); Say "released: nobody opened the file in $WaitSec s" }
