; Installs yfph for one person. Only the camera and the rule for the firewall need an administrator, and Windows asks for that by itself.
#ifndef Src
  #define Src "..\build\windows\x64\runner\Release"
#endif
#ifndef Out
  #define Out ".."
#endif
#ifndef Version
  #define Version "1.0.0"
#endif

[Setup]
AppId={{3E5C2B1A-90D4-4F6B-8C27-6A1D0E7F54B8}
AppName=yfph
AppVersion={#Version}
AppPublisher=qa-p1
AppPublisherURL=https://github.com/qa-p1/yfph
VersionInfoVersion={#Version}
DefaultDirName={autopf}\yfph
DefaultGroupName=yfph
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir={#Out}
OutputBaseFilename=yfph-windows-setup
SetupIconFile=runner\resources\app_icon.ico
UninstallDisplayIcon={app}\yfph.exe
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ChangesEnvironment=yes
; Closing the window only puts yfph away, so a newer one would never get to its files.
CloseApplications=force
RestartApplications=no
MinVersion=10.0.19045
LicenseFile=..\LICENSE

[Tasks]
Name: desktop; Description: "Put yfph on the desktop"; Flags: unchecked
Name: start; Description: "Start yfph with Windows"
Name: parts; Description: "Add yfph Camera and let phones in through the firewall (Windows asks you once)"
Name: path; Description: "Make ""yfph"" work in a terminal"

[Files]
Source: "{#Src}\*"; DestDir: "{app}"; Flags: recursesubdirs ignoreversion

[Icons]
Name: "{group}\yfph"; Filename: "{app}\yfph.exe"
Name: "{autodesktop}\yfph"; Filename: "{app}\yfph.exe"; Tasks: desktop

; Taken away in RemoveEntries, together with what yfph writes itself.
[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "io.github.qap1.yfph"; ValueData: """{app}\yfph.exe"" --hidden"; Tasks: start
Root: HKCU; Subkey: "Environment"; ValueType: expandsz; ValueName: "Path"; ValueData: "{olddata};{app}\bin"; Tasks: path; Check: NeedsPath

[Run]
; A no to Windows' question is fine: yfph offers the same under Settings.
Filename: "{app}\yfph-engine.exe"; Parameters: "parts on"; Verb: "runas"; Flags: shellexec runhidden waituntilterminated; Tasks: parts; StatusMsg: "Adding yfph Camera..."
Filename: "{app}\yfph-engine.exe"; Parameters: "parts show"; Flags: runhidden waituntilterminated; Tasks: parts; StatusMsg: "Adding yfph Camera..."
Filename: "{app}\yfph.exe"; Description: "Open yfph"; Flags: nowait postinstall skipifsilent

[Code]
function NeedsPath(): Boolean;
var
  Old: string;
begin
  if not RegQueryStringValue(HKCU, 'Environment', 'Path', Old) then
    Old := '';
  Result := Pos(';' + Lowercase(ExpandConstant('{app}\bin')) + ';', ';' + Lowercase(Old) + ';') = 0;
end;

procedure RemovePath();
var
  Old, Dir: string;
  At: Integer;
begin
  if not RegQueryStringValue(HKCU, 'Environment', 'Path', Old) then
    exit;
  Dir := ';' + Lowercase(ExpandConstant('{app}\bin'));
  At := Pos(Dir, Lowercase(Old));
  if At > 0 then
  begin
    Delete(Old, At, Length(Dir));
    RegWriteExpandStringValue(HKCU, 'Environment', 'Path', Old);
  end;
end;

// It may have been switched on in the settings of yfph and not here. An entry that starts another copy, one that was only
// unpacked, stays.
procedure RemoveEntries();
var
  Run, Value: string;
begin
  Run := 'Software\Microsoft\Windows\CurrentVersion\';
  if RegQueryStringValue(HKCU, Run + 'Run', 'io.github.qap1.yfph', Value)
    and (Pos(Lowercase(ExpandConstant('{app}\')), Lowercase(Value)) > 0) then
  begin
    RegDeleteValue(HKCU, Run + 'Run', 'io.github.qap1.yfph');
    RegDeleteValue(HKCU, Run + 'Explorer\StartupApproved\Run', 'io.github.qap1.yfph');
  end;
end;

// yfph may be there without a window, and its engine holds files that are to be replaced or removed.
procedure EndIt();
var
  Code: Integer;
begin
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM yfph.exe /IM yfph-engine.exe', '', SW_HIDE, ewWaitUntilTerminated, Code);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  EndIt();
  Result := '';
end;

// The camera and the rule for the firewall. Windows asks once, and only when one of them is there.
procedure RemoveParts();
var
  Engine: string;
  Code: Integer;
begin
  Engine := ExpandConstant('{app}\yfph-engine.exe');
  if Exec(Engine, 'parts there', '', SW_HIDE, ewWaitUntilTerminated, Code) and (Code = 0) then
  begin
    Exec(Engine, 'parts hide', '', SW_HIDE, ewWaitUntilTerminated, Code);
    ShellExec('runas', Engine, 'parts off', '', SW_HIDE, ewWaitUntilTerminated, Code);
  end;
end;

procedure CurUninstallStepChanged(Step: TUninstallStep);
var
  Data: string;
begin
  if Step = usUninstall then
  begin
    EndIt();
    RemoveParts();
    RemovePath();
    RemoveEntries();
  end;
  if Step = usPostUninstall then
  begin
    // Where path_provider puts it.
    Data := ExpandConstant('{userappdata}\io.github.qap1\yfph');
    if DirExists(Data) and not UninstallSilent then
      if MsgBox('Also remove your settings and paired devices?' + #13#10 + Data,
        mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
      begin
        DelTree(Data, True, True, True);
        RemoveDir(ExtractFileDir(Data));
      end;
  end;
end;
