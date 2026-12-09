#!/usr/bin/env python3
"""Add / replace lyrics for a learned song: take a lyric text (a NetEase version, or one the user pasted), align it character by character to the dry vocal she sang, write it into song.json.
Use when the NetEase line-start times do not match (a cover changed the rhythm) or NetEase has no such version.

    python relyric.py <song dir> --netease <song id>      # use this NetEase version's text (not its times)
    python relyric.py <song dir> --text <text file>       # one line per sentence; may also be LRC (times ignored)
    add --timing lrc: do not listen, use this LRC's own times and globally shift to the onset (same as learning).
                     for songs ASR cannot understand (Latin chants etc.) or covers with the original rhythm.

Requires <song dir>/edit/dry.flac (dry vocal kept from learning) and recipe.json (to find the whisper model). The old song.json is backed up as song.json.bak.
Write the JSON summary (how much matched) to stdout as the last line.
"""

import argparse
import json
import re
import sys
from pathlib import Path

import librosa
import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent))
import lyrics as L  # noqa: E402


def lines_of(text: str) -> list[str]:
    out = []
    for raw in text.splitlines():
        words = re.sub(r"\[[^\]]*\]", "", raw).strip()
        if not words or re.match(r"^[^:：]{1,10}\s*[:：]", words):   # credit lines such as lyricist, composer, arranger
            continue
        out.append(words)
    return out


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("song"); ap.add_argument("--netease", type=int); ap.add_argument("--text"); ap.add_argument("--whisper")
    ap.add_argument("--timing", choices=["whisper", "lrc"], default="whisper")
    ap.add_argument("--span", type=float, default=3, help="--timing lrc：整体平移最多几秒（翻唱和原版节奏一样时很小）")
    ap.add_argument("--offset", type=float, help="--timing lrc：直接给整体平移（秒），不自动找")
    a = ap.parse_args()
    d = Path(a.song)
    if a.netease:
        lrc = L.get(f"{L.API}/song/lyric?id={a.netease}&lv=1&tv=-1").get("lrc", {}).get("lyric", "")
        source = {"netease": a.netease}
    elif a.text:
        lrc = Path(a.text).read_text(encoding="utf-8")
        source = {"text": True}
    else:
        sys.exit("要 --netease 或 --text")
    y16 = librosa.load(d / "edit" / "dry.flac", sr=L.SR, mono=True)[0]
    if a.timing == "lrc":
        timed_lines = [l for l in L.parse_lrc(lrc) if l[0] < len(y16) / L.SR]
        if len(timed_lines) < 2:
            sys.exit("这份歌词没有带时间")
        f = L.features(y16, L.SR)
        # align at phrase starts (where singing resumes after a pause >= 0.3 s): long connected lines (chants, slow songs) have few syllable onsets, onset alignment scatters
        v = np.asarray(f["voiced"], bool)
        quiet, phrase = 0, []
        for i, x in enumerate(v):
            if x and quiet >= 30:
                phrase.append(i)
            quiet = 0 if x else quiet + 1
        if a.offset is not None:
            off, hit = a.offset, None
        else:
            off, hit = L.fit(timed_lines, {**f, "rises": np.array(phrase)}, a.span)
        timed_lines = [l for l in timed_lines if l[0] + off < len(y16) / L.SR - 1]  # drop lines that shift outside the song
        lyr = L.timed(timed_lines, off, f)
        report = {"found": True, "method": "lrc-time", "offsetSec": off, "hit": hit, "lines": len(timed_lines)}
    else:
        texts = lines_of(lrc)
        if len(texts) < 2:
            sys.exit("歌词是空的")
        whisper = a.whisper or json.loads((d / "recipe.json").read_text(encoding="utf-8"))["whisperModel"]
        heard = L.heard_units(y16, whisper, L.guess_language(texts))
        lyr, report = L.align(texts, heard)
    report.update(source)
    song_file = d / "song.json"
    song = json.loads(song_file.read_text(encoding="utf-8"))
    bak = d / "song.json.bak"
    if not bak.exists():
        bak.write_text(json.dumps(song, ensure_ascii=False), encoding="utf-8")
    song["lyrics"], song["lyricsFrom"] = lyr, report
    song_file.write_text(json.dumps(song, ensure_ascii=False), encoding="utf-8")
    print(json.dumps(report, ensure_ascii=False), flush=True)


if __name__ == "__main__":
    main()
