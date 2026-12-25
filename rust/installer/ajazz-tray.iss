; Setup program of the experimental Rust tray for Windows x64.
;
; It installs into the folder of the regular AJAZZ Battery Tray, which
; needs administrator rights, and then removes the regular app with that
; app's own uninstaller. Settings and history of the regular app stay.
;
; Build it with Inno Setup 6 after "cargo build -p ajazz-tray --release":
;   ISCC.exe /DAppVersion=1.2.3 installer\ajazz-tray.iss
#ifndef AppVersion
  #error Give the version, for example /DAppVersion=1.2.3
#endif
#define AppName "AJAZZ Battery Tray (Rust experiment)"
#define AppExe "ajazz-tray.exe"

[Setup]
AppId={{F8E57D16-CCDC-4F96-B239-F428A9A843FC}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher=iSentinel
AppPublisherURL=https://github.com/iSentinel/AJAZZ-Battery-Tray
AppSupportURL=https://github.com/iSentinel/AJAZZ-Battery-Tray/issues
DefaultDirName={autopf}\AJAZZ Battery Tray
; The folder is expected to be there already.
DirExistsWarning=no
DisableProgramGroupPage=yes
PrivilegesRequired=admin
; The lock file and the start-up entry belong to the user who agrees to
; the administrator question. With the password of another account the
; lock is not seen; Windows then still refuses to replace a running file.
UsedUserAreasWarning=no
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\target\installer
#ifdef TestGap
; Made for Test-Installer.ps1 only, never given to users.
OutputBaseFilename=test-gap-setup
#else
OutputBaseFilename=ajazz-rust-setup-windows-x64
#endif
SetupIconFile=..\crates\ajazz-tray\assets\ajazz-tray.ico
UninstallDisplayIcon={app}\{#AppExe}
UninstallDisplayName={#AppName}
WizardStyle=modern
Compression=lzma2
SolidCompression=yes
; A running copy must be closed with "Exit", which gives the dock its
; clock back. So setup asks for that instead of closing the program.
CloseApplications=no

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "ru"; MessagesFile: "compiler:Languages\Russian.isl"
Name: "uk"; MessagesFile: "compiler:Languages\Ukrainian.isl"

[CustomMessages]
en.StillRunning=AJAZZ Battery Tray is running. Choose "Exit" in the menu of its tray icon, then try again.
ru.StillRunning=AJAZZ Battery Tray сейчас работает. Выберите «Выход» в меню значка и повторите.
uk.StillRunning=AJAZZ Battery Tray зараз працює. Виберіть «Вихід» у меню значка та повторіть.
en.Replaces=The regular version of AJAZZ Battery Tray will be removed. Its settings stay.
ru.Replaces=Обычная версия AJAZZ Battery Tray будет удалена. Её настройки останутся.
uk.Replaces=Звичайну версію AJAZZ Battery Tray буде видалено. Її налаштування залишаться.
en.NotRemoved=The regular version of AJAZZ Battery Tray could not be removed. Remove it in the Windows settings under "Apps".
ru.NotRemoved=Не удалось удалить обычную версию AJAZZ Battery Tray. Удалите её в «Приложениях» Windows.
uk.NotRemoved=Не вдалося видалити звичайну версію AJAZZ Battery Tray. Видаліть її в «Програмах» Windows.

[Files]
Source: "..\target\release\{#AppExe}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\crates\ajazz-tray\README.md"; DestDir: "{app}"; DestName: "README-tray.md"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\crates\ajazz-core\fonts\OFL.txt"; DestDir: "{app}"; DestName: "LICENSE-Inter-font.txt"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#AppExe}"

[Run]
Filename: "{app}\{#AppExe}"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall skipifsilent

[Code]
const
  { The entry the program makes for "Start with Windows". }
  RunKey = 'Software\Microsoft\Windows\CurrentVersion\Run';
  RunValue = 'AJAZZBatteryTrayRust';
  { The regular app: its entry under "Apps", its start-up entry, and the
    name it holds while it runs, so that only one copy runs. }
  RegularKey = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{9829045F-37F0-4AC3-ACBD-1B5E4129A179}_is1';
  RegularRunValue = 'AJAZZBatteryTray';
  RegularMutex = 'Local\AJAZZBatteryTray_AJ179_APEX';

var
  { Whether setup holds the name of the regular app. }
  RegularHeld: Boolean;
  { The lock file of the program while setup holds it. }
  Lock: TFileStream;

{ The installed program file. }
function ProgramFile: String;
begin
  Result := ExpandConstant('{app}\{#AppExe}');
end;

{ Take the lock file that the running program holds (see single.rs).
  Nobody else can open the file then, so the program cannot start until
  the lock is given back. Returns False while the program runs. }
function TakeLock: Boolean;
var
  Folder, Name: String;
begin
  if Lock = nil then
  begin
    Folder := ExpandConstant('{userappdata}\ajazz-tray');
    Name := Folder + '\running.lock';
    ForceDirectories(Folder);
    if not FileExists(Name) then
      SaveStringToFile(Name, '', False);
    try
      Lock := TFileStream.Create(Name, fmOpenReadWrite or fmShareExclusive);
    except
      Lock := nil;
    end;
  end;
  Result := Lock <> nil;
end;

{ Let the program start again. Windows does the same when setup ends in
  any other way. }
procedure GiveLockBack;
begin
  if Lock <> nil then
    Lock.Free;
  Lock := nil;
end;

{ Whether the regular app is installed. }
function RegularInstalled: Boolean;
begin
  Result := RegKeyExists(HKLM, RegularKey);
end;

{ Keep the regular app from starting until setup ends. Returns False
  while it runs. }
function HoldRegularApp: Boolean;
begin
  if RegularInstalled and not RegularHeld then
    if not CheckForMutexes(RegularMutex) then
    begin
      CreateMutex(RegularMutex);
      RegularHeld := True;
    end;
  Result := RegularHeld or not RegularInstalled;
end;

{ When the regular app started with Windows, start this program instead.
  Folder is where the regular app was. }
procedure TakeOverStart(Folder: String);
var
  Command: String;
begin
  if RegQueryStringValue(HKCU, RunKey, RegularRunValue, Command) then
    if CompareText(Command, '"' + AddBackslash(Folder) + 'AJAZZBatteryTray.exe"') = 0 then
    begin
      RegWriteStringValue(HKCU, RunKey, RunValue, '"' + ProgramFile + '"');
      RegDeleteValue(HKCU, RunKey, RegularRunValue);
    end;
end;

{ Remove the regular app with its own uninstaller, if it is installed. }
procedure RemoveRegularApp;
var
  Folder, Remover: String;
  Code, Waited: Integer;
begin
  if not RegQueryStringValue(HKLM, RegularKey, 'UninstallString', Remover) then
    Exit;
  RegQueryStringValue(HKLM, RegularKey, 'InstallLocation', Folder);
  Exec(RemoveQuotes(Remover), '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART', '',
    SW_HIDE, ewWaitUntilTerminated, Code);
  { The uninstaller may go on in a copy of itself: wait up to 30 s. }
  Waited := 0;
  while RegularInstalled and (Waited < 300) do
  begin
    Sleep(100);
    Waited := Waited + 1;
  end;
  if RegularInstalled then
    SuppressibleMsgBox(CustomMessage('NotRemoved'), mbError, MB_OK, IDOK)
  else
    TakeOverStart(Folder);
end;

{ The text of the page before the installation. }
function UpdateReadyMemo(Space, NewLine, MemoUserInfoInfo, MemoDirInfo, MemoTypeInfo,
  MemoComponentsInfo, MemoGroupInfo, MemoTasksInfo: String): String;
begin
  Result := MemoDirInfo;
  if RegularInstalled then
    Result := Result + NewLine + NewLine + CustomMessage('Replaces');
end;

#ifdef TestGap
{ Only in the setup made for Test-Installer.ps1: wait between taking the
  lock and touching the program, for as long as the test's file exists. }
procedure WaitForTest;
var
  Name: String;
begin
  Name := GetEnv('AJAZZ_SETUP_TEST_GAP');
  if Name = '' then
    Exit;
  SaveStringToFile(Name + '.reached', '', False);
  while FileExists(Name) do
    Sleep(100);
end;
#endif

{ Called before files are copied; a text stops the installation. }
function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  if HoldRegularApp and TakeLock then
    Result := ''
  else
    Result := CustomMessage('StillRunning');
end;

{ The regular app goes once every file is in its place. The lock is given
  back before the last page offers to start the program. }
procedure CurStepChanged(CurStep: TSetupStep);
begin
#ifdef TestGap
  if CurStep = ssInstall then
    WaitForTest;
#endif
  if CurStep = ssPostInstall then
  begin
    RemoveRegularApp;
    GiveLockBack;
  end;
end;

{ Called before anything is removed; False stops the removal. The lock
  is kept until the program is gone. }
function InitializeUninstall: Boolean;
begin
  Result := TakeLock;
  if not Result then
    SuppressibleMsgBox(CustomMessage('StillRunning'), mbError, MB_OK, IDOK);
end;

{ Remove the start-up entry together with the program, but only when it
  starts this copy. Settings and history stay. }
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Command: String;
begin
  if CurUninstallStep = usPostUninstall then
    GiveLockBack;
  if CurUninstallStep <> usUninstall then
    Exit;
#ifdef TestGap
  WaitForTest;
#endif
  if RegQueryStringValue(HKCU, RunKey, RunValue, Command) then
    if CompareText(Command, '"' + ProgramFile + '"') = 0 then
      RegDeleteValue(HKCU, RunKey, RunValue);
end;
