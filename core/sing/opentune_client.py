"""OpenTune 控制接口（OTCP v1）的最小 Python 客户端：起隐藏的 OpenTune 进程，导入干声、自动修音、导出 WAV。

OpenTune 是 AGPL-3.0 软件；这里只通过它的本机控制接口调用，不改它、不链接它。
接口细节：JSON-RPC 2.0 + NDJSON，连 127.0.0.1:<discovery 里的 port>，先 session.hello 带 token。
"""
from __future__ import annotations

import json
import os
import socket
import subprocess
import time
from pathlib import Path


def _read_discovery(directory: Path, pid: int, timeout: float) -> dict | None:
    """等某个 pid 的 discovery 文件出现并读出来。"""
    end = time.time() + timeout
    while time.time() < end:
        try:
            for f in directory.glob("*.json"):
                try:
                    rec = json.loads(f.read_text(encoding="utf-8"))
                except Exception:
                    continue
                if rec.get("pid") == pid:
                    return rec
        except FileNotFoundError:
            pass
        time.sleep(0.25)
    return None


class Otcp:
    def __init__(self, port: int, token: str):
        self.sock = socket.create_connection(("127.0.0.1", port), timeout=30)
        self.sock.settimeout(120)
        self.buf = b""
        self.seq = 0
        self.tmp = self.sock.makefile("rwb")
        self._send("session.hello", {"token": token, "protocol": "1.0", "client": {"name": "xiaoman-cover", "version": "0.2.0"}})

    def _send(self, method: str, params: dict):
        self.seq += 1
        msg = {"jsonrpc": "2.0", "id": "p%d" % self.seq, "method": method, "params": params}
        self.tmp.write((json.dumps(msg) + "\n").encode("utf-8"))
        self.tmp.flush()
        while True:
            line = self.tmp.readline()
            if not line:
                raise RuntimeError("OpenTune 控制连接断了")
            try:
                res = json.loads(line)
            except Exception:
                continue
            if res.get("id") != msg["id"]:
                continue
            if "error" in res:
                err = res["error"]
                raise RuntimeError("OpenTune 拒绝 %s：%s" % (method, err.get("message") or err))
            return res.get("result")

    def call(self, method: str, params: dict | None = None):
        return self._send(method, params or {})

    def wait_job(self, job_id: str, timeout: float = 300.0) -> dict:
        end = time.time() + timeout
        while time.time() < end:
            job = (self.call("job.get", {"jobId": job_id}) or {}).get("job") or {}
            state = job.get("state")
            if state == "succeeded":
                return job
            if state in ("failed", "cancelled"):
                raise RuntimeError("OpenTune 任务失败：%s" % json.dumps(job, ensure_ascii=False)[:300])
            time.sleep(0.5)
        raise RuntimeError("OpenTune 任务超时：%s" % job_id)

    def close(self):
        try:
            self.tmp.close()
        except Exception:
            pass
        try:
            self.sock.close()
        except Exception:
            pass


DEFAULT_KEY = {"root": 0, "scale": "major"}
DEFAULT_PARAMS = {"retuneSpeed": 0.15, "vibratoDepth": 0.0, "vibratoRateHz": 7.5, "noteSplitCents": 80}


def run_opentune(exe: Path, dry: Path, out: Path, work_dir: Path, key: dict | None = None,
                 params: dict | None = None, timeout: float = 600.0, log=print) -> None:
    """干声 -> OpenTune 自动修音 -> out。起隐藏窗口进程，跑完关掉。"""
    exe = Path(exe)
    if not exe.exists():
        raise RuntimeError("没找到 OpenTune：%s" % exe)
    disc_dir = Path(work_dir) / "ot-disc"
    disc_dir.mkdir(parents=True, exist_ok=True)
    for old in disc_dir.glob("*.json"):
        try:
            old.unlink()
        except OSError:
            pass
    log("open-tune: 启动 OpenTune（隐藏窗口）")
    # 不加 CREATE_NO_WINDOW：GUI 程序带了反而起不来；隐藏靠 --headless
    proc = subprocess.Popen(
        [str(exe), "--control-api", "--headless", "--control-api-dir=%s" % disc_dir],
        cwd=str(exe.parent),
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
    )
    client = None
    try:
        rec = _read_discovery(disc_dir, proc.pid, timeout=90)
        if not rec:
            raise RuntimeError("OpenTune 控制接口没起来（没有 discovery 文件）")
        client = Otcp(int(rec["port"]), rec["token"])
        client.call("ui.dismiss", {"target": "dialogs", "confirm": True})
        imp = client.call("import.start", {"items": [{"path": str(Path(dry).resolve())}], "layout": "single", "newTrack": True, "generateNotes": True})
        client.wait_job(imp["job"]["jobId"])
        proj = client.call("project.get", {})
        content_id = proj["asOf"]["contents"][0]["contentId"]
        # 导入后音符分析是异步的：等它先出音符，再修音（否则 NOT_READY）
        deadline = time.time() + 180
        notes = {}
        while time.time() < deadline:
            try:
                notes = client.call("content.getNotes", {"contentId": content_id})
            except Exception:
                notes = {}
            if notes.get("totalCount") or notes.get("notes"):
                break
            time.sleep(1.0)
        # content.getNotes 不返回 revision：版本号从 project.get 的 contents[0] 拿。
        # 等音符分析结束：revision 连续 3 次不变才算稳定。
        def content_revision() -> str | None:
            p = client.call("project.get", {})
            return ((p.get("asOf") or {}).get("contents") or [{}])[0].get("revision")

        last, stable = None, 0
        while time.time() < deadline + 120:
            rev = content_revision()
            if rev and rev == last:
                stable += 1
                if stable >= 3:
                    break
            else:
                stable = 0
            last = rev
            time.sleep(1.0)
        tune = None
        for _ in range(8):
            revision = content_revision()
            if not revision:
                time.sleep(0.8)
                continue
            try:
                tune = client.call("content.autoTune", {
                    "contentId": content_id, "mode": "regenerate", "expectedRevision": revision,
                    "key": key or DEFAULT_KEY, "params": params or DEFAULT_PARAMS,
                })
                break
            except RuntimeError as e:
                if "REVISION_CONFLICT" not in str(e):
                    raise
                time.sleep(0.8)
        if tune is None:
            raise RuntimeError("自动修音一直遇到版本冲突")
        if not tune.get("applied", True):
            raise RuntimeError("自动修音没应用：%s" % json.dumps(tune, ensure_ascii=False)[:200])
        track_id = next((t["trackId"] for t in proj.get("tracks", []) if t.get("placementCount", 0) > 0), None)
        if track_id is None:
            raise RuntimeError("导入后没找到带音频的轨道")
        ex = client.call("export.start", {"kind": "track", "target": {"trackId": track_id}, "path": str(Path(out).resolve()), "ifExists": "overwrite"})
        client.wait_job(ex["job"]["jobId"])
        if not Path(out).exists() or Path(out).stat().st_size < 1000:
            raise RuntimeError("OpenTune 导出失败：%s 没生成" % out)
        log("open-tune: 修音完成 %s" % out)
    finally:
        if client:
            client.close()
        try:
            proc.terminate()
            proc.wait(timeout=10)
        except Exception:
            try:
                proc.kill()
            except Exception:
                pass
