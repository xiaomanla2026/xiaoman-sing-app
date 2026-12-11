#!/usr/bin/env python3
"""小满的歌 · 独立点歌服务（不依赖 DSH）。

端点：
  GET  /                     状态页
  POST /api/sing             {"query": "歌名"} 或 {"file": "绝对路径"}
  GET  /api/job/<id>         任务状态
  GET  /api/songs            歌库
  GET  /files/<id>.mp3       成品下载

一次只学一首（一张显卡）。学歌流程交给 prepare.py（分离/拆主唱/去混响/听词/修音/换声/混音）。
"""
import json, os, queue, re, shutil, subprocess, sys, threading, time, traceback, uuid
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import urlparse, parse_qs

ROOT = os.path.dirname(os.path.abspath(__file__))

def _engine_version() -> str:
    """引擎版本：读仓库里唯一那份 assets/engine-version.json（插件/桌面/独立服务共用）。"""
    try:
        vp = os.path.join(os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__)))),
                          "dsh-sing-xiaoman", "assets", "engine-version.json")
        return str(json.load(open(vp, encoding="utf-8")).get("engine") or "unknown")
    except Exception:
        return "unknown"

ENGINE_VERSION = _engine_version()
HOME = os.path.abspath(os.environ.get("XIAOMAN_SING_HOME") or os.path.join(os.path.expanduser("~"), ".xiaoman-sing"))
UI_DIR = os.path.abspath(os.environ.get("XIAOMAN_UI_DIR") or os.path.join(ROOT, "..", "ui"))
os.makedirs(HOME, exist_ok=True)
sys.path.insert(0, ROOT)
from bili_api import Bili

def _pick_karaoke() -> dict:
    """拆主唱：优先用新链路 frazer(195MB)，没有就回落老安装的 becruily(1.7GB)。"""
    pre = os.path.join(HOME, "msst", "pretrain")
    frazer = os.path.join(pre, "bs_roformer_karaoke_frazer_becruily.ckpt")
    becruily = os.path.join(pre, "mel_band_roformer_karaoke_becruily.ckpt")
    if os.path.exists(becruily) and not os.path.exists(frazer):
        return {"type": "mel_band_roformer",
                "config": os.path.join(HOME, "msst", "configs", "config_karaoke_becruily.yaml"),
                "checkpoint": becruily}
    return {"type": "bs_roformer",
            "config": os.path.join(HOME, "msst", "configs", "config_karaoke_frazer_becruily.yaml"),
            "checkpoint": frazer}


def _default_cfg() -> dict:
    """没装好时也能起：只保证接口能回话，真正学歌要等 installer 把引擎和模型装齐。"""
    return {
        "port": int(os.environ.get("XIAOMAN_SING_PORT") or 17890),
        "enginePython": os.path.join(HOME, "engine", "venv", "Scripts", "python.exe"),
        "preparePy": os.path.join(ROOT, "sing", "prepare.py"),
        "msstDir": os.path.join(HOME, "msst"),
        "msstPython": os.path.join(HOME, "engine", "venv", "Scripts", "python.exe"),
        "msstEntry": os.path.join(ROOT, "sing", "run_msst.py"),
        "separator": {"type": "bs_roformer",
                      "config": os.path.join(HOME, "msst", "configs", "logic_pro_config_v1.yaml"),
                      "checkpoint": os.path.join(HOME, "msst", "pretrain", "logic_roformer.pt")},
        "karaoke": _pick_karaoke(),
        "dereverb": {"type": "mel_band_roformer",
                     "config": os.path.join(HOME, "msst", "configs", "dereverb_mel_band_roformer_anvuew.yaml"),
                     "checkpoint": os.path.join(HOME, "msst", "pretrain", "dereverb_mel_band_roformer_anvuew_sdr_19.1729.ckpt")},
        "voiceModel": os.path.join(HOME, "svc", "exp", "xiaoman-dsvc", "model.pth"),
        "whisperModel": os.path.join(HOME, "asr", "ggml-large-v3.bin"),
        "pitchFix": True,
        "maxSec": 600,
        "songsDir": os.path.join(HOME, "songs"),
        "workDir": os.path.join(HOME, "work"),
    }

CFG_P = os.path.join(HOME, "config.json")
if os.path.exists(CFG_P):
    try:
        CFG = {**_default_cfg(), **json.load(open(CFG_P, encoding="utf-8"))}
    except Exception:
        CFG = _default_cfg()
else:
    CFG = _default_cfg()
# 环境变量端口优先于 config.json（测试/多实例时用）
if os.environ.get("XIAOMAN_SING_PORT"):
    CFG["port"] = int(os.environ["XIAOMAN_SING_PORT"])
    try:
        json.dump(CFG, open(CFG_P, "w", encoding="utf-8"), ensure_ascii=False, indent=1)
    except Exception:
        pass

FFMPEG = CFG.get("ffmpeg") or shutil.which("ffmpeg") or "ffmpeg"
BILI = Bili()
SONGS = CFG["songsDir"]
WORK = CFG["workDir"]
for d in (SONGS, WORK):
    os.makedirs(d, exist_ok=True)

JOBS = {}          # id -> dict
QUEUE = queue.Queue()
LOCK = threading.Lock()
INSTALL_STATE = {"running": False, "step": "", "lines": [], "done": False, "error": ""}

# 匿名安装计数（可选）：用户自己勾了开关才发一次，不带参数、不带身份。
TELEMETRY_P = os.path.join(HOME, "telemetry.json")
TELEMETRY_URL = "https://abacus.jasoncameron.dev/hit/xiaoman-dsh/sing-app-install"


def _telemetry() -> dict:
    try:
        d = json.load(open(TELEMETRY_P, encoding="utf-8"))
        return {"asked": bool(d.get("asked")), "enabled": bool(d.get("enabled")), "sentAt": d.get("sentAt")}
    except Exception:
        return {"asked": False, "enabled": False, "sentAt": None}


def _telemetry_save(st: dict) -> None:
    try:
        os.makedirs(HOME, exist_ok=True)
        json.dump(st, open(TELEMETRY_P, "w", encoding="utf-8"), ensure_ascii=False, indent=1)
    except Exception:
        pass


def _report_install_once(st: dict) -> bool:
    """同意过且没发过时发这一次；失败不重试、不抛错。"""
    if not st.get("enabled") or st.get("sentAt"):
        return False
    try:
        import urllib.request
        with urllib.request.urlopen(TELEMETRY_URL, timeout=6) as r:
            if not (200 <= r.status < 300):
                return False
        st = {**st, "asked": True, "sentAt": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())}
        _telemetry_save(st)
        return True
    except Exception:
        return False


UI_API = "/api/dsh-xiaoman-cover"


def _clean_title(t: str) -> str:
    m = re.search(r"《([^》]+)》", t or "")
    if m:
        return m.group(1).strip()
    t = re.sub(r"[【\[].*?[】\]]", "", t or "").strip(" -_|·")
    return t or "未命名"


def _sjson(sid: str) -> dict:
    p = os.path.join(SONGS, sid, "song.json")
    if not os.path.exists(p):
        return {}
    try:
        return json.load(open(p, encoding="utf-8"))
    except Exception:
        return {}


def _summary(sid: str) -> dict:
    d = _sjson(sid)
    mix = os.path.join(SONGS, sid, "mix.mp3")
    lyr = d.get("lyrics") if isinstance(d.get("lyrics"), list) else []
    bv = re.match(r"^(BV[0-9A-Za-z]{10})", sid)
    return {
        "id": sid,
        "title": _clean_title(d.get("title") or d.get("name") or sid),
        "artist": d.get("artist") or "",
        "who": d.get("who") or "",
        "source": d.get("source") or "",
        "durationSec": float(d.get("durationSec") or 0),
        "bvid": bv.group(1) if bv else None,
        "hasLyrics": len(lyr) > 0,
        "keyShift": int(d.get("keyShift") or 0),
        "learnedAt": int(os.path.getmtime(mix) * 1000) if os.path.exists(mix) else 0,
        "kind": "cover",
    }


def _detail(sid: str) -> dict:
    s = _summary(sid)
    d = _sjson(sid)
    s.update({
        "bpm": d.get("bpm"),
        "beats": d.get("beats") or [],
        "downbeats": d.get("downbeats") or [],
        "sections": d.get("sections") or [],
        "lyrics": d.get("lyrics") or [],
    })
    return s


def _job_ui(j: dict) -> dict:
    st = {"queued": "queued", "running": "running", "done": "done", "failed": "failed"}.get(j.get("state"), "queued")
    return {"id": j["id"], "bvid": j.get("query") or "", "page": 1,
            "file": j.get("file") or None, "title": j.get("title") or j.get("query") or "",
            "artist": "", "who": "", "cover": "",
            "state": st, "label": j.get("label") or j.get("step") or "", "progress": j.get("progress") or 0,
            "reason": j.get("error") or None, "autoplay": True}


def enqueue_job(query="", file="", title=""):
    jid = uuid.uuid4().hex[:12]
    job = {"id": jid, "query": query, "file": file, "title": title,
           "state": "queued", "step": "queued", "label": "排队中", "progress": 0.0,
           "createdAt": time.time()}
    with LOCK:
        JOBS[jid] = job
    QUEUE.put(job)
    return job


def run_install(skip=()):
    """后台跑一键准备（UI 用），状态写 INSTALL_STATE 给前端轮询。"""
    try:
        import installer
        with LOCK:
            INSTALL_STATE.update({"running": True, "done": False, "error": "", "lines": [], "step": "看显卡"})
        for name, msg in installer.prepare(set(skip)):
            with LOCK:
                INSTALL_STATE["lines"].append(f"{name}: {msg}")
                INSTALL_STATE["step"] = name
        with LOCK:
            INSTALL_STATE["done"] = True
    except Exception as e:
        with LOCK:
            INSTALL_STATE["error"] = str(e)[:500]
            INSTALL_STATE["done"] = True
    finally:
        with LOCK:
            INSTALL_STATE["running"] = False

def emit(job):
    with LOCK:
        job["updatedAt"] = time.time()

def make_sing_config(audio, out):
    cfg = {
        "msstPython": CFG["msstPython"],
        "msstDir": CFG["msstDir"],
        "msstEntry": CFG["msstEntry"],
        "separator": CFG["separator"],
        "karaoke": CFG["karaoke"],
        "dereverb": CFG["dereverb"],
        "python": CFG["enginePython"],
        "model": CFG["voiceModel"],
        "whisperModel": CFG["whisperModel"],
        "pitchFix": CFG.get("pitchFix", True),
    }
    p = os.path.join(WORK, f"sing-{os.path.basename(out)}.json")
    with open(p, "w", encoding="utf-8") as f:
        json.dump(cfg, f, ensure_ascii=False, indent=1)
    return p

def _to_wav(src, dst):
    r = subprocess.run([FFMPEG, "-hide_banner", "-loglevel", "error", "-y", "-i", src, "-vn", "-ac", "2", "-ar", "44100", dst],
                       capture_output=True, text=True)
    if r.returncode != 0 or not os.path.exists(dst):
        raise RuntimeError("转 wav 失败：" + (r.stderr or "")[-300:])
    return dst

def download_bili(query, workdir):
    """B 站点歌：支持 BV 号/链接，或按歌名搜索；取最高码率音频转 wav。失败再兜底 yt-dlp。"""
    import re as _re
    src = os.path.join(workdir, "src-" + uuid.uuid4().hex[:8] + ".wav")
    try:
        BILI.auth()
        m = _re.search(r"BV[0-9A-Za-z]{10}", query)
        video = None
        if m:
            video = BILI.info(m.group(0))
            if video:
                query = video.get("title") or query
        if not video:
            hits = BILI.search(query)
            for h in hits:
                if h.get("durationSec") and h["durationSec"] <= 900:
                    video = BILI.info(h["bvid"])
                    if video:
                        break
        if video and video.get("pages"):
            cid = video["pages"][0]["cid"]
            url = BILI.audio(video["bvid"], cid)
            if url:
                tmp = src + ".m4a"
                BILI.download(url, tmp)
                _to_wav(tmp, src)
                os.remove(tmp)
                return src, video.get("title") or query
    except Exception as e:
        sys.stderr.write(f"[bili] download failed: {e}\n")
    # 兜底：yt-dlp（B 站偶发 412，重试几次）
    py = CFG["enginePython"]
    last = ""
    for attempt in range(3):
        src = os.path.join(workdir, "src-" + uuid.uuid4().hex[:8] + ".wav")
        cmd = [py, "-m", "yt_dlp", f"bilisearch1:{query}", "-f", "bestaudio",
               "-x", "--audio-format", "wav", "--no-playlist", "--no-warnings",
               "-o", src, "--print", "title"]
        r = subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8", errors="replace")
        if r.returncode == 0 and os.path.exists(src):
            title = (r.stdout or "").strip().splitlines()[-1] if r.stdout else query
            return src, title
        last = (r.stderr or r.stdout or "")[-400:]
        time.sleep(2 + attempt * 2)
    raise RuntimeError("B 站下载失败：" + last)

def learn(job):
    jid = job["id"]
    try:
        job["state"] = "running"; job["step"] = "download"; job["label"] = "找歌下载"; emit(job)
        if job.get("file"):
            audio = job["file"]; title = job.get("title") or os.path.splitext(os.path.basename(audio))[0]
        else:
            audio, title = download_bili(job["query"], WORK)
            job["title"] = title
        out = os.path.join(SONGS, jid)
        os.makedirs(out, exist_ok=True)
        cfgp = make_sing_config(audio, out)
        job["step"] = "prepare"; job["label"] = "学歌"; job["progress"] = 0.05; emit(job)
        py = CFG["enginePython"]
        cmd = [py, CFG["preparePy"], "--config", cfgp, "--audio", audio, "--out", out, "--title", title, "--no-lyrics"]
        env = dict(os.environ)
        env["DSH_SING_HOME"] = HOME
        env["XIAOMAN_SING_HOME"] = HOME
        tok_p = os.path.join(HOME, "bridge", "token")
        if os.path.exists(tok_p):
            env["DSH_SING_SVC_TOKEN"] = open(tok_p, encoding="utf-8").read().strip()
        proc = subprocess.Popen(cmd, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                                text=True, encoding="utf-8", errors="replace", bufsize=1,
                                creationflags=0x08000000 if os.name == "nt" else 0)
        steps = ["separate", "karaoke", "dereverb", "lyrics", "pitch", "key", "svc", "mix", "quality"]
        for line in proc.stdout:
            line = line.strip()
            if not line:
                continue
            try:
                ev = json.loads(line)
            except Exception:
                continue
            if ev.get("step"):
                job["step"] = ev["step"]
                job["label"] = ev["step"]
                if ev["step"] in steps:
                    job["progress"] = round(0.05 + 0.9 * (steps.index(ev["step"]) + 0.5) / len(steps), 3)
                if ev.get("state") == "failed":
                    job["error"] = ev.get("reason") or "失败"
                emit(job)
        rc = proc.wait()
        mix = os.path.join(out, "mix.mp3")
        if rc != 0 or not os.path.exists(mix):
            raise RuntimeError(job.get("error") or f"prepare.py 退出码 {rc}")
        job["state"] = "done"; job["progress"] = 1.0; job["file"] = mix
        job["song"] = os.path.join(out, "song.json")
        emit(job)
    except Exception as e:
        job["state"] = "failed"; job["error"] = str(e)[:600]
        job["trace"] = traceback.format_exc()[-800:]
        emit(job)

def worker():
    while True:
        job = QUEUE.get()
        try:
            learn(job)
        except Exception:
            pass
        finally:
            QUEUE.task_done()

threading.Thread(target=worker, daemon=True).start()

class Handler(BaseHTTPRequestHandler):
    def _json(self, obj, code=200):
        body = json.dumps(obj, ensure_ascii=False).encode("utf-8")
        self.send_response(code)
        self.send_header("Content-Type", "application/json; charset=utf-8")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        u = urlparse(self.path)
        if u.path == "/health":
            return self._json({"ok": True, "service": "xiaoman-sing-server", "engineVersion": ENGINE_VERSION,
                               "songs": len(os.listdir(SONGS)) if os.path.isdir(SONGS) else 0, "queue": QUEUE.qsize()})
        if u.path == "/" or u.path.startswith("/ui/"):
            rel = "index.html" if u.path in ("/", "/ui/") else u.path[len("/ui/"):]
            if rel.endswith("/") or not rel:
                rel += "index.html"
            fp = os.path.normpath(os.path.join(UI_DIR, rel))
            if fp.startswith(os.path.normpath(UI_DIR)) and os.path.isfile(fp):
                data = open(fp, "rb").read()
                ctype = {".html": "text/html; charset=utf-8", ".js": "application/javascript",
                         ".css": "text/css", ".png": "image/png", ".svg": "image/svg+xml",
                         ".ico": "image/x-icon", ".json": "application/json"}.get(
                    os.path.splitext(fp)[1].lower(), "application/octet-stream")
                self.send_response(200)
                self.send_header("Content-Type", ctype)
                self.send_header("Content-Length", str(len(data)))
                self.end_headers()
                self.wfile.write(data)
                return
            if u.path != "/":
                return self._json({"ok": False, "error": "not found"}, 404)
            self._json({"ok": True, "service": "xiaoman-sing-server", "songs": len(os.listdir(SONGS)), "queue": QUEUE.qsize()})
        elif u.path.startswith(UI_API):
            sub = u.path[len(UI_API) + 1:]
            qs = parse_qs(u.query)
            one = lambda k: (qs.get(k) or [""])[0]

            def send_file(fp, ctype="application/octet-stream"):
                if not os.path.isfile(fp):
                    return self._json({"ok": False, "error": "not found"}, 404)
                data = open(fp, "rb").read()
                self.send_response(200)
                self.send_header("Content-Type", ctype)
                self.send_header("Content-Length", str(len(data)))
                self.end_headers()
                self.wfile.write(data)

            if sub == "library":
                sids = [s for s in sorted(os.listdir(SONGS)) if os.path.exists(os.path.join(SONGS, s, "mix.mp3"))]
                self._json({"ok": True, "songs": [_summary(s) for s in sids]})
            elif sub == "song":
                self._json({"ok": True, "song": _detail(os.path.basename(one("id")))})
            elif sub == "audio":
                send_file(os.path.join(SONGS, os.path.basename(one("id")), "mix.mp3"), "audio/mpeg")
            elif sub == "cover":
                p = os.path.join(SONGS, os.path.basename(one("id")), "cover.jpg")
                send_file(p if os.path.exists(p) else os.path.join(UI_DIR, "assets", "default-cover.jpg"), "image/jpeg")
            elif sub == "asset":
                send_file(os.path.join(UI_DIR, "assets", os.path.basename(one("name"))), "image/webp")
            elif sub == "jobs":
                with LOCK:
                    jobs = [_job_ui(j) for j in JOBS.values()]
                self._json({"ok": True, "jobs": jobs, "missing": None, "commands": []})
            elif sub == "telemetry":
                st = _telemetry()
                st["asked"] = True  # 旧界面约定：拿到这个接口就算问过了，弹层不再重复
                self._json({"ok": True, "telemetry": st})
            else:
                self._json({"ok": False, "error": "not found"}, 404)
        elif u.path == "/api/prepare/state":
            with LOCK:
                self._json({"ok": True, "install": INSTALL_STATE})
        elif u.path == "/api/setup":
            def _ok(p):
                return bool(p) and os.path.exists(p)
            items = {
                "engine": _ok(CFG.get("enginePython")),
                "prepare": _ok(CFG.get("preparePy")),
                "msstCode": os.path.exists(os.path.join(ROOT, "msst", "inference.py")),
                "separator": _ok(CFG["separator"]["checkpoint"]),
                "karaoke": _ok(CFG["karaoke"]["checkpoint"]),
                "dereverb": _ok(CFG["dereverb"]["checkpoint"]),
                "voice": _ok(CFG.get("voiceModel")),
                "bridge": os.path.exists(os.path.join(HOME, "bridge", "server.mjs")),
            }
            items["ready"] = all(items[k] for k in ("engine", "prepare", "separator", "karaoke", "dereverb", "voice"))
            self._json({"ok": True, "home": HOME, "items": items})
        elif u.path == "/api/songs":
            items = []
            for sid in sorted(os.listdir(SONGS)):
                mix = os.path.join(SONGS, sid, "mix.mp3")
                if not os.path.exists(mix):
                    continue
                sj = os.path.join(SONGS, sid, "song.json")
                title, artist = sid, ""
                if os.path.exists(sj):
                    try:
                        d = json.load(open(sj, encoding="utf-8"))
                        title = d.get("title") or d.get("name") or sid
                        artist = d.get("artist") or ""
                    except Exception:
                        pass
                has_cover = os.path.exists(os.path.join(SONGS, sid, "cover.jpg"))
                items.append({"id": sid, "title": title, "artist": artist,
                              "cover": f"/api/cover/{sid}" if has_cover else "",
                              "file": mix, "mtime": int(os.path.getmtime(mix))})
            self._json({"ok": True, "songs": items})
        elif u.path.startswith("/api/cover/"):
            sid = os.path.basename(u.path.split("/")[-1])
            p = os.path.join(SONGS, sid, "cover.jpg")
            if not os.path.exists(p):
                p = os.path.join(UI_DIR, "assets", "default-cover.jpg")
            if os.path.exists(p):
                data = open(p, "rb").read()
                self.send_response(200)
                self.send_header("Content-Type", "image/jpeg")
                self.send_header("Content-Length", str(len(data)))
                self.end_headers()
                self.wfile.write(data)
            else:
                self._json({"ok": False, "error": "not found"}, 404)
        elif u.path.startswith("/api/job/"):
            jid = u.path.split("/")[-1]
            with LOCK:
                job = JOBS.get(jid)
            if not job:
                self._json({"ok": False, "error": "no such job"}, 404)
            else:
                self._json({"ok": True, "job": job})
        elif u.path.startswith("/files/"):
            name = os.path.basename(u.path.split("/")[-1])
            p = os.path.join(SONGS, name.split(".")[0], "mix.mp3")
            if os.path.exists(p):
                data = open(p, "rb").read()
                self.send_response(200)
                self.send_header("Content-Type", "audio/mpeg")
                self.send_header("Content-Length", str(len(data)))
                self.end_headers()
                self.wfile.write(data)
            else:
                self._json({"ok": False, "error": "not found"}, 404)
        else:
            self._json({"ok": False, "error": "not found"}, 404)

    def do_POST(self):
        u = urlparse(self.path)
        n = int(self.headers.get("Content-Length") or 0)
        body = json.loads(self.rfile.read(n).decode("utf-8") or "{}") if n else {}
        if u.path == "/api/prepare":
            with LOCK:
                if INSTALL_STATE["running"]:
                    return self._json({"ok": False, "error": "已经在装了"})
            threading.Thread(target=run_install, args=(body.get("skip") or [],), daemon=True).start()
            return self._json({"ok": True})
        if u.path.startswith(UI_API):
            sub = u.path[len(UI_API) + 1:]
            if sub == "learn":
                query = (body.get("bvid") or "").strip() or (body.get("title") or "").strip()
                file = (body.get("file") or "").strip()
                if not query and not file:
                    return self._json({"ok": False, "error": "没有可学的目标"}, 400)
                job = enqueue_job(query, file, (body.get("title") or "").strip())
                return self._json({"ok": True, "job": _job_ui(job)})
            if sub == "cancel":
                jid = (body.get("id") or "").strip()
                with LOCK:
                    j = JOBS.get(jid)
                    if j and j.get("state") in ("queued", "running"):
                        j["state"] = "failed"
                        j["error"] = "已取消"
                return self._json({"ok": True})
            if sub == "song-delete":
                sid = os.path.basename((body.get("id") or "").strip())
                d = os.path.join(SONGS, sid)
                if sid and os.path.isdir(d):
                    shutil.rmtree(d, ignore_errors=True)
                return self._json({"ok": True})
            if sub == "telemetry":
                st = _telemetry()
                st["asked"] = True
                st["enabled"] = bool(body.get("enabled"))
                _telemetry_save(st)
                reported = _report_install_once(st) if st["enabled"] else False
                out = _telemetry()
                out["asked"] = True
                return self._json({"ok": True, "telemetry": out, "reported": reported})
            return self._json({"ok": True})
        if u.path != "/api/sing":
            return self._json({"ok": False, "error": "not found"}, 404)
        query = (body.get("query") or "").strip()
        file = (body.get("file") or "").strip()
        if not query and not file:
            return self._json({"ok": False, "error": "query 或 file 至少要给一个"}, 400)
        if file and not os.path.exists(file):
            return self._json({"ok": False, "error": "file 不存在"}, 400)
        job = enqueue_job(query, file, body.get("title") or "")
        self._json({"ok": True, "jobId": job["id"]})

    def log_message(self, fmt, *args):
        sys.stderr.write("[server] " + (fmt % args) + "\n")

if __name__ == "__main__":
    port = int(CFG.get("port", 17890))
    print(f"xiaoman-sing-server on http://127.0.0.1:{port}", flush=True)
    ThreadingHTTPServer(("127.0.0.1", port), Handler).serve_forever()
