# A folder dragged out of a File Explorer window's address bar (feedback #381, 0.5.6): the last crumb of the
# address bar drags the folder the window shows. It offers move, copy and link and names the link as the
# effect it prefers; File Explorer makes a shortcut where it is let go. A fence took the drag for a move of
# the same volume and answered "moved": the address bar then put the folder into the Recycle Bin, as a
# source does that has to finish a move itself, and PecoFence's own move, which runs after the drop, found
# nothing. The folder was gone from its place and nothing came into the fence.
#   A  onto an icon fence: a shortcut to the folder in the fence, the folder where it was
#   B  onto a folder fence: a shortcut in that fence's folder
#   C  onto the bare desktop, which is File Explorer's own: a shortcut (what the fences now do too)
#   D  with Shift held, onto an icon fence: the move the user asks for; the folder is on the desktop with
#      its files and nothing is in the Recycle Bin
#   E  a file dragged out of the window's list onto the icon fence still moves (same volume)
#   F  a drive dragged out of This PC (it offers copy and link, and its path is the drive itself): a
#      shortcut on an icon fence, as on File Explorer's desktop (G). A fence took it for a copy, which is
#      the whole drive into the desktop folder; for C: Windows stopped that with a question of its own
#   run.sh --bin target/wintest-bin tests/fb381-address-bar-drag.ps1
trap { PfTrap $_; continue }
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$Desk = [Environment]::GetFolderPath('Desktop')
$Dir = "$PfRun\Dragged folder"
$PortalDir = "$PfRun\ab-portal"
function AbFresh() {
  CloseWindows
  foreach ($p in @($Dir, "$Desk\Dragged folder")) { if (Test-Path -LiteralPath $p) { Remove-Item -LiteralPath $p -Recurse -Force } }
  Get-ChildItem -LiteralPath $Desk, $PortalDir -Filter 'Dragged folder*.lnk' -Force -ErrorAction SilentlyContinue | Remove-Item -Force
  Remove-Item -LiteralPath "$Desk\one.txt" -Force -ErrorAction SilentlyContinue
  New-Item -ItemType Directory -Force $Dir | Out-Null
  Set-Content -LiteralPath "$Dir\one.txt" -Value 'one'; Set-Content -LiteralPath "$Dir\two.txt" -Value 'two'
  Clear-RecycleBin -Force -ErrorAction SilentlyContinue
  (New-Object -ComObject Shell.Application).Open($Dir)
  $h = [IntPtr]::Zero; for ($i = 0; $i -lt 40 -and $h -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 250; $h = [G]::FindWindowW('CabinetWClass', [NullString]::Value) }
  Start-Sleep -Seconds 3
  return $h
}
# The middle of the address bar's last crumb, or of the list's item $name.
function AbPoint($h, [string]$name) {
  $all = [Windows.Automation.AutomationElement]::FromHandle($h).FindAll([Windows.Automation.TreeScope]::Descendants, [Windows.Automation.Condition]::TrueCondition)
  foreach ($e in $all) {
    try {
      $crumb = $e.Current.ClassName -eq 'FileExplorerExtensions.BreadcrumbBarItemControl' -and $e.Current.Name -eq 'Dragged folder'
      # (The list shows a file without its extension where Windows hides known ones.)
      $item = $name -and ($e.Current.Name -eq $name -or $e.Current.Name -eq [IO.Path]::GetFileNameWithoutExtension($name) -or ($name.StartsWith('(') -and $e.Current.Name.Contains($name))) -and $e.Current.ControlType -eq [Windows.Automation.ControlType]::ListItem
      if (($name -and $item) -or (-not $name -and $crumb)) { $b = $e.Current.BoundingRectangle; return @([int]($b.Left + 30), [int]($b.Top + $b.Height / 2)) }
    } catch { }
  }
  return $null
}
function AbNames($path) { return ((@(Get-ChildItem -LiteralPath $path -Force -ErrorAction SilentlyContinue) | ForEach-Object { $_.Name }) -join ', ') }
function AbBin() { try { return ((@((New-Object -ComObject Shell.Application).NameSpace(10).Items()) | ForEach-Object { $_.Name }) -join ', ') } catch { return '?' } }
function AbState() { return "the folder: $(Test-Path -LiteralPath $Dir) [$(AbNames $Dir)] | desktop: [$(AbNames $Desk)] | the folder fence's folder: [$(AbNames $PortalDir)] | Recycle Bin: [$(AbBin)]" }
# The shortcuts named after the folder in $where, each with its target.
function AbLinks($where) {
  $sh = New-Object -ComObject WScript.Shell
  return @(Get-ChildItem -LiteralPath $where -Filter 'Dragged folder*.lnk' -Force -ErrorAction SilentlyContinue | ForEach-Object { $sh.CreateShortcut($_.FullName).TargetPath })
}
function AbLet() { return @(Get-Content (PfLogPath) -Encoding UTF8 -ErrorAction SilentlyContinue | Where-Object { $_ -match 'files of another program let go on a fence' } | Select-Object -Last 1) -replace '^\S+\s+', '' }
function AbInFence($fence) { return ((@(@(PfJson item list --fence $fence) | Where-Object { $_ -and $_.name } | ForEach-Object { $_.name })) -join ', ') }
function AbIntact() { return ((Test-Path -LiteralPath "$Dir\one.txt") -and (Test-Path -LiteralPath "$Dir\two.txt")) }

Case 'setup'
CloseWindows
New-Item -ItemType Directory -Force $PortalDir | Out-Null
Set-Content -LiteralPath "$PortalDir\kept.txt" -Value 'kept'
PfStart -Lang en
Start-Sleep -Seconds 2
ClearFences | Out-Null
$icons = "$((PfJson fence create --title 'Icons' --rect '20,150,200,200').fence.id)"
Pf fence create --portal $PortalDir --title 'Portal' --rect '20,380,200,200' | Out-Null
Start-Sleep -Seconds 2

Case 'A the address bar''s folder onto an icon fence'
$h = AbFresh; $from = AbPoint $h ''
if ($from) { DragTo $from[0] $from[1] 120 260 30 }
Start-Sleep -Seconds 4
$links = @(AbLinks $Desk); $said = AbState
Log "A: $said | shortcuts on the desktop to: $($links -join ', ') | $(AbLet)"
Check 'A the address bar has a crumb of the folder to drag' ([bool]$from) "$($from -join ',')"
Check 'A the folder and its files are where they were' (AbIntact) $said
Check 'A nothing went into the Recycle Bin' ((AbBin) -notmatch 'Dragged folder') $said
Check 'A a shortcut to the folder is on the desktop' (@($links).Count -eq 1 -and "$($links[0])" -eq $Dir) "$($links -join ', ') | $said"
Check 'A and it is in the fence it was let go on' ((AbInFence $icons) -match 'Dragged folder') (AbInFence $icons)
Check 'A the log says the link the source prefers was taken' ((AbLet) -match 'mode=Link' -and (AbLet) -match 'allowed=7' -and (AbLet) -match 'preferred=4') (AbLet)

Case 'B onto a folder fence'
$h = AbFresh; $from = AbPoint $h ''
if ($from) { DragTo $from[0] $from[1] 120 500 30 }
Start-Sleep -Seconds 4
$links = @(AbLinks $PortalDir); $said = AbState
Log "B: $said | shortcuts in the folder fence's folder to: $($links -join ', ')"
Check 'B the folder and its files are where they were, nothing in the Recycle Bin' ((AbIntact) -and (AbBin) -notmatch 'Dragged folder') $said
Check 'B a shortcut to the folder is in the folder fence''s folder' (@($links).Count -eq 1 -and "$($links[0])" -eq $Dir -and -not (Test-Path -LiteralPath "$PortalDir\Dragged folder")) "$($links -join ', ') | $said"

Case 'C onto the bare desktop, File Explorer''s own'
$h = AbFresh; $from = AbPoint $h ''
if ($from) { DragTo $from[0] $from[1] 700 800 30 }
Start-Sleep -Seconds 4
$links = @(AbLinks $Desk); $said = AbState
Log "C: $said | shortcuts on the desktop to: $($links -join ', ')"
Check 'C File Explorer makes a shortcut and leaves the folder' ((AbIntact) -and @($links).Count -eq 1 -and "$($links[0])" -eq $Dir) "$($links -join ', ') | $said"

Case 'D with Shift held: the move the user asks for'
$h = AbFresh; $from = AbPoint $h ''
[G]::KeyDown(0x10); Start-Sleep -Milliseconds 100
if ($from) { DragTo $from[0] $from[1] 120 260 30 }
[G]::KeyUp(0x10)
Start-Sleep -Seconds 5
$said = AbState
Log "D: $said | $(AbLet)"
Check 'D the folder is on the desktop with its two files' ((Test-Path -LiteralPath "$Desk\Dragged folder\one.txt") -and (Test-Path -LiteralPath "$Desk\Dragged folder\two.txt")) $said
Check 'D it is gone from its old place and nothing is in the Recycle Bin' (-not (Test-Path -LiteralPath $Dir) -and (AbBin) -notmatch 'Dragged folder') $said
Check 'D it is in the fence it was let go on' ((AbInFence $icons) -match 'Dragged folder') (AbInFence $icons)

Case 'E a file out of the window''s list still moves'
$h = AbFresh; $from = AbPoint $h 'one.txt'
if ($from) { DragTo $from[0] $from[1] 120 260 30 }
Start-Sleep -Seconds 5
$said = AbState
Log "E: $said | $(AbLet)"
Check 'E the list has the file to drag' ([bool]$from) "$($from -join ',')"
Check 'E the file is on the desktop, gone from the folder, and not in the Recycle Bin' ((Test-Path -LiteralPath "$Desk\one.txt") -and -not (Test-Path -LiteralPath "$Dir\one.txt") -and (Test-Path -LiteralPath "$Dir\two.txt") -and (AbBin) -notmatch 'one\.txt') $said
Check 'E the log says a move' ((AbLet) -match 'mode=Move') (AbLet)
AbFresh | Out-Null

function AbDriveLinks {
  $sh = New-Object -ComObject WScript.Shell
  @(Get-ChildItem -LiteralPath $Desk -Filter '*.lnk' -Force | Where-Object { $sh.CreateShortcut($_.FullName).TargetPath -eq 'C:\' })
}

foreach ($round in @(@('F a drive out of This PC onto an icon fence', 120, 260), @('G onto the bare desktop, File Explorer''s own', 700, 800))) {
  Case $round[0]
  $letter = $round[0].Substring(0, 1)
  CloseWindows
  AbDriveLinks | Remove-Item -Force
  (New-Object -ComObject Shell.Application).Open('shell:MyComputerFolder')
  $h = [IntPtr]::Zero; for ($i = 0; $i -lt 40 -and $h -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 250; $h = [G]::FindWindowW('CabinetWClass', [NullString]::Value) }
  Start-Sleep -Seconds 3
  $n0 = @(Get-Content (PfLogPath) -Encoding UTF8).Count
  $from = AbPoint $h '(C:)'
  if ($from) { DragTo $from[0] $from[1] $round[1] $round[2] 30 }
  Start-Sleep -Seconds 4
  $links = @(AbDriveLinks | ForEach-Object { $_.Name })
  $ops = @(Get-Content (PfLogPath) -Encoding UTF8 | Select-Object -Skip $n0 | Where-Object { $_ -match 'files: begun verb="?(copy|move)' }).Count
  $said = "shortcuts to C:\ on the desktop: [$($links -join ', ')]; copies or moves begun: $ops; desktop: [$(AbNames $Desk)]"
  Log "$($letter): $said | $(if ($letter -eq 'F') { AbLet })"
  Check "$letter This PC has the drive to drag" ([bool]$from) "$($from -join ',')"
  Check "$letter a shortcut to the drive, named after the drive, is on the desktop, and nothing is copied or moved" (@($links).Count -eq 1 -and $links[0] -match '\(C\) - ' -and $ops -eq 0) $said
  if ($letter -eq 'F') { Check 'F the log says a link, the one effect a drive may have' ((AbLet) -match 'mode=Link' -and (AbLet) -match 'allowed=4') (AbLet) }
  CloseWindows
  # Windows' own question about a copy into the drive's own folder, where an older build began one.
  $q = [G]::FindWindowW('OperationStatusWindow', [NullString]::Value); if ($q -ne [IntPtr]::Zero) { [L]::PostMessageW($q, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null; Start-Sleep -Seconds 1 }
  AbDriveLinks | Remove-Item -Force
}
CloseWindows