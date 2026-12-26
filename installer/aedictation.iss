; Inno Setup script for AEDictation
; AppVersion is supplied by the GitHub Actions build from AEDictation.csproj

#define AppName "ÆDICTATION"
#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#define AppExe "AEDictation.exe"
#define AppPublisher "AEDictation"

[Setup]
AppId={{8E4C8F0A-2B6D-4F1B-9C7A-3D5E6F7A8B9C}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher={#AppPublisher}
AppPublisherURL=https://github.com/Elmoshy/AEDictation
AppSupportURL=https://github.com/Elmoshy/AEDictation/issues
AppUpdatesURL=https://github.com/Elmoshy/AEDictation/releases
VersionInfoVersion={#AppVersion}.0
VersionInfoCompany={#AppPublisher}
VersionInfoDescription=AEDictation Setup
VersionInfoProductName={#AppName}
VersionInfoProductVersion={#AppVersion}
VersionInfoCopyright=MIT License
; the install folder stays ASCII so an upgrade replaces the old copy instead of sitting beside it
DefaultDirName={autopf}\AEDictation
DefaultGroupName=AEDictation
DisableProgramGroupPage=yes
OutputDir=..\dist
OutputBaseFilename=AEDictation-Setup-{#AppVersion}
SetupIconFile=..\Assets\app.ico
UninstallDisplayIcon={app}\{#AppExe}
UninstallDisplayName={#AppName}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
PrivilegesRequired=admin
PrivilegesRequiredOverridesAllowed=dialog commandline
CloseApplications=yes
RestartApplications=no
AllowNoIcons=yes
MinVersion=10.0

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
Name: "startup"; Description: "Start ÆDICTATION automatically with Windows"; GroupDescription: "Startup:"

[Files]
Source: "..\out\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[InstallDelete]
; shortcuts from the builds that wrote the name in plain ASCII
Type: files; Name: "{autoprograms}\AEDictation.lnk"
Type: files; Name: "{autodesktop}\AEDictation.lnk"

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#AppExe}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "{#AppName}"; ValueData: """{app}\{#AppExe}"""; Flags: uninsdeletevalue; Tasks: startup

[Run]
Filename: "{app}\{#AppExe}"; Description: "{cm:LaunchProgram,{#StringChange(AppName, '&', '&&')}}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
Type: filesandordirs; Name: "{app}"
