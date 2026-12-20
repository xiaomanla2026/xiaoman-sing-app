; 小满的歌 · Windows 安装包
#define AppName "小满的歌"
#define AppVer "0.4.3"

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
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "dist\小满的歌\*"; DestDir: "{app}"; Flags: recursesubdirs createallsubdirs ignoreversion

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\xiaoman-sing.exe"; WorkingDir: "{app}"; IconFilename: "{app}\ui\app\favicon.ico"
; 桌面快捷方式不在这里写（这台机器 Desktop 是指向 F: 的 junction，Inno 内置 IPersistFile::Save 穿过它会报 0x800701C0）→ 由下面的 [Code] 节解析真实桌面路径后用 PowerShell/WScript.Shell 创建；开始菜单快捷方式照旧走这里

[Code]
// 2026-12-20：桌面快捷方式。这台机器的 C:\Users\<用户>\Desktop 是指向 F: 的 junction（重解析点），
// Inno 内置 [Icons] 或 WshShortcut.Save 直接穿过它写 .lnk 会被 Windows 拒（0x800701C0 不受信任的装入点）。
// 不用 VBS：安装结束后调用系统自带的 PowerShell，先看桌面目录是不是重解析点、是就取它的真实目标路径（如 F:\Users\<用户>\Desktop），
// 再在真实路径上创建 .lnk（不经过 junction，Windows 就允许保存）。失败只记日志，不影响安装。
procedure CreateDesktopShortcut();
var
  Script, ScriptPath, Params: string;
  ErrCode, ResultCode: Integer;
begin
  try
    Script :=
      '$ErrorActionPreference = "Stop"' + #13#10 +
      '$desk = [Environment]::GetFolderPath("Desktop")' + #13#10 +
      'try { $item = Get-Item -LiteralPath $desk -Force; if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) { $t = @($item.Target); if ($t.Count -gt 0 -and $t[0]) { $desk = $t[0] } } } catch { }' + #13#10 +
      '$lnk = Join-Path $desk "小满的歌.lnk"' + #13#10 +
      '$w = New-Object -ComObject WScript.Shell' + #13#10 +
      '$s = $w.CreateShortcut($lnk)' + #13#10 +
      '$s.TargetPath = "' + ExpandConstant('{app}\xiaoman-sing.exe') + '"' + #13#10 +
      '$s.WorkingDirectory = "' + ExpandConstant('{app}') + '"' + #13#10 +
      '$s.IconLocation = "' + ExpandConstant('{app}\ui\app\favicon.ico') + '"' + #13#10 +
      '$s.Description = "小满的歌"' + #13#10 +
      '$s.Save()' + #13#10 +
      'Write-Output ("created: " + $lnk)';
    ScriptPath := ExpandConstant('{tmp}\xm-desktop-shortcut.ps1');
    if not SaveStringToFile(ScriptPath, Script, False) then
    begin
      Log('Desktop shortcut: cannot write helper script');
      Exit;
    end;
    Params := '-NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File "' + ScriptPath + '"';
    if Exec(ExpandConstant('{sys}\WindowsPowerShell\v1.0\powershell.exe'), Params, '', SW_HIDE, ewWaitUntilTerminated, ResultCode) then
      Log('Desktop shortcut helper exit code: ' + IntToStr(ResultCode))
    else
      Log('Desktop shortcut helper failed to start: ' + IntToStr(ErrCode));
    DeleteFile(ScriptPath);
  except
    Log('Desktop shortcut creation failed: ' + GetExceptionMessage);
  end;
end;

procedure RemoveDesktopShortcut();
var
  Script, ScriptPath, Params: string;
  ErrCode, ResultCode: Integer;
begin
  try
    // 和创建一样用 PowerShell：解析桌面真实路径（junction 的真实目标）后删 .lnk；之前直接 DeleteFile({userdesktop}\…) 在卸载阶段没删掉
    Script :=
      '$ErrorActionPreference = "SilentlyContinue"' + #13#10 +
      '$desk = [Environment]::GetFolderPath("Desktop")' + #13#10 +
      'try { $item = Get-Item -LiteralPath $desk -Force; if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) { $t = @($item.Target); if ($t.Count -gt 0 -and $t[0]) { $desk = $t[0] } } } catch { }' + #13#10 +
      '$lnk = Join-Path $desk "小满的歌.lnk"' + #13#10 +
      'if (Test-Path -LiteralPath $lnk) { Remove-Item -LiteralPath $lnk -Force }';
    ScriptPath := ExpandConstant('{tmp}\xm-rm-desktop-shortcut.ps1');
    if SaveStringToFile(ScriptPath, Script, False) then
    begin
      Params := '-NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File "' + ScriptPath + '"';
      Exec(ExpandConstant('{sys}\WindowsPowerShell\v1.0\powershell.exe'), Params, '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
      Log('Remove desktop shortcut helper exit code: ' + IntToStr(ResultCode));
      DeleteFile(ScriptPath);
    end;
  except
    Log('Desktop shortcut remove exception: ' + GetExceptionMessage);
  end;
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if (CurStep = ssPostInstall) and WizardIsTaskSelected('desktopicon') then
    CreateDesktopShortcut();
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usPostUninstall then
    RemoveDesktopShortcut();
end;
