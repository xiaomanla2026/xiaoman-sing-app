#!/usr/bin/env python3
"""小满的歌 · 一键准备（AstrBot 插件自带）。

照 dsh-xiaoman-cover 的 setup.ts 搬过来的同一套步骤，只是运行在 AstrBot 插件里：
  gpu       看显卡（N 卡 / A 卡 / 没有）
  uv        从清华源取 uv（一个单文件工具）
  python    uv 装 Python 3.11
  venv      建学歌专用环境
  torch     PyTorch（N 卡 cu128/cu126；A 卡官方 ROCm 轮子）
  deps      engine/requirements.txt
  code      把分离代码（插件自带）放到 <HOME>/msst
  sep       三个分离模型（六轨 / 拆主唱 frazer / 去混响，约 1.8 GB）
  asr       听词组件（Qwen3-ASR + 对齐器 + audio.cpp，约 3.6 GB，可选）
  bridge    换声桥（Node）
  svc       DDSP-SVC 6.3 源码 + 官方预训练
  pretrain  底模（约 1 GB，可选）
  opentune  修音软件 OpenTune（约 200 MB，可选）
  voice     默认音色小满（约 1 GB）
  check     自检

命令行：
  python installer.py check
  python installer.py prepare [--skip-asr] [--skip-opentune] [--skip-pretrain]
  python installer.py install-voice <model.pth> [名字]
"""

import io
import json
import os
import re
import secrets
import shutil
import subprocess
import sys
import time
import urllib.parse
import urllib.request
import zipfile
from pathlib import Path

CORE = Path(__file__).resolve().parent
HOME = Path(os.environ.get("XIAOMAN_SING_HOME") or (Path.home() / ".xiaoman-sing")).resolve()
REQUIREMENTS = CORE / "requirements.txt"

TSINGHUA = "https://pypi.tuna.tsinghua.edu.cn/simple"
TORCH = "2.11.0"
TORCH_AMD = "2.10.0"
AMD_FLAVOR = "rocm7.13.0"
AMD_INDEX = "https://repo.amd.com/rocm/whl-multi-arch/"
AMD_MIRROR = "https://mirrors.nju.edu.cn/rocm-pypi"

SEP_MODELS = [
    ("logic_roformer.pt", 699446752, [
        "https://hf-mirror.com/ChenTechnology/logic_bsroformer/resolve/main/logic_roformer.pt",
        "https://huggingface.co/ChenTechnology/logic_bsroformer/resolve/main/logic_roformer.pt"]),
    ("bs_roformer_karaoke_frazer_becruily.ckpt", 204436907, [
        "https://hf-mirror.com/becruily/bs-roformer-karaoke/resolve/main/bs_roformer_karaoke_frazer_becruily.ckpt",
        "https://huggingface.co/becruily/bs-roformer-karaoke/resolve/main/bs_roformer_karaoke_frazer_becruily.ckpt"]),
    ("dereverb_mel_band_roformer_anvuew_sdr_19.1729.ckpt", 913107578, [
        "https://hf-mirror.com/anvuew/dereverb_mel_band_roformer/resolve/main/dereverb_mel_band_roformer_anvuew_sdr_19.1729.ckpt",
        "https://huggingface.co/anvuew/dereverb_mel_band_roformer/resolve/main/dereverb_mel_band_roformer_anvuew_sdr_19.1729.ckpt"]),
]
DDSP_SRC_URLS = [
    "https://ghfast.top/https://github.com/yxlllc/DDSP-SVC/archive/refs/heads/6.3.zip",
    "https://github.com/yxlllc/DDSP-SVC/archive/refs/heads/6.3.zip",
]
CONTENTVEC_URLS = [
    "https://huggingface.co/lengyue233/content-vec-best/resolve/main/pytorch_model.bin",
    "https://hf-mirror.com/lengyue233/content-vec-best/resolve/main/pytorch_model.bin",
]
NSF_URLS = [
    "https://ghfast.top/https://github.com/openvpi/vocoders/releases/download/pc-nsf-hifigan-44.1k-hop512-128bin-2025.02/pc_nsf_hifigan_44.1k_hop512_128bin_2025.02.zip",
    "https://github.com/openvpi/vocoders/releases/download/pc-nsf-hifigan-44.1k-hop512-128bin-2025.02/pc_nsf_hifigan_44.1k_hop512_128bin_2025.02.zip",
]
ASR_MODELS = [
    ("qwen3-asr-1.7b-q8_0.gguf", 2473017600, [
        "https://modelscope.cn/models/audio-cpp/audio.cpp-gguf/resolve/main/Qwen3-ASR-1.7B-GGUF/qwen3-asr-1.7b-q8_0.gguf",
        "https://hf-mirror.com/audio-cpp/audio.cpp-gguf/resolve/main/Qwen3-ASR-1.7B-GGUF/qwen3-asr-1.7b-q8_0.gguf"]),
    ("qwen3-forced-aligner-0.6b-q8_0.gguf", 1142622368, [
        "https://modelscope.cn/models/audio-cpp/audio.cpp-gguf/resolve/main/Qwen3-ForcedAligner-0.6B-GGUF/qwen3-forced-aligner-0.6b-q8_0.gguf",
        "https://hf-mirror.com/audio-cpp/audio.cpp-gguf/resolve/main/Qwen3-ForcedAligner-0.6B-GGUF/qwen3-forced-aligner-0.6b-q8_0.gguf"]),
]
AUDIOCPP_URLS = [
    "https://ghfast.top/https://github.com/0xShug0/audio.cpp/releases/download/v0.9.6/audio-v0.9.6-bin-windows-x64-vulkan.zip",
    "https://github.com/0xShug0/audio.cpp/releases/download/v0.9.6/audio-v0.9.6-bin-windows-x64-vulkan.zip",
]
PRETRAIN_ID = "ddsp6.3_6x512_10x2048"
PRETRAIN_SIZE = 1037295691
OPENTUNE_FILES = [
    ("OpenTune.exe", 39339520),
    ("OpenTuneOnnxRuntime_1_24_4.dll", 17328152),
    ("DirectML.dll", 18527776),
    ("fcpe.onnx", 43340548),
    ("hifigan.onnx", 56616643),
]
OPENTUNE_REPO = "https://modelscope.cn/api/v1/models/xiaomanla2026/opentune-control/repo?Revision=master&FilePath="
VOICE_REPOS = [
    "https://modelscope.cn/api/v1/models/xiaomanla2026/xiaoman-voice/repo?Revision=master&FilePath=",
    "https://modelscope.ai/api/v1/models/xiaomanla2026/xiaoman-voice/repo?Revision=master&FilePath=",
]

WINDOWS = os.name == "nt"
NO_WINDOW = 0x08000000 if WINDOWS else 0
ENGINE = HOME / "engine"


def log(msg):
    print(f"[准备] {msg}", flush=True)


def run(cmd, cwd=None, env=None, timeout=None):
    done = subprocess.run(
        [str(x) for x in cmd], cwd=str(cwd) if cwd else None,
        env={**os.environ, **(env or {})},
        stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
        text=True, encoding="utf-8", errors="replace",
        creationflags=NO_WINDOW, timeout=timeout)
    if done.returncode != 0:
        raise RuntimeError(f"{Path(str(cmd[0])).name} 失败：{(done.stdout or '')[-600:]}")
    return done.stdout or ""


def _fetch(url, timeout=60):
    req = urllib.request.Request(url, headers={"User-Agent": "Mozilla/5.0"})
    return urllib.request.urlopen(req, timeout=timeout)


def download(urls, dest: Path, size=None):
    """多镜像依次试；有 size 就严格比大小。"""
    dest = Path(dest)
    dest.parent.mkdir(parents=True, exist_ok=True)
    last = None
    for url in urls:
        tmp = dest.with_suffix(dest.suffix + ".part")
        try:
            log(f"下载 {dest.name} ← {url[:76]}")
            with _fetch(url) as r, open(tmp, "wb") as f:
                total = int(r.headers.get("Content-Length") or 0)
                got = 0
                while True:
                    chunk = r.read(1024 * 256)
                    if not chunk:
                        break
                    f.write(chunk)
                    got += len(chunk)
            if size and got != size:
                raise RuntimeError(f"大小不对 {got}/{size}")
            if not size and got < 1024:
                raise RuntimeError(f"只有 {got} 字节")
            if total and abs(got - total) > 1024:
                raise RuntimeError(f"没下完整 {got}/{total}")
            tmp.replace(dest)
            return url
        except Exception as e:
            last = e
            tmp.unlink(missing_ok=True)
    raise RuntimeError("所有源都失败：" + str(last))


def unzip(zip_path, to: Path):
    to.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(zip_path) as z:
        z.extractall(to)


def engine_python() -> Path:
    return ENGINE / "venv" / ("Scripts/python.exe" if WINDOWS else "bin/python")


def uv_exe() -> Path:
    return ENGINE / ("uv.exe" if WINDOWS else "uv")


# ---------- 各步骤 ----------
def detect_gpu():
    if WINDOWS:
        try:
            out = run(["nvidia-smi", "--query-gpu=name,memory.total,driver_version", "--format=csv,noheader,nounits"], timeout=25)
            name, mem, driver = [x.strip() for x in out.strip().splitlines()[0].split(",")]
            if name:
                return {"name": name, "mem": mem, "driver": driver, "vendor": "nvidia"}
        except Exception:
            pass
        try:
            out = run(["powershell", "-NoProfile", "-Command",
                       "(Get-CimInstance Win32_VideoController | Where-Object { $_.Name -match 'AMD|Radeon' } | Select-Object -First 1 -ExpandProperty Name)"], timeout=30)
            if out.strip():
                return {"name": out.strip(), "mem": "?", "driver": "?", "vendor": "amd"}
        except Exception:
            pass
    return None


def install_uv():
    uv = uv_exe()
    if uv.exists():
        return "uv 已经有了"
    ENGINE.mkdir(parents=True, exist_ok=True)
    idx = _fetch(f"{TSINGHUA}/uv/", timeout=30).read().decode("utf-8", "replace")
    links = re.findall(r'href="([^"]+/(uv-([\d.]+)-py3-none-[^"#]*?\.whl))(#[^"]*)?"', idx)
    tag = "win_amd64" if WINDOWS else ("manylinux_2_17_aarch64" if os.uname().machine == "aarch64" else "manylinux_2_17_x86_64")
    cand = [l for l in links if tag in l[1]]
    if not cand:
        raise RuntimeError(f"清华源上找不到 uv 安装包（{tag}）")
    url = urllib.parse.urljoin(f"{TSINGHUA}/uv/", cand[-1][0])
    data = _fetch(url, timeout=180).read()
    with zipfile.ZipFile(io.BytesIO(data)) as z:
        for n in z.namelist():
            if n.replace("\\", "/").endswith("scripts/uv.exe" if WINDOWS else "scripts/uv"):
                uv.write_bytes(z.read(n))
                break
    if not uv.exists():
        raise RuntimeError("uv 安装包里没找到 uv")
    return f"uv {cand[-1][2]}"


def ensure_python():
    uv = uv_exe()
    try:
        run([uv, "python", "find", "3.11"], timeout=60)
        return "Python 3.11 已经有了"
    except Exception:
        pass
    try:
        run([uv, "python", "install", "3.11"], timeout=1200)
    except Exception:
        run([uv, "python", "install", "3.11"], timeout=1200)  # 镜像偶尔抖，再来一次
    return "Python 3.11 装好了"


def ensure_venv():
    py = engine_python()
    if py.exists():
        return "学歌环境已经有了"
    run([uv_exe(), "venv", ENGINE / "venv", "--python", "3.11"], timeout=600)
    return "学歌环境建好了"


def ensure_torch(gpu):
    py = engine_python()
    have = ""
    try:
        have = run([py, "-c", "import torch;print(torch.__version__)"], timeout=120).strip()
    except Exception:
        pass
    if gpu and gpu["vendor"] == "amd":
        if have.startswith(TORCH_AMD) and "+rocm" in have:
            return f"PyTorch {have}（AMD ROCm，已经有了）"
        base = ["uv", "pip", "install", "--python", str(py),
                f"torch=={TORCH_AMD}+{AMD_FLAVOR}", f"torchaudio=={TORCH_AMD}+{AMD_FLAVOR}"]
        if have:
            base += ["--reinstall-package", "torch", "--reinstall-package", "torchaudio"]
        try:
            run([uv_exe(), *base, "--index-url", f"{AMD_MIRROR}/{AMD_FLAVOR}/",
                 "--extra-index-url", TSINGHUA, "--index-strategy", "unsafe-best-match"], timeout=3600)
            return f"PyTorch {TORCH_AMD}+{AMD_FLAVOR}（AMD ROCm，国内镜像）"
        except Exception:
            run([uv_exe(), *base, "--index-url", AMD_INDEX,
                 "--extra-index-url", TSINGHUA, "--index-strategy", "unsafe-best-match"], timeout=3600)
            return f"PyTorch {TORCH_AMD}+{AMD_FLAVOR}（AMD ROCm，官方源）"
    flavor = "cpu"
    if gpu and gpu["vendor"] == "nvidia":
        try:
            major = int(str(gpu.get("driver", "0")).split(".")[0])
        except Exception:
            major = 0
        flavor = "cu128" if major >= 570 else "cu126"
    if have.startswith(TORCH) and f"+{flavor}" in have:
        return f"PyTorch {have}（已经有了）"
    pkgs = [f"torch=={TORCH}", f"torchaudio=={TORCH}"]
    base = ["uv", "pip", "install", "--python", str(py), *pkgs]
    if have:
        base += ["--reinstall-package", "torch", "--reinstall-package", "torchaudio"]
    try:
        run([uv_exe(), *base, "--index-url", f"https://download.pytorch.org/whl/{flavor}"], timeout=3600)
    except Exception:
        run([uv_exe(), *base, "--index-url", TSINGHUA,
             "--find-links", f"https://mirrors.aliyun.com/pytorch-wheels/{flavor}/"], timeout=3600)
    return f"PyTorch {TORCH}+{flavor}"


def ensure_deps():
    py = engine_python()
    try:
        run([py, "-c", "import librosa,soundfile,torchcrepe,faiss,faster_whisper,resampy,numpy,scipy,transformers,pedalboard,loralib"], timeout=180)
        return "依赖齐了"
    except Exception:
        pass
    if REQUIREMENTS.exists():
        run([uv_exe(), "pip", "install", "--python", str(py), "-r", str(REQUIREMENTS),
             "-i", TSINGHUA], timeout=3600)
    return "依赖装好了"


def ensure_code():
    """MSST 分离代码（插件自带，约 1 MB）。"""
    dst = HOME / "msst"
    if (dst / "inference.py").exists() and (dst / "models").exists():
        return "分离代码已经放好"
    shutil.copytree(CORE / "msst", dst, dirs_exist_ok=True)
    return "分离代码放好了"


def ensure_sep():
    pre = HOME / "msst" / "pretrain"
    pre.mkdir(parents=True, exist_ok=True)
    for name, size, urls in SEP_MODELS:
        dest = pre / name
        if dest.exists() and dest.stat().st_size == size:
            continue
        download(urls, dest, size=size)
    if not (HOME / "msst" / "configs" / "logic_pro_config_v1.yaml").exists():
        shutil.copytree(CORE / "msst" / "configs", HOME / "msst" / "configs", dirs_exist_ok=True)
    return "分离模型装好了（六轨 + 拆主唱 frazer + 去混响，约 1.8 GB）"


def ensure_asr():
    d = HOME / "asr"
    exe = d / ("audiocpp_cli.exe" if WINDOWS else "audiocpp_cli")
    ok = exe.exists() and all((d / n).exists() and (d / n).stat().st_size == s for n, s, _ in ASR_MODELS)
    if ok:
        return "听词组件已经装好（Qwen3-ASR）"
    d.mkdir(parents=True, exist_ok=True)
    if not exe.exists():
        z = HOME / "audiocpp.zip"
        download(AUDIOCPP_URLS, z)
        unzip(z, d)
        z.unlink(missing_ok=True)
        if not exe.exists():
            raise RuntimeError("压缩包里没找到 audiocpp_cli.exe")
    for name, size, urls in ASR_MODELS:
        dest = d / name
        if dest.exists() and dest.stat().st_size == size:
            continue
        download(urls, dest, size=size)
    return "听词组件装好了（Qwen3-ASR + 对齐器）"


def ensure_bridge():
    b = HOME / "bridge"
    b.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(CORE / "bridge" / "server.mjs", b / "server.mjs")
    tok = b / "token"
    if not tok.exists():
        tok.write_text(secrets.token_hex(24), encoding="utf-8")
    if not shutil.which("node"):
        raise RuntimeError("没找到 Node.js（换声桥要它），装个 Node 18+ 再点一次准备")
    return "换声桥就绪（Node）"


def ensure_svc():
    svc = HOME / "svc" / "ddsp"
    if not (svc / "ddsp" / "vocoder.py").exists():
        z = HOME / "ddsp-svc-63.zip"
        download(DDSP_SRC_URLS, z)
        tmp = HOME / "_svc_unzip"
        shutil.rmtree(tmp, ignore_errors=True)
        unzip(z, tmp)
        inner = next((p for p in tmp.iterdir() if (p / "ddsp" / "vocoder.py").exists()), None)
        if not inner:
            raise RuntimeError("源码包里没找到 ddsp/vocoder.py")
        shutil.copytree(inner, svc, dirs_exist_ok=True)
        shutil.rmtree(tmp, ignore_errors=True)
        z.unlink(missing_ok=True)
    for f in ("ddsp63_server.py", "ddsp_server.py", "preprocess_one.py"):
        src = CORE / "bridge" / f
        if src.exists():
            shutil.copyfile(src, svc / f)
    pre = svc / "pretrain"
    cv = pre / "contentvec" / "pytorch_model.bin"
    if not (cv.exists() and cv.stat().st_size > 1024 * 1024):
        download(CONTENTVEC_URLS, cv)
    alias = pre / "contentvec" / "checkpoint_best_legacy_500.pt"
    if cv.exists() and not alias.exists():
        try:
            os.link(cv, alias)
        except Exception:
            shutil.copyfile(cv, alias)
    if not (pre / "nsf_hifigan" / "model").exists():
        z = HOME / "nsf_hifigan.zip"
        download(NSF_URLS, z)
        tmp = HOME / "_nsf_unzip"
        shutil.rmtree(tmp, ignore_errors=True)
        unzip(z, tmp)
        inner = next((p for p in tmp.iterdir() if (p / "model.ckpt").exists()), None)
        if inner:
            shutil.copytree(inner, pre / "nsf_hifigan", dirs_exist_ok=True)
            (pre / "nsf_hifigan" / "model.ckpt").replace(pre / "nsf_hifigan" / "model")
        shutil.rmtree(tmp, ignore_errors=True)
        z.unlink(missing_ok=True)
    py = engine_python()
    try:
        run([py, "-c", "import fastapi,uvicorn,multipart,torchcrepe,torchfcpe,pyworld,parselmouth,soundfile,resampy,sklearn,transformers,yaml"], timeout=180)
    except Exception:
        run([uv_exe(), "pip", "install", "--python", str(py), "fastapi", "uvicorn", "python-multipart",
             "torchcrepe", "torchfcpe", "pyworld", "praat-parselmouth", "soundfile", "resampy",
             "scikit-learn", "transformers", "PyYAML", "-i", TSINGHUA], timeout=1800)
    return "换声引擎（DDSP-SVC 6.3）装好了"


def ensure_pretrain():
    d = HOME / "svc" / "pretrain"
    dest = d / f"{PRETRAIN_ID}.pt"
    if dest.exists() and dest.stat().st_size >= PRETRAIN_SIZE - 4096:
        return "底模已经有了"
    d.mkdir(parents=True, exist_ok=True)
    z = HOME / f"{PRETRAIN_ID}.sf_dlc"
    download([f"https://hf-mirror.com/SVCFusion/DDSP6.3-Pretrain/resolve/main/{PRETRAIN_ID}.sf_dlc",
              f"https://huggingface.co/SVCFusion/DDSP6.3-Pretrain/resolve/main/{PRETRAIN_ID}.sf_dlc"], z)
    tmp = HOME / "_pretrain_unzip"
    shutil.rmtree(tmp, ignore_errors=True)
    with zipfile.ZipFile(z) as zf:
        zf.extractall(tmp)
    pkl = next(tmp.rglob("data.pkl"), None)
    if not pkl:
        raise RuntimeError("底模包里没找到 data.pkl")
    pkl.replace(dest)
    shutil.rmtree(tmp, ignore_errors=True)
    z.unlink(missing_ok=True)
    return "底模装好了"


def ensure_opentune():
    d = HOME / "opentune"
    if all((d / n).exists() and (d / n).stat().st_size == s for n, s in OPENTUNE_FILES):
        return "OpenTune 已经装好"
    d.mkdir(parents=True, exist_ok=True)
    for name, size in OPENTUNE_FILES:
        dest = d / name
        if dest.exists() and dest.stat().st_size == size:
            continue
        download([OPENTUNE_REPO + urllib.parse.quote(name)], dest, size=size)
    return "OpenTune 装好了"


def ensure_voice():
    exp = HOME / "svc" / "exp" / "xiaoman-dsvc"
    voices = HOME / "voices" / "xiaoman-dsvc"
    exp.mkdir(parents=True, exist_ok=True)
    voices.mkdir(parents=True, exist_ok=True)
    model = exp / "model.pth"
    if not (model.exists() and model.stat().st_size > 1024 * 1024):
        download([u + "model_3000.pt" for u in VOICE_REPOS], model)
    cfg = exp / "config.yaml"
    if not cfg.exists():
        download([u + "config.yaml" for u in VOICE_REPOS], cfg)
    vm = voices / "model.pth"
    if not vm.exists():
        try:
            os.link(model, vm)
        except Exception:
            shutil.copyfile(model, vm)
    vj = voices / "voice.json"
    if not vj.exists():
        vj.write_text(json.dumps({"name": "小满（DDSP-SVC 6.3 · 3000 步）", "addedAt": int(time.time() * 1000)},
                                 ensure_ascii=False, indent=2), encoding="utf-8")
    return "默认音色装好了（小满）"


def check():
    py = engine_python()
    items = {
        "engine": py.exists(),
        "uv": uv_exe().exists(),
        "msstCode": (HOME / "msst" / "inference.py").exists(),
        "separator": (HOME / "msst" / "pretrain" / "logic_roformer.pt").exists(),
        "karaoke": (HOME / "msst" / "pretrain" / "bs_roformer_karaoke_frazer_becruily.ckpt").exists()
        or (HOME / "msst" / "pretrain" / "mel_band_roformer_karaoke_becruily.ckpt").exists(),
        "dereverb": (HOME / "msst" / "pretrain" / "dereverb_mel_band_roformer_anvuew_sdr_19.1729.ckpt").exists(),
        "ddsp": (HOME / "svc" / "ddsp" / "ddsp" / "vocoder.py").exists(),
        "voice": (HOME / "svc" / "exp" / "xiaoman-dsvc" / "model.pth").exists(),
        "bridge": (HOME / "bridge" / "server.mjs").exists() and bool(shutil.which("node")),
    }
    missing = [k for k, v in items.items() if not v]
    return {"home": str(HOME), "items": items, "missing": missing, "ready": not missing}


def prepare(skip=()):
    out = []

    def step(name, fn, *args):
        try:
            out.append((name, fn(*args)))
        except Exception as e:
            out.append((name, f"失败：{e}"))
            raise

    gpu = None
    try:
        gpu = detect_gpu()
        out.append(("gpu", (gpu["name"] + "（" + gpu["vendor"] + "）") if gpu else "没找到 N 卡/A 卡，会装 CPU 版（很慢）"))
        step("uv", install_uv)
        step("python", ensure_python)
        step("venv", ensure_venv)
        step("torch", ensure_torch, gpu)
        step("deps", ensure_deps)
        step("code", ensure_code)
        step("sep", ensure_sep)
        if "asr" not in skip:
            try:
                step("asr", ensure_asr)
            except Exception as e:
                out.append(("asr", f"跳过：{e}"))
        else:
            out.append(("asr", "跳过"))
        step("bridge", ensure_bridge)
        step("svc", ensure_svc)
        if "pretrain" not in skip:
            try:
                step("pretrain", ensure_pretrain)
            except Exception as e:
                out.append(("pretrain", f"跳过：{e}"))
        else:
            out.append(("pretrain", "跳过"))
        if "opentune" not in skip:
            try:
                step("opentune", ensure_opentune)
            except Exception as e:
                out.append(("opentune", f"跳过：{e}"))
        else:
            out.append(("opentune", "跳过"))
        step("voice", ensure_voice)
    except Exception:
        pass
    return out


def install_voice(model_path, name=""):
    src = Path(model_path).expanduser().resolve()
    if not src.exists():
        raise SystemExit(f"文件不存在：{src}")
    if src.suffix.lower() not in (".pt", ".pth"):
        raise SystemExit("音色模型要是 DDSP-SVC 6.3 训出来的 .pt / .pth")
    slug = re.sub(r"[^\w\-]+", "-", (name or src.parent.name or "voice")).strip("-")[:40] or "voice"
    exp = HOME / "svc" / "exp" / slug
    voices = HOME / "voices" / slug
    exp.mkdir(parents=True, exist_ok=True)
    voices.mkdir(parents=True, exist_ok=True)
    target = exp / "model.pth"
    shutil.copyfile(src, target)
    cfg = src.parent / "config.yaml"
    if cfg.exists():
        shutil.copyfile(cfg, exp / "config.yaml")
    try:
        os.link(target, voices / "model.pth")
    except Exception:
        shutil.copyfile(target, voices / "model.pth")
    (voices / "voice.json").write_text(json.dumps({"name": name or slug, "addedAt": int(time.time() * 1000)},
                                                   ensure_ascii=False, indent=2), encoding="utf-8")
    print(f"音色已导入：{voices}")


if __name__ == "__main__":
    cmd = sys.argv[1] if len(sys.argv) > 1 else "check"
    if cmd == "check":
        print(json.dumps(check(), ensure_ascii=False, indent=2))
    elif cmd == "prepare":
        skip = {a[2:] for a in sys.argv[2:] if a.startswith("--")}
        for name, msg in prepare(skip):
            print(f"{name}: {msg}")
    elif cmd == "install-voice":
        if len(sys.argv) < 3:
            raise SystemExit("用法: installer.py install-voice <model.pth> [名字]")
        install_voice(sys.argv[2], sys.argv[3] if len(sys.argv) > 3 else "")
    else:
        print("用法: installer.py check | prepare | install-voice <model.pth> [名字]")
