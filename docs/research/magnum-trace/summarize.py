"""Summarise an arctrace.py call log: per-call counts, distinct arguments, odd results.
usage: python3 -I summarize.py LOG"""
import collections
import re
import sys

calls = collections.Counter()
opens = collections.Counter()
reads = collections.Counter()
seekmodes = collections.Counter()
errs = collections.Counter()
rets = collections.defaultdict(collections.Counter)
writes = collections.Counter()
ras = collections.defaultdict(set)
cfg = []
env = []
cur = None
for line in open(sys.argv[1], errors="replace"):
    m = re.match(r"(\d+) (\w+)(\|\S+)? ra=(0x[0-9a-f]+) sp=\S+ (.*)", line)
    if m:
        n, name, _, ra, rest = m.groups()
        calls[name] += 1
        ras[name].add(ra[:-4] + "xxxx")
        cur = (name, rest)
        if name == "Open":
            p = re.search(r"path=(.*?) mode=(\d+)", rest)
            opens[(p.group(1), p.group(2))] += 1
        elif name == "Read":
            reads[int(re.search(r" n=(\d+)", rest).group(1))] += 1
        elif name == "Seek":
            seekmodes[rest.rsplit("mode=", 1)[-1]] += 1
        elif name == "Write":
            t = re.search(r"text=(.*)", rest)
            if t:
                writes[t.group(1)[:60]] += 1
        elif name == "GetEnvironmentVariable":
            env.append(rest)
        continue
    m = re.match(r"(\d+)   -> (.*)", line)
    if m and cur:
        r = m.group(2)
        key = r.split()[0]
        rets[cur[0]][key if key.startswith("E") or key.startswith("0x0") else "ok-ptr/val"] += 1
        if cur[0] == "GetConfigurationData":
            cfg.append((cur[1], r))
        if cur[0] in ("GetEnvironmentVariable",):
            env.append("   " + r)

print("== calls:", dict(calls.most_common()))
print("== caller regions:", {k: sorted(v)[:4] for k, v in ras.items()})
print("== results by call:", {k: dict(v) for k, v in rets.items()})
print("== Open (path, mode):")
for k, v in opens.most_common(12):
    print("  ", v, k)
print("== Read sizes:", dict(reads.most_common(10)))
print("== Seek modes:", dict(seekmodes))
print("== distinct Write texts (first 12):")
for k, v in list(writes.items())[:12]:
    print("  ", v, k)
print("== GetEnvironmentVariable:")
for e in env:
    print("  ", e[:160])
print("== GetConfigurationData (%d):" % len(cfg))
for a, r in cfg:
    print("  ", a[:150].replace("buf=", ""), "|", r[:110])
