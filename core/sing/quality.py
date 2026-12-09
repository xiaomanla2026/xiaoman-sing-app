#!/usr/bin/env python3
"""Whether learning collapsed: measure three signals using tracks already present during learning.

    voiceDb    how many dB the separated vocals are below the original (energy ratio over the whole song). Very low when separation barely found vocals.
    leadLost   while vocals are singing, share where the lead track after harmony split is >10 dB below the vocals = how much lead was split off as harmony.
    pitchCover while vocals are singing, share where RMVPE can find pitch on the dry vocal. Low for choruses, shouting or noisy tracks, leaving nothing for her to follow.

"Vocals singing" = a 100 ms vocal frame is within 30 dB of its own loudest 5%.
Standalone: python quality.py <work dir> [plan.npy or f0.npy]   prints one JSON line.
"""

import json
import sys
from pathlib import Path

import librosa
import numpy as np

HOP = 1600  # 100 ms at 16 kHz


def level_db(path: Path) -> np.ndarray:
    y = librosa.load(path, sr=16000, mono=True)[0]
    return 20 * np.log10(librosa.feature.rms(y=y, frame_length=HOP, hop_length=HOP)[0] + 1e-9)


def measure(work: Path, f0: np.ndarray | None) -> dict:
    mix, voc = level_db(work / "mix.wav"), level_db(work / "vocals.wav")
    n = min(len(mix), len(voc))
    mix, voc = mix[:n], voc[:n]
    power = lambda d: 10 * np.log10(np.mean(10 ** (d / 10)))
    sing = voc > np.percentile(voc, 95) - 30
    out = {"voiceDb": round(float(power(voc) - power(mix)), 1), "singingSec": round(float(sing.sum()) / 10, 1)}
    if (work / "lead.wav").exists():
        lead = level_db(work / "lead.wav")[:n]
        out["leadLost"] = round(float(np.mean((lead - voc[:len(lead)])[sing[:len(lead)]] < -10)), 3)
    if f0 is not None:
        voiced = f0 > 0  # 10 ms frames -> merge 10 frames into 100 ms; more than half voiced counts as measured
        m = min(len(voiced) // 10, n)
        cover = voiced[:m * 10].reshape(m, 10).mean(1) > 0.5
        out["pitchCover"] = round(float(cover[sing[:m]].mean()), 3) if sing[:m].any() else 0.0
    return out


# collapse thresholds (measured on 40+ learned song dirs on the 11-18 machine):
#   mango nectar collapsed: vocals are only 21% of the song (normal songs >= 56%), voiceDb -15, leadLost 0.54
#   The Red Army Is the Strongest (full choir) lead split: leadLost 1.00, pitchCover 0.08; normal songs leadLost <= 0.29 (0.54 for model-split) and pitchCover >= 0.65
#   voiceDb not used: Sleeping Pill has quiet vocals (-12.1 dB) and is still fine
MIN_SING_SHARE = 0.35
MAX_LEAD_LOST = 0.6
MIN_PITCH_COVER = 0.3


def verdict(m: dict, duration_sec: float) -> str | None:
    """Return a plain reason if learning collapsed (the plugin says it), or None if fine"""
    share = m["singingSec"] / max(duration_sec, 1)
    if share < MIN_SING_SHARE:
        return f"人声和伴奏没分开，分出来的人声只占整首的 {share:.0%}，学出来大部分是走样的"
    if m.get("leadLost", 0) > MAX_LEAD_LOST:
        return "拆主唱时几乎整首都被当成了和声（多半是合唱或叠唱），没有主唱可以学"
    if m.get("pitchCover", 1) < MIN_PITCH_COVER:
        return "干声里大部分时候测不出音高（多半是合唱、喊叫或噪音太多），没有音可以跟"
    return None


if __name__ == "__main__":
    f0 = np.load(sys.argv[2]) if len(sys.argv) > 2 else None
    print(json.dumps(measure(Path(sys.argv[1]), f0)))
