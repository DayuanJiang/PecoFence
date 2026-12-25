# Which calls into Windows' window manager PecoFence makes while it animates, counted: a drag of a fence, a
# roll up and down, a scroll, an expansion under the pointer. Found on the owner's PC with its display on
# (2026-12-07): the draw hook called SetTimer twice for every surface drawn, and the call waited inside
# Windows: 1.3 to 3.5 ms a frame, single frames of 15 to 22 ms. A call per frame or per surface is the thing
# to look for here; the steps name every function called 20 times a second or more.
# How it counts: the entries of pecofence.exe's import table for user32, gdi32, dwmapi, imm32, uxtheme and
# comctl32 are pointed at small pieces of code in the process that add one to a counter and go on to the
# function (written from here; nothing of it is in the program). SetTimer and KillTimer are counted by
# timer id as well (the id's low nine bits). Calls that Windows' own libraries make are not in the count.
# run.sh with a release build. About 2 minutes.
if (-not (Get-Variable Rounds -ErrorAction SilentlyContinue)) { $Rounds = 4 }
Add-Type @'
using System; using System.Collections.Generic; using System.Diagnostics; using System.Runtime.InteropServices; using System.Text; using System.Text.RegularExpressions;
public static class Calls {
  [DllImport("kernel32.dll", SetLastError=true)] static extern IntPtr OpenProcess(uint access, bool inherit, uint pid);
  [DllImport("kernel32.dll", SetLastError=true)] static extern bool ReadProcessMemory(IntPtr p, IntPtr at, byte[] buf, IntPtr n, out IntPtr got);
  [DllImport("kernel32.dll", SetLastError=true)] static extern bool WriteProcessMemory(IntPtr p, IntPtr at, byte[] buf, IntPtr n, out IntPtr put);
  [DllImport("kernel32.dll", SetLastError=true)] static extern IntPtr VirtualAllocEx(IntPtr p, IntPtr at, IntPtr n, uint type, uint protect);
  [DllImport("kernel32.dll", SetLastError=true)] static extern bool VirtualProtectEx(IntPtr p, IntPtr at, IntPtr n, uint protect, out uint old);
  [DllImport("kernel32.dll")] static extern bool FlushInstructionCache(IntPtr p, IntPtr at, IntPtr n);
  static IntPtr proc; static long data, tables; static List<string> names = new List<string>(); static List<int> ids = new List<int>();
  static byte[] Rd(long at, int n) { var b = new byte[n]; IntPtr got; if (!ReadProcessMemory(proc, (IntPtr)at, b, (IntPtr)n, out got)) throw new Exception("read " + at.ToString("x") + ": " + Marshal.GetLastWin32Error()); return b; }
  static string Str(long at) { var b = Rd(at, 128); int n = Array.IndexOf(b, (byte)0); return Encoding.ASCII.GetString(b, 0, n < 0 ? b.Length : n); }
  // Every import of the program file from a DLL whose name matches gets a counter. Returns how many.
  public static int Attach(int pid, string dlls) {
    long b = Process.GetProcessById(pid).MainModule.BaseAddress.ToInt64();
    proc = OpenProcess(0x0438, false, (uint)pid); if (proc == IntPtr.Zero) throw new Exception("open: " + Marshal.GetLastWin32Error());
    int pe = BitConverter.ToInt32(Rd(b + 0x3c, 4), 0);
    int imports = BitConverter.ToInt32(Rd(b + pe + 24 + 112 + 8, 4), 0);
    var slots = new List<long>();
    for (long d = b + imports; ; d += 20) {
      var desc = Rd(d, 20); int lookup = BitConverter.ToInt32(desc, 0), name = BitConverter.ToInt32(desc, 12), table = BitConverter.ToInt32(desc, 16);
      if (name == 0 && table == 0) break;
      string dll = Str(b + name).ToLowerInvariant();
      if (lookup == 0 || !Regex.IsMatch(dll, dlls)) continue;
      for (int i = 0; ; i++) {
        long e = BitConverter.ToInt64(Rd(b + lookup + 8L * i, 8), 0); if (e == 0) break;
        names.Add(dll.Replace(".dll", "") + "!" + (e < 0 ? "#" + (e & 0xffff) : Str(b + e + 2))); slots.Add(b + table + 8L * i);
      }
    }
    // The block: per import a counter and the function's address (16 bytes), then per import 48 bytes of
    // code, then a table of 512 counters for each import counted by timer id.
    int n = slots.Count; ids.Clear(); for (int i = 0; i < n; i++) if (Regex.IsMatch(names[i], "!(SetTimer|KillTimer)$")) ids.Add(i);
    tables = 64L * n; long size = tables + 4096L * ids.Count;
    data = VirtualAllocEx(proc, IntPtr.Zero, (IntPtr)size, 0x3000, 0x40).ToInt64(); if (data == 0) throw new Exception("alloc: " + Marshal.GetLastWin32Error());
    long code = data + 16L * n; var block = new byte[size];
    for (int i = 0; i < n; i++) {
      Array.Copy(Rd(slots[i], 8), 0, block, 16 * i + 8, 8);
      int t = 16 * n + 48 * i; long at = code + 48L * i; int k = ids.IndexOf(i);
      // lock inc qword [counter]
      block[t] = 0xF0; block[t + 1] = 0x48; block[t + 2] = 0xFF; block[t + 3] = 0x05;
      Array.Copy(BitConverter.GetBytes((int)((data + 16L * i) - (at + 8))), 0, block, t + 4, 4); t += 8; at += 8;
      if (k >= 0) {
        // mov rax, rdx; and eax, 0x1ff; lea r10, [table]; lock inc qword [r10 + rax * 8]  (rdx: the timer id)
        var id = new byte[] { 0x48, 0x89, 0xD0, 0x25, 0xFF, 0x01, 0x00, 0x00, 0x4C, 0x8D, 0x15, 0, 0, 0, 0, 0xF0, 0x49, 0xFF, 0x04, 0xC2 };
        Array.Copy(BitConverter.GetBytes((int)((data + tables + 4096L * k) - (at + 15))), 0, id, 11, 4);
        Array.Copy(id, 0, block, t, id.Length); t += id.Length; at += id.Length;
      }
      // jmp qword [address]
      block[t] = 0xFF; block[t + 1] = 0x25;
      Array.Copy(BitConverter.GetBytes((int)((data + 16L * i + 8) - (at + 6))), 0, block, t + 2, 4);
    }
    IntPtr put; if (!WriteProcessMemory(proc, (IntPtr)data, block, (IntPtr)size, out put)) throw new Exception("write: " + Marshal.GetLastWin32Error());
    FlushInstructionCache(proc, (IntPtr)data, (IntPtr)size);
    for (int i = 0; i < n; i++) {
      uint old, again; if (!VirtualProtectEx(proc, (IntPtr)slots[i], (IntPtr)8, 0x04, out old)) throw new Exception("protect: " + Marshal.GetLastWin32Error());
      WriteProcessMemory(proc, (IntPtr)slots[i], BitConverter.GetBytes(code + 48L * i), (IntPtr)8, out put);
      VirtualProtectEx(proc, (IntPtr)slots[i], (IntPtr)8, old, out again);
    }
    return n;
  }
  // The counters now, by function.
  public static Dictionary<string, long> Read() {
    var d = new Dictionary<string, long>(); var b = Rd(data, 16 * names.Count);
    for (int i = 0; i < names.Count; i++) { long c = BitConverter.ToInt64(b, 16 * i); long was; d.TryGetValue(names[i], out was); d[names[i]] = was + c; }
    for (int k = 0; k < ids.Count; k++) {
      var t = Rd(data + tables + 4096L * k, 4096);
      for (int id = 0; id < 512; id++) { long c = BitConverter.ToInt64(t, 8 * id); if (c > 0) d[names[ids[k]] + "#" + id] = c; }
    }
    return d;
  }
}
'@
$fcAnim = [Anim]::Get(); [Anim]::Set($true)
function FcLogLen() { $fs = [IO.File]::Open((PfLogPath), 'Open', 'Read', 'ReadWrite'); $n = $fs.Length; $fs.Close(); return $n }
function FcLogFrom($pos) { $fs = [IO.File]::Open((PfLogPath), 'Open', 'Read', 'ReadWrite'); try { $fs.Position = $pos; return (New-Object IO.StreamReader($fs, [Text.Encoding]::UTF8)).ReadToEnd() } finally { $fs.Close() } }
# Runs $act and says what was called meanwhile: per function the count and the count per second of the
# time PecoFence was animating ($Clock = 'runs': the lengths of its animation runs in the log) or of the
# whole action ('wall'). Returns the counts of SetTimer and of KillTimer, the frames and the seconds.
function FcCount([string]$name, [string]$Clock, [scriptblock]$act) {
  $pos = FcLogLen; $c0 = [Calls]::Read(); $sw = [Diagnostics.Stopwatch]::StartNew()
  & $act
  $wall = $sw.Elapsed.TotalSeconds; $c1 = [Calls]::Read()
  Start-Sleep -Milliseconds 300
  $text = FcLogFrom $pos
  $runs = @([regex]::Matches($text, 'animation run frames=(\d+) total_ms=([\d.]+)'))
  $frames = 0; $ms = 0.0; foreach ($m in $runs) { $frames += [int]$m.Groups[1].Value; $ms += [double]$m.Groups[2].Value }
  $draws = @([regex]::Matches($text, 'content draw ')).Count
  $sec = if ($Clock -eq 'runs' -and $ms -gt 0) { $ms / 1000 } else { $wall }
  $rows = foreach ($k in $c1.Keys) { $was = 0; if ($c0.ContainsKey($k)) { $was = $c0[$k] }; $d = $c1[$k] - $was; if ($d -gt 0) { [pscustomobject]@{ fn = $k; n = $d; rate = [math]::Round($d / $sec, 0) } } }
  $rows = @($rows | Sort-Object n -Descending)
  Log "CALLS $name | $([math]::Round($sec, 2)) s of $(if ($Clock -eq 'runs' -and $ms -gt 0) { 'animation' } else { 'the action' }), $frames animation frames in $($runs.Count) runs, $draws content draws | $(($rows | ForEach-Object { "$($_.fn) $($_.n) ($($_.rate)/s)" }) -join ', ')"
  $set = 0; $kill = 0; foreach ($r in $rows) { if ($r.fn -match '!SetTimer$') { $set += $r.n }; if ($r.fn -match '!KillTimer$') { $kill += $r.n } }
  $often = @($rows | Where-Object { $_.rate -ge 20 -and $_.fn -notmatch '#' } | ForEach-Object { "$($_.fn -replace '^\w+!', '') $($_.rate)/s" })
  return @{ set = $set; kill = $kill; frames = $frames; draws = $draws; sec = $sec; often = ($often -join ', ') }
}
trap { PfTrap $_; continue }

Case 'setup: a tall fence of 150 files, the counters in place'
$dir = "$PfRun\many"; New-Item -ItemType Directory -Force $dir | Out-Null
1..150 | ForEach-Object { [IO.File]::WriteAllText(("$dir\f{0:D3}.txt" -f $_), 'x') }
PfStart
# 普通: the steps look at a fence on its way, and it is there for twice as long as with 快, the default.
Pf settings set rollUp.rollSpeed normal | Out-Null
Pf fence create --portal $dir --title Many --rect '40,60,420,600' | Out-Null; Start-Sleep -Seconds 4
$f = PfFence 'Many'
$n = [Calls]::Attach((Get-Process pecofence | Select-Object -First 1).Id, '^(user32|gdi32|dwmapi|imm32|uxtheme|comctl32)\.dll$')
Check 'the fence is there and the imports have their counters' ($null -ne $f -and $n -gt 100) "fence: $([bool]$f); imports counted: $n"
$wr = (FenceGet Many).windowRect
$tx = $wr.x + 200; $ty = $wr.y + 14
ParkMouse 1100 700

Case 'a roll up and down'
$r = FcCount 'roll' 'runs' { for ($i = 0; $i -lt [int]$Rounds; $i++) { Pf fence roll Many | Out-Null; Start-Sleep -Milliseconds 700; Pf fence unroll Many | Out-Null; Start-Sleep -Milliseconds 700 } }
Check 'roll: the fence animated' ($r.frames -ge 8 * [int]$Rounds) "$($r.frames) frames in $([math]::Round($r.sec, 2)) s of animation"
Check 'roll: no timer is set per frame' ($r.set -le $r.frames / 2) "SetTimer calls: $($r.set) in $($r.frames) frames (KillTimer: $($r.kill)); called 20 times a second or more: $($r.often)"

Case 'an expansion under the pointer'
Pf fence roll Many | Out-Null; Start-Sleep -Milliseconds 900
$r = FcCount 'hover-expand' 'runs' { for ($i = 0; $i -lt [int]$Rounds; $i++) { [G]::MoveTo($tx, $ty); Start-Sleep -Milliseconds 1100; [G]::MoveTo(1100, 700); Start-Sleep -Milliseconds 1100 } }
Check 'hover: the fence opened under the pointer and closed again' ($r.frames -ge 8 * [int]$Rounds) "$($r.frames) frames in $([math]::Round($r.sec, 2)) s of animation"
Check 'hover: no timer is set per frame' ($r.set -le $r.frames / 2) "SetTimer calls: $($r.set) in $($r.frames) frames (KillTimer: $($r.kill)); called 20 times a second or more: $($r.often)"
Pf fence unroll Many | Out-Null; Start-Sleep -Milliseconds 900

Case 'a scroll'
[G]::MoveTo($tx, $wr.y + 300); Start-Sleep -Milliseconds 300
$r = FcCount 'scroll' 'wall' { for ($i = 0; $i -lt 30; $i++) { [G]::mouse_event(0x800, 0, 0, [BitConverter]::ToUInt32([BitConverter]::GetBytes([int]-120), 0), [UIntPtr]::Zero); Nap 50 }; for ($i = 0; $i -lt 30; $i++) { [G]::mouse_event(0x800, 0, 0, 120, [UIntPtr]::Zero); Nap 50 } }
Check 'scroll: the fence drew' ($r.draws -ge 30) "$($r.draws) content draws in $([math]::Round($r.sec, 2)) s"
Check 'scroll: no timer is set per draw' ($r.set -le $r.draws / 2) "SetTimer calls: $($r.set) in $($r.draws) draws (KillTimer: $($r.kill)); called 20 times a second or more: $($r.often)"

Case 'a drag of the fence'
$r = FcCount 'drag' 'wall' { [G]::MoveTo($tx, $ty); Nap 150; MDown; Nap 150; for ($s = 1; $s -le 60; $s++) { [G]::MoveTo($tx + 6 * $s, $ty + 2 * $s); Nap 30 }; Nap 200; MUp }
$wr2 = (FenceGet Many).windowRect
Check 'drag: the fence moved' ($wr2.x -gt $wr.x + 200) "x $($wr.x) to $($wr2.x)"
Check 'drag: no timer is set per move' ($r.set -le 10) "SetTimer calls: $($r.set) in $([math]::Round($r.sec, 2)) s of 60 moves (KillTimer: $($r.kill)); called 20 times a second or more: $($r.often)"

Case 'the trims come at their times after the last draw'
# The GPU trim 3 s and the idle trim 30 s after the last surface was drawn, as with a SetTimer at every draw.
ParkMouse 1100 700
$pos = FcLogLen; Start-Sleep -Seconds 34
$text = FcLogFrom $pos
$gpu = if ($text -match 'GPU trim timer due quiet_ms=(\d+)') { [int]$Matches[1] } else { -1 }
$idle = if ($text -match 'idle trim timer due quiet_ms=(\d+)') { [int]$Matches[1] } else { -1 }
Check 'the GPU trim is due 3 s after the last draw' ($gpu -ge 3000 -and $gpu -le 3100 -and $text -match 'GPU caches trimmed') "due $gpu ms after the last push; 'GPU caches trimmed' in the log: $($text -match 'GPU caches trimmed')"
# With less than 2,048 MB of physical memory available the working set is kept at that moment (78eaff3c),
# and the log says so with the available memory: that is the rule, and the check passes on it.
$keptLine = @($text -split "\r?\n" | Where-Object { $_ -match 'working set kept: memory is short' }) | Select-Object -Last 1
$keptMb = if ("$keptLine" -match 'available_mb=(\d+)') { [int]$Matches[1] } else { -1 }
$trimDone = ($text -match 'working set handed back') -or ($keptMb -ge 0 -and $keptMb -lt 2048)
Check 'the idle trim is due 30 s after the last draw' ($idle -ge 30000 -and $idle -le 30150 -and $trimDone) "due $idle ms after the last push; 'working set handed back' in the log: $($text -match 'working set handed back'); kept for short memory: $(if ($keptMb -ge 0) { "available $keptMb MB where 2048 are needed" } else { 'no' })"

Case 'cleanup'
PfQuit
[Anim]::Set($fcAnim)
Remove-Item -LiteralPath $dir -Recurse -Force -ErrorAction SilentlyContinue
