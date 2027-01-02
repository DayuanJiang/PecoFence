# A file manager's plugin (permissions.fileManager, #361) from a local folder: 设置 › 小工具 › 加载本地插件…
#   L  the question says what it asks which program, with the text itself, and offers to turn 对话框跳转 on;
#      after it there is no new fence, 小工具 stays off, 对话框跳转 is on and knows the file manager
#   J  a jump: the plugin's log has the answer, what console said and the folder
#   F  a fence that is given this plugin says that it has nothing to show
#   P  a saved plugin.json with another question stops it until it is loaded again
#   X  移除: 对话框跳转 forgets it, the folder stays
# Debug build (CDP on the settings page), Chinese interface.
#   run.sh --bin target/wintest-bin-debug tests/dialog-jump-plugin-install.ps1
trap { PfTrap $_; continue }
$Kit = 'C:\pf\kit\assets'
$Src = 'C:\pf\run\fm\my-manager'; $Target = 'C:\pf\run\demo\资料 A'
function PickIn($dlg, $path) {
  [G]::SetForegroundWindow($dlg) | Out-Null; Start-Sleep -Milliseconds 300
  Chord 0x11 0x41; Start-Sleep -Milliseconds 80
  [G]::Type($path); Start-Sleep -Milliseconds 200
  [G]::Press(0x0D); Start-Sleep -Milliseconds 1200
  $b = @(([W]::Buttons($dlg) -split "`n") | Where-Object { $_ -match "`tSelect Folder`t" }) | Select-Object -First 1
  if ($b) { $r = ($b -split "`t")[3] -split ','; [G]::Click([int](([int]$r[0] + [int]$r[2]) / 2), [int](([int]$r[1] + [int]$r[3]) / 2)) }
  Start-Sleep -Milliseconds 800
}
function ToolsPage() { $script:Cdp = $null; $ok = PfSettings; PageClick 'nav a[data-page=tools]'; Start-Sleep -Seconds 2; Js "document.getElementById('plugins').scrollIntoView({ block: 'start' })" | Out-Null; return $ok }
function Local($id) { $c = Get-Content "$Config\config.json" -Raw -Encoding UTF8 | ConvertFrom-Json; if ($c.plugins -and $c.plugins.local) { return $c.plugins.local."$id" }; return $null }
function Back() { return Js "(() => { const g = (i) => document.getElementById(i); if (g('plBack').hidden) return null; return { title: g('plTitle').textContent, by: g('plBy').textContent, does: g('plDoesBox').hidden ? [] : [...document.querySelectorAll('#plDoes li')].map(l => l.textContent) }; })()" }
function WaitBack($sec = 12) { for ($i = 0; $i -lt $sec * 3; $i++) { $b = Back; if ($b) { return $b }; Start-Sleep -Milliseconds 330 }; return $null }
# Clicks the question's button once its place holds. On a box with Windows' animations on the question rose
# 24 px while it faded in (the page's fault, put right with these steps' second change: it fades in place
# now), and a click at the place read at its first frame missed the button: case X on one box of a whole
# run, twice, 24 px under it, and the question stayed. The wait stays as the kit's way to a settled place.
function ClickOk() {
  $at = $null
  for ($i = 0; $i -lt 20; $i++) {
    $r = PageRect '#plOk'
    if ($r -and $at -and $r.cx -eq $at.cx -and $r.cy -eq $at.cy) { break }
    $at = $r; Start-Sleep -Milliseconds 200
  }
  PageClick '#plOk'
}
function ToastText($sec = 6) { for ($i = 0; $i -lt $sec * 4; $i++) { $t = PageToast; if ($t.on) { return "$($t.text)" }; Start-Sleep -Milliseconds 250 }; return '' }
function LoadFolder([string]$path) {
  PageClick '#plFolder'
  $dlg = WaitWin '#32770' 8
  if ($dlg -eq [IntPtr]::Zero) { return $false }
  PickIn $dlg $path
  return (WaitGoneWin '#32770' 5)
}
function Row([string]$id) { return Js "(() => { const r = document.querySelector('.pl-row[data-plugin=""$id""]'); return r ? { text: r.textContent, where: r.parentElement.id } : null; })()" }

function Count() { $l = @(PfLogAll | Where-Object { $_ -match 'the file managers of plugins' } | Sort-Object) | Select-Object -Last 1; if ("$l" -match 'count=(\d+)') { return [int]$Matches[1] }; return -1 }
function WaitCount($n, $sec = 6) { for ($i = 0; $i -lt $sec * 5; $i++) { if ((Count) -eq $n) { return $true }; Start-Sleep -Milliseconds 200 }; return $false }
function OnPage($sel) { return [bool](Js "(() => { const e = document.querySelector('$sel'); return !!e && e.getClientRects().length > 0; })()") }
function SetIn([string]$file, [string]$from, [string]$to) { [IO.File]::WriteAllText("$Src\$file", ([IO.File]::ReadAllText("$Src\$file").Replace($from, $to))) }
# A window of these steps' own that answers as Arke does (dialog-jump-managers.ps1 has the wrong answers).
Add-Type @'
using System; using System.Runtime.InteropServices; using System.Text; using System.Threading;
public static class FM {
  delegate IntPtr WndProc(IntPtr h, uint m, IntPtr w, IntPtr l);
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] struct WC { public uint style; public WndProc proc; public int a, b; public IntPtr inst, icon, cursor, brush; public string menu, name; }
  [StructLayout(LayoutKind.Sequential)] struct CDS { public IntPtr dw; public int cb; public IntPtr lp; }
  [StructLayout(LayoutKind.Sequential)] struct MSG { public IntPtr h; public uint m; public IntPtr w, l; public uint t; public int x, y; }
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern ushort RegisterClassW(ref WC c);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr CreateWindowExW(uint ex, string cls, string title, uint style, int x, int y, int w, int h, IntPtr p, IntPtr menu, IntPtr inst, IntPtr param);
  [DllImport("user32.dll")] static extern IntPtr DefWindowProcW(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] static extern int GetMessageW(out MSG m, IntPtr h, uint a, uint b);
  [DllImport("user32.dll")] static extern IntPtr DispatchMessageW(ref MSG m);
  [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr h, int n);
  [DllImport("user32.dll")] static extern IntPtr SendMessageW(IntPtr h, uint m, IntPtr w, ref CDS l);
  [DllImport("kernel32.dll", CharSet = CharSet.Unicode)] static extern IntPtr GetModuleHandleW(string n);
  public static string Folder = ""; public static IntPtr Win; static WndProc keep;
  static IntPtr Proc(IntPtr h, uint m, IntPtr w, IntPtr l) {
    if (m != 0x4A) return DefWindowProcW(h, m, w, l);
    var b = Encoding.UTF8.GetBytes("{\"v\":1,\"windows\":[{\"hwnd\":\"0x1\",\"active\":true,\"tabs\":[{\"active\":true,\"panes\":[{\"active\":true,\"location\":{\"kind\":\"folder\",\"path\":\"" + Folder.Replace("\\", "\\\\") + "\"}}]}]}]}");
    var pin = GCHandle.Alloc(b, GCHandleType.Pinned); var c = new CDS { dw = (IntPtr)0x454B5241, cb = b.Length, lp = pin.AddrOfPinnedObject() }; SendMessageW(w, 0x4A, h, ref c); pin.Free(); return (IntPtr)1;
  }
  public static void Open() {
    var t = new Thread(() => {
      keep = Proc; var wc = new WC { proc = keep, inst = GetModuleHandleW(null), name = "ArkeWindow", brush = (IntPtr)6 }; RegisterClassW(ref wc);
      Win = CreateWindowExW(0, "ArkeWindow", "a file manager", 0x10CF0000, 900, 40, 600, 300, IntPtr.Zero, IntPtr.Zero, wc.inst, IntPtr.Zero); ShowWindow(Win, 5);
      MSG m; while (GetMessageW(out m, IntPtr.Zero, 0, 0) > 0) DispatchMessageW(ref m);
    }); t.IsBackground = true; t.Start();
  }
}
'@

Case 'setup'
CloseWindows
if (-not $PfDebugBuild) { Check 'a debug build (CDP on the page)' $false $PfBin; return }
$Config = "$PfApp\config"; $LogFile = "$Config\local-plugin-logs\my-manager.log"
New-Item -ItemType Directory -Force $Src, $Target | Out-Null; Copy-Item "$Kit\file-managers\arke\*" $Src -Force
SetIn 'plugin.json' '"id": "arke"' '"id": "my-manager"'; SetIn 'plugin.json' '"en": "Arke"' '"en": "My manager"'
SetIn 'main.js' 'const state = JSON.parse(answer);' "const state = JSON.parse(answer);`n  console.log('read', state.windows.length);"
$env:PECOFENCE_WEBVIEW_ARGS = '--remote-debugging-port=9352'
PfStart -Lang zh-CN
Pf settings set tools.enabled false | Out-Null; Pf settings set tools.dialogJump false | Out-Null
ClearFences | Out-Null; $fences = @(PfJson fence list).Count

Case 'L load it from its folder'
$ok = ToolsPage; $picked = LoadFolder $Src; $b = WaitBack; Shot 'question'
$does = "$(@($b.does) -join ' / ')"
Check 'L the question says whom it asks what, with the text itself' ($ok -and $picked -and $b.title -eq '加载“My manager”？' -and $does -match '询问 arke\.exe, powershell\.exe 现在打开的是哪个文件夹' -and $does -match '发给它的原文：\{"v":1,"cmd":"state"') "$($b.title) / $does"
Check 'L it offers to turn 对话框跳转 on and says nothing of 小工具' ((OnPage '#plJump') -and (Js "document.getElementById('plJumpOn').checked") -and -not (OnPage '#plToolsOn')) ''
ClickOk; $there = WaitCount 1 10; Start-Sleep -Seconds 1; $row = Row 'my-manager'; Shot 'loaded'
Check 'L 对话框跳转 is on and knows it' ($there -and "$(Pf settings get tools.dialogJump)" -match 'true') "managers $(Count); $(Pf settings get tools.dialogJump)"
Check 'L no fence came, 小工具 stays off, the row says 已安装' (@(PfJson fence list).Count -eq $fences -and "$(Pf settings get tools.enabled)" -match 'false' -and $row.where -eq 'plLocalList' -and $row.text -match '已安装' -and $row.text -notmatch '添加到桌面') (ConvertTo-Json $row -Compress)

Case 'J a jump'
[L]::MoveWindow([G]::GetForegroundWindow(), 60, 420, 1000, 420, $true) | Out-Null
[FM]::Folder = $Target; [FM]::Open(); Start-Sleep -Seconds 1
Start-Process notepad.exe -WorkingDirectory C:\pf; Start-Sleep -Seconds 2; $np = [G]::FindWindowW('Notepad', [NullString]::Value); [L]::MoveWindow($np, 10, 40, 800, 700, $true) | Out-Null
TitleClick $np; Chord 0x11 0x4F; Start-Sleep -Seconds 3; $dlg = [G]::FindWindowW('#32770', 'Open'); $dr = Rect $dlg
$r = Rect ([FM]::Win); [G]::Click($r.L + 200, $r.T + 14); Start-Sleep -Milliseconds 800; [G]::Click($dr.L + 120, $dr.T + 14); $got = WaitAddr $dlg '资料 A'
Check 'J the dialog goes to the folder' ($got -like '*资料 A') "address=$got"
$log = if (Test-Path $LogFile) { [IO.File]::ReadAllText($LogFile) } else { '' }
Check 'J the plugin''s log has the answer, what console said and the folder' ($log -match 'answer after \d+ ms: \{"v":1' -and $log -match 'log read 1' -and $log -match 'folder: C:\\pf\\run\\demo\\资料 A') $log
[L]::PostMessageW($dlg, 0x111, [IntPtr]2, [IntPtr]0) | Out-Null; Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force

Case 'F a fence with this plugin'
Pf settings set tools.enabled true | Out-Null
$f = PfPluginFence 'With a manager' '1200,500,300,240' 'my-manager'; Start-Sleep -Seconds 2; $out = FenceOut $f; Shot 'fence'
Check 'F it says that there is nothing to show, and its main.js does not run there' ($out -match '这个插件没有内容可以显示' -and [IO.File]::ReadAllText($LogFile) -notmatch 'stopped by PecoFence') $out
Pf fence delete $f | Out-Null

Case 'P another question in plugin.json'
SetIn 'plugin.json' '\"selection\":false' '\"selection\":true'
Check 'P the plugin is stopped until it is loaded again' (WaitCount 0) "managers $(Count); $((([IO.File]::ReadAllText($LogFile)) -split "`n" | Select-Object -Last 3) -join ' ')"
$ok = ToolsPage; $picked = LoadFolder $Src; $b = WaitBack; $does = "$(@($b.does) -join ' / ')"
Check 'P loaded again, the question has the new text' ($does -match '"selection":true') $does
Check 'P 对话框跳转 is on already: no box for it' (-not (OnPage '#plJump')) ''
ClickOk; Check 'P and it is known again' (WaitCount 1 10) "managers $(Count)"

Case 'X remove it'
Js "(() => { const r = document.querySelector('.pl-row[data-plugin=""my-manager""]'); if (!document.querySelector('.pl-detail[data-plugin=""my-manager""]')) r.click(); r.scrollIntoView({ block: 'start' }); })()" | Out-Null; Start-Sleep -Seconds 1
Js "[...document.querySelectorAll('.pl-detail[data-plugin=""my-manager""] .actions button')].find(b => b.textContent === '移除').click()" | Out-Null; $b = WaitBack
Check 'X the question speaks of the dialogs, not of a fence' ($b.by -match '以后对话框不能再跳到' -and $b.by -notmatch '栅栏') $b.by
ClickOk; $gone = WaitCount 0
Check 'X 对话框跳转 forgets it, the folder stays' ($gone -and (Test-Path "$Src\main.js") -and -not (Row 'my-manager')) "managers $(Count)"
Case 'end'
CloseWindows
