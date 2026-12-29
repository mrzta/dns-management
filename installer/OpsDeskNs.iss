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

; tools/test-install.ps1 builds a separate copy, so tests never touch a real installation.
#ifdef TestBuild
  #define AppTitle "OpsDesk NS Test"
  #define AppGuid "{{7E1D3B52-0C9A-4F6E-8B1D-2A5C9E4F7063}"
  #define Packing "none"
  #define AppOptions "--ignore-saved-key"
#else
  #define AppTitle "OpsDesk NS"
  #define AppGuid "{{C2A4F0B7-5D0E-4E0B-9C55-6B1F3E7A9D24}"
  #define Packing "lzma2/max"
  #define AppOptions ""
#endif

[Setup]
AppId={#AppGuid}
AppName={#AppTitle}
AppVersion={#AppVersion}
AppVerName={#AppTitle} {#AppVersion}
AppPublisher=OpsDesk
AppPublisherURL=https://opsdesk.tools
AppSupportURL=https://github.com/mrzta/dns-management/issues
AppUpdatesURL=https://github.com/mrzta/dns-management/releases
DefaultDirName={autopf}\{#AppTitle}
DefaultGroupName={#AppTitle}
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.19041
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
OutputDir={#OutputDir}
; Always the same name, so links to the latest version and the in-app update keep working.
OutputBaseFilename=OpsDeskNs-Setup-x64
Compression={#Packing}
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
#ifndef TestBuild
; Version 1.1.0 was called OpsDesk DNS.
Type: files; Name: "{app}\OpsDeskDns.*"
Type: files; Name: "{app}\opsdesk-dns-mcp.exe"
Type: files; Name: "{autoprograms}\OpsDesk DNS.lnk"
Type: files; Name: "{autodesktop}\OpsDesk DNS.lnk"
#endif

[Files]
Source: "{#SourceDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{autoprograms}\{#AppTitle}"; Filename: "{app}\OpsDeskNs.exe"
Name: "{autodesktop}\{#AppTitle}"; Filename: "{app}\OpsDeskNs.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\OpsDeskNs.exe"; Description: "{cm:LaunchProgram,OpsDesk NS}"; Flags: nowait postinstall skipifsilent runasoriginaluser
; After an update started from inside the app, open it again.
Filename: "{app}\OpsDeskNs.exe"; Parameters: "{#AppOptions}"; Flags: nowait postinstall runasoriginaluser; Check: LaunchAfterUpdate

[Code]
function LaunchAfterUpdate: Boolean;
begin
  Result := ExpandConstant('{param:LaunchAfterUpdate|0}') = '1';
end;
