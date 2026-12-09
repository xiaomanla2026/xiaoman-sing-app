#!/usr/bin/env python3
"""Two-track cover: the user brings a vocal track and an accompaniment; we only convert the voice and mix.

No separation, no harmony split, no de-reverb — the point is that a machine without a usable GPU can still
make a cover (separation is what needs the GPU; voice conversion runs on CPU, just slower).

The voice conversion goes through the same bridge as a normal learn step, so the active timbre model is used.

    python cover_two.py --vocals a.wav --inst b.wav --title "晴天" --outdir <song dir> [--key -2]

The plugin spawns this in the background and polls <outdir>/status.json:
    {"state": "running"|"done"|"failed", "label": "…", "error"?: "…"}
"""

import argparse
import json
import os
import subprocess
import sys
import tempfile
import time
from pathlib import Path

SING = Path(__file__).resolve().parent

ap = argparse.ArgumentParser()
ap.add_argument("--vocals", required=True)
ap.add_argument("--inst", required=True)
ap.add_argument("--title", required=True)
ap.add_argument("--outdir", required=True)
ap.add_argument("--key", type=int, default=0)
a = ap.parse_args()

out = Path(a.outdir)
out.mkdir(parents=True, exist_ok=True)
status_file = out / "status.json"


def status(state: str, label: str, error: str | None = None) -> None:
    data = {"state": state, "label": label, "updatedAt": int(time.time() * 1000)}
    if error:
        data["error"] = error[-800:]
    status_file.write_text(json.dumps(data, ensure_ascii=False), encoding="utf-8")


def run(cmd: list, cwd: str | None = None) -> str:
    p = subprocess.run(cmd, cwd=cwd, capture_output=True, text=True, encoding="utf-8", errors="replace")
    if p.returncode != 0:
        raise RuntimeError((p.stderr or p.stdout or "命令失败")[-800:])
    return p.stdout


try:
    status("running", "统一音频格式")
    tmp = Path(tempfile.mkdtemp(prefix="two-track-"))
    vocal = tmp / "vocal.wav"
    inst = tmp / "inst.wav"
    run(["ffmpeg", "-v", "error", "-y", "-i", a.vocals, "-ac", "2", "-ar", "44100", str(vocal)])
    run(["ffmpeg", "-v", "error", "-y", "-i", a.inst, "-ac", "2", "-ar", "44100", str(inst)])

    status("running", "换成她的声音")
    cover = tmp / "cover.wav"
    run([sys.executable, str(SING / "svc_convert.py"), "--input", str(vocal), "--output", str(cover), "--key", str(a.key)])

    status("running", "混音")
    mp3 = out / "mix.mp3"
    graph = (
        "[0:a]aresample=44100,loudnorm=I=-16:TP=-2:LRA=11,aformat=channel_layouts=stereo[v];"
        "[1:a]volume=0.6[b];"
        "[v][b]amix=inputs=2:duration=longest:normalize=0,alimiter=limit=0.95[m]"
    )
    run(["ffmpeg", "-v", "error", "-y", "-i", str(cover), "-i", str(inst), "-filter_complex", graph, "-map", "[m]", "-c:a", "libmp3lame", "-q:a", "2", str(mp3)])

    status("running", "写好歌单")
    song = {
        "title": a.title,
        "artist": "",
        "who": "本地（两轨）",
        "kind": "cover",
        "source": "two-track",
        "durationSec": 0,
        "keyShift": a.key,
        "voiceEngine": "dsvc",
        "steps": ["convert", "mix"],
        "learnedAt": int(time.time() * 1000),
    }
    (out / "song.json").write_text(json.dumps(song, ensure_ascii=False, indent=2), encoding="utf-8")
    status("done", "换好了")
    print(json.dumps({"ok": True, "out": str(out)}))
except Exception as err:  # noqa: BLE001 — the plugin only needs the reason, the page shows it as is
    status("failed", "没换成", str(err))
    sys.stderr.write(str(err) + "\n")
    sys.exit(1)
