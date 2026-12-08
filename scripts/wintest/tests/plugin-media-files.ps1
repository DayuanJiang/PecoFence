# Web plugins that play media (pull request #302): pf.folder.url (a file of a picked folder as an
# address of the page's own origin, whole and by Range, a file longer than the 4 MB an answer holds
# in memory), pf.folder.pickFile (Windows' file dialog, its title, the folder that becomes a picked
# folder, what is refused), the permissions streams (a media element at an internet address nobody
# declared plays, one of this computer or the local network is refused at once with no prompt of
# the browser; a script's fetch and a picture stay refused) and mediakeys (the four keys as events,
# taken and given back), a network host written *.wikipedia.org, the User-Agent of pf.http, and
# what Settings says the plugin does. The test plugin assets\media-files is placed four times:
# mfiles (folders read, streams, mediakeys), mfilesn (neither), mfilesrw (folders readwrite),
# mfilesw (the wildcard host). Needs the internet (wikimedia.org, wikipedia.org). Debug build (CDP on the plugin's page), Chinese interface.
#   run.sh --bin target/wintest-bin-debug tests/plugin-media-files.ps1
#   --var Part=Images runs only the offline image preview cases.
$Src = 'C:\pf\kit\assets\media-files'
$Media = 'C:\pf\run\media'
$Media2 = 'C:\pf\run\media2'
$Other = 'C:\pf\run\other'
$SLog = 'C:\pf\run\standin.log'
$Port = 8017

function Ask([string]$expr, $sec = 40) {
  $script:CdpN++
  $id = $script:CdpN
  $body = @{ id = $id; method = 'Runtime.evaluate'; params = @{ expression = "(async () => JSON.stringify({ v: await ($expr) }))()"; awaitPromise = $true; returnByValue = $true; userGesture = $true } } | ConvertTo-Json -Depth 5 -Compress
  $bytes = [Text.Encoding]::UTF8.GetBytes($body)
  $none = [Threading.CancellationToken]::None
  $script:Cdp.SendAsync((New-Object 'ArraySegment[byte]' -ArgumentList (, $bytes)), [Net.WebSockets.WebSocketMessageType]::Text, $true, $none).Wait()
  while ($true) {
    $ms = New-Object IO.MemoryStream
    $buf = New-Object byte[] 65536
    do { $r = $script:Cdp.ReceiveAsync((New-Object 'ArraySegment[byte]' -ArgumentList (, $buf)), $none).Result; $ms.Write($buf, 0, $r.Count) } while (-not $r.EndOfMessage)
    $resp = [Text.Encoding]::UTF8.GetString($ms.ToArray()) | ConvertFrom-Json
    if ($resp.id -eq $id) { break }
  }
  if ($resp.result.exceptionDetails) { $v = "exception: $($resp.result.exceptionDetails.exception.description)"; Log "ask $expr -> $v"; return $v }
  $v = ($resp.result.result.value | ConvertFrom-Json).v
  Log "ask $expr -> $($v | ConvertTo-Json -Compress -Depth 4)"
  return $v
}
function J($s) { return ($s | ConvertTo-Json -Compress) }
# The page of plugin $id in a new fence; true when its script ran.
function OpenPage([string]$id, [string]$rect) {
  $script:Fid = PfPluginFence $id $rect $id
  $reached = CdpOpen -Url "pecofence-plugin://$id/*" -sec 30
  $ready = JsWait "(document.getElementById('out') || {}).textContent === 'app.js ran'" 15
  Log "page $id fence=$script:Fid cdp=$reached ready=$ready"
  return [bool]($reached -and $ready)
}
function Variant([string]$id, [string]$from, [string]$to, [hashtable]$permissions) {
  PfPlacePlugin $Src $id
  $j = "$script:Config\plugins\$id\1.0.0\plugin.json"
  $t = [IO.File]::ReadAllText($j)
  if ($from) { $t = [regex]::Replace($t, $from, $to) }
  if ($permissions) {
    $manifest = $t | ConvertFrom-Json
    $manifest.permissions = $permissions
    $t = $manifest | ConvertTo-Json -Depth 8
  }
  [IO.File]::WriteAllText($j, $t)
}
function StandinLines() { return @([Radio]::Seen.ToArray()) }
function Picked($fid) { return @((Get-Content "$script:Config\config.json" -Raw -Encoding UTF8 | ConvertFrom-Json).scripts."$fid".settings.__folders | Where-Object { $_ }) }
# Answers the file dialog of pf.folder.pickFile: the title it has, then $path typed and Open.
function AnswerDialog([string]$path, [string]$shot) {
  $dlg = WaitWin '#32770' 8
  if ($dlg -eq [IntPtr]::Zero) { return '' }
  $title = [L]::Text($dlg)
  Start-Sleep -Milliseconds 700
  if ($shot) { Shot $shot }
  if ($path) { [QS]::SetFileName($dlg, $path); Start-Sleep -Milliseconds 300; [L]::PostMessageW($dlg, 0x111, [IntPtr]1, [IntPtr]::Zero) | Out-Null }
  else { [L]::PostMessageW($dlg, 0x111, [IntPtr]2, [IntPtr]::Zero) | Out-Null }
  WaitGoneWin '#32770' 5 | Out-Null
  return $title
}

if ($Part -eq 'Images') {
  Case 'offline image previews'
  if (-not $PfDebugBuild) { Check 'a debug build is required for CDP' $false $PfBin; return }
  $script:Config = Join-Path $PfApp 'config'
  Variant 'image-read' -permissions @{ folders = 'read' }
  Variant 'image-clip' -permissions @{ folders = 'read'; clipboard = 'read' }
  $env:PECOFENCE_WEBVIEW_ARGS = '--remote-debugging-port=9352'
  PfStart -Lang en
  if (-not (OpenPage 'image-read' '80,80,300,260')) { Check 'preview fence A opened' $false ''; return }

  # Encode real images locally with WebView2, then read them back through the plugin API.
  $album = (New-Item -ItemType Directory -Force (Join-Path $PfRun 'preview album')).FullName
  $width = 16
  foreach ($ext in 'png','jpg','jpeg','webp') {
    $mime = if ($ext -in 'jpg','jpeg') { 'image/jpeg' } else { "image/$ext" }
    $data = Js "(() => { const c = document.createElement('canvas'); c.width = $width; c.height = 9; return c.toDataURL('$mime'); })()"
    if (-not $data.StartsWith("data:$mime;base64,")) { throw "Missing test image encoder for $mime" }
    [IO.File]::WriteAllBytes((Join-Path $album "cover.$ext"), [Convert]::FromBase64String($data.Split(',')[1]))
    $width++
  }
  $png = Join-Path $album 'cover.png'
  function GrantPicture([string]$path) {
    Ask "window.t.pickStart(['png'])" | Out-Null
    AnswerDialog $path '' | Out-Null
    $picked = JsWait "window.picked !== 'waiting' && window.picked" 10
    Check 'user granted the folder of the selected picture' ($picked -eq "ok $path") "$picked"
  }
  GrantPicture $png
  $width = 16
  foreach ($ext in 'png','jpg','jpeg','webp') {
    $path = J (Join-Path $album "cover.$ext")
    $sameOrigin = Ask "new URL(await pf.folder.url($path)).origin === location.origin"
    $size = Ask "window.t.picture($path)"
    Check "a same-origin .$ext decodes with folders read alone" ($sameOrigin -eq $true -and $size -eq "loaded ${width}x9") "$size"
    $width++
  }

  Case 'reload fence A and open a second fence of the same plugin'
  $savedPath = J $png
  $oldUrl = J (Ask "pf.folder.url($savedPath)")
  # Navigating to the same page with a query rebuilds its WebView. The query also lets CDP
  # distinguish A from B even though both fences use the same plugin and origin.
  Js "(setTimeout(() => location.search = 'preview=A', 0), true)" | Out-Null
  $reloaded = 'pecofence-plugin://image-read/index.html?preview=A'
  if (-not (CdpOpen -Url $reloaded) -or -not (JsWait '!!window.t')) { Check 'fence A reloaded' $false ''; return }
  $stale = Ask "window.t.image($oldUrl)"
  Check 'the old URL cannot load before the new page asks for one' ($stale -eq 'refused') "$stale"
  $size = Ask "window.t.picture($savedPath)"
  Check 'the saved path previews again after reload' ($size -eq 'loaded 16x9') "$size"
  $urlFromA = J (Ask "pf.folder.url($savedPath)")
  PfPluginFence 'Preview B' '420,80,300,260' 'image-read' | Out-Null
  if (-not (CdpOpen -Url 'pecofence-plugin://image-read/index.html') -or -not (JsWait '!!window.t')) { Check 'fence B opened' $false ''; return }
  $denied = Ask "window.t.url($savedPath)"
  Check 'the same plugin in B has no grant from A' ($denied -like 'error*not inside a folder the user picked*') "$denied"
  $direct = Ask "window.t.image($urlFromA)"
  Check 'B cannot display the URL issued to A' ($direct -eq 'refused') "$direct"

  Case 'a clipboard path requires its own folder grant'
  if (-not (OpenPage 'image-clip' '760,80,300,260')) { Check 'clipboard fence opened' $false ''; return }
  $other = (New-Item -ItemType Directory -Force (Join-Path $PfRun 'clipboard album')).FullName
  $copied = Join-Path $other 'copied.png'
  Copy-Item -LiteralPath $png -Destination $copied
  GrantPicture $png
  Set-Clipboard -LiteralPath $copied
  $fromClipboard = Ask "(await pf.clipboard.files())[0]"
  Check 'Explorer-format clipboard supplies the file path' ($fromClipboard -eq $copied) "$fromClipboard"
  $path = J $fromClipboard
  $denied = Ask "window.t.url($path)"
  Check 'clipboard access gives no grant to the other folder' ($denied -like 'error*not inside a folder the user picked*') "$denied"
  GrantPicture $copied
  $size = Ask "window.t.picture($path)"
  Check 'the same clipboard path previews after the grant' ($size -eq 'loaded 16x9') "$size"
  return
}
# A step of the part above that throws leaves the block early (the kit's trap goes on after it), past the
# return at its end: the media steps below, which need the internet, must not run then.
if ($Part -eq 'Images') { return }
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class HotTry {
  [DllImport("user32.dll", SetLastError = true)] static extern bool RegisterHotKey(IntPtr h, int id, uint mods, uint vk);
  [DllImport("user32.dll")] static extern bool UnregisterHotKey(IntPtr h, int id);
  // Whether another program can take the key now (it is given back at once).
  public static string Take(uint vk) { bool ok = RegisterHotKey(IntPtr.Zero, 77, 0x4000, vk); int e = Marshal.GetLastWin32Error(); if (ok) UnregisterHotKey(IntPtr.Zero, 77); return ok ? "free" : "taken error " + e; }
}
'@

Case 'setup: the media folder, the stand-in server, the plugins'
CloseWindows
if (-not $PfDebugBuild) { Check 'a debug build (CDP on the page)' $false $PfBin; return }
New-Item -ItemType Directory -Force $Media, $Media2, $Other | Out-Null
# tone.wav: 6 MB of a 100 Hz tone (16 bit, mono, 44.1 kHz, 68 s); small.wav: one second.
function Wav([string]$path, [int]$seconds) {
  $block = New-Object byte[] 882
  for ($i = 0; $i -lt 441; $i++) { $v = [int16]([Math]::Sin(2 * [Math]::PI * $i / 441) * 8000); $b = [BitConverter]::GetBytes($v); $block[2 * $i] = $b[0]; $block[2 * $i + 1] = $b[1] }
  $data = 88200 * $seconds
  $fs = [IO.File]::Create($path); $w = New-Object IO.BinaryWriter($fs)
  $w.Write([Text.Encoding]::ASCII.GetBytes('RIFF')); $w.Write([int](36 + $data)); $w.Write([Text.Encoding]::ASCII.GetBytes('WAVEfmt ')); $w.Write([int]16); $w.Write([int16]1); $w.Write([int16]1)
  $w.Write([int]44100); $w.Write([int]88200); $w.Write([int16]2); $w.Write([int16]16); $w.Write([Text.Encoding]::ASCII.GetBytes('data')); $w.Write([int]$data)
  for ($n = 0; $n -lt $seconds * 100; $n++) { $w.Write($block) }
  $w.Close()
}
Wav "$Media\tone.wav" 68
Wav "$Media\small.wav" 1
Copy-Item "$Media\small.wav" "$Other\secret.wav"
Add-Type -AssemblyName System.Drawing
$bmp = New-Object Drawing.Bitmap 48, 32; $g = [Drawing.Graphics]::FromImage($bmp); $g.Clear([Drawing.Color]::Teal); $g.Dispose(); $bmp.Save("$Media\cover.png", [Drawing.Imaging.ImageFormat]::Png); $bmp.Dispose()
[IO.File]::WriteAllText("$Media\lyrics.lrc", "[00:01.00]first line`n[00:05.00]second line`n")
[IO.File]::WriteAllText("$Media\list.m3u", "tone.wav`nsmall.wav`n")
[IO.File]::WriteAllText("$Media2\list.m3u", "nothing.wav`n")
[IO.File]::WriteAllBytes("$Media\tool.exe", [byte[]](0x4D, 0x5A, 0, 0))
[IO.File]::WriteAllText("$Media\page.html", '<p>page</p>')
cmd /c "mklink /J ""$Media\out"" ""$Other"" 2>&1" | Out-Null
$toneLen = (Get-Item "$Media\tone.wav").Length
$toneHash = (Get-FileHash "$Media\tone.wav" -Algorithm SHA256).Hash.ToLower()
Check 'tone.wav is longer than the 4 MB an answer holds in memory' ($toneLen -gt 4MB) "$toneLen bytes"
# The stand-in "radio": this computer's 127.0.0.1 and its own network address, each request a line.
$LanIp = @(Get-NetIPAddress -AddressFamily IPv4 | Where-Object { $_.IPAddress -like '172.*' -or $_.IPAddress -like '10.*' -or $_.IPAddress -like '192.168.*' } | Select-Object -First 1).IPAddress
Add-Type @'
using System; using System.Collections.Concurrent; using System.Net; using System.Net.Sockets; using System.Text; using System.Threading.Tasks;
public static class Radio {
  public static ConcurrentQueue<string> Seen = new ConcurrentQueue<string>();
  public static string Start(string address, int port, byte[] wav) {
    TcpListener l;
    try { l = new TcpListener(IPAddress.Parse(address), port); l.Start(); } catch (Exception e) { return "cannot listen on " + address + ": " + e.Message; }
    Task.Run(async () => { while (true) { TcpClient c; try { c = await l.AcceptTcpClientAsync(); } catch { return; } Serve(c, address, wav); } });
    return "listening on " + address + ":" + port;
  }
  static async void Serve(TcpClient c, string address, byte[] wav) {
    try {
      var s = c.GetStream(); var buf = new byte[16384];
      var read = s.ReadAsync(buf, 0, buf.Length);
      if (await Task.WhenAny(read, Task.Delay(4000)) != read || read.Result <= 0) { Seen.Enqueue(address + " a connection that sent nothing"); c.Close(); return; }
      var text = Encoding.ASCII.GetString(buf, 0, read.Result);
      var line = text.Split('\r')[0]; string ua = "";
      foreach (var h in text.Split('\n')) if (h.StartsWith("User-Agent:", StringComparison.OrdinalIgnoreCase)) ua = h.Substring(11).Trim();
      Seen.Enqueue(address + " " + line + " | UA " + ua);
      bool isWav = line.Contains(".wav");
      var body = isWav ? wav : Encoding.ASCII.GetBytes("ok");
      var head = Encoding.ASCII.GetBytes("HTTP/1.1 200 OK\r\nContent-Type: " + (isWav ? "audio/wav" : "text/plain") + "\r\nContent-Length: " + body.Length + "\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n");
      await s.WriteAsync(head, 0, head.Length); await s.WriteAsync(body, 0, body.Length); await s.FlushAsync();
    } catch { }
    c.Close();
  }
}
'@
$wavBytes = [IO.File]::ReadAllBytes("$Media\small.wav")
$listen = @(@('127.0.0.1', $LanIp) | Where-Object { $_ } | ForEach-Object { [Radio]::Start($_, $Port, $wavBytes) })
Check 'the stand-in server listens on 127.0.0.1 and on this computer''s network address' (@($listen | Where-Object { $_ -like 'listening*' }).Count -eq 2) "$($listen -join ' ; ')"
$script:Config = "$PfApp\config"
Variant 'mfiles' '' ''
Variant 'mfilesn' '"streams": true,\s*"mediakeys": true,' ''
Variant 'mfilesrw' '"folders": "read"' '"folders": "readwrite"'
Variant 'mfilesw' '"example.org"' '"example.org", "*.wikipedia.org"'
$env:PECOFENCE_WEBVIEW_ARGS = '--remote-debugging-port=9352'
PfStart -Lang zh-CN
$ver = "$((PfJson status).version)"
Log "version under test: $ver"

Case 'the page has the new calls'
$up = OpenPage 'mfiles' '420,120,420,300'
Check 'the test page of mfiles is up' $up ''
$has = Ask 'window.t.has()'
Check 'pf.folder.url, pf.folder.pickFile and pf.mediakeys are functions of the page' ($has -eq 'function,function,function') "$has"

$r = Ask "window.t.http('http://127.0.0.1:$Port/agent')"
Start-Sleep -Milliseconds 500
$ua = @(StandinLines | Where-Object { $_ -match 'GET /agent' }) | Select-Object -Last 1
Check 'the User-Agent of pf.http names the plugin and PecoFence''s repository' ("$ua" -match 'UA PecoFence-plugin/mfiles 1\.0\.0 \( https://github\.com/DayuanJiang/PecoFence \)$') "$r / $ua"

Case 'pf.folder.pickFile'
Ask "window.t.pickStart(['exe'])" | Out-Null
$none = WaitWin '#32770' 2
$r = JsWait "window.picked !== 'waiting' && window.picked" 5
Check 'a request for programs (exe) opens no dialog and is refused' ($none -eq [IntPtr]::Zero -and "$r" -like 'error*') "dialog=$none answer=$r"
if ($none -ne [IntPtr]::Zero) { AnswerDialog '' '' | Out-Null }
Ask "window.t.pickStart(['m3u', 'pls'])" | Out-Null
$title = AnswerDialog "$Media\list.m3u" 'pickfile-dialog'
$r = JsWait "window.picked !== 'waiting' && window.picked" 8
Check 'Windows'' file dialog opens and its title says the folder goes to the plugin too' ($title -eq '选择一个文件：它所在的文件夹也会交给插件读取') "title='$title'"
Check 'the answer is the full path of the playlist' ("$r" -eq "ok $Media\list.m3u") "$r"
for ($i = 0; $i -lt 16 -and -not ((Picked $script:Fid) -contains $Media); $i++) { Start-Sleep -Milliseconds 500 }
Check 'the folder that holds it is a picked folder of the fence (config.json)' ((Picked $script:Fid) -contains $Media) (J (Picked $script:Fid))
$r = Ask "window.t.read($(J "$Media\list.m3u"))"
Check 'pf.folder.read reads the playlist' ("$r" -like 'ok tone.wav*') "$r"
Ask "window.t.pickStart(['m3u'])" | Out-Null
$title = AnswerDialog "$Media\cover.png" ''
$r = JsWait "window.picked !== 'waiting' && window.picked" 8
Check 'a name typed in the dialog of another kind than asked for gives null' ("$r" -eq 'ok null') "$r"
Ask "window.t.pickStart(['m3u'])" | Out-Null
$title = AnswerDialog '' ''
$r = JsWait "window.picked !== 'waiting' && window.picked" 8
Check 'a cancelled dialog gives null' ("$r" -eq 'ok null') "$r"

Case 'pf.folder.url'
$r = Ask "window.t.url($(J "$Media\tone.wav"))"
Check 'the address is on the plugin''s own origin under _files' ("$r" -match '^ok pecofence-plugin://mfiles/_files/\d+/tone\.wav$') "$r"
$r = Ask "window.t.play($(J "$Media\tone.wav"))" 60
Shot 'url-audio'
Check 'the page''s <audio> has the whole 68 s of the 6 MB file, seeks near the end and plays to the end' ("$r" -match '^loaded 68\.0 seek 6[5-8]\.\d ended$') "$r"
$r = Ask "window.t.whole($(J "$Media\tone.wav"))" 60
Check 'fetch reads all of it, byte for byte' ("$r" -eq "200 $toneLen audio/wav $toneHash") "$r"
$r = Ask "window.t.range($(J "$Media\tone.wav"), 'bytes=100-199')"
Check 'a Range request gets 206 and those bytes' ("$r" -eq "206 100 bytes 100-199/$toneLen") "$r"
$r = Ask "window.t.picture($(J "$Media\cover.png"))"
Check 'a picture of the folder shows in the page' ("$r" -eq 'loaded 48x32') "$r"
$r = Ask "window.t.range($(J "$Media\lyrics.lrc"), 'bytes=0-9')"
Check 'the lyrics file is read by fetch' ("$r" -like '206 10 *') "$r"
foreach ($no in @(@('a program', "$Media\tool.exe"), @('a page', "$Media\page.html"), @('a file outside the picked folder', 'C:\Windows\Media\chimes.wav'), @('a file behind a junction that leads out of the folder', "$Media\out\secret.wav"), @('a file that is not there', "$Media\gone.wav"))) {
  $r = Ask "window.t.url($(J $no[1]))"
  Check "no address for $($no[0])" ("$r" -like 'error*') "$r"
}

Case 'streams: a media element at an address of the page''s choice'
# An address of this computer or the local network: what the page has after 3 s, whether the
# browser asked in the fence (WebView2 158 has a prompt of its own for such an address, "... wants
# to access other apps and services on this device", which PecoFence is not asked about), and
# what the stand-in server saw of it.
function LocalStream([string]$src, [string]$name) {
  $seen = @(StandinLines).Count
  Ask "window.t.streamStart('$src')" | Out-Null
  Start-Sleep -Seconds 3
  $early = "$(Js 'window.streamed')"
  $allow = OcrFind '^Allow$'
  Shot "streams-$name"
  if ($allow) { [G]::Click($allow[0], $allow[1]); Start-Sleep -Milliseconds 500; JsWait 'window.streamed' 20 | Out-Null }
  Start-Sleep -Seconds 2
  $new = @(StandinLines | Select-Object -Skip $seen)
  Log "stream $($src): after 3 s '$early', a prompt of the browser: $([bool]$allow), the server saw: $($new -join ' ; ')"
  return @([bool]$allow, $early, $new.Count)
}
$local = @(@('this computer by its address', "http://127.0.0.1:$Port/radio.wav?note=sent-by-the-page", 'loopback'), @('this computer by its name', "http://localhost:$Port/radio.wav", 'localhost'))
if ($LanIp) { $local += , @('the local network', "http://${LanIp}:$Port/radio.wav", 'lan') }
foreach ($t in $local) {
  $a = LocalStream $t[1] $t[2]
  Check "with streams an <audio> at $($t[0]) is refused at once: a media error, no prompt of the browser, nothing reaches the server" (-not $a[0] -and $a[1] -like '*: media error*' -and $a[2] -eq 0) "prompt=$($a[0]) '$($a[1])' server lines=$($a[2])"
}
$refused = @(PfLogAll | Where-Object { $_ -match 'web plugin: an address of this computer or the local network refused' }).Count
Check 'the log has a line for each refusal' ($refused -ge $local.Count) "$refused"
$r = Ask "window.t.stream('https://upload.wikimedia.org/wikipedia/commons/c/c8/Example.ogg')"
Check 'with streams an <audio> plays from an internet address nobody declared' ("$r" -like '*: loaded *') "$r"
$r = Ask "window.t.fetchIt('http://127.0.0.1:$Port/data.txt')"
Check 'a script''s own fetch to that address is still refused' ("$r" -like 'refused*') "$r"
$r = Ask "window.t.image('http://127.0.0.1:$Port/pic.png')"
Check 'a picture from that address is still refused' ("$r" -eq 'refused') "$r"
Log "violations: $(J (Js 'window.violations'))"

Case 'mediakeys'
$r = Ask 'window.t.keysOn(true)'
$took = PfWaitLog 'media keys taken for a plugin page' 5
Check 'pf.mediakeys(true) is answered and the log says the keys are taken' ("$r" -eq 'ok' -and $took) "$r / $took"
foreach ($vk in 0xB3, 0xB0, 0xB1, 0xB2) { [G]::Press($vk); Start-Sleep -Milliseconds 400 }
$keys = (Js "window.keys.join(' ')")
Shot 'mediakeys-events'
Check 'the four media keys reach the page as mediakey events' ("$keys" -eq 'playpause next prev stop') "$keys"
$other = [HotTry]::Take(0xB3)
Check 'meanwhile another program cannot take the play/pause key' ("$other" -like 'taken*') "$other"
$r = Ask 'window.t.keysOn(false)'
$back = PfWaitLog 'media keys given back' 5
[G]::Press(0xB3); Start-Sleep -Milliseconds 500
$keys2 = (Js "window.keys.join(' ')")
Check 'pf.mediakeys(false) gives them back: no more events, and another program can take the key' ("$r" -eq 'ok' -and $back -and "$keys2" -eq "$keys" -and [HotTry]::Take(0xB3) -eq 'free') "$r / back=$([bool]$back) / $keys2"
Ask 'window.t.keysOn(true)' | Out-Null
Start-Sleep -Milliseconds 500
$t1 = [HotTry]::Take(0xB3)
Pf fence delete $script:Fid | Out-Null
Start-Sleep -Seconds 8
$t2 = [HotTry]::Take(0xB3)
Check 'a page that goes while it has the keys gives them back' ("$t1" -like 'taken*' -and "$t2" -eq 'free') "$t1 -> $t2"

Case 'a plugin without streams and mediakeys'
$up = OpenPage 'mfilesn' '420,120,420,300'
Check 'the test page of mfilesn is up' $up ''
$r = Ask "window.t.stream('http://127.0.0.1:$Port/radio.wav?from=mfilesn')"
Check 'without streams the <audio> does not load from that address' ("$r" -like '*: media error*') "$r"
Check 'and the server got no request from it' (@(StandinLines | Where-Object { $_ -match 'from=mfilesn' }).Count -eq 0) ''
$r = Ask 'window.t.keysOn(true)'
Check 'without mediakeys pf.mediakeys is refused' ("$r" -like 'error*') "$r"
Pf fence delete $script:Fid | Out-Null

Case 'pickFile with folders readwrite'
$up = OpenPage 'mfilesrw' '420,120,420,300'
Check 'the test page of mfilesrw is up' $up ''
Ask "window.t.pickStart(['m3u'])" | Out-Null
$title = AnswerDialog "$Media2\list.m3u" 'pickfile-dialog-readwrite'
$r = JsWait "window.picked !== 'waiting' && window.picked" 8
Log "readwrite: title='$title' answer=$r"
$w = Ask "window.t.write($(J "$Media2\made-by-plugin.txt"), 'written')"
Check 'the plugin can then write in the folder of the picked file' ("$w" -eq 'ok' -and (Test-Path "$Media2\made-by-plugin.txt")) "$w"
Check 'and the dialog''s title said that the folder can be written in' ("$title" -match '读写') "title='$title'"
Pf fence delete $script:Fid | Out-Null

Case 'a wildcard host and the User-Agent'
$up = OpenPage 'mfilesw' '420,120,420,300'
Check 'the plugin with *.wikipedia.org in network loads and its page is up' $up ''
if ($up) {
  $r = Ask "window.t.http('https://en.wikipedia.org/robots.txt')"
  Check 'pf.http.get reaches a name under the domain' ("$r" -eq 'ok 200') "$r"
  $r = Ask "window.t.http('https://wikipedia.org/')"
  Check 'the domain itself is refused' ("$r" -like 'error*') "$r"
  $r = Ask "window.t.http('https://evilwikipedia.org/')"
  Check 'another domain that ends the same is refused' ("$r" -like 'error*') "$r"
  $r = Ask "window.t.fetchIt('https://de.wikipedia.org/robots.txt')"
  Check 'the page''s own fetch reaches a name under the domain' ("$r" -eq 'loaded') "$r"
  $r = Ask "window.t.fetchIt('https://example.com/')"
  Check 'the page''s own fetch to an undeclared host is refused' ("$r" -like 'refused*') "$r"
}

Case 'Settings: what the plugin''s card says it does'
$ok = PfSettings
PageClick 'nav a[data-page=tools]'
Start-Sleep -Seconds 3
$card = Js "(() => { const r = document.querySelector('.pl-row[data-plugin=""mfiles""] .t'); if (!r) return 'no card'; r.click(); return 'clicked'; })()"
Start-Sleep -Seconds 2
$text = Js "(() => { const d = document.querySelector('.pl-detail[data-plugin=""mfiles""]'); return d ? d.textContent : 'no details'; })()"
Js "(() => { const d = document.querySelector('.pl-detail[data-plugin=""mfiles""]'); if (d) d.scrollIntoView({ block: 'center' }); return 1; })()" | Out-Null
Start-Sleep -Seconds 1
Shot 'settings-details'
Log "details: $card / $text"
Check 'the details name streams and mediakeys' ("$text" -match '能播放任意网址上的声音和视频' -and "$text" -match '播放时接管键盘的媒体键') "$card"
Log "stand-in server saw: $((StandinLines) -join ' ; ')"
