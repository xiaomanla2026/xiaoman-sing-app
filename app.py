#!/usr/bin/env python3
"""小满的歌 · 桌面版启动器。

双击后：起本地服务（Node 壳，加载 dsh-xiaoman-cover 插件本体），再开一个窗口显示界面。
界面是插件自带的 ui2（已构建成静态页），和 DSH 里一模一样；机器人插件调同一个 HTTP 接口。
"""

import os
import shutil
import subprocess
import sys
import time
import urllib.request

ROOT = os.path.dirname(os.path.abspath(__file__))
HOME = os.path.abspath(os.environ.get("XIAOMAN_HOME") or os.path.join(ROOT, "data"))
PORT = int(os.environ.get("XIAOMAN_SING_PORT") or 17890)
NO_WINDOW = 0x08000000 if os.name == "nt" else 0


def alive(timeout=1.5) -> bool:
    try:
        urllib.request.urlopen(f"http://127.0.0.1:{PORT}/api/dsh-xiaoman-cover/studio", timeout=timeout)
        return True
    except Exception:
        return False


def wait_alive(seconds: float) -> bool:
    end = time.time() + seconds
    while time.time() < end:
        if alive(1.0):
            return True
        time.sleep(0.4)
    return False


def node_exe() -> str:
    for name in ("node", "node.exe"):
        p = shutil.which(name)
        if p:
            return p
    for p in (os.path.join(ROOT, "node", "node.exe"), os.path.join(ROOT, "runtime", "node.exe")):
        if os.path.exists(p):
            return p
    return "node"


def edge_exe() -> str | None:
    if os.environ.get("XIAOMAN_GUI") == "pywebview":
        return None
    for p in (
        r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
        os.path.expandvars(r"%LOCALAPPDATA%\Microsoft\Edge\Application\msedge.exe"),
    ):
        if os.path.exists(p):
            return p
    return None


def main() -> int:
    start_server = not alive()
    if start_server:
        env = {**os.environ, "XIAOMAN_HOME": HOME, "XIAOMAN_SING_PORT": str(PORT),
               "XIAOMAN_UI_DIR": os.path.join(ROOT, "ui")}
        subprocess.Popen([node_exe(), os.path.join(ROOT, "shell.mjs")],
                         env=env, cwd=ROOT, creationflags=NO_WINDOW,
                         stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        if not wait_alive(45):
            import ctypes
            ctypes.windll.user32.MessageBoxW(
                0, "服务没起来。\n可能是没装 Node.js，或端口 %d 被占用。" % PORT, "小满的歌", 0x10)
            return 1

    url = f"http://127.0.0.1:{PORT}/ui/app/"
    edge = edge_exe()
    if edge:
        # Edge 的 app 模式：无地址栏的独立窗口，渲染和浏览器一致
        subprocess.Popen([edge, f"--app={url}", "--window-size=1120,780",
                          "--user-data-dir=" + os.path.join(HOME, "window-profile")])
        return 0
    try:
        import webview
        webview.create_window("小满的歌", url, width=1120, height=780,
                              min_size=(860, 620), background_color="#0f1115")
        webview.start()
        return 0
    except ImportError:
        import webbrowser
        webbrowser.open(url)
        return 0


if __name__ == "__main__":
    sys.exit(main())
