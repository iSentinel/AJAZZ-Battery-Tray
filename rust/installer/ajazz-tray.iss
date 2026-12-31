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
; The name the program gives Windows with its notifications. The same one
; is in src/shell/system_windows.rs.
#define NotificationId "iSentinel.AjazzBatteryTray.Rust"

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
; The lock file and the start-up entry are those of the user who starts
; setup; see SameAccount for the case that this is not so.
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
; Setup closes the program in its own way, see CloseProgram: that gives
; the dock its clock back.
CloseApplications=no

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "ru"; MessagesFile: "compiler:Languages\Russian.isl"
Name: "uk"; MessagesFile: "compiler:Languages\Ukrainian.isl"

[CustomMessages]
en.StillRunning=AJAZZ Battery Tray is running and could not be closed. Choose "Exit" in the menu of its tray icon, then try again.
ru.StillRunning=AJAZZ Battery Tray работает, и закрыть программу не удалось. Выберите «Выход» в меню значка и повторите.
uk.StillRunning=AJAZZ Battery Tray працює, і закрити програму не вдалося. Виберіть «Вихід» у меню значка та повторіть.
en.Closes=If AJAZZ Battery Tray is running, setup closes it.
ru.Closes=Если AJAZZ Battery Tray сейчас работает, установщик закроет программу.
uk.Closes=Якщо AJAZZ Battery Tray зараз працює, установник закриє програму.
en.Replaces=The regular version of AJAZZ Battery Tray will be removed. Its settings stay.
ru.Replaces=Обычная версия AJAZZ Battery Tray будет удалена. Её настройки останутся.
uk.Replaces=Звичайну версію AJAZZ Battery Tray буде видалено. Її налаштування залишаться.
en.NotRemoved=The regular version of AJAZZ Battery Tray could not be removed. Both versions are installed now. Do not run them at the same time. Start this setup again, or remove the regular version in the Windows settings under "Apps".
ru.NotRemoved=Не удалось удалить обычную версию AJAZZ Battery Tray. Сейчас установлены обе версии. Не запускайте их одновременно. Запустите эту установку ещё раз или удалите обычную версию в «Приложениях» Windows.
uk.NotRemoved=Не вдалося видалити звичайну версію AJAZZ Battery Tray. Зараз встановлено обидві версії. Не запускайте їх одночасно. Запустіть це встановлення ще раз або видаліть звичайну версію в «Програмах» Windows.
en.NoStart=AJAZZ Battery Tray is installed, but it could not be set to start with Windows. Turn on "Start with Windows" in the window of the program.
ru.NoStart=Программа AJAZZ Battery Tray установлена, но включить её запуск вместе с Windows не удалось. Включите «Запускать вместе с Windows» в окне программы.
uk.NoStart=Програму AJAZZ Battery Tray встановлено, але ввімкнути її запуск разом із Windows не вдалося. Увімкніть «Запускати разом із Windows» у вікні програми.
en.OtherAccount=Setup runs with the rights of another Windows account, so it cannot replace the regular version for you. Remove the regular version in the Windows settings under "Apps", then start this setup again.
ru.OtherAccount=Установка запущена с правами другой учётной записи Windows, поэтому не может заменить обычную версию для вас. Удалите обычную версию в «Приложениях» Windows и запустите эту установку снова.
uk.OtherAccount=Встановлення запущено з правами іншого облікового запису Windows, тому не може замінити звичайну версію для вас. Видаліть звичайну версію в «Програмах» Windows і запустіть це встановлення знову.

[Files]
Source: "..\target\release\{#AppExe}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\crates\ajazz-tray\README.md"; DestDir: "{app}"; DestName: "README-tray.md"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\crates\ajazz-core\fonts\OFL.txt"; DestDir: "{app}"; DestName: "LICENSE-Inter-font.txt"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#AppExe}"; AppUserModelID: "{#NotificationId}"

; The sender Windows shows above the notifications of the program.
[Registry]
Root: HKLM; Subkey: "Software\Classes\AppUserModelId\{#NotificationId}"; ValueType: string; ValueName: "DisplayName"; ValueData: "AJAZZ Battery Tray"; Flags: uninsdeletekey

[Run]
Filename: "{app}\{#AppExe}"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall skipifsilent; Check: RegularGone

[Code]
const
  { The entry the program makes for "Start with Windows". }
  RunKey = 'Software\Microsoft\Windows\CurrentVersion\Run';
  RunValue = 'AJAZZBatteryTrayRust';
  { Seconds the program gets to close by itself (it needs 15 at most, see
    closing.rs), and seconds until Windows has ended a program. }
  CloseSeconds = 20;
  EndSeconds = 5;
  { The regular app: its entry under "Apps" and its start-up entry. }
  RegularKey = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{9829045F-37F0-4AC3-ACBD-1B5E4129A179}_is1';
  RegularRunValue = 'AJAZZBatteryTray';
  { The exit code when the regular app could not be removed. }
  NotRemovedCode = 20;
  { The exit code when this program does not start with Windows although
    the regular app did. }
  NoStartCode = 21;
  { Values for CreateFile, with the meaning Windows gives them. }
  GenericReadWrite = $C0000000;
  FileShareDelete = 4;
  OpenExisting = 3;
  NoHandle = -1;
  { Values for WTSQuerySessionInformation, likewise. }
  CurrentSession = -1;
  SessionUser = 5;
  SessionDomain = 7;

var
  { The open program file of the regular app, or NoHandle. }
  Regular: Integer;
  { See GetCustomSetupExitCode. }
  EndCode: Integer;
  { The lock file of the program while setup holds it. }
  Lock: TFileStream;

function CreateFile(Name: String; Access, Share: Cardinal; Security: Integer;
  Creation, Flags: Cardinal; Template: Integer): Integer;
external 'CreateFileW@kernel32.dll stdcall';

function CloseHandle(Handle: Integer): Boolean;
external 'CloseHandle@kernel32.dll stdcall';

function WTSQuerySessionInformation(Server, Session, Kind: Integer;
  var Buffer, Bytes: Cardinal): Boolean;
external 'WTSQuerySessionInformationW@wtsapi32.dll stdcall';

procedure WTSFreeMemory(Buffer: Cardinal);
external 'WTSFreeMemory@wtsapi32.dll stdcall';

function CopyText(Target: String; Source: Cardinal; Size: Integer): Cardinal;
external 'lstrcpynW@kernel32.dll stdcall';

{ Called first. }
function InitializeSetup: Boolean;
begin
  Regular := NoHandle;
  Result := True;
end;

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

{ For the last page: starting this program next to the regular app would
  make both ask the same dock. }
function RegularGone: Boolean;
begin
  Result := not RegularInstalled;
end;

{ The program file of the regular app. }
function RegularFile: String;
var
  Folder: String;
begin
  RegQueryStringValue(HKLM, RegularKey, 'InstallLocation', Folder);
  Result := AddBackslash(Folder) + 'AJAZZBatteryTray.exe';
end;

{ Open a program file so that nobody can start it, in no session of this
  computer, but its uninstaller can still delete it. Windows does this in
  one step and refuses it (NoHandle) while the program runs. }
function HoldProgram(Name: String): Integer;
begin
  Result := CreateFile(Name, GenericReadWrite, FileShareDelete, 0, OpenExisting, 0, 0);
end;

{ Whether a program file is in use, for example by another user. }
function InUse(Name: String): Boolean;
var
  Handle: Integer;
begin
  Result := False;
  if not FileExists(Name) then
    Exit;
  Handle := HoldProgram(Name);
  Result := Handle = NoHandle;
  if not Result then
    CloseHandle(Handle);
end;

{ Keep the regular app from starting until it is removed. Returns False
  while it runs. }
function HoldRegularApp: Boolean;
begin
  if (Regular = NoHandle) and RegularInstalled and FileExists(RegularFile) then
  begin
    Regular := HoldProgram(RegularFile);
    Result := Regular <> NoHandle;
  end
  else
    Result := True;
end;

{ Let go of the program file of the regular app. }
procedure ReleaseRegularApp;
begin
  if Regular <> NoHandle then
    CloseHandle(Regular);
  Regular := NoHandle;
end;

{ What Windows knows about the user signed in to the session setup runs
  in, for example the name; empty when Windows does not tell. }
function SessionText(Kind: Integer): String;
var
  Buffer, Bytes: Cardinal;
begin
  Result := '';
  if not WTSQuerySessionInformation(0, CurrentSession, Kind, Buffer, Bytes) then
    Exit;
  if Buffer = 0 then
    Exit;
  { Two bytes for each letter, and an empty one at the end. }
  if Bytes > 2 then
  begin
    Result := StringOfChar(' ', Bytes div 2);
    CopyText(Result, Buffer, Bytes div 2);
    SetLength(Result, Bytes div 2 - 1);
  end;
  WTSFreeMemory(Buffer);
end;

{ Whether setup has the rights of the user who is signed in. After the
  password of another account it sees the settings, the start-up entry and
  the programs of that account. False also when this cannot be found out. }
function SameAccount: Boolean;
var
  User: String;
begin
  User := SessionText(SessionUser);
  Result := (User <> '') and (CompareText(User, GetUserNameString) = 0) and
    (CompareText(SessionText(SessionDomain), GetEnv('USERDOMAIN')) = 0);
end;

{ Try up to the given number of seconds to get hold of this program.
  Returns False when it still runs then. Request is a file that asks the
  program to close, or empty. It is written again every second, because a
  program that is just starting removes a request as an old one. }
function WaitForProgram(Seconds: Integer; Request: String): Boolean;
var
  Left: Integer;
begin
  Left := Seconds * 4;
  Result := not InUse(ProgramFile) and TakeLock;
  while not Result and (Left > 0) do
  begin
    if (Request <> '') and (Left mod 4 = 0) then
      SaveStringToFile(Request, '', False);
    Sleep(250);
    Left := Left - 1;
    Result := not InUse(ProgramFile) and TakeLock;
  end;
end;

{ End the program that runs from exactly this file for this user, without
  asking it. A program of the same name in another folder, such as a
  portable copy, and one of another user are left alone. }
procedure EndProgram(FileName: String);
var
  Quoted, Script: String;
  Code: Integer;
begin
  { In a PowerShell text a single quote is written twice. }
  Quoted := FileName;
  StringChangeEx(Quoted, #39, #39#39, True);
  Script :=
    '$file = [IO.Path]::GetFullPath(''' + Quoted + ''');' +
    '$user = [Security.Principal.WindowsIdentity]::GetCurrent().Name;' +
    'Get-Process -IncludeUserName -ErrorAction SilentlyContinue | Where-Object {' +
    ' $_.Path -and [IO.Path]::GetFullPath($_.Path) -eq $file -and $_.UserName -eq $user' +
    ' } | Stop-Process -Force';
  Exec(ExpandConstant('{sys}\WindowsPowerShell\v1.0\powershell.exe'),
    '-NoProfile -NonInteractive -Command "' + Script + '"',
    '', SW_HIDE, ewWaitUntilTerminated, Code);
end;

{ Close this program and keep it from starting. It is asked first, with a
  file it looks for, so it can give the dock its clock back. Versions that
  do not know the file, and a copy that hangs, are ended if they are the
  installed copy. Returns False when the program still runs, for example
  from another folder or for another user. With the rights of another
  account than the signed-in one nothing is closed: it would be the program
  of the wrong user. }
function CloseProgram: Boolean;
var
  Request: String;
begin
  Result := WaitForProgram(0, '');
  if Result or not SameAccount then
    Exit;
  Request := ExpandConstant('{userappdata}\ajazz-tray\close.request');
  Result := WaitForProgram(CloseSeconds, Request);
  DeleteFile(Request);
  if Result then
    Exit;
  EndProgram(ProgramFile);
  Result := WaitForProgram(EndSeconds, '');
end;

{ End the regular app and keep it from starting. It leaves nothing on the
  dock, so it needs no time to tidy up. Returns False when it still runs. }
function CloseRegularApp: Boolean;
var
  Left: Integer;
begin
  Result := HoldRegularApp;
  if Result then
    Exit;
  EndProgram(RegularFile);
  Left := EndSeconds * 4;
  while not Result and (Left > 0) do
  begin
    Sleep(250);
    Left := Left - 1;
    Result := HoldRegularApp;
  end;
end;

{ Tell the user about a problem and remember the exit code for it. The
  message is not shown when setup runs without questions. }
procedure Report(Message: String; Code: Integer);
begin
  EndCode := Code;
  SuppressibleMsgBox(CustomMessage(Message), mbError, MB_OK, IDOK);
end;

{ When the regular app (its program file is given) started with Windows,
  start this program instead. The old entry goes only after that worked. }
procedure TakeOverStart(OldProgram: String);
var
  Command: String;
begin
  if RegQueryStringValue(HKCU, RunKey, RegularRunValue, Command) then
    if CompareText(Command, '"' + OldProgram + '"') = 0 then
      if RegWriteStringValue(HKCU, RunKey, RunValue, '"' + ProgramFile + '"') then
        RegDeleteValue(HKCU, RunKey, RegularRunValue)
      else
        Report('NoStart', NoStartCode);
end;

{ Run the uninstaller of the regular app. Returns whether the app is gone. }
function RunRegularUninstaller: Boolean;
var
  Remover: String;
  Code, Waited: Integer;
begin
  Result := False;
  RegQueryStringValue(HKLM, RegularKey, 'UninstallString', Remover);
  if not Exec(RemoveQuotes(Remover), '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART', '',
    SW_HIDE, ewWaitUntilTerminated, Code) or (Code <> 0) then
    Exit;
  { The uninstaller may go on in a copy of itself: wait up to 30 s. }
  Waited := 0;
  while RegularInstalled and (Waited < 300) do
  begin
    Sleep(100);
    Waited := Waited + 1;
  end;
  Result := not RegularInstalled;
end;

{ Remove the regular app, if it is installed. When that fails, it stays
  as it was, with its start-up entry, and setup ends with NotRemovedCode.
  Running setup again tries it again. }
procedure RemoveRegularApp;
var
  OldProgram: String;
begin
  if not RegularInstalled then
    Exit;
  OldProgram := RegularFile;
  if RunRegularUninstaller then
    TakeOverStart(OldProgram)
  else
    Report('NotRemoved', NotRemovedCode);
  ReleaseRegularApp;
end;

{ The exit code when setup came to its end; 0 means that all went well. }
function GetCustomSetupExitCode: Integer;
begin
  Result := EndCode;
end;

{ The text of the page before the installation. }
function UpdateReadyMemo(Space, NewLine, MemoUserInfoInfo, MemoDirInfo, MemoTypeInfo,
  MemoComponentsInfo, MemoGroupInfo, MemoTasksInfo: String): String;
begin
  Result := MemoDirInfo + NewLine + NewLine + CustomMessage('Closes');
  if RegularInstalled then
    Result := Result + NewLine + CustomMessage('Replaces');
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
  Result := '';
  if RegularInstalled and not SameAccount then
    Result := CustomMessage('OtherAccount')
  else if not CloseProgram or not CloseRegularApp then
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
  Result := CloseProgram;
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
