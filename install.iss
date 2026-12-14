; 小满的歌 · Windows 安装包
#define AppName "小满的歌"
#define AppVer "0.4.2"

[Setup]
AppId={{8A3F2C1E-5D7B-4E2A-9C6F-1B8D4E7A2C93}
AppName={#AppName}
AppVersion={#AppVer}
AppPublisher=小满
DefaultDirName={autopf}\XiaomanSing
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
DisableDirPage=no
PrivilegesRequired=lowest
OutputDir=dist\installer
OutputBaseFilename=小满的歌-安装程序-{#AppVer}
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
UninstallDisplayName={#AppName}
UninstallDisplayIcon={app}\ui\app\favicon.ico
SetupLogging=yes
SetupIconFile=ui\app\favicon.ico

[Tasks]
[Files]
Source: "dist\小满的歌\*"; DestDir: "{app}"; Flags: recursesubdirs createallsubdirs ignoreversion

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\启动.vbs"; WorkingDir: "{app}"; IconFilename: "{app}\ui\app\favicon.ico"

[Run]
Filename: "{app}\启动.vbs"; Description: "现在启动{#AppName}"; Flags: shellexec nowait postinstall skipifsilent

[UninstallDelete]
Type: filesandordirs; Name: "{app}\data"
