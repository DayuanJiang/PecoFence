# A page with one picture on http://127.0.0.1:<Port>/ for tests/shell-drop.ps1: a picture dragged
# out of a browser (a picture of a file:// page is dragged as the file itself).
param([int]$Port = 18753, [string]$Picture)
$l = New-Object Net.HttpListener
$l.Prefixes.Add("http://127.0.0.1:$Port/")
$l.Start()
$page = [Text.Encoding]::UTF8.GetBytes('<html><head><title>sd page</title></head><body style="margin:0;background:#fff"><img src="sd%20picture.png" width="360" height="240" style="display:block"></body></html>')
while ($l.IsListening) {
  $c = $l.GetContext()
  try {
    if ($c.Request.Url.AbsolutePath -like '*picture.png') { $b = [IO.File]::ReadAllBytes($Picture); $c.Response.ContentType = 'image/png' } else { $b = $page; $c.Response.ContentType = 'text/html' }
    $c.Response.ContentLength64 = $b.Length; $c.Response.OutputStream.Write($b, 0, $b.Length)
  } catch { }
  $c.Response.Close()
}
