#!/usr/bin/env python
"""Prepare dry-vocal corpora for training a voice (DDSP-SVC 6.3).

Modes:
  song   one mixed audio -> logic 6-stem -> lead vocal -> dereverb -> sliced segments
  clean  your own recordings -> dereverb -> sliced segments
  slice  already clean recordings -> sliced segments

Output: 44.1 kHz mono PCM16 wav, 2-12 s segments, named seg-0001.wav ...
Progress: one JSON line per event on stdout (same shape as prepare.py).
"""
import argparse
import json
import math
import os
import shutil
import subprocess
import sys
from pathlib import Path

import librosa
import numpy as np
import soundfile as sf

SR = 44100
AUDIO_EXT = {'.wav', '.mp3', '.flac', '.m4a', '.aac', '.ogg', '.opus', '.wma', '.aiff'}


def emit(**event) -> None:
    print(json.dumps(event, ensure_ascii=False), flush=True)


def run(cmd, cwd=None, env=None) -> str:
    done = subprocess.run(cmd, cwd=cwd, env={**os.environ, 'PYTHONUTF8': '1', 'PYTHONIOENCODING': 'utf-8', 'KMP_DUPLICATE_LIB_OK': 'TRUE', **(env or {})},
                          stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, encoding='utf-8', errors='replace')
    if done.returncode != 0:
        raise RuntimeError(done.stdout[-600:])
    return done.stdout


def msst(cfg, model, source, out):
    inbox = out.with_name(out.name + '_in')
    shutil.rmtree(inbox, ignore_errors=True)
    shutil.rmtree(out, ignore_errors=True)
    inbox.mkdir(parents=True)
    out.mkdir(parents=True)
    shutil.copy(source, inbox / 'a.wav')
    entry = cfg.get('msstEntry') or 'inference.py'
    run([cfg['msstPython'], '-u', entry, '--model_type', model['type'], '--config_path', model['config'],
         '--start_check_point', model['checkpoint'], '--input_folder', str(inbox), '--store_dir', str(out)],
        cwd=cfg['msstDir'], env={'MIOPEN_FIND_MODE': 'FAST', 'MIOPEN_DEBUG_DISABLE_FIND_DB': '1'})
    return out


def pick(folder, *names):
    for p in Path(folder).rglob('*.wav'):
        if p.stem.lower() in names:
            return p
    raise RuntimeError('没找到分离结果：' + '/'.join(names))


def collect(src: str) -> list:
    p = Path(src)
    if p.is_file():
        return [p] if p.suffix.lower() in AUDIO_EXT else []
    if not p.is_dir():
        return []
    out = []
    for q in sorted(p.rglob('*')):
        if q.is_file() and q.suffix.lower() in AUDIO_EXT and '_work' not in q.parts:
            out.append(q)
    return out


def load_audio(src: Path, dst: Path) -> Path:
    run(['ffmpeg', '-v', 'error', '-y', '-i', str(src), '-ac', '1', '-ar', str(SR), str(dst)])
    return dst


def seg_metrics(y) -> dict:
    """Per-segment quality: how much of it is silence, clipping, and how loud the reverb tail is relative to the body."""
    if len(y) < int(0.2 * SR):
        return {'silence': 1.0, 'peak': 0.0, 'tail': 0.0}
    rms = librosa.feature.rms(y=y, frame_length=400, hop_length=160)[0]
    thr = float(rms.max()) * (10 ** (-35 / 20))
    silence = float((rms < thr).mean())
    peak = float(np.abs(y).max())
    tail = y[-int(0.15 * SR):]
    tail_rms = float(np.sqrt((tail ** 2).mean()))
    body = float(np.sqrt((y ** 2).mean())) + 1e-9
    return {'silence': round(silence, 3), 'peak': round(peak, 3), 'tail': round(tail_rms / body, 3)}


def slice_vocal(wav: Path, out: Path, min_sec: float, max_sec: float, index: int) -> tuple:
    y, _ = librosa.load(str(wav), sr=SR, mono=True)
    if y.size == 0:
        return index, 0, 0
    parts = librosa.effects.split(y, top_db=35)
    pad = int(0.15 * SR)
    made = 0
    dropped = 0
    for a, b in parts:
        a = int(max(0, a - pad))
        b = int(min(len(y), b + pad))
        if b - a < min_sec * SR:
            continue
        n = max(1, int(math.ceil((b - a) / (max_sec * SR))))
        step = (b - a) // n
        for k in range(n):
            x = a + k * step
            z = b if k == n - 1 else a + (k + 1) * step
            if z - x < min_sec * SR:
                continue
            seg = y[x:z]
            m = seg_metrics(seg)
            # 太像半句（静音过半）、削波、混响尾巴压过主体：喂训练只会教出断气感和闷音
            if m['silence'] > 0.5 or m['peak'] >= 0.995 or m['tail'] > 0.6:
                dropped += 1
                continue
            index += 1
            sf.write(out / f'seg-{index:04d}.wav', seg, SR, subtype='PCM_16')
            made += 1
    return index, made, dropped


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument('--config', required=True)
    ap.add_argument('--mode', required=True, choices=['song', 'clean', 'slice'])
    ap.add_argument('--src', action='append', required=True, help='可以给多个：文件或文件夹，一首歌一个')
    ap.add_argument('--out', required=True)
    ap.add_argument('--min-sec', type=float, default=2.0)
    ap.add_argument('--max-sec', type=float, default=12.0)
    ap.add_argument('--no-dereverb', action='store_true')
    a = ap.parse_args()

    cfg = json.loads(Path(a.config).read_text(encoding='utf-8'))
    out = Path(a.out)
    out.mkdir(parents=True, exist_ok=True)
    work = out / '_work'
    srcs = []
    seen = set()
    for one in a.src:
        for p in collect(one):
            key = str(p.resolve()).lower()
            if key in seen:
                continue
            seen.add(key)
            srcs.append(p)
    if not srcs:
        raise SystemExit('没有找到音频文件（支持 wav/mp3/flac/m4a/ogg）')
    emit(step='scan', state='done', files=len(srcs))

    index = 0
    for p in out.glob('seg-*.wav'):
        tail = p.stem.split('-')[-1]
        if tail.isdigit():
            index = max(index, int(tail))

    total_made = 0
    total_dropped = 0
    for i, src in enumerate(srcs):
        emit(step='file', state='start', name=src.name, index=i + 1, total=len(srcs))
        w = work / ('f%d' % i)
        shutil.rmtree(w, ignore_errors=True)
        w.mkdir(parents=True)
        cur = load_audio(src, w / 'in.wav')

        if a.mode == 'song':
            if not cfg.get('separator'):
                raise SystemExit('配置里没有分离模型（separator），先一键准备')
            emit(step='separate', state='start', name='六轨分离')
            cur = pick(msst(cfg, cfg['separator'], cur, w / 'sep'), 'vocals')
            emit(step='separate', state='done')
            if cfg.get('karaoke'):
                emit(step='karaoke', state='start', name='拆主唱')
                cur = pick(msst(cfg, cfg['karaoke'], cur, w / 'kar'), 'vocals')
                emit(step='karaoke', state='done')

        if a.mode in ('song', 'clean') and not a.no_dereverb and cfg.get('dereverb'):
            emit(step='dereverb', state='start', name='去混响')
            cur = pick(msst(cfg, cfg['dereverb'], cur, w / 'drv'), 'noreverb')
            emit(step='dereverb', state='done')

        emit(step='slice', state='start')
        index, made, dropped = slice_vocal(cur, out, a.min_sec, a.max_sec, index)
        total_made += made
        total_dropped += dropped
        emit(step='slice', state='done', segs=made, dropped=dropped)
        shutil.rmtree(w, ignore_errors=True)

    shutil.rmtree(work, ignore_errors=True)
    emit(step='done', state='done', segs=total_made, out=str(out))


if __name__ == '__main__':
    main()
