# What a plugin offers other programs (pecofence-cli plugin list, describe, call; pull request #316):
# a light plugin (QuickJS), a web plugin (its page) and one without methods, made here from
# assets\plugin-methods. For both kinds: the list and the description; a call by the fence's title and
# by the start of its id; Chinese text with line breaks and quotes from Windows PowerShell 5.1; each
# error with its code and place; two fences of one plugin are two; a call that waits holds neither
# the other commands nor PecoFence; the time runs out; four calls wait and the fifth is told so; a
# caller that was ended frees its place; a rolled-up and a hidden fence answer, a page also after it was
# suspended; many calls at once do not stop the plugin; a click is not given to a call; tools switched
# off, a fence deleted and a page loaded again during a call; a fence rolled up since the start; a
# handler that never comes back ends with an error and the desktop goes on.
trap { PfTrap $_; continue }
$PfAllowLogErrors = $false
$MeCli = "$PfApp\pecofence-cli.exe"
# One start of the CLI, its input as UTF-8, both outputs read at once: MeStart, then MeEnd.
function MeStart([string]$line, $stdin = $null) {
  $i = New-Object Diagnostics.ProcessStartInfo $MeCli, "--compact $line"
  $i.UseShellExecute = $false; $i.CreateNoWindow = $true
  $i.RedirectStandardInput = $true; $i.RedirectStandardOutput = $true; $i.RedirectStandardError = $true
  $i.StandardOutputEncoding = [Text.Encoding]::UTF8; $i.StandardErrorEncoding = [Text.Encoding]::UTF8
  $p = [Diagnostics.Process]::Start($i)
  $c = [pscustomobject]@{ p = $p; line = $line; o = $p.StandardOutput.ReadToEndAsync(); e = $p.StandardError.ReadToEndAsync(); t = [Diagnostics.Stopwatch]::StartNew() }
  if ($null -ne $stdin) { $b = (New-Object Text.UTF8Encoding $false).GetBytes($stdin); $p.StandardInput.BaseStream.Write($b, 0, $b.Length) }
  $p.StandardInput.Close()
  return $c
}
function MeEnd($c, $sec = 25) {
  if (-not $c.p.WaitForExit($sec * 1000)) { $c.p.Kill(); Log "ended by the steps after $sec s: $($c.line)" }
  $out = "$($c.o.Result)".Trim(); $err = "$($c.e.Result)".Trim()
  $e = if ($err) { try { ($err | ConvertFrom-Json).error } catch { [pscustomobject]@{ code = 'unreadable'; message = $err } } }
  $r = [pscustomobject]@{ exit = $c.p.ExitCode; out = $out; code = "$($e.code)"; error = $e; ms = $c.t.ElapsedMilliseconds }
  Log "cli $($c.line) -> $($r.exit) $out$(if ($e) { "$($e.code): $($e.message) $($e.details | ConvertTo-Json -Compress)" })"
  return $r
}
function Me([string]$line, $stdin = $null) { return (MeEnd (MeStart $line $stdin)) }
function MeLine([string]$plugin, [string]$fence, [string]$method, $more = '') { return "$more plugin call $plugin $method --fence $fence --stdin".Trim() }
function Call([string]$plugin, [string]$fence, [string]$method, $json = '{}') { return (Me (MeLine $plugin $fence $method) $json) }
function State($plugin, $fence) { $r = Call $plugin $fence 'state'; if ($r.exit -eq 0) { return ($r.out | ConvertFrom-Json) }; return $null }
function Until([scriptblock]$ok, $sec = 20) { for ($k = 0; $k -lt $sec * 4; $k++) { if (& $ok) { return $true }; Start-Sleep -Milliseconds 250 }; return $false }
function MeFence($plugin, $title, $rect) { $f = PfJson fence create --script "plugin:$plugin" --title $title --rect $rect; return "$(if ($f.fence) { $f.fence.id } else { $f.id })" }

# The three plugins.
$MeA = 'C:\pf\kit\assets\plugin-methods'
$Text = @{ type = 'string' }
$Wants = [ordered]@{}
foreach ($n in 'echo', 'state', 'hold', 'release', 'conflict', 'invalid', 'gesture', 'missing', 'empty', 'noResult', 'nonFinite', 'deepResult', 'opaqueError', 'serializeOnce', 'work', 'spin') {
  $in = @{ type = 'object' }
  if ($n -eq 'echo') { $in = @{ type = 'object'; required = @('text'); additionalProperties = $false; properties = @{ text = $Text; id = @{ type = 'array'; items = @{ type = 'integer'; minimum = 1 } } } } }
  $res = switch ($n) { 'state' { @{ type = 'object' } } 'empty' { @{ type = 'null' } } { $_ -in 'noResult', 'nonFinite', 'deepResult' } { @{} } default { $Text } }
  $Wants[$n] = @{ name = $n; description = "Test $n"; inputSchema = $in; outputSchema = $res; mutates = ($n -in 'echo', 'release') }
}
function MePlugin($id, $layer, $methods) {
  $from = "$PfRun\$id"; New-Item -ItemType Directory -Force $from | Out-Null
  $m = [ordered]@{ id = $id; version = '1.0.0'; api = 2; layer = $layer; name = @{ en = $id }; author = 'Test'; minPecoFence = '0.5.6'; permissions = @{ launch = $true } }
  if ($methods) { $m.methods = @($methods) }
  [IO.File]::WriteAllText("$from\plugin.json", ($m | ConvertTo-Json -Depth 12), (New-Object Text.UTF8Encoding $false))
  if (-not $methods) { Set-Content "$from\main.js" 'pf.show({ rows: [{ text: "No methods" }] });' -Encoding ASCII }
  elseif ($layer -eq 'light') { Copy-Item "$MeA\handlers.js" "$from\main.js" }
  else {
    Copy-Item "$MeA\handlers.js", "$MeA\index.html" $from
    # A call that went to the page's main.js would get another answer.
    Set-Content "$from\main.js" 'pf.methods.handle("echo", () => "wrong runtime");' -Encoding ASCII
  }
  PfPlacePlugin $from $id
}
CloseWindows
MePlugin 'me-light' 'light' $Wants.Values
MePlugin 'me-web' 'web' (@($Wants.Values) + @(@{ name = 'reload'; description = 'Loads the page again'; inputSchema = @{}; outputSchema = @{}; mutates = $false }))
MePlugin 'me-none' 'light' $null
PfStart; CloseNotice | Out-Null; Pf settings set featureTips false | Out-Null; ClearFences | Out-Null

Case 'the list and the description'
$none = MeFence 'me-none' 'none' '700,60,260,160'
$list = (Me 'plugin list').out | ConvertFrom-Json
Check 'the list says which plugins have methods' ("$(@($list | Where-Object { $_.pluginId -like 'me-*' } | ForEach-Object { "$($_.pluginId) $($_.version) $($_.hasMethods)" }) -join ', ')" -eq 'me-light 1.0.0 True, me-none 1.0.0 False, me-web 1.0.0 True') "$($list | ConvertTo-Json -Compress)"
Check 'a plugin without methods has an empty list and shows its view as before' (@(((Me 'plugin describe me-none').out | ConvertFrom-Json).methods).Count -eq 0 -and (Until { (FenceOut $none) -eq 'No methods' })) ''
$echo = @(((Me 'plugin describe me-light').out | ConvertFrom-Json).methods | Where-Object { $_.name -eq 'echo' })[0]
Check 'a method is described without a fence of the plugin' ($echo.description -eq 'Test echo' -and $echo.mutates -and "$($echo.inputSchema.required)" -eq 'text' -and $echo.outputSchema.type -eq 'string') "$($echo | ConvertTo-Json -Compress -Depth 8)"
Check 'a plugin that is not installed is said to be so' ((Me 'plugin describe gone').code -eq 'plugin_not_found') ''

foreach ($layer in 'light', 'web') {
  $id = "me-$layer"; $A = "$layer one"; $B = "$layer two"
  Case "$($layer): calls and their errors"
  $fa = MeFence $id $A $(if ($layer -eq 'light') { '60,60,300,220' } else { '60,320,300,220' })
  $fb = MeFence $id $B $(if ($layer -eq 'light') { '380,60,300,220' } else { '380,320,300,220' })
  Check "$($layer): both fences answer" ((Until { State $id $fa } 40) -and (Until { State $id $fb } 40)) ''
  $odd = "第一行`r`n# Zweite Zeile: äöü`n" + '"quotes" and `code` \ end' + [char]0x201E
  $r = Call $id ('"' + $A + '"') 'echo' (@{ text = $odd } | ConvertTo-Json -Compress)
  Check "$($layer): a call by the fence's title brings the text back as it was" ($r.exit -eq 0 -and ($r.out | ConvertFrom-Json) -ceq $odd) $r.out
  $env:ME_TEXT = $odd; $env:ME_CLI = $MeCli; $env:ME_FENCE = $fa.Substring(0, 8)
  $said = & powershell.exe -NoProfile -Command ('$OutputEncoding = [Text.UTF8Encoding]::new($false); @{ text = $env:ME_TEXT } | ConvertTo-Json -Compress | & $env:ME_CLI --ascii plugin call ' + $id + ' echo --fence $env:ME_FENCE --stdin') | Out-String
  Check "$($layer): and by the start of its id from a pipe of Windows PowerShell" (($said | ConvertFrom-Json) -ceq $odd) $said
  # Count only this fence's echo calls. The same test runs twice and older log files remain.
  $echoLog = 'plugin method: failed plugin="{0}" method="echo" fence={1} outcome=' -f $id, $fb
  $errorsBefore = LogCount $echoLog
  $validationBefore = LogCount ($echoLog + 'ValidationFailed')
  $rejected = 0
  foreach ($c in @('missing text', 'echo', '{}', 'validation_failed', '/text'), @('another type', 'echo', '{"text":1}', 'validation_failed', '/text'), @('a name that is not known', 'echo', '{"text":"a","more":1}', 'validation_failed', '/more'),
      @('a number under its minimum', 'echo', '{"text":"a","id":[1,0]}', 'validation_failed', '/id/1'), @('an integer JavaScript cannot hold', 'echo', '{"text":"a","id":[9007199254740993]}', 'validation_failed', ''),
      @('a result of another type', 'invalid', '{}', 'validation_failed', ''), @('no result', 'noResult', '{}', 'validation_failed', ''), @('a result that is no JSON', 'nonFinite', '{}', 'validation_failed', ''), @('a result nested too deep', 'deepResult', '{}', 'validation_failed', ''),
      @('no handler', 'missing', '{}', 'plugin_not_ready', ''), @('a method it does not have', 'notThere', '{}', 'plugin_method_not_found', ''), @('arguments that are no JSON', 'echo', '{text:1}', 'usage', '')) {
    $r = Call $id $fb $c[1] $c[2]
    if ($c[1] -eq 'echo' -and $c[3] -eq 'validation_failed') {
      $rejected++
      Check "$($layer): $($c[0]) logs one validation failure" ((LogCount ($echoLog + 'ValidationFailed')) -eq ($validationBefore + $rejected)) $r.code
    }
    Check "$($layer): $($c[0]): $($c[3])$(if ($c[4]) { " at $($c[4])" })" ($r.code -eq $c[3] -and (-not $c[4] -or $r.error.details.path -eq $c[4]) -and -not $r.out -and $r.exit -ne 0) "$($r.code) $($r.error.message)"
  }
  $r = Call $id $fb 'conflict'; Check "$($layer): the plugin's own refusal comes with its words and its code" ($r.code -eq 'plugin_error' -and $r.error.message -eq 'Unsaved draft' -and $r.error.details.pluginCode -eq 'draft_conflict') "$($r.error.message)"
  $r = Call $id $fb 'opaqueError'; Check "$($layer): an error that is no text is one all the same" ($r.code -eq 'plugin_error' -and $r.error.details.pluginCode -eq 'handler_error') ''
  Check "$($layer): null is a result, and a result is written once" ((Call $id $fb 'empty').out -eq 'null' -and (Call $id $fb 'serializeOnce').out -eq '"1"') ''
  $r = Me "plugin call $id state --fence $fb"; Check "$($layer): a call without --json and --stdin sends {}" ($r.exit -eq 0 -and $r.out -match '"calls"') "$($r.code) $($r.out)"
  $r = Call $id $fb 'gesture'; Check "$($layer): what needs a click stays refused" ($r.out -match 'click') $r.out
  $r = Call $id ([guid]::NewGuid()) 'state'; Check "$($layer): a fence that is not there" ($r.code -eq 'fence_not_found') $r.code
  $r = Call $(if ($layer -eq 'light') { 'me-web' } else { 'me-light' }) $fb 'state'; Check "$($layer): a fence of another plugin" ($r.code -eq 'plugin_fence_mismatch') $r.code
  Check "$($layer): two fences are two plugins" ((State $id $fa).calls -eq 2 -and (State $id $fb).calls -eq 0) "$((State $id $fa).calls) and $((State $id $fb).calls)"

  # Follow the burst immediately with a valid request. Allow several 50 ms cleanup ticks
  # before checking the log for duplicate outcomes and the handler for unintended calls.
  $burst = @(1..4 | ForEach-Object { Call $id $fb 'echo' '{}' })
  $next = Call $id $fb 'echo' '{"text":"next"}'
  Start-Sleep -Milliseconds 350
  $expected = $rejected + $burst.Count
  $validation = (LogCount ($echoLog + 'ValidationFailed')) - $validationBefore
  $errors = (LogCount $echoLog) - $errorsBefore
  Check "$($layer): rejected arguments never reach the plugin, the next call succeeds" (@($burst | Where-Object { $_.code -ne 'validation_failed' }).Count -eq 0 -and $next.out -eq '"next"' -and (State $id $fb).calls -eq 1) $next.out
  Check "$($layer): one failure per rejection and no extra timeout" ($validation -eq $expected -and $errors -eq $expected) "$validation validation failures, $errors total, expected $expected"

  Case "$($layer): calls that wait"
  $held = MeStart (MeLine $id $fa 'hold') '{}'
  $w = Until { (State $id $fa).waiting } 10
  $s = Me 'status'
  Check "$($layer): while one waits, other commands are answered at once" ($w -and $s.exit -eq 0 -and $s.ms -lt 1500 -and -not $held.p.HasExited) "status after $($s.ms) ms"
  $rel = Call $id $fa 'release'; $h = MeEnd $held
  Check "$($layer): each call gets its own answer, whatever their order" ($rel.out -eq '"second"' -and $h.out -eq '"first"') "$($rel.out) $($h.out)"
  $holdLog = 'plugin method: failed plugin="{0}" method="hold" fence={1} outcome=Timeout' -f $id, $fa
  $timeouts = LogCount $holdLog
  $r = Me (MeLine $id $fa 'hold' '--timeout 900') '{}'
  Check "$($layer): the time runs out: an error, and it says that the plugin had the call" ($r.code -eq 'timeout' -and $r.exit -eq 4 -and $r.error.details.outcome -eq 'unknown' -and $r.ms -lt 4000) "after $($r.ms) ms: $($r.error.message)"
  $null = Call $id $fa 'release'
  Start-Sleep -Milliseconds 350
  Check "$($layer): a late reply leaves exactly one real timeout" ((LogCount $holdLog) -eq ($timeouts + 1)) $r.code
  $four = @(1..4 | ForEach-Object { MeStart (MeLine $id $fa 'hold' '--timeout 60000') '{}' }); Start-Sleep -Milliseconds 1500
  $fifth = Me (MeLine $id $fa 'echo') '{"text":"a"}'; $s = Me 'fence list'
  Check "$($layer): four wait, the fifth is told so, and every other command works" ($fifth.code -eq 'busy' -and $s.exit -eq 0 -and $s.ms -lt 1500) "$($fifth.error.message); fence list after $($s.ms) ms"
  foreach ($c in $four) { $c.p.Kill() }
  Check "$($layer): callers that were ended give their places back" (Until { (Call $id $fa 'echo' '{"text":"free"}').out -eq '"free"' } 5) ''
  # One place was free then; the other three calls are given up within a tenth of a second of their caller's end.
  Start-Sleep -Milliseconds 500
  Check "$($layer): disconnected callers do not add timeouts" ((LogCount $holdLog) -eq ($timeouts + 1)) ''
  $many = @(); $done = @()
  for ($n = 0; $n -lt 20; $n++) { $many += MeStart (MeLine $id $fb 'work') '{}'; while (@($many | Where-Object { -not $_.p.HasExited }).Count -ge 4) { Start-Sleep -Milliseconds 10 } }
  $done = @($many | ForEach-Object { MeEnd $_ })
  Check "$($layer): twenty calls of 30 ms, four at a time: all answered, the plugin goes on" (@($done | Where-Object { $_.out -eq '"done"' }).Count -eq 20 -and (State $id $fb)) "$(@($done | Group-Object { if ($_.out) { $_.out } else { $_.code } } | ForEach-Object { "$($_.Name) $($_.Count)" }) -join ', ')"

  Case "$($layer): fences that are not on screen"
  Pf fence roll $fa | Out-Null; Start-Sleep -Seconds 1
  $r = Call $id $fa 'echo' '{"text":"rolled"}'; Check "$($layer): a rolled-up fence answers" ($r.out -eq '"rolled"') "$($r.out) $($r.code)"
  if ($layer -eq 'web') {
    $n = LogCount 'hidden page suspended suspended=Ok|web plugin: hidden page suspended'
    $s = Until { (LogCount 'web plugin: hidden page suspended') -gt $n } 60
    $r = Call $id $fa 'echo' '{"text":"woken"}'; Check 'web: a page that was suspended is woken and answers' ($s -and $r.out -eq '"woken"') "suspended $s; $($r.out) $($r.code)"
    Check 'web: and is suspended again afterwards' (Until { (LogCount 'web plugin: hidden page suspended') -gt $n + 1 } 70) ''
  }
  Pf fence hide-all | Out-Null; Start-Sleep -Seconds 1
  $r = Call $id $fb 'echo' '{"text":"hidden"}'; Check "$($layer): a fence hidden with the others answers" ($r.out -eq '"hidden"') "$($r.out) $($r.code)"
  Pf fence show-all | Out-Null

  Case "$($layer): the plugin goes away during a call"
  $held = MeStart (MeLine $id $fa 'hold') '{}'; $null = Until { (State $id $fa).waiting } 10
  Pf settings set tools.enabled false | Out-Null
  $r = MeEnd $held; $off = Call $id $fa 'state'
  Check "$($layer): tools switched off: the call ends, and the next is told why" ($r.code -eq 'plugin_runtime_gone' -and $off.code -eq 'plugin_not_ready' -and $off.error.message -match 'switched off') "$($r.code); $($off.error.message)"
  Pf settings set tools.enabled true | Out-Null
  $null = Until { State $id $fa } 40
  if ($layer -eq 'web') { $r = Call $id $fa 'reload'; Check 'web: the page loaded again during a call: it ends' ($r.code -eq 'plugin_runtime_gone' -and (Until { State $id $fa } 20)) $r.code }
  $held = MeStart (MeLine $id $fa 'hold') '{}'; $null = Until { (State $id $fa).waiting } 10
  Pf fence delete $fa | Out-Null; $r = MeEnd $held
  Check "$($layer): the fence deleted during a call: it ends" ($r.code -eq 'plugin_runtime_gone') $r.code
  Pf fence roll $fb | Out-Null
}

Case 'PecoFence started with the fences rolled up'
PfQuit; PfStart; CloseNotice | Out-Null
foreach ($layer in 'light', 'web') { $null = Until { State "me-$layer" ('"' + $layer + ' two"') } 40; $r = Call "me-$layer" ('"' + $layer + ' two"') 'echo' '{"text":"since the start"}'; Check "$($layer): a fence that was rolled up since the start answers" ($r.out -eq '"since the start"') "$($r.out) $($r.code)"; Pf fence unroll "$layer two" | Out-Null }

Case 'plugins as tabs of one window'
foreach ($n in 'light two', 'web two') { Pf fence merge $n --into none | Out-Null }
Start-Sleep -Seconds 1
function MeTabs($when) {
  foreach ($layer in 'light', 'web') { $r = Call "me-$layer" ('"' + $layer + ' two"') 'echo' '{"text":"tab"}'; Check "$($layer): a tab answers $when" ($r.out -eq '"tab"') "$($r.out) $($r.code) $($r.error.message); shown: $((PfFence 'none').activeTab)" }
}
MeTabs 'after the merge, whichever tab shows'
PfQuit; PfStart; CloseNotice | Out-Null; Start-Sleep -Seconds 5
MeTabs 'after a start in which it was never shown'
foreach ($n in 'light two', 'web two') { Pf fence detach $n | Out-Null }; Start-Sleep -Seconds 1
$null = Until { State 'me-web' '"web two"' } 40

Case 'a handler that never comes back'
$c = MeStart (MeLine 'me-light' '"light two"' 'spin') '{}'; $r = MeEnd $c
Check 'light: the plugin is stopped at once, the call ends with an error' ($r.code -eq 'plugin_runtime_gone' -and $r.ms -lt 3000) "$($r.code) after $($r.ms) ms"
$r = Call 'me-light' '"light two"' 'state'; Check 'light: the next call is told that it stopped' ($r.code -eq 'plugin_not_ready') "$($r.error.message)"
$c = MeStart (MeLine 'me-web' '"web two"' 'spin' '--timeout 2000') '{}'; $r = MeEnd $c; $s = Me 'status'
Check 'web: the call ends when its time is over, PecoFence answers' ($r.code -eq 'timeout' -and $r.ms -lt 5000 -and $s.exit -eq 0 -and $s.ms -lt 1500) "$($r.code) after $($r.ms) ms; status after $($s.ms) ms"
Pf fence delete 'web two' | Out-Null
$lines = @(PfLogAll | Where-Object { $_ -match ' INFO .*plugin method: ' })
$said = foreach ($o in 'ValidationFailed', 'PluginError', 'PluginNotReady', 'PluginFenceMismatch', 'Timeout', 'PluginRuntimeGone') { "$o $(@($lines | Where-Object { $_ -match "plugin method: failed plugin=.*me-(light|web).* method=.* fence=.* outcome=$o" }).Count)" }
Check 'the log has one line for each call that failed, with the plugin, the method and why, and none for the others' (@($said | Where-Object { $_ -match ' 0$' }).Count -eq 0 -and @($lines | Where-Object { $_ -match 'answered' }).Count -eq 0) ($said -join ', ')
PfQuit
