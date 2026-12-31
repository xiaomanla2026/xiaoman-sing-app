#!/usr/bin/env python3
"""组装 <rust-shell>/bundle-runtime（Tauri 安装包的 resources；不入库，构建前必须现组）。

来源（单一真源）：
  ui/       <- xiaoman-sing-app/ui/                              （vite 构建产物 + 静态资源，原样镜像）
  plugin/   <- dsh-xiaoman-cover/runtime/plugin/{assets,engine,bridge}  （插件 build.mjs 的产物）
               + dsh-xiaoman-cover/package.json + README.md       （当前版，不取旧副本）
  docs/     <- dsh-xiaoman-cover/docs/说明书-*-详细版.{html,md,pdf} -> manual.{html,md,pdf}
               + dsh-xiaoman-cover/docs/更新说明-*                    -> 同名文件
               + dsh-xiaoman-cover/docs/screenshots/*              -> docs/screenshots/

用法：
  python rust-shell/scripts/assemble-bundle-runtime.py            # 组装（先清空 ui/plugin/docs 再复制）
  python rust-shell/scripts/assemble-bundle-runtime.py --check    # 只校验，不改文件；一致 exit 0，否则 1
  --plugin-repo PATH / --out PATH                                 # 覆盖默认路径
默认插件仓：<sing-app>/../dsh-xiaoman-cover（同 projects/repos 下）。
"""
import argparse, hashlib, os, shutil, sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
RUST = HERE.parent
SING = RUST.parent
DEFAULT_OUT = RUST / "bundle-runtime"
DEFAULT_PLUGIN = SING.parent / "dsh-xiaoman-cover"
SKIP_DIRS = {"__pycache__"}

def sha(p: Path) -> str:
    h = hashlib.sha256()
    with open(p, "rb") as f:
        for b in iter(lambda: f.read(1 << 20), b""):
            h.update(b)
    return h.hexdigest()

def skip(name: str) -> bool:
    return name in SKIP_DIRS or name.endswith(".pyc")

def planned(ui: Path, plugin: Path):
    """返回 {相对 bundle-runtime 的路径: (来源文件, 目标字节 or None=复制源文件)}；也返回来源标签。"""
    out = {}
    if not ui.is_dir():
        raise SystemExit(f"ui 目录不存在: {ui}")
    for dp, dn, fn in os.walk(ui):
        dn[:] = [d for d in dn if not skip(d)]
        for f in fn:
            if skip(f):
                continue
            p = Path(dp) / f
            out["ui/" + p.relative_to(ui).as_posix()] = p
    rt = plugin / "runtime" / "plugin"
    for sub in ("assets", "engine", "bridge"):
        base = rt / sub
        if not base.is_dir():
            raise SystemExit(f"插件 runtime 缺 {sub}: {base}（先到插件仓跑 node build.mjs）")
        for dp, dn, fn in os.walk(base):
            dn[:] = [d for d in dn if not skip(d)]
            for f in fn:
                if skip(f):
                    continue
                p = Path(dp) / f
                out["plugin/" + p.relative_to(rt).as_posix()] = p
    for f in ("package.json", "README.md"):
        p = plugin / f
        if not p.is_file():
            raise SystemExit(f"插件仓缺 {f}: {p}")
        out["plugin/" + f] = p
    docs = plugin / "docs"
    for ext in ("html", "md", "pdf"):
        cands = sorted(docs.glob(f"说明书-*-详细版.{ext}"))
        if not cands:
            raise SystemExit(f"插件 docs 缺 说明书-*-详细版.{ext}: {docs}")
        out[f"docs/manual.{ext}"] = cands[-1]
    for p in sorted(docs.glob("更新说明-*")):
        if p.is_file() and p.suffix in (".md", ".html", ".pdf"):
            out["docs/" + p.name] = p
    shots = docs / "screenshots"
    if not shots.is_dir():
        raise SystemExit(f"插件 docs 缺 screenshots/: {shots}")
    for p in sorted(shots.iterdir()):
        if p.is_file():
            out["docs/screenshots/" + p.name] = p
    return out

def actual(out: Path):
    d = {}
    for sub in ("ui", "plugin", "docs"):
        base = out / sub
        if not base.is_dir():
            continue
        for dp, dn, fn in os.walk(base):
            for f in fn:
                p = Path(dp) / f
                d[p.relative_to(out).as_posix()] = p
    return d

def main():
    ap = argparse.ArgumentParser(description="组装 / 校验 rust-shell/bundle-runtime")
    ap.add_argument("--check", action="store_true", help="只校验，不改文件")
    ap.add_argument("--plugin-repo", default=os.environ.get("XIAOMAN_PLUGIN_REPO") or str(DEFAULT_PLUGIN))
    ap.add_argument("--ui", default=None, help="默认 <sing-app>/ui")
    ap.add_argument("--out", default=str(DEFAULT_OUT))
    a = ap.parse_args()
    ui = Path(a.ui) if a.ui else SING / "ui"
    plugin = Path(a.plugin_repo)
    out = Path(a.out)
    want = planned(ui, plugin)
    have = actual(out)
    problems = []
    for k in sorted(want):
        if k not in have:
            problems.append(("缺", k))
        elif sha(have[k]) != sha(want[k]):
            problems.append(("不同", k))
    for k in sorted(have):
        if k not in want:
            problems.append(("多出", k))
    if a.check:
        if problems:
            print(f"bundle-runtime 与来源不一致：{len(problems)} 处（缺 {sum(1 for t,_ in problems if t=='缺')} / 不同 {sum(1 for t,_ in problems if t=='不同')} / 多出 {sum(1 for t,_ in problems if t=='多出')}）")
            for t, k in problems[:15]:
                print(f"  {t} {k}")
            print("→ 重新组装：python rust-shell/scripts/assemble-bundle-runtime.py")
            sys.exit(1)
        print(f"bundle-runtime 与来源一致（{len(want)} 文件：ui {sum(1 for k in want if k.startswith('ui/'))} / plugin {sum(1 for k in want if k.startswith('plugin/'))} / docs {sum(1 for k in want if k.startswith('docs/'))}）")
        return
    if problems:
        print(f"待更新 {len(problems)} 处（缺 {sum(1 for t,_ in problems if t=='缺')} / 不同 {sum(1 for t,_ in problems if t=='不同')} / 多出 {sum(1 for t,_ in problems if t=='多出')}）")
        for t, k in problems[:8]:
            print(f"  {t} {k}")
    if not out.is_dir():
        raise SystemExit(f"输出目录不存在: {out}")
    for sub in ("ui", "plugin", "docs"):
        shutil.rmtree(out / sub, ignore_errors=True)
    for k, src in want.items():
        dst = out / k
        dst.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(src, dst)
    total = sum((out / k).stat().st_size for k in want)
    print(f"已组装 → {out}：{len(want)} 文件，{total/1024/1024:.1f} MB")

if __name__ == "__main__":
    main()
