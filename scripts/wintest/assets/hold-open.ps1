# Makes the next open of one file wait: for steps that show what PecoFence does while Windows keeps a file's open
# waiting, as an antivirus or a busy disk does (tests/device-held.ps1, tests/first-text-held.ps1). The file is
# opened here with an exclusive oplock (FSCTL_REQUEST_OPLOCK_LEVEL_1); when another program opens it, Windows
# keeps that open waiting until this handle is closed, which happens HoldMs later. The oplock is given only
# while nobody else has the file open (a running program's own exe file can be had). The states go to -Out, one
# line each: armed, broke, released (or failed with Windows' error number; 300 = somebody has the file open).
#   Start-Process powershell -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', 'C:\pf\kit\assets\hold-open.ps1',
#     '-Path', $file, '-HoldMs', '1500', '-Out', "$PfRun\hold.txt" -WindowStyle Hidden
param([string]$Path, [int]$HoldMs = 2000, [int]$WaitSec = 60, [string]$Out = 'C:\pf\run\hold.txt')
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
  public static void Release() { CloseHandle(file); }
}
'@
function Say([string]$s) { [IO.File]::AppendAllText($Out, "$((Get-Date).ToUniversalTime().ToString('HH:mm:ss.fff')) $s`r`n") }
$e = [Hold]::Arm($Path)
if ($e -ne 0) { Say "failed: the oplock on $Path was not given (error $e)"; exit 1 }
Say "armed $Path"
if ([Hold]::WaitBreak($WaitSec * 1000)) {
  Say 'broke: another program opens the file and waits'
  Start-Sleep -Milliseconds $HoldMs
  [Hold]::Release()
  Say "released after $HoldMs ms"
} else { [Hold]::Release(); Say "released: nobody opened the file in $WaitSec s" }
