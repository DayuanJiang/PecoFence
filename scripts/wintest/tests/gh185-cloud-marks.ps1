# GitHub #185: the icon of a file in a cloud folder (OneDrive's Files On-Demand) carries the mark
# File Explorer gives it: a cloud for a file that is only online, a green tick for one on this
# PC, a white tick on green for one always kept on this PC. A file the cloud folder has not
# taken, a file outside a cloud folder and a folder whose attributes say nothing carry none.
#
# The cloud folders are made without an account, through cldapi.dll (the Cloud Files API that
# OneDrive itself uses): CfRegisterSyncRoot makes a folder a cloud folder's, CfCreatePlaceholders
# a file that is only online, CfConvertToPlaceholder takes a file that is here, CfSetPinState and
# attrib +P / -P keep it. A stand-in for OneDrive's program (CfConnectSyncRoot, with the callback
# that hands out a file's bytes) lives in this job's PowerShell: a file that is only online comes
# onto this PC when a program reads it, as a double-click in a fence makes Notepad do.
# Two cloud folders: C:\pf\run\cloud, shown as a folder fence, and pf's Desktop itself (the files
# d-*, in the first-run fences). At the end the d-* files are deleted and the Desktop is no cloud
# folder again; a job that was ended early leaves it one, which changes nothing for other jobs
# (their files are files the cloud folder has not taken) and is undone by the next run of this file.
#
# What a file carries is read from "item list" (cloud: online | here | kept), and for three files
# from the pixels of the icon's bottom-left corner. Not covered here: a real OneDrive folder.

Add-Type @'
using System; using System.IO; using System.Runtime.InteropServices; using System.Collections.Generic;
public static class Cf {
  [StructLayout(LayoutKind.Sequential)] struct REG { public uint StructSize; public IntPtr ProviderName; public IntPtr ProviderVersion; public IntPtr SyncRootIdentity; public uint SyncRootIdentityLength; public IntPtr FileIdentity; public uint FileIdentityLength; public Guid ProviderId; }
  [StructLayout(LayoutKind.Sequential)] struct POL { public uint StructSize; public ushort HydPrimary; public ushort HydModifier; public ushort PopPrimary; public ushort PopModifier; public uint InSync; public uint HardLink; public uint PlaceholderManagement; }
  [StructLayout(LayoutKind.Sequential)] struct CREATE { public IntPtr RelativeFileName; public long CreationTime; public long LastAccessTime; public long LastWriteTime; public long ChangeTime; public uint FileAttributes; public long FileSize; public IntPtr FileIdentity; public uint FileIdentityLength; public uint Flags; public int Result; public long CreateUsn; }
  [StructLayout(LayoutKind.Sequential)] struct CBREG { public uint Type; public IntPtr Callback; }
  [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode, Pack=4)] struct FIND { public uint attrs; public uint c0, c1, a0, a1, w0, w1; public uint sizeHigh; public uint sizeLow; public uint tag; public uint reserved1; [MarshalAs(UnmanagedType.ByValTStr, SizeConst=260)] public string name; [MarshalAs(UnmanagedType.ByValTStr, SizeConst=14)] public string alt; }
  [DllImport("cldapi.dll", CharSet=CharSet.Unicode)] static extern int CfRegisterSyncRoot(string path, ref REG reg, ref POL pol, uint flags);
  [DllImport("cldapi.dll", CharSet=CharSet.Unicode)] static extern int CfUnregisterSyncRoot(string path);
  [DllImport("cldapi.dll", CharSet=CharSet.Unicode)] static extern int CfCreatePlaceholders(string dir, ref CREATE info, uint count, uint flags, out uint done);
  [DllImport("cldapi.dll")] static extern int CfConvertToPlaceholder(IntPtr h, IntPtr id, uint idLen, uint flags, IntPtr usn, IntPtr ov);
  [DllImport("cldapi.dll")] static extern int CfSetPinState(IntPtr h, int state, uint flags, IntPtr ov);
  [DllImport("cldapi.dll", CharSet=CharSet.Unicode)] static extern int CfConnectSyncRoot(string path, [In] CBREG[] table, IntPtr ctx, uint flags, out long key);
  [DllImport("cldapi.dll")] static extern int CfDisconnectSyncRoot(long key);
  [DllImport("cldapi.dll")] static extern int CfExecute(IntPtr info, IntPtr pars);
  [DllImport("kernel32.dll", CharSet=CharSet.Unicode)] static extern IntPtr CreateFileW(string name, uint access, uint share, IntPtr sa, uint disp, uint flags, IntPtr t);
  [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
  [DllImport("kernel32.dll", CharSet=CharSet.Unicode)] static extern IntPtr FindFirstFileW(string name, out FIND data);
  [DllImport("kernel32.dll")] static extern bool FindClose(IntPtr h);
  delegate void CB(IntPtr info, IntPtr pars);
  static CB keep = OnFetch; static List<long> keys = new List<long>();
  public static int Fetches;
  static string Hr(int hr) { return hr == 0 ? "ok" : "0x" + hr.ToString("X8"); }
  // A folder becomes a cloud folder's root: its files are all listed here, a file's data comes when it is read.
  public static string Register(string path) {
    var reg = new REG(); reg.StructSize = (uint)Marshal.SizeOf(typeof(REG));
    reg.ProviderName = Marshal.StringToHGlobalUni("PfTestCloud"); reg.ProviderVersion = Marshal.StringToHGlobalUni("1.0");
    reg.ProviderId = new Guid("7e0f6c1d-3b6a-4c55-9d0e-185185185185");
    var pol = new POL(); pol.StructSize = (uint)Marshal.SizeOf(typeof(POL)); pol.HydPrimary = 2; pol.PopPrimary = 3;
    int hr = CfRegisterSyncRoot(path, ref reg, ref pol, 2 | 4);
    if (hr != 0) hr = CfRegisterSyncRoot(path, ref reg, ref pol, 1 | 2 | 4);
    return Hr(hr);
  }
  public static string Unregister(string path) { return Hr(CfUnregisterSyncRoot(path)); }
  // A file that is only online: 'size' bytes that are not on this disk.
  public static string Online(string dir, string name, long size) {
    var c = new CREATE(); c.RelativeFileName = Marshal.StringToHGlobalUni(name);
    long now = DateTime.UtcNow.ToFileTimeUtc(); c.CreationTime = now; c.LastAccessTime = now; c.LastWriteTime = now; c.ChangeTime = now;
    c.FileAttributes = 0x20; c.FileSize = size; c.FileIdentity = Marshal.StringToHGlobalAnsi("id-" + name); c.FileIdentityLength = (uint)(name.Length + 4); c.Flags = 2;
    uint done; int hr = CfCreatePlaceholders(dir, ref c, 1, 0, out done);
    return Hr(hr != 0 ? hr : c.Result);
  }
  static IntPtr Open(string path) { return CreateFileW(path, 0x0100 | 0x0080, 7, IntPtr.Zero, 3, 0x02000000, IntPtr.Zero); }
  // A file or folder on this disk becomes the cloud folder's, in sync, its data here.
  public static string Take(string path) {
    var h = Open(path); int hr = CfConvertToPlaceholder(h, Marshal.StringToHGlobalAnsi("id"), 3, 1, IntPtr.Zero, IntPtr.Zero); CloseHandle(h); return Hr(hr);
  }
  // "Always keep on this device".
  public static string Pin(string path) { var h = Open(path); int hr = CfSetPinState(h, 1, 0, IntPtr.Zero); CloseHandle(h); return Hr(hr); }
  // The stand-in for OneDrive's own program: it hands out a file's bytes when a program reads a file that is only online.
  static void OnFetch(IntPtr info, IntPtr pars) {
    long conn = Marshal.ReadInt64(info, 8), transfer = Marshal.ReadInt64(info, 112), request = Marshal.ReadInt64(info, 144);
    long off = Marshal.ReadInt64(pars, 16), len = Marshal.ReadInt64(pars, 24);
    var text = new byte[len]; for (long i = 0; i < len; i++) text[i] = (byte)(i % 64 == 63 ? 10 : 97 + i % 26);
    IntPtr buf = Marshal.AllocHGlobal((int)len); Marshal.Copy(text, 0, buf, (int)len);
    IntPtr oi = Marshal.AllocHGlobal(48); Marshal.Copy(new byte[48], 0, oi, 48);
    Marshal.WriteInt32(oi, 0, 48); Marshal.WriteInt64(oi, 8, conn); Marshal.WriteInt64(oi, 16, transfer); Marshal.WriteInt64(oi, 40, request);
    IntPtr op = Marshal.AllocHGlobal(40); Marshal.Copy(new byte[40], 0, op, 40);
    Marshal.WriteInt32(op, 0, 40); Marshal.WriteIntPtr(op, 16, buf); Marshal.WriteInt64(op, 24, off); Marshal.WriteInt64(op, 32, len);
    if (CfExecute(oi, op) == 0) Fetches++;
  }
  public static string Connect(string path) {
    var t = new CBREG[] { new CBREG { Type = 0, Callback = Marshal.GetFunctionPointerForDelegate(keep) }, new CBREG { Type = 0xffffffff, Callback = IntPtr.Zero } };
    long key; int hr = CfConnectSyncRoot(path, t, IntPtr.Zero, 0, out key); if (hr == 0) keys.Add(key); return Hr(hr);
  }
  public static void DisconnectAll() { foreach (var k in keys) CfDisconnectSyncRoot(k); keys.Clear(); }
  // The attributes and the reparse tag as this process (PowerShell) sees them.
  public static string Seen(string path) {
    FIND d; var h = FindFirstFileW(path, out d); if (h == new IntPtr(-1)) return "not found";
    FindClose(h); return "attributes 0x" + d.attrs.ToString("X8") + " tag 0x" + d.tag.ToString("X8");
  }
}
'@

$Names = 'online.txt', 'here.txt', 'kept.txt', 'plain.txt', 'Notepad.lnk', 'folder', 'kept folder'
# The seven files of a cloud folder, each name with the prefix $p.
function Fill($dir, $p) {
  $r = @()
  $r += "online $([Cf]::Online($dir, "$($p)online.txt", 30000))"
  Set-Content -LiteralPath "$dir\$($p)here.txt" -Value ('here ' * 2000);  $r += "here $([Cf]::Take("$dir\$($p)here.txt"))"
  Set-Content -LiteralPath "$dir\$($p)kept.txt" -Value ('kept ' * 2000);  $r += "kept $([Cf]::Take("$dir\$($p)kept.txt")) $([Cf]::Pin("$dir\$($p)kept.txt"))"
  Set-Content -LiteralPath "$dir\$($p)plain.txt" -Value 'a file the cloud folder has not taken'
  $s = (New-Object -ComObject WScript.Shell).CreateShortcut("$dir\$($p)Notepad.lnk"); $s.TargetPath = "$env:WINDIR\notepad.exe"; $s.Save()
  $r += "shortcut $([Cf]::Take("$dir\$($p)Notepad.lnk"))"
  New-Item -ItemType Directory -Force "$dir\$($p)folder" | Out-Null;  $r += "folder $([Cf]::Take("$dir\$($p)folder"))"
  New-Item -ItemType Directory -Force "$dir\$($p)kept folder" | Out-Null;  $r += "kept folder $([Cf]::Take("$dir\$($p)kept folder")) $([Cf]::Pin("$dir\$($p)kept folder"))"
  return ($r -join '; ')
}
# What PecoFence says of a file: online, here, kept, none, or 'not listed'. $fence: in that fence.
function CloudOf($name, $fence = '') {
  $all = if ($fence) { @(PfJson item list --fence $fence) } else { @(PfJson item list) }
  $it = $all | Where-Object { $_ -and $_.fileName -eq $name } | Select-Object -First 1
  if (-not $it) { return 'not listed' }
  if ($it.cloud) { return "$($it.cloud)" }
  return 'none'
}
function WaitCloud($name, $want, $sec = 8) {
  for ($k = 0; $k -lt $sec * 4; $k++) { $c = CloudOf $name; if ($c -eq $want) { return $c }; Start-Sleep -Milliseconds 250 }
  return $c
}
# All seven at once: "online.txt=online here.txt=here ...".
function Marks($p) { return (($Names | ForEach-Object { "$_=$(CloudOf "$p$_")" }) -join ' ') }
$Want = 'online.txt=online here.txt=here kept.txt=kept plain.txt=none Notepad.lnk=here folder=none kept folder=kept'
# The green and the blue pixels in the bottom-left 16 x 16 of an icon of the fence "cloud" (icons
# of 48, 100 %): the marks' own colours, which the grey wallpaper and a text file's icon lack.
function CornerInk($name) {
  $p = ItemAt 'cloud' $name
  $b = [Px]::Grab($p[0] - 24, $p[1] + 8, 16, 16); $px = [Px]::Pixels($b); $b.Dispose()
  $green = 0; $blue = 0
  foreach ($c in $px) { $r = ($c -shr 16) -band 255; $g = ($c -shr 8) -band 255; $bl = $c -band 255; if ($g -gt $r + 50 -and $g -gt $bl + 50) { $green++ }; if ($bl -gt $r + 60 -and $bl -gt $g + 30) { $blue++ } }
  return @{ green = $green; blue = $blue }
}

Case 'setup'
CloseWindows
GreyWallpaper
Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
foreach ($n in $Names) { Remove-Item -LiteralPath (Join-Path $PfDesk "d-$n") -Recurse -Force -ErrorAction SilentlyContinue }
$root = "$PfRun\cloud"; $out = "$PfRun\outside"
New-Item -ItemType Directory -Force $root, $out | Out-Null
$made = "the folder $([Cf]::Register($root)): $(Fill $root 'f-'); the Desktop $([Cf]::Register($PfDesk)): $(Fill $PfDesk 'd-')"
Check 'two cloud folders are made without an account' ($made -notmatch '0x') $made
Log "as PowerShell sees them: online $([Cf]::Seen("$root\f-online.txt")); here $([Cf]::Seen("$root\f-here.txt")); kept $([Cf]::Seen("$root\f-kept.txt")); plain $([Cf]::Seen("$root\f-plain.txt")); the Desktop $([Cf]::Seen($PfDesk))"
# Outside a cloud folder: a file with the "pinned" attribute, which attrib sets on any file.
Set-Content -LiteralPath "$out\o-pinned.txt" -Value 'outside'
& attrib.exe +P "$out\o-pinned.txt" | Out-Null
PfStart
Pf fence create --portal $root --rect '40,80,520,330' | Out-Null
Pf fence create --portal $out --rect '40,440,260,160' | Out-Null
Start-Sleep -Seconds 3

Case 'what each file carries'
$f = Marks 'f-'
Check 'in the folder fence: a cloud, two ticks, the shortcut its tick, the folder that is kept its mark, the rest nothing' ($f -eq $Want) "$f"
$d = Marks 'd-'
Check 'the same on the desktop, in the fences the rules filed the files in' ($d -eq $Want) "$d"
Check 'a file outside a cloud folder carries nothing, whatever its attributes' ((CloudOf 'o-pinned.txt') -eq 'none' -and (CloudOf 'Recycle Bin') -eq 'none') "o-pinned.txt (attrib +P): $(CloudOf 'o-pinned.txt'); Recycle Bin: $(CloudOf 'Recycle Bin')"
ParkMouse
$kept = CornerInk 'f-kept'; $here = CornerInk 'f-here'; $online = CornerInk 'f-online'; $plain = CornerInk 'f-plain'
Check 'the marks are drawn on the bottom-left corner of the icons' ($kept.green -gt 110 -and $here.green -gt 25 -and $here.green -lt 110 -and $online.blue -gt 15 -and $online.green -lt 5 -and $plain.green -lt 5 -and $plain.blue -lt 5) "green and blue pixels of 256: kept $($kept.green)/$($kept.blue), here $($here.green)/$($here.blue), online $($online.green)/$($online.blue), plain $($plain.green)/$($plain.blue)"
Shot 'icons-48'
Pf fence create --title Smart185 --smart-folder $root --rect '600,80,520,330' | Out-Null
Start-Sleep -Seconds 4
$s = (('online.txt', 'here.txt', 'kept.txt', 'plain.txt', 'Notepad.lnk') | ForEach-Object { "$_=$(CloudOf "f-$_" 'Smart185')" }) -join ' '
Check 'a smart fence over the folder shows the files with the same marks' ($s -eq 'online.txt=online here.txt=here kept.txt=kept plain.txt=none Notepad.lnk=here') "$s"
Pf fence delete Smart185 | Out-Null

Case 'a change shows without a restart'
& attrib.exe +P "$root\f-here.txt" | Out-Null
$a = WaitCloud 'f-here.txt' 'kept'
& attrib.exe -P "$root\f-here.txt" | Out-Null
$b = WaitCloud 'f-here.txt' 'here'
Check 'folder fence: attrib +P makes the tick the kept one, attrib -P the plain one again' ($a -eq 'kept' -and $b -eq 'here') "after +P: $a; after -P: $b"
& attrib.exe +P (Join-Path $PfDesk 'd-here.txt') | Out-Null
$a = WaitCloud 'd-here.txt' 'kept'
Check 'desktop: attrib +P makes the tick the kept one' ($a -eq 'kept') "after +P: $a"
$t = [Cf]::Take("$root\f-plain.txt")
$a = WaitCloud 'f-plain.txt' 'here'
Check 'a file the cloud folder takes gets its tick' ($a -eq 'here') "taken: $t; then: $a"
# The file that is only online is opened from the fence: Notepad reads it, the stand-in hands
# out its bytes, and the cloud becomes the tick.
$conn = "$([Cf]::Connect($root)) $([Cf]::Connect($PfDesk))"
$p = ItemAt 'cloud' 'f-online'
DblClick $p[0] $p[1]
$a = WaitCloud 'f-online.txt' 'here' 15
$opened = NotepadTitles
Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Seconds 1
ParkMouse
$ink = CornerInk 'f-online'
Check 'a double-click on the file that is only online brings it here: the cloud becomes the tick' ($a -eq 'here' -and [Cf]::Fetches -ge 1 -and $ink.green -gt 25 -and $ink.blue -lt 5) "stand-in: $conn, handed out $([Cf]::Fetches) time(s); item list: $a; corner green $($ink.green) blue $($ink.blue); Notepad: $opened"
& cmd.exe /c "type ""$(Join-Path $PfDesk 'd-online.txt')"" > nul"
$a = WaitCloud 'd-online.txt' 'here' 15
Check 'desktop: the file that is only online, read by a program, gets the tick' ($a -eq 'here') "then: $a"

Case 'the other views and sizes (pictures)'
Pf fence set cloud layout details | Out-Null; Start-Sleep -Seconds 2; Shot 'details'
Pf fence set cloud layout list | Out-Null; Start-Sleep -Seconds 2; Shot 'list'
Pf fence set cloud layout icons | Out-Null
Pf fence set cloud iconSize 32 | Out-Null; Start-Sleep -Seconds 2; Shot 'icons-32'
Pf fence set cloud iconSize 96 | Out-Null; Start-Sleep -Seconds 2; Shot 'icons-96'
$f = Marks 'f-'
Check 'the files carry the same in every view' ($f -eq 'online.txt=here here.txt=here kept.txt=kept plain.txt=here Notepad.lnk=here folder=none kept folder=kept') "$f"

Case 'end'
PfQuit
[Cf]::DisconnectAll()
foreach ($n in $Names) { Remove-Item -LiteralPath (Join-Path $PfDesk "d-$n") -Recurse -Force -ErrorAction SilentlyContinue }
$un = "the Desktop $([Cf]::Unregister($PfDesk)), the folder $([Cf]::Unregister($root))"
Check 'the Desktop is no cloud folder again' ($un -notmatch '0x' -and [Cf]::Seen($PfDesk) -match 'tag 0x00000000') "$un; $([Cf]::Seen($PfDesk))"
