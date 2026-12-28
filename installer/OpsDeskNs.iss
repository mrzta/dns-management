; The EXE installer. Built by tools/release.ps1, which passes the version and folders.
#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef SourceDir
  #define SourceDir "..\dist\OpsDeskNs"
#endif
#ifndef OutputDir
  #define OutputDir "..\dist"
#endif

[Setup]
AppId={{C2A4F0B7-5D0E-4E0B-9C55-6B1F3E7A9D24}
AppName=OpsDesk NS
AppVersion={#AppVersion}
AppVerName=OpsDesk NS {#AppVersion}
AppPublisher=OpsDesk
AppPublisherURL=https://github.com/mrzta/dns-management
AppSupportURL=https://github.com/mrzta/dns-management/issues
AppUpdatesURL=https://github.com/mrzta/dns-management/releases
DefaultDirName={autopf}\OpsDesk NS
DefaultGroupName=OpsDesk NS
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.19041
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
OutputDir={#OutputDir}
OutputBaseFilename=OpsDeskNs-Setup-x64-v{#AppVersion}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
SetupIconFile=..\app\Assets\App.ico
UninstallDisplayIcon={app}\OpsDeskNs.exe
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
; Version 1.1.0 was called OpsDesk DNS.
Type: files; Name: "{app}\OpsDeskDns.*"
Type: files; Name: "{app}\opsdesk-dns-mcp.exe"
Type: files; Name: "{autoprograms}\OpsDesk DNS.lnk"
Type: files; Name: "{autodesktop}\OpsDesk DNS.lnk"

[Files]
Source: "{#SourceDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{autoprograms}\OpsDesk NS"; Filename: "{app}\OpsDeskNs.exe"
Name: "{autodesktop}\OpsDesk NS"; Filename: "{app}\OpsDeskNs.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\OpsDeskNs.exe"; Description: "{cm:LaunchProgram,OpsDesk NS}"; Flags: nowait postinstall skipifsilent runasoriginaluser
