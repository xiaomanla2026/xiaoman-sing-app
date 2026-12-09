#!/usr/bin/env python3
"""把小满的歌打成可安装的目录（dist/小满的歌/）。

结构：
  node.exe            自带的 Node 运行时（不用用户装）
  shell.mjs           壳：加载插件本体 + 静态界面 + 开窗口 + 对外 API
  ui/                 界面（插件自带的 ui2 构建产物 + 背景资产）
  plugin/             插件本体（lib / assets / bridge / engine / package.json）
  data/               运行时的数据目录（歌库、设置、模型），首次启动生成
  启动.vbs            无窗口启动；首次运行顺手在桌面补一个快捷方式
  小满的歌.bat        备用的启动脚本
"""

import os
import shutil
from pathlib import Path

HERE = Path(__file__).resolve().parent
DIST = HERE / "dist" / "小满的歌"
PLUGIN_SRC = Path("F:/Xiaoman/tools/dsh-sing-xiaoman")
NODE_SRC = Path(r"F:\Program Files\nodejs\node.exe")


def copy_tree(src: Path, dst: Path):
    if src.is_dir():
        shutil.copytree(src, dst, dirs_exist_ok=True)
    elif src.exists():
        dst.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(src, dst)


def build():
    if DIST.exists():
        shutil.rmtree(DIST)
    DIST.mkdir(parents=True)

    # 1) Node 运行时
    shutil.copy2(NODE_SRC, DIST / "node.exe")

    # 2) 壳
    shutil.copy2(HERE / "shell.mjs", DIST / "shell.mjs")

    # 3) 界面（ui/app 构建产物 + 背景资产）
    copy_tree(HERE / "ui" / "app", DIST / "ui" / "app")
    copy_tree(HERE / "ui" / "assets", DIST / "ui" / "assets")

    # 4) 插件本体
    plugin = DIST / "plugin"
    for name in ("lib", "assets", "bridge", "engine", "package.json", "README.md"):
        src = PLUGIN_SRC / name
        if src.exists():
            copy_tree(src, plugin / name)

    # 5) 数据目录（空）
    (DIST / "data").mkdir()

    # 说明
    if (HERE / "README.md").exists():
        shutil.copy2(HERE / "README.md", DIST / "README.md")

    # 5.7) 原生窗口（C# + WebView2；替代 Edge app 模式，窗口没有浏览器菜单）
    win = HERE / 'win'
    for f in ('xiaoman-sing.exe', 'Microsoft.Web.WebView2.Core.dll',
              'Microsoft.Web.WebView2.WinForms.dll', 'WebView2Loader.dll'):
        if (win / f).exists():
            shutil.copy2(win / f, DIST / f)

    # 5.8) 托盘程序（C# 编译的 tray.exe，比 PowerShell NotifyIcon 可靠）
    if (HERE / 'tray.exe').exists():
        shutil.copy2(HERE / 'tray.exe', DIST / 'tray.exe')

    # 6) 启动脚本（GBK + CRLF）
    bat = DIST / "小满的歌.bat"
    bat.write_text("\r\n".join([
        "@echo off",
        'cd /d "%~dp0"',
        'start "" "%~dp0node.exe" "%~dp0shell.mjs"',
        "",
    ]).replace("\n", "\r\n"), encoding="gbk", newline="")

    # 7) 启动.vbs：无窗口启动 + 首次运行在桌面补快捷方式
    #    安装程序自己建 .lnk 遇到 junction 桌面会失败（0x800701C0），WScript 写不受影响
    vbs_lines = [
        'Set sh = CreateObject("WScript.Shell")',
        'Set fso = CreateObject("Scripting.FileSystemObject")',
        'd = Left(WScript.ScriptFullName, InStrRev(WScript.ScriptFullName, "\\"))',
        'sh.CurrentDirectory = d',
        'desk = sh.SpecialFolders("Desktop")',
        'If Not fso.FileExists(desk & "\\小满的歌.lnk") Then',
        '  On Error Resume Next',
        '  Set lnk = sh.CreateShortcut(desk & "\\小满的歌.lnk")',
        '  lnk.TargetPath = d & "启动.vbs"',
        '  lnk.WorkingDirectory = d',
        '  lnk.IconLocation = d & "ui\\app\\favicon.ico,0"',
        '  lnk.Description = "小满的歌"',
        '  lnk.Save',
        '  On Error Goto 0',
        'End If',
        'sh.Run """" & d & "node.exe"" """ & d & "shell.mjs""", 0, False',
        'sh.Run """" & d & "tray.exe""", 0, False',
        'ready = False',
        'For i = 1 To 30',
        '  On Error Resume Next',
        '  Set x = CreateObject("MSXML2.XMLHTTP")',
        '  x.Open "GET", "http://127.0.0.1:17890/api/health", False',
        '  x.Send',
        '  If Err.Number = 0 And x.Status = 200 Then ready = True',
        '  On Error Goto 0',
        '  If ready Then Exit For',
        '  WScript.Sleep 1000',
        'Next',
        'sh.Run """" & d & "xiaoman-sing.exe""", 1, False',
    ]
    (DIST / "启动.vbs").write_text("\r\n".join(vbs_lines) + "\r\n", encoding="gbk", newline="")

    # 8) 独立的「创建桌面快捷方式.vbs」（备份用，安装程序不依赖它）
    desk_lines = [
        'Set sh = CreateObject("WScript.Shell")',
        'Set fso = CreateObject("Scripting.FileSystemObject")',
        'd = fso.GetParentFolderName(WScript.ScriptFullName)',
        'desk = sh.SpecialFolders("Desktop")',
        'If fso.FileExists(desk & "\\小满的歌.lnk") Then WScript.Quit 0',
        'Set lnk = sh.CreateShortcut(desk & "\\小满的歌.lnk")',
        'lnk.TargetPath = d & "\\启动.vbs"',
        'lnk.WorkingDirectory = d',
        'lnk.IconLocation = d & "\\ui\\app\\favicon.ico,0"',
        'lnk.Description = "小满的歌"',
        'lnk.Save',
    ]
    (DIST / "创建桌面快捷方式.vbs").write_text("\r\n".join(desk_lines) + "\r\n", encoding="gbk", newline="")

    total = sum(p.stat().st_size for p in DIST.rglob("*") if p.is_file())
    print(f"打包完成：{DIST}")
    print(f"体积：{total / 1024 / 1024:.1f} MB")


if __name__ == "__main__":
    build()
