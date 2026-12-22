# The name shown under an icon, for every odd kind of desktop item and every way it arrives. Since the listing of the
# desktop moved off the UI thread, a new file's name comes with the folder's listing (the shell's enumeration) where
# a batch of one or two new files asked the shell for each path. The steps put the same set of items on the desktop
# (a) before a first start, (b) one at a time while PecoFence runs, (c) all at once, (d) by renames, and into a
# folder fence on the disk and on a share (\\localhost\pfnb when an Administrator made that share before the job),
# once with Explorer's "hide extensions" on and once off, and write for each item the name PecoFence shows
# (item list: name, which the fences draw) and the name Explorer shows (Shell.Application). names.tsv:
# hide, way, kind, file name, PecoFence's name, Explorer's name; run it on two builds and compare the files.
trap { PfTrap $_; continue }
$script:NsRows = New-Object Collections.Generic.List[string]
$script:NsOff = @()
$NsTab = [string][char]9
$NsLp = '\\?\' + $PfDesk + '\'
$NsAdv = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced'
$NsHdi = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\HideDesktopIcons\NewStartPanel'
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class NsShell {
  [DllImport("shell32.dll", CharSet=CharSet.Unicode)] public static extern void SHChangeNotify(int e, uint f, string a, IntPtr b);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr SendMessageTimeoutW(IntPtr h, uint m, IntPtr w, string l, uint f, uint t, out IntPtr r);
  public static void Told(string dir) { SHChangeNotify(0x1000, 5, dir, IntPtr.Zero); SHChangeNotify(0x08000000, 0, null, IntPtr.Zero); IntPtr r; SendMessageTimeoutW((IntPtr)0xffff, 0x1A, IntPtr.Zero, "ShellState", 2, 2000, out r); }
}
'@
function NsEsc([string]$s) {
  $b = New-Object Text.StringBuilder
  foreach ($c in $s.ToCharArray()) { if ([int]$c -lt 32 -or [int]$c -gt 126) { [void]$b.Append(('\u{0:x4}' -f [int]$c)) } else { [void]$b.Append($c) } }
  return '[' + $b.ToString() + ']'
}
# The set, for one prefix: kind, file name, what it is.
function NsSet([string]$p) {
  $emoji = [char]::ConvertFromUtf32(0x1F600); $han = [string][char]0x5409 + [char]::ConvertFromUtf32(0x20BB7)
  $rlm = [string][char]0x200F; $rlo = [string][char]0x202E
  return @(
    @{ k = 'ends in a dot'; n = "$p-dot."; t = 'file' }, @{ k = 'ends in three dots'; n = "$p-dots..."; t = 'file' },
    @{ k = 'ends in a space'; n = "$p-space "; t = 'file' }, @{ k = 'several dots'; n = "$p-a.b.c.txt"; t = 'file' },
    @{ k = 'two extensions'; n = "$p-pack.tar.gz"; t = 'file' }, @{ k = 'known extension'; n = "$p-doc.txt"; t = 'file' },
    @{ k = 'extension in capitals'; n = "$p-CAPS.TXT"; t = 'file' }, @{ k = 'unknown extension'; n = "$p-data.zzz9"; t = 'file' },
    @{ k = 'no extension'; n = "$p-noext"; t = 'file' }, @{ k = 'begins with a dot'; n = ".$p-lead"; t = 'file' },
    @{ k = 'two spaces and signs'; n = "$p-two  spaces & 100%.txt"; t = 'file' },
    @{ k = 'shortcut'; n = "$p-prog.lnk"; t = 'lnk' }, @{ k = 'shortcut with dots'; n = "$p-my.app.v2.lnk"; t = 'lnk' },
    @{ k = 'internet shortcut'; n = "$p-site.url"; t = 'url' }, @{ k = 'internet shortcut with dots'; n = "$p-example.com.url"; t = 'url' },
    @{ k = 'pif'; n = "$p-old.pif"; t = 'file' },
    @{ k = 'folder'; n = "$p-dir"; t = 'dir' }, @{ k = 'folder with a dot'; n = "$p-dir.v2"; t = 'dir' },
    @{ k = 'folder named by desktop.ini'; n = "$p-locdir"; t = 'locdir' },
    @{ k = 'file named by desktop.ini'; n = "$p-locfile.txt"; t = 'file' },
    @{ k = 'emoji'; n = "$p-face$emoji.txt"; t = 'file' }, @{ k = 'han outside the BMP'; n = "$p-$han.txt"; t = 'file' },
    @{ k = 'right-to-left mark'; n = "$p-rtl$($rlm)x.txt"; t = 'file' }, @{ k = 'right-to-left override'; n = "$p-rlo$($rlo)cod.txt"; t = 'file' }
  )
}
function NsPut($e, [string]$dir) {
  $lp = '\\?\' + $dir + '\'
  if ($dir.StartsWith('\\')) { $lp = '\\?\UNC\' + $dir.TrimStart('\') + '\' }
  switch ($e.t) {
    'file' { [IO.File]::WriteAllText($lp + $e.n, "names $($e.k)") }
    'lnk' { $s = (New-Object -ComObject WScript.Shell).CreateShortcut("$dir\$($e.n)"); $s.TargetPath = "$env:WINDIR\notepad.exe"; $s.Save() }
    'url' { [IO.File]::WriteAllText("$dir\$($e.n)", "[InternetShortcut]" + [Environment]::NewLine + "URL=https://example.com/" + [Environment]::NewLine) }
    'dir' { New-Item -ItemType Directory -Force "$dir\$($e.n)" | Out-Null }
    'locdir' {
      $d = "$dir\$($e.n)"; New-Item -ItemType Directory -Force $d | Out-Null
      [IO.File]::WriteAllText("$d\desktop.ini", "[.ShellClassInfo]" + [Environment]::NewLine + "LocalizedResourceName=Shown Name Of $($e.n)" + [Environment]::NewLine, [Text.Encoding]::Unicode)
      (Get-Item "$d\desktop.ini" -Force).Attributes = 'Hidden, System'; (Get-Item $d).Attributes = 'Directory, ReadOnly'
    }
  }
}
function NsClean([string]$dir) {
  if (-not (Test-Path $dir)) { return }
  $lp = '\\?\' + $dir + '\'
  if ($dir.StartsWith('\\')) { $lp = '\\?\UNC\' + $dir.TrimStart('\') + '\' }
  foreach ($e in [IO.Directory]::GetFileSystemEntries($lp, '*ns?-*')) {
    try {
      if ([IO.Directory]::Exists($e)) {
        foreach ($f in [IO.Directory]::GetFileSystemEntries($e)) { [IO.File]::SetAttributes($f, 'Normal'); [IO.File]::Delete($f) }
        [IO.File]::SetAttributes($e, 'Directory'); [IO.Directory]::Delete($e, $true)
      } else { [IO.File]::Delete($e) }
    } catch { Log "cleanup failed $e : $_" }
  }
}
# What Explorer shows: asked in a process of its own, which reads the "hide extensions" setting as it is now.
function NsExplorer([string[]]$dirs) {
  $out = "$PfRun\ns-explorer.txt"; Remove-Item $out -ErrorAction SilentlyContinue
  $code = '$sh = New-Object -ComObject Shell.Application; $l = New-Object Collections.Generic.List[string]; foreach ($d in "' + ($dirs -join '","') + '") { $f = $sh.NameSpace($d); if ($f) { foreach ($i in @($f.Items())) { $l.Add($d + "|" + [IO.Path]::GetFileName($i.Path) + "|" + $i.Name) } } }; $l.Add("ns|This PC|" + $sh.NameSpace(17).Self.Name); $l.Add("ns|Recycle Bin|" + $sh.NameSpace(10).Self.Name); [IO.File]::WriteAllLines("' + $out + '", $l, (New-Object Text.UTF8Encoding($false)))'
  $p = Start-Process powershell -ArgumentList '-NoProfile', '-EncodedCommand', ([Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($code))) -WindowStyle Hidden -PassThru -Wait
  $map = @{}
  foreach ($l in @(Get-Content $out -Encoding UTF8 -ErrorAction SilentlyContinue)) { $f = $l -split '\|', 3; if ($f.Count -eq 3) { $map[($f[0] + '|' + $f[1]).ToLower()] = $f[2] } }
  return $map
}
function NsRead([string]$hide, [string]$way, $entries, [string]$dir, [string]$fence = '') {
  $items = if ($fence) { @(PfJson item list --fence $fence) } else { @(PfJson item list) }
  $ex = NsExplorer @($dir)
  foreach ($e in $entries) {
    $it = @($items | Where-Object { $_ -and ("$($_.fileName)" -ceq $e.n -or ("$($_.path)" -split '\\')[-1] -eq $e.n) }) | Select-Object -First 1
    $shown = if ($it) { NsEsc "$($it.name)" } else { '(no item)' }
    $key = ($dir + '|' + $e.n).ToLower(); $key2 = ($dir + '|' + $e.n.TrimEnd(' ', '.')).ToLower()
    $exn = if ($ex.ContainsKey($key)) { NsEsc $ex[$key] } elseif ($ex.ContainsKey($key2)) { (NsEsc $ex[$key2]) + ' (found without the end)' } else { '(not listed)' }
    $script:NsRows.Add(($hide, $way, $e.k, (NsEsc $e.n), $shown, $exn) -join $NsTab)
    if (-not $exn.StartsWith('(') -and $shown -ne ($exn -replace ' \(found without the end\)$', '')) { $script:NsOff += "hide=$hide, $($way): $(NsEsc $e.n) shows as $shown, in Explorer as $exn" }
  }
  if (-not $fence) {
    foreach ($it in @($items | Where-Object { $_ -and $_.kind -eq 'namespace' })) {
      $script:NsRows.Add(($hide, $way, 'Windows item', (NsEsc "$($it.fileName)"), (NsEsc "$($it.name)"), (NsEsc "$($ex['ns|this pc']) / $($ex['ns|recycle bin'])")) -join $NsTab)
    }
  }
}
# The desktop's own desktop.ini names one file of each set (LocalizedFileNames); put back at the end.
$NsIni = "$PfDesk\desktop.ini"
$NsIniWas = if (Test-Path -LiteralPath $NsIni) { [IO.File]::ReadAllBytes($NsIni) } else { $null }
function NsIniSet() {
  $text = if ($NsIniWas) { [Text.Encoding]::Unicode.GetString($NsIniWas).TrimStart([char]0xFEFF) } else { '' }
  if ($text -notmatch 'LocalizedFileNames') { $text += [Environment]::NewLine + '[LocalizedFileNames]' + [Environment]::NewLine }
  foreach ($p in 'nsS', 'nsO', 'nsM') { $text += "$p-locfile.txt=@%SystemRoot%\system32\shell32.dll,-21770" + [Environment]::NewLine }
  if (Test-Path -LiteralPath $NsIni) { (Get-Item -LiteralPath $NsIni -Force).Attributes = 'Normal' }
  [IO.File]::WriteAllText($NsIni, $text, [Text.Encoding]::Unicode); (Get-Item -LiteralPath $NsIni -Force).Attributes = 'Hidden, System'
}
function NsIniBack() {
  if (Test-Path -LiteralPath $NsIni) { (Get-Item -LiteralPath $NsIni -Force).Attributes = 'Normal' }
  if ($NsIniWas) { [IO.File]::WriteAllBytes($NsIni, $NsIniWas); (Get-Item -LiteralPath $NsIni -Force).Attributes = 'Hidden, System' } else { Remove-Item -LiteralPath $NsIni -Force -ErrorAction SilentlyContinue }
}
$NsHideWas = (Get-ItemProperty $NsAdv -ErrorAction SilentlyContinue).HideFileExt
if (-not (Test-Path $NsHdi)) { New-Item $NsHdi -Force | Out-Null }
$NsPcWas = (Get-ItemProperty $NsHdi -ErrorAction SilentlyContinue).'{20D04FE0-3AEA-1069-A2D8-08002B30309D}'
Set-ItemProperty $NsHdi -Name '{20D04FE0-3AEA-1069-A2D8-08002B30309D}' -Value 0 -Type DWord
$NsPortal = "$PfRun\nsportal"; $NsShare = '\\localhost\pfnb'
$NsHasShare = Test-Path $NsShare
Log "share $NsShare there: $NsHasShare; desktop.ini bytes: $(if ($NsIniWas) { $NsIniWas.Length } else { 0 })"
NsIniSet

foreach ($hide in 1, 0) {
  Case "names with hide extensions = $hide"
  if (PfAlive) { PfQuit }
  NsClean $PfDesk; NsClean $NsPortal; if ($NsHasShare) { NsClean $NsShare }
  New-Item -ItemType Directory -Force $NsPortal | Out-Null
  Remove-Item -Recurse -Force "$PfApp\config" -ErrorAction SilentlyContinue
  Set-ItemProperty $NsAdv -Name HideFileExt -Value $hide -Type DWord
  [NsShell]::Told($PfDesk)
  Start-Sleep -Seconds 2
  # (a) there before a first start
  $s = NsSet 'nsS'; foreach ($e in $s) { NsPut $e $PfDesk }
  $ps = NsSet 'nsS'; foreach ($e in $ps) { NsPut $e $NsPortal }; if ($NsHasShare) { foreach ($e in $ps) { NsPut $e $NsShare } }
  Start-Sleep -Seconds 4
  PfStart -Lang ''
  Start-Sleep -Seconds 3
  NsRead $hide 'there at a first start' $s $PfDesk
  # (b) one at a time
  $o = NsSet 'nsO'; foreach ($e in $o) { NsPut $e $PfDesk; Start-Sleep -Milliseconds 1300 }
  Start-Sleep -Seconds 4
  NsRead $hide 'arrives alone' $o $PfDesk
  # (c) all at once
  $m = NsSet 'nsM'; foreach ($e in $m) { NsPut $e $PfDesk }
  Start-Sleep -Seconds 6
  NsRead $hide 'arrives with 23 others' $m $PfDesk
  # (d) renames
  [IO.File]::WriteAllText($NsLp + 'nsR-a-old.txt', 'r'); [IO.File]::Move($NsLp + 'nsR-a-old.txt', $NsLp + 'nsR-a-new.v2.txt')
  Start-Sleep -Seconds 3
  [IO.File]::WriteAllText($NsLp + 'nsR-b-old.txt', 'r'); [IO.File]::Move($NsLp + 'nsR-b-old.txt', $NsLp + 'nsR-b-new...')
  Start-Sleep -Seconds 3
  [IO.File]::Move($NsLp + 'nsS-doc.txt', $NsLp + 'nsR-c-later.tar.gz')
  Start-Sleep -Seconds 3
  [IO.File]::Move($NsLp + 'nsS-data.zzz9', $NsLp + 'nsR-d-later...')
  Start-Sleep -Seconds 3
  $cli = Pf item rename "$PfDesk\nsS-noext" 'nsR-e-cli.name'
  Start-Sleep -Seconds 3
  $r = @(@{ k = 'made and renamed in one batch'; n = 'nsR-a-new.v2.txt' }, @{ k = 'made and renamed in one batch, to dots'; n = 'nsR-b-new...' }, @{ k = 'renamed later by another program'; n = 'nsR-c-later.tar.gz' },
    @{ k = 'renamed later by another program, to dots'; n = 'nsR-d-later...' }, @{ k = 'renamed by PecoFence'; n = 'nsR-e-cli.name' })
  NsRead $hide 'rename' $r $PfDesk
  # (e) a folder fence on the disk and on a share
  foreach ($where in @(@{ d = $NsPortal; t = 'NSdisk'; w = 'folder fence' }, @{ d = $NsShare; t = 'NSshare'; w = 'folder fence on a share' })) {
    if ($where.d -eq $NsShare -and -not $NsHasShare) { continue }
    Pf fence create --portal $where.d --title $where.t --rect '300,300,500,300' | Out-Null
    Start-Sleep -Seconds 5
    NsRead $hide "$($where.w): there when the fence is made" $ps $where.d $where.t
    $po = @(NsSet 'nsO' | Select-Object -First 6); foreach ($e in $po) { NsPut $e $where.d; Start-Sleep -Milliseconds 1500 }
    $sw = [Diagnostics.Stopwatch]::StartNew(); $last = $po[-1].n; $seen = $false
    while (-not $seen -and $sw.Elapsed.TotalSeconds -lt 75) { Start-Sleep -Seconds 3; $seen = [bool](@(PfJson item list --fence $where.t) | Where-Object { $_ -and ("$($_.path)" -split '\\')[-1] -eq $last }) }
    Log "$($where.w): the last file that arrived alone has its item: $seen, $([int]$sw.Elapsed.TotalSeconds) s after it was written"
    NsRead $hide "$($where.w): arrives alone" $po $where.d $where.t
    $pm = NsSet 'nsM'; foreach ($e in $pm) { NsPut $e $where.d }
    $sw = [Diagnostics.Stopwatch]::StartNew(); $last = $pm[-1].n; $seen = $false
    while (-not $seen -and $sw.Elapsed.TotalSeconds -lt 75) { Start-Sleep -Seconds 3; $seen = [bool](@(PfJson item list --fence $where.t) | Where-Object { $_ -and ("$($_.path)" -split '\\')[-1] -eq $last }) }
    Log "$($where.w): the last file of the 24 has its item: $seen, $([int]$sw.Elapsed.TotalSeconds) s after it was written"
    NsRead $hide "$($where.w): arrives with 23 others" $pm $where.d $where.t
  }
  Check "hide extensions = $($hide): the names are read" ($script:NsRows.Count -gt 0) "$($script:NsRows.Count) rows"
  PfQuit
  NsClean $PfDesk; NsClean $NsPortal; if ($NsHasShare) { NsClean $NsShare }
}
Case 'the names against Explorer'
Check 'every item that Explorer lists shows under the name Explorer gives it' ($script:NsOff.Count -eq 0) "$($script:NsOff.Count) of $($script:NsRows.Count) rows differ: $(@($script:NsOff | Select-Object -First 12) -join ' | ')"
[IO.File]::WriteAllLines("$PfRun\names.tsv", $script:NsRows, (New-Object Text.UTF8Encoding($false)))
Copy-Item "$PfRun\names.tsv" "$PfShots\names.tsv" -ErrorAction SilentlyContinue
NsIniBack
if ($null -eq $NsHideWas) { Remove-ItemProperty $NsAdv -Name HideFileExt -ErrorAction SilentlyContinue } else { Set-ItemProperty $NsAdv -Name HideFileExt -Value $NsHideWas -Type DWord }
if ($null -eq $NsPcWas) { Remove-ItemProperty $NsHdi -Name '{20D04FE0-3AEA-1069-A2D8-08002B30309D}' -ErrorAction SilentlyContinue } else { Set-ItemProperty $NsHdi -Name '{20D04FE0-3AEA-1069-A2D8-08002B30309D}' -Value $NsPcWas -Type DWord }
[NsShell]::Told($PfDesk)
