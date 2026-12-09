#!/usr/bin/env python3
"""Fix the pitch of the dry vocal for voice conversion. Only one kind of error: when several people sing an octave apart, the pitch gets pulled down an octave, she follows and sounds hoarse.
Only up, never down; each frame is at most one octave above the raw measurement. Runs as its own process; since 2026-11-30 pitch comes from the bridge's fcpe (same extractor as the pitch page), no longer Applio RMVPE.

    python pitch_fix.py --dry dry.wav --vocals vocals.wav --back back.wav --out plan.npy

plan.npy: pitch per 10 ms frame (Hz, 0 = unvoiced), aligned to the dry vocal; the bridge detects F0 itself, here we only fix frames pulled down an octave by harmonies.
Write the JSON summary of per-layer changes to stdout as the last line.

Layers in order:
  second voice   how many dB the harmony track is below the whole vocal. Octave errors only happen where a second voice exists: 45 dB below or more = only one person singing, no layer raises.
            (Feng Yu Ni: real error spots 4-31 dB; owner-confirmed correct spots 61-75 dB)
            Also, the higher-octave voice must dominate in the dry vocal: when the lower voice leads and the harmony sits above it (duets, the high backing on Don't Cry),
            the dry vocal's odd harmonics are full, so those notes count as having no second voice (low_is_lead).
  window rule  notes jumping around: >=2 octave jumps within 0.5 s, or a frame an octave up appears in the window -> raise the layer below that note (a note is raised entirely or not at all).
  repeat match  a whole note off by an octave: find repeats across the song in 2.5 s windows (chroma of the whole vocal, subsequence DTW),
            and if this stretch sits about an octave below its counterparts in the most similar places (cost within 2x of the best) for >=150 ms -> raise.
  final fill    short octave drops left after the layers above (<=150 ms, 9-15 semitones below both neighbours) -> raise.
  no seams      final check: for a raised stretch, if the adjacent frame is not raised and the raw measurement is continuous at the seam (<2 semitones apart) -> the raise created a fake octave jump; restore the whole stretch.
"""

import argparse
import json
import os
import sys

import librosa
import numpy as np
from scipy.ndimage import minimum_filter1d

BACK_DB = 45.0
ODD_DB = 0.0  # odd/even harmonics >= 0 dB = the lower-octave person is the lead. Feng Yu Ni: fixed spots -29...-1 dB; I Want to Occupy You and Don't Cry: spots wrongly raised with the upper harmony +2...+16
st = lambda x: np.where(x > 0, 69 + 12 * np.log2(np.where(x > 0, x, 1) / 440), np.nan)


def bridge_f0(x: np.ndarray, url: str = "") -> np.ndarray:
    """POST /f0 to the voice-conversion bridge for an fcpe measurement (same extractor as the pitch page), convert to 10 ms frames.
    Before 2026-11-30 this was Applio RMVPE, whose CPU torch in engine/venv made pitch fix fail outright."""
    import base64, io, urllib.request, uuid  # noqa: E402
    import soundfile as sf  # noqa: E402
    base = (url or os.environ.get("DSH_SING_SVC") or "http://127.0.0.1:9881").rstrip("/")
    token = os.environ.get("DSH_SING_SVC_TOKEN") or ""
    s = np.quantile(np.abs(x), 0.999)
    y = (x / s if s > 0 else x).astype(np.float32)
    buf = io.BytesIO()
    sf.write(buf, np.clip(y, -1, 1), 16000, format="WAV", subtype="PCM_16")
    boundary = "----xmn" + uuid.uuid4().hex
    body = (("--" + boundary + "\r\nContent-Disposition: form-data; name=\"file\"; filename=\"in.wav\"\r\n"
             "Content-Type: audio/wav\r\n\r\n").encode() + buf.getvalue()
            + ("\r\n--" + boundary + "--\r\n").encode())
    req = urllib.request.Request(base + "/f0", data=body,
                                 headers={"x-svc-token": token,
                                          "Content-Type": "multipart/form-data; boundary=" + boundary})
    with urllib.request.urlopen(req, timeout=600.0) as r:
        j = json.loads(r.read().decode("utf-8"))
    arr = np.frombuffer(base64.b64decode(j["f0"]), dtype=np.float32).astype(np.float64)
    rate = float(j["rate"])
    n = max(1, int(round(arr.size / rate * 100.0)))
    src, dst = np.arange(arr.size) / rate, np.arange(n) / 100.0
    v = np.interp(dst, src, arr)
    voiced = np.interp(dst, src, (arr > 0).astype(np.float64))
    return np.where(voiced >= 0.5, v, 0.0)


def back_level(vocals: np.ndarray, back: np.ndarray, n: int) -> np.ndarray:
    db = lambda y: 20 * np.log10(librosa.feature.rms(y=y, frame_length=640, hop_length=160)[0] + 1e-9)
    v, b = db(vocals), db(back)
    m = min(len(v), len(b))
    out = np.full(n, -99.0)
    out[:min(n, m)] = (b[:m] - v[:m])[:n]
    return out


def low_is_lead(dry: np.ndarray, raw: np.ndarray) -> np.ndarray:
    """Whether the lower-octave voice in the dry vocal is actually the lead: from RMVPE pitch f, how many dB stronger are odd harmonics (f,3f,5f,7f) than even ones (2f,4f,6f,8f),
    take the median per note (a run of frames with pitch within 7 semitones) and mark whole notes >= ODD_DB.
    With only the higher voice present, odd harmonics have almost no energy; when the lower voice leads, they are full."""
    n = len(raw)
    S = np.abs(librosa.stft(dry, n_fft=2048, hop_length=160)) ** 2
    m = min(n, S.shape[1])
    oe = np.full(n, np.nan)
    v = np.flatnonzero(raw[:m] > 0)
    if len(v):
        bins = np.round(raw[v, None] * np.arange(1, 9) / (16000 / 2048)).astype(int)
        e = sum(S[np.clip(bins + d, 0, S.shape[0] - 1), v[:, None]] for d in (-1, 0, 1))
        oe[v] = 10 * np.log10((e[:, 0::2].sum(1) + 1e-12) / (e[:, 1::2].sum(1) + 1e-12))
    s = st(raw)
    out = np.zeros(n, bool)
    j = 0
    while j < n:
        if np.isnan(s[j]):
            j += 1; continue
        e_ = j
        while e_ + 1 < n and not np.isnan(s[e_ + 1]) and abs(s[e_ + 1] - s[e_]) < 7:
            e_ += 1
        out[j:e_ + 1] = np.nanmedian(oe[j:e_ + 1]) >= ODD_DB if np.any(~np.isnan(oe[j:e_ + 1])) else False
        j = e_ + 1
    return out


def window_rule(raw: np.ndarray, back_rel: np.ndarray) -> np.ndarray:
    n, W = len(raw), 25
    s = st(raw)
    jump = np.zeros(n, bool)
    jump[1:] = ~np.isnan(s[1:]) & ~np.isnan(s[:-1]) & (np.abs(s[1:] - s[:-1]) >= 9) & (np.abs(s[1:] - s[:-1]) <= 15)
    cj = np.concatenate([[0], np.cumsum(jump)])
    up = np.zeros(n, bool)
    for t in np.flatnonzero(~np.isnan(s)):
        a, b = max(0, t - W), min(n, t + W + 1)
        if cj[b] - cj[a] >= 2 and np.any((s[a:b] - s[t] >= 9) & (s[a:b] - s[t] <= 15)):
            up[t] = True
    # Split notes by pitch name (octave ignored): a note is either raised or not. Marked, upper layer >=5%, second voice present -> the whole lower layer is raised
    fold = lambda x: (x + 6) % 12 - 6
    j = 0
    while j < n:
        if np.isnan(s[j]):
            j += 1; continue
        e = j
        while e + 1 < n and not np.isnan(s[e + 1]) and abs(fold(s[e + 1] - s[e])) < 1.5:
            e += 1
        seg = s[j:e + 1]
        top = np.nanpercentile(seg, 95)
        upper, lower = (top - seg) <= 3, (top - seg) >= 9
        up[j:e + 1] = lower if up[j:e + 1].any() and upper.mean() >= 0.05 and lower.any() and np.median(back_rel[j:e + 1]) >= -BACK_DB else False
        j = e + 1
    fixed = raw.copy()
    fixed[up] = raw[up] * 2
    return fixed


def find_repeats(C: np.ndarray, raw: np.ndarray, win=250, hop=125, max_cost=0.12) -> list[dict]:
    n = min(C.shape[1], len(raw))
    C, raw = C[:, :n], raw[:n]
    steps = np.array([[1, 1], [1, 2], [2, 1]])  # fast and slow passes differ by at most 2x
    res = []
    for a in range(0, n - win, hop):
        if (raw[a:a + win] > 0).mean() < 0.5:
            continue
        b, L = a + win, win
        cost = librosa.sequence.dtw(X=C[:, a:b], Y=C, metric="cosine", subseq=True, backtrack=False, step_sizes_sigma=steps)[-1] / L
        cand = []
        local = np.flatnonzero((cost == minimum_filter1d(cost, max(3, L // 2))) & (cost <= max_cost))
        for e in local[np.argsort(cost[local])]:
            lo = max(0, e - 2 * L)
            _, wp = librosa.sequence.dtw(X=C[:, a:b], Y=C[:, lo:e + 1], metric="cosine", subseq=True, step_sizes_sigma=steps)
            s0 = lo + wp[-1][1]
            if not 0.7 <= (e + 1 - s0) / L <= 1.4 or min(e + 1, b) - max(s0, a) > 0 or any(abs(s0 - c[0]) < L / 2 for c in cand):
                continue
            cand.append((int(s0), int(e + 1), round(float(cost[e]), 3)))
            if len(cand) >= 6:
                break
        if cand:
            res.append({"a": (a, b), "refs": sorted(cand)})
    return res


def repeat_rule(C: np.ndarray, src: np.ndarray, raw: np.ndarray, table: list[dict], back_rel: np.ndarray, pad=100, refx=2.0) -> np.ndarray:
    n = len(src)
    f = src.copy()
    for r in table:
        A = slice(*r["a"])
        best = min(c for _, _, c in r["refs"])
        refs = []
        for c0, c1, c in r["refs"]:
            if c > refx * max(best, 0.005):  # trust only the most similar places
                continue
            a, b = max(0, A.start - pad), min(n, A.stop + pad)
            c, d_ = max(0, c0 - pad), min(n, c1 + pad)
            _, path = librosa.sequence.dtw(X=C[:, a:b], Y=C[:, c:d_], metric="cosine")
            ref = np.full(b - a, np.nan)
            for p, q in path[::-1]:
                ref[p] = st(src[c + q: c + q + 1])[0]
            refs.append(ref[A.start - a:A.start - a + A.stop - A.start])
        ref = np.nanmedian(np.vstack(refs), axis=0) if len(refs) > 1 else refs[0]
        seg = st(src[A])
        low = ((ref - seg) >= 9) & ((ref - seg) <= 15)
        region = np.convolve(low.astype(float), np.ones(31) / 31, "same") > 0.5  # in 0.3 s, over half the frames are an octave down
        k = 0
        while k < len(seg):
            if not region[k]:
                k += 1; continue
            e = k
            while e + 1 < len(seg) and region[e + 1]:
                e += 1
            if e - k + 1 >= 15 and np.median(back_rel[A.start + k:A.start + e + 1]) >= -BACK_DB:
                idx = A.start + k + np.flatnonzero(low[k:e + 1])
                f[idx] = src[idx] * 2
            k = e + 1
    # more than a third of a note raised -> raise the whole note
    raised = f > src * 1.5
    j = 0
    while j < n:
        if src[j] <= 0:
            j += 1; continue
        e = j
        while e + 1 < n and src[e + 1] > 0 and abs(12 * np.log2(src[e + 1] / src[e])) < 0.7:
            e += 1
        if raised[j:e + 1].mean() > 1 / 3:
            f[j:e + 1] = src[j:e + 1] * 2
        j = e + 1
    return np.where(raw > 0, np.minimum(f, raw * 2), f)


def blip_rule(f: np.ndarray, raw: np.ndarray, back_rel: np.ndarray, short=15, near=10) -> tuple[np.ndarray, int]:
    s = st(f)
    voiced = ~np.isnan(s)
    n = len(s)
    g = f.copy()

    def side(a, step):
        got, i = [], a
        while 0 <= i < n and len(got) < 5:
            if voiced[i]:
                got.append(s[i])
            elif not got and abs(i - a) >= near:
                break
            i += step
        return np.median(got) if len(got) == 5 else np.nan

    count, j = 0, 0
    while j < n:
        if not voiced[j]:
            j += 1; continue
        e = j
        while e + 1 < n and voiced[e + 1] and abs(s[e + 1] - s[e]) < 7:
            e += 1
        if e - j + 1 <= short:
            left, right = side(j - 1, -1), side(e + 1, 1)
            lower = np.min([left, right])  # both sides required: a missing side is NaN, do not fill here
            d = lower - np.max(s[j:e + 1])
            if not np.isnan(d) and 9 <= lower - np.median(s[j:e + 1]) <= 15 and d >= 7 and np.median(back_rel[j:e + 1]) >= -BACK_DB:
                g[j:e + 1] = np.minimum(f[j:e + 1] * 2, np.where(raw[j:e + 1] > 0, raw[j:e + 1] * 2, f[j:e + 1] * 2))
                count += 1
        j = e + 1
    return g, count


def edge_rule(f: np.ndarray, raw: np.ndarray, gapf=3, edge=2.0) -> tuple[np.ndarray, int]:
    f = f.copy()
    n = len(f)
    s = st(raw)
    raised = (raw > 0) & (f > raw * 1.5)
    count, j = 0, 0
    while j < n:
        if not raised[j]:
            j += 1; continue
        e = j
        while True:  # one stretch: may skip up to gapf unvoiced frames in the middle
            k = e + 1
            while k < n and raw[k] <= 0 and k - e <= gapf:
                k += 1
            if k < n and k - e <= gapf + 1 and raised[k]:
                e = k
            else:
                break
        broken = False
        for at, step in ((j, -1), (e, 1)):
            k = at + step
            while 0 <= k < n and raw[k] <= 0 and abs(k - at) <= gapf:
                k += step
            if 0 <= k < n and raw[k] > 0 and not raised[k] and abs(s[k] - s[at]) < edge:
                broken = True
        if broken:
            f[j:e + 1] = np.where(raised[j:e + 1], raw[j:e + 1], f[j:e + 1])
            count += 1
        j = e + 1
    return f, count


def fold_high(plan, raw, upper):
    """Notes above her comfortable top: fold them down an octave (the accompaniment stays put; octaves don't clash, so it still sounds in tune)."""
    n = len(plan)
    idx = np.where(plan > upper)[0]
    if not len(idx):
        return plan, 0
    runs = []
    s = prev = int(idx[0])
    for i in idx[1:]:
        i = int(i)
        if i - prev <= 3:
            prev = i
        else:
            runs.append((s, prev)); s = prev = i
    runs.append((s, prev))
    folded = 0
    for s, e in runs:
        if e - s < 3:
            continue
        plan[s:e + 1] = plan[s:e + 1] * 0.5
        folded += 1
    return plan, folded


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--dry", required=True); ap.add_argument("--vocals", required=True)
    ap.add_argument("--back", required=True); ap.add_argument("--out", required=True)
    ap.add_argument("--max-hz", type=float, default=880.0)  # her reliable top (A5); above this she folds down an octave
    ap.add_argument("--svc", default="")  # voice-conversion bridge address, default http://127.0.0.1:9881
    ap.add_argument("--raw-out", default="")  # also save raw measurements (the pitch page uses them as the "measured" line)
    a = ap.parse_args()
    dry = librosa.load(a.dry, sr=16000, mono=True)[0].astype(np.float32)
    raw = bridge_f0(dry, a.svc)
    n = len(raw)
    vocals = librosa.load(a.vocals, sr=16000, mono=True)[0]
    back_rel = back_level(vocals, librosa.load(a.back, sr=16000, mono=True)[0], n)
    lead = low_is_lead(dry, raw)
    back_rel[lead] = -99.0  # the lower-octave person is the lead himself: the harmony is above him, not a pull-down, so this does not count as a second voice
    leadSec = round(float(lead.sum()) / 100, 2)
    C = librosa.feature.chroma_cqt(y=vocals, sr=16000, hop_length=160)
    C[:, C.sum(0) == 0] = 1 / 12  # fully silent frames have all-zero chroma, cosine distance becomes NaN and DTW errors (Koi no Uta, Kawaki wo Ameku)
    win = window_rule(raw, back_rel)
    rep = repeat_rule(C, win, raw, find_repeats(C, raw), back_rel)
    blip, blips = blip_rule(rep, raw, back_rel)
    plan, undone = edge_rule(blip, raw)
    plan, folded = fold_high(plan, raw, a.max_hz)
    np.save(a.out, plan)
    if a.raw_out:
        np.save(a.raw_out, raw)
    up = lambda x: round(float(np.sum((raw > 0) & (x > raw * 1.5))) / 100, 2)
    print(json.dumps({"windowSec": up(win), "repeatSec": round(up(rep) - up(win), 2), "blips": blips, "undone": undone, "folded": folded, "raisedSec": up(plan), "lowLeadSec": leadSec}), flush=True)


if __name__ == "__main__":
    main()
