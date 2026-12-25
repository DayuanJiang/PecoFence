# A stand-in player for tests/plugin-media-standin.ps1: a small window of its own that publishes
# a media session (SystemMediaTransportControls through ISystemMediaTransportControlsInterop::
# GetForWindow), as a music player does. What it publishes comes from -Fields, a JSON file read
# again whenever it changes:
#   { "title": "", "artist": "x", "album": "", "status": "Playing" }   chosen texts (status: Playing or Paused)
#   { "noprops": true }                                                  a session with nothing published
# -Ready is written after each change is published. Ends when the file -Stop exists.
param([string]$Fields = 'C:\pf\run\standin.json', [string]$Stop = 'C:\pf\run\standin.stop', [string]$Ready = 'C:\pf\run\standin.ready', [string]$Errors = 'C:\pf\run\standin-errors.txt')
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Runtime.InteropServices.WindowsRuntime;
[ComImport, Guid("ddb0472d-c911-4a1f-86d9-dc3d71a95f5a"), InterfaceType(ComInterfaceType.InterfaceIsIInspectable)]
public interface ISmtcInterop {
  [return: MarshalAs(UnmanagedType.IUnknown)] object GetForWindow(IntPtr appWindow, [In] ref Guid riid);
}
public static class SmtcStandIn {
  // The window's own SystemMediaTransportControls (riid: ISystemMediaTransportControls).
  public static object ForWindow(Type smtc, IntPtr hwnd) {
    var interop = (ISmtcInterop)WindowsRuntimeMarshal.GetActivationFactory(smtc);
    var iid = new Guid("99FA3FF4-1742-42A6-902E-087D41F965EC");
    return interop.GetForWindow(hwnd, ref iid);
  }
}
'@
[Windows.Media.SystemMediaTransportControls, Windows.Media, ContentType = WindowsRuntime] | Out-Null
[Windows.Media.MediaPlaybackStatus, Windows.Media, ContentType = WindowsRuntime] | Out-Null
[Windows.Media.MediaPlaybackType, Windows.Media, ContentType = WindowsRuntime] | Out-Null
$form = New-Object Windows.Forms.Form
$form.Text = 'PF stand-in player'; $form.Width = 320; $form.Height = 120
$form.StartPosition = 'Manual'; $form.Left = 1100; $form.Top = 500
$label = New-Object Windows.Forms.Label; $label.Dock = 'Fill'; $form.Controls.Add($label)
$form.Show()
$smtc = [Windows.Media.SystemMediaTransportControls]([SmtcStandIn]::ForWindow([Windows.Media.SystemMediaTransportControls], $form.Handle))
$smtc.IsEnabled = $true
$smtc.IsPlayEnabled = $true; $smtc.IsPauseEnabled = $true; $smtc.IsNextEnabled = $true; $smtc.IsPreviousEnabled = $true
$script:seen = ''
function Publish() {
  $raw = [IO.File]::ReadAllText($Fields)
  if ($raw -eq $script:seen) { return }
  $script:seen = $raw
  $f = $raw | ConvertFrom-Json
  if (-not $f.noprops) {
    $du = $smtc.DisplayUpdater
    $du.ClearAll()
    $du.Type = [Windows.Media.MediaPlaybackType]::Music
    $m = $du.MusicProperties
    $m.Title = "$($f.title)"; $m.Artist = "$($f.artist)"; $m.AlbumTitle = "$($f.album)"
    $du.Update()
  }
  $smtc.PlaybackStatus = [Windows.Media.MediaPlaybackStatus]"$(if ($f.status) { $f.status } else { 'Playing' })"
  $label.Text = $raw
  Set-Content $Ready (Get-Date -Format 'HH:mm:ss.fff') -Encoding ASCII
}
while (-not (Test-Path $Stop)) {
  try { if (Test-Path $Fields) { Publish } } catch { Add-Content $Errors "$_" }
  [Windows.Forms.Application]::DoEvents()
  Start-Sleep -Milliseconds 200
}
$smtc.IsEnabled = $false
$form.Close()
