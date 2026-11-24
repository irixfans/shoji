"""Record SGI's install device routines (0x81046658 and 0x81046740) under Unicorn on scripted trees, environment and
answers, and write boot_device_select_stock.txt for the Rust host test.

    tools/re-run --workspace DIR python3 rec/boot_device_select.py

DIR/rec holds this script, uc.py and fw418.flat (the 4.18 firmware segment at its run-time addresses, load 0x81000000);
the container sees DIR as /work. The path builder, getenv, printf, the line reader and the word splitter are replaced
by `jr ra` stand-ins that log the way boot_device_select/sim.rs does. The class search, the tree accessors, strcat and
memset run as they are in the segment.
"""
import sys

sys.path.insert(0, "/work/rec")
import unicorn.mips_const as mc
from unicorn import UC_HOOK_CODE
from uc import Fw, se

IMG = open("/work/rec/fw418.flat", "rb").read()
OUT = "/work/boot_device_select_stock.txt"

DRIVE_PATH, CHOOSE = 0x81046658, 0x81046740
FN = dict(path=0x810456E4, getenv=0x81040850, printf=0x810442DC, readline=0x81047090, split=0x810471F8)
FLAG, RESULTS, COUNT, ROOT = 0x81072F70, 0x81072F78, 0x81072FB8, 0x81060A70
PATH_BUF, ENV_VALUES, NODES, NODE_SIZE = 0x81A30000, 0x81A31000, 0x81A40000, 0x40
CLASS_CONTROLLER, TYPE_TAPE, TYPE_CD, TYPE_NET = 5, 0x10, 0x11, 0x14


def hexs(b):
    return bytes(b).hex()


def render(fmt, arg, first):
    """The text of a format with `%d` and `%s`; arg(slot) is a word of the o32 argument slots, `mem` reads a string."""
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


class Tree:
    """Nodes in creation order; the first is the root. A node's children are those created under it."""

    def __init__(self):
        self.nodes = []

    def add(self, name, cls, typ, parent=None):
        self.nodes.append(dict(name=name, cls=cls, typ=typ, parent=parent))
        return name

    def addr(self, name):
        return NODES + NODE_SIZE * [n["name"] for n in self.nodes].index(name)

    def lines(self):
        out = ["ROOT 0x%x" % self.addr(self.nodes[0]["name"])] if self.nodes else []
        for n in self.nodes:
            kids = [k["name"] for k in self.nodes if k["parent"] == n["name"]]
            sibs = [k["name"] for k in self.nodes if k["parent"] == n["parent"]]
            peer = sibs[sibs.index(n["name"]) + 1] if n["name"] != sibs[-1] else None
            out.append("NODE 0x%x %d %d 0x%x 0x%x 0x%x" % (
                self.addr(n["name"]), n["cls"], n["typ"], self.addr(n["parent"]) if n["parent"] else 0,
                self.addr(peer) if peer else 0, self.addr(kids[0]) if kids else 0))
        return out


class Run:
    """One scenario: the firmware image with the stand-ins in place, and the state they script."""

    def __init__(self, sc):
        self.fw = Fw(0x81000000, IMG)
        self.mu = self.fw.mu
        self.sc = sc
        self.log = []
        self.prompt = 0
        render.mem = self.cstr
        for name, addr in FN.items():
            self.fw.w32(addr, 0x03E00008)          # jr ra
            self.fw.w32(addr + 4, 0)               # nop
            self.mu.hook_add(UC_HOOK_CODE, getattr(self, "h_" + name), begin=se(addr), end=se(addr))
        self.fw.w32(FLAG, 0)
        for line in sc["setup"]:
            w = line.split()
            if w[0] == "ROOT":
                self.fw.w32(ROOT, int(w[1], 0))
            elif w[0] == "NODE":
                a, c, t, par, peer, child = (int(x, 0) for x in w[1:])
                for off, v in ((0, c), (4, t), (0x24, par), (0x28, peer), (0x2C, child)):
                    self.fw.w32(a + off, v)
        self.env = {}
        for name, value, slot in sc["env"]:
            at = ENV_VALUES + 0x100 * slot
            self.fw.wb(at, value + b"\0")
            self.env[name] = at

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

    # stand-ins
    def h_path(self, uc, addr, size, user):
        node = self.reg(4)
        self.fw.wb(PATH_BUF, self.sc["paths"][node] + b"\0")
        self.log.append("path 0x%x -> 0x%x" % (node, PATH_BUF))
        self.ret(PATH_BUF)

    def h_getenv(self, uc, addr, size, user):
        name = self.cstr(self.reg(4))
        at = self.env.get(name, 0)
        self.log.append("getenv %s -> 0x%x" % (hexs(name), at))
        self.ret(at)

    def h_printf(self, uc, addr, size, user):
        self.log.append("printf " + hexs(render(self.cstr(self.reg(4)) + b"\0", self.arg, 1)))

    def h_readline(self, uc, addr, size, user):
        self.fw.wb(self.reg(4), self.sc["prompts"][self.prompt][0] + b"\0")
        self.log.append("readline")
        self.ret(0)

    def h_split(self, uc, addr, size, user):
        line, out = self.reg(4), self.reg(5)
        _, word, rc = self.sc["prompts"][self.prompt]
        self.prompt += 1
        self.log.append("split %s -> %d" % (hexs(self.cstr(line)), rc))
        if word is not None:
            self.fw.wb(out, word + b"\0")
        self.ret(rc)

    def call(self, routine, args):
        self.log = []
        self.fw.call(routine, args)
        return self.reg(2), self.log

    def state(self):
        return ["ST flag 0x%x" % self.rw(FLAG), "ST count 0x%x" % self.rw(COUNT),
                "ST results " + " ".join("0x%x" % self.rw(RESULTS + 4 * i) for i in range(16)),
                "ST path " + hexs(self.cstr(PATH_BUF))]


scenarios = []


def scen(name, tree, calls, paths=None, env=(), prompts=()):
    """calls: ("drive_path", node name) or ("choose",); paths: node name -> text, else the node's name."""
    texts = {tree.addr(n["name"]): ((paths or {}).get(n["name"], n["name"])).encode() for n in tree.nodes}
    scenarios.append(dict(name=name, tree=tree, calls=calls, paths=texts, env=list(env), prompts=list(prompts),
                          setup=tree.lines()))


def drive(tree, name, typ, parent):
    return tree.add(name, 4, typ, parent)


def tree_with(*controllers):
    """root > adapter, then controllers (name, type, [children (name, type)])."""
    t = Tree()
    t.add("root", 0, 0)
    t.add("adapter", 3, 10, "root")
    for cname, ctype, kids in controllers:
        t.add(cname, CLASS_CONTROLLER, ctype, "adapter")
        for kname, ktype in kids:
            drive(t, kname, ktype, cname)
    return t


def pick(*answers):
    """Prompts that answer with one word each (word, count) or a (line, word, count)."""
    out = []
    for a in answers:
        if isinstance(a, bytes):
            out.append((a, a, 1))
        else:
            out.append(a)
    return out


# drive_path on one node
def path_tree(node_type, parent_type):
    t = Tree()
    t.add("root", 0, 0)
    t.add("par", CLASS_CONTROLLER, parent_type, "root")
    t.add("node", 4, node_type, "par")
    return t


envs = lambda *kv: [(k.encode(), v, i) for i, (k, v) in enumerate(kv)]
for label, ntype, ptype in [("cdrom_node", TYPE_CD, 0x12), ("under_cdrom", 0x13, TYPE_CD), ("tape", TYPE_TAPE, TYPE_TAPE),
                            ("cdrom_under_cdrom", TYPE_CD, TYPE_CD), ("disk_like_type", 0x13, 0x12)]:
    scen("path_" + label, path_tree(ntype, ptype), [("drive_path", "node")], paths={"node": "scsi(0)x(4)"})
t = Tree()
t.add("root", 0, 0)
t.add("ctl", CLASS_CONTROLLER, TYPE_TAPE, "root")
t.add("cd", 4, TYPE_CD, "ctl")
t.add("tp", 4, TYPE_TAPE, "ctl")
scen("path_flag_follows_the_last_node", t, [("drive_path", "cd"), ("drive_path", "tp"), ("drive_path", "cd")],
     paths={"cd": "c(2)", "tp": "t(1)"})
scen("path_network_bare", path_tree(TYPE_NET, 0x12), [("drive_path", "node")], paths={"node": "eth(0)"})
scen("path_network_host", path_tree(TYPE_NET, 0x12), [("drive_path", "node")], paths={"node": "eth(0)"},
     env=envs(("netinsthost", b"srv")))
scen("path_network_host_file", path_tree(TYPE_NET, 0x12), [("drive_path", "node")], paths={"node": "eth(0)"},
     env=envs(("netinsthost", b"srv"), ("netinstfile", b"/dist/unix")))
scen("path_network_file_without_host", path_tree(TYPE_NET, 0x12), [("drive_path", "node")], paths={"node": "eth(0)"},
     env=envs(("netinstfile", b"/dist/unix")))
scen("path_network_under_cdrom", path_tree(TYPE_NET, TYPE_CD), [("drive_path", "node")], paths={"node": "eth(0)"},
     env=envs(("netinsthost", b"srv"), ("netinstfile", b"f")))
scen("path_network_empty_values", path_tree(TYPE_NET, 0x12), [("drive_path", "node")], paths={"node": "eth(0)"},
     env=envs(("netinsthost", b""), ("netinstfile", b"")))

# the chooser: no drive, one drive
scen("choose_none", tree_with(), [("choose",)])
scen("choose_controllers_of_other_types", tree_with(("c1", 0x12, [("d1", 0x13)]), ("c2", 0x0F, [("d2", 0x13)])), [("choose",)])
t = tree_with(("c1", TYPE_CD, [("cd", 0x13)]))
scen("choose_one_cdrom", t, [("choose",)], paths={"cd": "scsi(0)cdrom(4)"})
t = tree_with(("c1", TYPE_TAPE, [("tp", 0x13)]))
scen("choose_one_tape", t, [("choose",)], paths={"tp": "scsi(0)tape(5)"})
t = Tree()
t.add("root", 0, 0)
t.add("c1", CLASS_CONTROLLER, TYPE_CD, "root")
scen("choose_controller_without_children", t, [("choose",)])
t = Tree()
t.add("root", 0, 0)
t.add("c1", 4, TYPE_CD, "root")
t.add("kid", 4, 0x13, "c1")
scen("choose_wrong_class", t, [("choose",)])

two = lambda: tree_with(("c1", TYPE_TAPE, [("tp", 0x13)]), ("c2", TYPE_CD, [("cd", 0x13)]))
tp_cd = dict(tp="scsi(0)tape(5)", cd="scsi(1)cdrom(4)")
scen("choose_two_pick_first", two(), [("choose",)], paths=tp_cd, prompts=pick(b"1"))
scen("choose_two_pick_second", two(), [("choose",)], paths=tp_cd, prompts=pick(b"2"))
scen("choose_two_pick_second_twice", two(), [("choose",), ("choose",)], paths=tp_cd, prompts=pick(b"2", b"1"))
scen("choose_two_cdroms_one_controller", tree_with(("c1", TYPE_CD, [("a", 0x13), ("b", 0x13)])), [("choose",)],
     paths=dict(a="cd(4)", b="cd(5)"), prompts=pick(b"2"))
scen("choose_nested_controller", (lambda t: (t.add("deep", CLASS_CONTROLLER, TYPE_TAPE, "tp"), t.add("dd", 4, 0x13, "deep"), t)[2])(
    tree_with(("c1", TYPE_TAPE, [("tp", 0x13)]), ("c2", TYPE_CD, [("cd", 0x13)]))), [("choose",)],
     paths=dict(tp="a", dd="b", cd="c"), prompts=pick(b"1"))

# bad answers: no word, several words, an empty word, a newline, a long word, zero, too big, a letter, the ASCII neighbours of digits
scen("choose_bad_answers_then_valid", two(), [("choose",)], paths=tp_cd, prompts=[
    (b"", None, 0), (b"1 2", b"1", 2), (b"x", b"", 1), (b"x", b"\n", 1), (b"12", b"12", 1), (b"0", b"0", 1), (b"3", b"3", 1),
    (b"a", b"a", 1), (b"/", b"/", 1), (b":", b":", 1), (b"9", b"9", 1), (b" ", None, 0), (b"2", b"2", 1)])
scen("choose_zero_then_exact_count", two(), [("choose",)], paths=tp_cd, prompts=pick(b"0", b"2"))
scen("choose_second_digit_ignored", two(), [("choose",)], paths=tp_cd, prompts=pick(b"21", b"1"))

# many drives
def many(n):
    kids = [("k%d" % i, 0x13) for i in range(n)]
    half = n // 2
    return tree_with(("c1", TYPE_TAPE, kids[:half]), ("c2", TYPE_CD, kids[half:]))
scen("choose_nine_pick_nine", many(9), [("choose",)], prompts=pick(b"9"))
scen("choose_ten_letter_then_nine", many(10), [("choose",)], prompts=pick(b"x", b"9"))
scen("choose_fifteen_no_warning", many(15), [("choose",)], prompts=pick(b"7"))
scen("choose_sixteen_warns", many(16), [("choose",)], prompts=pick(b"5"))
scen("choose_sixteen_invalid_digit", many(16), [("choose",)], prompts=pick(b"x", b"1"))

out = ["# Recorded from the 4.18 firmware's install device routines under Unicorn: tools/re-run python3 rec/boot_device_select.py.",
       "# SCENARIO, ROOT, NODE, PATH, ENV and PROMPT lines set up (text is x and hex, so an empty one still shows); CALL runs a routine; RET, LOG and ST lines are what stock did."]
for sc in scenarios:
    run = Run(sc)
    out.append("SCENARIO " + sc["name"])
    out.extend(sc["setup"])
    out.extend("PATH 0x%x x%s" % (a, hexs(t)) for a, t in sc["paths"].items())
    out.extend("ENV x%s x%s %d" % (hexs(n), hexs(v), i) for n, v, i in sc["env"])
    out.extend("PROMPT x%s %s %d" % (hexs(l), "-" if w is None else "x" + hexs(w), r) for l, w, r in sc["prompts"])
    for call in sc["calls"]:
        if call[0] == "drive_path":
            node = sc["tree"].addr(call[1])
            out.append("CALL drive_path 0x%x" % node)
            ret, log = run.call(DRIVE_PATH, [node])
        else:
            out.append("CALL choose")
            ret, log = run.call(CHOOSE, [])
        out.append("RET 0x%x" % ret)
        out.extend("LOG " + l for l in log)
        out.extend(run.state())
    assert run.prompt == len(sc["prompts"]), "%s used %d of %d prompts" % (sc["name"], run.prompt, len(sc["prompts"]))
open(OUT, "w").write("\n".join(out) + "\n")
print(len(scenarios), "scenarios", len(out), "lines")
