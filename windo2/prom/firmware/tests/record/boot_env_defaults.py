"""Record SGI's boot-variable check (check_boot_variables, 0x810172d8) under Unicorn on scripted trees, environment and
volume headers, and write boot_env_defaults_stock.txt for the Rust host test.

    tools/toolchain/ctr WORK python3 /src/windo2/prom/firmware/tests/record/boot_env_defaults.py \
        WORK/fw418.flat WORK/boot_env_defaults_stock.txt

fw418.flat is the 4.18 firmware segment at its run-time addresses, load 0x81000000 (the chunks at their load-map
offsets; 0x5ffe0 bytes). The check runs as SGI wrote it, with the tree walk and the string copy. The environment
lookup, the device path builder, open, ioctl, close, the variable setter, printf and sprintf are stand-ins that log the
way boot_env_defaults/sim.rs does and write the scripted answers.
"""
import os
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import unicorn.mips_const as mc  # noqa: E402
from unicorn import UC_HOOK_CODE  # noqa: E402
from uc import Fw, se  # noqa: E402

FLAT, OUT = sys.argv[1], sys.argv[2]
CHECK = 0x810172D8
ROOT_GLOBAL = 0x81060A70
FN = dict(getenv=0x81040850, hinv=0x810456E4, open=0x8100E900, ioctl=0x81016EBC, close=0x8100F0B8,
          strtab=0x8103AA94, printf=0x810442DC, sprintf=0x81044634)
NODES, NODE_BYTES = 0x81A40000, 0x40
PATH_BUF, VALUES = 0x81A50000, 0x81A51000
FD = 0x2
MAGIC = 0x0BE5A941
NAMES = [b"SystemPartition", b"OSLoadPartition", b"OSLoader", b"OSLoadFilename"]
CLASS_CONTROLLER, CLASS_ADAPTER, CLASS_PERIPHERAL = 5, 3, 4
RDISK, SCSI = 27, 12


def hexs(b):
    return bytes(b).hex()


def render(fmt, arg, first):
    """The text of a format with `%d` and `%s`; arg(slot) reads an o32 argument slot."""
    out, slot, i = b"", first, 0
    while fmt[i]:
        if fmt[i] != 0x25:
            out += bytes([fmt[i]])
            i += 1
            continue
        i += 1
        v = arg(slot)
        slot += 1
        if fmt[i] == ord("d"):
            out += str(v - (1 << 32) if v & 0x80000000 else v).encode()
        elif fmt[i] == ord("s"):
            out += render.mem(v)
        else:
            raise SystemExit("format %r" % fmt)
        i += 1
    return out


def header(magic=MAGIC, bootfile=b"unix", parts=(), rootpt=0):
    """A 512-byte volume header: magic, a signed halfword at offset 4, the name at offset 8, and the 16-entry
    partition table at 0x138."""
    h = bytearray(512)
    struct.pack_into(">I", h, 0, magic)
    struct.pack_into(">h", h, 4, rootpt)
    h[8:8 + len(bootfile)] = bootfile
    for i, (blocks, first, kind) in enumerate(parts):
        struct.pack_into(">III", h, 0x138 + 12 * i, blocks, first, kind)
    return bytes(h)


class Tree:
    """Nodes in creation order; the first is the root. Each node is (name, class, type, parent name)."""

    def __init__(self):
        self.nodes = []

    def add(self, name, cls, typ, parent=None):
        self.nodes.append(dict(name=name, cls=cls, typ=typ, parent=parent))
        return name

    def addr(self, name):
        return NODES + NODE_BYTES * [n["name"] for n in self.nodes].index(name)

    def lines(self):
        out = []
        for n in self.nodes:
            kids = [k["name"] for k in self.nodes if k["parent"] == n["name"]]
            sibs = [k["name"] for k in self.nodes if k["parent"] == n["parent"]]
            peer = sibs[sibs.index(n["name"]) + 1] if n["name"] != sibs[-1] else None
            out.append((self.addr(n["name"]), n["cls"], n["typ"], self.addr(n["parent"]) if n["parent"] else 0,
                        self.addr(peer) if peer else 0, self.addr(kids[0]) if kids else 0))
        return out


class Run:
    """One scenario: the firmware image with the stand-ins in place, and the environment they script."""

    def __init__(self, sc):
        self.fw = Fw(0x81000000, open(FLAT, "rb").read())
        self.mu = self.fw.mu
        self.sc = sc
        self.log = []
        self.env = {}
        self.heap = VALUES
        render.mem = self.cstr
        for name, addr in FN.items():
            self.fw.w32(addr, 0x03E00008)  # jr ra
            self.fw.w32(addr + 4, 0)
            self.mu.hook_add(UC_HOOK_CODE, getattr(self, "h_" + name), begin=se(addr), end=se(addr))
        self.fw.w32(ROOT_GLOBAL, sc["root"])
        for addr, cls, typ, par, peer, child in sc["nodes"]:
            for off, v in ((0, cls), (4, typ), (0x24, par), (0x28, peer), (0x2C, child)):
                self.fw.w32(addr + off, v)
        self.fw.wb(PATH_BUF, bytes(0))
        self.env.update(sc["env"])

    def rd(self, a, n):
        return bytes(self.mu.mem_read(a & 0x1FFFFFFF, n))

    def rw(self, a):
        return int.from_bytes(self.rd(a, 4), "big")

    def cstr(self, a):
        out = b""
        while self.rd(a + len(out), 1) != b"\0":
            out += self.rd(a + len(out), 1)
        return out

    def reg(self, n):
        return self.mu.reg_read(getattr(mc, "UC_MIPS_REG_%d" % n)) & 0xFFFFFFFF

    def ret(self, v):
        self.mu.reg_write(mc.UC_MIPS_REG_2, se(v & 0xFFFFFFFF))

    def arg(self, slot):
        return self.reg(4 + slot) if slot < 4 else self.rw(self.reg(29) + 4 * slot)

    def store(self, text):
        at = self.heap
        self.fw.wb(at, text + b"\0")
        self.heap += (len(text) + 0x10) & ~0xF
        return at

    # stand-ins
    def h_getenv(self, uc, addr, size, user):
        name = self.cstr(self.reg(4))
        if name in self.env:
            self.log.append("getenv %s set" % name.decode())
            self.ret(self.store(self.env[name]))
        else:
            self.log.append("getenv %s unset" % name.decode())
            self.ret(0)

    def h_hinv(self, uc, addr, size, user):
        node = self.reg(4)
        self.fw.wb(PATH_BUF, self.sc["paths"][node] + b"\0")
        self.log.append("hinv 0x%x" % node)
        self.ret(PATH_BUF)

    def h_open(self, uc, addr, size, user):
        path, mode, out = self.cstr(self.reg(4)), self.reg(5), self.reg(6)
        ret = self.sc["open"]
        self.log.append("open %s 0x%x -> 0x%x" % (path.decode(), mode, ret))
        if ret == 0:
            self.fw.w32(out, FD)
        self.ret(ret)

    def h_ioctl(self, uc, addr, size, user):
        fd, req, arg = self.reg(4), self.reg(5), self.reg(6)
        ret, data = self.sc["ioctl"]
        self.log.append("ioctl 0x%x 0x%x -> 0x%x" % (fd, req, ret))
        if ret == 0:
            self.fw.wb(arg, data)
        self.ret(ret)

    def h_close(self, uc, addr, size, user):
        fd = self.reg(4)
        self.log.append("close 0x%x -> 0x0" % fd)
        self.ret(0)

    def h_strtab(self, uc, addr, size, user):
        name, value = self.cstr(self.reg(4)), self.cstr(self.reg(5))
        self.log.append("set %s %s" % (name.decode(), value.decode()))
        self.env[name] = value
        self.ret(0)

    def h_printf(self, uc, addr, size, user):
        self.log.append("printf " + hexs(render(self.cstr(self.reg(4)) + b"\0", self.arg, 1)))
        self.ret(0)

    def h_sprintf(self, uc, addr, size, user):
        dst = self.reg(4)
        out = render(self.cstr(self.reg(5)) + b"\0", self.arg, 2)
        self.fw.wb(dst, out + b"\0")
        self.log.append("sprintf " + hexs(out))
        self.ret(len(out))

    def check(self):
        self.log = []
        self.fw.call(CHECK, [])
        return self.log

    def state(self):
        return ["ST %s %s" % (n.decode(), self.env[n].decode() if n in self.env else "unset") for n in NAMES]


scenarios = []


def scen(name, tree=None, root=None, paths=None, env=(), open_ret=0, ioctl=(0, b""), nodes=None):
    nodes = nodes if nodes is not None else (tree.lines() if tree else [])
    root = root if root is not None else (tree.addr(tree.nodes[0]["name"]) if tree and tree.nodes else 0)
    texts = {}
    if tree:
        for n in tree.nodes:
            if n["name"] in (paths or {}):
                texts[tree.addr(n["name"])] = paths[n["name"]].encode()
    scenarios.append(dict(name=name, root=root, nodes=nodes, paths=texts, env=list(env), open=open_ret,
                          ioctl=ioctl, setup_tree=tree))


def base_tree(*extra):
    """root > a SCSI controller, then the extra (name, class, type, parent) nodes."""
    t = Tree()
    t.add("root", 0, 0)
    t.add("scsi", CLASS_CONTROLLER, SCSI, "root")
    for node in extra:
        t.add(*node)
    return t


def disk(name, parent="scsi"):
    return (name, CLASS_PERIPHERAL, RDISK, parent)


# All four set: no scan, and the loader default is only written when it is missing.
scen("all_set_loader_kept", env=[(b"SystemPartition", b"scsi(9)"), (b"OSLoadPartition", b"scsi(9)partition(1)"),
                                 (b"OSLoader", b"sash"), (b"OSLoadFilename", b"unix")])
scen("all_set_loader_missing", env=[(b"SystemPartition", b"x"), (b"OSLoadPartition", b"y"),
                                    (b"OSLoadFilename", b"z")])
# Nothing set, and no raw disk in the tree: the search finds nothing and the routine returns at once.
scen("unset_no_rdisk", tree=base_tree())
# A raw disk, but the device will not open, or the ioctl fails: returns without the loader default.
scen("rdisk_open_fails", tree=base_tree(disk("disk")), paths={"disk": "scsi(0)disk(1)rdisk(0)"}, open_ret=0x8)
scen("ioctl_fails_closes", tree=base_tree(disk("disk")), paths={"disk": "scsi(0)disk(1)rdisk(0)"},
     ioctl=(0xFFFFFFFF, b""))
# A header without the magic word: warn, close, default the loader.
scen("bad_magic_warns", tree=base_tree(disk("disk")), paths={"disk": "scsi(0)disk(1)rdisk(0)"},
     ioctl=(0, header(magic=0)))
# The first partition with blocks and type 0 names the system partition and the load partition.
scen("first_partition_matches", tree=base_tree(disk("disk")), paths={"disk": "scsi(0)disk(1)rdisk(0)"},
     ioctl=(0, header(parts=[(0, 0, 0), (100, 0, 6), (50, 0, 0), (9, 0, 0)])))
scen("partition_zero_matches", tree=base_tree(disk("disk")), paths={"disk": "scsi(0)disk(1)rdisk(0)"},
     ioctl=(0, header(parts=[(10, 0, 0)])))
scen("last_partition_matches", tree=base_tree(disk("disk")), paths={"disk": "scsi(0)disk(1)rdisk(0)"},
     ioctl=(0, header(parts=[(0, 0, 0)] * 15 + [(1, 0, 0)])))
# No partition qualifies: the load partition is named with 16, and the system partition is left unset.
scen("no_partition_matches", tree=base_tree(disk("disk")), paths={"disk": "scsi(0)disk(1)rdisk(0)"},
     ioctl=(0, header(parts=[(0, 0, 0), (5, 0, 1)])))
# A system partition already set skips the scan: the load partition is named with 0.
scen("system_set_skips_scan", tree=base_tree(disk("disk")), paths={"disk": "scsi(0)disk(1)rdisk(0)"},
     env=[(b"SystemPartition", b"scsi(3)")], ioctl=(0, header(parts=[(10, 0, 0)])))
# The load partition is named by the header's signed halfword at offset 4, whatever the scan found.
scen("load_partition_from_header", tree=base_tree(disk("disk")), paths={"disk": "scsi(0)disk(1)rdisk(0)"},
     ioctl=(0, header(parts=[(10, 0, 0)], rootpt=6)))
scen("load_partition_negative_header", tree=base_tree(disk("disk")), paths={"disk": "scsi(0)disk(1)rdisk(0)"},
     ioctl=(0, header(parts=[(10, 0, 0)], rootpt=-1)))
# A boot file name already set is kept.
scen("filename_kept", tree=base_tree(disk("disk")), paths={"disk": "scsi(0)disk(1)rdisk(0)"},
     env=[(b"OSLoadFilename", b"gfx")], ioctl=(0, header(parts=[(0, 0, 0), (7, 0, 0)])))
# An existing loader is kept when the other variables are derived.
scen("loader_kept_on_derive", tree=base_tree(disk("disk")), paths={"disk": "scsi(0)disk(1)rdisk(0)"},
     env=[(b"SystemPartition", b"scsi(3)"), (b"OSLoadPartition", b"scsi(3)partition(0)"),
          (b"OSLoader", b"sash.x")], ioctl=(0, header(parts=[(10, 0, 0)])))
# A raw disk under a memory node and a nested controller: the depth-first search finds it.
t = Tree()
t.add("root", 0, 0)
t.add("mem", CLASS_ADAPTER, 9, "root")
t.add("ctl", CLASS_ADAPTER, 1, "root")
t.add("deep", CLASS_PERIPHERAL, 4, "ctl")
t.add("disk", CLASS_PERIPHERAL, RDISK, "deep")
scen("nested_rdisk_found", tree=t, paths={"disk": "scsi(1)disk(2)rdisk(0)"},
     ioctl=(0, header(parts=[(4, 0, 0)])))
# Two raw disks: the first in depth-first order is used.
t = base_tree(disk("first", "scsi"), disk("second", "scsi"))
scen("first_rdisk_in_order", tree=t, paths={"first": "A(0)", "second": "B(1)"},
     ioctl=(0, header(parts=[(4, 0, 0)])))

out = ["# Recorded from the 4.18 firmware's boot-variable check under Unicorn: "
       "windo2/prom/firmware/tests/record/boot_env_defaults.py.",
       "# SCENARIO, ROOT, NODE, PATH, ENV, OPEN and IOCTL lines set up (text is x and hex); CALL runs the routine; LOG and "
       "ST lines are what stock did."]
for sc in scenarios:
    run = Run(sc)
    out.append("SCENARIO " + sc["name"])
    out.append("ROOT 0x%x" % sc["root"])
    out.extend("NODE 0x%x %d %d 0x%x 0x%x 0x%x" % n for n in sc["nodes"])
    out.extend("PATH 0x%x x%s" % (a, hexs(t)) for a, t in sorted(sc["paths"].items()))
    out.extend("ENV x%s x%s %d" % (hexs(n), hexs(v), i) for i, (n, v) in enumerate(sc["env"]))
    out.append("OPEN 0x%x" % sc["open"])
    out.append("IOCTL 0x%x x%s" % (sc["ioctl"][0], hexs(sc["ioctl"][1] or bytes(512))))
    out.append("CALL check")
    out.extend("LOG " + line for line in run.check())
    out.extend(run.state())
open(OUT, "w").write("\n".join(out) + "\n")
print(len(scenarios), "scenarios", len(out), "lines")
