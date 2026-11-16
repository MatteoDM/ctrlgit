; Inno Setup script for the CtrlGit Windows installer.
;
; Built by the release workflow:
;   iscc /DAppVersion=0.3.0 /DSourceExe=..\..\target\x86_64-pc-windows-msvc\release\ctrlgit.exe /DOutputDir=..\..\dist packaging\windows\ctrlgit.iss
;
; The installer asks "Install for me only" (the default, no administrator rights: files in
; %LOCALAPPDATA%\Programs\CtrlGit, Start menu and uninstall entry in the user's profile and HKCU)
; or "Install for all users" (Program Files and HKLM, asks for administrator rights). From the
; command line, /CURRENTUSER or /ALLUSERS skip the question.
;
; "Open in CtrlGit" in Explorer's context menu of a folder and of a folder's background is a task,
; ticked by default, written under HKA: the user's HKCU for an install for me only, HKLM for an
; install for all users. The uninstaller removes it.

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef SourceExe
  #define SourceExe "..\..\target\release\ctrlgit.exe"
#endif
#ifndef OutputDir
  #define OutputDir "..\..\dist"
#endif

[Setup]
; Never change AppId: it is how Windows recognises an installed CtrlGit to upgrade or remove it.
AppId={{BE9F6326-E9C2-4796-AC00-CEBE4E38DC03}
AppName=CtrlGit
AppVersion={#AppVersion}
AppVerName=CtrlGit {#AppVersion}
AppPublisher=Matteo Dal Molin
AppPublisherURL=https://github.com/MatteoDM/ctrlgit
AppSupportURL=https://github.com/MatteoDM/ctrlgit/issues
VersionInfoVersion={#AppVersion}
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog commandline
DefaultDirName={autopf}\CtrlGit
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
CloseApplications=yes
RestartApplications=no
UninstallDisplayIcon={app}\ctrlgit.exe
UninstallDisplayName=CtrlGit
SetupIconFile=..\..\apps\ctrlgit\assets\icon.ico
LicenseFile=..\..\LICENSE
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
OutputDir={#OutputDir}
OutputBaseFilename=ctrlgit-v{#AppVersion}-windows-x86_64-setup

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "italian"; MessagesFile: "compiler:Languages\Italian.isl"

[CustomMessages]
english.GitMissing=Git for Windows was not found in PATH.%n%nCtrlGit runs the git command for every operation: install Git for Windows (https://git-scm.com/download/win) before using it.
english.ExplorerMenuGroup=Explorer integration:
italian.ExplorerMenuGroup=Integrazione con Esplora file:
english.ExplorerMenu=Add "Open in CtrlGit" to the context menu of folders
italian.ExplorerMenu=Aggiungi "Open in CtrlGit" al menu contestuale delle cartelle
italian.GitMissing=Git per Windows non è stato trovato nel PATH.%n%nCtrlGit usa il comando git per ogni operazione: installa Git per Windows (https://git-scm.com/download/win) prima di usarlo.

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
Name: "explorermenu"; Description: "{cm:ExplorerMenu}"; GroupDescription: "{cm:ExplorerMenuGroup}"

[Registry]
; Right-click on a folder (%1), and on the background of an open folder (%V). CtrlGit opens the
; repository the folder is in. On Windows 11 the entries are under "Show more options".
Root: HKA; Subkey: "Software\Classes\Directory\shell\CtrlGit"; ValueType: string; ValueName: ""; ValueData: "Open in CtrlGit"; Flags: uninsdeletekey; Tasks: explorermenu
Root: HKA; Subkey: "Software\Classes\Directory\shell\CtrlGit"; ValueType: string; ValueName: "Icon"; ValueData: """{app}\ctrlgit.exe"",0"; Tasks: explorermenu
Root: HKA; Subkey: "Software\Classes\Directory\shell\CtrlGit\command"; ValueType: string; ValueName: ""; ValueData: """{app}\ctrlgit.exe"" ""%1"""; Tasks: explorermenu
Root: HKA; Subkey: "Software\Classes\Directory\Background\shell\CtrlGit"; ValueType: string; ValueName: ""; ValueData: "Open in CtrlGit"; Flags: uninsdeletekey; Tasks: explorermenu
Root: HKA; Subkey: "Software\Classes\Directory\Background\shell\CtrlGit"; ValueType: string; ValueName: "Icon"; ValueData: """{app}\ctrlgit.exe"",0"; Tasks: explorermenu
Root: HKA; Subkey: "Software\Classes\Directory\Background\shell\CtrlGit\command"; ValueType: string; ValueName: ""; ValueData: """{app}\ctrlgit.exe"" ""%V"""; Tasks: explorermenu
; Unticked in an update: the entries an earlier install wrote go (Inno skips an unselected
; task's entries, so without these they would stay until the uninstall).
Root: HKA; Subkey: "Software\Classes\Directory\shell\CtrlGit"; ValueType: none; Flags: deletekey; Tasks: not explorermenu
Root: HKA; Subkey: "Software\Classes\Directory\Background\shell\CtrlGit"; ValueType: none; Flags: deletekey; Tasks: not explorermenu

[Files]
Source: "{#SourceExe}"; DestDir: "{app}"; DestName: "ctrlgit.exe"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
; Written by `cargo about generate` (scripts/package.ps1 and the release workflow) before ISCC runs.
Source: "..\..\target\package\THIRD_PARTY_LICENSES.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\README.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\CtrlGit"; Filename: "{app}\ctrlgit.exe"
Name: "{autodesktop}\CtrlGit"; Filename: "{app}\ctrlgit.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\ctrlgit.exe"; Description: "{cm:LaunchProgram,CtrlGit}"; Flags: nowait postinstall skipifsilent

[Code]
// Warns, without stopping the installation, when git.exe is not on PATH.
function InitializeSetup(): Boolean;
begin
  Result := True;
  if (FileSearch('git.exe', GetEnv('PATH')) = '') and not WizardSilent then
    MsgBox(CustomMessage('GitMissing'), mbInformation, MB_OK);
end;
