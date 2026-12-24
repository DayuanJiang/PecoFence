# scripts/wintest/warm.ps1: run once on a box that was just launched from the image (box.sh fleet).
# Its disk is filled from the image as it is read, about 65 MB/s, so the first start of every
# program is slow there and timing checks fail. This reads the programs' files ahead, 8 files at
# a time: about 16 GB in 4 minutes.
$dirs = 'C:\Program Files', 'C:\Program Files (x86)', 'C:\Windows\System32', 'C:\Windows\SysWOW64', 'C:\Windows\SystemResources', 'C:\Windows\SystemApps',
  'C:\Windows\Microsoft.NET', 'C:\Windows\assembly', 'C:\Windows\Fonts', 'C:\Users\pf', 'C:\pf'
$sw = [Diagnostics.Stopwatch]::StartNew()
$files = @($dirs | ForEach-Object { Get-ChildItem -LiteralPath $_ -Recurse -File -Force -ErrorAction SilentlyContinue } | Where-Object { $_.Length -gt 0 })
$queue = [Collections.Concurrent.ConcurrentQueue[string]]::new([string[]]($files | ForEach-Object FullName))
$pool = [RunspaceFactory]::CreateRunspacePool(8, 8); $pool.Open()
$readers = 1..8 | ForEach-Object {
  $ps = [PowerShell]::Create(); $ps.RunspacePool = $pool
  [void]$ps.AddScript({ param($q)
    $buf = New-Object byte[] (1MB); $n = [long]0; $p = $null
    while ($q.TryDequeue([ref]$p)) {
      try { $fs = [IO.File]::Open($p, 'Open', 'Read', 'ReadWrite'); while (($r = $fs.Read($buf, 0, $buf.Length)) -gt 0) { $n += $r }; $fs.Close() } catch {}
    }
    $n }).AddArgument($queue)
  @{ ps = $ps; handle = $ps.BeginInvoke() }
}
$total = [long]0
foreach ($r in $readers) { $total += [long](@($r.ps.EndInvoke($r.handle))[0]) }
'warm: {0} files, {1:N0} MB in {2:N0} s' -f $files.Count, ($total / 1MB), $sw.Elapsed.TotalSeconds
