[Setup]
AppId=AjazzProbe
AppName=Probe
AppVersion=1
DefaultDirName=C:\probe\app
PrivilegesRequired=admin
UsedUserAreasWarning=no
OutputDir=.
OutputBaseFilename=probe-setup
[Files]
Source: "probe.ps1"; DestDir: "{app}"
[Code]
const
  CurrentSession = -1;
  SessionUser = 5;
  SessionDomain = 7;
function WTSQuerySessionInformation(Server, Session, Kind: Integer;
  var Buffer: Cardinal; var Bytes: Cardinal): Boolean;
external 'WTSQuerySessionInformationW@wtsapi32.dll stdcall';
procedure WTSFreeMemory(Buffer: Cardinal);
external 'WTSFreeMemory@wtsapi32.dll stdcall';
function CopyText(Target: String; Source: Cardinal; Size: Integer): Cardinal;
external 'lstrcpynW@kernel32.dll stdcall';

function SessionText(Kind: Integer): String;
var
  Buffer, Bytes: Cardinal;
begin
  Result := '';
  if not WTSQuerySessionInformation(0, CurrentSession, Kind, Buffer, Bytes) then
    Exit;
  Result := StringOfChar(' ', Bytes div 2);
  CopyText(Result, Buffer, Bytes div 2);
  SetLength(Result, Bytes div 2 - 1);
  WTSFreeMemory(Buffer);
end;

procedure Note(Where: String);
begin
  SaveStringToFile('C:\probe\out.txt', Where + ' session=' + SessionText(SessionDomain) + '\' + SessionText(SessionUser)
    + '| process=' + GetEnv('USERDOMAIN') + '\' + GetUserNameString + '|' + #13#10, True);
end;
function InitializeSetup: Boolean;
begin
  Note('setup');
  Result := True;
end;
function InitializeUninstall: Boolean;
begin
  Note('uninstall');
  Result := True;
end;
