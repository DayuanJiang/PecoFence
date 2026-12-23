# Windows' entries in an icon's menu get the folder the icon is in, as File Explorer's view gives
# its own folder (mail of 2026-12-01: 「Open in Directory Opus」 did nothing from a fence, with
# Directory Opus 12.12; that case could not be made here, this difference was found on the
# way). PecoFence handed Windows no folder with the chosen entry:
# - an entry whose command line has %W (the folder) ended in Windows' box 「This file does not
#   have an app associated with it」;
# - every program an entry started ran in PecoFence's own folder.
#   V  test entries of pf's own (HKCU\Software\Classes\Folder\shell\pfv*) on a folder in a
#      fence: %W and the working directory are the icon's folder (also for a script started
#      with Windows' own 使用 PowerShell 运行); %1 %L %V %I are as before; a
#      DDE entry (a ddeexec key, as old Directory Opus registers) reaches a test DDE server;
#      the kit's test extension gets the folder; Windows' own 复制, 创建快捷方式, 属性 and
#      发送到 still work (five checks fail on 0.5.4)
#   O  (--var Part=O, a box with Directory Opus installed; manual) 「Open in Directory Opus」
#      opens the folder in Directory Opus, as registered and in the DDE form of old versions
#   run.sh --extra target/wintest-shellext scripts/wintest/tests/icon-menu-verbs.ps1
if (-not $Part) { $Part = 'V' }
trap { PfTrap $_; continue }

Add-Type @'
using System; using System.Text; using System.Threading; using System.Collections.Generic; using System.Runtime.InteropServices;
public static class DdeSrv {
  delegate IntPtr Cb(uint type, uint fmt, IntPtr conv, IntPtr hsz1, IntPtr hsz2, IntPtr data, UIntPtr d1, UIntPtr d2);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern uint DdeInitializeW(ref uint inst, Cb cb, uint cmd, uint res);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr DdeCreateStringHandleW(uint inst, string s, int cp);
  [DllImport("user32.dll")] static extern IntPtr DdeNameService(uint inst, IntPtr h1, IntPtr h2, uint cmd);
  [DllImport("user32.dll")] static extern uint DdeGetData(IntPtr data, byte[] dst, uint max, uint off);
  [DllImport("user32.dll")] static extern int GetMessageW(out MSG m, IntPtr h, uint a, uint b);
  [DllImport("user32.dll")] static extern IntPtr DispatchMessageW(ref MSG m);
  [StructLayout(LayoutKind.Sequential)] struct MSG { public IntPtr h; public uint m; public IntPtr w; public IntPtr l; public uint t; public int x; public int y; }
  static Cb keep; static uint inst;
  public static List<string> Got = new List<string>();
  public static string State = "not started";
  static IntPtr OnDde(uint type, uint fmt, IntPtr conv, IntPtr hsz1, IntPtr hsz2, IntPtr data, UIntPtr d1, UIntPtr d2) {
    if (type == 0x1062) return (IntPtr)1;                       // XTYP_CONNECT
    if (type == 0x4050) {                                       // XTYP_EXECUTE
      uint n = DdeGetData(data, null, 0, 0); var b = new byte[n]; DdeGetData(data, b, n, 0);
      lock (Got) Got.Add(Encoding.Unicode.GetString(b).TrimEnd('\0')); return (IntPtr)0x8000;
    }
    return IntPtr.Zero;
  }
  // A DDE server for the service app (any topic), on a thread of its own with a message loop.
  public static void Start(string app) {
    var t = new Thread(() => {
      keep = OnDde; uint r = DdeInitializeW(ref inst, keep, 0, 0);
      IntPtr ok = DdeNameService(inst, DdeCreateStringHandleW(inst, app, 1200), IntPtr.Zero, 1);
      State = "init=" + r + " registered=" + (ok != IntPtr.Zero);
      MSG m; while (GetMessageW(out m, IntPtr.Zero, 0, 0) > 0) DispatchMessageW(ref m);
    });
    t.IsBackground = true; t.SetApartmentState(ApartmentState.STA); t.Start(); Thread.Sleep(500);
  }
  public static string Take() { lock (Got) { var s = string.Join(" || ", Got.ToArray()); Got.Clear(); return s; } }
}
'@

$Out = "$PfRun\verbs"
$Shell = 'HKCU:\Software\Classes\Folder\shell'
$ExtDir = "$PfRun\ext"
$ExtClsid = '{7C0F1E5A-51B6-4E0C-9C55-70F5C0F3A167}'
$ExtKey = 'HKCU:\Software\Classes\Directory\shellex\ContextMenuHandlers\PfFaultTest'
# A test entry for folders: its label and its command line.
function VerbAdd($name, $label, $command) {
  New-Item -Path "$Shell\$name\command" -Force | Out-Null
  Set-ItemProperty -Path "$Shell\$name" -Name '(default)' -Value $label
  Set-ItemProperty -Path "$Shell\$name\command" -Name '(default)' -Value $command
}
function VerbsRemove() {
  $hadShell = $script:HadShell
  Get-ChildItem -Path $Shell -ErrorAction SilentlyContinue | Where-Object { $_.PSChildName -like 'pfv*' } | ForEach-Object { Remove-Item -Path $_.PSPath -Recurse -Force }
  if ($hadShell -eq $false -and @(Get-ChildItem -Path $Shell -ErrorAction SilentlyContinue).Count -eq 0) { Remove-Item -Path 'HKCU:\Software\Classes\Folder' -Recurse -Force -ErrorAction SilentlyContinue }
  Remove-Item -Path $ExtKey -Force -ErrorAction SilentlyContinue
  Remove-Item -Path "HKCU:\Software\Classes\CLSID\$ExtClsid" -Recurse -Force -ErrorAction SilentlyContinue
  return @(Get-ChildItem -Path $Shell -ErrorAction SilentlyContinue | Where-Object { $_.PSChildName -like 'pfv*' }).Count + [int](Test-Path $ExtKey)
}
function Rows($h) { $rows = @(); foreach ($r in @(MenuRows $h)) { $rows += [pscustomobject]@{ text = ($r.text -replace '&', ''); popup = [bool]($r.state -band 0x10); L = $r.L; T = $r.T; R = $r.R; B = $r.B } }; return $rows }
function ClickRow($row) { [G]::Click([int](($row.L + $row.R) / 2), [int](($row.T + $row.B) / 2)) }
# Windows' own message box of PecoFence or of its shell helper, where Windows' entries run (an
# entry that failed), closed; its text.
function Box() {
  $box = @([W]::Tops('#32770') | Where-Object { [W]::ProcOf($_) -match '^pecofence(-shell)?$' }) | Select-Object -First 1
  if (-not $box) { return '' }
  $text = "$([L]::Text($box)): $([W]::Statics($box))"
  if (-not $script:BoxShot) { $script:BoxShot = $true; Shot 'V-box-of-a-failed-entry' | Out-Null }
  [L]::PostMessageW($box, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null; Start-Sleep -Milliseconds 500
  return $text
}
# Right-click on the folder icon and choose the entry whose label matches; true when it was there.
function Choose($regex, [switch]$Shift) {
  CloseMenus
  $p = ItemPt 'MV' $script:Icon
  if ($Shift) { [G]::KeyDown(0x10) }
  [G]::RClick($p[0], $p[1]); $script:Menu = MenuWin 8; Start-Sleep -Milliseconds 700
  if ($Shift) { [G]::KeyUp(0x10) }
  if ($script:Menu -eq [IntPtr]::Zero) { Log "Choose '$regex': no menu"; return $false }
  $row = @(Rows $script:Menu | Where-Object { $_.text -match $regex }) | Select-Object -First 1
  if (-not $row) { Log "Choose '$regex': no such entry among $((Rows $script:Menu | ForEach-Object { $_.text }) -join ' | ')"; CloseMenus; return $false }
  $script:Row = $row
  $q = MenuPoint $script:Menu $regex; [G]::Click($q[0], $q[1])
  return $true
}
# What an entry's command wrote into its file (it may take a moment), without the line end.
function Wrote($file, $sec = 5) {
  for ($i = 0; $i -lt $sec * 10; $i++) {
    if (Test-Path "$Out\$file") { Start-Sleep -Milliseconds 200; return ((Get-Content -LiteralPath "$Out\$file" -Raw) -replace '\s+$', '') }
    Start-Sleep -Milliseconds 100
  }
  return '(nothing written)'
}
function MvClean() { Get-ChildItem -LiteralPath $PfDesk -Force -ErrorAction SilentlyContinue | Where-Object { $_.Name -like 'mv *' } | Remove-Item -Recurse -Force -ErrorAction SilentlyContinue }
function MvStart() {
  PfStart
  Pf settings set featureTips false | Out-Null
  ClearFences | Out-Null
  Pf fence create --title MV --rect '300,150,400,220' | Out-Null
  Start-Sleep -Seconds 2
  Pf item move (Join-Path $PfDesk 'mv folder') --to MV | Out-Null
  $null = PfWaitLog 'shell menu prewarmed|shell menu prewarm failed|shell menu not prewarmed' 60
  Start-Sleep -Seconds 1
  $script:Icon = 'mv folder'
}

Case 'setup'
CloseWindows
MvClean
New-Item -ItemType Directory -Force (Join-Path $PfDesk 'mv folder') | Out-Null
Set-Content -LiteralPath (Join-Path $PfDesk 'mv folder\inside.txt') 'x' -Encoding ASCII
New-Item -ItemType Directory -Force $Out | Out-Null
$script:HadShell = Test-Path $Shell
$Folder = Join-Path $PfDesk 'mv folder'

if ($Part -match 'V') {
  $echo = 'cmd.exe /c echo'
  VerbAdd 'pfvw' 'PF verb W' "$echo %W> $Out\w.txt"
  VerbAdd 'pfvcd' 'PF verb cd' "cmd.exe /c cd> $Out\cd.txt"
  VerbAdd 'pfv1' 'PF verb 1' "$echo %1> $Out\1.txt"
  VerbAdd 'pfvl' 'PF verb L' "$echo %L> $Out\l.txt"
  VerbAdd 'pfvv' 'PF verb V' "$echo %V> $Out\v.txt"
  VerbAdd 'pfvi' 'PF verb I' "$echo %I> $Out\i.txt"
  VerbAdd 'pfvdde' 'PF verb DDE' "$echo no DDE answer %1> $Out\dde-fallback.txt"
  New-Item -Path "$Shell\pfvdde\ddeexec\application" -Force | Out-Null
  New-Item -Path "$Shell\pfvdde\ddeexec\topic" -Force | Out-Null
  Set-ItemProperty -Path "$Shell\pfvdde\ddeexec" -Name '(default)' -Value '[ViewFolder("%l", %I, %S)]'
  Set-ItemProperty -Path "$Shell\pfvdde\ddeexec\application" -Name '(default)' -Value 'PfVerbDde'
  Set-ItemProperty -Path "$Shell\pfvdde\ddeexec\topic" -Name '(default)' -Value 'AppProperties'
  [DdeSrv]::Start('PfVerbDde')
  Log "DDE server: $([DdeSrv]::State)"
  $dll = Test-Path "$PfExtra\pf_shellext_fault.dll"
  Check 'the test extension is on the box' $dll 'run.sh --extra target/wintest-shellext brings it'
  if ($dll) {
    New-Item -ItemType Directory -Force $ExtDir | Out-Null
    Copy-Item "$PfExtra\pf_shellext_fault.dll" $ExtDir -Force
    New-Item -Path "HKCU:\Software\Classes\CLSID\$ExtClsid\InprocServer32" -Force | Out-Null
    Set-ItemProperty -Path "HKCU:\Software\Classes\CLSID\$ExtClsid\InprocServer32" -Name '(default)' -Value "$ExtDir\pf_shellext_fault.dll"
    Set-ItemProperty -Path "HKCU:\Software\Classes\CLSID\$ExtClsid\InprocServer32" -Name 'ThreadingModel' -Value 'Apartment'
    New-Item -Path $ExtKey -Force | Out-Null; Set-ItemProperty -Path $ExtKey -Name '(default)' -Value $ExtClsid
    Set-Content "$ExtDir\invoke-info.txt" '1' -Encoding ASCII
  }
  # A script for Windows' own 使用 PowerShell 运行: it writes down the folder it runs in.
  Set-Content -LiteralPath (Join-Path $PfDesk 'mv where.ps1') -Encoding ASCII -Value @(
    '"This script runs in: $((Get-Location).Path)"',
    "(Get-Location).Path | Set-Content -LiteralPath '$Out\ps1.txt' -Encoding ASCII",
    'Start-Sleep -Seconds 5')
  MvStart
  Pf item move (Join-Path $PfDesk 'mv where.ps1') --to MV | Out-Null
  Pf fence set MV sort name | Out-Null
  Start-Sleep -Seconds 1
  $script:Ps1 = "$(@(PfJson item list --fence MV | Where-Object { $_.name -like 'mv where*' } | ForEach-Object { $_.name }) | Select-Object -First 1)"

  Case 'V the folder goes with the entry'
  $there = Choose '^PF verb W$'
  $w = Wrote 'w.txt' 4; $box = Box
  Check 'V an entry whose command line has %W gets the folder the icon is in' ($there -and $w -eq $PfDesk -and -not $box) "wrote: $w; wanted: $PfDesk; Windows' box: $(if ($box) { $box } else { 'none' })"
  $there = Choose '^PF verb cd$'
  $cd = Wrote 'cd.txt' 4; $box = Box
  Check "V a program an entry starts runs in the icon's folder" ($there -and $cd -eq $PfDesk) "working directory: $cd; wanted: $PfDesk; PecoFence's own folder: $PfApp"
  # An entry of Windows itself, on a real file.
  $script:Icon = $script:Ps1
  $there = Choose '^(Run with PowerShell|使用 PowerShell 运行)$'
  $ran = Wrote 'ps1.txt' 15
  if ($ran -ne '(nothing written)') { Start-Sleep -Milliseconds 600; Shot 'V-run-with-powershell' | Out-Null; Start-Sleep -Seconds 5 }
  Check "V Windows' 使用 PowerShell 运行 runs the script in the folder it is in" ($there -and $ran -eq $PfDesk) "the script ran in: $ran; wanted: $PfDesk; PecoFence's own folder: $PfApp"
  $script:Icon = 'mv folder'
  $same = @()
  foreach ($t in @(@('1', $Folder), @('L', $Folder), @('V', $Folder), @('I', '^:-?\d+:\d+$'))) {
    $null = Choose "^PF verb $($t[0])$"
    $got = Wrote "$($t[0].ToLower()).txt" 4; $null = Box
    $ok = if ($t[0] -eq 'I') { $got -match $t[1] } else { $got -eq $t[1] }
    $same += "%$($t[0]) $(if ($ok) { 'as it should be' } else { "WRONG: $got" })"
  }
  Check 'V %1, %L, %V and %I are filled as before' (@($same | Where-Object { $_ -match 'WRONG' }).Count -eq 0) ($same -join '; ')
  if ($dll) {
    Remove-Item "$ExtDir\calls.log" -ErrorAction SilentlyContinue
    $null = Choose '^PF fault test$'; Start-Sleep -Milliseconds 1200
    $info = "$(@(Get-Content "$ExtDir\calls.log" -ErrorAction SilentlyContinue | Where-Object { $_ -match 'InvokeInfo' }) | Select-Object -Last 1)" -replace '^.*InvokeInfo ', ''
    $dirOk = $info -match "directory=\[$([regex]::Escape($PfDesk))\]" -and $info -match "directoryW=\[$([regex]::Escape($PfDesk))\]"
    Check "V another program's menu extension gets the folder with the entry, as from Explorer" $dirOk $info
  }

  Case 'V a DDE entry'
  $null = [DdeSrv]::Take()
  $there = Choose '^PF verb DDE$'; Start-Sleep -Milliseconds 1500
  $got = [DdeSrv]::Take(); $box = Box
  Check 'V a DDE entry reaches its program with the folder' ($there -and $got -match '^\[ViewFolder\(' -and $got.Contains($Folder) -and -not (Test-Path "$Out\dde-fallback.txt")) "the DDE server got: $got; box: $(if ($box) { $box } else { 'none' })"

  Case 'V entries of Windows'
  $there = Choose '^(Copy|复制)( ~|$)'; Start-Sleep -Milliseconds 800
  $clip = @(ClipFiles)
  Check "V Windows' 复制 puts the folder on the clipboard" ($there -and $clip -contains $Folder) "clipboard: $($clip -join ', ')"
  $there = Choose '^(Create shortcut|创建快捷方式)$'
  $lnk = @()
  for ($i = 0; $i -lt 40 -and -not $lnk.Count; $i++) { Start-Sleep -Milliseconds 200; $lnk = @(Get-ChildItem -LiteralPath $PfDesk -Filter 'mv folder*.lnk' -ErrorAction SilentlyContinue) }
  Check "V Windows' 创建快捷方式 makes the shortcut" ($there -and $lnk.Count -eq 1) "made: $(($lnk | ForEach-Object { $_.Name }) -join ', ')"
  $there = Choose '^(Properties|属性)( ~|$)'
  $sheet = [IntPtr]::Zero
  for ($i = 0; $i -lt 50 -and $sheet -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 200; $sheet = @(ProcTops '#32770' 'pecofence-shell') | Select-Object -First 1; if (-not $sheet) { $sheet = [IntPtr]::Zero } }
  $title = if ($sheet -ne [IntPtr]::Zero) { [L]::Text($sheet) } else { '' }
  Check "V Windows' 属性 opens the folder's sheet" ($there -and $title -match 'mv folder') "window: '$title'"
  if ($sheet -ne [IntPtr]::Zero) { [L]::PostMessageW($sheet, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null; Start-Sleep -Milliseconds 800 }
  # 发送到 › 桌面快捷方式 runs from its submenu
  CloseMenus
  $p = ItemPt 'MV' $script:Icon
  [G]::RClick($p[0], $p[1]); $script:Menu = MenuWin 8; Start-Sleep -Milliseconds 700
  $send = @(Rows $script:Menu | Where-Object { $_.popup -and $_.text -match '^(Send to|发送到)' }) | Select-Object -First 1
  $made = $false; $picked = ''
  if ($send) {
    ClickRow $send
    $sub = [IntPtr]::Zero
    for ($i = 0; $i -lt 30 -and $sub -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 100; $sub = @([W]::Tops('#32768') | Where-Object { $_ -ne $script:Menu }) | Select-Object -First 1; if (-not $sub) { $sub = [IntPtr]::Zero } }
    Start-Sleep -Milliseconds 500
    $zip = @(Rows $sub | Where-Object { $_.text -match 'Compressed|压缩' }) | Select-Object -First 1
    if ($zip) { ClickRow $zip; $picked = $zip.text }
    for ($i = 0; $i -lt 50 -and -not $made; $i++) { Start-Sleep -Milliseconds 200; $made = [bool]@(Get-ChildItem -LiteralPath $PfDesk -Filter 'mv folder*.zip' -ErrorAction SilentlyContinue).Count }
  }
  Check "V 发送到 › 压缩(zipped)文件夹 makes the archive" ($send -and $made) "chosen: '$picked'; on the desktop: $(@(Get-ChildItem -LiteralPath $PfDesk -Filter 'mv *' | ForEach-Object { $_.Name }) -join ', ')"
  CloseMenus
  [G]::Press(0x1B); Start-Sleep -Milliseconds 500
  $errors = @(PfLogAll | Where-Object { $_ -match 'shell verb failed' } | ForEach-Object { $_ -replace '^\S+\s+', '' })
  Check 'V the log has no failed entry' ($errors.Count -eq 0) ($errors -join ' | ')
  PfQuit
  $left = VerbsRemove
  Check 'V the test entries are out of the registry again' ($left -eq 0) "left: $left"
}

if ($Part -match 'O') {
  Case 'O Open in Directory Opus'
  $opus = 'C:\Program Files\GPSoftware\Directory Opus'
  $k = "$Shell\openindopus"
  function Listers() { return @([W]::Tops('dopus.lister')) }
  function CloseListers() { foreach ($w in Listers) { [L]::PostMessageW($w, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null }; Start-Sleep -Milliseconds 900 }
  function OpusOn($on) {
    if ($on) { if (-not (Get-Process dopus -ErrorAction SilentlyContinue)) { Start-Process "$opus\dopus.exe"; Start-Sleep -Seconds 8 } }
    else { Get-Process dopus -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep -Seconds 2 }
    foreach ($w in @([W]::Tops('#32770') | Where-Object { [W]::ProcOf($_) -eq 'dopus' })) { [L]::PostMessageW($w, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null }
    CloseListers
  }
  $s = (New-Object -ComObject WScript.Shell).CreateShortcut((Join-Path $PfDesk 'mv link.lnk')); $s.TargetPath = $Folder; $s.Save()
  OpusOn $true
  # Directory Opus writes its entry for folders into a user's classes at its first start as
  # that user, once the window of that first start is closed (OpusOn closes it): on a box
  # where it was only installed, as Administrator, the entry comes now.
  for ($i = 0; $i -lt 30 -and -not (Test-Path "$k\command"); $i++) { Start-Sleep -Seconds 1; OpusOn $true }
  Check 'O Directory Opus is installed and has its entry for folders' ((Test-Path "$opus\dopusrt.exe") -and (Test-Path "$k\command")) "command: $((Get-ItemProperty -Path "$k\command" -ErrorAction SilentlyContinue).'(default)'); version $((Get-Item "$opus\dopus.exe" -ErrorAction SilentlyContinue).VersionInfo.FileVersion)"
  MvStart
  Pf item move (Join-Path $PfDesk 'mv link.lnk') --to MV | Out-Null
  Pf fence set MV sort name | Out-Null
  Start-Sleep -Seconds 1
  $old = (Get-ItemProperty -Path "$k\command").'(default)'
  foreach ($form in 'as registered', 'DDE') {
    if ($form -eq 'DDE') {
      # The form Directory Opus registered before 12.21.5.
      Set-ItemProperty -Path "$k\command" -Name '(default)' -Value ('"' + "$opus\dopusrt.exe" + '" /idlist,%I,%L')
      New-Item -Path "$k\ddeexec\application" -Force | Out-Null; New-Item -Path "$k\ddeexec\topic" -Force | Out-Null; New-Item -Path "$k\ddeexec\ifexec" -Force | Out-Null
      Set-ItemProperty -Path "$k\ddeexec" -Name '(default)' -Value '[ViewFolder("%l", %I, %S)]'
      Set-ItemProperty -Path "$k\ddeexec" -Name 'NoActivateHandler' -Value ''
      Set-ItemProperty -Path "$k\ddeexec\application" -Name '(default)' -Value 'DOpus'
      Set-ItemProperty -Path "$k\ddeexec\topic" -Name '(default)' -Value 'AppProperties'
      Set-ItemProperty -Path "$k\ddeexec\ifexec" -Name '(default)' -Value '[]'
    }
    foreach ($running in $true, $false) {
      OpusOn $running
      $seen = @()
      foreach ($icon in 'mv folder', 'mv link') {
        foreach ($shift in $false, $true) {
          $script:Icon = $icon
          $there = if ($shift) { Choose '^Open in Directory Opus$' -Shift } else { Choose '^Open in Directory Opus$' }
          $title = ''
          # A new lister is named 「Directory Opus」 for a moment, then after its folder.
          for ($i = 0; $i -lt 50 -and $title -notmatch 'mv folder'; $i++) { Start-Sleep -Milliseconds 200; $title = "$(@(Listers | ForEach-Object { [L]::Text($_) }) -join ' / ')" }
          $box = Box
          $seen += "$icon$(if ($shift) { ' with Shift' }): $(if (-not $there) { 'NO ENTRY' } elseif ($title -match 'mv folder') { 'opened' } else { "NOTHING ($title $box)" })"
          if ($form -eq 'as registered' -and $running -and $icon -eq 'mv folder' -and -not $shift) { Shot 'O-opened-in-directory-opus' | Out-Null }
          CloseListers
          if (-not $running) { Get-Process dopus -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep -Seconds 1 }
        }
      }
      Check "O $form, Directory Opus $(if ($running) { 'running' } else { 'not running' }): the entry opens the folder in Directory Opus" (@($seen | Where-Object { $_ -notmatch ': opened$' }).Count -eq 0) ($seen -join '; ')
    }
  }
  Remove-Item -Path "$k\ddeexec" -Recurse -Force -ErrorAction SilentlyContinue
  Set-ItemProperty -Path "$k\command" -Name '(default)' -Value $old
  Check "O Directory Opus's entry is as it was" ((Get-ItemProperty -Path "$k\command").'(default)' -eq $old -and -not (Test-Path "$k\ddeexec")) $old
  PfQuit
  OpusOn $true
}

Case 'cleanup'
Start-Sleep -Seconds 1
MvClean
Remove-Item -LiteralPath $Out -Recurse -Force -ErrorAction SilentlyContinue
Check 'the test files are gone' (@(Get-ChildItem -LiteralPath $PfDesk -Force | Where-Object { $_.Name -like 'mv *' }).Count -eq 0) ''
