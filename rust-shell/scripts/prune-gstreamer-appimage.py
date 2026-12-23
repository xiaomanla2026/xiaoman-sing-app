import os, re, subprocess, sys
APP = os.path.expanduser("~/.cache/xiaoman-rust-target/release/bundle/appimage/XiaomanSing.AppDir")
GST = os.path.join(APP, "usr/lib/gstreamer-1.0")
KEEP = set("libgstcoreelements.so libgstapp.so libgstautodetect.so libgstplayback.so libgsttypefindfunctions.so libgstaudioconvert.so libgstaudioresample.so libgstaudioparsers.so libgstvolume.so libgstalsa.so libgstpulseaudio.so libgstpipewire.so libgstflac.so libgstwavparse.so libgstogg.so libgstvorbis.so libgstopus.so libgstisomp4.so libgstmpg123.so libgsttaglib.so".split())
APPLY = "--apply" in sys.argv
def needed(p):
    try: out = subprocess.run(["readelf","-d",p], capture_output=True, text=True, timeout=10).stdout
    except Exception: return []
    return re.findall(r"\(NEEDED\)\s+Shared library: \[([^\]]+)\]", out)
def iself(p):
    try:
        with open(p,"rb") as f: return f.read(4) == b"\x7fELF"
    except Exception: return False
files = {}   # path -> set(needed basenames)
bybase = {}  # basename -> path (first, non symlink preferred)
for root, dirs, fs in os.walk(APP):
    for fn in fs:
        p = os.path.join(root, fn)
        if os.path.islink(p) or not iself(p): continue
        files[p] = set(needed(p))
        bybase.setdefault(fn, p)
plugins = sorted(f for f in os.listdir(GST) if f.endswith(".so") and os.path.isfile(os.path.join(GST,f)))
del_plugins = [os.path.join(GST,f) for f in plugins if f not in KEEP]
print("plugins", len(plugins), "keep", len(plugins)-len(del_plugins), "del", len(del_plugins))
print("mpg123 present:", any("mpg123" in f for f in plugins))
remaining = {p:v for p,v in files.items() if p not in set(del_plugins)}
# referrers among remaining files (by NEEDED basename)
ref = {}
for p, nd in remaining.items():
    for b in nd: ref.setdefault(b, set()).add(p)
# candidates = libs under usr/lib only
libdir = os.path.join(APP, "usr/lib")
changed = True
removed = []
while changed:
    changed = False
    for b in list(bybase.keys()):
        p = bybase[b]
        if p not in remaining: continue
        if not (p.startswith(libdir + "/") and not p.startswith(GST + "/")): continue
        rs = {x for x in ref.get(b, set()) if x in remaining and x != p}
        # only consider removing if it is not needed by anything remaining AND it was needed by a deleted plugin somewhere upstream
        if not rs:
            # check if some deleted/unlinked file needed it (so it is gstreamer-plugin-only dep)
            was_needed_by_deleted = any(b in files[q] for q in del_plugins) or any(b in files[q] for q in removed)
            if was_needed_by_deleted:
                del remaining[p]
                removed.append(p)
                changed = True
tot = sum(os.path.getsize(p) for p in removed)
print("removable libs:", len(removed), "MB:", round(tot/1048576,1))
for p in sorted(removed, key=lambda x: -os.path.getsize(x))[:25]: print(round(os.path.getsize(p)/1048576,1), os.path.basename(p))
ptot = sum(os.path.getsize(p) for p in del_plugins)
print("deleted plugins MB:", round(ptot/1048576,1))
if APPLY:
    for p in del_plugins + removed:
        try: os.remove(p)
        except Exception as e: print("rm fail", p, e)
    print("APPLIED")
else:
    open("/tmp/gst_plan.txt","w").write("\n".join(del_plugins + removed))