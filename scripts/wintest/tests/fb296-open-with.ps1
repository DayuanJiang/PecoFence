# Feedback #296 (0.5.4, Store edition): "a file asks for the program again instead of opening
# with the default one". PecoFence hands an icon to Windows with the default verb, and Windows
# decides: it starts the program of the kind, or shows its own "Open with" window (class "Open
# With", OpenWith.exe) when no program or several can open the kind and the user has picked
# none. The report's log could not say which kind of file was opened.
#   - each kind opens from a fence as Windows itself opens it (a kind with one program, with
#     two programs and no pick, with none, a shortcut to a file)
#   - every open writes a line with the kind of file (file_ext, target_ext of a shortcut), the
#     program Windows has for the kind (opens_with, none where Windows asks; feedback #338: Word
#     had Google Docs pointer files, which the kind alone did not show) and whether the user has picked a program for it,
#     in the key newer builds of Windows 11 keep the pick in too (UserChoiceLatest); the log a
#     user sends keeps these
# The kinds are test extensions with a test program registered for pf alone; all of it is
# removed at the end.
trap { PfTrap $_; continue }
$TAB = [string][char]9
$OwDir = "$env:LOCALAPPDATA\Programs\PfFb296"; $OwLog = "$PfRun\fb296-handler.log"
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Fb296 { [DllImport("shell32.dll")] public static extern void SHChangeNotify(int e, uint f, IntPtr a, IntPtr b); }
'@
function OwLines() { if (Test-Path $OwLog) { return @(Get-Content $OwLog) }; return @() }
# One open: 'program' when the test program got the file, 'Open with' when Windows asks.
function OwOpen([scriptblock]$act) {
  trap { PfTrap $_; continue }
  $n0 = @(OwLines).Count
  & $act
  $what = 'nothing'
  for ($i = 0; $i -lt 32 -and $what -eq 'nothing'; $i++) {
    Start-Sleep -Milliseconds 250
    if (@(OwLines).Count -gt $n0) { $what = 'program' }
    elseif (Get-Process OpenWith -ErrorAction SilentlyContinue) { $what = 'Open with' }
  }
  if ($what -eq 'Open with') {
    Start-Sleep -Milliseconds 1200
    $h = [L]::GetForegroundWindow()
    $what = "Open with (window class '$([L]::Cls($h))')"
    [G]::Press(0x1B); Start-Sleep -Milliseconds 600
    Get-Process OpenWith -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  }
  Start-Sleep -Milliseconds 500
  return $what
}
function OwPt($file) {
  $names = @(@(PfJson item list --fence FB) | Where-Object { $_ -and $_.fileName } | ForEach-Object { $_.fileName } | Sort-Object)
  return (CellPt 'FB' ([array]::IndexOf($names, $file)))
}

Case 'setup'
CloseWindows
Set-Culture en-US
Set-Content "$PfRun\fb296.cs" @'
using System; using System.IO;
static class P { static void Main(string[] a) {
  for (int i = 0; i < 8; i++) { try { File.AppendAllText(@"C:\pf\run\fb296-handler.log", string.Join(" ", a) + "\r\n"); break; } catch { System.Threading.Thread.Sleep(60); } } } }
'@ -Encoding ASCII
New-Item -ItemType Directory -Force $OwDir | Out-Null
& "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /target:winexe "/out:$OwDir\fb296-program.exe" "$PfRun\fb296.cs" | Out-Null
Check 'the test program is built' (Test-Path "$OwDir\fb296-program.exe") ''
foreach ($id in 'PfFb296.One', 'PfFb296.Two') {
  New-Item "HKCU:\Software\Classes\$id\shell\open\command" -Force | Out-Null
  Set-Item "HKCU:\Software\Classes\$id\shell\open\command" ('"' + "$OwDir\fb296-program.exe" + '" "%1"')
}
# .pfow1: one program. .pfow2: two programs, none picked. .pfow0: no program.
New-Item 'HKCU:\Software\Classes\.pfow1' -Force | Out-Null; Set-Item 'HKCU:\Software\Classes\.pfow1' 'PfFb296.One'
New-Item 'HKCU:\Software\Classes\.pfow2\OpenWithProgids' -Force | Out-Null; Set-Item 'HKCU:\Software\Classes\.pfow2' 'PfFb296.One'
New-ItemProperty 'HKCU:\Software\Classes\.pfow2\OpenWithProgids' -Name 'PfFb296.Two' -Value '' -Force | Out-Null
# .pfow3: one program, and a pick written where newer builds of Windows 11 keep it. This build
# of Windows does not read that key, so the kind opens as .pfow1 does; the log reads it.
New-Item 'HKCU:\Software\Classes\.pfow3' -Force | Out-Null; Set-Item 'HKCU:\Software\Classes\.pfow3' 'PfFb296.One'
New-Item 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.pfow3\UserChoiceLatest\ProgId' -Force | Out-Null
Set-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.pfow3\UserChoiceLatest\ProgId' -Name ProgId -Value 'PfFb296.One'
[Fb296]::SHChangeNotify(0x08000000, 0, [IntPtr]::Zero, [IntPtr]::Zero)
$OwFiles = 'fb296 a one.pfow1', 'fb296 b two.pfow2', 'fb296 c none.pfow0', 'fb296 d link.lnk', 'fb296 e latest.pfow3'
foreach ($n in $OwFiles[0..2] + $OwFiles[4]) { Set-Content "$PfDesk\$n" 'x' }
$sc = (New-Object -ComObject WScript.Shell).CreateShortcut("$PfDesk\fb296 d link.lnk"); $sc.TargetPath = "$PfDesk\fb296 a one.pfow1"; $sc.Save()
$OwWant = @{ 'fb296 a one.pfow1' = 'program'; 'fb296 b two.pfow2' = 'Open with'; 'fb296 c none.pfow0' = 'Open with'; 'fb296 d link.lnk' = 'program'; 'fb296 e latest.pfow3' = 'program' }

Case 'opened by Windows itself'
$OwWin = @{}
foreach ($n in $OwFiles) { $OwWin[$n] = OwOpen { Invoke-Item -LiteralPath "$PfDesk\$n" } }
Check 'Windows starts the program of a kind that has one, and asks for a kind with none or with two and no pick' (@($OwFiles | Where-Object { $OwWin[$_] -notlike "$($OwWant[$_])*" }).Count -eq 0) (($OwFiles | ForEach-Object { "$_ -> $($OwWin[$_])" }) -join '; ')

Case 'opened from a fence'
PfStart
Pf settings set featureTips false | Out-Null
Start-Sleep -Seconds 3
CloseNotice | Out-Null
ClearFences
Pf fence create --title FB --rect '420,60,560,230' | Out-Null
Start-Sleep -Milliseconds 800
Pf item move --glob 'fb296*' --to FB | Out-Null
Pf fence set --all sort name | Out-Null
Start-Sleep -Milliseconds 1500
CloseNotice | Out-Null
$in = @(@(PfJson item list --fence FB) | Where-Object { $_ -and $_.fileName }).Count
Check 'the fence holds the five files' ($in -eq 5) "in the fence: $in"
foreach ($n in $OwFiles) {
  $got = OwOpen { $p = OwPt $n; DoubleClick $p[0] $p[1] }
  Check "$($n): a double-click in the fence does what Windows itself does" ($got -eq $OwWin[$n] -and $got -like "$($OwWant[$n])*") "from the fence: $got; by Windows: $($OwWin[$n])"
}
$got = OwOpen { $p = OwPt 'fb296 c none.pfow0'; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 400; [G]::Press(0x0D) }
Check 'Enter on the file without a program: Windows asks, as for the double-click' ($got -eq $OwWin['fb296 c none.pfow0']) "by Enter: $got"
Shot 'fb296-fence'

Case 'the log says which kind of file each open was'
$said = @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'open: the item goes to Windows with its default verb' })
$kinds = @($said | ForEach-Object { "$(if ($_ -match 'file_ext="?(\w+)') { $Matches[1] })$(if ($_ -match 'target_ext="?(\w+)') { '>' + $Matches[1] })$(if ($_ -match 'opens_with="?([\w.+-]+)') { ' with=' + $Matches[1] })$(if ($_ -match 'users_choice=(\w+)') { ' pick=' + $Matches[1] })$(if ($_ -match 'fence_icon=(\w+)') { ' icon=' + $Matches[1] })" })
Check 'one line per open, with the kind, a shortcut''s target kind, the program Windows has for the kind, and whether the user has picked one' (($kinds -join '; ') -eq 'pfow1 with=fb296-program.exe pick=false icon=true; pfow2 with=none pick=false icon=true; pfow0 with=none pick=false icon=true; lnk>pfow1 with=fb296-program.exe pick=false icon=true; pfow3 with=fb296-program.exe pick=true icon=true; pfow0 with=none pick=false icon=true') ($kinds -join '; ')
$share = @(Get-Content (ShareLog) -Encoding UTF8 | Where-Object { $_ -match 'open: the item goes to Windows with its default verb' })
Check 'the log a user sends keeps the kind, the program and the pick' ($share.Count -eq 6 -and @($share | Where-Object { $_ -match 'file_ext=pfow2' -and $_ -match 'opens_with=none' -and $_ -match 'users_choice=false' }).Count -eq 1 -and @($share | Where-Object { $_ -match 'file_ext=pfow1' -and $_ -match 'opens_with=fb296-program\.exe' }).Count -eq 1 -and @($share | Where-Object { $_ -match 'file_ext=pfow3' -and $_ -match 'users_choice=true' }).Count -eq 1 -and @($share | Where-Object { $_ -match 'file_ext=lnk' -and $_ -match 'target_ext=pfow1' }).Count -eq 1) "lines $($share.Count): $(($share | Select-Object -Last 2 | ForEach-Object { ($_ -replace '^\S+\s+\S+\s+\S+\s+', '') -replace 'open: the item goes.*', '' }) -join ' | ')"

Case 'cleanup'
foreach ($k in 'PfFb296.One', 'PfFb296.Two', '.pfow1', '.pfow2', '.pfow3') { Remove-Item "HKCU:\Software\Classes\$k" -Recurse -Force -ErrorAction SilentlyContinue }
foreach ($e in '.pfow0', '.pfow1', '.pfow2', '.pfow3') { Remove-Item "HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\$e" -Recurse -Force -ErrorAction SilentlyContinue }
$tk = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\ApplicationAssociationToasts'
foreach ($n in @((Get-Item $tk -ErrorAction SilentlyContinue).Property | Where-Object { $_ -match '\.pfow\d$' })) { Remove-ItemProperty $tk -Name $n -ErrorAction SilentlyContinue }
Remove-Item $OwDir -Recurse -Force -ErrorAction SilentlyContinue
[Fb296]::SHChangeNotify(0x08000000, 0, [IntPtr]::Zero, [IntPtr]::Zero)
Check 'the test kinds and the test program are gone' (-not (Test-Path 'HKCU:\Software\Classes\PfFb296.One') -and -not (Test-Path 'HKCU:\Software\Classes\.pfow1') -and -not (Test-Path $OwDir) -and -not (Test-Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.pfow2') -and -not (Test-Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.pfow3') -and -not (Test-Path 'HKCU:\Software\Classes\.pfow3')) ''
