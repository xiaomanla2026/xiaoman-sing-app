# -*- coding: utf-8 -*-
"""ROCm torch has a broken torch.distributed; patch the few attributes MSST needs, then run inference.py"""
import os, sys, runpy
import torch
import torch.distributed as dist

if not hasattr(dist, 'is_initialized'):
    dist.is_initialized = lambda: False
if not hasattr(dist, 'get_rank'):
    dist.get_rank = lambda: 0
if not hasattr(dist, 'get_world_size'):
    dist.get_world_size = lambda: 1
if not hasattr(dist, 'barrier'):
    dist.barrier = lambda *a, **k: None
if not hasattr(dist, 'destroy_process_group'):
    dist.destroy_process_group = lambda *a, **k: None

here = os.path.dirname(os.path.abspath(__file__))
args = sys.argv[1:]

def _home_from(path, levels):
    p = os.path.abspath(path)
    for _ in range(levels):
        p = os.path.dirname(p)
    return p if os.path.exists(os.path.join(p, "inference.py")) else None

cwd_home = os.getcwd() if os.path.exists(os.path.join(os.getcwd(), "inference.py")) else None
home = cwd_home
if not home:
    for i, a in enumerate(args):
        if a in ("--config_path", "--start_check_point") and i + 1 < len(args):
            home = _home_from(args[i + 1], 2)
            if home:
                break
home = home or os.environ.get("MSST_HOME") or os.path.dirname(here)
if not os.path.exists(os.path.join(home, "inference.py")):
    sys.exit("run_msst: cannot locate inference.py (tried config_path/parent, MSST_HOME, script dir): " + home)

os.chdir(home)
sys.path.insert(0, home)
target = os.path.join(home, "inference.py")
sys.argv = ["inference.py"] + args
runpy.run_path(target, run_name="__main__")
