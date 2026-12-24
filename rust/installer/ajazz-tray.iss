; Setup program of the experimental Rust tray for Windows x64.
;
; It installs for the current user only and never asks for administrator
; rights. The regular AJAZZ Battery Tray has another AppId, folder and
; shortcut, so the two can be installed side by side.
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
DefaultDirName={localappdata}\Programs\AJAZZ Battery Tray Rust
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\target\installer
OutputBaseFilename=ajazz-rust-setup-windows-x64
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

{ The installed program file. }
function ProgramFile: String;
begin
  Result := ExpandConstant('{app}\{#AppExe}');
end;

{ True while the installed program runs: Windows then lets nobody write
  to its file. }
function IsRunning: Boolean;
var
  Stream: TFileStream;
begin
  Result := False;
  if not FileExists(ProgramFile) then
    Exit;
  try
    Stream := TFileStream.Create(ProgramFile, fmOpenReadWrite);
    Stream.Free;
  except
    Result := True;
  end;
end;

{ Called before files are copied; a text stops the installation. }
function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  if IsRunning then
    Result := CustomMessage('StillRunning')
  else
    Result := '';
end;

{ Called before anything is removed; False stops the removal. }
function InitializeUninstall: Boolean;
begin
  Result := not IsRunning;
  if not Result then
    SuppressibleMsgBox(CustomMessage('StillRunning'), mbError, MB_OK, IDOK);
end;

{ Remove the start-up entry together with the program, but only when it
  starts this copy. Settings and history stay. }
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Command: String;
begin
  if CurUninstallStep <> usUninstall then
    Exit;
  if RegQueryStringValue(HKCU, RunKey, RunValue, Command) then
    if CompareText(Command, '"' + ProgramFile + '"') = 0 then
      RegDeleteValue(HKCU, RunKey, RunValue);
end;
