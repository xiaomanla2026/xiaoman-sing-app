#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""小满的歌 · Rust 壳评估 M0 基线采集

用法（Windows，Python 用 F:/DSH/aibundle-venv/Scripts/python.exe）：
    env PYTHONIOENCODING=utf-8 python measure_m0.py --static-only
    env PYTHONIOENCODING=utf-8 python measure_m0.py --dynamic --runs 3 --idle 60

- 静态：安装包/安装目录/关键文件/源码行数/系统环境（不启动软件、不改任何文件）。
- 动态：真的启动已安装的 xiaoman-sing.exe，量冷启动→首页可交互、空闲 60s 的内存与 CPU。
  只操属于安装目录的小满的歌进程（xiaoman-sing.exe / tray.exe / node.exe shell.mjs /
  msedgewebview2.exe 且 --user-data-dir 指向 XiaomanSing\\webview2）；不碰别的 node/edge 进程。
  测完把本次拉起的这几个进程结束掉。
- 判定「首页可交互」的代理：主窗口 UI Automation 树里第一次出现首页按钮「学首新歌」
  （之前是 Program.cs 的「正在启动服务，请稍候…」加载页）。由 wait_home.ps1 轮询。
"""
import argparse
import ctypes
import ctypes.wintypes as wt
import http.client
import json
import os
import platform
import statistics
import subprocess
import sys
import threading
import time
from datetime import datetime
from pathlib import Path

import psutil

HERE = Path(__file__).resolve().parent
RUST_ROOT = HERE.parent
ENGINE_ROOT = RUST_ROOT.parent            # F:/Xiaoman/xiaoman-pitch-engine
XIAOMAN_ROOT = ENGINE_ROOT.parent         # F:/Xiaoman
APP_DIR = Path(r"C:\Users\Administrator\AppData\Local\Programs\XiaomanSing")
APP_EXE = APP_DIR / "xiaoman-sing.exe"
SRC_APP = XIAOMAN_ROOT / "xiaoman-sing" / "app" / "xiaoman-sing-app"
SRC_PLUGIN = ENGINE_ROOT / "plugin" / "dsh-sing-xiaoman"
PORT = 17890
ALIVE_URL = "/api/alive"
HOME_FEATURE = "学首新歌"

user32 = ctypes.windll.user32
EnumWindowsProc = ctypes.WINFUNCTYPE(ctypes.c_bool, wt.HWND, wt.LPARAM)


# ---------------------------------------------------------------- helpers
def dir_stats(path: Path):
    total = 0
    files = 0
    for root, _dirs, names in os.walk(path):
        for n in names:
            try:
                total += os.path.getsize(os.path.join(root, n))
                files += 1
            except OSError:
                pass
    return {"bytes": total, "files": files}


def human(nbytes: int):
    return f"{nbytes / 1024 / 1024:.2f} MiB ({nbytes / 1e6:.2f} MB)"


def line_count(path: Path):
    try:
        with open(path, "rb") as f:
            return f.read().count(b"\n") + 1
    except OSError:
        return None


def read_text(path: Path):
    try:
        return path.read_text(encoding="utf-8").strip()
    except Exception:
        return None


def registry_value(root, subkey, name):
    try:
        import winreg
        with winreg.OpenKey(root, subkey) as k:
            v, _ = winreg.QueryValueEx(k, name)
            return v
    except Exception:
        return None


# ---------------------------------------------------------------- app process identification
def _is_app_proc(name: str, exe: str, cmd: str):
    """返回分组名或 None。只认安装目录里的小满的歌进程。"""
    low_name = (name or "").lower()
    app_low = str(APP_DIR).lower().replace("/", "\\")
    exe_low = (exe or "").lower()
    cmd_low = (cmd or "").lower()
    if exe_low.startswith(app_low):
        if low_name == "xiaoman-sing.exe":
            return "shell(xiaoman-sing.exe)"
        if low_name == "tray.exe":
            return "tray.exe"
        if low_name == "node.exe" and "shell.mjs" in cmd_low:
            return "node.exe(shell.mjs)"
    if low_name == "msedgewebview2.exe":
        if "xiaomansing\\webview2" in cmd_low or "xiaomansing/webview2" in cmd_low \
                or "--webview-exe-name=xiaoman-sing.exe" in cmd_low:
            return "msedgewebview2.exe"
    return None


def app_processes():
    """-> list of dict(pid, group, name, exe, cmd, create_time)"""
    out = []
    for p in psutil.process_iter(["pid", "name", "exe", "cmdline"]):
        try:
            name = p.info.get("name") or ""
            if name.lower() not in ("xiaoman-sing.exe", "tray.exe", "node.exe", "msedgewebview2.exe"):
                continue
            cmd = " ".join(p.info.get("cmdline") or [])
            group = _is_app_proc(name, p.info.get("exe") or "", cmd)
            if group:
                out.append({
                    "pid": p.pid, "group": group, "name": name,
                    "exe": p.info.get("exe") or "", "cmd": cmd[:300],
                    "create_time": p.create_time(),
                })
        except (psutil.NoSuchProcess, psutil.AccessDenied):
            pass
    return out


def snapshot():
    """按组汇总当前小满的歌进程的 Working Set / Private / CPU 秒。"""
    now = time.monotonic()
    groups = {}
    for info in app_processes():
        try:
            p = psutil.Process(info["pid"])
            mi = p.memory_info()
            ct = p.cpu_times()
            g = groups.setdefault(info["group"], {"count": 0, "rss": 0, "private": 0, "cpu_s": 0.0, "pids": []})
            g["count"] += 1
            g["rss"] += mi.rss
            g["private"] += getattr(mi, "private", 0)
            g["cpu_s"] += (ct.user or 0) + (ct.system or 0)
            g["pids"].append(info["pid"])
        except (psutil.NoSuchProcess, psutil.AccessDenied):
            pass
    total = {
        "count": sum(g["count"] for g in groups.values()),
        "rss": sum(g["rss"] for g in groups.values()),
        "rss_mb": round(sum(g["rss"] for g in groups.values()) / 1048576, 2),
        "private_mb": round(sum(g["private"] for g in groups.values()) / 1048576, 2),
        "cpu_s": round(sum(g["cpu_s"] for g in groups.values()), 4),
    }
    pretty = {}
    for k, g in groups.items():
        pretty[k] = {
            "count": g["count"],
            "rss_mb": round(g["rss"] / 1048576, 2),
            "private_mb": round(g["private"] / 1048576, 2),
            "cpu_s": round(g["cpu_s"], 4),
            "pids": g["pids"],
        }
    return {"mono": now, "total": total, "groups": pretty}


def kill_app():
    """只结束小满的歌自己的进程。"""
    procs = []
    for info in app_processes():
        try:
            procs.append(psutil.Process(info["pid"]))
        except (psutil.NoSuchProcess, psutil.AccessDenied):
            pass
    for p in procs:
        try:
            p.kill()
        except Exception:
            pass
    if procs:
        psutil.wait_procs(procs, timeout=5)
    # 等端口释放 / 进程退出
    t_end = time.time() + 8
    while time.time() < t_end and app_processes():
        time.sleep(0.2)


def port_open():
    try:
        s = __import__("socket").create_connection(("127.0.0.1", PORT), timeout=0.2)
        s.close()
        return True
    except Exception:
        return False


def alive_ok():
    try:
        c = http.client.HTTPConnection("127.0.0.1", PORT, timeout=0.5)
        c.request("GET", ALIVE_URL)
        r = c.getresponse()
        body = r.read()
        c.close()
        return r.status == 200
    except Exception:
        return False


def visible_main_windows(pid):
    found = []
    def cb(h, _l):
        p = wt.DWORD()
        user32.GetWindowThreadProcessId(h, ctypes.byref(p))
        if p.value == pid and user32.IsWindowVisible(h):
            buf = ctypes.create_unicode_buffer(256)
            user32.GetWindowTextW(h, buf, 256)
            if buf.value:
                found.append((h, buf.value))
        return True
    user32.EnumWindows(EnumWindowsProc(cb), 0)
    return found


# ---------------------------------------------------------------- static baseline
def collect_static():
    res = {"collected_at": datetime.now().astimezone().isoformat(timespec="seconds")}

    # 安装包
    exe = None
    cands = sorted((SRC_APP / "dist" / "installer").glob("*安装程序*0.4.3*.exe")) if (SRC_APP / "dist" / "installer").exists() else []
    if cands:
        exe = cands[-1]
    res["installer"] = {"path": str(exe) if exe else None}
    if exe and exe.exists():
        sz = exe.stat().st_size
        res["installer"].update({"bytes": sz, "MB": round(sz / 1e6, 2), "MiB": round(sz / 1048576, 2)})

    # 已安装目录
    if APP_DIR.exists():
        st = dir_stats(APP_DIR)
        res["installed_dir"] = {
            "path": str(APP_DIR), "bytes": st["bytes"], "files": st["files"],
            "MB": round(st["bytes"] / 1e6, 2), "MiB": round(st["bytes"] / 1048576, 2),
            "top_level": [],
        }
        for child in sorted(APP_DIR.iterdir(), key=lambda p: p.name.lower()):
            if child.is_dir():
                s = dir_stats(child)
                res["installed_dir"]["top_level"].append({"name": child.name + "/", "bytes": s["bytes"], "files": s["files"]})
            else:
                try:
                    res["installed_dir"]["top_level"].append({"name": child.name, "bytes": child.stat().st_size})
                except OSError:
                    pass
        # 关键文件
        keys = ["node.exe", "xiaoman-sing.exe", "tray.exe", "shell.mjs", "update-verify.mjs",
                "WebView2Loader.dll", "Microsoft.Web.WebView2.Core.dll", "Microsoft.Web.WebView2.WinForms.dll",
                "unins000.exe", "unins000.dat"]
        res["installed_dir"]["key_files"] = {
            k: (APP_DIR / k).stat().st_size if (APP_DIR / k).exists() else None for k in keys
        }
        mjs = sorted(str(p.relative_to(APP_DIR)) for p in APP_DIR.rglob("*.mjs"))
        res["installed_dir"]["mjs_files_total"] = len(mjs)
        res["installed_dir"]["mjs_top"] = mjs[:20]
        # WebView2 用户数据目录是否也在 LocalAppData\XiaomanSing
        res["runtime_state_dir"] = str(Path(os.environ.get("LOCALAPPDATA", r"C:\Users\Administrator\AppData\Local")) / "XiaomanSing")
        res["runtime_state_exists"] = Path(res["runtime_state_dir"]).exists()

    # 打包副本（dist/小满的歌）——发布文件数
    dist_dir = SRC_APP / "dist" / "小满的歌"
    if dist_dir.exists():
        st = dir_stats(dist_dir)
        res["dist_portable_dir"] = {"path": str(dist_dir), "bytes": st["bytes"], "files": st["files"]}

    # 源码规模
    src = {}
    for label, p in [("shell.mjs", SRC_APP / "shell.mjs"), ("win/Program.cs", SRC_APP / "win" / "Program.cs"),
                     ("tray.cs", SRC_APP / "tray.cs"), ("update-verify.mjs", SRC_APP / "update-verify.mjs")]:
        if p.exists():
            src[label] = {"lines": line_count(p), "bytes": p.stat().st_size}
    # 前端 TS/TSX 行数（插件工作副本 ui2 及其它 src）
    ui2 = SRC_PLUGIN / "src" / "ui2"
    if ui2.exists():
        n_lines = 0
        n_files = 0
        for p in list(ui2.rglob("*.ts")) + list(ui2.rglob("*.tsx")):
            n_files += 1
            n_lines += line_count(p) or 0
        src["ui2_ts_tsx"] = {"files": n_files, "lines": n_lines}
    src_all = SRC_PLUGIN / "src"
    if src_all.exists():
        n_files = 0
        n_lines = 0
        for p in list(src_all.rglob("*.ts")) + list(src_all.rglob("*.tsx")):
            n_files += 1
            n_lines += line_count(p) or 0
        src["plugin_src_all_ts_tsx"] = {"files": n_files, "lines": n_lines}
    res["source_scale"] = src

    # 版本身份
    home_txt = read_text(APP_DIR / "home.txt")
    res["installed_home_txt"] = home_txt
    res["app_version"] = read_text(APP_DIR / "plugin" / "package.json")
    try:
        res["app_version"] = json.loads(res["app_version"]).get("version")
    except Exception:
        pass
    res["webview2_runtime"] = registry_value(
        __import__("winreg").HKEY_LOCAL_MACHINE,
        r"SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}", "pv")

    # 系统环境
    cpu_name = registry_value(__import__("winreg").HKEY_LOCAL_MACHINE,
                              r"HARDWARE\DESCRIPTION\System\CentralProcessor\0", "ProcessorNameString")
    vm = psutil.virtual_memory()
    res["system"] = {
        "platform": platform.platform(),
        "cpu": (cpu_name or "").strip(),
        "logical_cpus": psutil.cpu_count(logical=True),
        "physical_cpus": psutil.cpu_count(logical=False),
        "ram_total_GB": round(vm.total / 1024 ** 3, 2),
        "python": sys.version.split()[0],
    }
    return res


# ---------------------------------------------------------------- dynamic baseline
def run_one_start(start_index, idle_sec, timeout_sec=40):
    """启动一次，返回这次冷启动 + 空闲采样的结果。"""
    kill_app()
    # 等端口释放
    t_wait = time.time() + 10
    while time.time() < t_wait and (port_open() or app_processes()):
        time.sleep(0.2)
    time.sleep(2.0)  # 两次启动之间留 2 秒

    uia_lines = []
    ps_file = str(HERE / "wait_home.ps1")
    uia = subprocess.Popen(
        ["powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", ps_file, "-TimeoutSec", str(timeout_sec + 5)],
        stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, encoding="utf-8", errors="replace",
        creationflags=0x08000000,
    )

    def reader():
        for line in uia.stdout:
            uia_lines.append(line.strip())
    th = threading.Thread(target=reader, daemon=True)
    th.start()
    t_wait = time.time() + 15
    while time.time() < t_wait and not any(l.startswith(("READY", "HOME", "TIMEOUT")) for l in uia_lines):
        time.sleep(0.01)
    uia_ready = any(l.startswith("READY") for l in uia_lines)

    t0_ms = int(time.time() * 1000)
    t0_mono = time.monotonic()
    proc = subprocess.Popen([str(APP_EXE)], cwd=str(APP_DIR))
    main_pid = proc.pid

    result = {
        "run": start_index, "t0_unix_ms": t0_ms, "main_pid": main_pid, "uia_ready": uia_ready,
        "start": {},
    }
    first_seen = {}
    t_alive = None
    t_window = None
    t_home = None
    last_enum = 0.0
    last_alive = 0.0
    deadline = t0_mono + timeout_sec

    while time.monotonic() < deadline:
        now = time.monotonic()
        # 首页（UIA 轮询脚本给绝对时间戳）
        for line in uia_lines:
            if line.startswith("HOME "):
                home_abs_ms = int(line.split()[1])
                t_home = home_abs_ms - t0_ms
                break
        if t_home is not None:
            break
        # 窗口可见
        if t_window is None:
            wins = visible_main_windows(main_pid)
            if wins:
                t_window = round((time.monotonic() - t0_mono) * 1000, 1)
                result["start"]["window_title"] = wins[0][1]
        # /api/alive
        if t_alive is None and now - last_alive >= 0.04:
            last_alive = now
            if alive_ok():
                t_alive = round((now - t0_mono) * 1000, 1)
        # 进程出现时刻（每 80ms 枚举一次；create_time 是系统给的，精度 ~10ms）
        if now - last_enum >= 0.08:
            last_enum = now
            for info in app_processes():
                g = info["group"]
                if g not in first_seen:
                    first_seen[g] = round((info["create_time"] - t0_ms / 1000.0) * 1000, 1)
        time.sleep(0.02)

    if t_home is None:
        # 超时：收集诊断
        result["start"] = {**result["start"], "timeout": True, "alive_ms": t_alive, "window_ms": t_window,
                           "process_first_seen_ms": first_seen, "uia_lines": uia_lines[-5:]}
        try:
            proc.wait(timeout=1)
        except Exception:
            pass
        try:
            uia.kill()
        except Exception:
            pass
        kill_app()
        return result

    end_elapsed = round(time.monotonic() - t0_mono, 3)
    alive_ms = t_alive if t_alive is not None else end_elapsed * 1000
    result["start"] = {
        "window_title": result["start"].get("window_title"),
        "window_visible_ms": t_window,
        "alive_ms": alive_ms,
        "home_interactive_ms": t_home,
        "process_first_seen_ms": first_seen,
    }

    # ---- 空闲采样：首页出现后 idle_sec 秒，每 1 秒一次
    samples = []
    t_idle0 = time.monotonic()
    next_at = t_idle0
    while True:
        el = time.monotonic() - t_idle0
        snap = snapshot()
        samples.append({
            "t": round(el, 2),
            "rss_mb": snap["total"]["rss_mb"],
            "private_mb": snap["total"]["private_mb"],
            "cpu_s": snap["total"]["cpu_s"],
            "count": snap["total"]["count"],
            "groups": snap["groups"],
        })
        if el >= idle_sec:
            break
        next_at += 1.0
        sleep_for = next_at - time.monotonic()
        if sleep_for > 0:
            time.sleep(sleep_for)

    # ---- 汇总
    wall = samples[-1]["t"] - samples[0]["t"]
    cpu_delta = samples[-1]["cpu_s"] - samples[0]["cpu_s"]
    rss_series = [s["rss_mb"] for s in samples]
    tail = rss_series[-3:]  # 最后 3 次采样（≈58–60s）
    logical = psutil.cpu_count(logical=True) or 1
    groups_tail = {}
    for g in samples[-1]["groups"]:
        vals = [s["groups"].get(g, {}).get("rss_mb", 0) for s in samples[-3:]]
        cnt = samples[-1]["groups"].get(g, {}).get("count")
        groups_tail[g] = {"rss_mb_avg_tail3": round(sum(vals) / len(vals), 2), "count_end": cnt}
    result["idle"] = {
        "seconds": round(wall, 2),
        "samples": len(samples),
        "rss_end_of_window_mb": round(statistics.mean(tail), 2),
        "rss_avg_mb": round(statistics.mean(rss_series), 2),
        "rss_first_mb": rss_series[0],
        "rss_max_mb": max(rss_series),
        "groups_at_end": groups_tail,
        "cpu_seconds_in_window": round(cpu_delta, 4),
        "idle_cpu_pct_of_one_core": round(cpu_delta / wall * 100, 2) if wall > 0 else None,
        "idle_cpu_pct_of_machine": round(cpu_delta / wall * 100 / logical, 3) if wall > 0 else None,
        "logical_cpus": logical,
    }
    result["_samples"] = samples

    # ---- 清理
    try:
        uia.kill()
    except Exception:
        pass
    kill_app()
    return result


def collect_dynamic(runs, idle_sec):
    out = {"runs": []}
    for i in range(1, runs + 1):
        r = run_one_start(i, idle_sec)
        out["runs"].append(r)
        if r.get("idle"):
            s = r["start"]
            print(f"[run {i}] home={s['home_interactive_ms']}ms alive={s['alive_ms']}ms window={s['window_visible_ms']}ms "
                  f"| idle rss={r['idle']['rss_end_of_window_mb']}MB cpu={r['idle']['idle_cpu_pct_of_one_core']}%/core")
        else:
            print(f"[run {i}] TIMEOUT: {r.get('start')}")
    ok = [r for r in out["runs"] if r.get("idle")]
    if ok:
        homes = [r["start"]["home_interactive_ms"] for r in ok]
        alive = [r["start"]["alive_ms"] for r in ok]
        rss = [r["idle"]["rss_end_of_window_mb"] for r in ok]
        cpu = [r["idle"]["idle_cpu_pct_of_one_core"] for r in ok]
        out["summary"] = {
            "runs_ok": len(ok),
            "home_ms": homes, "home_median_ms": statistics.median(homes),
            "alive_ms": alive, "alive_median_ms": statistics.median(alive),
            "idle_rss_mb": rss, "idle_rss_median_mb": statistics.median(rss),
            "idle_cpu_pct_one_core": cpu, "idle_cpu_median_pct_one_core": statistics.median(cpu),
        }
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--static-only", action="store_true")
    ap.add_argument("--dynamic", action="store_true")
    ap.add_argument("--runs", type=int, default=3)
    ap.add_argument("--idle", type=int, default=60)
    ap.add_argument("--tag", default="baseline")
    args = ap.parse_args()

    res_dir = HERE / "results"
    res_dir.mkdir(parents=True, exist_ok=True)
    ts = datetime.now().strftime("%Y%m%d-%H%M%S")

    data = {"meta": {"tool": "measure_m0.py", "version": 1, "ts": datetime.now().astimezone().isoformat(timespec="seconds"),
                     "pc": platform.node()}}
    print("== static ==")
    data["static"] = collect_static()
    print(json.dumps(data["static"], ensure_ascii=False, indent=2))

    if args.dynamic and not args.static_only:
        print("== dynamic ==")
        data["dynamic"] = collect_dynamic(args.runs, args.idle)

    out = res_dir / f"{args.tag}-{ts}.json"
    out.write_text(json.dumps(data, ensure_ascii=False, indent=2), encoding="utf-8")
    print("saved", out)


if __name__ == "__main__":
    main()
