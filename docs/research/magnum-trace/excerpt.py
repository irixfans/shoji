"""Cut KB-sized excerpts from full arctrace.py logs (full logs stay in scratch).
usage: python3 -I excerpt.py LOGDIR OUTDIR"""
import os
import re
import sys

log, out = sys.argv[1], sys.argv[2]


def lines(name):
    return open(os.path.join(log, name), errors="replace").read().splitlines()


def put(name, rows):
    open(os.path.join(out, name), "w").write("\n".join(rows) + "\n")


def calls(rows, names, n=3):
    """First n call/return pairs for each of names."""
    seen, res, keep = {}, [], 0
    for i, r in enumerate(rows):
        m = re.match(r"(\d+) (\w+)", r)
        if m and "->" not in r:
            seen[m.group(2)] = seen.get(m.group(2), 0) + 1
            keep = 2 if m.group(2) in names and seen[m.group(2)] <= n else 0
        if keep:
            res.append(r[:420])
            keep -= 1 if "->" in r else 0
    return res


# 1. SPB, vectors, boot of the installed system, kernel hand-off
b = lines("09-installed-boot-final.log")
head = [r for r in b if r.startswith(("SPB", "RestartBlock", "FWVEC", "PRIVVEC", "armed"))]
first = [r for r in b if re.match(r"\d+ (Execute|Load|Invoke)", r) or re.match(r"\d+   -> ESUCCESS$", r)][:4]
res = head[:6] + ["... (FWVEC[0..36] as in the table in the note)"] + head[-8:]
res += ["", "# program start (firmware Execute -> Load -> Invoke), full argv and envp"] + [r[:2600] for r in b if re.match(r"\d+ (Execute|Load|Invoke)", r)]
res += ["", "# registers at the loader's first instruction (10b.log, same boot)"] + [r for r in lines("10b.log") if r.startswith("== osloader-entry")]
res += ["", "# first calls by the loader"] + calls(b, {"Open", "Write", "Seek", "Read", "GetEnvironmentVariable", "GetConfigurationData", "GetRelativeTime", "GetReadStatus", "FlushAllCaches"}, 2)
res += ["", "# memory descriptor walk"] + [r[:200] for r in b if "GetMemoryDescriptor" in r and "->" not in r][:0]
mem = []
for i, r in enumerate(b):
    if re.match(r"\d+ GetMemoryDescriptor", r):
        mem.append(re.sub(r" sp=\S+", "", r)[:120])
        mem.append(b[i + 1][:170])
res += mem
put("excerpt-osloader-boot.txt", res)

# 2. configuration tree as the loader walks it, and as the kernel receives it
tree = [re.sub(r" sp=\S+", "", r)[:260] for r in b if re.match(r"\d+ (GetChild|GetPeer)", r) is None and False]
walk = []
for i, r in enumerate(b):
    if re.match(r"\d+   -> 0x[0-9a-f]+ 0x[0-9a-f]+\{", r):
        walk.append(r.split("   -> ", 1)[1][:230])
put("excerpt-config-tree.txt", ["# components returned by GetChild/GetPeer during the osloader walk (first full pass)"] + walk[:26] +
    ["", "# GetConfigurationData results"] + [r[:330] for r in b if r.startswith(tuple("0123456789")) and "-> ESUCCESS data[" in r])

# 3. kernel hand-off block
k = [r for r in b if r.startswith(("== kernel", "kernel image", "   block", "   str@", "   loadertree", "   loadermem"))]
put("excerpt-kernel-handoff.txt", [r[:330] for r in k])

# 4. setupldr
s = lines("08-setupldr.log")
rows = [r[:2600] for r in s if re.match(r"\d+ (Execute|Load|Invoke)", r)]
rows += calls(s, {"GetDisplayStatus", "GetEnvironmentVariable"}, 2)
rows += [r[:330] for r in s if r.startswith(("kernel image", "== kernel", "   str@"))]
rows += ["", "# call counts"] + [l for l in os.popen("python3 -I %s/summarize.py %s/08-setupldr.log | head -1" % (os.path.dirname(os.path.abspath(__file__)), log)).read().splitlines()]
put("excerpt-setupldr.txt", rows)

# 5. arcinst
a = lines("01-arcinst.log")
rows = [r[:1800] for r in a if re.match(r"\d+ (Execute|Load|Invoke)", r)]
rows += calls(a, {"GetParent", "GetComponent", "GetFileInformation", "GetEnvironmentVariable", "SetEnvironmentVariable"}, 2)
rows += [r[:200] for r in a if re.match(r"\d+ (Open|Write) ", r) and ("Format" in r or "partition" in r)][:6]
put("excerpt-arcinst.txt", rows)

# 6. restart and shutdown
rows = []
for n in ("05b.log", "04b.log"):
    rows += ["# " + n] + [r for r in lines(n) if r.startswith(("armed", "==", "stopped"))]
put("excerpt-restart.txt", rows)
