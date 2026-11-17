#define AppName "Study Companion"
#define AppExe "Study Companion.exe"
#define AppBinary AddBackslash(SourcePath) + "..\Release\" + AppExe
#define AppVersion GetVersionNumbersString(AppBinary)

[Setup]
AppId={{9FE9B823-D7C6-483B-9BFA-5C3DFB6B0239}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher={#AppName}
VersionInfoVersion={#AppVersion}
DefaultDirName={localappdata}\Programs\{#AppName}
DefaultGroupName={#AppName}
PrivilegesRequired=lowest
MinVersion=10.0
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
DisableWelcomePage=no
DisableProgramGroupPage=yes
SetupIconFile=..\assets\icon.ico
WizardSmallImageFile=..\assets\icon.png
WizardStyle=modern dynamic
UninstallDisplayIcon={app}\{#AppExe}
RestartApplications=no
OutputDir=..\Release
OutputBaseFilename=Study Companion Setup
Compression=lzma2
SolidCompression=yes

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; Flags: unchecked

[Files]
Source: "{#AppBinary}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\assets\icons\LUCIDE-LICENSE.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\{#AppName}"; Filename: "{app}\{#AppExe}"; WorkingDir: "{app}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; WorkingDir: "{app}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#AppExe}"; Description: "Open Study Companion"; Flags: postinstall nowait skipifsilent

[Messages]
WelcomeLabel2=Setup will install Study Companion for your Windows account.%n%nIf the portable copy is open, close it before starting the installed app. Your study history and preferences carry over.
