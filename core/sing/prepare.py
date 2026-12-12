#!/usr/bin/env python3
"""Turn a song into a song package: separate, split lead, dereverb, pitch-fix, key detection, voice conversion, beat analysis, mix.

Process one song at a time; after each step write one JSON line to stdout so the body or a human can follow progress:
    {"step": "separate", "state": "done", "sec": 22.1}

    python prepare.py --config sing.json --audio song.wav --out songs/<id> --title <title>

Intermediate files stay in <out>/work; a step with an existing result is skipped. On success delete work and keep only
song.json, mix.mp3, and <out>/edit for the pitch page (dry vocal, original vocals, harmonies, accompaniment,
measured and fixed pitch; keepEdit: false keeps nothing). See sing.example.json for config. Skip karaoke/dereverb when not configured.
"""

import argparse
import json
import math
import os
import shutil
import subprocess
import sys
import time
import urllib.request
from pathlib import Path

import librosa
import numpy as np
import soundfile as sf

SR = 44100
TARGET_HZ = 351.0          # Median pitch of her speaking voice
MOUTH_HZ = 25              # Samples per second in the mouth-open curve
MIN_BARS = 4               # Minimum section length, in bars
KEYS = range(0, 4)         # Auto key: may raise up to 3 semitones (more sounds thin), never lower; notes above her top are folded down an octave in pitch_fix
# How hoarse she (plain200) is on each note: share of hoarse frames (Praat HNR < 10 dB), one bin per semitone from F#2 (MIDI 42).
# Measured on 11-18: five songs (Don't Cry, Sleeping Pill, 24/7, I Want to Occupy You, ...) shifted by 4-7 keys each; the same note is about equally hoarse in any song and key.
# A#3-E5 is clean; lower gets hoarser; F5 and above breaks down. Below the table use the first bin, above it the last. Re-measure when the voice model changes.
HOARSE_FROM = 42
HOARSE = (.68, .73, .68, .74, .57, .56, .39, .34, .24, .19, .24, .14, .16, .14, .14, .17, .10, .08, .07, .08, .05, .05,
          .05, .05, .04, .04, .04, .05, .03, .03, .04, .03, .04, .07, .06, .28, .56, .83, .97, .98, 1.0, .99, 1.0, 1.0)
EDGE = 5                   # Only look at the main body: drop the top and bottom 5% of notes. A few extreme notes should not drag the whole song into the hoarse range.
NEAR = 0.01               # Keys within 1 percentage point of the best score count as equally good; pick the one closest to the original key.


def emit(**event) -> None:
    print(json.dumps(event, ensure_ascii=False), flush=True)


def run(cmd: list, cwd: str | None = None, env: dict | None = None) -> str:
    # CREATE_NO_WINDOW：后台补歌词时别让 ffmpeg/子进程在桌面上闪黑窗
    flags = 0x08000000 if sys.platform == "win32" else 0
    done = subprocess.run(cmd, cwd=cwd, env={**os.environ, "PYTHONUTF8": "1", "PYTHONIOENCODING": "utf-8", "KMP_DUPLICATE_LIB_OK": "TRUE", **(env or {})},
                          stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, encoding="utf-8", errors="replace", creationflags=flags)
    if done.returncode != 0:
        raise RuntimeError(done.stdout[-800:])
    return done.stdout


def msst(cfg: dict, model: dict, source: Path, out: Path, extract_instrumental: bool = False) -> Path:
    """Run one MSST separation model: the input dir holds only source; return the output dir.
    extract_instrumental: 模型只声明了主唱（如 frazer karaoke）时，让 MSST 用「mix - 主唱」补出伴唱轨；
    拆主唱那一步必须开，否则拿不到 back.wav（学歌会报「里没有 instrumental」）。"""
    inbox = out.with_name(out.name + "_in")
    shutil.rmtree(inbox, ignore_errors=True); shutil.rmtree(out, ignore_errors=True)
    inbox.mkdir(parents=True); out.mkdir(parents=True)
    shutil.copy(source, inbox / "a.wav")
    # 2026-11-28: allow an external MSST entry point. The ROCm build of torch has a broken torch.distributed, so run_msst.py shims it.
    entry = cfg.get("msstEntry") or "inference.py"
    extra = ["--extract_instrumental"] if extract_instrumental else []
    run([cfg["msstPython"], "-u", entry, "--model_type", model["type"], "--config_path", model["config"], "--start_check_point", model["checkpoint"],
         *extra, "--input_folder", str(inbox), "--store_dir", str(out)], cwd=cfg["msstDir"],
        env={"MIOPEN_FIND_MODE": "FAST", "MIOPEN_DEBUG_DISABLE_FIND_DB": "1"})
    return out


def pick(folder: Path, *names: str) -> Path:
    for path in folder.rglob("*.wav"):
        if path.stem.lower() in names:
            return path
    raise RuntimeError(f"{folder} 里没有 {names}: {[p.name for p in folder.rglob('*.wav')]}")


def analyze_singing(vocal: np.ndarray) -> dict:
    """How steady the singing is: share of stable notes among voiced notes. Recorded only: fast songs and EDM vocals also score low; the model decides from the title whether it is a song."""
    y = librosa.resample(vocal, orig_sr=SR, target_sr=16000)
    hop = 320
    f0 = librosa.yin(y, fmin=90, fmax=1000, sr=16000, frame_length=1024, hop_length=hop)
    rms = librosa.feature.rms(y=y, frame_length=1024, hop_length=hop)[0][: len(f0)]
    voiced = rms > max(float(np.percentile(rms, 95)) * 0.1, 1e-4)
    midi = 69 + 12 * np.log2(np.maximum(f0, 1) / 440)
    stable = np.abs(np.diff(midi, prepend=midi[0])) < 0.5
    run_len = 0
    held = np.zeros(len(f0), dtype=bool)
    for i in range(len(f0)):                              # A note counts as "held" only when it lasts over 200 ms
        run_len = run_len + 1 if voiced[i] and stable[i] else 0
        if run_len >= 10:
            held[i - run_len + 1: i + 1] = True
    score = float(held.sum() / max(1, voiced.sum()))
    return {"score": round(score, 3), "vocalRatio": round(float(voiced.mean()), 3)}


def sung_f0(vocal: np.ndarray) -> np.ndarray:
    """Measure pitch ourselves when there is no fixed pitch (harmonies not split, pitch fix failed): pyin, one frame per 20 ms"""
    y = librosa.resample(vocal, orig_sr=SR, target_sr=16000)
    f0, voiced, _ = librosa.pyin(y, fmin=70, fmax=1100, sr=16000, frame_length=1024, hop_length=320, fill_na=0.0)
    # No confidence filter: low, rough bass notes generally have low confidence (after moving up an octave: 0.12 below 200 Hz); filtering would leave only the highs
    rms = librosa.feature.rms(y=y, frame_length=1024, hop_length=320)[0][: len(f0)]
    return f0[voiced & (rms > max(float(np.percentile(rms, 95)) * 0.1, 1e-4))]


def song_key(y: np.ndarray, sr: int) -> dict:
    """Krumhansl 模板估调性：给 OpenTune 的自动修音指定 root/scale（它必须知道调，否则会按 C 大调修跑）。"""
    try:
        chroma = librosa.feature.chroma_cqt(y=y, sr=sr)
        profile = chroma.mean(axis=1)
        major = np.array([6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88])
        minor = np.array([6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17])

        def best(tmpl: np.ndarray) -> tuple[int, float]:
            scores = [float(np.corrcoef(np.roll(tmpl, i), profile)[0, 1]) for i in range(12)]
            i = int(np.argmax(scores))
            return i, scores[i]

        mi, sm = best(major)
        ni, sn = best(minor)
        if sm >= sn:
            return {"root": mi, "scale": "major"}
        return {"root": ni, "scale": "minor"}
    except Exception:
        return {"root": 0, "scale": "major"}


def choose_key(f0: np.ndarray) -> tuple[int, float, dict]:
    """For each candidate key: look up every main-body note (top and bottom EDGE% dropped) in the HOARSE table; score = mean hoarseness, lower is better.
    Keys within NEAR count as equally good; pick the one closest to the original key. Returns key, original median pitch, and per-key scores."""
    sung = f0[f0 > 0]
    if not len(sung):
        return 0, TARGET_HZ, {}
    notes = 12 * np.log2(sung / 440) + 69
    lo, hi = np.percentile(notes, [EDGE, 100 - EDGE])
    notes = np.round(notes[(notes >= lo) & (notes <= hi)]).astype(int)
    table = np.array(HOARSE)
    scores = {k: float(table[np.clip(notes + k - HOARSE_FROM, 0, len(table) - 1)].mean()) for k in KEYS}
    best = min(scores.values())
    key = min((k for k in KEYS if scores[k] <= best + NEAR), key=abs)
    return key, float(np.median(sung)), {str(k): round(v, 3) for k, v in scores.items()}


def backing_shift(key: int) -> int:
    """Only transpose the accompaniment by less than an octave, choosing the smaller shift (+17 -> +5, +19 -> -5, -3 -> -3): she stays in key across a full octave anyway"""
    return (key + 6) % 12 - 6


def shift_backing(path: Path, key: int) -> None:
    """When it is not an octave, transpose the accompaniment too: Rubber Band sounds a bit thinner than the original, so it comes after the octave option"""
    from pedalboard import Pedalboard, PitchShift
    y, sr = sf.read(path, dtype="float32", always_2d=True)
    sf.write(path, Pedalboard([PitchShift(semitones=key)])(y.T, sr).T, sr, subtype="PCM_16")


def enginePython(cfg: dict) -> str:
    """Interpreter for the SVC/pitch-fix scripts. Old config calls it rvcPython, new config calls it python (both accepted)"""
    py = cfg.get("python") or cfg.get("rvcPython")
    if not py:
        raise SystemExit("配方里没有 python（学歌用的解释器），重新学一遍这首歌生成新的 recipe.json")
    return py


def convert(cfg: dict, source: Path, out: Path, key: int) -> dict:
    """Voice conversion. Returns svc_convert.py's JSON (engine=dsvc means converted; passthrough means the bridge timed out or was down, so the original singer is used)"""
    svc = cfg.get("svc") or {}
    step = int(svc.get("step") or 0)
    chunk = float(svc.get("chunkSec") or 0)
    base = [enginePython(cfg), str(Path(__file__).with_name("svc_convert.py")), "--key", str(key)]
    if step > 0:
        base += ["--step", str(step)]

    def fit_rate(dst: Path, want: int) -> None:
        """The engine renders at its own rate; bring the file back so chunks and the final mix stay in sync."""
        info = sf.info(str(dst))
        if not info.frames or info.samplerate == want:
            return
        x, _ = sf.read(str(dst), dtype="float32", always_2d=False)
        if getattr(x, "ndim", 1) > 1:
            x = x[:, 0]
        n_new = int(round(len(x) * want / info.samplerate))
        y = np.interp(np.linspace(0, len(x) - 1, n_new), np.arange(len(x)), x).astype(np.float32)
        sf.write(str(dst), y, want)

    def once(src: Path, dst: Path) -> dict:
        text = run(base + ["--input", str(src), "--output", str(dst)])
        rows = [line for line in text.splitlines() if line.strip().startswith("{")]
        fit_rate(dst, sf.info(str(src)).samplerate)
        return json.loads(rows[-1]) if rows else {}

    # 2026-12-06: 整首一次推理听感最自然（分段每段独立起音，段边界会掉音量、音色变亮）。
    # 默认整首；真跑不动（显存不足/引擎崩）再退到 60 秒分段，并打印原因。
    if chunk <= 0:
        try:
            return once(source, out)
        except Exception as err:
            emit(step="convert", state="log", message="整首换声失败，改成分段重试：" + str(err)[-160:])
            chunk = 60.0

    if chunk > 0:
        data, sr = sf.read(str(source), dtype="float32")
        if getattr(data, "ndim", 1) > 1:
            data = data[:, 0]
        total = len(data) / float(sr)

        def chunked(seg_len: float) -> dict:
            # Long song: convert one chunk at a time so peak VRAM follows the chunk, not the song.
            fade, parts = 0.3, source.parent / "svc_parts"
            # 2026-12-06: 切点找换气/句间停顿（10ms 能量包络里最安静的位置），不切在音中间——
            # 段边界落在静音里，拼接处听不出来。
            hop10 = int(0.01 * sr)
            nfr = len(data) // hop10
            env = np.sqrt((data[:nfr * hop10].astype(np.float64).reshape(nfr, hop10) ** 2).mean(axis=1)) if nfr else np.array([])

            def cut_at(sec: float) -> float:
                if len(env) < 10:
                    return sec
                c, half = int(sec * 100), 400  # ±4 秒里找
                lo, hi = max(1, c - half), min(len(env) - 1, c + half)
                if hi <= lo:
                    return sec
                sm = np.convolve(env, np.ones(6) / 6, mode="same")
                return (lo + int(np.argmin(sm[lo:hi]))) / 100.0
            shutil.rmtree(parts, ignore_errors=True)
            parts.mkdir(parents=True, exist_ok=True)
            acc = np.zeros(len(data), dtype=np.float32)
            wsum = np.zeros(len(data), dtype=np.float32)
            fade_n = int(fade * sr)
            start, idx, last = 0.0, 0, {}
            while start < total - 0.05:
                a = int(round(start * sr))
                end = min(total, start + seg_len)
                if end < total - 0.5:
                    end = max(end - 6.0, cut_at(end))  # 别切到上一段里去
                b = min(len(data), int(round(min(total, end + fade) * sr)))
                # 带 2 秒前文：让模型知道「前面在唱什么」，起音更像连续唱下去；出来再把前文裁掉
                pre = int(2.0 * sr)
                a_ctx = max(0, a - pre)
                seg_in, seg_out = parts / ("in%02d.wav" % idx), parts / ("out%02d.wav" % idx)
                sf.write(str(seg_in), data[a_ctx:b], sr)
                last = once(seg_in, seg_out)
                seg, _ = sf.read(str(seg_out), dtype="float32")
                if getattr(seg, "ndim", 1) > 1:
                    seg = seg[:, 0]
                lead = a - a_ctx
                if lead > 0:
                    seg = seg[lead:]
                n = min(len(seg), len(data) - a)
                w = np.ones(n, dtype=np.float32)
                if a > 0:
                    m = min(fade_n, n)
                    w[:m] = np.linspace(0.0, 1.0, m, dtype=np.float32)
                acc[a:a + n] += seg[:n] * w
                wsum[a:a + n] += w
                idx += 1
                start = end
            sf.write(str(out), acc / np.maximum(wsum, 1e-6), sr)
            res = dict(last)
            res["segments"] = idx
            res["chunkSec"] = seg_len
            return res

        if total > chunk * 1.3:
            try:
                return chunked(chunk)
            except Exception:
                # Likely out of VRAM: halve the chunk and try once more before falling back.
                if chunk > 20:
                    try:
                        return chunked(max(20.0, chunk / 2))
                    except Exception:
                        pass
    return once(source, out)


def release_engine() -> None:
    """Voice for this song is done: ask the bridge to drop the model so the VRAM goes back.
    Best effort - no bridge, an old bridge, or a timeout must never fail the song."""
    base = (os.environ.get("DSH_SING_SVC") or "").rstrip("/")
    if not base:
        return
    root = base[:-len("/convert")] if base.endswith("/convert") else base
    try:
        req = urllib.request.Request(
            root + "/stop-engine", method="GET",
            headers={"x-svc-token": os.environ.get("DSH_SING_SVC_TOKEN") or ""},
        )
        with urllib.request.urlopen(req, timeout=8) as resp:
            resp.read()
    except Exception:
        pass


def pitch_fix(cfg: dict, dry: Path, vocals: Path, back: Path, out: Path) -> dict:
    """Raise the dry-vocal pitch back up where harmonies pulled it down an octave (pitch_fix.py); returns how much each layer changed. Raw measurements are saved as raw.npy next to out"""
    text = run([enginePython(cfg), str(Path(__file__).with_name("pitch_fix.py")),
                "--dry", str(dry), "--vocals", str(vocals), "--back", str(back), "--out", str(out), "--raw-out", str(out.with_name("raw.npy")), "--max-hz", "880"])
    return json.loads([line for line in text.splitlines() if line.startswith("{")][-1])


def beats_of(inst: np.ndarray) -> dict:
    y = librosa.resample(inst, orig_sr=SR, target_sr=22050)
    tempo, frames = librosa.beat.beat_track(y=y, sr=22050, units="time")
    beats = [round(float(t), 3) for t in frames]
    return {"bpm": round(float(np.atleast_1d(tempo)[0]), 1), "beats": beats, "downbeats": beats[::4]}


def sections_of(mix: np.ndarray, downbeats: list[float]) -> list[dict]:
    """Bucket loudness in bars into three levels: smooth loudness over 4 bars first, merge segments shorter than MIN_BARS into the previous one so the stage does not flash."""
    if len(downbeats) < 2:
        return []
    edges = [0.0, *downbeats, len(mix) / SR]
    energy = np.array([math.sqrt(float(np.mean(mix[int(a * SR):max(int(a * SR) + 1, int(b * SR))] ** 2))) for a, b in zip(edges, edges[1:])])
    energy = np.convolve(np.pad(energy, 2, mode="edge"), np.ones(5) / 5, "valid")
    low, high = np.percentile(energy, 25), np.percentile(energy, 70)
    kinds = ["chorus" if e >= high else "quiet" if e <= low else "verse" for e in energy]
    runs: list[dict] = []
    for i, kind in enumerate(kinds):
        if runs and runs[-1]["kind"] == kind:
            runs[-1]["bars"] += 1
        else:
            runs.append({"kind": kind, "start": i, "bars": 1})
    merged: list[dict] = []
    for run_ in runs:
        if merged and (run_["bars"] < MIN_BARS or merged[-1]["kind"] == run_["kind"]):
            merged[-1]["bars"] += run_["bars"]
        else:
            merged.append(run_)
    return [{"startSec": round(edges[m["start"]], 3), "endSec": round(edges[m["start"] + m["bars"]], 3), "kind": m["kind"]} for m in merged]


def _last_sound_sec(paths: list, floor_db: float = -60.0, win: float = 0.05) -> float:
    """Where the song's real audio ends (most sources carry a few seconds of silent padding)."""
    amp = 10 ** (floor_db / 20.0)
    last = 0.0
    for p in paths:
        if p is None or not Path(p).exists():
            continue
        y, sr = sf.read(str(p), dtype="float32", always_2d=False)
        if getattr(y, "ndim", 1) > 1:
            y = y.mean(axis=1)
        n = max(1, int(sr * win))
        k = (len(y) // n) * n
        if k <= 0:
            continue
        rms = np.sqrt((y[:k].reshape(-1, n) ** 2).mean(axis=1))
        idx = np.where(rms > amp)[0]
        if len(idx):
            last = max(last, (int(idx[-1]) + 1) * win)
    return last


def mix_song(cover: Path, inst: Path, back: Path | None, out: Path, harmony: float = 0.0) -> None:
    """Her voice + accompaniment + harmonies -> mix.mp3 (accompaniment and harmonies must already be transposed).

    harmony: backing-vocal mix level (0 = leave the original singer's harmonies out, which is the default:
    harmonies are the same person's voice and are not converted, so mixing them in makes the chorus sound like two singers)"""
    inputs = ["-i", str(cover), "-i", str(inst)]
    # 用户定的比例：人声 1 : 伴奏 0.9，伴唱和伴奏一样高（0.9），不额外做软削波（tanh 会失真）。
    # 合轨后必须限幅到 -1dBFS：amix 直接相加会让峰值超过 0dBFS（整首削顶，"在人"这种叠合处最先听破）
    graph = "[0:a]aresample=44100,loudnorm=I=-16:TP=-2:LRA=11,aformat=channel_layouts=stereo[v];[1:a]volume=0.9[b];"
    with_harmony = bool(back and back.exists() and harmony > 0.02)
    if with_harmony:
        inputs += ["-i", str(back)]
        graph += f"[2:a]volume={harmony:.3f}[h];[v][b][h]amix=inputs=3:duration=longest:normalize=0,alimiter=limit=0.891:level=0[m]"
    else:
        graph += "[v][b]amix=inputs=2:duration=longest:normalize=0,alimiter=limit=0.891:level=0[m]"
    # 原曲结尾常带几秒淡出和留白，整首保留会让播放器空转：只保留 0.35 秒收尾
    tail = _last_sound_sec([cover, inst, back if with_harmony else None]) + 0.35
    args = ["ffmpeg", "-v", "error", "-y", *inputs, "-filter_complex", graph, "-map", "[m]"]
    if tail > 1.0:
        args += ["-t", f"{tail:.3f}"]
    run([*args, "-c:a", "libmp3lame", "-q:a", "2", str(out)])


def keep_edit(work: Path, out: Path, key: int, scores: dict) -> None:
    """What the pitch page needs: the stems of every learning step (original, accompaniment, vocals, lead, harmony, dry vocal, for spectrograms and A/B listening), the untransposed accompaniment, measured and fixed pitch. Dry vocal is lossless (used to re-convert her voice)"""
    edit = out / "edit"; edit.mkdir(parents=True, exist_ok=True)
    mp3 = lambda src, dst: run(["ffmpeg", "-v", "error", "-y", "-i", str(src), "-c:a", "libmp3lame", "-q:a", "2", str(dst)])
    run(["ffmpeg", "-v", "error", "-y", "-i", str(work / "dry.wav"), "-ac", "1", "-c:a", "flac", str(edit / "dry.flac")])
    mp3(work / "mix.wav", edit / "orig.mp3")        # Original track (from Bilibili, cut to the longest duration)
    mp3(work / "vocals.wav", edit / "vocals.mp3")    # Remove accompaniment: vocals (with harmonies)
    mp3(work / "inst.wav", edit / "inst.mp3")        # Accompaniment
    if (work / "lead.wav").exists():
        mp3(work / "lead.wav", edit / "lead.mp3")    # Remove harmonies: lead vocal (reverb still there)
    if (work / "back.wav").exists():
        mp3(work / "back.wav", edit / "back.mp3")
    for name in ("raw.npy", "pitch.npy"):
        if (work / name).exists():
            shutil.copy(work / name, edit / ("plan.npy" if name == "pitch.npy" else name))
    (edit / "edit.json").write_text(json.dumps({"format": 1, "autoKey": key, "key": key, "keyScores": scores, "ops": []}, ensure_ascii=False), encoding="utf-8")


def mouth_of(vocal: np.ndarray) -> list[float]:
    hop = SR // MOUTH_HZ
    rms = librosa.feature.rms(y=vocal, frame_length=hop * 2, hop_length=hop)[0]
    top = float(np.percentile(rms, 95)) or 1.0
    return [round(float(v), 2) for v in np.clip(rms / top, 0, 1)]


STEP_IDS = {"load", "separate", "karaoke", "dereverb", "opentune", "lyrics", "pitch", "key", "convert", "analyze", "mix", "denoise", "deess", "enhance", "loudnorm"}


def default_chain(cfg: dict) -> list:
    """Default pipeline when steps are not given (recommended): same order as the old hard-coded one, with steps enabled by config switches.
    2026-11-30 21:30: move lyric alignment to the end; the mix is already complete, the lyrics are only a text PV in the plugin page and must not block voice conversion."""
    ch = ["load", "separate"]
    if cfg.get("karaoke"):
        ch.append("karaoke")
    if cfg.get("dereverb"):
        ch.append("dereverb")
    # OpenTune 修的是原唱干声的音准：放在换声前，让换声重新生成唱腔和起伏，修音痕迹不会留在成品上
    if cfg.get("opentune"):
        ch.append("opentune")
    if cfg.get("pitchFix", True):
        ch.append("pitch")
    ch += ["key", "convert"]
    ch += ["analyze", "mix", "lyrics"]
    return ch


def run_lyrics(cfg: dict, a, dry, orig_sr: int) -> tuple[list, dict]:
    """对齐歌词：找官方 LRC → 核对版本 → 拟合偏移；听不出就退回 ASR 逐行对齐。"""
    try:
        import lyrics as lyric_finder
        y16 = librosa.resample(dry, orig_sr=orig_sr, target_sr=lyric_finder.SR)
        heard_text = ""
        try:
            heard_text = lyric_finder.asr_text(y16) or ""
        except Exception:
            heard_text = ""
        if not heard_text and cfg.get("whisperModel"):
            heard_text = lyric_finder.transcribe(y16, cfg["whisperModel"]) or ""
        if not heard_text:
            raise RuntimeError("听不出人声里的词，没法核对歌词")
        lines, found = lyric_finder.pick(a.title, lyric_finder.features(y16, lyric_finder.SR), heard_text, artist=getattr(a, "artist", None))
        # 2026-11-30: official lyrics unavailable (English/obscure/cover-only) -> listen with local Qwen3-ASR, then word-level align
        if not found.get("found") and found.get("id") and len(lines or []) >= 4:
            found = {**found, "found": True, "method": "lrc-offset", "reason": None}
        if not found.get("found"):
            texts = lyric_finder.split_lines(lyric_finder.asr_text(y16))
            if len(texts) >= 2:
                try:
                    heard = (lyric_finder.aligner_units(" ".join(texts), y16, lyric_finder.guess_language(texts))
                         or lyric_finder.heard_units(y16, cfg["whisperModel"], lyric_finder.guess_language(texts)))
                except Exception:
                    heard = []
                lines, rep = lyric_finder.align(texts, heard)
                found = {**rep, "found": True, "source": "qwen3-asr", "method": "asr", "reason": None}
        # words match but line starts are soft -> word-level align to the dry vocal
        if found.get("id") and found.get("method") != "lrc-offset" and (not lines or found.get("hit", 0) < 0.7):
            texts = lyric_finder.text_lines(found)
            if len(texts) >= 4:
                heard = (lyric_finder.aligner_units(" ".join(texts), y16, lyric_finder.guess_language(texts))
                         or lyric_finder.heard_units(y16, cfg["whisperModel"], lyric_finder.guess_language(texts)))
                aligned, rep = lyric_finder.align(texts, heard)
                if rep["linesMatched"] >= len(texts) * 0.5:
                    # 官方时间轴兜底：词级对齐整体偏离官方时间轴太多（重复副歌被挂到别的遍数）时，宁可用官方时间轴缩放后的版本
                    take = True
                    if lines and len(lines) == len(aligned):
                        d = [abs(x2["start"] - y2["start"]) for x2, y2 in zip(aligned, lines)]
                        take = float(np.median(d)) <= 3.0
                    if take:
                        lines, found = aligned, {**found, **rep, "found": True, "reason": None}
                    else:
                        found = {**found, "method": "lrc-scaled", "reason": "词级对齐和官方时间轴差太多，按官方时间轴缩放"}
    except Exception as err:
        lines, found = [], {"found": False, "reason": f"{type(err).__name__}: {err}"[:200]}
    return lines, found


def _ff_filter(src: Path, dst: Path, af: str, codec: list | None = None) -> None:
    """过一遍 ffmpeg 音频滤镜，输出自己再替换回去（噪声/齿音/响度这类后处理）"""
    cmd = ["ffmpeg", "-v", "error", "-y", "-i", str(src), "-af", af]
    if codec:
        cmd += codec
    cmd += [str(dst)]
    run(cmd)
    dst.replace(src)


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--config", required=True); ap.add_argument("--audio", required=True); ap.add_argument("--out", required=True)
    ap.add_argument("--title", default=""); ap.add_argument("--artist", default=""); ap.add_argument("--source", default=""); ap.add_argument("--who", default="")
    ap.add_argument("--max-sec", type=float, default=360); ap.add_argument("--key", type=int)
    ap.add_argument("--meta", help="JSON 文件：title、artist、source、who（远程学歌用，避开命令行转义）")
    ap.add_argument("--no-lyrics", action="store_true", help="先不测歌词：换声混音完就算学完，歌词留到 --lyrics-only 补")
    ap.add_argument("--lyrics-only", action="store_true", help="只补歌词：读 out/song.json 和 edit/dry.flac，更新歌词后退出")
    a = ap.parse_args()
    if a.meta:
        for k, v in json.loads(Path(a.meta).read_text(encoding="utf-8")).items():
            setattr(a, k, v)
    cfg = json.loads(Path(a.config).read_text(encoding="utf-8"))
    out = Path(a.out)
    if a.lyrics_only:
        # 补歌词：歌已经能播，这里只更新 song.json 里的歌词
        song_p = out / "song.json"
        if not song_p.exists():
            emit(step="lyrics", state="failed", reason="没有 song.json"); raise SystemExit(1)
        song = json.loads(song_p.read_text(encoding="utf-8"))
        src = out / "edit" / "dry.flac"
        if not src.exists():
            src = out / "mix.mp3"
        dry, orig_sr = sf.read(str(src), dtype="float32", always_2d=False)
        if getattr(dry, "ndim", 1) > 1:
            dry = dry.mean(axis=1)
        t = time.time()
        lines, found = run_lyrics(cfg, a, dry, orig_sr)
        song["lyrics"] = lines; song["lyricsFrom"] = found
        song.setdefault("timings", {})["lyrics"] = round(time.time() - t, 1)
        song_p.write_text(json.dumps(song, ensure_ascii=False), encoding="utf-8")
        emit(step="lyrics", state="done", lines=len(lines), **{k: v for k, v in found.items() if k not in ("step", "state", "lines")})
        emit(step="done", state="done", total=song["timings"].get("lyrics", 0), out=str(out))
        return
    work = out / "work"; work.mkdir(parents=True, exist_ok=True)
    times: dict[str, float] = {}
    # Pipeline: if the config gives steps, follow them (only steps registered in steps.json); otherwise use the default recommendation
    chain = [s["id"] for s in cfg["steps"]] if cfg.get("steps") else default_chain(cfg)
    unknown = [x for x in chain if x not in STEP_IDS]
    if unknown:
        raise SystemExit(f"链路里有不认识的步骤：{', '.join(unknown)}；已登记的步骤见 assets/steps.json")
    for need, req in (("load", True), ("separate", True), ("key", True), ("convert", True), ("mix", True)):
        if req and need not in chain:
            raise SystemExit(f"链路缺少必选步骤「{need}」——后面的步骤要用它的结果")
    # When an optional step is missing, substitute the previous step's output (e.g. use the separated lead as dry vocal when skipping dereverb)
    def on(sid: str) -> bool:
        return sid in chain
    for s in cfg.get("steps") or []:
        for k, v in (s.get("params") or {}).items():
            if k in ("separator", "karaoke", "dereverb", "whisperModel"):
                cfg[k] = v
    emit(step="chain", state="start", steps=chain)

    def step(name: str, target: Path, fn) -> Path:
        # Only accept "real" outputs: empty or half-written wav files are not cached; redo them
        if target.exists() and target.stat().st_size > 1000:
            emit(step=name, state="cached"); return target
        emit(step=name, state="start")
        t = time.time(); fn()
        times[name] = round(time.time() - t, 1)
        emit(step=name, state="done", sec=times[name]); return target


    def post_step(name: str, fn) -> None:
        # 后处理步骤：同一个文件就地改，不走缓存判定
        emit(step=name, state="start")
        t = time.time(); fn(); times[name] = round(time.time() - t, 1)
        emit(step=name, state="done", sec=times[name])

    mix_path = work / "mix.wav"
    step("load", mix_path, lambda: run(["ffmpeg", "-v", "error", "-y", "-i", a.audio, "-t", str(a.max_sec), "-ac", "2", "-ar", str(SR), str(mix_path)]))

    voc_path = work / "vocals.wav"
    step("separate", voc_path, lambda: shutil.copy(pick(msst(cfg, cfg["separator"], mix_path, work / "sep"), "vocals"), voc_path))
    vocal = librosa.load(voc_path, sr=SR, mono=True)[0]
    gate = analyze_singing(vocal)
    emit(step="gate", state="done", **gate)

    lead_path, back_path = work / "lead.wav", work / "back.wav"
    if on("karaoke") and cfg.get("karaoke"):
        def karaoke() -> None:
            done = msst(cfg, cfg["karaoke"], voc_path, work / "kar", extract_instrumental=True)
            shutil.copy(pick(done, "instrumental", "other"), back_path)
            shutil.copy(pick(done, "vocals"), lead_path)
        step("karaoke", lead_path, karaoke)
    else:
        shutil.copy(voc_path, lead_path)

    dry_path = work / "dry.wav"
    if on("dereverb") and cfg.get("dereverb"):
        step("dereverb", dry_path, lambda: shutil.copy(pick(msst(cfg, cfg["dereverb"], lead_path, work / "drv"), "noreverb"), dry_path))
    else:
        shutil.copy(lead_path, dry_path)

    dry = librosa.load(dry_path, sr=SR, mono=True)[0]
    # Pitch fix needs the harmony track to detect a second voice; skip it when lead/harmony were not separated
    plan_path, fixed = work / "pitch.npy", {}
    if on("pitch") and not back_path.exists():
        emit(step="pitch", state="skipped", reason="没拆主唱/和声，没有第二个声部可对照，这步跳过")
    if on("pitch") and back_path.exists() and cfg.get("pitchFix", True):
        try:
            step("pitch", plan_path, lambda: fixed.update(pitch_fix(cfg, dry_path, voc_path, back_path, plan_path)))
        except Exception as err:  # If pitch fix fails (environment missing, no RMVPE weights, ...), sing the measured pitch instead; the whole song must not fail
            plan_path.unlink(missing_ok=True)
            fixed = {"error": str(err)[-300:]}
            emit(step="pitch", state="skipped", reason=fixed["error"])
        if fixed and "error" not in fixed:
            emit(step="pitch", state="report", **fixed)
    # Key detection comes after pitch fix: use the fixed pitches to compute what she sings in each key; if unavailable, measure them
    if a.key is not None:
        key, median, scores = a.key, 0.0, {}
    elif plan_path.exists():
        key, median, scores = choose_key(np.load(plan_path))
    else:
        key, median, scores = choose_key(sung_f0(dry))
    emit(step="key", state="done", key=key, medianHz=round(median), score=scores.get(str(key)))
    # Once learning fails, stop: report a reason (the plugin passes it through), exit non-zero, do not write song.json
    import quality
    checked = quality.measure(work, np.load(plan_path) if plan_path.exists() else None)
    broken = quality.verdict(checked, sf.info(str(mix_path)).duration)
    if broken:
        emit(step="quality", state="failed", reason=broken, **checked)
        sys.exit(1)
    emit(step="quality", state="done", **checked)
    cv_path = work / "cover.wav"
    conv_info: dict = {}
    def _convert_and_release() -> None:
        try:
            conv_info.update(convert(cfg, dry_path, cv_path, key))
        finally:
            # 一首歌换完声就退引擎：显存马上还回去，下一首换声时桥会自己再拉起
            release_engine()

    step("convert", cv_path, _convert_and_release)
    if conv_info.get("engine") == "passthrough":
        emit(step="convert", state="warning", reason="换声桥超时或没起，这首没换成她的音色（出的是原唱）")
    else:
        emit(step="convert", state="report", engine=conv_info.get("engine"))
    # OpenTune 修音准（换声之后）：修的是她唱出来的音准（引擎输出会抖、会偏），结果替换 cover.wav 往下走
    if on("opentune"):
        tuned_path = work / "cv_tuned.wav"
        def opentune_step() -> None:
            import opentune_client
            home = Path(cfg.get("home") or os.environ.get("XIAOMAN_SING_HOME") or os.environ.get("DSH_SING_HOME") or "~/.dsh/dsh-xiaoman-cover").expanduser()
            exe = Path(cfg.get("opentuneExe") or (home / "opentune" / "OpenTune.exe"))
            y, _ = librosa.load(str(dry_path), sr=SR, mono=True)
            k = song_key(y, SR)
            emit(step="opentune", state="log", message=f"调性：{k['root']} {'大调' if k['scale'] == 'major' else '小调'}")
            opentune_client.run_opentune(exe, cv_path, tuned_path, work, key=k, log=lambda m: emit(step="opentune", state="log", message=m))
        try:
            step("opentune", tuned_path, opentune_step)
            cv_path = tuned_path
        except Exception as err:
            emit(step="opentune", state="skipped", reason=str(err)[-300:])
            tuned_path.unlink(missing_ok=True)
    # 可选的人声后处理（默认链路不开，用户在「加一步」里自己选）
    if on("denoise"):
        post_step("denoise", lambda: _ff_filter(cv_path, work / "cv.dn.wav", "afftdn=nf=-25"))
    if on("deess"):
        post_step("deess", lambda: _ff_filter(cv_path, work / "cv.ds.wav", "deesser=i=0.5"))
    if on("enhance"):
        post_step("enhance", lambda: _ff_filter(cv_path, work / "cv.eq.wav",
            "highpass=f=70,equalizer=f=2500:t=q:w=1.2:g=2.5,acompressor=threshold=-20dB:ratio=2.5:attack=15:release=120:makeup=2"))

    mix, _ = sf.read(mix_path, dtype="float32"); voc, _ = sf.read(voc_path, dtype="float32")
    n = min(len(mix), len(voc))
    inst_path = work / "inst.wav"
    sf.write(inst_path, mix[:n] - voc[:n], SR, subtype="PCM_16")
    # Before transposing, save what the pitch page needs (accompaniment and harmonies stay in the original key)
    if cfg.get("keepEdit", True):
        keep_edit(work, out, key, scores)
    if backing_shift(key):
        shift_backing(inst_path, backing_shift(key))
        if back_path.exists():
            shift_backing(back_path, backing_shift(key))
    t = time.time()
    if on("analyze"):
        mono = mix[:n].mean(1)
        rhythm = beats_of((mix[:n] - voc[:n]).mean(1))
        sections = sections_of(mono, rhythm["downbeats"])
        mouth = mouth_of(librosa.load(cv_path, sr=SR, mono=True)[0])
        times["analyze"] = round(time.time() - t, 1); emit(step="analyze", state="done", sec=times["analyze"], bpm=rhythm["bpm"])
    else:
        # No analysis step in this pipeline: give the stage empty beats/sections/lip-sync data; playback is unaffected
        rhythm, sections, mouth = {"bpm": 0, "beats": [], "downbeats": []}, [], []

    t = time.time()
    # 伴唱不换声，原样混进来（默认带上，设置里 harmonyMix=0 可关；伴唱已按 key 转过调，与伴奏同调）
    harmony = float(cfg.get("harmonyMix", 0.9 if back_path.exists() else 0.0))
    mix_song(cv_path, inst_path, back_path, out / "mix.mp3", harmony)
    times["mix"] = round(time.time() - t, 1); emit(step="mix", state="done", sec=times["mix"])
    # 整首响度统一（不挡播放，接 QQ 点歌不会一首响一首轻）
    if on("loudnorm"):
        post_step("loudnorm", lambda: _ff_filter(out / "mix.mp3", out / "_mix.ln.mp3", "loudnorm=I=-14:TP=-1.5:LRA=11", ["-b:a", "320k"]))

    t = time.time()
    if on("lyrics") and not a.no_lyrics:
        lines, found = run_lyrics(cfg, a, dry, SR)
        times["lyrics"] = round(time.time() - t, 1)
    else:
        lines, found = [], {"found": False, "reason": "歌词留到学完再补（不挡播放）"}
    # found also has lines (the aligned line count); expanding it directly collides with lines= here into a TypeError, so drop it first
    _found = {k: v for k, v in found.items() if k not in ("step", "state", "lines")}
    emit(step="lyrics", state="done", lines=len(lines), **_found)

    song = {"format": 1, "title": a.title, "artist": a.artist, "source": a.source, "who": a.who, "durationSec": round(sf.info(str(out / "mix.mp3")).duration, 2), "keyShift": key, "keyScores": scores, "quality": checked, "pitchFix": fixed, "model": Path(cfg.get("model") or cfg.get("rvcModel") or "").stem, "voiceEngine": conv_info.get("engine"),
            **rhythm, "sections": sections, "lyrics": lines, "lyricsFrom": found, "mouthHz": MOUTH_HZ, "mouth": mouth, "singingScore": gate["score"], "timings": times}
    (out / "song.json").write_text(json.dumps(song, ensure_ascii=False), encoding="utf-8")
    if not cfg.get("keepWork"):
        shutil.rmtree(work, ignore_errors=True)
    emit(step="done", state="done", total=round(sum(times.values()), 1), out=str(out))


if __name__ == "__main__":
    main()
