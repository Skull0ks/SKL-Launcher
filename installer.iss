; Скрипт установщика SKL Launcher (Inno Setup 6)
#define MyAppName "SKL Launcher"
#define MyAppVersion "1.0.5"
#define MyAppExe "SKL Launcher.exe"

[Setup]
AppId={{B7C2D9A4-5E1F-4C6B-9A3D-5C1A0E7F2B11}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppPublisher=Skull0ks
AppCopyright=Skull0ks
VersionInfoCompany=Skull0ks
VersionInfoDescription=SKL Launcher Setup
VersionInfoProductName=SKL Launcher
VersionInfoVersion=1.0.5.0
DefaultDirName={autopf}\{#MyAppName}
DefaultGroupName={#MyAppName}
DisableProgramGroupPage=yes
OutputDir=installer
OutputBaseFilename=SKL-Launcher-Setup
SetupIconFile=icon.ico
UninstallDisplayIcon={app}\{#MyAppExe}
UninstallDisplayName={#MyAppName}
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ShowLanguageDialog=yes
DisableWelcomePage=no
DisableDirPage=no
DisableReadyPage=no
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesInstallIn64BitMode=x64compatible
CloseApplications=yes
RestartApplications=no

[Languages]
Name: "russian"; MessagesFile: "compiler:Languages\Russian.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "target\release\skl-launcher.exe"; DestDir: "{app}"; DestName: "{#MyAppExe}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#MyAppName}"; Filename: "{app}\{#MyAppExe}"; AppUserModelID: "SKL.Launcher"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExe}"; Tasks: desktopicon; AppUserModelID: "SKL.Launcher"

[Run]
Filename: "{app}\{#MyAppExe}"; Description: "{cm:LaunchProgram,{#MyAppName}}"; Flags: nowait postinstall skipifsilent

[CustomMessages]
russian.DeleteData=Удалить также данные игры (версии, миры, моды)?%nЕсли нажать «Нет», они останутся на диске.
english.DeleteData=Also delete game data (versions, worlds, mods)?%nIf you click No, it will stay on disk.

[Code]
procedure CurStepChanged(CurStep: TSetupStep);
var
  Dir, Lang: String;
begin
  if CurStep = ssPostInstall then
  begin
    Dir := ExpandConstant('{userappdata}\.skl-launcher');
    ForceDirectories(Dir);
    if ActiveLanguage = 'russian' then Lang := 'ru' else Lang := 'en';
    SaveStringToFile(Dir + '\lang.txt', Lang, False);
  end;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if (CurUninstallStep = usPostUninstall) and (not UninstallSilent) then
    if MsgBox(ExpandConstant('{cm:DeleteData}'), mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
      DelTree(ExpandConstant('{userappdata}\.skl-launcher'), True, True, True);
end;
