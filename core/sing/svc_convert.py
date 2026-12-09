#!/usr/bin/env python3
"""Convert a dry vocal to Xiaoman's timbre through our own voice-conversion bridge (DDSP-SVC 6.3), not upstream Applio/RVC.

Why: upstream step 8 hard-codes Applio/RVC, while the active model here is DDSP-SVC 6.3
(exp/xiaoman63/model_3000.pt). svc-bridge (127.0.0.1:9881) already wraps it in an
Applio/RVC-compatible HTTP API, so this layer only turns it into multipart, sends it, and gets a wav back.

Only --input/--output/--key that the bridge really needs are sent; the bridge manages the voice model.
"""

import argparse
import json
import os
import sys
import urllib.request
import uuid

# Bridge address: localhost 9881 by default; a configured "voice bridge address" overrides it via DSH_SING_SVC
SVC = (os.environ.get("DSH_SING_SVC") or "http://127.0.0.1:9881").rstrip("/") + "/convert"
SVC_TOKEN = os.environ.get("DSH_SING_SVC_TOKEN") or ""

ap = argparse.ArgumentParser()
ap.add_argument("--input", required=True); ap.add_argument("--output", required=True)
ap.add_argument("--key", type=int, default=0)
ap.add_argument("--step", type=int, default=0)
args = ap.parse_args()


def post_multipart(url, fields, file_field, filename, payload, timeout=1800):
    boundary = "----svc" + uuid.uuid4().hex
    body = bytearray()
    for k, v in fields.items():
        body += f"--{boundary}\r\nContent-Disposition: form-data; name=\"{k}\"\r\n\r\n{v}\r\n".encode()
    body += f"--{boundary}\r\nContent-Disposition: form-data; name=\"{file_field}\"; filename=\"{filename}\"\r\n".encode()
    body += b"Content-Type: audio/wav\r\n\r\n" + payload + b"\r\n"
    body += f"--{boundary}--\r\n".encode()
    req = urllib.request.Request(url, data=bytes(body), method="POST", headers={"x-svc-token": SVC_TOKEN})
    req.add_header("Content-Type", f"multipart/form-data; boundary={boundary}")
    with urllib.request.urlopen(req, timeout=timeout) as resp:
        return resp.read()


with open(args.input, "rb") as fh:
    raw = fh.read()

# The bridge expects fields file / pitch (see bridge/server.mjs /convert), not Applio's sample/fPitchChange
engine = "dsvc"
try:
    audio = post_multipart(SVC, {"pitch": str(int(args.key)), **({"inferStep": str(args.step)} if getattr(args, "step", 0) else {})}, "file", "input.wav", raw)
except Exception as exc:  # Bridge down / timeout / 5xx: degrade to no voice conversion
    # 5xx 时 urllib 只给一句 "HTTP Error 500"，真正原因在响应体里（桥返回 {"error": "..."}）
    detail = ""
    try:
        body = getattr(exc, "read", None)
        if callable(body):
            detail = body().decode("utf-8", "replace").strip()[:300]
    except Exception:
        pass
    msg = str(exc).lower()
    if any(k in msg for k in ("out of memory", "oom", "memory access", "hip error", " 400")):
        sys.stderr.write("换声显存不够，换更小的分段重试\n")
        sys.exit(3)
    # Zero-config works: without a bridge use the separated lead; learning still completes, just in the original singer's timbre
    sys.stderr.write("换声桥不可用（" + str(exc) + ("：" + detail if detail else "") + "），本次不换声，直接用分离出的主唱\n")
    audio = raw
    engine = "passthrough"

if len(audio) < 1000:
    sys.stderr.write("换声输出不像 wav: " + audio[:200].decode("utf-8", "replace") + "\n")
    sys.exit(2)

with open(args.output, "wb") as fh:
    fh.write(audio)

print(json.dumps({"ok": True, "bytes": len(audio), "engine": engine, "key": args.key}))
