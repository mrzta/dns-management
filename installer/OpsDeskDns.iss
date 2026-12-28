; The EXE installer. Built by tools/release.ps1, which passes the version and folders.
#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef SourceDir
  #define SourceDir "..\dist\OpsDeskDns"
#endif
#ifndef OutputDir
  #define OutputDir "..\dist"
#endif

[Setup]
AppId={{C2A4F0B7-5D0E-4E0B-9C55-6B1F3E7A9D24}
AppName=OpsDesk DNS
AppVersion={#AppVersion}
AppVerName=OpsDesk DNS {#AppVersion}
AppPublisher=OpsDesk
AppPublisherURL=https://github.com/mrzta/dns-management
AppSupportURL=https://github.com/mrzta/dns-management/issues
AppUpdatesURL=https://github.com/mrzta/dns-management/releases
DefaultDirName={autopf}\OpsDesk DNS
DefaultGroupName=OpsDesk DNS
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.19041
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
OutputDir={#OutputDir}
OutputBaseFilename=OpsDeskDns-Setup-x64-v{#AppVersion}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
SetupIconFile=..\app\Assets\App.ico
UninstallDisplayIcon={app}\OpsDeskDns.exe
CloseApplications=yes
RestartApplications=no
VersionInfoVersion={#AppVersion}

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

; Files of older versions that this one no longer has.
[InstallDelete]
Type: files; Name: "{app}\*.dll"
Type: files; Name: "{app}\*.pri"
Type: files; Name: "{app}\*.xbf"

[Files]
Source: "{#SourceDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{autoprograms}\OpsDesk DNS"; Filename: "{app}\OpsDeskDns.exe"
Name: "{autodesktop}\OpsDesk DNS"; Filename: "{app}\OpsDeskDns.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\OpsDeskDns.exe"; Description: "{cm:LaunchProgram,OpsDesk DNS}"; Flags: nowait postinstall skipifsilent runasoriginaluser
