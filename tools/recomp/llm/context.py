"""What the model is shown about a routine: its lifted Rust, who calls it, whom it calls and the device registers it touches."""
import copy
import hashlib
import json
import os
import re

CALL = re.compile(r"\b(?:callg|call)\(g,\s*(0x[0-9a-fA-F]+)")
HEX = re.compile(r"\b0x([0-9a-fA-F]{8})\b")
NEUTRAL = re.compile(r"^fn_[0-9a-f]+$")
KSEG = (0x80000000, 0xC0000000)


class Routine:
    def __init__(self, entry, source):
        self.addr = int(entry["address"], 16)
        self.hex = entry["address"]
        self.entry = entry
        self.source = source
        self.rust_name = entry["rust_name"]
        self.args = entry.get("args", 0)

    def name_of(self):
        return self.rust_name

    def content_hash(self):
        """Hash of the lifted text with the routine's own name blanked, so applying a name does not change it."""
        text = re.sub(r"\b%s\b" % re.escape(self.rust_name), "FN", self.source)
        return hashlib.sha256(text.encode()).hexdigest()

    def callees(self):
        return sorted({int(m, 16) for m in CALL.findall(self.source)})

    def body(self, max_lines):
        """The routine's own function, without the module header and the register-file wrapper."""
        lines = [l for l in self.source.splitlines() if not l.startswith("use ") and not l.startswith("#[allow")]
        cut = next((i for i, l in enumerate(lines) if l.startswith("pub unsafe fn h_")), len(lines))
        lines = lines[:cut]
        while lines and not lines[0].strip():
            lines.pop(0)
        while lines and not lines[-1].strip():
            lines.pop()
        if len(lines) > max_lines:
            lines = lines[:max_lines] + ["// ... %d more lines not shown" % (len(lines) - max_lines)]
        return "\n".join(lines)


class Regs:
    """Named address ranges; the narrowest range holding an address names it."""

    def __init__(self, ranges=()):
        self.ranges = sorted(((int(r["start"], 16), int(r["start"], 16) + int(r["size"], 0), r["name"]) for r in ranges),
                             key=lambda r: r[1] - r[0])

    @classmethod
    def load(cls, path):
        if not path:
            return cls()
        with open(path) as f:
            return cls(json.load(f)["ranges"])

    def lookup(self, value):
        if not KSEG[0] <= value < KSEG[1]:
            return None
        phys = value & 0x1FFFFFFF
        for lo, hi, name in self.ranges:
            if lo <= phys < hi:
                off = phys - lo
                return name if off == 0 else "%s+%#x" % (name, off)
        return None

    def touched(self, source):
        seen = {}
        for m in HEX.findall(source):
            v = int(m, 16)
            n = self.lookup(v)
            if n:
                seen["0x%08x" % v] = n
        return sorted(seen.items())


class Image:
    """A lifter output directory: the manifest, the sidecar and every lifted routine's source."""

    def __init__(self, outdir, applied=None):
        self.outdir = outdir
        with open(os.path.join(outdir, "manifest.json")) as f:
            self.manifest = json.load(f)
        side = os.path.join(outdir, "names.sidecar.json")
        self.sidecar = {}
        if os.path.exists(side):
            with open(side) as f:
                self.sidecar = {v["address"]: v for v in json.load(f).values()}
        self.routines = {}
        for e in self.manifest["routines"]:
            if e["status"] in ("lifted", "instruction-level") and "module" in e:
                with open(os.path.join(outdir, e["module"])) as f:
                    r = Routine(e, f.read())
                self.routines[r.addr] = r
        self.entries = {int(e["address"], 16): e for e in self.manifest["routines"]}
        self.applied = applied or {}
        self.callers = {}
        for r in self.routines.values():
            for c in r.callees():
                self.callers.setdefault(c, []).append(r.addr)

    @property
    def name(self):
        return self.manifest["image"]["name"]

    def current_name(self, addr):
        """The name a reader of the lifted code sees, or one a names file already gave it."""
        if addr in self.applied:
            return self.applied[addr]
        e = self.entries.get(addr)
        return e["rust_name"] if e else "0x%08x" % addr

    def describe(self, addr):
        n = self.current_name(addr)
        cand = self.sidecar.get("0x%08x" % addr)
        if cand and NEUTRAL.match(n):
            n += " (map candidate `%s`, confidence %s)" % (cand["candidate"], cand["confidence"])
        return "0x%08x %s" % (addr, n)

    def blind(self, addrs):
        """A copy in which ADDRS have lost their names: no map name, no reference name, no candidate, and neither name
        left in any routine's text. What a held-out evaluation shows the model."""
        img = copy.copy(self)
        gone = {}
        for a in addrs:
            e = self.entries.get(a)
            if e:
                gone[e["rust_name"]] = "fn_%08x" % a
                if e.get("chips_name"):
                    gone[e["chips_name"]] = "fn_%08x" % a
        pat = re.compile(r"\b(%s)\b" % "|".join(re.escape(n) for n in sorted(gone, key=len, reverse=True))) if gone else None
        img.sidecar = {}
        img.entries, img.routines, img.callers = {}, {}, self.callers
        for a, e in self.entries.items():
            e2 = dict(e)
            if a in addrs:
                e2.update(rust_name="fn_%08x" % a, chips_name=None, name_confidence=None)
            img.entries[a] = e2
        for a, r in self.routines.items():
            src = pat.sub(lambda m: gone[m.group(1)], r.source) if pat else r.source
            img.routines[a] = Routine(img.entries[a], src)
        return img

    def needs_name(self, r, threshold):
        e = r.entry
        return NEUTRAL.match(e["rust_name"]) is not None or (e.get("name_confidence") or 0) < threshold


def clusters(image, size=16, window=0x4000):
    """Groups of up to SIZE lifted routines that call one another within WINDOW bytes of the group's first routine; the
    PROM is linked in object order, so near neighbours that call each other tend to share a source file. Singletons are dropped."""
    near = {a: set() for a in image.routines}
    for a, r in image.routines.items():
        for c in r.callees():
            if c in near and c != a:
                near[a].add(c)
                near[c].add(a)
    seen, out = set(), []
    for seed in sorted(near):
        if seed in seen:
            continue
        seen.add(seed)
        group, queue = [seed], [seed]
        while queue and len(group) < size:
            for b in sorted(near[queue.pop(0)], key=lambda b: (abs(b - seed), b)):
                if b not in seen and abs(b - seed) <= window and len(group) < size:
                    seen.add(b)
                    group.append(b)
                    queue.append(b)
        if len(group) > 1:
            out.append(sorted(group))
    return out
