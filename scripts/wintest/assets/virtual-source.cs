// A drag source and clipboard source of files that are on no disk, for tests/shell-drop.ps1: the
// names in FileGroupDescriptorW, each file's bytes as a stream that the taker asks for
// (FileContents), as a mail program or a browser offers them. The bytes are a pattern, so the
// steps can tell a whole file by its size and SHA-256 (the log has both).
//   pf_virtual_source.exe <log file> <x> <y> [--files N] [--size BYTES] [--delay MS] [--filter] [--clipboard] [--name TEXT]
//     --delay   every stream waits that long before its first bytes
//     --filter  a message filter that turns away calls from another program while this
//               program waits inside a call of its own (as an Office program does when busy)
//     --clipboard  the data goes onto the clipboard at the start (OleSetClipboard)
// The window is 220 x 120 at x, y; a drag starts when the left button goes down on it.
using System; using System.IO; using System.Collections.Generic; using System.Runtime.InteropServices; using System.Runtime.InteropServices.ComTypes;
using System.Windows.Forms; using System.Drawing; using System.Threading; using System.Text; using System.Security.Cryptography;
using IComData = System.Runtime.InteropServices.ComTypes.IDataObject;

// StandardOleMarshalObject: calls from other programs come in on the thread that made the
// object, through its message filter, as with a program written without .NET.
public class Pattern : StandardOleMarshalObject, IStream {
  readonly long size; long pos; readonly int delay; bool waited; readonly int index;
  public Pattern(long size, int delay, int index) { this.size = size; this.delay = delay; this.index = index; }
  public static byte At(long i, int index) { return (byte)((i * 31 + 7 + index) & 0xFF); }
  public void Read(byte[] pv, int cb, IntPtr pcbRead) {
    if (!waited) { waited = true; if (delay > 0) { Src.Log("stream " + index + ": first read waits " + delay + " ms"); Thread.Sleep(delay); } }
    int n = (int)Math.Min(cb, size - pos);
    for (int i = 0; i < n; i++) pv[i] = At(pos + i, index);
    pos += n;
    if (pcbRead != IntPtr.Zero) Marshal.WriteInt32(pcbRead, n);
    if (pos == size && n > 0) Src.Log("stream " + index + ": read to its end (" + size + " bytes)");
  }
  public void Seek(long dlibMove, int dwOrigin, IntPtr plibNewPosition) {
    pos = dwOrigin == 0 ? dlibMove : dwOrigin == 1 ? pos + dlibMove : size + dlibMove;
    if (plibNewPosition != IntPtr.Zero) Marshal.WriteInt64(plibNewPosition, pos);
  }
  public void Stat(out System.Runtime.InteropServices.ComTypes.STATSTG stat, int flags) {
    stat = new System.Runtime.InteropServices.ComTypes.STATSTG(); stat.type = 2; stat.cbSize = size;
  }
  public void Clone(out IStream s) { s = new Pattern(size, 0, index); }
  public void Write(byte[] pv, int cb, IntPtr w) { throw new NotImplementedException(); }
  public void SetSize(long s) { throw new NotImplementedException(); }
  public void CopyTo(IStream to, long cb, IntPtr r, IntPtr w) { throw new NotImplementedException(); }
  public void Commit(int f) { } public void Revert() { }
  public void LockRegion(long o, long cb, int t) { } public void UnlockRegion(long o, long cb, int t) { }
  public static string Hash(long size, int index) {
    using (var sha = SHA256.Create()) {
      var buf = new byte[1 << 20]; long done = 0;
      while (done < size) { int n = (int)Math.Min(buf.Length, size - done); for (int i = 0; i < n; i++) buf[i] = At(done + i, index); sha.TransformBlock(buf, 0, n, null, 0); done += n; }
      sha.TransformFinalBlock(buf, 0, 0);
      return BitConverter.ToString(sha.Hash).Replace("-", "").ToLowerInvariant();
    }
  }
}

[ComImport, Guid("00000016-0000-0000-C000-000000000046"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface IMessageFilter {
  [PreserveSig] int HandleInComingCall(int callType, IntPtr caller, int tick, IntPtr info);
  [PreserveSig] int RetryRejectedCall(IntPtr callee, int tick, int rejectType);
  [PreserveSig] int MessagePending(IntPtr callee, int tick, int pendingType);
}
public class Filter : IMessageFilter {
  readonly bool reject;
  public Filter(bool reject) { this.reject = reject; }
  public int HandleInComingCall(int callType, IntPtr caller, int tick, IntPtr info) {
    // 1 top level, 2 nested (the program this one called asks back), 4 top level while a call of this program is pending.
    bool away = reject && callType >= 4;
    Src.Log("message filter: incoming call type " + callType + (away ? " turned away (retry later)" : " taken"));
    return away ? 2 : 0;
  }
  public int RetryRejectedCall(IntPtr callee, int tick, int rejectType) { return -1; }
  public int MessagePending(IntPtr callee, int tick, int pendingType) { return 2; }
}

public class Data : StandardOleMarshalObject, IComData {
  readonly string[] names; readonly long size; readonly int delay;
  readonly Dictionary<string, byte[]> set = new Dictionary<string, byte[]>();
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int RegisterClipboardFormatW(string name);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClipboardFormatNameW(int f, StringBuilder sb, int max);
  [DllImport("kernel32.dll")] static extern IntPtr GlobalAlloc(int flags, IntPtr size);
  [DllImport("kernel32.dll")] static extern IntPtr GlobalLock(IntPtr h);
  [DllImport("kernel32.dll")] static extern bool GlobalUnlock(IntPtr h);
  [DllImport("kernel32.dll")] static extern IntPtr GlobalSize(IntPtr h);
  [DllImport("ole32.dll")] static extern void ReleaseStgMedium(ref STGMEDIUM m);
  static readonly short Fgd = (short)RegisterClipboardFormatW("FileGroupDescriptorW");
  static readonly short Contents = (short)RegisterClipboardFormatW("FileContents");
  static readonly short Preferred = (short)RegisterClipboardFormatW("Preferred DropEffect");
  public Data(string[] names, long size, int delay) { this.names = names; this.size = size; this.delay = delay; }
  static string Name(short f) { var sb = new StringBuilder(128); return GetClipboardFormatNameW(f & 0xFFFF, sb, 128) > 0 ? sb.ToString() : "#" + f; }
  static IntPtr Global(byte[] b) { IntPtr h = GlobalAlloc(2, (IntPtr)b.Length); IntPtr p = GlobalLock(h); Marshal.Copy(b, 0, p, b.Length); GlobalUnlock(h); return h; }
  byte[] Descriptor() {
    var b = new byte[4 + 592 * names.Length];
    BitConverter.GetBytes(names.Length).CopyTo(b, 0);
    for (int i = 0; i < names.Length; i++) {
      int o = 4 + 592 * i;
      BitConverter.GetBytes(0x80004040u).CopyTo(b, o);   // FD_UNICODE | FD_PROGRESSUI | FD_FILESIZE
      BitConverter.GetBytes((uint)(size >> 32)).CopyTo(b, o + 64);
      BitConverter.GetBytes((uint)(size & 0xFFFFFFFF)).CopyTo(b, o + 68);
      Encoding.Unicode.GetBytes(names[i]).CopyTo(b, o + 72);
    }
    return b;
  }
  public void GetData(ref FORMATETC f, out STGMEDIUM m) {
    m = new STGMEDIUM();
    string n = Name(f.cfFormat);
    if (f.cfFormat == Fgd && (f.tymed & TYMED.TYMED_HGLOBAL) != 0) { m.tymed = TYMED.TYMED_HGLOBAL; m.unionmember = Global(Descriptor()); Src.Log("GetData " + n + " on thread " + Thread.CurrentThread.ManagedThreadId); return; }
    if (f.cfFormat == Contents && (f.tymed & TYMED.TYMED_ISTREAM) != 0 && f.lindex >= 0 && f.lindex < names.Length) {
      m.tymed = TYMED.TYMED_ISTREAM; m.unionmember = Marshal.GetComInterfaceForObject(new Pattern(size, delay, f.lindex), typeof(IStream));
      Src.Log("GetData " + n + " index " + f.lindex + " as a stream"); return;
    }
    if (f.cfFormat == Preferred && (f.tymed & TYMED.TYMED_HGLOBAL) != 0) { m.tymed = TYMED.TYMED_HGLOBAL; m.unionmember = Global(BitConverter.GetBytes(1)); return; }
    byte[] kept;
    if (set.TryGetValue(n, out kept) && (f.tymed & TYMED.TYMED_HGLOBAL) != 0) { m.tymed = TYMED.TYMED_HGLOBAL; m.unionmember = Global(kept); return; }
    Marshal.ThrowExceptionForHR(unchecked((int)0x80040064));   // DV_E_FORMATETC
  }
  public int QueryGetData(ref FORMATETC f) {
    string n = Name(f.cfFormat);
    bool have = (f.cfFormat == Fgd && (f.tymed & TYMED.TYMED_HGLOBAL) != 0) || (f.cfFormat == Contents && (f.tymed & TYMED.TYMED_ISTREAM) != 0)
      || (f.cfFormat == Preferred && (f.tymed & TYMED.TYMED_HGLOBAL) != 0) || (set.ContainsKey(n) && (f.tymed & TYMED.TYMED_HGLOBAL) != 0);
    return have ? 0 : unchecked((int)0x80040064);
  }
  public void SetData(ref FORMATETC f, ref STGMEDIUM m, bool release) {
    string n = Name(f.cfFormat);
    if (m.tymed == TYMED.TYMED_HGLOBAL && m.unionmember != IntPtr.Zero) {
      int len = (int)GlobalSize(m.unionmember); var b = new byte[len]; IntPtr p = GlobalLock(m.unionmember); Marshal.Copy(p, b, 0, len); GlobalUnlock(m.unionmember);
      set[n] = b;
      if (n.Contains("DropEffect") || n == "Paste Succeeded") Src.Log("SetData " + n + " = " + (len >= 4 ? BitConverter.ToInt32(b, 0) : -1));
    }
    if (release) ReleaseStgMedium(ref m);
  }
  public IEnumFORMATETC EnumFormatEtc(DATADIR d) {
    var list = new List<FORMATETC>();
    list.Add(new FORMATETC { cfFormat = Fgd, dwAspect = DVASPECT.DVASPECT_CONTENT, lindex = -1, tymed = TYMED.TYMED_HGLOBAL });
    list.Add(new FORMATETC { cfFormat = Contents, dwAspect = DVASPECT.DVASPECT_CONTENT, lindex = -1, tymed = TYMED.TYMED_ISTREAM });
    list.Add(new FORMATETC { cfFormat = Preferred, dwAspect = DVASPECT.DVASPECT_CONTENT, lindex = -1, tymed = TYMED.TYMED_HGLOBAL });
    return new Formats(list.ToArray());
  }
  public void GetDataHere(ref FORMATETC f, ref STGMEDIUM m) { Marshal.ThrowExceptionForHR(unchecked((int)0x80004001)); }
  public int GetCanonicalFormatEtc(ref FORMATETC a, out FORMATETC b) { b = a; b.ptd = IntPtr.Zero; return 0x00040130; }
  public int DAdvise(ref FORMATETC f, ADVF a, IAdviseSink s, out int c) { c = 0; return unchecked((int)0x80040003); }
  public void DUnadvise(int c) { }
  public int EnumDAdvise(out IEnumSTATDATA e) { e = null; return unchecked((int)0x80040003); }
}
public class Formats : IEnumFORMATETC {
  readonly FORMATETC[] all; int at;
  public Formats(FORMATETC[] all) { this.all = all; }
  public int Next(int celt, FORMATETC[] rgelt, int[] fetched) {
    int n = 0; while (n < celt && at < all.Length) rgelt[n++] = all[at++];
    if (fetched != null && fetched.Length > 0) fetched[0] = n;
    return n == celt ? 0 : 1;
  }
  public int Skip(int celt) { at += celt; return at <= all.Length ? 0 : 1; }
  public int Reset() { at = 0; return 0; }
  public void Clone(out IEnumFORMATETC e) { var c = new Formats(all); c.at = at; e = c; }
}

public class Src : Form {
  static string LogPath; static readonly object Gate = new object();
  public static void Log(string s) { lock (Gate) { File.AppendAllText(LogPath, DateTime.Now.ToString("HH:mm:ss.fff") + " " + s + "\r\n"); } }
  [DllImport("ole32.dll")] static extern int CoRegisterMessageFilter(IMessageFilter f, out IMessageFilter old);
  [DllImport("ole32.dll")] static extern int OleSetClipboard(IComData d);
  [DllImport("ole32.dll")] static extern int OleFlushClipboard();
  readonly Data data;
  Src(Data data, int x, int y, string title) {
    this.data = data; Text = title; FormBorderStyle = FormBorderStyle.None; StartPosition = FormStartPosition.Manual; TopMost = true;
    Bounds = new Rectangle(x, y, 220, 120); BackColor = Color.DarkOrange; ShowInTaskbar = false;
    MouseDown += (s, e) => {
      if (e.Button != MouseButtons.Left && e.Button != MouseButtons.Right) return;
      Log("drag begins (" + e.Button + ")");
      var r = DoDragDrop(data, DragDropEffects.Copy | DragDropEffects.Move | DragDropEffects.Link);
      Log("drag ended: effect " + r);
    };
    // The effect the target answers while the pointer moves over it, each time it changes.
    var shown = (DragDropEffects)(-1);
    MouseDown += (s, e) => { shown = (DragDropEffects)(-1); };
    GiveFeedback += (s, e) => { if (e.Effect != shown) { shown = e.Effect; Log("feedback: " + e.Effect); } };
  }
  [STAThread] public static int Main(string[] a) {
    LogPath = a[0]; int x = int.Parse(a[1]), y = int.Parse(a[2]);
    Application.OleRequired();
    int files = 1, delay = 0; long size = 1000; bool filter = false, clip = false; string name = "e4 virtual";
    for (int i = 3; i < a.Length; i++) {
      if (a[i] == "--files") files = int.Parse(a[++i]); else if (a[i] == "--size") size = long.Parse(a[++i]); else if (a[i] == "--delay") delay = int.Parse(a[++i]);
      else if (a[i] == "--filter") filter = true; else if (a[i] == "--clipboard") clip = true; else if (a[i] == "--name") name = a[++i];
    }
    var names = new string[files];
    for (int i = 0; i < files; i++) { names[i] = name + " " + i + ".bin"; Log("file " + names[i] + " size " + size + " sha256 " + Pattern.Hash(size, i)); }
    var data = new Data(names, size, delay);
    { IMessageFilter old; int hr = CoRegisterMessageFilter(new Filter(filter), out old); Log("message filter registered (turns calls away: " + filter + "): 0x" + hr.ToString("X8")); }
    if (clip) { int hr = OleSetClipboard(data); Log("on the clipboard: 0x" + hr.ToString("X8")); }
    Log("ready on thread " + Thread.CurrentThread.ManagedThreadId);
    Log("ready");
    Application.Run(new Src(data, x, y, "pf virtual source"));
    return 0;
  }
}
