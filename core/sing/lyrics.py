"""Lyrics: search QQ Music and NetEase by title, first verify the words are from the song she sang, then pick the version whose line starts best match this dry vocal, align it to our audio, and compute the start time of every character.

Rules (all use only this song's dry vocal):
- Candidates: search by title with bracketed notes removed, take the first 12, drop ones whose title does not match, drop ones without per-line times; drop title lines like "title - artist".
- Verify words: ASR listens to the first two and a half minutes of the dry vocal; if the heard words (adjacent CJK characters, adjacent English words) cover less than MIN_TEXT of this lyric, it is a different song with the same title; drop it.
- Timing: shift the whole lyric (+-20 s, step 0.05 s) and count how many line starts fall within +-0.15 s of a vocal onset; the best shift's ratio is the score.
- Selection: among versions whose words match, take the one with the best timing score; below MIN_HIT treat it as not found: better no subtitles than misplaced or wrong-song subtitles.
- Per line: snap the start to the nearest syllable onset within +-0.6 s; the end is the last voiced place before the next line.
- Per character: spread voiced time in the line into an axis, place characters evenly, then snap each to the nearest syllable onset within +-0.12 s. One char per CJK character, one per English word.
On any error return empty; learning still completes.
"""

import json
import os
import re
import shutil
import subprocess

# CREATE_NO_WINDOW：后台补歌词时别让 ASR/ffmpeg 子进程在桌面上闪黑窗
_NO_WIN = 0x08000000 if os.name == "nt" else 0
import tempfile
import urllib.parse
import urllib.request
from pathlib import Path

import librosa
import numpy as np
import soundfile as sf

API = "https://music.163.com/api"
QQ_API = "https://c.y.qq.com"
SR = 16000
HOP = 160                  # one frame per 10 ms
CANDIDATES = 12
MIN_HIT = 0.5              # require at least half the line starts to hit onsets
# what fraction of heard words must be in this lyric: measured on the library, correct songs 8%-83% (CJK) and 24%-84% (English), same-name other songs <=1% (CJK) and <=6% (English)
MIN_TEXT = {"cjk": 0.05, "latin": 0.15}


def get(url: str) -> dict:
    req = urllib.request.Request(url, headers={"User-Agent": "Mozilla/5.0", "Referer": "https://music.163.com/"})
    return json.loads(urllib.request.urlopen(req, timeout=10).read())


def bare(title: str) -> str:
    """Strip bracketed notes and leading/trailing symbols from the title, for searching and matching"""
    t = re.sub(r"[（(【\[《「『].*?[）)】\]》」』]", "", title)
    return re.sub(r"\s+", " ", t).strip(" -_~·").lower()


def same_name(want: str, got: str) -> bool:
    a, b = bare(want), bare(got)
    return bool(a and b) and (a in b or b in a)


def _qq_get(url: str) -> dict:
    """QQ Music needs a y.qq.com Referer, otherwise it returns empty"""
    req = urllib.request.Request(url, headers={"User-Agent": "Mozilla/5.0", "Referer": "https://y.qq.com/"})
    return json.loads(urllib.request.urlopen(req, timeout=10).read())


def qq_search(q: str) -> list[dict]:
    """Search songs on QQ Music: return candidates shaped like NetEase's (id / name / artists / source)

    NetEase often has only covers or live versions, or no original at all; QQ Music has far more rights and the original is usually the first hit.
    """
    url = (f"{QQ_API}/soso/fcgi-bin/client_search_cp?w={urllib.parse.quote(q)}"
           f"&format=json&n={CANDIDATES}&cr=1&t=0")
    songs = _qq_get(url).get("data", {}).get("song", {}).get("list") or []
    return [{"id": s.get("songmid"), "name": s.get("songname") or "",
             "artists": [{"name": a.get("name", "")} for a in (s.get("singer") or [])],
             "source": "qq"}
            for s in songs if s.get("songmid")]


def qq_lyric(mid: str) -> str:
    """QQ Music lyrics, return LRC with newlines; some endpoints split lines with <br>, normalize that to newlines first"""
    if not mid:
        return ""
    url = (f"{QQ_API}/lyric/fcgi-bin/fcg_query_lyric_new.fcg?songmid={urllib.parse.quote(str(mid))}"
           f"&format=json&nobase64=1&g_tk=5381")
    raw = _qq_get(url).get("lyric") or ""
    return raw.replace("<br>", "\n").replace("\\n", "\n")


def net_search(q: str) -> list[dict]:
    """Search songs on NetEase; add source to candidates so lyrics can be fetched by source later"""
    songs = get(f"{API}/search/get?s={urllib.parse.quote(q)}&type=1&limit={CANDIDATES}").get("result", {}).get("songs", [])
    return [dict(s, source="net") for s in songs]


def net_lyric(sid: str) -> str:
    return get(f"{API}/song/lyric?id={sid}&lv=1&tv=-1").get("lrc", {}).get("lyric", "")


def lyric_of(report: dict) -> str:
    """Fetch the lyric version indicated by the source in the pick() report; prepare.py's second word-level pass needs it, so do not append QQ ids to NetEase URLs"""
    sid = report.get("id")
    return qq_lyric(sid) if report.get("source") == "qq" else net_lyric(sid)


def text_lines(report: dict) -> list[str]:
    """Body lines of the selected lyric: drop title lines like "Manman Xihuan Ni - Karen Mok (Karen Mok)"

    QQ Music LRC's first line is often "title - artist"; it is not sung. The second word-level pass would take it as the first line,
    producing a -3 s lyric line before the dry vocal starts. pick() drops it once; fetching body lines must drop it again.
    """
    name = bare(report.get("name") or "")
    return [w for _, w in parse_lrc(lyric_of(report))
            if not (" - " in w and name and name in bare(w))]


def parse_lrc(text: str) -> list[list]:
    """[[seconds, line text]], dropping credit lines (lyricist, arranger, ...) and blank lines"""
    lines = []
    for raw in text.splitlines():
        stamps = re.findall(r"\[(\d+):(\d+(?:\.\d+)?)\]", raw)
        words = re.sub(r"\[[^\]]*\]", "", raw).strip()
        if not stamps or not words or re.match(r"^[^:：]{1,10}\s*[:：]", words):
            continue
        for m, s in stamps:                       # multiple timestamps in front of one line means a repeated section
            lines.append([int(m) * 60 + float(s), words])
    return sorted(lines)


def tokens(text: str) -> list[str]:
    """One unit per CJK character; one unit per English word or number (including trailing space, easy to rejoin for layout)"""
    # units: runs of Latin letters (including accented ones) and digits; one unit per CJK char or punctuation mark
    return re.findall(r"(?:[^\W_぀-ヿ㐀-鿿]|['’])+\s*|[^\s]\s*", text)


def features(dry: np.ndarray, sr: int) -> dict:
    y = librosa.resample(dry, orig_sr=sr, target_sr=SR) if sr != SR else dry
    rms = librosa.feature.rms(y=y, frame_length=640, hop_length=HOP)[0]
    voiced = rms > .1 * (np.percentile(rms, 95) or 1)
    env = librosa.onset.onset_strength(y=y, sr=SR, hop_length=HOP)
    peaks = librosa.onset.onset_detect(onset_envelope=env, sr=SR, hop_length=HOP, units="time", backtrack=True)
    return {"voiced": voiced, "rises": np.flatnonzero(voiced[1:] & ~voiced[:-1]) + 1, "peaks": np.asarray(peaks, float)}


def fit(lines: list[list], f: dict, span: float = 20) -> tuple[float, float]:
    """Best global shift, and what share of line starts fall within +-0.15 s of an onset at that shift. Shift scoring is soft by distance to onset; ties go to the most accurate one"""
    starts = np.array([s for s, _ in lines]) * 100; rises = f["rises"]
    if not len(rises):
        return 0.0, 0.0
    def dist(idx):
        j = np.clip(np.searchsorted(rises, idx), 1, len(rises) - 1)
        return np.minimum(np.abs(rises[j] - idx), np.abs(rises[j - 1] - idx))
    best, score = 0.0, -1.0
    for off in np.arange(-span, span, .05):
        d = dist(starts + off * 100)
        sc = float(np.clip(1 - d / 15, 0, 1).mean())
        if sc > score:
            best, score = float(off), sc
    return round(best, 2), round(float((dist(starts + best * 100) <= 15).mean()), 3)


def span_scale(lines: list[list], f: dict) -> float:
    """官方歌词时长和这版音频对不上（不同版本前奏/尾奏长短不同）：按人声跨度折算一个线性比例，别让后半越拖越远"""
    idx = np.flatnonzero(f["voiced"])
    if len(idx) < 2 or len(lines) < 2:
        return 1.0
    # 2026-12-14: 起点取第一段像样的人声（>=0.2 秒），避开前奏气声；终点取人声末且不超音频总长
    audio_len = len(f["voiced"]) / 100
    runs = np.split(idx, np.flatnonzero(np.diff(idx) > 1) + 1)
    runs = [r for r in runs if len(r) >= 20]
    if not runs:
        return 1.0
    v0 = float(runs[0][0]) / 100
    v1 = min(float(runs[-1][-1]) / 100, audio_len)
    l0, l1 = lines[0][0], lines[-1][0]
    if l1 - l0 < 20:
        return 1.0
    return float(max(0.9, min(1.0, (v1 - v0) / (l1 - l0))))


def timed(lines: list[list], off: float, f: dict, scale: float = 1.0) -> list[dict]:
    voiced, peaks = f["voiced"], f["peaks"]
    fr = lambda t: max(0, int(round(t * 100)))
    base = lines[0][0] if lines else 0.0
    out = []
    for i, (s, text) in enumerate(lines):
        s = base + (s - base) * scale + off
        nxt = (base + (lines[i + 1][0] - base) * scale + off) if i + 1 < len(lines) else len(voiced) / 100
        near = peaks[np.abs(peaks - s) < .6]
        if len(near):
            s = max(float(near[np.argmin(np.abs(near - s))]), out[-1]["end"] if out else 0.0)
        v = np.where(voiced[fr(s):fr(nxt - .05)])[0]
        e = s + (v[-1] + 1) / 100 if len(v) else min(nxt, s + 2)
        if e - s < .6 * (nxt - s):            # 这一行在干声里安静的部分太多（气声/和声/换气）：行尾衰到下一行开头，高亮不提前跳
            e, v = nxt - .1, np.array([], int)
        axis = s + v / 100 if len(v) else np.linspace(s, e, 10)
        toks, at = tokens(text), []
        for k in range(len(toks)):
            t = float(axis[min(len(axis) - 1, int(k / len(toks) * len(axis)))])
            snap = peaks[(np.abs(peaks - t) < .12) & (peaks >= s - .01) & (peaks < e)]
            at.append(float(snap[np.argmin(np.abs(snap - t))]) if len(snap) else t)
        at = np.maximum.accumulate(at) if at else at
        out.append({"start": round(float(s), 3), "end": round(float(e), 3), "text": text, "tokens": toks, "at": [round(float(x), 3) for x in at]})
    return out


def units(text: str) -> tuple[set, set]:
    """Adjacent two CJK characters / adjacent two English words: strip punctuation, lowercase. Common words collide for everyone, so English is scored by words"""
    t = text.lower()
    words = re.findall(r"[^\W_぀-ヿ㐀-鿿]+", t)      # Latin, Cyrillic, Korean, ... counted by word
    cjk = re.sub(r"[^぀-ヿ㐀-鿿]", "", t)
    return {cjk[i:i + 2] for i in range(len(cjk) - 1)}, {" ".join(words[i:i + 2]) for i in range(len(words) - 1)}


def text_score(heard: str, lyric: str) -> tuple[float, str]:
    """Share of heard words that appear in this lyric; computed separately for CJK and English"""
    hc, hl = units(heard)
    lc, ll = units(lyric)
    if len(hc) >= len(hl):
        return round(len(hc & lc) / max(1, len(hc)), 3), "cjk"
    return round(len(hl & ll) / max(1, len(hl)), 3), "latin"


# -- dictation backends ---------------------------------------------------------
# With DSH_SING_WHISPER_CLI (whisper-cli.exe) and DSH_SING_WHISPER_GGML (ggml-large-v3.bin) set, use whisper.cpp;
# the Vulkan build can use AMD GPUs (CTranslate2 under faster-whisper only sees NVIDIA; AMD falls back to CPU, ten times slower).
# If unset or the files are missing, keep using faster-whisper with identical behavior.

def _lang(explicit: str | None = None) -> str:
    """Language to tell whisper: caller's value > env DSH_SING_WHISPER_LANG > zh (nearly all learned songs are Chinese)"""
    return explicit or os.environ.get("DSH_SING_WHISPER_LANG", "").strip() or "zh"


def _cli() -> tuple[str, str] | None:
    cli = os.environ.get("DSH_SING_WHISPER_CLI", "").strip()
    ggml = os.environ.get("DSH_SING_WHISPER_GGML", "").strip()
    if cli and ggml and os.path.isfile(cli) and os.path.isfile(ggml):
        return cli, ggml
    return None


def _cli_run(y16k: np.ndarray, cli: str, ggml: str, extra: list[str]) -> str:
    """Write 16k mono as wav and hand it to whisper-cli, return stdout; raise on failure, caller treats it as no subtitles."""
    with tempfile.TemporaryDirectory() as td:
        wav = Path(td) / "in.wav"
        sf.write(str(wav), np.asarray(y16k, dtype=np.float32), SR, subtype="PCM_16")
        cmd = [cli, "-m", ggml, "-f", str(wav), "-np", "-nt", *extra]
        try:
            r = subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=240, creationflags=_NO_WIN)
        except subprocess.TimeoutExpired:
            # 2026-12-03: whisper on AMD Vulkan can take 5+ minutes for one song; lyrics must not hold a finished song hostage
            raise RuntimeError("whisper-cli 补歌词超过 4 分钟，先跳过歌词")
        if r.returncode != 0:
            tail = (r.stderr or r.stdout or "").strip().splitlines()
            raise RuntimeError("whisper-cli 失败：" + (tail[-1] if tail else f"退出码 {r.returncode}"))
        return r.stdout


def transcribe(y16k: np.ndarray, model_path: str, seconds: float = 60, language: str | None = None) -> str:
    """What was sung in the first 60 seconds (only to verify the song, not for timing)

    With whisper-cli the language is mandatory: auto detection on pure vocals/singing often says English,
    turning Chinese songs into pinyin ("Shuli zong ai xie dao ..."), which matches no Chinese character in the lyrics.
    """
    hit = _cli()
    # On GPU listen to the whole song (only a few seconds anyway) so a long intro does not confuse recognition; on CPU still only the first seconds
    y = y16k.astype(np.float32) if hit else y16k[:int(seconds * SR)].astype(np.float32)
    if hit:
        return " ".join(_cli_run(y, hit[0], hit[1], ["-l", _lang(language), "-bs", "1"]).split())
    # 2026-12-01: when whisper is not downloaded (it is only a fallback for Qwen dictation), let Qwen3-ASR verify the words directly instead of loading a missing model
    if not os.path.isfile(model_path):
        return asr_text(y)
    from faster_whisper import WhisperModel
    model = WhisperModel(model_path, device="auto", compute_type="auto")  # use GPU when CUDA is available, otherwise (AMD / CPU-only) fall back to CPU
    segs, _ = model.transcribe(y, vad_filter=True, beam_size=1,
                               language=language or (os.environ.get("DSH_SING_WHISPER_LANG", "").strip() or None))
    return " ".join(s.text for s in segs)


def pick(title: str, f: dict, heard: str, search=None, lyric=None, artist: str | None = None) -> tuple[list[dict], dict]:
    """Search, verify, pick, align; return (lyrics, report). heard is the words heard in this song.

    QQ Music first, then NetEase: the same song often has no NetEase license, leaving only covers or no original; QQ Music's first hit is usually the original.
    search / lyric can be replaced with fakes for tests; when given, only that source is used.
    artist is the original singer: when several versions share a title (studio, live, cover) their line counts often differ,
    and the wrong timeline misplaces the whole lyric, so prefer the original's version whenever it passes MIN_HIT."""
    if search or lyric:
        providers = [("net", search or net_search, lyric or net_lyric)]
    else:
        providers = [("qq", qq_search, qq_lyric), ("net", net_search, net_lyric)]
    title = (title or "").strip()
    artist = (artist or "").strip() or None
    if not artist:
        m = re.match(r"^(.{1,24}?)\s*[-－—–]\s*(.{1,80})$", title)
        if m:
            artist, title = m.group(1).strip(), m.group(2).strip()
    q = bare(title)
    if not q:
        return [], {"found": False, "reason": "没有歌名"}
    if not sum(map(len, units(heard))):
        return [], {"found": False, "reason": "人声里听不出词，没法核对是哪一版歌词"}
    named, tried, best, best_own = [], 0, None, None
    weak = None  # 同名歌曲、歌手也对，但 ASR 听写的词覆盖率不够：它的官方行时间可以兜底
    for src, find, words_of in providers:
        try:
            cands = (find(q) or [])[:CANDIDATES]
        except Exception:                        # one source failing does not affect the other
            continue
        for c in cands:
            if not same_name(title, c.get("name", "")):
                continue
            try:
                lrc = words_of(c["id"]) or ""
            except Exception:
                continue
            lines = [l for l in parse_lrc(lrc) if not (" - " in l[1] and q in bare(l[1]))]
            if len(lines) < 4:
                continue
            words, kind = text_score(heard, " ".join(w for _, w in lines))
            named.append(words)
            tried += 1
            off, hit = fit(lines, f)
            if words < MIN_TEXT[kind]:
                if hit >= 0.3 and (not weak or hit > weak[0]):
                    weak = (hit, off, lines, dict(c, source=src), words)
                continue
            cand = (hit, off, lines, dict(c, source=src), words)
            if artist and hit >= MIN_HIT and any(bare(artist) and bare(artist) in bare(a.get("name", "")) for a in c.get("artists", [])):
                if not best_own or hit > best_own[0]:
                    best_own = cand
            if not best or hit > best[0]:
                best = cand
    if not tried:
        return [], {"found": False, "reason": "QQ 音乐和网易云都没有对得上歌名、带时间的歌词"}
    if not best and weak:
        best = weak
    if not best:
        return [], {"found": False, "reason": f"两边的同名歌词都和她唱的词对不上（最多重合 {round(max(named) * 100)}%）"}
    if best_own:
        best = best_own
    elif artist and best is not None:
        owns = any(bare(artist) and bare(artist) in bare(a.get("name", "")) for a in best[3].get("artists", []))
        if not owns:
            other = "/".join(a.get("name", "") for a in best[3].get("artists", []))
            return [], {"found": False, "reason": f"同名歌词里只有别的歌手的版本（{other}），没敢贴；要找 {artist} 的"}
    hit, off, lines, c, words = best
    report = {"found": hit >= MIN_HIT, "id": c["id"], "name": c.get("name"),
              "artist": "/".join(a.get("name", "") for a in c.get("artists", [])),
              "source": c.get("source"), "offsetSec": off, "hit": hit, "words": words}
    sc = span_scale(lines, f)
    if abs(sc - 1.0) > 0.02:
        report["scale"] = round(sc, 4)
        # 2026-12-14: 缩放后按缩放后的行重新拟合偏移
        base = lines[0][0]
        scaled = [[base + (s - base) * sc, t] for s, t in lines]
        off, hit = fit(scaled, f, span=3)
        report["offsetSec"], report["hit"] = off, hit
    if hit < MIN_HIT:
        report["reason"] = f"词对上了，但这一版只有 {round(hit * 100)}% 的行对得上起唱，用它的时间轴偏移校准后再对"
        return timed(lines, off, f, sc), report
    return timed(lines, off, f, sc), report


# -- align given lyric text to her dry vocal (works even if a cover changed the rhythm) --
# NetEase line-start times do not match (a cover changed rhythm or arrangement), or the user pasted lyrics: take this path:
# ASR times every character (every letter for Latin) in the dry vocal; align lyrics character by character in order (longest common subsequence);
# characters matched within a line define its start and end; unmatched characters or lines are interpolated from neighbours.

def _units(text: str) -> list[str]:
    """Comparison unit: one CJK character, one Latin letter (strip macrons, lowercase); a few misheard letters still match most of it"""
    import unicodedata
    t = unicodedata.normalize("NFKD", text.lower())
    t = "".join(c for c in t if not unicodedata.combining(c))
    return re.findall(r"[぀-ヿ㐀-鿿]|[a-z0-9]", t)


def heard_units(y16k: np.ndarray, model_path: str, language: str | None = None) -> list[tuple[str, float, float]]:
    """Listen to the whole song with a time per word; characters in a word share its time evenly"""
    hit = _cli()
    if hit:
        with tempfile.TemporaryDirectory() as td:
            pre = Path(td) / "out"
            # -ojf: every token carries millisecond start/end; omit the language to use auto
            extra = ["-ojf", "-of", str(pre), "-bs", "5", "-l", language or "auto"]
            _cli_run(np.asarray(y16k, dtype=np.float32), hit[0], hit[1], extra)
            data = json.loads(Path(str(pre) + ".json").read_text(encoding="utf-8"))
            out = []
            for seg in data.get("transcription", []):
                for tk in seg.get("tokens", []):
                    us = _units(tk.get("text", ""))
                    a = float(tk["offsets"]["from"]) / 1000.0
                    b = float(tk["offsets"]["to"]) / 1000.0
                    d = (b - a) / max(1, len(us))
                    out += [(u, a + k * d, a + (k + 1) * d) for k, u in enumerate(us)]
            return out
    from faster_whisper import WhisperModel
    model = WhisperModel(model_path, device="auto", compute_type="auto")  # use GPU when CUDA is available, otherwise (AMD / CPU-only) fall back to CPU
    # disable VAD: it treats singing as non-speech and cuts off a large part
    segs, _ = model.transcribe(y16k.astype(np.float32), vad_filter=False, beam_size=5, word_timestamps=True,
                               language=language, condition_on_previous_text=False, no_speech_threshold=0.9)
    out = []
    for s in segs:
        for w in s.words or []:
            us = _units(w.word)
            d = (w.end - w.start) / max(1, len(us))
            out += [(u, w.start + k * d, w.start + (k + 1) * d) for k, u in enumerate(us)]
    return out


def guess_language(texts: list[str]) -> str | None:
    t = "".join(texts)
    if re.search(r"[぀-ヿ]", t):
        return "ja"
    if re.search(r"[㐀-鿿]", t):
        return "zh"
    if re.search(r"[āēīōūȳ]", t.lower()) or re.search(r"(?:quoniam|sapientiam|dominus|deus)", t.lower()):
        return "la"  # Latin (macrons, common words): tell it, or it hears Italian or English
    return None  # English etc.: let it detect by itself


def align(texts: list[str], heard: list[tuple[str, float, float]]) -> tuple[list[dict], dict]:
    """Align a line-per-line lyric character by character to the heard timings; return lyrics shaped like pick()'s result, and how much matched"""
    from difflib import SequenceMatcher
    h0 = min((h[1] for h in heard), default=0.0)   # first and last heard sounds: spread over that range when the whole song fails to align, do not squeeze into the beginning
    h1 = max((h[2] for h in heard), default=3.0)
    lyr = []   # (unit, line index, token index within the line)
    toks_per_line = [tokens(t) for t in texts]
    for li, toks in enumerate(toks_per_line):
        for ti, tok in enumerate(toks):
            lyr += [(u, li, ti) for u in _units(tok)]
    a, b = [u for u, _, _ in lyr], [u for u, _, _ in heard]
    when: dict[int, tuple[float, float]] = {}
    for m in SequenceMatcher(None, a, b, autojunk=False).get_matching_blocks():
        for k in range(m.size):
            when[m.a + k] = (heard[m.b + k][1], heard[m.b + k][2])
    # each token's time = time of its first matched unit; each line's start/end = earliest/latest matched unit
    tok_t: dict[tuple[int, int], float] = {}
    line_se: dict[int, list[float]] = {}
    for idx, (_, li, ti) in enumerate(lyr):
        if idx in when:
            tok_t.setdefault((li, ti), when[idx][0])
            se = line_se.setdefault(li, [when[idx][0], when[idx][1]])
            se[0], se[1] = min(se[0], when[idx][0]), max(se[1], when[idx][1])
    units_per_line = [len([1 for _, li2, _ in lyr if li2 == li]) for li in range(len(texts))]
    matched_per_line = [len([i for i, (_, li2, _) in enumerate(lyr) if li2 == li and i in when]) for li in range(len(texts))]
    # rows matching less than 30% are not trusted for timing (mostly accidental hits); interpolate from neighbours
    good = [li for li in range(len(texts)) if units_per_line[li] and matched_per_line[li] / units_per_line[li] >= 0.3 and li in line_se]
    starts = {li: line_se[li][0] for li in good}
    ends = {li: line_se[li][1] for li in good}
    out = []
    for li, text in enumerate(texts):
        if li not in starts:
            prev = max((g for g in good if g < li), default=None)
            nxt = min((g for g in good if g > li), default=None)
            s = ends[prev] + 0.2 if prev is not None else (starts[nxt] - 3 if nxt is not None else h0)
            e = starts[nxt] - 0.2 if nxt is not None else (s + 3 if prev is not None else h1)
            n_between = (nxt if nxt is not None else len(texts)) - (prev if prev is not None else -1) - 1
            k = li - (prev if prev is not None else -1) - 1
            span = max(0.5, e - s) / max(1, n_between)
            s, e = s + k * span, s + (k + 1) * span
        else:
            s, e = starts[li], ends[li]
        toks = toks_per_line[li]
        at = [tok_t.get((li, ti)) for ti in range(len(toks))]
        known = [(ti, t) for ti, t in enumerate(at) if t is not None and s - 0.05 <= t <= e + 0.05]
        filled = []
        for ti in range(len(toks)):
            left = max(((k2, t) for k2, t in known if k2 <= ti), default=None)
            right = min(((k2, t) for k2, t in known if k2 >= ti), default=None)
            if left and right and right[0] != left[0]:
                t = left[1] + (right[1] - left[1]) * (ti - left[0]) / (right[0] - left[0])
            elif left:
                t = left[1] if left[0] == ti else left[1] + (e - left[1]) * (ti - left[0]) / max(1, len(toks) - left[0])
            elif right:
                t = s + (right[1] - s) * ti / max(1, right[0])
            else:
                t = s + (e - s) * ti / max(1, len(toks))
            filled.append(t)
        filled = list(np.maximum.accumulate(filled)) if filled else []
        out.append({"start": round(float(s), 3), "end": round(float(max(e, s + 0.3)), 3), "text": text, "tokens": toks, "at": [round(float(x), 3) for x in filled]})
    # Repeated choruses make SequenceMatcher map several lines onto the same audio: when a line's
    # span is far too short for its text (or it starts before the previous line ends), look for that
    # line again in the heard units AFTER the previous line, never going backwards.
    if len(out) > 1:
        for li in range(1, len(out)):
            text = texts[li]
            chars = max(1, len(text.replace(' ', '')))
            span = out[li]['end'] - out[li]['start']
            crowded = span < max(0.45, chars * 0.12) or out[li]['start'] < out[li - 1]['end'] - 0.2
            if not crowded:
                continue
            units = [u for tok in toks_per_line[li] for u in _units(tok)]
            if not units:
                continue
            lo = out[li - 1]['end']
            start_k = next((k for k, h in enumerate(heard) if h[1] >= lo), len(heard))
            best = None
            win = max(4, int(chars * 1.6))
            for k in range(start_k, min(len(heard), start_k + 140)):
                seg = [h[0] for h in heard[k:k + win]]
                if not seg:
                    break
                ratio = SequenceMatcher(None, units, seg, autojunk=False).ratio()
                if best is None or ratio > best[0]:
                    best = (ratio, k, k + len(seg))
            if best and best[0] >= 0.55 and best[1] < len(heard):
                k0, k1 = best[1], min(best[2], len(heard))
                s2, e2 = heard[k0][1], heard[k1 - 1][2]
                if e2 - s2 >= 0.8:
                    out[li]['start'] = round(float(s2), 3)
                    out[li]['end'] = round(float(max(e2, s2 + 0.3)), 3)
                    toks = toks_per_line[li]
                    out[li]['at'] = [round(float(s2 + (e2 - s2) * ti / max(1, len(toks))), 3) for ti in range(len(toks))]
    # sort lines by time, never go backwards
    for i in range(1, len(out)):
        if out[i]["start"] < out[i - 1]["start"]:
            out[i]["start"] = out[i - 1]["end"]
            out[i]["end"] = max(out[i]["end"], out[i]["start"] + 0.3)
            out[i]["at"] = [max(x, out[i]["start"]) for x in out[i]["at"]]
    report = {"found": True, "method": "whisper-align", "lines": len(texts), "linesMatched": len(good),
              "unitsMatched": round(len(when) / max(1, len(lyr)), 3), "heardUnits": len(heard)}
    return out, report


# -- when official lyrics are unavailable, listen directly with local ASR (2026-11-30) --
# upstream only knows official lyrics from QQ Music/NetEase; English, obscure and cover songs often have none. Qwen3-ASR 1.7B can hear words,
# then whisper does word-level timing; if alignment fails, interpolate from neighbours. It is only a stage text PV, does not affect the product or delivery.
# dictation / timing goes through audio.cpp (Qwen3-ASR + ForcedAligner). Path priority: env vars > <data dir>/asr/ convention;
# if any of the three files is missing, fall back to whisper (whisper.cpp or faster-whisper) so nobody else is affected.
HOME = Path(os.environ.get("XIAOMAN_SING_HOME") or os.environ.get("DSH_SING_HOME") or (Path.home() / ".dsh" / "dsh-xiaoman-cover"))
ASR_CLI = os.environ.get("DSH_SING_ASR_CLI") or str(HOME / "asr" / ("audiocpp_cli.exe" if os.name == "nt" else "audiocpp_cli"))
ASR_MODEL = os.environ.get("DSH_SING_ASR_MODEL") or str(HOME / "asr" / "qwen3-asr-1.7b-q8_0.gguf")
ASR_ALIGNER = os.environ.get("DSH_SING_ALIGNER") or str(HOME / "asr" / "qwen3-forced-aligner-0.6b-q8_0.gguf")


ALIGN_MAX_SEC = 30.0   # Qwen3 audio encoder limit: any longer audio exceeds max_source_positions


def _align_one(text: str, y16k: np.ndarray, offset: float = 0.0, language: str | None = None) -> list[tuple[str, float, float]]:
    """Align one audio chunk; offset is the chunk's start second within the whole song (added to result times)"""
    tmp = Path(tempfile.mkdtemp(prefix="align-"))
    wav = tmp / "sing.wav"
    try:
        sf.write(str(wav), np.asarray(y16k, dtype=np.float32), SR)
        r = subprocess.run([ASR_CLI, "--task", "align", "--family", "qwen3_forced_aligner", "--model", ASR_ALIGNER,
                            "--backend", "best", "--audio", str(wav), "--text", text, "--language", _lang(language)],
                           capture_output=True, encoding="utf-8", errors="replace", timeout=600, creationflags=_NO_WIN)
        m = re.search(r"word_timestamps=(\[.*?\])\s*$", r.stdout or "", re.S | re.M)
        if not m:
            return []
        out = []
        for w in json.loads(m.group(1)):
            us = _units(w.get("word", ""))           # split into letters like whisper's heard_units so align() matches
            if not us:
                continue
            a, b = offset + w["start_sample"] / SR, offset + w["end_sample"] / SR
            d = (b - a) / len(us)
            out += [(u, a + k * d, a + (k + 1) * d) for k, u in enumerate(us)]
        return out
    except Exception:
        return []
    finally:
        shutil.rmtree(str(tmp), ignore_errors=True)


def _voice_spans(y16k: np.ndarray, limit: float = 28.0) -> list[tuple[int, int]]:
    """Split the vocal at silence into chunks no longer than limit seconds (sample ranges); if impossible, use the whole thing"""
    try:
        import librosa
        raw = librosa.effects.split(np.asarray(y16k, dtype=np.float32), top_db=35)
    except Exception:
        return [(0, len(y16k))]
    spans: list[tuple[int, int]] = []
    for a, b in raw:
        if (b - a) / SR > limit:                     # a segment still too long: hard cut
            n = int(np.ceil((b - a) / SR / limit))
            step = (b - a) // n
            for i in range(n):
                spans.append((a + i * step, b if i == n - 1 else a + (i + 1) * step))
        elif spans and (spans[-1][1] - spans[-1][0] + b - a) / SR <= limit:
            spans[-1] = (spans[-1][0], b)            # merge into the previous segment when close
        else:
            spans.append((a, b))
    return spans or [(0, len(y16k))]


def _locate(text: str, pos: int, heard: str) -> tuple[str, int] | None:
    """In a song's text, starting after pos, find which stretch corresponds to the words ASR heard in this chunk; return None if no match"""
    from difflib import SequenceMatcher
    m = SequenceMatcher(None, text[pos:], heard, autojunk=False).find_longest_match(0, len(text) - pos, 0, len(heard))
    if m.size < max(4, int(len(heard) * 0.4)):
        return None
    return text[pos + m.a: pos + m.a + m.size], pos + m.a + m.size


def aligner_units(text: str, y16k: np.ndarray, language: str | None = None) -> list[tuple[str, float, float]]:
    """Qwen3-ForcedAligner: force-align known text to the dry vocal, return [(word, start, end)] shaped like whisper's heard_units.
    Better than whisper here: no recognition first, only text-to-audio matching; return [] on failure so caller falls back to whisper.
    Songs over 30 s are split at silence, each chunk is located with ASR to find which lyric lines it covers, then aligned chunk by chunk (feeding the whole song exceeds the encoder limit)."""
    if not (text.strip() and os.path.isfile(ASR_CLI) and os.path.isfile(ASR_ALIGNER)):
        return []
    if len(y16k) / SR <= ALIGN_MAX_SEC:
        return _align_one(text, y16k, 0.0, language)
    out: list[tuple[str, float, float]] = []
    spans = _voice_spans(y16k)
    total_voice = sum(b - a for a, b in spans) or 1
    raw = " ".join(text.split())         # keep spaces between words (do not break English words), distribute by length ratio
    pos = 0
    for i, (a, b) in enumerate(spans):
        frac = (b - a) / total_voice
        n = len(raw) - pos if i == len(spans) - 1 else min(len(raw) - pos, max(1, round(len(raw) * frac)))
        part = raw[pos:pos + n].strip()
        pos += n
        if not part:
            continue
        out += _align_one(part, y16k[a:b], a / SR, language)
    return out


def asr_text(y16k: np.ndarray) -> str:
    """Listen to the dry vocal once with Qwen3-ASR, return recognized words; return an empty string if missing or broken (no subtitles is fine, learning proceeds)"""
    if not (os.path.isfile(ASR_CLI) and os.path.isfile(ASR_MODEL)):
        return ""
    tmp = Path(tempfile.mkdtemp(prefix="asr-"))
    wav = tmp / "sing.wav"
    try:
        sf.write(str(wav), np.asarray(y16k, dtype=np.float32), SR)
        r = subprocess.run([ASR_CLI, "--task", "asr", "--family", "qwen3_asr", "--model", ASR_MODEL,
                            "--backend", "best", "--audio", str(wav)],
                           capture_output=True, encoding="utf-8", errors="replace", timeout=600, creationflags=_NO_WIN)
        for ln in (r.stdout or "").splitlines():
            if ln.startswith("text_output="):
                return ln[len("text_output="):].strip()
    except Exception:
        return ""
    finally:
        shutil.rmtree(str(tmp), ignore_errors=True)
    return ""


def split_lines(text: str, max_len: int = 26) -> list[str]:
    """Split ASR running text into one line per sentence: first at sentence punctuation, then at commas, hard-cut if still too long"""
    text = " ".join((text or "").split())
    if not text:
        return []
    out: list[str] = []
    for piece in re.split(r"(?<=[。！？!?.;；])", text):
        piece = piece.strip()
        if not piece:
            continue
        if len(piece) <= max_len:
            out.append(piece)
            continue
        pieces = [x.strip() for x in re.split(r"(?<=[，,、])", piece) if x.strip()]
        if len(pieces) > 1 and all(len(x) <= max_len for x in pieces):
            out.extend(pieces)
            continue
        # hard-cut English by word, Chinese by character
        if " " in piece and not re.search(r"[\u4e00-\u9fff]", piece):
            cur = ""
            for w in piece.split():
                if cur and len(cur) + 1 + len(w) > max_len:
                    out.append(cur)
                    cur = w
                else:
                    cur = (cur + " " + w).strip()
            if cur:
                out.append(cur)
        else:
            out.extend(piece[i:i + max_len] for i in range(0, len(piece), max_len))
    return out
