# -*- coding: utf-8 -*-
"""常驻 DDSP-SVC 6.3 HTTP 服务（FastAPI），接口照抄 dsvc_server.py，给 svc-bridge 用。
环境变量：DSVC_CKPT（默认 exp/xiaoman63/model_3000.pt）、DSVC_PORT（默认 6844）"""
import base64
import io
import os
import sys
from pathlib import Path

import numpy as np

os.environ.setdefault("MIOPEN_FIND_MODE", "FAST")
os.environ.setdefault("MIOPEN_DEBUG_DISABLE_FIND_DB", "1")
os.environ.setdefault("TORCH_FORCE_NO_WEIGHTS_ONLY_LOAD", "1")

ROOT = Path(__file__).resolve().parent
os.chdir(ROOT)
sys.path.insert(0, str(ROOT))

import librosa
import soundfile as sf
import torch
from fastapi import FastAPI, File, Form, UploadFile
from fastapi.concurrency import run_in_threadpool
from fastapi.responses import JSONResponse, Response

try:
    from ddspsvc_6_3.ddsp.vocoder import F0_Extractor, Volume_Extractor, Units_Encoder
    from ddspsvc_6_3.ddsp.core import upsample
    from ddspsvc_6_3.reflow.vocoder import load_model_vocoder
except ModuleNotFoundError:
    # 干净安装的引擎目录是官方 DDSP-SVC 6.3 源码布局（ddsp/ + reflow/）
    from ddsp.vocoder import F0_Extractor, Volume_Extractor, Units_Encoder
    from ddsp.core import upsample
    from reflow.vocoder import load_model_vocoder

CKPT = os.environ.get("DSVC_CKPT", "exp/xiaoman63/model_3000.pt")
PORT = int(os.environ.get("DSVC_PORT", "6844"))
DEVICE = "cuda" if torch.cuda.is_available() else "cpu"

app = FastAPI()

print("[ddsp63-server] loading " + CKPT + " device=" + DEVICE, flush=True)
model, vocoder, args = load_model_vocoder(CKPT, device=DEVICE)
SR = int(args.data.sampling_rate)
HOP = int(args.data.block_size) * SR / float(args.data.sampling_rate)
GATE = args.data.cnhubertsoft_gate if "cnhubertsoft_gate" in args.data else 10
enc = Units_Encoder(args.data.encoder, args.data.encoder_ckpt, args.data.encoder_sample_rate,
                    args.data.encoder_hop_size, cnhubertsoft_gate=GATE, device=DEVICE)
# 2026-12-15: honor the plugin's pitchEngine setting (DSVC_PITCH) — before this the engine
# always used config.yaml's f0_extractor (fcpe), so choosing RMVPE in the UI had no effect.
PITCH = os.environ.get("DSVC_PITCH") or str(args.data.f0_extractor)
if PITCH not in ("fcpe", "rmvpe", "crepe", "harvest", "pm"):
    PITCH = str(args.data.f0_extractor)
print("[ddsp63-server] f0_extractor=" + PITCH, flush=True)
f0ex = F0_Extractor(PITCH, SR, HOP, float(args.data.f0_min), float(args.data.f0_max))
ve = Volume_Extractor(int(HOP))
print("[ddsp63-server] ready " + CKPT, flush=True)


def _audio(data):
    a, sr = librosa.load(io.BytesIO(data), sr=None, mono=True)
    if a.ndim > 1:
        a = librosa.to_mono(a)
    return a.astype(np.float32), int(sr)


def _convert(raw, raw_sr, key, speed_up, f0_b64, infer_step: int = 0):
    audio, sr = _audio(raw)
    if raw_sr <= 0:
        raw_sr = sr
    dur = len(audio) / float(sr)
    if int(sr) != SR:
        audio = librosa.resample(audio, orig_sr=int(sr), target_sr=SR).astype(np.float32)
    audio_t = torch.from_numpy(audio).float().unsqueeze(0).to(DEVICE)
    n_frames = int(len(audio) // HOP) + 1
    if f0_b64:
        src = np.frombuffer(base64.b64decode(f0_b64), dtype=np.float32).copy()
        if src.size < 2:
            raise ValueError("bad f0")
        f0 = np.interp(np.linspace(0.0, 1.0, n_frames), np.linspace(0.0, 1.0, src.size), src).astype(np.float32)
    else:
        f0 = f0ex.extract(audio, uv_interp=True, device=DEVICE).astype(np.float32)
    f0_t = torch.from_numpy(f0).float().to(DEVICE).unsqueeze(-1).unsqueeze(0) * (2 ** (key / 12))
    vol = ve.extract(audio)
    mask = (vol > 10 ** (-45 / 20)).astype("float")
    mask = np.pad(mask, (4, 4), constant_values=(mask[0], mask[-1]))
    mask = np.array([np.max(mask[n:n + 9]) for n in range(len(mask) - 8)])
    mask_t = upsample(torch.from_numpy(mask).float().to(DEVICE).unsqueeze(-1).unsqueeze(0),
                      int(args.data.block_size)).squeeze(-1)
    volume = torch.from_numpy(vol).float().to(DEVICE).unsqueeze(-1).unsqueeze(0)
    units = enc.encode(audio_t, SR, HOP)
    step = int(args.infer.infer_step) or max(1, int(round(1000.0 / max(1, speed_up))))
    if infer_step and int(infer_step) > 0:
        step = int(infer_step)
    with torch.no_grad():
        aug = torch.from_numpy(np.array([[0.0]])).float().to(DEVICE)
        out = model(units, f0_t, volume, spk_id=torch.LongTensor(np.array([[1]])).to(DEVICE),
                    aug_shift=aug, vocoder=vocoder, infer=True, return_wav=True, use_tqdm=False,
                    infer_step=step, method=args.infer.method, t_start=args.model.t_start)
        out = out * mask_t
    wav = out.squeeze().cpu().numpy().astype(np.float32)
    if int(raw_sr) != int(SR):
        wav = librosa.resample(wav, orig_sr=SR, target_sr=int(raw_sr))
    wav = wav[: int(round(dur * int(raw_sr)))]
    buf = io.BytesIO()
    sf.write(buf, wav, int(raw_sr), format="wav")
    return buf.getvalue()


@app.get("/memory")
def memory():
    if DEVICE != "cuda":
        return {"ok": False, "device": DEVICE}
    return {"ok": True, "allocatedMB": round(torch.cuda.memory_allocated() / 1048576), "reservedMB": round(torch.cuda.memory_reserved() / 1048576),
            "maxAllocatedMB": round(torch.cuda.max_memory_allocated() / 1048576), "maxReservedMB": round(torch.cuda.max_memory_reserved() / 1048576)}


@app.get("/health")
def health():
    return {"ok": True, "ckpt": CKPT, "pitch": str(PITCH), "port": PORT, "pid": os.getpid()}


@app.post("/shutdown")
def shutdown():
    threading_timer()
    return {"ok": True, "pid": os.getpid()}


def threading_timer():
    import threading
    threading.Timer(0.3, lambda: os._exit(0)).start()


@app.post("/voiceChangeModel")
async def convert(sample: UploadFile = File(...), sampleRate: str = Form("0"),
                  fPitchChange: str = Form("0"), sample_interval: str = Form("10"),
                  f0: str = Form(""), sample_method: str = Form("None"),
                  skip_steps: str = Form("0"), sSpeakId: str = Form("0"),
                  inferStep: str = Form("0")):
    raw = await sample.read()
    try:
        wav = await run_in_threadpool(_convert, raw, int(float(sampleRate or 0)),
                                      float(fPitchChange or 0), int(float(sample_interval or 10)), f0 or "",
                                      int(float(inferStep or 0)))
    except Exception as e:
        return JSONResponse({"error": str(e)}, status_code=400)
    return Response(content=wav, media_type="audio/wav",
                    headers={"Content-Disposition": 'attachment; filename="out.wav"'})


@app.post("/f0")
async def f0_of(sample: UploadFile = File(...)):
    raw = await sample.read()
    audio, sr = _audio(raw)
    if int(sr) != SR:
        audio = librosa.resample(audio, orig_sr=int(sr), target_sr=SR).astype(np.float32)
    arr = np.asarray(f0ex.extract(audio, uv_interp=True, device=DEVICE), dtype=np.float32)
    return {"rate": 44100.0 / 512.0, "f0": base64.b64encode(arr.tobytes()).decode()}


if __name__ == "__main__":
    import uvicorn
    uvicorn.run(app, host="127.0.0.1", port=PORT, log_level="info")
