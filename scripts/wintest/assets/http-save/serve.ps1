# The stand-in picture service of tests/plugin-http-save.ps1, on 127.0.0.1:-Port. It answers
#   /pic.png, /pic.jpg  the file of that name in -Dir
#   /moved              302 to /pic.png
#   /away               302 to the same file on the next port (no plugin declares it)
#   /page               an HTML page that calls itself image/png
#   /missing            404 with the PNG as its body
#   /big                a PNG header and 10 MB of zeros after it (one byte over the limit and more)
# One connection at a time; each request is a line in -Log: <method> <path> x-test=<the header or ->
param([int]$Port, [string]$Dir, [string]$Log)
$ErrorActionPreference = 'Continue'
$l = New-Object System.Net.Sockets.TcpListener([System.Net.IPAddress]::Parse('127.0.0.1'), $Port)
try { $l.Start() } catch { Add-Content $Log "cannot listen on 127.0.0.1:${Port}: $($_.Exception.Message)"; exit 1 }
Add-Content $Log "listening on 127.0.0.1:$Port"
function Send($s, [string]$status, [string]$type, [byte[]]$body, [string]$more = '') {
  $head = [Text.Encoding]::ASCII.GetBytes("HTTP/1.1 $status`r`nContent-Type: $type`r`nContent-Length: $($body.Length)`r`n$($more)Connection: close`r`n`r`n")
  $s.Write($head, 0, $head.Length)
  if ($body.Length) { $s.Write($body, 0, $body.Length) }
  $s.Flush()
}
while ($true) {
  $c = $l.AcceptTcpClient()
  try {
    $c.ReceiveTimeout = 5000
    $s = $c.GetStream(); $r = New-Object IO.StreamReader($s, [Text.Encoding]::ASCII)
    $line = $r.ReadLine(); $test = '-'
    while ($true) { $h = $r.ReadLine(); if (-not $h) { break }; if ($h -match '^X-Test:\s*(.*)$') { $test = $Matches[1] } }
    $method, $path = ($line -split ' ')[0, 1]
    Add-Content $Log "$method $path x-test=$test"
    $png = [IO.File]::ReadAllBytes("$Dir\pic.png")
    $none = New-Object byte[] 0
    switch ($path) {
      '/pic.png' { Send $s '200 OK' 'image/png' $png }
      '/pic.jpg' { Send $s '200 OK' 'image/jpeg' ([IO.File]::ReadAllBytes("$Dir\pic.jpg")) }
      '/moved' { Send $s '302 Found' 'text/plain' $none "Location: /pic.png`r`n" }
      '/away' { Send $s '302 Found' 'text/plain' $none "Location: http://127.0.0.1:$($Port + 1)/pic.png`r`n" }
      '/page' { Send $s '200 OK' 'image/png' ([Text.Encoding]::ASCII.GetBytes('<html><body>not a picture</body></html>')) }
      '/missing' { Send $s '404 Not Found' 'image/png' $png }
      '/big' { $big = New-Object byte[] (10MB + 1024); [Array]::Copy($png, $big, 8); Send $s '200 OK' 'image/png' $big }
      default { Send $s '404 Not Found' 'text/plain' $none }
    }
  } catch { Add-Content $Log "error: $($_.Exception.Message)" }
  finally { $c.Close() }
}
