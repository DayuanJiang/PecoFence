; Compile through scripts/make-windows.ps1 using the shared release payload.
#ifndef PayloadDir
  #error PayloadDir is required
#endif
#ifndef AppVersion
  #error AppVersion is required
#endif
#ifndef Repository
  #error Repository is required
#endif
#define NumericVersion Copy(AppVersion, 1, Pos('-', AppVersion + '-') - 1)
#define ProductId "DayuanJiang.PecoFence"
#define ProductName "PecoFence"
#define CurrentRunName "PecoFence"
#define LegacyRunName "openFence"
#define AppMutexNames "Local\PecoFence.SingleInstance,Local\openFence.SingleInstance"
; Integration tests compile this same script with an isolated identity. The public
; packaging command never sets TestIdentity; test installers must never be shipped.
#ifdef TestIdentity
  #define ProductId "PecoFence.InstallerTest." + TestIdentity
  #define ProductName "PecoFence Installer Test " + TestIdentity
  #define CurrentRunName ProductId
  #define LegacyRunName ProductId + ".legacy"
  #define AppMutexNames "Local\" + ProductId
#endif

[Setup]
AppId={#ProductId}
AppName={#ProductName}
AppVersion={#AppVersion}
VersionInfoVersion={#NumericVersion}
AppPublisher=Dayuan Jiang
AppPublisherURL=https://github.com/{#Repository}
AppSupportURL=https://github.com/{#Repository}/issues
AppUpdatesURL=https://github.com/{#Repository}/releases
DefaultDirName={localappdata}\Programs\{#ProductName}
DefaultGroupName={#ProductName}
PrivilegesRequired=lowest
UsePreviousAppDir=yes
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
; Windows 10 1809 (build 17763: LTSC 2019, Server 2019) and later. 1809 is the first build
; with the Composition clip the fences are drawn with (CompositionGeometricClip); PecoFence
; was tested there on a Server 2019 box (#219). The Store package stays at 2004 (build
; 19041): its manifest uses uap10 attributes, and LTSC 2019 has no Store.
MinVersion=10.0.17763
SetupIconFile=..\..\crates\app\assets\pecofence.ico
UninstallDisplayIcon={app}\pecofence.exe
OutputBaseFilename=pecofence-v{#AppVersion}-x64-setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
AppMutex={#AppMutexNames}
SetupMutex=Local\{#ProductId}.Setup
; The app/watchdog must restore desktop icons through their normal exit path (or leave them
; hidden on purpose; uninstalling then shows them again, see RestoreKeptDesktopIcons).
CloseApplications=no
RestartApplications=no

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "zh_CN"; MessagesFile: "compiler:Languages\ChineseSimplified.isl"
Name: "zh_TW"; MessagesFile: "compiler:Languages\ChineseTraditional.isl"
Name: "ja"; MessagesFile: "compiler:Languages\Japanese.isl"
Name: "ko"; MessagesFile: "compiler:Languages\Korean.isl"
Name: "de"; MessagesFile: "compiler:Languages\German.isl"
Name: "fr"; MessagesFile: "compiler:Languages\French.isl"
Name: "es"; MessagesFile: "compiler:Languages\Spanish.isl"
Name: "pt_BR"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"
Name: "ru"; MessagesFile: "compiler:Languages\Russian.isl"
Name: "it"; MessagesFile: "compiler:Languages\Italian.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
; Ticked by default, on a first installation only. Unticked, PecoFence starts with the
; statistics switched off (ApplyUsageStatsTask).
Name: "usagestats"; Description: "{cm:SendUsageStats}"; Check: IsFirstInstall

[Files]
; Explicit payload: never collect config, caches or arbitrary files from a checkout.
Source: "{#PayloadDir}\pecofence-watchdog.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#PayloadDir}\pecofence-shell.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#PayloadDir}\pecofence-cli.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#PayloadDir}\WebView2Loader.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#PayloadDir}\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#PayloadDir}\LICENSE-WebView2Loader.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#PayloadDir}\THIRD-PARTY-LICENSES.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#PayloadDir}\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#PayloadDir}\UPGRADING.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#PayloadDir}\SKILL.md"; DestDir: "{app}"; Flags: ignoreversion
; Last: an update aborted halfway (a file in use) keeps the old app, which offers it again.
Source: "{#PayloadDir}\pecofence.exe"; DestDir: "{app}"; Flags: ignoreversion

[Registry]
; 「新建栅栏」 in Windows' desktop menu, which PecoFence writes while its setting is on and takes
; away as it ends: one that a crash left goes with the uninstall. The uninstall takes these
; lines from the last to the first, so the keys above come after it.
Root: HKCU; Subkey: "Software\Classes\DesktopBackground"; Flags: dontcreatekey uninsdeletekeyifempty
Root: HKCU; Subkey: "Software\Classes\DesktopBackground\Shell"; Flags: dontcreatekey uninsdeletekeyifempty
Root: HKCU; Subkey: "Software\Classes\DesktopBackground\Shell\PecoFence.NewFence"; Flags: dontcreatekey uninsdeletekey

[Icons]
Name: "{group}\{#ProductName}"; Filename: "{app}\pecofence.exe"; WorkingDir: "{app}"
Name: "{autodesktop}\{#ProductName}"; Filename: "{app}\pecofence.exe"; WorkingDir: "{app}"; Tasks: desktopicon

[Run]
Filename: "{app}\pecofence.exe"; Description: "{cm:LaunchProgram,{#ProductName}}"; Flags: nowait postinstall skipifsilent
; The in-app updater runs setup silently and has exited: start the new version.
Filename: "{app}\pecofence.exe"; Flags: nowait; Check: RestartAfterUpdate

[CustomMessages]
en.AlreadyInstalled=PecoFence is already installed in %1. To install it in another folder, uninstall it first.
zh_CN.AlreadyInstalled=PecoFence 已经装在 %1。想换个位置，请先卸载。
zh_TW.AlreadyInstalled=PecoFence 已經安裝在 %1。想換個位置，請先解除安裝。
ja.AlreadyInstalled=PecoFence はすでに %1 にインストールされています。別のフォルダーに入れるには、先にアンインストールしてください。
ko.AlreadyInstalled=PecoFence가 이미 %1에 설치되어 있습니다. 다른 폴더에 설치하려면 먼저 제거하세요.
de.AlreadyInstalled=PecoFence ist bereits in %1 installiert. Um es in einen anderen Ordner zu installieren, deinstalliere es zuerst.
fr.AlreadyInstalled=PecoFence est déjà installé dans %1. Pour l'installer dans un autre dossier, désinstallez-le d'abord.
es.AlreadyInstalled=PecoFence ya está instalado en %1. Para instalarlo en otra carpeta, desinstálalo primero.
pt_BR.AlreadyInstalled=O PecoFence já está instalado em %1. Para instalá-lo em outra pasta, desinstale-o primeiro.
ru.AlreadyInstalled=PecoFence уже установлен в %1. Чтобы установить его в другую папку, сначала удалите его.
it.AlreadyInstalled=PecoFence è già installato in %1. Per installarlo in un’altra cartella, disinstallalo prima.
en.InvalidDestination=This folder already contains other files. Choose an empty folder, or the folder that already contains PecoFence.
zh_CN.InvalidDestination=这个文件夹里已经有别的文件了。请选一个空文件夹，或者原来放 PecoFence 的文件夹。
zh_TW.InvalidDestination=這個資料夾裡已經有其他檔案。請選一個空資料夾，或原本放 PecoFence 的資料夾。
ja.InvalidDestination=このフォルダーには別のファイルがあります。空のフォルダーか、PecoFence が入っているフォルダーを選んでください。
ko.InvalidDestination=이 폴더에는 이미 다른 파일이 있습니다. 빈 폴더나 PecoFence가 들어 있는 폴더를 선택하세요.
de.InvalidDestination=Dieser Ordner enthält bereits andere Dateien. Wähle einen leeren Ordner oder den Ordner, in dem PecoFence schon liegt.
fr.InvalidDestination=Ce dossier contient déjà d'autres fichiers. Choisissez un dossier vide ou celui qui contient déjà PecoFence.
es.InvalidDestination=Esta carpeta ya tiene otros archivos. Elige una carpeta vacía o la que ya contiene PecoFence.
pt_BR.InvalidDestination=Esta pasta já tem outros arquivos. Escolha uma pasta vazia ou a que já contém o PecoFence.
ru.InvalidDestination=В этой папке уже есть другие файлы. Выберите пустую папку или ту, где уже лежит PecoFence.
it.InvalidDestination=Questa cartella contiene già altri file. Scegli una cartella vuota o quella che contiene già PecoFence.
en.NewerVersion=A newer version of PecoFence is already installed. Uninstall it first to install this older version. Your settings and fences are kept.
zh_CN.NewerVersion=已经装了更新的 PecoFence。要装这个旧版本，请先卸载。设置和栅栏都会保留。
zh_TW.NewerVersion=已經安裝了較新的 PecoFence。要安裝這個舊版本，請先解除安裝。設定和圍欄都會保留。
ja.NewerVersion=新しいバージョンの PecoFence がインストールされています。この古いバージョンを入れるには、先にアンインストールしてください。設定とフェンスは残ります。
ko.NewerVersion=더 최신 버전의 PecoFence가 설치되어 있습니다. 이 이전 버전을 설치하려면 먼저 제거하세요. 설정과 펜스는 그대로 남습니다.
de.NewerVersion=Eine neuere Version von PecoFence ist bereits installiert. Um diese ältere Version zu installieren, deinstalliere sie zuerst. Deine Einstellungen und Bereiche bleiben erhalten.
fr.NewerVersion=Une version plus récente de PecoFence est déjà installée. Pour installer cette version plus ancienne, désinstallez-la d'abord. Vos réglages et vos groupes sont conservés.
es.NewerVersion=Ya hay una versión más reciente de PecoFence instalada. Para instalar esta versión anterior, desinstálala primero. Tus ajustes y grupos se conservan.
pt_BR.NewerVersion=Uma versão mais recente do PecoFence já está instalada. Para instalar esta versão anterior, desinstale-a primeiro. Suas configurações e grupos são mantidos.
ru.NewerVersion=Уже установлена более новая версия PecoFence. Чтобы установить старую версию, сначала удалите новую. Настройки и области сохранятся.
it.NewerVersion=È già installata una versione più recente di PecoFence. Per installare questa versione precedente, disinstalla prima quella più recente. Le impostazioni e i riquadri vengono mantenuti.
en.SendUsageStats=Send usage statistics to help improve PecoFence
zh_CN.SendUsageStats=发送使用统计，帮助改进 PecoFence
zh_TW.SendUsageStats=傳送使用統計，協助改善 PecoFence
ja.SendUsageStats=使用状況の統計を送信して PecoFence の改善に協力する
ko.SendUsageStats=사용 통계를 보내 PecoFence 개선에 참여
de.SendUsageStats=Nutzungsstatistiken senden, um PecoFence zu verbessern
fr.SendUsageStats=Envoyer des statistiques d'utilisation pour aider à améliorer PecoFence
es.SendUsageStats=Enviar estadísticas de uso para ayudar a mejorar PecoFence
pt_BR.SendUsageStats=Enviar estatísticas de uso para ajudar a melhorar o PecoFence
ru.SendUsageStats=Отправлять статистику использования, чтобы помочь улучшить PecoFence
it.SendUsageStats=Invia statistiche di utilizzo per aiutare a migliorare PecoFence

[Code]
const
  UninstallKey = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{#ProductId}_is1';
  RunKey = 'Software\Microsoft\Windows\CurrentVersion\Run';

var
  Updating, Installed, FirstInstall: Boolean;

function OpenProcess(Access: DWORD; Inherit: BOOL; Pid: DWORD): THandle;
  external 'OpenProcess@kernel32.dll stdcall';
function WaitForSingleObject(Handle: THandle; Milliseconds: DWORD): DWORD;
  external 'WaitForSingleObject@kernel32.dll stdcall';
function CloseHandle(Handle: THandle): BOOL;
  external 'CloseHandle@kernel32.dll stdcall';

function TerminateProcess(Handle: THandle; ExitCode: DWORD): BOOL;
  external 'TerminateProcess@kernel32.dll stdcall';

{ The processes that run the program file Path (a full path): how many. With EndThem each one is
  ended and its end waited for. }
function ProcessesOf(const Path: String; EndThem: Boolean): Integer;
var
  Locator, Service, Found, Process: Variant;
  I: Integer;
  Handle: THandle;
begin
  Result := 0;
  Locator := CreateOleObject('WbemScripting.SWbemLocator');
  Service := Locator.ConnectServer('.', 'root\CIMV2');
  Found := Service.ExecQuery('SELECT * FROM Win32_Process WHERE Name = ''' + ExtractFileName(Path) + '''');
  for I := 0 to Found.Count - 1 do begin
    Process := Found.ItemIndex(I);
    if not VarIsNull(Process.ExecutablePath) then
      if CompareText(Process.ExecutablePath, Path) = 0 then begin
        Result := Result + 1;
        if EndThem then begin
          Handle := OpenProcess($00100001 { SYNCHRONIZE, PROCESS_TERMINATE }, False, Process.ProcessId);
          if Handle <> 0 then begin
            TerminateProcess(Handle, 1);
            if WaitForSingleObject(Handle, 5000) = 0 then
              Log(Format('Update: process %d ended (%s)', [Integer(Process.ProcessId), Path]))
            else
              Log(Format('Update: process %d did not end (%s)', [Integer(Process.ProcessId), Path]));
            CloseHandle(Handle);
          end;
        end;
      end;
  end;
end;

{ PecoFence 0.5.6 can crash in the very last step of its exit (seen on Windows Server 2022, with a
  web plugin in a fence, when it quits for an update). Its watchdog then starts it again while this
  setup waits for its end, and the update was given up. That PecoFence is ended here, and before
  it the watchdogs, which would start it once more. Only processes of the installed copy: another
  copy (the ZIP edition) goes on. False: none was running. }
function EndRestartedApp: Boolean;
var
  Dir: String;
begin
  Result := False;
  if not RegQueryStringValue(HKCU, UninstallKey, 'InstallLocation', Dir) then
    Exit;
  Dir := AddBackslash(Dir);
  try
    if ProcessesOf(Dir + 'pecofence.exe', False) > 0 then begin
      Result := True;
      Log('Update: PecoFence ended and is running again (its watchdog starts it after a crash)');
      ProcessesOf(Dir + 'pecofence-watchdog.exe', True);
      ProcessesOf(Dir + 'pecofence.exe', True);
      ProcessesOf(Dir + 'pecofence-shell.exe', True);
    end;
  except
    Result := True;
    Log('Update: the running processes are not known: ' + GetExceptionMessage);
  end;
end;

{ /UPDATE=<pid>,<pid>...: started by PecoFence's updater, which exits right away. Wait, 30 s
  at most in all, until it, its watchdogs and its instance lock are gone, so the AppMutex
  check that follows passes and no file is in use. Every pid is opened first, so one that
  exits early cannot be reused by another process meanwhile. }
function InitializeSetup: Boolean;
var
  Pids: String;
  Comma, Count, I, Round: Integer;
  Processes: array of THandle;
  Waiting, Gone, Ended: Boolean;
begin
  { Read here: by ssPostInstall Setup has registered this installation. }
  FirstInstall := not RegKeyExists(HKCU, UninstallKey);
  Pids := ExpandConstant('{param:UPDATE|}');
  Updating := Pids <> '';
  Count := 0;
  while Pids <> '' do begin
    Comma := Pos(',', Pids);
    if Comma = 0 then
      Comma := Length(Pids) + 1;
    SetArrayLength(Processes, Count + 1);
    Processes[Count] := OpenProcess($00100000 { SYNCHRONIZE }, False, StrToIntDef(Copy(Pids, 1, Comma - 1), 0));
    if Processes[Count] <> 0 then
      Count := Count + 1;
    Delete(Pids, 1, Comma);
  end;
  if Updating then begin
    Ended := False;
    for Round := 0 to 300 do begin
      Waiting := CheckForMutexes('{#AppMutexNames}');
      for I := 0 to Count - 1 do
        if WaitForSingleObject(Processes[I], 0) <> 0 then
          Waiting := True;
      { The first process is the PecoFence that started this setup. }
      Gone := True;
      if Count > 0 then
        Gone := WaitForSingleObject(Processes[0], 0) = 0;
      if Waiting and Gone and not Ended then
        Ended := EndRestartedApp;
      if not Waiting or (Round = 300) then begin
        Log(Format('Update: waited %d ms for PecoFence to exit', [Round * 100]));
        Break;
      end;
      Sleep(100);
    end;
  end;
  for I := 0 to Count - 1 do
    CloseHandle(Processes[I]);
  Result := True;
end;

{ The usage statistics task is offered on a first installation only: an upgrade, also a silent
  one, leaves the setting as it is. }
function IsFirstInstall: Boolean;
begin
  Result := FirstInstall;
end;

{ First installation: the usage statistics box decides. PecoFence's configuration may not
  exist yet, so an unticked box leaves a file: PecoFence finds it at its next start, switches
  the statistics off and deletes it (AppState::load in crates/app/src/state.rs). A ticked box
  removes the file that an earlier installation which never ran may have left. Test installers
  leave the developer's own PecoFence alone and only log the unticked box. }
procedure ApplyUsageStatsTask;
var
  Marker: String;
  Unticked: Boolean;
begin
  Marker := ExpandConstant('{localappdata}\PecoFence\usage.off');
  Unticked := not WizardIsTaskSelected('usagestats');
#ifdef TestIdentity
  if Unticked then
    Log('Test identity: would write ' + Marker);
#else
  if not Unticked then
    DeleteFile(Marker)
  else if ForceDirectories(ExtractFileDir(Marker)) and SaveStringToFile(Marker, '', False) then
    Log('Usage statistics unticked: wrote ' + Marker)
  else
    Log('Usage statistics unticked: could not write ' + Marker);
#endif
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssPostInstall then begin
    Installed := True;
    if FirstInstall then
      ApplyUsageStatsTask;
  end;
end;

{ Test installers carry the real app: they log the restart instead of running it. }
function StartApp(const Executable: String): Boolean;
#ifndef TestIdentity
var
  Code: Integer;
#endif
begin
#ifdef TestIdentity
  Log('Test identity: would start ' + Executable);
  Result := False;
#else
  Result := ExecAsOriginalUser(Executable, '', '', SW_SHOWNORMAL, ewNoWait, Code);
#endif
end;

function RestartAfterUpdate: Boolean;
begin
  Result := Updating;
#ifdef TestIdentity
  if Result then
    StartApp(ExpandConstant('{app}\pecofence.exe'));
  Result := False;
#endif
end;

{ An update that failed or was cancelled must not leave the user without PecoFence (unless it
  never exited: then it is still running). }
procedure DeinitializeSetup;
var
  PreviousDir: String;
begin
  if Updating and not Installed and not CheckForMutexes('{#AppMutexNames}') and
    RegQueryStringValue(HKCU, UninstallKey, 'InstallLocation', PreviousDir) and
    FileExists(AddBackslash(PreviousDir) + 'pecofence.exe') then
    StartApp(AddBackslash(PreviousDir) + 'pecofence.exe');
end;

function SameDirectory(const Left, Right: String): Boolean;
begin
  Result := CompareText(RemoveBackslashUnlessRoot(ExpandFileName(Left)),
    RemoveBackslashUnlessRoot(ExpandFileName(Right))) = 0;
end;

function DirectoryHasEntries(const Path: String): Boolean;
var
  Entry: TFindRec;
begin
  Result := False;
  if FindFirst(AddBackslash(Path) + '*', Entry) then begin
    try
      repeat
        if (Entry.Name <> '.') and (Entry.Name <> '..') then begin
          Result := True;
          Break;
        end;
      until not FindNext(Entry);
    finally
      FindClose(Entry);
    end;
  end;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  PreviousDir, PreviousVersion: String;
  PreviousNumber, NewNumber: Int64;
begin
  Result := '';
  { A registration whose folder was deleted by hand no longer pins the location. }
  if RegQueryStringValue(HKCU, UninstallKey, 'InstallLocation', PreviousDir) and
    DirExists(PreviousDir) then begin
    if not SameDirectory(PreviousDir, ExpandConstant('{app}')) then begin
      Result := FmtMessage(CustomMessage('AlreadyInstalled'), [RemoveBackslashUnlessRoot(PreviousDir)]);
      Exit;
    end;
    if RegQueryStringValue(HKCU, UninstallKey, 'DisplayVersion', PreviousVersion) then begin
      { Compare the numeric release version; prerelease suffixes do not affect ordering. }
      if Pos('-', PreviousVersion) > 0 then
        PreviousVersion := Copy(PreviousVersion, 1, Pos('-', PreviousVersion) - 1);
      if StrToVersion(PreviousVersion, PreviousNumber) and
        StrToVersion('{#NumericVersion}', NewNumber) then
        if ComparePackedVersion(PreviousNumber, NewNumber) > 0 then
          Result := CustomMessage('NewerVersion');
    end;
  end else if DirectoryHasEntries(ExpandConstant('{app}')) and
    not FileExists(ExpandConstant('{app}\pecofence.exe')) then
    { A folder the ZIP was extracted into is upgraded in place; unrelated files are not. }
    Result := CustomMessage('InvalidDestination');
end;

procedure RemoveOwnedStartupValue(const Name: String);
var
  Command, Executable: String;
begin
  Executable := ExpandConstant('{app}\pecofence.exe');
  if RegQueryStringValue(HKCU, RunKey, Name, Command) then
    if (CompareText(Trim(Command), Executable) = 0) or
      (CompareText(Trim(Command), '"' + Executable + '"') = 0) then
      RegDeleteValue(HKCU, RunKey, Name);
end;

{ "Keep Windows desktop icons hidden" left them hidden when PecoFence closed for setup. The
  watchdog, given no process to wait for, shows them again and removes the kept marker. Test
  installers leave the developer's own desktop alone. }
procedure RestoreKeptDesktopIcons;
var
  Kept: String;
  ResultCode: Integer;
begin
#ifndef TestIdentity
  Kept := ExpandConstant('{localappdata}\PecoFence\icons-hidden.kept');
  if FileExists(Kept) then
    Exec(ExpandConstant('{app}\pecofence-watchdog.exe'), '0 "' + Kept + '"', '', SW_HIDE,
      ewWaitUntilTerminated, ResultCode);
#endif
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usUninstall then
    RestoreKeptDesktopIcons;
  if CurUninstallStep = usPostUninstall then begin
    RemoveOwnedStartupValue('{#CurrentRunName}');
    RemoveOwnedStartupValue('{#LegacyRunName}');
  end;
  if CurUninstallStep = usDone then
    Log('PecoFence uninstall cleanup completed');
end;
