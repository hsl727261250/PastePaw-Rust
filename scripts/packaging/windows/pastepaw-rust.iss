; Inno Setup installer script for PastePaw (Windows 11 26H2+).
; Build via `scripts/packaging/package-windows.ps1` (passes `/DAppVersion=...`).

#ifndef AppVersion
  #define AppVersion "0.1.0"
#endif

#define AppName "PastePaw"
#define AppExeName "pastepaw-rust.exe"
#define AppPublisher "PastePaw Contributors"
#define AppURL "https://github.com/hsl727261250/PastePaw-Rust"

[Setup]
AppId={{8F9B3B91-3C44-4E5D-9E6A-2A7E1C4D5F01}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher={#AppPublisher}
AppPublisherURL={#AppURL}
AppSupportURL={#AppURL}
AppUpdatesURL={#AppURL}
DefaultDirName={autopf}\{#AppName}
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
PrivilegesRequired=admin
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
LicenseFile=..\..\..\LICENSE
SetupIconFile=..\..\..\dependencies\assets\icons\icon.ico
UninstallDisplayIcon={app}\{#AppExeName}
OutputDir=..\..\..\target\installer
OutputBaseFilename=pastepaw-rust-{#AppVersion}-windows-x64-setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "..\..\..\target\release\{#AppExeName}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\..\dependencies\assets\demo\*"; DestDir: "{app}\assets\demo"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "..\..\..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#AppExeName}"; IconFilename: "{app}\{#AppExeName}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExeName}"; IconFilename: "{app}\{#AppExeName}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#AppExeName}"; Description: "{cm:LaunchProgram,{#StringChange(AppName, '&', '&&')}}"; Flags: nowait postinstall skipifsilent

[Code]
procedure RestoreWinVRegistry();
var
  DisabledHotkeys: String;
  Filtered: String;
  I: Integer;
  Ch: Char;
begin
  if RegQueryStringValue(
    HKCU,
    'Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced',
    'DisabledHotkeys',
    DisabledHotkeys
  ) then
  begin
    Filtered := '';
    for I := 1 to Length(DisabledHotkeys) do
    begin
      Ch := DisabledHotkeys[I];
      if (Ch <> 'V') and (Ch <> 'v') then
        Filtered := Filtered + Ch;
    end;

    if Filtered <> DisabledHotkeys then
    begin
      if Filtered = '' then
        RegDeleteValue(
          HKCU,
          'Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced',
          'DisabledHotkeys'
        )
      else
        RegWriteStringValue(
          HKCU,
          'Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced',
          'DisabledHotkeys',
          Filtered
        );
    end;
  end;

  RegWriteDWordValue(
    HKCU,
    'Software\Microsoft\Clipboard',
    'EnableClipboardHistory',
    1
  );
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usPostUninstall then
    RestoreWinVRegistry();
end;
