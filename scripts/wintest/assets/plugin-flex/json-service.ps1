# A stand-in local service for tests/plugin-flex.ps1 (the cards of pull request #53 of the plugin
# store ask one on 127.0.0.1:19215): every request is answered 200 with the JSON of -File, a path
# with "history" with an empty list of points. One connection at a time.
#   powershell -File json-service.ps1 -Port 19215 -File C:\pf\extra\devices.json
param([int]$Port, [string]$File)
$body = [IO.File]::ReadAllText($File)
$l = New-Object System.Net.Sockets.TcpListener([System.Net.IPAddress]::Loopback, $Port)
$l.Start()
while ($true) {
  $c = $l.AcceptTcpClient()
  try {
    $c.ReceiveTimeout = 5000
    $s = $c.GetStream(); $r = New-Object IO.StreamReader($s, [Text.Encoding]::UTF8)
    $line = $r.ReadLine(); $len = 0
    while ($true) { $h = $r.ReadLine(); if (-not $h) { break }; if ($h -match '^Content-Length:\s*(\d+)') { $len = [int]$Matches[1] } }
    if ($len -gt 0) { $buf = New-Object char[] $len; [void]$r.Read($buf, 0, $len) }
    $json = if ($line -match 'history') { '{"points":[]}' } else { $body }
    $bytes = [Text.Encoding]::UTF8.GetBytes($json)
    $head = [Text.Encoding]::ASCII.GetBytes("HTTP/1.1 200 OK`r`nContent-Type: application/json`r`nContent-Length: $($bytes.Length)`r`nConnection: close`r`n`r`n")
    $s.Write($head, 0, $head.Length); $s.Write($bytes, 0, $bytes.Length); $s.Flush()
  } catch { }
  $c.Close()
}
