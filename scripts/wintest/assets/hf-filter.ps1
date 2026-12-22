# hf-filter.ps1: run on the box by hf-trace.sh. Out of tracerpt's CSV of a kernel trace (C:\pf\hf.csv) it keeps the
# rows of hard page faults (H), of pecofence.exe's starts and ends (P), of thread starts (T) and the names of the
# files that a fault read (N), in C:\pf\hf-out.txt.
$ErrorActionPreference = 'Continue'
$csv = 'C:\pf\hf.csv'; $o = 'C:\pf\hf-out.txt'
$out = New-Object Collections.Generic.List[string]
$objs = New-Object 'Collections.Generic.HashSet[string]'
$n = 0
$r = New-Object IO.StreamReader $csv
while (($l = $r.ReadLine()) -ne $null) {
  $n++
  if ($n -le 80 -and $l -notmatch '^\s*(PageFault|FileIo|Thread|Process|Image)\s*,\s*\w+\s*,\s*0x') { $out.Add("F $l"); continue }
  if ($l -match '^\s*PageFault\s*,\s*HardFault') { $out.Add("H $l"); foreach ($m in [regex]::Matches($l, '0x[0-9A-Fa-f]{12,16}')) { [void]$objs.Add($m.Value.ToUpper()) } }
  elseif ($l -match '^\s*Process\s*,\s*(Start|DCStart|End)' -and $l -match 'pecofence') { $out.Add("P $l") }
  elseif ($l -match '^\s*Thread\s*,\s*(Start|DCStart)') { $out.Add("T $l") }
}
$r.Close()
$r = New-Object IO.StreamReader $csv
while (($l = $r.ReadLine()) -ne $null) {
  if ($l -match '^\s*FileIo\s*,\s*(Name|FileCreate|FileRundown|FileDelete)') {
    foreach ($m in [regex]::Matches($l, '0x[0-9A-Fa-f]{12,16}')) { if ($objs.Contains($m.Value.ToUpper())) { $out.Add("N $l"); break } }
  }
}
$r.Close()
[IO.File]::WriteAllLines($o, $out)
"lines $n kept $($out.Count) objects $($objs.Count)"
