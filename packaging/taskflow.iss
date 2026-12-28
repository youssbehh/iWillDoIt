; Installateur iWillDoIt (Inno Setup 6) — installation par utilisateur, sans droits administrateur.
#define AppName "iWillDoIt"
#ifndef AppVersion
  #define AppVersion "0.1.0"
#endif
#define Root ".."

[Setup]
AppId={{6B1E6C3A-2F44-4E43-9E7B-5D2B7A1C9F10}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher={#AppName}
DefaultDirName={autopf}\{#AppName}
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
OutputDir={#Root}\dist
OutputBaseFilename=iWillDoIt-Setup-{#AppVersion}
SetupIconFile={#Root}\crates\taskflow-app\assets\taskflow.ico
UninstallDisplayIcon={app}\iWillDoIt.exe
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes
RestartApplications=no
ArchitecturesInstallIn64BitMode=x64compatible
ArchitecturesAllowed=x64compatible

[Languages]
Name: "french"; MessagesFile: "compiler:Languages\French.isl"

[Tasks]
Name: "desktopicon"; Description: "Créer une icône sur le Bureau"; GroupDescription: "Raccourcis :"
Name: "autostart"; Description: "Lancer iWillDoIt au démarrage de Windows (rappels actifs)"; GroupDescription: "Démarrage :"; Flags: unchecked

[Files]
Source: "{#Root}\target\release\iWillDoIt.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Root}\target\release\iwilldoit-mcp.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Root}\docs\USER_GUIDE.md"; DestDir: "{app}\docs"; Flags: ignoreversion skipifsourcedoesntexist
Source: "{#Root}\docs\CLAUDE_CODE.md"; DestDir: "{app}\docs"; Flags: ignoreversion skipifsourcedoesntexist
Source: "{#Root}\LICENSE"; DestDir: "{app}"; Flags: ignoreversion skipifsourcedoesntexist

[Icons]
Name: "{userprograms}\{#AppName}"; Filename: "{app}\iWillDoIt.exe"; AppUserModelID: "iWillDoIt.Desktop"
Name: "{userdesktop}\{#AppName}"; Filename: "{app}\iWillDoIt.exe"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "iWillDoIt"; ValueData: """{app}\iWillDoIt.exe"" --background"; Tasks: autostart; Flags: uninsdeletevalue

[Run]
Filename: "{app}\iWillDoIt.exe"; Description: "Lancer iWillDoIt"; Flags: nowait postinstall skipifsilent

[UninstallRun]
Filename: "{cmd}"; Parameters: "/C taskkill /IM iWillDoIt.exe /F"; Flags: runhidden; RunOnceId: "StopiWillDoIt"

[UninstallDelete]
Type: dirifempty; Name: "{app}"
