#!/usr/bin/env python3
"""Resident process for the pitch page: DDSP-SVC 6.3 behind the svc bridge (127.0.0.1:9881), same timbre as learning, not upstream Applio/RVC.
When warm, a whole song takes tens of ms; the plugin host starts it on demand and closes it when idle.

One JSON per line in, one JSON per line out:
    -> {"id": 1, "cmd": "spec", "dir": "<song>/edit", "layer": "vocals"}
    <- {"id": 1, "ok": true, "file": "<song>/edit/spec-vocals.png"}

Commands (dir is a song's edit dir, cfg is the recipe.json / sing.json of the learning run):
    info    {dir}                          frame count and duration; measure pitch now if raw.npy is missing
    warm    {dir, cfg, key}                load the voice model and transpose the accompaniment in the background when the pitch page opens; first preview needs no wait
    spec    {dir, layer}                   spectrogram PNG: orig original / inst accompaniment / vocals / lead / back harmony / dry. Y axis in semitones (MIDI 36-96, 3 px per semitone)
    accomp  {dir, key}                     accompaniment + harmony transposed to this key (only the sub-octave part, as in learning), mp3
    phrase  {dir, cfg, start, end, f0, key}   render only this phrase (0.6 s context on each side) her voice + accompaniment, wav
    save    {dir, cfg, f0, key}            re-convert the whole song, remix, replace mix.mp3, record the new key in song.json

f0: pitch per 10 ms frame (Hz, 0 = unvoiced) before transposition; key is semitones the whole song is raised (the bridge transposes again). Sent as base64 float32.
"""

import base64
import io
import json
import os
import shutil
import sys
import tempfile
import time
import traceback
import urllib.request
import uuid
from pathlib import Path

import librosa
import numpy as np
import soundfile as sf

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import prepare as P  # noqa: E402  SR, backing_shift, shift_backing, mix_song, mouth_of

SR16 = 16000
HOP = 160            # 10 ms
PAD = 0.6            # extra seconds before/after a phrase render: the bridge needs context or edges sound weak
VOICE_RMS_DB = -17.0  # her volume for preview (RMS of voiced parts); full saves go through loudnorm like learning

# Bridge address: localhost 9881 by default; a configured "voice bridge address" overrides via DSH_SING_SVC
SVC = (os.environ.get("DSH_SING_SVC") or "http://127.0.0.1:9881").rstrip("/")   # Learning and conversion share one bridge (DDSP-SVC 6.3, no more Applio/RVC)
SVC_TOKEN = os.environ.get("DSH_SING_SVC_TOKEN") or ""
F0_RATE = 44100.0 / 512.0       # DSVC's internal pitch frame rate (44.1k, block 512): 86.1328125 fps
_cache: dict = {}


def log(*a) -> None:
    print(*a, file=sys.stderr, flush=True)


def f0_of(b64: str) -> np.ndarray:
    return np.frombuffer(base64.b64decode(b64), dtype=np.float32).astype(np.float64)


def wav_bytes(y: np.ndarray, sr: int) -> bytes:
    buf = io.BytesIO()
    sf.write(buf, np.clip(y, -1, 1), sr, format="WAV", subtype="PCM_16")
    return buf.getvalue()


def post_svc(path: str, wav: bytes, fields: dict, timeout: float = 300.0) -> bytes:
    """POST one wav to the svc bridge (multipart), return the response body."""
    boundary = "----xmn" + uuid.uuid4().hex
    out = io.BytesIO()
    for k, v in fields.items():
        out.write(("--" + boundary + "\r\nContent-Disposition: form-data; name=\"" + k + "\"\r\n\r\n"
                   + str(v) + "\r\n").encode())
    out.write(("--" + boundary + "\r\nContent-Disposition: form-data; name=\"file\"; filename=\"in.wav\"\r\n"
               "Content-Type: audio/wav\r\n\r\n").encode())
    out.write(wav)
    out.write(("\r\n--" + boundary + "--\r\n").encode())
    req = urllib.request.Request(SVC + path, data=out.getvalue(),
                                 headers={"x-svc-token": SVC_TOKEN,
                                          "Content-Type": "multipart/form-data; boundary=" + boundary})
    with urllib.request.urlopen(req, timeout=timeout) as r:
        return r.read()


def resample_f0(plan: np.ndarray) -> np.ndarray:
    """10 ms pitch -> DSVC's 86.13 fps. Keep 0 (unvoiced) stretches at 0 so interpolation does not invent pitch."""
    plan = np.asarray(plan, dtype=np.float64)
    if plan.size == 0:
        return np.zeros(0, dtype=np.float32)
    n = max(1, int(round(plan.size / 100.0 * F0_RATE)))
    src = np.arange(plan.size) / 100.0
    dst = np.arange(n) / F0_RATE
    v = np.interp(dst, src, plan)
    voiced = np.interp(dst, src, (plan > 0).astype(np.float64))
    return np.where(voiced >= 0.5, v, 0.0).astype(np.float32)


def render(cfg: dict, y16: np.ndarray, plan: np.ndarray, key: int) -> tuple[np.ndarray, int]:
    """Convert one dry chunk (16 kHz) to her voice at the given pitch through the same Diffusion-SVC bridge as learning, identical timbre"""
    s = np.abs(y16).max() / 0.95
    x = (y16 / s if s > 1 else y16).astype(np.float32)
    fields = {
        "pitch": str(int(key)),
        "f0": base64.b64encode(resample_f0(plan).tobytes()).decode(),
    }
    data = post_svc("/convert", wav_bytes(x, SR16), fields)
    out, sr = sf.read(io.BytesIO(data), dtype="float32", always_2d=False)
    if getattr(out, "ndim", 1) > 1:
        out = out.mean(axis=1)
    return np.asarray(out, dtype=np.float32), int(sr)


def dry16(d: Path) -> np.ndarray:
    k = ("dry16", str(d))
    if k not in _cache:
        _cache[k] = librosa.load(d / "dry.flac", sr=SR16, mono=True)[0].astype(np.float32)
    return _cache[k]


def info(d: Path, cfg_path: str | None = None) -> dict:
    y = dry16(d)
    raw = d / "raw.npy"
    if not raw.exists():
        # Recipes without harmony split have no pitch_fix step: measure once via the bridge (same fcpe extractor), convert back to 10 ms frames
        s = np.quantile(np.abs(y), 0.999)
        resp = post_svc("/f0", wav_bytes((y / s if s > 0 else y).astype(np.float32), SR16), {})
        j = json.loads(resp.decode("utf-8"))
        arr = np.frombuffer(base64.b64decode(j["f0"]), dtype=np.float32).astype(np.float64)
        rate = float(j["rate"])
        n = max(1, int(round(arr.size / rate * 100.0)))
        f = np.interp(np.arange(n) / 100.0, np.arange(arr.size) / rate, arr)
        np.save(raw, f)
    return {"frames": int(len(np.load(raw))), "durationSec": round(len(y) / SR16, 3)}


# Stems of each learning step: original -> accompaniment / vocals (with harmony) -> lead / harmony -> dry (dereverbed)
LAYERS = {"orig": "orig.mp3", "inst": "inst.mp3", "vocals": "vocals.mp3", "lead": "lead.mp3", "back": "back.mp3", "dry": "dry.flac"}


def spec(d: Path, layer: str) -> dict:
    out = d / f"spec-{layer}.png"
    if not out.exists():
        src = d / LAYERS[layer]
        if not src.exists():
            raise RuntimeError(f"这首没有「{layer}」这一轨")
        y = librosa.load(src, sr=SR16, mono=True)[0]
        C = np.abs(librosa.cqt(y, sr=SR16, hop_length=HOP, fmin=librosa.midi_to_hz(36), n_bins=180, bins_per_octave=36))
        db = librosa.amplitude_to_db(C, ref=np.max)
        v = np.clip((db + 72) / 72, 0, 1)[::-1]  # higher pitch on top
        from matplotlib import colormaps  # noqa: E402
        from PIL import Image  # noqa: E402
        rgba = (colormaps["magma"](v) * 255).astype(np.uint8)
        rgba[..., 3] = (np.power(v, 0.9) * 255).astype(np.uint8)  # transparent where quiet, over a dark background
        tmp = out.with_suffix(".tmp.png")
        Image.fromarray(rgba, "RGBA").save(tmp, optimize=True)
        tmp.replace(out)
    return {"file": str(out), "bins": 180, "midiLow": 36, "binsPerSemitone": 3}


def load44(path: Path) -> np.ndarray:
    y, sr = sf.read(path, dtype="float32", always_2d=True)
    if sr != P.SR:
        y = librosa.resample(y.T, orig_sr=sr, target_sr=P.SR).T
    if y.shape[1] == 1:
        y = np.repeat(y, 2, axis=1)
    return y


def _get_acc(d: Path, bs: int, key: int) -> np.ndarray:
    k = ("acc", str(d), bs)
    if k not in _cache:
        inst = load44(d / "inst.mp3") * 0.6
        if (d / "back.mp3").exists():
            back = load44(d / "back.mp3") * 0.4
            n = max(len(inst), len(back))
            inst = np.pad(inst, ((0, n - len(inst)), (0, 0))) + np.pad(back, ((0, n - len(back)), (0, 0)))
        if bs:
            from pedalboard import Pedalboard, PitchShift  # noqa: E402
            inst = Pedalboard([PitchShift(semitones=bs)])(inst.T, P.SR).T
        for old in [x for x in _cache if x[0] == "acc" and x[1] == str(d)]:
            del _cache[old]  # keep only one key's accompaniment in memory per song
        _cache[k] = inst.astype(np.float32)
    return _cache[k]


def accomp(d: Path, key: int) -> dict:
    bs = P.backing_shift(int(key))
    out = d / f"accomp{bs:+d}.mp3"
    if not out.exists():
        y = _get_acc(d, bs, key)
        tmp = d / f"accomp{bs:+d}.tmp.wav"
        sf.write(tmp, np.clip(y, -1, 1), P.SR, subtype="PCM_16")
        P.run(["ffmpeg", "-v", "error", "-y", "-i", str(tmp), "-c:a", "libmp3lame", "-q:a", "3", str(out)])
        tmp.unlink(missing_ok=True)
    return {"file": str(out), "shift": bs}


def to44(y: np.ndarray, sr: int) -> np.ndarray:
    return librosa.resample(y, orig_sr=sr, target_sr=P.SR) if sr != P.SR else y


def phrase(d: Path, cfg_path: str, start: float, end: float, f0: np.ndarray, key: int) -> dict:
    cfg = json.loads(Path(cfg_path).read_text(encoding="utf-8"))
    y = dry16(d)
    dur = len(y) / SR16
    a, b = max(0.0, start - PAD), min(dur, end + PAD)
    t = time.time()
    voc, sr = render(cfg, y[int(a * SR16):int(b * SR16)], f0[int(a * 100):int(b * 100)], key)
    voc = to44(voc, sr)
    took = time.time() - t
    active = voc[np.abs(voc) > 0.01]
    if len(active):
        voc = voc * (10 ** (VOICE_RMS_DB / 20) / max(float(np.sqrt(np.mean(active ** 2))), 1e-4))
    acc = _get_acc(d, P.backing_shift(int(key)), key)[int(a * P.SR):int(b * P.SR)]
    n = min(len(acc), len(voc))
    mix = acc[:n] + voc[:n, None]
    peak = float(np.abs(mix).max())
    if peak > 0.95:
        mix *= 0.95 / peak
    fade = int(0.02 * P.SR)
    ramp = np.linspace(0, 1, fade)[:, None]
    mix[:fade] *= ramp; mix[-fade:] *= ramp[::-1]
    out = d / "phrase.wav"
    sf.write(out, mix, P.SR, subtype="PCM_16")
    return {"file": str(out), "start": round(a, 3), "end": round(a + n / P.SR, 3), "renderSec": round(took, 2)}


def warm(d: Path, cfg_path: str, key: int) -> dict:
    """Warm up: prepare accompaniment and dry vocal, and make the SVC bridge start the engine (first request takes tens of seconds)"""
    _get_acc(d, P.backing_shift(int(key)), key)
    dry16(d)
    try:
        t = np.arange(int(SR16 * 0.5)) / SR16
        probe = (0.1 * np.sin(2 * np.pi * 220.0 * t)).astype(np.float32)
        post_svc("/convert", wav_bytes(probe, SR16), {"pitch": str(int(key))}, timeout=180.0)
    except Exception as err:  # noqa: BLE001
        log(f"[warm] 桥预热失败：{err}")
    return {}


def save(d: Path, cfg_path: str, f0: np.ndarray, key: int) -> dict:
    """Re-convert the whole song and mix it with the same accompaniment used for previews (already transposed, harmony mixed at learning volume).
    Intermediate files go to the local temp dir: song libraries often live on Windows drives (slow inside WSL)"""
    cfg = json.loads(Path(cfg_path).read_text(encoding="utf-8"))
    song_dir = d.parent
    t = time.time()
    voc, sr = render(cfg, dry16(d), f0, key)
    work = Path(tempfile.mkdtemp(prefix="singinglab-save-"))
    try:
        cover = work / "cover.wav"
        sf.write(cover, voc, sr, subtype="PCM_16")
        acc = work / "acc.wav"
        sf.write(acc, np.clip(_get_acc(d, P.backing_shift(int(key)), key), -1, 1), P.SR, subtype="PCM_16")
        tmp = work / "mix.mp3"
        graph = ("[0:a]aresample=44100,loudnorm=I=-16:TP=-2:LRA=11,aformat=channel_layouts=stereo[v];"
                 "[v][1:a]amix=inputs=2:duration=longest:normalize=0,alimiter=limit=0.95[m]")  # same as prepare.mix_song: accompaniment 0.6 and harmony 0.4 already applied
        P.run(["ffmpeg", "-v", "error", "-y", "-i", str(cover), "-i", str(acc), "-filter_complex", graph, "-map", "[m]", "-c:a", "libmp3lame", "-q:a", "2", str(tmp)])
        target = song_dir / "mix.mp3"
        staged = song_dir / "mix.mp3.new"
        shutil.copy(tmp, staged)
        try:
            staged.replace(target)
        except PermissionError:
            # While the player holds the file open Windows blocks renames (opened with READ sharing, no DELETE): overwrite in place, that handle allows writing
            data = staged.read_bytes()
            with open(target, "r+b") as f:
                f.seek(0)
                f.write(data)
                f.truncate()
            staged.unlink()
    finally:
        shutil.rmtree(work, ignore_errors=True)
    song_file = song_dir / "song.json"
    song = json.loads(song_file.read_text(encoding="utf-8"))
    song["keyShift"] = int(key)
    song["mouth"] = P.mouth_of(to44(voc, sr))
    song["editedAt"] = int(time.time() * 1000)
    song_file.write_text(json.dumps(song, ensure_ascii=False), encoding="utf-8")
    return {"sec": round(time.time() - t, 1), "editedAt": song["editedAt"]}


def handle(msg: dict) -> dict:
    cmd, d = msg["cmd"], Path(msg.get("dir", "."))
    if cmd == "hello":
        import torch  # noqa: E402
        return {"device": torch.cuda.get_device_name(0) if torch.cuda.is_available() else "cpu"}
    if cmd == "info":
        return info(d, msg.get("cfg"))
    if cmd == "spec":
        return spec(d, msg["layer"])
    if cmd == "warm":
        return warm(d, msg["cfg"], int(msg.get("key", 0)))
    if cmd == "accomp":
        return accomp(d, int(msg.get("key", 0)))
    if cmd == "phrase":
        return phrase(d, msg["cfg"], float(msg["start"]), float(msg["end"]), f0_of(msg["f0"]), int(msg.get("key", 0)))
    if cmd == "save":
        return save(d, msg["cfg"], f0_of(msg["f0"]), int(msg.get("key", 0)))
    raise RuntimeError(f"不认识的命令 {cmd}")


def main() -> None:
    out = sys.stdout
    sys.stdout = sys.stderr  # Applio and librosa print to stderr; stdout carries replies only
    for line in sys.stdin:
        line = line.strip()
        if not line:
            continue
        msg = json.loads(line)
        try:
            reply = {"id": msg.get("id"), "ok": True, **handle(msg)}
        except Exception as err:  # noqa: BLE001
            log(traceback.format_exc())
            reply = {"id": msg.get("id"), "ok": False, "error": f"{type(err).__name__}: {err}"[:400]}
        out.write(json.dumps(reply, ensure_ascii=False) + "\n")
        out.flush()


if __name__ == "__main__":
    main()
