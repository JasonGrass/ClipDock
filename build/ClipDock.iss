#ifndef AppVersion
  #error AppVersion is required. Run build\package.ps1
#endif

[Setup]
AppId={{2A964722-E619-41C8-9F32-EDCE8990F13F}
AppName=ClipDock
AppVersion={#AppVersion}
DefaultDirName={localappdata}\Programs\ClipDock
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
CloseApplications=no
DisableProgramGroupPage=yes
UninstallDisplayIcon={app}\ClipDock.exe
SetupIconFile=..\assets\ClipDock.ico
OutputDir=..\dist
OutputBaseFilename=ClipDock-{#AppVersion}-x64-Setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern

[Languages]
Name: "zhcn"; MessagesFile: "compiler:Languages\ChineseSimplified.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

[CustomMessages]
zhcn.Running=ClipDock 正在运行
en.Running=ClipDock is running
zhcn.Warning=请先保存正在编辑的文本。强制关闭将丢弃未保存的修改。
en.Warning=Save your edits first. Forcing the app to close discards unsaved changes.
zhcn.Recheck=已从托盘退出，重新检测
en.Recheck=I exited from the tray. Check again
zhcn.Force=强制关闭并继续安装
en.Force=Force close and continue installation
zhcn.ExitFirst=请从托盘退出 ClipDock 后重试。
en.ExitFirst=Exit ClipDock from the tray and try again.
zhcn.CloseFailed=无法确认安装目录中的程序已退出。请手动退出 ClipDock 后重试。
en.CloseFailed=Could not verify that ClipDock in the installation folder has exited. Close it manually and try again.

[Files]
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "{#VCruntime}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\target\release\clipdock.exe"; DestDir: "{app}"; DestName: "ClipDock.exe"; Flags: ignoreversion

[InstallDelete]
Type: files; Name: "{app}\MyWinPaste.exe"
Type: files; Name: "{autoprograms}\MyWinPaste.lnk"

[Icons]
Name: "{autoprograms}\ClipDock"; Filename: "{app}\ClipDock.exe"; Parameters: "--show"

[Run]
Filename: "{app}\ClipDock.exe"; Parameters: "--show"; Description: "{cm:LaunchProgram,ClipDock}"; Flags: nowait postinstall skipifsilent

[Code]
const
  AppMutex = 'Local\ClipDock.Clipboard';

function GetWindowThreadProcessId(Wnd: HWND; var PID: Cardinal): Cardinal;
  external 'GetWindowThreadProcessId@user32.dll stdcall';
function OpenProcess(Access: Cardinal; Inherit: Boolean; PID: Cardinal): THandle;
  external 'OpenProcess@kernel32.dll stdcall';
function QueryFullProcessImageName(Process: THandle; Flags: Cardinal; Path: String; var Size: Cardinal): Boolean;
  external 'QueryFullProcessImageNameW@kernel32.dll stdcall';
function WaitForSingleObject(Handle: THandle; Timeout: Cardinal): Cardinal;
  external 'WaitForSingleObject@kernel32.dll stdcall';
function TerminateProcess(Process: THandle; Code: Cardinal): Boolean;
  external 'TerminateProcess@kernel32.dll stdcall';
function CloseHandle(Handle: THandle): Boolean;
  external 'CloseHandle@kernel32.dll stdcall';

function CloseInstalledApp: Boolean;
var
  Wnd: HWND;
  PID, Size: Cardinal;
  Process: THandle;
  Path: String;
begin
  Result := False;
  Wnd := FindWindowByClassName('ClipDock.Listener');
  if (Wnd = 0) or (GetWindowThreadProcessId(Wnd, PID) = 0) then Exit;
  { SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE }
  Process := OpenProcess($101001, False, PID);
  if Process = 0 then Exit;
  try
    Size := 32768;
    SetLength(Path, Size);
    if not QueryFullProcessImageName(Process, 0, Path, Size) then Exit;
    SetLength(Path, Size);
    if CompareText(Path, ExpandConstant('{app}\ClipDock.exe')) <> 0 then Exit;

    { Ask the tray listener to shut down first. Keep the same verified handle on timeout. }
    PostMessage(Wnd, $0010, 0, 0);
    if WaitForSingleObject(Process, 2000) = 258 then
      TerminateProcess(Process, 1);
    Result := WaitForSingleObject(Process, 3000) = 0;
  finally
    CloseHandle(Process);
  end;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Result := CustomMessage('ExitFirst');
  if CheckForMutexes('Local\MyWinPaste.Clipboard') then Exit;
  while CheckForMutexes(AppMutex) do begin
    if WizardSilent then Exit;
    case TaskDialogMsgBox(CustomMessage('Running'), CustomMessage('Warning'), mbConfirmation,
        MB_YESNOCANCEL, [CustomMessage('Recheck'), CustomMessage('Force')], 0) of
      IDYES: Continue;
      IDNO: begin
        if not CloseInstalledApp and CheckForMutexes(AppMutex) then begin
          Result := CustomMessage('CloseFailed');
          Exit;
        end;
      end;
    else
      Exit;
    end;
  end;
  Result := '';
end;

procedure CurStepChanged(Step: TSetupStep);
var
  Command, RunKey: String;
begin
  RunKey := 'Software\Microsoft\Windows\CurrentVersion\Run';
  if (Step = ssPostInstall) and
     RegQueryStringValue(HKCU, RunKey, 'MyWinPaste', Command) and
     (CompareText(Command, ExpandConstant('"{app}\MyWinPaste.exe"')) = 0) and
     RegWriteStringValue(HKCU, RunKey, 'ClipDock', ExpandConstant('"{app}\ClipDock.exe"')) then
    RegDeleteValue(HKCU, RunKey, 'MyWinPaste');
end;

function InitializeUninstall: Boolean;
begin
  Result := False;
  while CheckForMutexes(AppMutex) do begin
    if UninstallSilent then Exit;
    if MsgBox(CustomMessage('ExitFirst'), mbInformation, MB_RETRYCANCEL) <> IDRETRY then Exit;
  end;
  Result := True;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Command: String;
  RunKey: String;
begin
  RunKey := 'Software\Microsoft\Windows\CurrentVersion\Run';
  if (CurUninstallStep = usUninstall) and
     RegQueryStringValue(HKCU, RunKey, 'ClipDock', Command) and
     (CompareText(Command, ExpandConstant('"{app}\ClipDock.exe"')) = 0) then
    RegDeleteValue(HKCU, RunKey, 'ClipDock');
end;
