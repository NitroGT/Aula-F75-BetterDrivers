[Setup]
AppName=Aula F75 BetterDrivers
AppVersion=0.3.0
; per-user install, so the app can write its backups next to itself
PrivilegesRequired=lowest
DefaultDirName={autopf}\Aula F75 BetterDrivers
DefaultGroupName=Aula F75 BetterDrivers
OutputDir=Output
OutputBaseFilename=Aula-F75-BetterDrivers-Setup

[Files]
Source: "target\release\aula-f75-betterdrivers.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\Aula F75 BetterDrivers"; Filename: "{app}\aula-f75-betterdrivers.exe"; WorkingDir: "{app}"
Name: "{autodesktop}\Aula F75 BetterDrivers"; Filename: "{app}\aula-f75-betterdrivers.exe"; WorkingDir: "{app}"
