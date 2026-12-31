; The Windows setup program (Q181). Build: ISCC /DAppVersion=X.Y.Z hivetime.iss, after cargo build --release.
#ifndef AppVersion
  #error Pass the version: ISCC /DAppVersion=X.Y.Z hivetime.iss
#endif

[Setup]
; Never change AppId: Windows uses it to replace the older version instead of installing a second one.
AppId={{457D730E-ABA4-483B-8D5E-6C8854285851}
AppName=hivetime
AppVersion={#AppVersion}
AppVerName=hivetime {#AppVersion}
AppPublisher=abduvaliy-engineer
AppPublisherURL=https://github.com/abduvaliy-engineer/hivetime
; Only for this user, so there is no administrator prompt. The same folder as hivetime.ps1.
PrivilegesRequired=lowest
DefaultDirName={localappdata}\Programs\hivetime
DisableDirPage=yes
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
; A running app holds an open time entry, so setup asks to close it instead of ending it.
AppMutex=hivetime-running
CloseApplications=no
WizardStyle=modern
SetupIconFile=hivetime.ico
UninstallDisplayIcon={app}\hivetime.ico
UninstallDisplayName=hivetime
OutputDir=output
OutputBaseFilename=hivetime-setup-{#AppVersion}
Compression=lzma2
SolidCompression=yes

[Tasks]
Name: desktopicon; Description: "Add a desktop shortcut"; Flags: unchecked

[Files]
Source: "..\target\release\hivetime.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "hivetime.ico"; DestDir: "{app}"; Flags: ignoreversion

[InstallDelete]
; Left by hivetime.ps1: its record of a source build that this one replaces.
Type: files; Name: "{localappdata}\hivetime\installed"
Type: files; Name: "{app}\hivetime.exe.old"

[Icons]
Name: "{userprograms}\hivetime"; Filename: "{app}\hivetime.exe"; WorkingDir: "{app}"; IconFilename: "{app}\hivetime.ico"; Comment: "Track time on project tasks"
Name: "{userdesktop}\hivetime"; Filename: "{app}\hivetime.exe"; WorkingDir: "{app}"; IconFilename: "{app}\hivetime.ico"; Tasks: desktopicon

[Run]
Filename: "{app}\hivetime.exe"; Description: "Open hivetime"; Flags: nowait postinstall skipifsilent
