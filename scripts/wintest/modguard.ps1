# The module guard: no code of another program runs inside pecofence.exe. The modules of every
# running pecofence.exe are listed after each start, at each check, at the end of each case, at
# each quit and at the end of the job. Other programs' menu extensions and property pages belong
# in pecofence-shell.exe, which is not looked at. A module is let in when it is
#   PecoFence's:  its file is in the folder of that pecofence.exe;
#   Windows' own: its file is under %SystemRoot% and Windows says that its signature (its own or
#                 the one of a catalog, as most of Windows' files have) is valid and the signer's
#                 name begins with "Microsoft". The path comes first: a file elsewhere is never
#                 Windows' own, whoever signed it (PowerToys' menu extension is Microsoft's and
#                 a finding). "Microsoft Windows Hardware Compatibility Publisher" does not
#                 count: that name signs other makers' drivers;
#   on the list:  $ModLetIn below, each with its reason, and the input methods registered with
#                 Windows.
# Every other module is a finding and fails the job. A finding names the module, its company
# and its signer, the case and the look at which it was first seen (the operation of the steps
# just before it) and, where PecoFence's own log tells ("shell extension loaded module=X by=Y",
# written for item menus, launches, cut and copy), the operation that loaded it. All modules
# that are neither PecoFence's nor Windows' go to logs\modules.tsv of the job, with the verdict.
#   run.sh --var ModGuard=0 ...    no module guard
# A steps file that brings another program's code into pecofence.exe on purpose says why in
# $PfAllowModules: the findings are still written down, the job does not fail on them.
if (-not (Get-Variable ModGuard -ErrorAction SilentlyContinue)) { $ModGuard = 1 }
$ModGuard = [int]$ModGuard
$PfAllowModules = ''
$script:ModSeen = @{}
# Path (a regular expression) and the reason a module from there may be in pecofence.exe.
$ModLetIn = @(
  @('\\Microsoft\\EdgeWebView\\Application\\', 'the WebView2 runtime''s client library: the settings page and web plugins run on it'),
  @('\\System32\\DriverStore\\FileRepository\\', 'the graphics driver''s own libraries, which Direct3D loads'),
  @('\\Windows Defender\\', 'Windows Defender, the antivirus of the box: Windows calls its scan interface for files that come from elsewhere'),
  # C:\Windows\System32\nvspcap64.dll, signed by "NVIDIA Corporation" (not by Microsoft, so the rule for Windows' own
  # files does not take it): the capture library of NVIDIA's overlay. The overlay puts it into every program that draws
  # with Direct3D, a released 0.5.5 on the same PC has it too, and it has no part in menus, dialogs or file operations,
  # which are what the shell helper keeps out of pecofence.exe. Met on the home PC (RTX 4070, 2026-12-07).
  @('\\System32\\nvspcap64\.dll$', 'the capture library of NVIDIA''s overlay, which the overlay puts into every program that draws with Direct3D')
)
# The input methods registered with Windows (text services: HKLM\SOFTWARE\Microsoft\CTF\TIP): an
# input method loads into every program that takes text. Their folders outside %SystemRoot%,
# lower case (one inside is judged as Windows' own or not at all).
$script:ModIme = @(Get-ChildItem 'HKLM:\SOFTWARE\Microsoft\CTF\TIP' -ErrorAction SilentlyContinue | ForEach-Object {
  $dll = (Get-ItemProperty "HKLM:\SOFTWARE\Classes\CLSID\$($_.PSChildName)\InprocServer32" -ErrorAction SilentlyContinue).'(default)'
  if ($dll) { (Split-Path ([Environment]::ExpandEnvironmentVariables($dll.Trim('"')))).ToLowerInvariant() }
} | Where-Object { $_ -and $_ -notlike "$($env:SystemRoot.ToLowerInvariant())\*" } | Sort-Object -Unique)

# A look must cost next to nothing, since it comes at every check: one call per process lists
# the modules' addresses, and only an address that was not there at the look before is asked
# for its file.
Add-Type @'
using System; using System.Collections.Generic; using System.Diagnostics; using System.Runtime.InteropServices; using System.Text;
public static class PfMods {
  [DllImport("kernel32.dll")] static extern IntPtr OpenProcess(int access, bool inherit, int pid);
  [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
  [DllImport("psapi.dll")] static extern bool EnumProcessModulesEx(IntPtr p, [Out] IntPtr[] mods, int cb, out int needed, int filter);
  [DllImport("psapi.dll", CharSet = CharSet.Unicode)] static extern int GetModuleFileNameExW(IntPtr p, IntPtr mod, StringBuilder name, int size);
  static Dictionary<int, HashSet<IntPtr>> had = new Dictionary<int, HashSet<IntPtr>>();
  // The modules that came into the running processes of that name since the last call, each
  // as "the process' file|the module's file".
  public static string[] Came(string name) {
    var found = new List<string>();
    foreach (var proc in Process.GetProcessesByName(name)) {
      IntPtr p = OpenProcess(0x0410, false, proc.Id);
      if (p == IntPtr.Zero) continue;
      try {
        var mods = new IntPtr[4096]; int needed;
        if (!EnumProcessModulesEx(p, mods, mods.Length * IntPtr.Size, out needed, 3)) continue;
        int n = Math.Min(needed / IntPtr.Size, mods.Length);
        HashSet<IntPtr> before; had.TryGetValue(proc.Id, out before);
        var now = new HashSet<IntPtr>(); string exe = "";
        for (int i = 0; i < n; i++) {
          now.Add(mods[i]);
          if (i > 0 && before != null && before.Contains(mods[i])) continue;
          var sb = new StringBuilder(1024);
          if (GetModuleFileNameExW(p, mods[i], sb, sb.Capacity) == 0) continue;
          if (i == 0) { exe = sb.ToString(); continue; }
          found.Add(exe + "|" + sb);
        }
        had[proc.Id] = now;
      } finally { CloseHandle(p); proc.Dispose(); }
    }
    return found.ToArray();
  }
}
'@

function ModSigner([string]$file) {
  try { $s = Get-AuthenticodeSignature -LiteralPath $file } catch { return 'unreadable' }
  if (-not $s.SignerCertificate) { return 'not signed' }
  $cn = $s.SignerCertificate.Subject -replace '^.*?CN="?([^",]+).*$', '$1'
  if ("$($s.Status)" -ne 'Valid') { return "$cn (signature $($s.Status))" }
  return $cn
}
# Writes down the modules that are new in any running pecofence.exe. Who they belong to is
# judged at the end of the job (a signature takes 10 ms and more to check).
function ModLook([string]$when = '') {
  if ($ModGuard -le 0) { return }
  try {
    foreach ($row in [PfMods]::Came('pecofence')) {
      $exe, $f = $row -split '\|', 2
      $k = $f.ToLowerInvariant()
      if ($script:ModSeen.ContainsKey($k)) { continue }
      $script:ModSeen[$k] = [pscustomobject]@{ path = $f; exe = $exe; case = $script:PfCase; when = $when; n = $script:ModSeen.Count }
      if ([IO.Path]::GetDirectoryName($f) -ne [IO.Path]::GetDirectoryName($exe) -and $f -notlike "$env:SystemRoot\*") {
        Log "module guard: $f came into pecofence.exe, first seen at $when of case '$($script:PfCase)'"
      }
    }
  } catch { Log "module guard: a look failed: $_" }
}
function ModGuardCheck() {
  if ($ModGuard -le 0) { return }
  ModLook 'the end of the job'
  if ($script:ModSeen.Count -eq 0) { Log 'module guard: no pecofence.exe ran at any look of this job'; return }
  # What PecoFence's own log says loaded a module (the helper's lines say in=helper: not ours).
  $by = @{}
  foreach ($l in @(PfLogAll | Where-Object { $_ -match 'shell extension loaded' -and $_ -notmatch ' in="?helper' })) {
    if ($l -match 'module="?([^" ]+)"? by="?(\w+)') { $n = $Matches[1].ToLowerInvariant(); if ("$($by[$n])" -notmatch $Matches[2]) { $by[$n] = ("$($by[$n]) $($Matches[2])").Trim() } }
  }
  $rows = @(); $windows = 0
  foreach ($m in @($script:ModSeen.Values | Sort-Object n)) {
    $f = $m.path; $dir = [IO.Path]::GetDirectoryName($f)
    if ($dir -eq [IO.Path]::GetDirectoryName($m.exe)) { continue }
    $signer = ModSigner $f
    if ($f -like "$env:SystemRoot\*" -and $signer -match '^Microsoft ' -and $signer -notmatch 'Hardware Compatibility|\(signature ') { $windows++; continue }
    $company = ''
    try { $company = "$([Diagnostics.FileVersionInfo]::GetVersionInfo($f).CompanyName)".Trim() } catch { }
    $why = @($ModLetIn | Where-Object { $f -match $_[0] } | ForEach-Object { $_[1] }) | Select-Object -First 1
    if (-not $why -and $script:ModIme -contains $dir.ToLowerInvariant()) { $why = 'an input method registered with Windows' }
    $name = [IO.Path]::GetFileName($f)
    $op = $by[$name.ToLowerInvariant()]
    $rows += [pscustomobject]@{ verdict = $(if ($why) { "let in: $why" } else { 'finding' }); name = $name; company = $company; signer = $signer
      case = $m.case; when = $m.when; operation = $(if ($op) { $op } else { 'not named by PecoFence''s log' }); path = $f }
  }
  New-Item -ItemType Directory -Force "$PfRun\logs" | Out-Null
  @($rows | ForEach-Object { "$($_.verdict)`t$($_.name)`t$($_.company)`t$($_.signer)`t$($_.case)`t$($_.when)`t$($_.operation)`t$($_.path)" }) | Set-Content "$PfRun\logs\modules.tsv" -Encoding UTF8
  foreach ($r in @($rows | Where-Object { $_.verdict -ne 'finding' })) { Log "module guard: $($r.name) [$($r.company); signed by $($r.signer)] is $($r.verdict)" }
  $found = @($rows | Where-Object { $_.verdict -eq 'finding' })
  $text = @($found | ForEach-Object { "$($_.name) [$($_.company); signed by $($_.signer)] first seen at $($_.when) of case '$($_.case)'; loaded by: $($_.operation)" })
  foreach ($t in $text) { Log "module guard finding: $t" }
  Log "module guard: $($script:ModSeen.Count) modules seen in pecofence.exe, $windows of them Windows' own, $($rows.Count - $found.Count) let in by the list, $($found.Count) findings"
  if ($PfAllowModules) { Log "module guard: findings do not fail this job: $PfAllowModules"; return }
  Check "no other program's module is loaded in pecofence.exe ($($script:ModSeen.Count) modules seen)" ($found.Count -eq 0) ("$($found.Count) findings; " + (($text | Select-Object -First 5) -join ' | '))
}
