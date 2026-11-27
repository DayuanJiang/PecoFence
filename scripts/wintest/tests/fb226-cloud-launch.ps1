# Feedback #226: while a cloud file (OneDrive, online-only) downloads because it was opened from a
# fence, the other fences go on working.
# The steps make their own cloud folder with Windows' Cloud Files API ([SlowCloud], in this
# PowerShell process): a folder whose files are placeholders, and a download that takes
# $Delay seconds (default 15). A folder fence shows it; a double-click on a placeholder opens
# it, Windows downloads it first, and meanwhile another fence is asked: a right-click opens its
# menu, the command line gets an answer. Showing the folder must download nothing.
#   --var Part=EXE  a program    --var Part=LNK  a shortcut    --var Part=TXT  a text file
#   --var Part=DESK an online-only shortcut to a folder on the desktop (the desktop is the cloud
#                   folder for that case), in a fence with 「双击文件夹或文件夹快捷方式时在此栅栏内打开」
#   --var Part=WHO  first shows the folder in File Explorer and logs which files it downloads
trap { PfTrap $_; continue }
if (-not $Part) { $Part = 'EXELNKTXTDESK' }
if (-not $Delay) { $Delay = 15 }

Add-Type -TypeDefinition @'
using System; using System.IO; using System.Collections.Generic; using System.Runtime.InteropServices; using System.Threading;
public static class SlowCloud {
  [DllImport("cldapi.dll", CharSet=CharSet.Unicode)] static extern int CfRegisterSyncRoot(string path, IntPtr reg, IntPtr policies, uint flags);
  [DllImport("cldapi.dll", CharSet=CharSet.Unicode)] static extern int CfUnregisterSyncRoot(string path);
  [DllImport("cldapi.dll", CharSet=CharSet.Unicode)] static extern int CfConnectSyncRoot(string path, IntPtr table, IntPtr ctx, uint flags, out long key);
  [DllImport("cldapi.dll")] static extern int CfDisconnectSyncRoot(long key);
  [DllImport("cldapi.dll", CharSet=CharSet.Unicode)] static extern int CfCreatePlaceholders(string baseDir, IntPtr array, uint count, uint flags, out uint processed);
  [DllImport("cldapi.dll")] static extern int CfExecute(IntPtr opInfo, IntPtr opParams);
  delegate void Callback(IntPtr info, IntPtr parms);
  static Callback keep; static int delay;
  static Dictionary<string, long> conns = new Dictionary<string, long>();
  static Dictionary<string, byte[]> files = new Dictionary<string, byte[]>();
  public static int Fetches = 0, Done = 0;
  public static string Last = "";
  // Every download Windows asked for: "name | process id | program | time".
  public static List<string> Asked = new List<string>();
  static IntPtr Zero(int n) { var p = Marshal.AllocHGlobal(n); for (int i = 0; i < n; i++) Marshal.WriteByte(p, i, 0); return p; }
  static string Hr(int hr) { return "0x" + hr.ToString("X8"); }
  // Registers and connects the folder as a cloud folder whose downloads take delayMs.
  public static string Start(string root, int delayMs) {
    delay = delayMs;
    Directory.CreateDirectory(root);
    IntPtr reg = Zero(72);                                   // CF_SYNC_REGISTRATION
    Marshal.WriteInt32(reg, 0, 72);
    Marshal.WriteIntPtr(reg, 8, Marshal.StringToHGlobalUni("PecoFence wintest slow cloud"));
    Marshal.WriteIntPtr(reg, 16, Marshal.StringToHGlobalUni("1.0"));
    Marshal.WriteIntPtr(reg, 24, Marshal.StringToHGlobalUni("pf-wintest")); Marshal.WriteInt32(reg, 32, 22);
    Marshal.Copy(new Guid("7f0a5c1e-3b7a-4c55-9a67-2f1d6b0e9a11").ToByteArray(), 0, IntPtr.Add(reg, 52), 16);
    IntPtr pol = Zero(24);                                   // CF_SYNC_POLICIES
    Marshal.WriteInt32(pol, 0, 24);
    Marshal.WriteInt16(pol, 4, 2);                           // hydration: full
    Marshal.WriteInt16(pol, 8, 3);                           // population: always full
    int hr = CfRegisterSyncRoot(root, reg, pol, 1 | 2 | 4);
    if (hr != 0) return "register " + Hr(hr);
    if (keep == null) keep = new Callback(OnFetch);   // one delegate for every folder, never collected
    IntPtr table = Zero(32);                                 // CF_CALLBACK_REGISTRATION x 2
    Marshal.WriteInt32(table, 0, 0); Marshal.WriteIntPtr(table, 8, Marshal.GetFunctionPointerForDelegate(keep));
    Marshal.WriteInt32(table, 16, -1);
    long conn; hr = CfConnectSyncRoot(root, table, IntPtr.Zero, 2, out conn);   // with the asking process
    conns[root] = conn;
    if (hr != 0) return "connect " + Hr(hr);
    return "ok";
  }
  // One online-only file with these bytes.
  public static string Add(string root, string name, byte[] data) {
    files[name] = data;
    IntPtr ph = Zero(88);                                    // CF_PLACEHOLDER_CREATE_INFO
    Marshal.WriteIntPtr(ph, 0, Marshal.StringToHGlobalUni(name));
    long now = DateTime.UtcNow.ToFileTimeUtc();
    foreach (int o in new int[] { 8, 16, 24, 32 }) Marshal.WriteInt64(ph, o, now);
    Marshal.WriteInt32(ph, 40, 0x80);
    Marshal.WriteInt64(ph, 48, data.Length);
    Marshal.WriteIntPtr(ph, 56, Marshal.StringToHGlobalUni(name)); Marshal.WriteInt32(ph, 64, (name.Length + 1) * 2);
    Marshal.WriteInt32(ph, 68, 2);                           // in sync
    uint n; int hr = CfCreatePlaceholders(root, ph, 1, 0, out n);
    if (hr != 0) return "placeholder " + Hr(hr) + " item " + Hr(Marshal.ReadInt32(ph, 72));
    return "ok";
  }
  static void OnFetch(IntPtr info, IntPtr parms) {
    long ck = Marshal.ReadInt64(info, 8), tk = Marshal.ReadInt64(info, 112), rk = Marshal.ReadInt64(info, 144);
    string name = Marshal.PtrToStringUni(Marshal.ReadIntPtr(info, 88));
    long off = Marshal.ReadInt64(parms, 16), len = Marshal.ReadInt64(parms, 24);
    IntPtr pi = Marshal.ReadIntPtr(info, 136);               // CF_PROCESS_INFO
    string who = pi == IntPtr.Zero ? "?" : Marshal.ReadInt32(pi, 4) + " | " + Path.GetFileName(Marshal.PtrToStringUni(Marshal.ReadIntPtr(pi, 8)) ?? "?");
    lock (Asked) Asked.Add(name + " | " + who + " | " + DateTime.Now.ToString("HH:mm:ss.fff"));
    Interlocked.Increment(ref Fetches);
    Last = "fetch '" + name + "' offset=" + off + " length=" + len + " at " + DateTime.Now.ToString("HH:mm:ss.fff");
    var t = new Thread(delegate() {
      Thread.Sleep(delay);
      byte[] data; if (!files.TryGetValue(name, out data)) data = new byte[0];
      IntPtr buf = Marshal.AllocHGlobal(Math.Max(1, data.Length)); Marshal.Copy(data, 0, buf, data.Length);
      IntPtr oi = Zero(48);                                  // CF_OPERATION_INFO, transfer data
      Marshal.WriteInt32(oi, 0, 48); Marshal.WriteInt64(oi, 8, ck); Marshal.WriteInt64(oi, 16, tk); Marshal.WriteInt64(oi, 40, rk);
      IntPtr op = Zero(40);                                  // CF_OPERATION_PARAMETERS.TransferData
      Marshal.WriteInt32(op, 0, 40); Marshal.WriteIntPtr(op, 16, buf); Marshal.WriteInt64(op, 24, 0); Marshal.WriteInt64(op, 32, data.Length);
      int hr = CfExecute(oi, op);
      Last += "; sent " + data.Length + " bytes " + Hr(hr) + " at " + DateTime.Now.ToString("HH:mm:ss.fff");
      Interlocked.Increment(ref Done);
    });
    t.IsBackground = true; t.Start();
  }
  [ComImport, Guid("bcc18b79-ba16-442f-80c4-8a59c30c463b"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
  interface IShellItemImageFactory { [PreserveSig] int GetImage(long size, int flags, out IntPtr bitmap); }
  [DllImport("shell32.dll", CharSet=CharSet.Unicode)] static extern int SHCreateItemFromParsingName(string path, IntPtr bc, ref Guid iid, [MarshalAs(UnmanagedType.Interface)] out IShellItemImageFactory item);
  [DllImport("shell32.dll", CharSet=CharSet.Unicode)] static extern IntPtr SHGetFileInfoW(string path, uint attrs, byte[] info, uint size, uint flags);
  // The shell's picture of a file, as PecoFence asks for it (GetImage, 48 px, flags 1 | 4 with iconOnly) or as
  // an icon (SHGetFileInfo): "hr ms".
  public static string GetImage(string path, int flags) {
    var iid = new Guid("bcc18b79-ba16-442f-80c4-8a59c30c463b"); IShellItemImageFactory f;
    var sw = System.Diagnostics.Stopwatch.StartNew();
    int hr = SHCreateItemFromParsingName(path, IntPtr.Zero, ref iid, out f);
    if (hr != 0) return "item " + Hr(hr);
    IntPtr bm; hr = f.GetImage(48L | (48L << 32), flags, out bm);
    return Hr(hr) + " " + sw.ElapsedMilliseconds + " ms";
  }
  public static string GetImage256(string path, int flags) {
    var iid = new Guid("bcc18b79-ba16-442f-80c4-8a59c30c463b"); IShellItemImageFactory f;
    var sw = System.Diagnostics.Stopwatch.StartNew();
    int hr = SHCreateItemFromParsingName(path, IntPtr.Zero, ref iid, out f);
    if (hr != 0) return "item " + Hr(hr);
    IntPtr bm; hr = f.GetImage(256L | (256L << 32), flags, out bm);
    return Hr(hr) + " " + sw.ElapsedMilliseconds + " ms";
  }
  [ComImport, Guid("43826d1e-e718-42ee-bc55-a1e261c37bfe"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
  interface IShellItem { [PreserveSig] int BindToHandler(IntPtr bc, ref Guid bhid, ref Guid iid, out IntPtr v); [PreserveSig] int GetParent(out IntPtr p); [PreserveSig] int GetDisplayName(int n, out IntPtr name); [PreserveSig] int GetAttributes(uint mask, out uint attrs); }
  [DllImport("shell32.dll", CharSet=CharSet.Unicode, EntryPoint="SHCreateItemFromParsingName")] static extern int ItemFromName(string path, IntPtr bc, ref Guid iid, [MarshalAs(UnmanagedType.Interface)] out IShellItem item);
  public static string IsLink(string path) {
    var iid = new Guid("43826d1e-e718-42ee-bc55-a1e261c37bfe"); IShellItem it;
    var sw = System.Diagnostics.Stopwatch.StartNew();
    int hr = ItemFromName(path, IntPtr.Zero, ref iid, out it);
    if (hr != 0) return "item " + Hr(hr);
    uint a; hr = it.GetAttributes(0x00010000, out a);
    return Hr(hr) + " link=" + ((a & 0x00010000) != 0) + " " + sw.ElapsedMilliseconds + " ms";
  }
  public static string FileInfoIcon(string path, uint flags) {
    var sw = System.Diagnostics.Stopwatch.StartNew();
    IntPtr r = SHGetFileInfoW(path, 0x80, new byte[700], 700, flags);
    return (r == IntPtr.Zero ? "none" : "ok") + " " + sw.ElapsedMilliseconds + " ms";
  }
  public static string Stop(string root) {
    long conn; int a = conns.TryGetValue(root, out conn) ? CfDisconnectSyncRoot(conn) : -1; int b = CfUnregisterSyncRoot(root);
    return "disconnect " + Hr(a) + " unregister " + Hr(b);
  }
}
'@

$ClRoot = "$PfRun\cloud"
function ClPt($fence, $file) {
  $order = @(@(PfJson item list --fence $fence) | Where-Object { $_ -and $_.fileName } | ForEach-Object { $_.fileName })
  $i = [array]::IndexOf($order, $file)
  if ($i -lt 0) { Log "ClPt: '$file' is not in '$fence' ($($order -join ', '))"; return $null }
  return (CellPt $fence $i)
}
function ClAttr($path) { return ('0x{0:X}' -f [int](Get-Item -LiteralPath $path -Force).Attributes) }
function ClAsked($from = 0) { return ((@([SlowCloud]::Asked) | Select-Object -Skip $from) -join ' ; ') }
function ClNotepad() { return ((@([W]::Tops('Notepad')) | ForEach-Object { [W]::Title($_) }) -join ' | ') }
# A folder of the cloud folder with one online-only file.
function ClFile($sub, $name, [byte[]]$bytes) {
  $dir = Join-Path $ClRoot $sub
  New-Item -ItemType Directory -Force $dir | Out-Null
  $r = [SlowCloud]::Add($dir, $name, $bytes)
  if ($r -ne 'ok') { Log "ClFile $sub\$($name): $r" }
  return (Join-Path $dir $name)
}
# A folder fence shows the folder of $file; the file is opened from it at once, while it is
# still online-only, and fence Alpha is asked three things while Windows downloads it.
# $opened: a script block that says whether the file's program is on screen.
function ClOpen($tag, $path, [scriptblock]$opened, [switch]$OwnIcon) {
  trap { PfTrap $_; continue }
  $file = Split-Path $path -Leaf
  $attr = ClAttr $path
  $d0 = [SlowCloud]::Done; $a0 = @([SlowCloud]::Asked).Count
  $q = FreeRect 280 220 1300 380
  Pf fence create --portal (Split-Path $path) --title '云盘' --rect "$($q[0]),$($q[1]),280,220" | Out-Null
  Start-Sleep -Milliseconds 1500
  # The only icon of the fence (the command line's item list would read a shortcut's target).
  $pt = CellPt '云盘' 0
  $shown = ClAsked $a0
  $icon0 = IconCrop '云盘' 0 "$tag-icon-online-only"
  Log "$tag before: attributes $attr; asked since the fence shows it: $shown"
  DoubleClick $pt[0] $pt[1]
  for ($k = 0; $k -lt 20 -and @([SlowCloud]::Asked).Count -eq $a0; $k++) { Start-Sleep -Milliseconds 100 }
  $asked = @([SlowCloud]::Asked).Count -gt $a0
  Start-Sleep -Milliseconds 500
  $early = (& $opened)
  # 1. A right-click on Alpha opens its menu.
  [G]::RClick($script:AlphaPt[0], $script:AlphaPt[1])
  $m = MenuWin 3
  $menu = $m -ne [IntPtr]::Zero
  $still = [SlowCloud]::Done -eq $d0
  Shot "$tag-during"
  CloseMenus
  # 2. The command line gets an answer.
  $sw = [Diagnostics.Stopwatch]::StartNew(); $raw = "$(Pf fence get Alpha)"; $cli = [int]$sw.ElapsedMilliseconds
  $t = if ($raw -match '"title"\s*:\s*"Alpha"') { 'Alpha' } else { ($raw -replace '\s+', ' ').Substring(0, [math]::Min(90, $raw.Length)) }
  # 3. Alpha's window answers a message (it does while Windows waits inside the shell's call too).
  $ping = [Th]::MaxPing($script:AlphaWnd, 1000)
  Log "$tag during the download: asked=$asked opened early=$early ping=$ping ms cli=$cli ms ('$t') menu=$menu still downloading=$still; asked by: $(ClAsked $a0)"
  for ($k = 0; $k -lt ($Delay + 15) * 4 -and -not (& $opened); $k++) { Start-Sleep -Milliseconds 250 }
  $isOpen = (& $opened)
  CloseMenus
  Log "$tag after: opened=$isOpen attributes $(ClAttr $path); $([SlowCloud]::Last); log: $((@(PfLogAll | Where-Object { $_ -match 'launch|slow command' } | Select-Object -Last 3) | ForEach-Object { $_ -replace '^\S+\s+', '' }) -join ' || ')"
  Check "$tag the folder fence shows the file without downloading it" (-not $shown) "asked by: $shown"
  Check "$tag the file was online-only when it was opened" ($asked -and -not $early) "attributes before $attr; opened before the download ended=$early; asked by: $(ClAsked $a0)"
  Check "$tag while it downloads, a right-click on another fence opens its menu" ($still -and $menu) "menu=$menu; still downloading=$still"
  Check "$tag while it downloads, the command line gets its answer" ($cli -lt 2000 -and $t -eq 'Alpha') "answer after $cli ms: '$t'; another fence's window answered a message within $ping ms"
  Check "$tag the file opens when the download is done" $isOpen "$([SlowCloud]::Last)"
  if ($OwnIcon) {
    # Until it is on the disk the file shows the icon of its type; then its own.
    Start-Sleep -Milliseconds 1500
    $icon1 = IconCrop '云盘' 0 "$tag-icon-downloaded"
    $d = [Px]::Diff($icon0, $icon1, 0, 47, 0, 47)
    Check "$tag once downloaded, the file shows its own icon" ($d -gt 3) "the icon's pixels differ by $([math]::Round($d, 1)) on average from the online-only one"
  }
  Pf fence delete '云盘' | Out-Null
  Start-Sleep -Milliseconds 600
}

Case 'setup'
CloseWindows
Get-Process 'cl 云端程序' -ErrorAction SilentlyContinue | Stop-Process -Force
# A program of its own (a window titled "cl cloud program") and a shortcut to Notepad, as bytes.
$exe = "$PfRun\clprog.exe"
Add-Type -OutputAssembly $exe -OutputType WindowsApplication -ReferencedAssemblies System.Windows.Forms -TypeDefinition 'using System; using System.Windows.Forms; public static class P { [STAThread] public static void Main() { var f = new Form(); f.Text = "cl cloud program"; f.Width = 320; f.Height = 140; Application.Run(f); } }'
$lnk = "$PfRun\cl.lnk"
$s = (New-Object -ComObject WScript.Shell).CreateShortcut($lnk); $s.TargetPath = "$env:WINDIR\System32\notepad.exe"; $s.Save()
$exeBytes = [IO.File]::ReadAllBytes($exe); $lnkBytes = [IO.File]::ReadAllBytes($lnk)
# The desktop is a cloud folder only during the DESK case; a job stopped there left it one.
[SlowCloud]::Stop($PfDesk) | Out-Null
$r = [SlowCloud]::Start($ClRoot, [int]$Delay * 1000)
$fExe = ClFile 'exe' 'cl 云端程序.exe' $exeBytes
$fLnk = ClFile 'lnk' 'cl 云端快捷方式.lnk' $lnkBytes
$fTxt = ClFile 'txt' 'cl 云端报告.txt' ([Text.Encoding]::ASCII.GetBytes(('a slow cloud file. ' * 300)))
Check 'the cloud folder is there with three online-only files' ($r -eq 'ok' -and (ClAttr $fExe) -eq '0x401620' -and (ClAttr $fLnk) -eq '0x401620' -and (ClAttr $fTxt) -eq '0x401620') "folder: $r; attributes: program $(ClAttr $fExe), shortcut $(ClAttr $fLnk), text file $(ClAttr $fTxt)"
if ($Part -match 'WHO') {
  Case 'WHO which way of asking for an icon downloads an online-only program or shortcut'
  $w1 = ClFile 'who' 'who 资源管理器.exe' $exeBytes; $w1l = ClFile 'who' 'who 资源管理器.lnk' $lnkBytes
  Start-Process explorer.exe -ArgumentList (Join-Path $ClRoot 'who')
  Start-Sleep -Seconds 8
  Shot 'WHO-explorer'
  Log "WHO File Explorer shows the folder for 8 s: downloads asked: $(ClAsked)"
  CloseWindows
  $n0 = @([SlowCloud]::Asked).Count
  foreach ($p in @(@('a', 'GetImage icon only, bigger ok', { param($f) [SlowCloud]::GetImage($f, 5) }), @('b', 'GetImage, bigger ok (thumbnail or icon)', { param($f) [SlowCloud]::GetImage($f, 1) }),
      @('c', 'GetImage icon only, in cache only', { param($f) [SlowCloud]::GetImage($f, 0x15) }), @('d', 'SHGetFileInfo icon', { param($f) [SlowCloud]::FileInfoIcon($f, 0x100) }),
      @('e', 'SHGetFileInfo icon by attributes', { param($f) [SlowCloud]::FileInfoIcon($f, 0x110) }),
      @('f', 'the file opened for reading and closed, nothing read', { param($f) $sw = [Diagnostics.Stopwatch]::StartNew(); $h = [IO.File]::Open($f, 'Open', 'Read', 'ReadWrite, Delete'); $h.Close(); "ok $($sw.ElapsedMilliseconds) ms" }),
      @('g', 'GetImage icon only at 256 px', { param($f) [SlowCloud]::GetImage256($f, 5) }),
      @('h', 'the link attribute asked (SFGAO_LINK)', { param($f) [SlowCloud]::IsLink($f) }))) {
    foreach ($kind in 'exe', 'lnk') {
      $f = ClFile "who-$($p[0])" "who $($p[0]).$kind" $(if ($kind -eq 'exe') { , $exeBytes } else { , $lnkBytes })
      $n = @([SlowCloud]::Asked).Count
      $res = & $p[2] $f
      Log "WHO $($p[1]), .$($kind): $res; download asked: $(@([SlowCloud]::Asked).Count -gt $n); attributes after $(ClAttr $f)"
    }
  }
}
if ($Part -match 'DESK') {
  # The desktop as a cloud folder with an online-only shortcut to a folder, before PecoFence
  # starts (the placeholder's arrival is not among the folder changes Windows reports).
  $target = "$PfRun\cl-target-folder"   # WScript.Shell takes no Chinese path
  New-Item -ItemType Directory -Force $target | Out-Null
  Set-Content -LiteralPath "$target\cl 里面.txt" -Value 'inside' -Encoding ASCII
  $dl = "$PfRun\cl-folder.lnk"
  $s = (New-Object -ComObject WScript.Shell).CreateShortcut($dl); $s.TargetPath = $target; $s.Save()
  $deskAsked = @([SlowCloud]::Asked).Count
  $rd = [SlowCloud]::Start($PfDesk, [int]$Delay * 1000)
  $ad = [SlowCloud]::Add($PfDesk, 'cl 云端文件夹.lnk', [IO.File]::ReadAllBytes($dl))
  $fDesk = Join-Path $PfDesk 'cl 云端文件夹.lnk'
}
$w0 = @([SlowCloud]::Asked).Count
PfStart -Lang 'zh-CN'
Start-Sleep -Seconds 3
ClearFences | Out-Null
# Both fences stand at the right edge, clear of the windows the files open.
$q = FreeRect 280 220 1300 80
Pf fence create --title Alpha --rect "$($q[0]),$($q[1]),280,220" | Out-Null
Start-Sleep -Seconds 2
$script:AlphaWnd = [IntPtr]::Zero
foreach ($h in [W]::Tops('PecoFence.Fence')) { if ([W]::Title($h) -match 'Alpha') { $script:AlphaWnd = $h } }
$w = (FenceGet 'Alpha').windowRect
$script:AlphaPt = @(($w.x + $w.w - 30), ($w.y + $w.h - 24))
Check 'fence Alpha is there' ($AlphaWnd -ne [IntPtr]::Zero) "window $AlphaWnd"

if ($Part -match 'EXE') {
  Case 'EXE a program opened from the folder fence while it is online-only'
  ClOpen 'EXE' $fExe { [bool](Get-Process 'cl 云端程序' -ErrorAction SilentlyContinue) }
  Get-Process 'cl 云端程序' -ErrorAction SilentlyContinue | Stop-Process -Force
}
if ($Part -match 'LNK') {
  Case 'LNK a shortcut opened from the folder fence while it is online-only'
  ClOpen 'LNK' $fLnk { (ClNotepad) -match 'Untitled|无标题' } -OwnIcon
  Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force
}
if ($Part -match 'TXT') {
  Case 'TXT a text file opened from the folder fence while it is online-only'
  ClOpen 'TXT' $fTxt { (ClNotepad) -match 'cl ' }
  Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force
}
if ($Part -match 'DESK') {
  Case 'DESK an online-only shortcut to a folder, in a fence that opens folders inside itself'
  # The desktop is a cloud folder for this case (made one in the setup, as a desktop kept in
  # OneDrive is) and stops being one at its end. The fence can read where the shortcut points
  # only after the download: the folder must then open inside the fence, as it does for a
  # shortcut on the disk.
  $a0 = $deskAsked; $d0 = [SlowCloud]::Done
  Pf item move $fDesk --to Alpha | Out-Null
  Pf fence set Alpha openFoldersInside true | Out-Null
  Start-Sleep -Milliseconds 1500
  $attr = ClAttr $fDesk
  # The other cases' downloads do not count: only this shortcut's.
  $shown = (@([SlowCloud]::Asked) | Select-Object -Skip $a0 | Where-Object { $_ -like 'cl 云端文件夹*' }) -join ' ; '
  $pt = CellPt 'Alpha' 0
  DoubleClick $pt[0] $pt[1]
  for ($k = 0; $k -lt ($Delay + 15) * 4 -and [SlowCloud]::Done -eq $d0; $k++) { Start-Sleep -Milliseconds 250 }
  Start-Sleep -Seconds 3
  $f = FenceGet 'Alpha'
  $ex = @(@((New-Object -ComObject Shell.Application).Windows()) | ForEach-Object { try { $_.Document.Folder.Self.Path } catch { '?' } })
  Shot 'DESK-after'
  Log "DESK desktop cloud folder: $rd, shortcut: $ad ($attr); asked: $(ClAsked $a0); Alpha openFoldersInside=$($f.openFoldersInside) openedFolder='$($f.openedFolder)'; Explorer windows: $($ex -join ' | '); log: $((@(PfLogAll | Where-Object { $_ -match 'launch' } | Select-Object -Last 3) | ForEach-Object { $_ -replace '^\S+\s+', '' }) -join ' || ')"
  Check 'DESK the shortcut on the desktop is online-only and showing it downloads nothing' ($rd -eq 'ok' -and $ad -eq 'ok' -and $attr -eq '0x401620' -and -not $shown -and $f.openFoldersInside) "desktop: $rd, shortcut: $ad, attributes $attr, asked before the double-click: $shown; openFoldersInside=$($f.openFoldersInside)"
  Check 'DESK once it is downloaded, its folder opens inside the fence' ("$($f.openedFolder)" -eq $target) "the fence shows '$($f.openedFolder)'; asked: $(ClAsked $a0)"
  Check 'DESK no File Explorer window opens for the folder' ($ex -notcontains $target) "Explorer windows: $($ex -join ' | ')"
  CloseWindows
  Pf fence set Alpha openFoldersInside false | Out-Null
  Remove-Item -LiteralPath $fDesk -Force -ErrorAction SilentlyContinue
  Log "DESK desktop cloud folder: $([SlowCloud]::Stop($PfDesk))"
}
Shot 'end'
Log "downloads asked while PecoFence ran: $(ClAsked $w0)"

Case 'cleanup'
PfQuit
Get-Process 'cl 云端程序', notepad -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep -Seconds 1
Log "cloud folder: $([SlowCloud]::Stop($ClRoot)); desktop: $([SlowCloud]::Stop($PfDesk))"
if ($fDesk) { Remove-Item -LiteralPath $fDesk -Force -ErrorAction SilentlyContinue }
