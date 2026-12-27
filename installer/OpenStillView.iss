[Setup]
AppId=OpenStillView
AppName=OpenStillView
AppVersion=0.1.1
AppPublisher=OpenStillView
DefaultDirName={autopf}\OpenStillView
DefaultGroupName=OpenStillView
UninstallDisplayIcon={app}\openstillview.exe
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
PrivilegesRequired=admin
ChangesAssociations=yes
OutputDir=..\dist
OutputBaseFilename=OpenStillView-0.1.1-Setup-x64
Compression=lzma2
SolidCompression=yes
WizardStyle=modern

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "russian"; MessagesFile: "compiler:Languages\Russian.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Files]
Source: "..\target\x86_64-pc-windows-msvc\release\openstillview.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion skipifsourcedoesntexist

[Icons]
Name: "{group}\OpenStillView"; Filename: "{app}\openstillview.exe"
Name: "{autodesktop}\OpenStillView"; Filename: "{app}\openstillview.exe"; Tasks: desktopicon

[Registry]
Root: HKLM; Subkey: "Software\Classes\OpenStillView.Image"; ValueType: string; ValueData: "OpenStillView Image"; Flags: uninsdeletekey
Root: HKLM; Subkey: "Software\Classes\OpenStillView.Image\DefaultIcon"; ValueType: string; ValueData: "{app}\openstillview.exe,0"
Root: HKLM; Subkey: "Software\Classes\OpenStillView.Image\shell\open\command"; ValueType: string; ValueData: """{app}\openstillview.exe"" ""%1"""
Root: HKLM; Subkey: "Software\OpenStillView\Capabilities"; ValueType: string; ValueName: "ApplicationName"; ValueData: "OpenStillView"; Flags: uninsdeletekey
Root: HKLM; Subkey: "Software\OpenStillView\Capabilities"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "Lightweight image viewer"
Root: HKLM; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "OpenStillView"; ValueData: "Software\OpenStillView\Capabilities"; Flags: uninsdeletevalue
Root: HKLM; Subkey: "Software\Classes\Applications\openstillview.exe"; ValueType: string; ValueName: "FriendlyAppName"; ValueData: "OpenStillView"; Flags: uninsdeletekey
Root: HKLM; Subkey: "Software\Classes\Applications\openstillview.exe\shell\open\command"; ValueType: string; ValueData: """{app}\openstillview.exe"" ""%1"""
Root: HKLM; Subkey: "Software\Classes\.jpg\OpenWithProgids"; ValueType: none; ValueName: "OpenStillView.Image"; Flags: uninsdeletevalue
Root: HKLM; Subkey: "Software\OpenStillView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".jpg"; ValueData: "OpenStillView.Image"
Root: HKLM; Subkey: "Software\Classes\Applications\openstillview.exe\SupportedTypes"; ValueType: string; ValueName: ".jpg"; ValueData: ""
Root: HKLM; Subkey: "Software\Classes\.jpeg\OpenWithProgids"; ValueType: none; ValueName: "OpenStillView.Image"; Flags: uninsdeletevalue
Root: HKLM; Subkey: "Software\OpenStillView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".jpeg"; ValueData: "OpenStillView.Image"
Root: HKLM; Subkey: "Software\Classes\Applications\openstillview.exe\SupportedTypes"; ValueType: string; ValueName: ".jpeg"; ValueData: ""
Root: HKLM; Subkey: "Software\Classes\.png\OpenWithProgids"; ValueType: none; ValueName: "OpenStillView.Image"; Flags: uninsdeletevalue
Root: HKLM; Subkey: "Software\OpenStillView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".png"; ValueData: "OpenStillView.Image"
Root: HKLM; Subkey: "Software\Classes\Applications\openstillview.exe\SupportedTypes"; ValueType: string; ValueName: ".png"; ValueData: ""
Root: HKLM; Subkey: "Software\Classes\.bmp\OpenWithProgids"; ValueType: none; ValueName: "OpenStillView.Image"; Flags: uninsdeletevalue
Root: HKLM; Subkey: "Software\OpenStillView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".bmp"; ValueData: "OpenStillView.Image"
Root: HKLM; Subkey: "Software\Classes\Applications\openstillview.exe\SupportedTypes"; ValueType: string; ValueName: ".bmp"; ValueData: ""
Root: HKLM; Subkey: "Software\Classes\.gif\OpenWithProgids"; ValueType: none; ValueName: "OpenStillView.Image"; Flags: uninsdeletevalue
Root: HKLM; Subkey: "Software\OpenStillView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".gif"; ValueData: "OpenStillView.Image"
Root: HKLM; Subkey: "Software\Classes\Applications\openstillview.exe\SupportedTypes"; ValueType: string; ValueName: ".gif"; ValueData: ""
Root: HKLM; Subkey: "Software\Classes\.tif\OpenWithProgids"; ValueType: none; ValueName: "OpenStillView.Image"; Flags: uninsdeletevalue
Root: HKLM; Subkey: "Software\OpenStillView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".tif"; ValueData: "OpenStillView.Image"
Root: HKLM; Subkey: "Software\Classes\Applications\openstillview.exe\SupportedTypes"; ValueType: string; ValueName: ".tif"; ValueData: ""
Root: HKLM; Subkey: "Software\Classes\.tiff\OpenWithProgids"; ValueType: none; ValueName: "OpenStillView.Image"; Flags: uninsdeletevalue
Root: HKLM; Subkey: "Software\OpenStillView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".tiff"; ValueData: "OpenStillView.Image"
Root: HKLM; Subkey: "Software\Classes\Applications\openstillview.exe\SupportedTypes"; ValueType: string; ValueName: ".tiff"; ValueData: ""
Root: HKLM; Subkey: "Software\Classes\.webp\OpenWithProgids"; ValueType: none; ValueName: "OpenStillView.Image"; Flags: uninsdeletevalue
Root: HKLM; Subkey: "Software\OpenStillView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".webp"; ValueData: "OpenStillView.Image"
Root: HKLM; Subkey: "Software\Classes\Applications\openstillview.exe\SupportedTypes"; ValueType: string; ValueName: ".webp"; ValueData: ""

[Run]
Filename: "{app}\openstillview.exe"; Description: "{cm:LaunchProgram,OpenStillView}"; Flags: nowait postinstall skipifsilent
Filename: "ms-settings:defaultapps"; Description: "{cm:DefaultApps}"; Flags: shellexec nowait postinstall skipifsilent unchecked

[CustomMessages]
english.DefaultApps=Open Windows default apps settings
russian.DefaultApps=Открыть настройки приложений по умолчанию
