# The menu of an icon as a screen reader reads it: through UI Automation's own client (the COM
# interface of UIAutomationCore.dll, which Narrator uses; not .NET's older one).
# Both menu styles, --var Style=windows11 (the rows are drawn by PecoFence) or compact (Windows
# draws them). With --var Reader=1 Windows says that a screen reader runs (SPI_SETSCREENREADER,
# put back at the end), as NVDA and JAWS set it: the commands of the button row are then rows like
# all others, so that every entry's place is where it is drawn.
# Checked: the menu announces itself (a menu opened event, a Menu element); every row of the menu
# on screen is a MenuItem of the same name without its access letter's "&", with its shortcut
# apart; a grey row is disabled, a row with a submenu can be expanded, a ticked row is on; Down
# and Up move the focus from row to row, each move told by a focus event with that row's name;
# a submenu opens with Right and its rows read the same, 发送到 (filled as it opens) too; an entry
# invoked by the reader does its own work and no other's.
trap { PfTrap $_; continue }
if (-not $Style) { $Style = 'windows11' }

# The interop types of UIAutomationCore's type library, made here: Windows has no ready ones.
Add-Type @'
using System; using System.Reflection; using System.Reflection.Emit; using System.Runtime.InteropServices;
public class TlbSink : ITypeLibImporterNotifySink {
  public void ReportEvent(ImporterEventKind k, int c, string m) { }
  public Assembly ResolveRef(object t) { return null; }
  [DllImport("oleaut32.dll", CharSet = CharSet.Unicode, PreserveSig = false)] static extern void LoadTypeLibEx(string file, int kind, [MarshalAs(UnmanagedType.Interface)] out object lib);
  public static void Make(string dll, string name) {
    object lib; LoadTypeLibEx(dll, 2, out lib);
    var a = new TypeLibConverter().ConvertTypeLibToAssembly(lib, name + ".dll", 0, new TlbSink(), null, null, "UiaCom", null);
    a.Save(name + ".dll");
  }
}
'@
Push-Location C:\pf\run
[Environment]::CurrentDirectory = 'C:\pf\run'
[TlbSink]::Make("$env:WINDIR\System32\UIAutomationCore.dll", 'UiaCom')
Pop-Location
Add-Type -ReferencedAssemblies 'C:\pf\run\UiaCom.dll' @'
using System; using System.Collections.Generic; using System.Threading; using System.Runtime.InteropServices; using UiaCom;
public class Reader : IUIAutomationFocusChangedEventHandler, IUIAutomationEventHandler {
  [DllImport("user32.dll")] static extern bool SystemParametersInfoW(uint a, uint p, IntPtr v, uint f);
  [DllImport("user32.dll")] static extern bool SystemParametersInfoW(uint a, uint p, out int v, uint f);
  public static bool Flag() { int v; SystemParametersInfoW(0x46, 0, out v, 0); return v != 0; }
  public static void Flag(bool on) { SystemParametersInfoW(0x47, on ? 1u : 0u, IntPtr.Zero, 2); }
  static readonly List<string> said = new List<string>();
  static IUIAutomation uia; static readonly ManualResetEvent ready = new ManualResetEvent(false);
  // The events come to a thread of their own, as a screen reader takes them.
  public static void Listen() {
    var t = new Thread(delegate() {
      uia = new CUIAutomation8(); var r = new Reader();
      uia.AddFocusChangedEventHandler(null, r);
      uia.AddAutomationEventHandler(20003, uia.GetRootElement(), TreeScope.TreeScope_Subtree, null, r);
      ready.Set(); Thread.Sleep(Timeout.Infinite);
    });
    t.SetApartmentState(ApartmentState.MTA); t.IsBackground = true; t.Start(); ready.WaitOne(15000);
  }
  public void HandleFocusChangedEvent(IUIAutomationElement e) { Say("focus", e); }
  public void HandleAutomationEvent(IUIAutomationElement e, int id) { Say("opened", e); }
  static void Say(string what, IUIAutomationElement e) { string s; try { s = what + "|" + e.CurrentControlType + "|" + e.CurrentName; } catch (Exception x) { s = what + "|gone|" + x.GetType().Name; } lock (said) said.Add(s); }
  public static string[] Said() { lock (said) { var a = said.ToArray(); said.Clear(); return a; } }
  static string One(IUIAutomationElement e) {
    var r = e.CurrentBoundingRectangle; string expand = "", on = "";
    try { var p = e.GetCurrentPattern(10005) as IUIAutomationExpandCollapsePattern; if (p != null) expand = p.CurrentExpandCollapseState.ToString().Replace("ExpandCollapseState_", ""); } catch { }
    try { var p = e.GetCurrentPattern(10015) as IUIAutomationTogglePattern; if (p != null) on = p.CurrentToggleState.ToString().Replace("ToggleState_", ""); } catch { }
    try { var p = e.GetCurrentPattern(10018) as IUIAutomationLegacyIAccessiblePattern; if (p != null && (p.CurrentState & 0x10) != 0) on = "On"; } catch { }
    return e.CurrentControlType + "\t" + e.CurrentName + "\t" + e.CurrentAcceleratorKey + "\t" + e.CurrentAccessKey + "\t" + (e.CurrentIsEnabled != 0) + "\t" + expand + "\t" + on + "\t" + r.left + "," + r.top + "," + r.right + "," + r.bottom;
  }
  public static string Menu(IntPtr h) { return One(uia.ElementFromHandle(h)); }
  public static string[] Items(IntPtr h) {
    var all = uia.ElementFromHandle(h).FindAll(TreeScope.TreeScope_Children, uia.CreateTrueCondition()); var list = new List<string>();
    for (int i = 0; i < all.Length; i++) list.Add(One(all.GetElement(i)));
    return list.ToArray();
  }
  public static string Invoke(IntPtr h, string name) {
    var all = uia.ElementFromHandle(h).FindAll(TreeScope.TreeScope_Children, uia.CreateTrueCondition());
    for (int i = 0; i < all.Length; i++) { var e = all.GetElement(i); if (e.CurrentName != name) continue;
      var p = e.GetCurrentPattern(10000) as IUIAutomationInvokePattern; if (p == null) return "no invoke pattern"; p.Invoke(); return "invoked"; }
    return "no entry";
  }
}
'@
$readerWas = [Reader]::Flag()
[Reader]::Flag([bool]$Reader)
$TypeMenu = 50009; $TypeItem = 50011
function Spoken($text) { return ((($text -split ' ~ ')[0] -replace '\(&?\w\)', '').Trim()) }
function Heard() { Start-Sleep -Milliseconds 350; return @([Reader]::Said()) }
# The rows of an open menu against what the reader finds.
function ReadMenu($what, $h) {
  $rows = @([W]::MenuItems($h) -split ([string][char]10) | Where-Object { $_ } | ForEach-Object { $p = $_ -split ([string][char]9); [pscustomobject]@{ text = $p[1]; state = [int64]$p[2] } })
  $read = @([Reader]::Items($h) | ForEach-Object { $p = $_ -split ([string][char]9); [pscustomobject]@{ type = [int]$p[0]; name = $p[1]; keys = $p[2]; letter = $p[3]; on = $p[4]; expand = $p[5]; tick = $p[6]; at = $p[7] } })
  foreach ($r in $read) { Log "  reads: $($r.type) '$($r.name)' keys '$($r.keys)' letter '$($r.letter)' enabled $($r.on) $($r.expand) $($r.tick) at $($r.at)" }
  $menu = ([Reader]::Menu($h)) -split ([string][char]9)
  Check "$what is a menu" ([int]$menu[0] -eq $TypeMenu) "type $($menu[0]) '$($menu[1])'"
  $want = @($rows | Where-Object { $_.text } | ForEach-Object { Spoken ($_.text -replace '&', '') })
  $got = @($read | Where-Object { $_.type -eq $TypeItem } | ForEach-Object { Spoken ($_.name -replace '&', '') })
  Check "$what reads every row by its name" (($want.Count -gt 0) -and (($want -join '|') -eq ($got -join '|'))) "menu: $($want -join '|') ;; read: $($got -join '|')"
  $grey = @($rows | Where-Object { $_.text -and ($_.state -band 3) } | ForEach-Object { Spoken ($_.text -replace '&', '') })
  $off = @($read | Where-Object { $_.type -eq $TypeItem -and $_.on -ne 'True' } | ForEach-Object { Spoken ($_.name -replace '&', '') })
  Check "$what reads its grey rows as disabled" (($grey -join '|') -eq ($off -join '|')) "grey: $($grey -join '|') ;; disabled: $($off -join '|')"
  $ticked = @($rows | Where-Object { $_.text -and ($_.state -band 8) } | ForEach-Object { Spoken ($_.text -replace '&', '') })
  $ison = @($read | Where-Object { $_.type -eq $TypeItem -and $_.tick -eq 'On' } | ForEach-Object { Spoken ($_.name -replace '&', '') })
  Check "$what reads its ticked rows as on" (($ticked -join '|') -eq ($ison -join '|')) "ticked: $($ticked -join '|') ;; on: $($ison -join '|')"
  return $read
}
function NewMenu($open) { for ($i = 0; $i -lt 40; $i++) { $m = @([W]::Tops('#32768') | Where-Object { $open -notcontains $_ }) | Select-Object -First 1; if ($m) { return $m }; Start-Sleep -Milliseconds 100 }; return [IntPtr]::Zero }

Case 'setup'
foreach ($n in 'report.docx', 'photo.png') { Set-Content -LiteralPath (Join-Path $PfDesk $n) 'x' }
New-Item -ItemType Directory -Force (Join-Path $PfDesk 'project') | Out-Null
PfStart
Pf settings set featureTips false | Out-Null
Pf settings set menuStyle $Style | Out-Null
ClearFences | Out-Null
Pf fence create --title RD --rect '300,120,460,300' | Out-Null
Start-Sleep -Seconds 1
Pf item move @('report.docx', 'photo.png', 'project' | ForEach-Object { Join-Path $PfDesk $_ }) --to RD | Out-Null
$null = PfWaitLog 'shell menu prewarmed|shell menu prewarm failed|shell menu not prewarmed' 60
Start-Sleep -Seconds 1
# The name its icon shows: "report", or "report.docx" where Windows has no program for it (Windows 10 has WordPad).
$Doc = "$((@(PfJson item list --fence RD) | Where-Object { $_.fileName -eq 'report.docx' } | Select-Object -First 1).name)"
[Reader]::Listen()
Log "style $Style, a screen reader says it runs: $([Reader]::Flag())"
$look = PfLogAll | Where-Object { $_ -match 'popup menu look' } | Select-Object -Last 1

Case 'the menu, opened with the keyboard'
$p = ItemPt RD $Doc
[G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 500
$null = Heard
[G]::KeyDown(0x10); [G]::Press(0x79); [G]::KeyUp(0x10)
$m = MenuWin 10; Start-Sleep -Milliseconds 800
$heard = Heard
Check 'the menu announces itself' (@($heard | Where-Object { $_ -match "^opened\|$TypeMenu\|" }).Count -ge 1) ($heard -join ' ;; ')
$read = ReadMenu 'the menu of a file' $m
Shot "menu-$Style"
$names = @($read | Where-Object { $_.type -eq $TypeItem -and $_.on -eq 'True' } | ForEach-Object { $_.name })
# The first Down goes to 打开 in both styles; the buttons of the Windows 11 look stand before it.
$start = [array]::IndexOf(@($names | ForEach-Object { Spoken $_ }), 'Open')
Check 'the menu has the row Open' ($start -ge 0) ($names -join '|')
$told = @(); $wanted = @()
for ($i = 0; $i -lt $names.Count; $i++) {
  [G]::Press(0x28)
  $wanted += Spoken $names[($start + $i) % $names.Count]
  $told += (@(Heard | Where-Object { $_ -match "^focus\|$TypeItem\|" }) | Select-Object -Last 1) -replace '^focus\|\d+\|', '' | ForEach-Object { Spoken $_ }
}
Check 'Down moves the focus from row to row, each told by its name' (($wanted -join '|') -eq ($told -join '|')) "wanted $($wanted -join '|') ;; told $($told -join '|')"
[G]::Press(0x26); $back = @(Heard | Where-Object { $_ -match "^focus\|$TypeItem\|" }) | Select-Object -Last 1
Check 'Up moves it back' ((Spoken ($back -replace '^focus\|\d+\|', '')) -eq $wanted[$wanted.Count - 2]) "$back, wanted $($wanted[$wanted.Count - 2])"

Case 'submenus'
$p = ItemPt RD $Doc; [G]::RClick($p[0], $p[1]); $m = MenuWin 8; Start-Sleep -Milliseconds 800
foreach ($sub in 'Move to fence', 'Send to') {
  $row = @(MenuRows $m | Where-Object { (Spoken $_.text) -like "$sub*" }) | Select-Object -First 1
  if (-not $row) { Check "the menu has $sub" $false (MenuTexts $m); continue }
  $entry = @($read | Where-Object { (Spoken $_.name) -like "$sub*" }) | Select-Object -First 1
  Check "$sub reads as a row that opens" ($entry.expand -eq 'Collapsed') "$($entry.expand)"
  for ($i = 0; $i -lt 40; $i++) { $now = @(MenuRows $m | Where-Object { $_.state -band 0x80 }) | Select-Object -First 1; if ($now -and $now.i -eq $row.i) { break }; [G]::Press(0x28); Start-Sleep -Milliseconds 60 }
  $null = Heard
  [G]::Press(0x27)
  $s = NewMenu @($m); Start-Sleep -Milliseconds 1200
  $heard = Heard
  Check "$sub announces its menu" (@($heard | Where-Object { $_ -match "^opened\|$TypeMenu\|" }).Count -ge 1) ($heard -join ' ;; ')
  Check "$sub gives the focus to its first row" (@($heard | Where-Object { $_ -match "^focus\|$TypeItem\|" }).Count -ge 1) ($heard -join ' ;; ')
  $null = ReadMenu $sub $s
  Shot "sub-$($sub -replace '\W', '')-$Style"
  [G]::Press(0x25); Start-Sleep -Milliseconds 400
}
CloseMenus

Case 'ticked and grey rows'
Pf fence set RD sort name | Out-Null
$f = FenceGet RD
[G]::RClick([int]($f.windowRect.x + $f.windowRect.w - 60), [int]($f.windowRect.y + $f.windowRect.h - 40))
$m = MenuWin 8; Start-Sleep -Milliseconds 600
$null = ReadMenu "the fence's menu" $m
$sortRow = @(MenuRows $m | Where-Object { $_.text -match '^Sort' }) | Select-Object -First 1
[G]::Click([int](($sortRow.L + $sortRow.R) / 2), [int](($sortRow.T + $sortRow.B) / 2))
$s = NewMenu @($m); Start-Sleep -Milliseconds 600
$null = ReadMenu 'Sort by' $s
CloseMenus

Case 'an entry invoked by the reader does its own work'
[Windows.Forms.Clipboard]::Clear()
foreach ($want in @(@('Copy', 5), @('Cut', 2))) {
  $p = ItemPt RD $Doc
  [G]::RClick($p[0], $p[1]); $m = MenuWin 8; Start-Sleep -Milliseconds 700
  $name = @([Reader]::Items($m) | ForEach-Object { ($_ -split ([string][char]9))[1] } | Where-Object { (Spoken $_) -eq $want[0] }) | Select-Object -First 1
  $done = [Reader]::Invoke($m, $name); Start-Sleep -Milliseconds 900
  $files = @(ClipFiles); $effect = ClipEffect
  Check "$($want[0]) invoked" ($files.Count -eq 1 -and "$($files[0])" -like '*report.docx' -and $effect -eq $want[1]) "$done; clipboard: $($files -join ', ') effect $effect, wanted $($want[1])"
  CloseMenus
}
# The pointer rests on another entry meanwhile: the invoked one is meant (with the buttons its click lands on the one in the middle, 重命名).
foreach ($rest in 'Rename', 'Delete') { foreach ($want in @(@('Copy', 5), @('Cut', 2))) {
  $p = ItemPt RD $Doc; [Windows.Forms.Clipboard]::Clear()
  [G]::RClick($p[0], $p[1]); $m = MenuWin 8; Start-Sleep -Milliseconds 700
  $q = MenuPoint $m "^$rest"; [G]::MoveTo($q[0], $q[1]); Start-Sleep -Milliseconds 400
  $name = @([Reader]::Items($m) | ForEach-Object { ($_ -split ([string][char]9))[1] } | Where-Object { (Spoken $_) -eq $want[0] }) | Select-Object -First 1
  $done = [Reader]::Invoke($m, $name); Start-Sleep -Milliseconds 900
  Check "$($want[0]) invoked with the pointer at rest on $rest" ((ClipEffect) -eq $want[1] -and (WaitWin 'PecoFence.Rename' 1) -eq [IntPtr]::Zero) "$done; effect $(ClipEffect), wanted $($want[1])"
  CloseMenus; [G]::Press(0x1B); Start-Sleep -Milliseconds 300
} }
# The name it shows: "photo", or "photo.png" where Windows has no program for pictures.
$p = ItemPt RD "$((@(PfJson item list --fence RD) | Where-Object { $_.fileName -eq 'photo.png' } | Select-Object -First 1).name)"
[G]::RClick($p[0], $p[1]); $m = MenuWin 8; Start-Sleep -Milliseconds 700
$name = @([Reader]::Items($m) | ForEach-Object { ($_ -split ([string][char]9))[1] } | Where-Object { (Spoken $_) -eq 'Delete' }) | Select-Object -First 1
$done = [Reader]::Invoke($m, $name)
$gone = $false; for ($i = 0; $i -lt 40 -and -not $gone; $i++) { Start-Sleep -Milliseconds 150; $gone = -not (Test-Path (Join-Path $PfDesk 'photo.png')) }
Check 'Delete invoked' ($gone -and (Test-Path (Join-Path $PfDesk 'report.docx')) -and (Test-Path (Join-Path $PfDesk 'project'))) "$done; photo.png gone: $gone"
CloseMenus
[Reader]::Flag($readerWas)
