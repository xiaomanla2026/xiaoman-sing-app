#!/usr/bin/env python3
"""把小满的歌打成可安装的目录（dist/小满的歌/）。

结构：
  node.exe            自带的 Node 运行时（不用用户装）
  shell.mjs           壳：加载插件本体 + 静态界面 + 开窗口 + 对外 API
  ui/                 界面（插件自带的 ui2 构建产物 + 背景资产）
  plugin/             插件本体（lib / assets / bridge / engine / package.json）
  data/               运行时的数据目录（歌库、设置、模型），首次启动生成
  xiaoman-sing.exe    唯一的启动入口（原生窗口；没起服务会自己拉起 node 壳，并自动带起托盘 tray.exe）
"""

import os
import shutil
from pathlib import Path

HERE = Path(__file__).resolve().parent
DIST = HERE / "dist" / "小满的歌"
PLUGIN_SRC = Path("F:/Xiaoman/xiaoman-pitch-engine/plugin/dsh-sing-xiaoman")  # 2026-12-19: 唯一源码工作区已迁到 xiaoman-pitch-engine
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
    # 2b) 自动更新校验模块（shell.mjs 直接 import，缺了整个壳起不来）
    if (HERE / "update-verify.mjs").exists():
        shutil.copy2(HERE / "update-verify.mjs", DIST / "update-verify.mjs")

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

    # 2026-12-20 去 VBS：不再生成 启动.vbs / 创建桌面快捷方式.vbs / 小满的歌.bat；安装目录入口只留 xiaoman-sing.exe（安装程序快捷方式也直接指它）

    total = sum(p.stat().st_size for p in DIST.rglob("*") if p.is_file())
    print(f"打包完成：{DIST}")
    print(f"体积：{total / 1024 / 1024:.1f} MB")


if __name__ == "__main__":
    build()
