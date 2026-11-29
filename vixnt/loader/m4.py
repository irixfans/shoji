"""Milestone 4 helpers for boot-check: stop a guest at the kernel's first instruction and dump it, decode the loader block
and everything it points at, and diff two such dumps field by field. Written from the public structure layouts only."""
import json, os, re, struct, subprocess, sys, time

HERE = os.path.dirname(os.path.abspath(__file__))
RAM_BYTES = 0x2000000
KSEG0 = 0x80000000


def start_qemu(qemu, out, flash, disk, gdb_port=None, extra=()):
    """The visws540 model with one IDE disk (a qcow2 overlay), serials in files and QMP in `out`; returns the Popen."""
    cmd = [qemu, "-M", "visws540", "-nodefaults", "-display", "none", "-drive", f"if=pflash,format=raw,file={flash}",
           "-serial", f"file:{out}/com1.log", "-serial", f"file:{out}/com2.log",
           "-qmp", f"unix:{out}/qmp.sock,server=on,wait=off", "-d", "unimp,guest_errors", "-D", f"{out}/qemu.log",
           "-device", "usb-kbd,port=1", "-device", "usb-mouse,port=2",
           "-drive", f"file={disk},if=none,id=hd0,format=qcow2", "-device", "ide-hd,drive=hd0,bus=ide.0,unit=0"]
    if gdb_port:
        cmd += ["-gdb", f"tcp:127.0.0.1:{gdb_port}"]
    return subprocess.Popen(cmd + list(extra))


# sha256 of the raw pixels of a screendump crop (x, y, width, height, hash): the Welcome menu's "Start System" label (drawn only once the menu
# is up, not on the half-drawn screen nor on the Boot Selections countdown) and the Boot Selections dialog's title
MENU_CROP = (120, 396, 180, 34, "13075d10a1b1020e76f03ad4c35ea4cd37849fee973cdf77d0eb1a88c1efa254")
SELECT_CROP = (280, 265, 220, 30, "191fc2bcb95fc2ff3c504a100d74b549cd5483b41bfbd5c870d94eb69cec3ffc")


def screen(qmp, out):
    qmp.cmd("screendump", filename=f"{out}/keys.ppm", format="ppm")
    time.sleep(0.5)
    d = open(f"{out}/keys.ppm", "rb").read()
    m = re.match(rb"P6\s+(\d+)\s+(\d+)\s+255\s", d)
    return int(m[1]), d[m.end():]


def shows(qmp, out, crop):
    import hashlib
    w, px = screen(qmp, out)
    x, y, cw, ch, want = crop
    return hashlib.sha256(b"".join(px[((y + r) * w + x) * 3:((y + r) * w + x + cw) * 3] for r in range(ch))).hexdigest() == want


def diag_up(qmp, out):
    """The PROM's blue diagnostics box is drawn (a pixel inside it, in every report)."""
    w, px = screen(qmp, out)
    return px[(250 * w + 700) * 3:(250 * w + 700) * 3 + 3] == b"\x00\x00\xff"


def press_boot_keys(qmp, out):
    """Holds Esc until the Welcome menu is drawn: a short tap can let the PROM autoboot the loader before the menu shows."""
    ev = lambda k, down: qmp.cmd("input-send-event", events=[{"type": "key", "data": {"down": down, "key": {"type": "qcode", "data": k}}}])
    end = time.time() + 300
    while time.time() < end and not diag_up(qmp, out):
        time.sleep(1)
    while time.time() < end:
        ev("esc", True)
        hold = time.time() + 5
        while time.time() < hold and not shows(qmp, out, MENU_CROP):
            time.sleep(0.5)
        if shows(qmp, out, MENU_CROP):
            break
        ev("esc", False)
        time.sleep(0.5)
    ev("esc", False)
    time.sleep(1)
    qmp.key("1")
    hold = time.time() + 60
    while time.time() < hold and not shows(qmp, out, SELECT_CROP):
        time.sleep(0.5)
    qmp.key("ret")


def capture_at_kernel(qmp, out, kentry, port, timeout=600):
    """With the guest running, hold it at `kentry` (a gdb hardware breakpoint) and write regs.txt and ram.bin in `out`;
    True if the guest got there. The keys are the caller's: call press_boot_keys on the same QMP connection first or after."""
    env = dict(os.environ, OUT=out, PORT=str(port), KENTRY=hex(kentry))
    for f in ("armed", "hit", "done"):
        if os.path.exists(f"{out}/{f}"):
            os.unlink(f"{out}/{f}")
    g = subprocess.Popen(["gdb", "-nx", "-batch", "-x", f"{HERE}/m4kdump.py"], env=env, stdout=open(f"{out}/gdb.log", "w"), stderr=subprocess.STDOUT)
    end = time.time() + 60
    while time.time() < end and not os.path.exists(f"{out}/armed"):
        time.sleep(0.2)
    press_boot_keys(qmp, out)
    end = time.time() + timeout
    while time.time() < end and not os.path.exists(f"{out}/hit") and g.poll() is None:
        time.sleep(0.5)
    hit = os.path.exists(f"{out}/hit")
    if hit:
        open(f"{out}/regs.txt", "w").write(qmp.cmd("human-monitor-command", **{"command-line": "info registers"})["return"])
        qmp.cmd("pmemsave", val=0, size=RAM_BYTES, filename=f"{out}/ram.bin")
    open(f"{out}/done", "w").write("1")
    try:
        g.wait(10)
    except subprocess.TimeoutExpired:
        g.terminate()
    return hit


# --- decoding a dump ------------------------------------------------------------------------------------------------------
class Dump:
    """RAM (the first 32 MB) and the registers at the kernel's first instruction; reads go through the KSEG0 alias."""

    def __init__(self, ram, regs_text):
        self.ram = ram
        self.regs = parse_regs(regs_text)

    def pa(self, va):
        if va < KSEG0 or va - KSEG0 >= len(self.ram):
            raise ValueError(f"{va:#x} is outside the KSEG0 window of the dump")
        return va - KSEG0

    def bytes(self, va, n):
        o = self.pa(va)
        return self.ram[o:o + n]

    def u32(self, va):
        return struct.unpack_from("<I", self.ram, self.pa(va))[0]

    def u16(self, va):
        return struct.unpack_from("<H", self.ram, self.pa(va))[0]

    def phys32(self, pa):
        return struct.unpack_from("<I", self.ram, pa)[0]

    def cstr(self, va, limit=256):
        if not va:
            return None
        b = self.bytes(va, limit)
        return b[:b.index(0) if 0 in b else limit].decode("latin-1")

    def ustr(self, va):
        """A UNICODE_STRING at `va`: its text and its length and buffer, so the diff can compare the structure."""
        n, mx, buf = struct.unpack("<HHI", self.bytes(va, 8))
        return self.bytes(buf, n).decode("utf-16-le") if buf and n else "", n, mx


def parse_regs(text):
    r = {}
    for k, v in re.findall(r"\b([A-Z0-9]+)\s*=\s*([0-9a-f]+)", text):
        r.setdefault(k, int(v, 16))
    for name in ("CS", "SS", "DS", "ES", "FS", "GS", "TR"):
        m = re.search(rf"^{name}\s*=\s*([0-9a-f]{{4}})", text, re.M)
        if m:
            r[name + "_sel"] = int(m[1], 16)
    for name in ("GDT", "IDT", "TR", "CS", "SS", "DS", "ES", "FS", "GS"):
        m = re.search(rf"^{name}\s*=\s*(?:[0-9a-f]{{4}} )?\s*([0-9a-f]+) ([0-9a-f]+)", text, re.M)
        if m:
            r[name + "_base"], r[name + "_lim"] = int(m[1], 16), int(m[2], 16)
    return r


def walk_list(d, head):
    """The entries of a LIST_ENTRY chain, as addresses; stops at a cycle or after 4096 entries."""
    out, p = [], d.u32(head)
    while p != head and len(out) < 4096:
        out.append(p)
        p = d.u32(p)
    return out


LB = [(0x00, "LoadOrderListHead.Flink"), (0x04, "LoadOrderListHead.Blink"), (0x08, "MemoryDescriptorListHead.Flink"),
      (0x0c, "MemoryDescriptorListHead.Blink"), (0x10, "BootDriverListHead.Flink"), (0x14, "BootDriverListHead.Blink"),
      (0x18, "KernelStack"), (0x1c, "Prcb"), (0x20, "Process"), (0x24, "Thread"), (0x28, "RegistryLength"), (0x2c, "RegistryBase"),
      (0x30, "ConfigurationRoot"), (0x34, "ArcBootDeviceName"), (0x38, "ArcHalDeviceName"), (0x3c, "NtBootPathName"),
      (0x40, "NtHalPathName"), (0x44, "LoadOptions"), (0x48, "NlsData"), (0x4c, "ArcDiskInformation"), (0x50, "OemFontFile"),
      (0x54, "SetupLoaderBlock"), (0x58, "Extension"), (0x5c, "x86.CommonDataArea"), (0x60, "x86.MachineType"), (0x64, "x86.VirtualBias")]


def decode(d):
    """Everything the loader block reaches, as plain data."""
    r = d.regs
    esp = r["ESP"]
    out = {"regs": {k: r.get(k) for k in ("EIP", "EFL", "CR0", "CR3", "CR4", "EBX", "ESP", "GDT_base", "GDT_lim", "IDT_base", "IDT_lim", "TR_base", "TR_lim")}}
    out["regs"].update({k: r.get(k) for k in r if k.endswith("_sel")})
    lb = d.phys32(esp + 4)
    out["lb_addr"], out["stack"] = lb, [d.phys32(esp), lb]
    out["lb"] = {name: d.u32(lb + off) for off, name in LB}
    out["strings"] = {n: d.cstr(out["lb"][n]) for n in ("ArcBootDeviceName", "ArcHalDeviceName", "NtBootPathName", "NtHalPathName", "LoadOptions")}
    ext = out["lb"]["Extension"]
    size = d.u32(ext)
    out["ext"] = [d.u32(ext + 4 * i) for i in range(size // 4)]
    out["mdl"] = [tuple(struct.unpack("<III", d.bytes(p + 8, 12))) for p in walk_list(d, lb + 8)]
    load = []
    for p in walk_list(d, lb):
        full, base = d.ustr(p + 0x24), d.ustr(p + 0x2c)
        load.append(dict(at=p, base_addr=d.u32(p + 0x18), entry=d.u32(p + 0x1c), size=d.u32(p + 0x20), full=full[0], name=base[0],
                         full_len=full[1], name_len=base[1], flags=d.u32(p + 0x34), count=d.u16(p + 0x38), tls=d.u16(p + 0x3a),
                         section=d.u32(p + 0x3c), checksum=d.u32(p + 0x40), stamp=d.u32(p + 0x44)))
    out["load"] = load
    by_entry = {m["at"]: i for i, m in enumerate(load)}
    drivers = []
    for p in walk_list(d, lb + 0x10):
        drivers.append(dict(file=d.ustr(p + 8)[0], file_len=d.ustr(p + 8)[1], reg=d.ustr(p + 0x10)[0], ldr=by_entry.get(d.u32(p + 0x18)),
                            group=d.ustr(p + 0x1c)[0], name=d.ustr(p + 0x24)[0], tag=d.u32(p + 0x2c), errctl=d.u32(p + 0x30)))
    out["drivers"] = drivers
    # the configuration tree, depth first
    nodes = []

    def tree(n, parent):
        while n:
            comp = struct.unpack("<IIIHHIIIII", d.bytes(n + 0x0c, 0x24))
            cls, typ, flags, ver, rev, key, aff, cfglen, idlen = comp[:9]
            idp, cfgp = d.u32(n + 0x2c), d.u32(n + 0x30)
            me = len(nodes)
            nodes.append(dict(at=n, parent=parent, cls=cls, type=typ, flags=flags, ver=ver, rev=rev, key=key, aff=aff, cfglen=cfglen,
                              idlen=idlen, id=d.cstr(idp) if idp else None, cfg=d.bytes(cfgp, cfglen).hex() if cfgp and cfglen else None,
                              cfgp=cfgp, idp=idp, links=(d.u32(n), d.u32(n + 4), d.u32(n + 8))))
            tree(d.u32(n + 4), me)
            n = d.u32(n + 8)
    tree(out["lb"]["ConfigurationRoot"], None)
    out["tree"] = nodes
    disks = []
    head = out["lb"]["ArcDiskInformation"]
    for p in walk_list(d, head):
        flags = d.bytes(p + 0x14, 4)
        disks.append(dict(sig=d.u32(p + 8), name=d.cstr(d.u32(p + 0xc)), checksum=d.u32(p + 0x10), valid=flags[0], flags=flags.hex()))
    out["disks"] = disks
    nls = out["lb"]["NlsData"]
    out["nls"] = [d.u32(nls + 4 * i) for i in range(3)]
    gdt = d.bytes(r["GDT_base"], r["GDT_lim"] + 1)
    out["gdt"] = [gdt[i:i + 8].hex() for i in range(0, len(gdt), 8)]
    out["idt_crc"] = zlib_crc(d.bytes(r["IDT_base"], r["IDT_lim"] + 1))
    out["pd"] = list(struct.unpack("<1024I", d.ram[r["CR3"] & ~0xfff:(r["CR3"] & ~0xfff) + 4096]))
    return out


def zlib_crc(b):
    import zlib
    return f"{zlib.crc32(b):08x}"


# --- the field-by-field diff ----------------------------------------------------------------------------------------------
class Rows:
    """Diff rows (area, field, ours, SGI's, verdict, rule). A verdict is `equal`, `expected` (a difference the rule names) or
    `DIFFERENT` (a bug in the loader, or a reason to write down)."""

    def __init__(self):
        self.rows = []

    def add(self, area, field, ours, sgi, verdict, rule=""):
        self.rows.append((area, field, ours, sgi, verdict, rule))

    def eq(self, area, field, ours, sgi):
        self.add(area, field, ours, sgi, "equal" if ours == sgi else "DIFFERENT")

    def exp(self, area, field, ours, sgi, rule):
        self.add(area, field, ours, sgi, "equal" if ours == sgi else "expected", rule if ours != sgi else "")

    def chk(self, area, field, ok_ours, ok_sgi, what):
        """Both dumps must satisfy `what`; its truth for each is shown."""
        self.add(area, field, ok_ours, ok_sgi, "equal" if ok_ours and ok_sgi else "DIFFERENT", what)

    def counts(self):
        c = {"equal": 0, "expected": 0, "DIFFERENT": 0}
        for r in self.rows:
            c[r[4]] += 1
        return c

    def render(self):
        def short(v):
            t = hex(v) if isinstance(v, int) and not isinstance(v, bool) else str(v)
            return t if len(t) <= 56 else t[:53] + "..."
        lines = [f"{'area':<9} {'field':<36} {'ours':<28} {'SGI':<28} {'verdict':<10} rule"]
        for a, f, o, s, v, r in self.rows:
            lines.append(f"{a:<9} {f:<36} {short(o):<28} {short(s):<28} {v:<10} {r}")
        c = self.counts()
        lines.append(f"\n{len(self.rows)} fields: {c['equal']} equal, {c['expected']} expected-difference, {c['DIFFERENT']} DIFFERENT")
        return "\n".join(lines)


def grow_hive(h, size):
    """The hive `h` with empty bins appended until it is at least `size` bytes (the base block's length and checksum updated): the
    same registry, bigger than the free run below the kernel, as a stock XP hive is."""
    h = bytearray(h)
    while len(h) < size:
        n = 0x10000
        h += b"hbin" + struct.pack("<II", len(h) - 0x1000, n) + bytes(20) + struct.pack("<I", n - 0x20) + bytes(n - 0x24)
    struct.pack_into("<I", h, 0x28, len(h) - 0x1000)
    c = 0
    for i in range(127):
        c ^= struct.unpack_from("<I", h, 4 * i)[0]
    struct.pack_into("<I", h, 0x1fc, c)
    return bytes(h)


def type_of(mdl, page):
    for t, b, n in mdl:
        if b <= page < b + n:
            return t
    return None


def pte_of(d, pd, va):
    pde = pd[va >> 22]
    if not pde & 1:
        return None
    return struct.unpack_from("<I", d.ram, (pde & ~0xfff) + 4 * ((va >> 12) & 0x3ff))[0]


def hive_cells(h):
    """(offset, size) of each allocated key node in a hive file image."""
    o = 0x1000
    while o < len(h):
        end = o + struct.unpack_from("<I", h, o + 8)[0]
        p = o + 0x20
        while p < end:
            c = struct.unpack_from("<i", h, p)[0]
            if c < 0 and h[p + 4:p + 6] == b"nk":
                yield p + 4
            p += abs(c)
        o = end


def clear_volatile(h):
    """The hive as the shipped loader leaves it: every key node's volatile subkey count zeroed and its list set to nil."""
    h = bytearray(h)
    for at in hive_cells(h):
        h[at + 0x18:at + 0x1c] = bytes(4)
        h[at + 0x20:at + 0x24] = b"\xff" * 4
    return h


def hive_diffs(got, fixed):
    """Offsets where `got` differs from `fixed`, leaving out each key node's scratch field (WorkVar, at +0x44)."""
    skip = {at + k for at in hive_cells(fixed) for k in range(0x44, 0x48)}
    # the spare word at +0x1c of a bin header: SGI's loader sets a flag in it (+0x1e) in the empty bins `grow_hive` appends
    skip |= {b + k for b in range(0x1000, len(fixed), 0x1000) if fixed[b:b + 4] == b"hbin" for k in range(0x1c, 0x20)}
    return [i for i in range(len(fixed)) if got[i] != fixed[i] and i not in skip]


def font_resource(f):
    """(offset, length) of the first RT_FONT resource of a 16-bit NE `.fon` file."""
    ne = struct.unpack_from("<I", f, 0x3c)[0]
    rt = ne + struct.unpack_from("<H", f, ne + 0x24)[0]
    shift, o = struct.unpack_from("<H", f, rt)[0], rt + 2
    while True:
        t, n = struct.unpack_from("<HH", f, o)
        if t == 0:
            return None
        if t == 0x8008:
            off, ln = struct.unpack_from("<HH", f, o + 8)
            return off << shift, ln << shift
        o += 8 + 12 * n


# the descriptor types the loader makes memory of; everything else passes through from the PROM
LOADER_TYPES = {2, 4, 7, 8, 9, 10, 11, 17, 19, 21}


def module_files(dump, o, win, fat, root=1, sys=2):
    """The disk file of each load-order module: kernel and boot-driver files under the Windows directory, the HAL on the system
    partition (its entry holds the path), the rest at the path their entry holds."""
    out = []
    by_ldr = {x["ldr"]: x for x in o["drivers"] if x["ldr"] is not None}
    for i, m in enumerate(o["load"]):
        if i in by_ldr:
            data = fat(root, f"{win}\\" + by_ldr[i]["file"].rstrip("\0"))
        elif m["name"].lower() == "hal.dll":
            data = fat(sys, m["full"])
        else:
            data = fat(root, m["full"])
        out.append(data)
    return out


def compare(ours, sgi, do, ds, files, hive_bytes, nls_files, font_file, win="\\WINNT"):
    """Diff two decoded dumps. `do`, `ds` are the Dump objects (ours, SGI's); `files` is {"ours": [bytes per module], "sgi": [...]}."""
    import hostpe
    R = Rows()
    o, s = ours, sgi
    # --- registers and tables
    for k in ("CR0", "CR3", "CR4", "GDT_base", "GDT_lim", "IDT_base", "IDT_lim", "TR_sel", "CS_sel", "SS_sel", "DS_sel", "ES_sel", "FS_sel", "GS_sel"):
        R.eq("regs", k, o["regs"].get(k), s["regs"].get(k))
    R.chk("regs", "EFLAGS: IF and DF clear", not o["regs"]["EFL"] & 0x600, not s["regs"]["EFL"] & 0x600, "interrupts off, direction flag clear")
    R.exp("regs", "ESP", o["regs"]["ESP"], s["regs"]["ESP"], "stack depth differs; both inside the PROM's firmware-temporary descriptor (checked next)")
    R.chk("regs", "ESP in type-5 memory", type_of(o["mdl"], o["regs"]["ESP"] >> 12) == 5, type_of(s["mdl"], s["regs"]["ESP"] >> 12) == 5, "the kernel starts on the PROM's stack")
    R.chk("regs", "[esp]: return address in the loader", 0x300000 <= o["stack"][0] < 0x400000, 0x300000 <= s["stack"][0] < 0x400000, "a call from the loader's image (0x300000 up)")
    heap = lambda x, a: any(t == 7 and (b << 12) <= (a & 0x7fffffff) < (b + n) << 12 for t, b, n in x["mdl"])
    R.chk("regs", "[esp+4]: block in loader heap", heap(o, o["lb_addr"]), heap(s, s["lb_addr"]), "one argument, a KSEG0 address in type-7 memory")
    R.exp("regs", "EBX", o["regs"]["EBX"], s["regs"]["EBX"], "leftover, not an interface")
    gdt_bad = [i for i in range(len(o["gdt"])) if o["gdt"][i] != s["gdt"][i] and i != 5]
    R.add("gdt", "entries other than 0x28", len(gdt_bad), 0, "equal" if not gdt_bad else "DIFFERENT", "" if not gdt_bad else f"slots {gdt_bad}")
    def tss(x):
        g = bytes.fromhex(x["gdt"][5])
        return g[2] | g[3] << 8 | g[4] << 16 | g[7] << 24, g[:2] + g[5:7]
    R.exp("gdt", "0x28 base", tss(o)[0], tss(s)[0], "KSEG0 address of the three task-state pages (placement)")
    R.eq("gdt", "0x28 limit and access", tss(o)[1].hex(), tss(s)[1].hex())
    page = lambda x: (tss(x)[0] & 0x7fffffff) >> 12
    R.chk("gdt", "0x28 base is the 3 type-20 pages", any(t == 20 and b == page(o) and n == 3 for t, b, n in o["mdl"]), any(t == 20 and b == page(s) and n == 3 for t, b, n in s["mdl"]), "task-state pages are a 3-page type-20 descriptor")
    R.eq("gdt", "0x30 (PCR)", o["gdt"][6], s["gdt"][6])
    R.eq("idt", "bytes (CRC-32)", o["idt_crc"], s["idt_crc"])
    # --- loader block
    for off, name in LB:
        a, b = o["lb"][name], s["lb"][name]
        if name.endswith((".Flink", ".Blink")) or name in ("ConfigurationRoot", "NlsData", "ArcDiskInformation", "OemFontFile", "Extension", "RegistryBase"):
            R.exp("block", f"+{off:#04x} {name}", a, b, "address in the loader heap or memory it took (placement); content compared below")
        elif name in o["strings"]:
            R.eq("block", f"+{off:#04x} {name}", o["strings"][name], s["strings"][name])
        else:
            R.eq("block", f"+{off:#04x} {name}", a, b)
    R.eq("ext", "dwords", o["ext"], s["ext"])
    # --- memory list
    R.eq("mdl", "total pages", sum(n for _, _, n in o["mdl"]), sum(n for _, _, n in s["mdl"]))
    tile = lambda x: all(x["mdl"][i][1] + x["mdl"][i][2] == x["mdl"][i + 1][1] for i in range(len(x["mdl"]) - 1)) and x["mdl"][0][1] == 0
    R.chk("mdl", "descriptors tile memory without gaps", tile(o), tile(s), "sorted, contiguous from page 0")
    pas = lambda x: sorted(d for d in x["mdl"] if d[0] in (1, 5, 6, 22) or (d[0] == 20 and d[1] == 0xd00))
    R.eq("mdl", "PROM descriptors passed through", pas(o), pas(s))
    types = sorted({t for t, _, _ in o["mdl"]} | {t for t, _, _ in s["mdl"]})
    why = {2: "free memory: what is left after the loader's own allocations (its image, heap size)", 4: "our loader image is smaller than SGI's",
           7: "heap size is the loader's choice"}
    for t in types:
        a = sum(n for tt, _, n in o["mdl"] if tt == t)
        b = sum(n for tt, _, n in s["mdl"] if tt == t)
        if t in why:
            R.exp("mdl", f"type {t} pages", a, b, why[t])
        else:
            R.eq("mdl", f"type {t} pages", a, b)
    # --- load order
    R.eq("load", "module count", len(o["load"]), len(s["load"]))
    for i, (a, b) in enumerate(zip(o["load"], s["load"])):
        keys = ("name", "full", "size", "flags", "count", "checksum", "tls", "section", "stamp", "full_len", "name_len")
        diffs = {k: (a[k], b[k]) for k in keys if a[k] != b[k]}
        ea, eb = a["entry"] - a["base_addr"], b["entry"] - b["base_addr"]
        if ea != eb:
            diffs["entry offset"] = (ea, eb)
        R.add("load", f"{i:2d} {a['name']}", f"size {a['size']:#x} cnt {a['count']} fl {a['flags']:#x}", f"size {b['size']:#x} cnt {b['count']} fl {b['flags']:#x}",
              "DIFFERENT" if diffs else "equal", f"{diffs}" if diffs else "name, path, size, flags, count, checksum, entry offset")
        if i == 0:
            # the kernel must start at its link base: XP does not survive a relocated kernel, so this is not placement
            kbase = 0x80000000 | hostpe.Pe(files["ours"][0]).base
            R.chk("load", f"{i:2d} {a['name']} base is its link base", a["base_addr"] == kbase, b["base_addr"] == kbase, f"{kbase:#x}, as the PE header says")
        else:
            R.exp("load", f"{i:2d} {a['name']} base", a["base_addr"], b["base_addr"], "placement")
    # --- boot drivers
    import hosthive
    want = [(n, p, g, t, e) for n, p, g, t, e, _ in hosthive.boot_drivers(hosthive.Hive(hive_bytes))]
    mine = lambda x: [(d["name"], d["file"].rstrip("\0"), d["group"], d["tag"], d["errctl"]) for d in x["drivers"]]
    R.chk("drivers", "list equals the host's reading of the hive", mine(o) == want, mine(s) == want, "services with Start 0 and the boot file system, by group order, tag position and hive order (host: hosthive.py)")
    R.eq("drivers", "count", len(o["drivers"]), len(s["drivers"]))
    for i, (a, b) in enumerate(zip(o["drivers"], s["drivers"])):
        R.add("drivers", f"{i:2d} {a['name']}", f"{a['file']!r} {a['group']!r} tag {a['tag']:#x}", f"{b['file']!r} {b['group']!r} tag {b['tag']:#x}",
              "equal" if a == b else "DIFFERENT", "file path and length, registry path, group, name, tag, error control, module" if a == b else str({k: (a[k], b[k]) for k in a if a[k] != b[k]}))
    # --- configuration tree
    R.eq("tree", "node count", len(o["tree"]), len(s["tree"]))
    for i, (a, b) in enumerate(zip(o["tree"], s["tree"])):
        keys = ("parent", "cls", "type", "flags", "ver", "rev", "key", "aff", "cfglen", "idlen", "id", "cfg")
        diffs = {k: (a[k], b[k]) for k in keys if a[k] != b[k]}
        if (a["cfgp"] == 0) != (b["cfgp"] == 0) or (a["idp"] == 0) != (b["idp"] == 0):
            diffs["null pointers"] = ((a["cfgp"], a["idp"]), (b["cfgp"], b["idp"]))
        R.add("tree", f"{i:2d} {a['id']}", f"c{a['cls']} t{a['type']} k{a['key']} data {a['cfglen']}", f"c{b['cls']} t{b['type']} k{b['key']} data {b['cfglen']}",
              "DIFFERENT" if diffs else "equal", str(diffs) if diffs else "every record field, the identifier, the configuration data bytes, the parent")
    # --- disk list
    R.eq("disks", "list", o["disks"], s["disks"])
    # --- data the loader reads from the disk: compared with the files themselves
    def has(x, d, base, n, data):
        return d.bytes(base, n) == data[:n]
    fixed = clear_volatile(hive_bytes)
    hv = lambda x, d: x["lb"]["RegistryLength"] == len(fixed) and not hive_diffs(d.bytes(x["lb"]["RegistryBase"], len(fixed)), fixed)
    R.chk("data", "SYSTEM hive equals the file, volatile subkeys cleared", hv(o, do), hv(s, ds),
          "RegistryBase holds the whole file and RegistryLength its size; each key node's volatile count and list are cleared; the scratch field at node +0x44 is not compared")
    for k, name in enumerate(("ANSI", "OEM", "case")):
        R.chk("data", f"NLS {name} table equals the file", has(o, do, o["nls"][k], len(nls_files[k]), nls_files[k]), has(s, ds, s["nls"][k], len(nls_files[k]), nls_files[k]), "the file's bytes at the table's address")
    fo, fl = font_resource(font_file)
    R.chk("data", "OEM font equals the file's font resource", has(o, do, o["lb"]["OemFontFile"], fl, font_file[fo:]), has(s, ds, s["lb"]["OemFontFile"], fl, font_file[fo:]), "OemFontFile points at the RT_FONT resource")
    # --- mapped images against the host's own mapping at the same bases
    for who, x, d in (("ours", o, do), ("sgi", s, ds)):
        mods = {}
        pes = []
        for m, data in zip(x["load"], files[who]):
            pe = hostpe.Pe(data) if data else None
            pes.append(pe)
            if pe:
                mods[m["name"].lower()] = (pe, m["base_addr"])
        bad = []
        for m, pe in zip(x["load"], pes):
            if pe is None:
                bad.append(m["name"] + " (no file)")
                continue
            def snap(dll, sym, me=m["name"].lower()):
                t = mods.get(dll.lower())
                return None if t is None or dll.lower() == me else hostpe.lookup(t[0], sym, mods)
            want = pe.map(m["base_addr"], snap)
            got = d.bytes(m["base_addr"], pe.image_size)
            if bytes(want) != got:
                first = next(i for i in range(len(want)) if want[i] != got[i])
                bad.append(f"{m['name']} (first byte at {first:#x})")
        x["_image_bad"] = bad
    R.chk("images", f"all {len(o['load'])} images equal the host's mapping", not o["_image_bad"], not s["_image_bad"], "headers, sections, relocations at the module's own base, imports snapped (host: hostpe.py)")
    for who in ("ours", "sgi"):
        for b in (o if who == "ours" else s)["_image_bad"]:
            R.add("images", f"{who}: {b}", "", "", "DIFFERENT", "")
    # --- paging
    pdd = [i for i in range(1024) if (o["pd"][i] & ~0x60) != (s["pd"][i] & ~0x60)]
    R.add("paging", "page directory entries (accessed/dirty ignored)", len(pdd), 0, "equal" if not pdd else "DIFFERENT", f"entries {pdd}" if pdd else "")
    for name, va in (("PCR 0xffdff000", 0xffdff000), ("shared 0xffdf0000", 0xffdf0000)):
        a, b = pte_of(do, o["pd"], va), pte_of(ds, s["pd"], va)
        R.chk("paging", f"PTE {name}: present, writable, type 17", bool(a and a & 3 == 3 and type_of(o["mdl"], a >> 12) == 17), bool(b and b & 3 == 3 and type_of(s["mdl"], b >> 12) == 17), "maps a page of the type-17 descriptor")
        R.exp("paging", f"PTE {name} frame", (a or 0) >> 12, (b or 0) >> 12, "placement")
    def table_rest(x, d):
        pt = (x["pd"][1023] & ~0xfff)
        ents = struct.unpack_from("<1024I", d.ram, pt)
        return [i for i, v in enumerate(ents) if v and i not in (0x1f0, 0x1ff)]
    R.chk("paging", "table behind PDE 0x3ff: nothing else mapped", not table_rest(o, do), not table_rest(s, ds), "only the PCR and shared-data pages")
    def rule(x, d):
        bad = 0
        for t, b, n in x["mdl"]:
            for p in range(b, min(b + n, 0x2000)):
                e = pte_of(d, x["pd"], 0x80000000 + p * 4096)
                want_unmapped = t in (2, 4, 8) or (t == 5 and p < 0x1000) or p == 0
                if (e is None or not e & 1) != want_unmapped and not (p == 0 and t == 6):
                    bad += 1
        return bad
    R.chk("paging", "KSEG0 aliases: free, loader image, stack and low temporary memory unmapped, the rest mapped", rule(o, do) == 0, rule(s, ds) == 0, "pages of types 2, 4, 8 and 5 below 16 MB have no alias; every other page keeps its alias")
    return R


# --- driving the two boots ------------------------------------------------------------------------------------------------
def desktop_fraction(ppm_path):
    """Shares of the screen in Windows 2000's default desktop colour (58, 110, 165), in the stop-screen blue (0, 0, 128), and of the
    bottom 25 rows in the taskbar grey (212, 208, 200)."""
    d = open(ppm_path, "rb").read()
    m = re.match(rb"P6\s+(\d+)\s+(\d+)\s+255\s", d)
    w, h = int(m[1]), int(m[2])
    px = d[m.end():]
    pixels = [px[i:i + 3] for i in range(0, len(px), 3 * 7)]
    bar = [px[(y * w + x) * 3:(y * w + x) * 3 + 3] for y in range(h - 25, h) for x in range(0, w, 3)]
    return pixels.count(bytes((58, 110, 165))) / len(pixels), pixels.count(bytes((0, 0, 128))) / len(pixels), bar.count(bytes((212, 208, 200))) / len(bar)


def boot_to(qmp, out, secs, want_desktop=True):
    """Press the boot keys and take a screendump every 10 s until the desktop is up, or `secs`.
    Returns (reached, last screendump path, desktop share, blue share). The desktop counts when its colour fills a third of the
    screen and the taskbar is drawn."""
    press_boot_keys(qmp, out)
    end, n, desk, blue, bar = time.time() + secs, 0, 0.0, 0.0, 0.0
    shot = None
    while time.time() < end:
        time.sleep(10)
        n += 1
        shot = f"{out}/boot{n:02d}.ppm"
        qmp.cmd("screendump", filename=shot, format="ppm")
        time.sleep(1)
        if not os.path.exists(shot):
            continue
        desk, blue, bar = desktop_fraction(shot)
        if desk > 0.3 and bar > 0.6:
            time.sleep(20)  # let the start-up dialog and the taskbar finish drawing
            qmp.cmd("screendump", filename=f"{out}/desktop.ppm", format="ppm")
            time.sleep(1)
            return True, f"{out}/desktop.ppm", desk, blue
        if not want_desktop and blue > 0.3:
            return False, shot, desk, blue
    return False, shot, desk, blue
