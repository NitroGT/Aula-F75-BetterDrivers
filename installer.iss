; installer script for Inno Setup
#ifndef AppVersion
  #define AppVersion "0.2.0"
#endif
#define AppName "Aula F75 BetterDrivers"
#define AppExe "aula-f75-betterdrivers.exe"

[Setup]
; dont change this id or updates will install as a second copy
AppId={{6F2C9A4E-3B71-4D8A-9E15-7C0D5A2B84F6}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher=NitroGT
AppPublisherURL=https://github.com/NitroGT/Aula-F75-BetterDrivers
DefaultDirName={autopf}\{#AppName}
DisableProgramGroupPage=yes
; installs just for this user, so no admin needed and the app can save its backups
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=dist
OutputBaseFilename=Aula-F75-BetterDrivers-Setup-{#AppVersion}
UninstallDisplayIcon={app}\{#AppExe}
Compression=lzma2
SolidCompression=yes
WizardStyle=modern

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; Flags: unchecked

[Files]
Source: "target\release\{#AppExe}"; DestDir: "{app}"; Flags: ignoreversion
Source: "README.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
; WorkingDir matters because the backup files get saved there
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#AppExe}"; WorkingDir: "{app}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; WorkingDir: "{app}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#AppExe}"; WorkingDir: "{app}"; Description: "Open {#AppName}"; Flags: nowait postinstall skipifsilent
