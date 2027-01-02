#define Version "3.0.1"
#define Product "KeyFlow"
#define Bootstrap "MicrosoftEdgeWebview2Setup.exe"

[Setup]
AppId={{420891E5-4B07-4B25-8EBE-61DCF945B99E}
AppName={#Product}
AppVersion={#Version}
AppVerName={#Product} {#Version}
AppPublisher=Tharun Pranav
VersionInfoVersion={#Version}.0
VersionInfoProductName={#Product}
VersionInfoDescription=KeyFlow installer
DefaultDirName={localappdata}\Programs\KeyFlow
DisableProgramGroupPage=yes
DisableDirPage=yes
DisableWelcomePage=no
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
OutputDir=..\dist
OutputBaseFilename=KeyFlow-{#Version}-Windows-x64-Setup
SetupIconFile=..\assets\keyflow-v3.ico
UninstallDisplayIcon={app}\KeyFlow.exe
UninstallDisplayName={#Product}
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
CloseApplications=yes
RestartApplications=no
AllowNoIcons=yes
UsePreviousTasks=yes

[Messages]
WelcomeLabel1=Install KeyFlow
WelcomeLabel2=Use KeyFlow on this PC or connect a trusted phone. Network access is off by default. Use a trusted private network. Scan the QR code and confirm pairing on this PC.%n%nSetup installs KeyFlow for your Windows account. If Microsoft Edge WebView2 is missing, setup downloads the runtime over the internet.%n%nQuit earlier versions before installing.
FinishedHeadingLabel=KeyFlow is ready
FinishedLabel=Choose Open editor to type from this PC. Choose Pair a phone and scan the QR code in KeyFlow for Android. Pairing lets the phone start typing without further prompts until the session ends.

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "..\target\packaging\{#Bootstrap}"; Flags: dontcopy
Source: "..\dist\KeyFlow.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\WebView2Loader.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "Getting started.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "Third-party notices.txt"; DestDir: "{app}"; Flags: ignoreversion

#if Product == "KeyFlow"
[InstallDelete]
Type: files; Name: "{userprograms}\KeyFlow Free.lnk"; Check: IsUpgrade
Type: files; Name: "{userdesktop}\KeyFlow Free.lnk"; Check: IsUpgrade
#endif

[Icons]
Name: "{userprograms}\{#Product}"; Filename: "{app}\KeyFlow.exe"; WorkingDir: "{app}"
Name: "{userdesktop}\{#Product}"; Filename: "{app}\KeyFlow.exe"; WorkingDir: "{app}"; Tasks: desktopicon

[Run]
Filename: "{app}\KeyFlow.exe"; WorkingDir: "{app}"; Description: "Open KeyFlow"; Flags: nowait postinstall skipifsilent

[Code]
const
  RuntimeKey = 'Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}';

function IsUpgrade: Boolean;
begin
  Result := RegKeyExists(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{420891E5-4B07-4B25-8EBE-61DCF945B99E}_is1');
end;

function HasRuntimeAt(Root: Integer): Boolean;
var
  VersionText: String;
begin
  Result := RegQueryStringValue(Root, RuntimeKey, 'pv', VersionText)
    and (VersionText <> '') and (VersionText <> '0.0.0.0');
end;

function HasRuntime: Boolean;
begin
  Result := HasRuntimeAt(HKLM32) or HasRuntimeAt(HKCU32) or HasRuntimeAt(HKCU64);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Code: Integer;
begin
  Result := '';
  if HasRuntime then
  begin
    Log('WebView2 runtime detected. No download required.');
    exit;
  end;
  Log('Installing the Microsoft WebView2 Evergreen Runtime.');
  ExtractTemporaryFile('{#Bootstrap}');
  if not Exec(ExpandConstant('{tmp}\{#Bootstrap}'), '/install', '',
      SW_SHOWNORMAL, ewWaitUntilTerminated, Code) then
  begin
    Result := 'Could not start Microsoft WebView2 setup. ' + SysErrorMessage(Code);
    exit;
  end;
  if not HasRuntime then
    Result := 'WebView2 could not be installed (code ' + IntToStr(Code) +
      '). Check your internet connection and retry, or install the Microsoft Edge WebView2 Evergreen Runtime from https://developer.microsoft.com/microsoft-edge/webview2/ first.';
end;
