#ifndef AppVersion
  #error AppVersion is required
#endif
#ifndef Payload
  #error Payload is required
#endif
#ifndef AppIcon
  #error AppIcon is required
#endif
#ifndef ChineseMessages
  #error ChineseMessages is required
#endif

[Setup]
AppId={{347B49F9-2376-4B0E-AF20-3F0C12FA33E7}
AppName=JunimoBOX
AppVersion={#AppVersion}
AppPublisher=JunimoBOX
AppPublisherURL=https://github.com/WilliamWang1721/JunimoBOX
DefaultDirName={code:DefaultDestination}
DisableProgramGroupPage=yes
DisableReadyPage=yes
UsePreviousAppDir=no
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.10240
Uninstallable=IsInstalledMode
CreateUninstallRegKey=IsInstalledMode
UninstallDisplayIcon={app}\JunimoBox.exe
CloseApplications=yes
CloseApplicationsFilter=JunimoBox.exe
RestartApplications=no
WizardStyle=modern
SetupIconFile={#AppIcon}
OutputBaseFilename=JunimoBOX-Setup
Compression=lzma2
SolidCompression=yes
SetupLogging=yes

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "simplifiedchinese"; MessagesFile: "{#ChineseMessages}"

[CustomMessages]
english.ModeTitle=How do you want to use JunimoBOX?
english.ModeDescription=Choose an installation type.
english.ModeHint=Both options include the application and its required files.
english.InstallMode=Install (recommended) – Add JunimoBOX to the Start menu for this account
english.PortableMode=Portable – Keep the application and its data together in one folder
english.OpenApp=Launch JunimoBOX
english.WrongInstallDir=This folder contains portable JunimoBOX data. Choose Portable mode or select a different folder.
english.WrongPortableDir=This folder contains an installed copy of JunimoBOX. Choose Install mode or select a different folder.
english.PortableDataDisabled=This folder previously selected non-portable storage. To protect existing settings, choose a different folder or switch that copy to portable in its settings first.
english.UnsafeDataPath=The JunimoBoxData location exists but is not a directory, or is a link. Choose a different folder.
simplifiedchinese.ModeTitle=你想怎么使用 JunimoBOX？
simplifiedchinese.ModeDescription=请选择安装方式。
simplifiedchinese.ModeHint=两个选项都包含应用和运行所需的文件。
simplifiedchinese.InstallMode=安装（推荐） · 为当前账户添加「开始」菜单入口
simplifiedchinese.PortableMode=便携 · 把应用和配置放在同一个文件夹
simplifiedchinese.OpenApp=启动 JunimoBOX
simplifiedchinese.WrongInstallDir=此文件夹已有 JunimoBOX 便携数据。请选择便携模式，或换一个文件夹。
simplifiedchinese.WrongPortableDir=此文件夹已有正式安装的 JunimoBOX。请选择安装模式，或换一个文件夹。
simplifiedchinese.PortableDataDisabled=此文件夹之前选用了非便携存储。为保护现有设置，请换一个文件夹，或先在原应用设置中切换为便携。
simplifiedchinese.UnsafeDataPath=JunimoBoxData 已存在，但不是普通文件夹，或是链接。请换一个文件夹。

[Files]
Source: "{#Payload}\JunimoBox.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Payload}\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Payload}\THIRD_PARTY_NOTICES.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Payload}\Companion\*"; DestDir: "{app}\Companion"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "{#Payload}\FFmpeg\*"; DestDir: "{app}\FFmpeg"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "{#Payload}\themes\*"; DestDir: "{app}\themes"; Flags: ignoreversion recursesubdirs createallsubdirs

[Dirs]
Name: "{app}\JunimoBoxData"; Flags: uninsneveruninstall; Check: IsPortableMode

[Registry]
Root: HKCU64; Subkey: "Software\JunimoBOX\Installer"; ValueType: string; ValueName: "InstallDir"; ValueData: "{app}"; Flags: uninsdeletekey; Check: IsInstalledMode

[Icons]
Name: "{userprograms}\JunimoBOX"; Filename: "{app}\JunimoBox.exe"; WorkingDir: "{app}"; Check: IsInstalledMode

[Run]
Filename: "{app}\JunimoBox.exe"; WorkingDir: "{app}"; Description: "{cm:OpenApp}"; Flags: nowait postinstall skipifsilent

[Code]
var
  ModePage: TInputOptionWizardPage;
  PreviousMode: Integer;
  ModeInitialized: Boolean;

function InitialPortable: Boolean;
begin
  Result := ExpandConstant('{param:PORTABLE|0}') = '1';
end;

function IsPortableMode: Boolean;
begin
  if ModeInitialized then
    Result := ModePage.SelectedValueIndex = 1
  else
    Result := InitialPortable;
end;

function IsInstalledMode: Boolean;
begin
  Result := not IsPortableMode;
end;

function DefaultDestination(Param: String): String;
var
  InstalledDir: String;
begin
  if IsPortableMode then
    Result := ExpandConstant('{userdocs}\JunimoBOX Portable')
  else if RegQueryStringValue(HKCU64, 'Software\JunimoBOX\Installer', 'InstallDir', InstalledDir) and DirExists(InstalledDir) then
    Result := InstalledDir
  else
    Result := ExpandConstant('{localappdata}\Programs\JunimoBOX');
end;

procedure InitializeWizard;
begin
  ModePage := CreateInputOptionPage(wpWelcome, CustomMessage('ModeTitle'),
    CustomMessage('ModeDescription'), CustomMessage('ModeHint'), True, False);
  ModePage.Add(CustomMessage('InstallMode'));
  ModePage.Add(CustomMessage('PortableMode'));
  if InitialPortable then
    ModePage.SelectedValueIndex := 1
  else
    ModePage.SelectedValueIndex := 0;
  PreviousMode := ModePage.SelectedValueIndex;
  ModeInitialized := True;
end;

function NextButtonClick(CurPageID: Integer): Boolean;
begin
  Result := True;
  if (CurPageID = ModePage.ID) and (PreviousMode <> ModePage.SelectedValueIndex) then
  begin
    WizardForm.DirEdit.Text := DefaultDestination('');
    PreviousMode := ModePage.SelectedValueIndex;
  end;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  AppDir, DataDir, InstalledDir: String;
  FindRecord: TFindRec;
begin
  Result := '';
  AppDir := WizardDirValue;
  DataDir := AddBackslash(AppDir) + 'JunimoBoxData';
  if FindFirst(DataDir, FindRecord) then
  begin
    try
      { FILE_ATTRIBUTE_DIRECTORY / FILE_ATTRIBUTE_REPARSE_POINT }
      if ((FindRecord.Attributes and $10) = 0) or ((FindRecord.Attributes and $400) <> 0) then
        Result := CustomMessage('UnsafeDataPath');
    finally
      FindClose(FindRecord);
    end;
  end;
  if Result <> '' then
    Exit;
  if IsPortableMode then
  begin
    if RegQueryStringValue(HKCU64, 'Software\JunimoBOX\Installer', 'InstallDir', InstalledDir) and
       (CompareText(RemoveBackslashUnlessRoot(InstalledDir), RemoveBackslashUnlessRoot(AppDir)) = 0) then
      Result := CustomMessage('WrongPortableDir')
    else if FileExists(AddBackslash(DataDir) + '.junimobox-use-native') then
      Result := CustomMessage('PortableDataDisabled');
  end
  else if DirExists(DataDir) and not FileExists(AddBackslash(DataDir) + '.junimobox-use-native') then
    Result := CustomMessage('WrongInstallDir');
end;
