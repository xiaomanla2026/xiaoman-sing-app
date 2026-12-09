"""B 站搜索/取音频（游客身份，WBI 签名）。参考 dsh-sing-xiaoman/src/bili.ts 的实测实现：

- 不用登录：/x/frontend/finger/spi 拿 buvid，/x/web-interface/nav 拿 wbi_img
- 签名：参数排序 + wts + md5(query + mixinKey)，值里去掉 !'()*
- 搜索：/x/web-interface/wbi/search/type?search_type=video&keyword=...
- 音频：/x/player/wbi/playurl?bvid&cid&fnval=16 → dash.audio 取最高带宽
- 风控：连续请求会 412，串行 + 失败换身份重试一次
"""
import hashlib
import json
import re
import threading
import time
import urllib.parse
import urllib.request

UA = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36"
REFERER = "https://www.bilibili.com/"
MIXIN_TABLE = [
    46, 47, 18, 2, 53, 8, 23, 32, 15, 50, 10, 31, 58, 3, 45, 35, 27, 43, 5, 49, 33, 9, 42, 19, 29, 28, 14, 39, 12, 38, 41, 13,
    37, 48, 7, 16, 24, 55, 40, 61, 26, 17, 0, 1, 60, 51, 30, 4, 22, 25, 54, 21, 56, 59, 6, 63, 57, 62, 11, 36, 20, 34, 44, 52,
]


def _get(url, cookie=""):
    headers = {"User-Agent": UA, "Referer": REFERER}
    if cookie:
        headers["Cookie"] = cookie
    req = urllib.request.Request(url, headers=headers)
    with urllib.request.urlopen(req, timeout=15) as r:
        return json.loads(r.read().decode("utf-8", "replace"))


def _clean(v, maxlen=120):
    t = re.sub(r"<[^>]*>", "", str(v or ""))
    t = re.sub(r"&(amp|lt|gt|quot|#39|nbsp);",
               lambda m: {"amp": "&", "lt": "<", "gt": ">", "quot": '"', "#39": "'", "nbsp": " "}[m.group(1)], t)
    t = re.sub(r"[\x00-\x1f\x7f]", " ", t)
    return " ".join(t.split())[:maxlen]


def _clock_sec(text):
    total = 0
    for n in str(text or "").split(":"):
        total = total * 60 + (int(n) if n.isdigit() else 0)
    return total


class Bili:
    def __init__(self):
        self._s = None
        self._at = 0.0
        self._lock = threading.Lock()

    def auth(self, refresh=False):
        with self._lock:
            if not refresh and self._s and time.time() - self._at < 1800:
                return self._s
            spi = _get("https://api.bilibili.com/x/frontend/finger/spi")
            d = spi.get("data") or {}
            cookie = f"buvid3={d.get('b_3','')}; buvid4={d.get('b_4','')}"
            nav = _get("https://api.bilibili.com/x/web-interface/nav", cookie)
            wbi = (nav.get("data") or {}).get("wbi_img") or {}
            img = str(wbi.get("img_url", "")).rsplit("/", 1)[-1].split(".")[0]
            sub = str(wbi.get("sub_url", "")).rsplit("/", 1)[-1].split(".")[0]
            raw = img + sub
            mixin = "".join(raw[i] for i in MIXIN_TABLE if i < len(raw))[:32]
            self._s = {"cookie": cookie, "mixin": mixin}
            self._at = time.time()
            return self._s

    @staticmethod
    def sign(params, mixin):
        allp = {**params, "wts": int(time.time())}
        parts = []
        for k in sorted(allp):
            v = str(allp[k])
            v = re.sub(r"[!'()*]", "", v)
            parts.append(f"{urllib.parse.quote(k)}={urllib.parse.quote(v)}")
        query = "&".join(parts)
        w_rid = hashlib.md5((query + mixin).encode()).hexdigest()
        return f"{query}&w_rid={w_rid}"

    def search(self, keyword, page=1, retry=True):
        s = self.auth()
        params = {"search_type": "video", "keyword": keyword, "page": page}
        url = "https://api.bilibili.com/x/web-interface/wbi/search/type?" + self.sign(params, s["mixin"])
        try:
            body = _get(url, s["cookie"])
        except Exception:
            body = {}
        if body.get("code") != 0 or not (body.get("data") or {}).get("result"):
            if retry:
                self.auth(refresh=True)
                time.sleep(1.2)
                return self.search(keyword, page, retry=False)
            return []
        out = []
        for v in (body["data"]["result"] or [])[:20]:
            if not v.get("bvid"):
                continue
            out.append({
                "bvid": v["bvid"],
                "title": _clean(v.get("title"), 90),
                "up": _clean(v.get("author"), 30),
                "durationSec": _clock_sec(v.get("duration")),
                "views": int(v.get("play") or 0),
            })
        return out

    def info(self, bvid):
        body = _get(f"https://api.bilibili.com/x/web-interface/view?bvid={bvid}")
        d = body.get("data") or {}
        if not d.get("bvid"):
            return None
        pages = d.get("pages") or []
        return {
            "bvid": d["bvid"],
            "title": _clean(d.get("title"), 100),
            "up": _clean((d.get("owner") or {}).get("name"), 30),
            "durationSec": int(d.get("duration") or 0),
            "pages": [{"cid": int(p.get("cid") or 0), "page": int(p.get("page") or 1),
                       "title": _clean(p.get("part"), 60)} for p in pages],
        }

    def audio(self, bvid, cid):
        s = self.auth()
        params = {"bvid": bvid, "cid": cid, "fnval": 16, "fourk": 0}
        url = "https://api.bilibili.com/x/player/wbi/playurl?" + self.sign(params, s["mixin"])
        body = _get(url, s["cookie"])
        audio = (((body.get("data") or {}).get("dash") or {}).get("audio") or [])
        audio = [a for a in audio if a.get("baseUrl") or a.get("base_url")]
        audio.sort(key=lambda a: -(a.get("bandwidth") or 0))
        if not audio:
            return None
        return audio[0].get("baseUrl") or audio[0].get("base_url")

    def download(self, url, dest, cookie=""):
        headers = {"User-Agent": UA, "Referer": REFERER}
        if cookie:
            headers["Cookie"] = cookie
        req = urllib.request.Request(url, headers=headers)
        with urllib.request.urlopen(req, timeout=120) as r, open(dest, "wb") as f:
            while True:
                chunk = r.read(1 << 20)
                if not chunk:
                    break
                f.write(chunk)
        return dest
