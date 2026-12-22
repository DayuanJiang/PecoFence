// A drag source whose files are gone when the drop returns, for tests/fb394-temp-drag.ps1.
//   pf_temp_source.exe <log file> <mode> <folder of the test extension>
//     unpack  as 7-Zip: a file is written into a folder of its own under %TEMP%, dragged, and
//             the folder is deleted right after DoDragDrop
//     hook    as FileZilla and WinSCP: an empty folder under %TEMP% is dragged and deleted; the
//             copy hook (refuse.txt of the test extension) has written down where it was let go,
//             and the program writes its two files there, 1.5 s and 6 s later
// The window is 220 x 120 at 60, 560; a drag starts when a mouse button goes down on it.
using System; using System.IO; using System.Windows.Forms; using System.Drawing; using System.Threading;

public class Src : Form {
  static string log, mode, hook;
  static void Log(string s) { File.AppendAllText(log, DateTime.Now.ToString("HH:mm:ss.fff ") + s + "\r\n"); }
  [STAThread] static void Main(string[] a) { log = a[0]; mode = a[1]; hook = Path.Combine(a[2], "refuse.txt"); Application.Run(new Src()); }
  public Src() {
    Text = "temp source"; FormBorderStyle = FormBorderStyle.None; StartPosition = FormStartPosition.Manual;
    Bounds = new Rectangle(60, 560, 220, 120); BackColor = Color.SteelBlue; TopMost = true;
    Shown += delegate { Log("ready"); };
    MouseDown += delegate { Drag(); };
  }
  void Drag() {
    string dir = Path.Combine(Path.GetTempPath(), (mode == "hook" ? "pfz-temp-" : "pfE") + DateTime.Now.Ticks);
    Directory.CreateDirectory(dir);
    string item = dir;
    if (mode == "unpack") { item = Path.Combine(dir, "unpacked.txt"); File.WriteAllText(item, "unpacked"); }
    else File.WriteAllText(hook, "");
    var data = new DataObject(); data.SetFileDropList(new System.Collections.Specialized.StringCollection { item });
    DragDropEffects effect = DoDragDrop(data, mode == "hook" ? DragDropEffects.Copy : DragDropEffects.Copy | DragDropEffects.Move);
    string dest = mode == "hook" ? File.ReadAllText(hook) : "";
    Directory.Delete(dir, true);
    Log("drag ended: effect " + effect + ", destination '" + dest + "'");
    if (dest == "") return;
    dest = Path.GetDirectoryName(dest);
    new Thread(() => {
      Thread.Sleep(1500); File.WriteAllText(Path.Combine(dest, "download 1.txt"), "1");
      Thread.Sleep(4500); File.WriteAllText(Path.Combine(dest, "download 2.txt"), "2"); Log("downloaded");
    }) { IsBackground = true }.Start();
  }
}
