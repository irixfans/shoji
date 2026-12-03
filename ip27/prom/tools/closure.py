#!/usr/bin/env python3
"""List every function that may run before the PROM copies itself to RAM, by a static call graph.

    closure.py --functions FUNCTIONS.txt --data DATA.txt --copy fn_XXXXX [--port ip27|ip35] [--root fn_XXXXX]...
               [--image SEGMENT.bin] [--pre-copy PRE_COPY.txt] ELF > closure.txt

ELF is a build of our code (either byte order: its words are read as the ELF says). The graph starts at the roots
(the vector area of --port, and every --root) and follows `jal`, `j` out of a section and `bal`. The copy is the
barrier: in a section that calls --copy, nothing after that call's delay slot is followed, so the code that only
runs once the copy is done stays out, while the copy routine and its callees are in. A caller further up goes on
after the copy returns, so the set errs on the large side there.

What a static walk cannot see is taken in on the safe side. A `jalr`, or a `jr` that is not a return, may reach
any function a data map pointer names (DATA.txt `reloc` lines: a function, or a label inside it) or whose address a reachable
section builds as a constant. A `jr` that is not a return also makes every instruction of its section reachable
(a switch). A function with no section in ELF is scanned from --image's bytes when given, and is otherwise
listed as unscanned: its callees are not known.

--pre-copy FILE (the functions a stock capture ran only before the copy, as `precopy.py` writes them) fails the run,
exit status 1, when one of them is missing from the closure. Output lines are `0xOFFSET fn_OFFSET`, as FILE's.
"""
import argparse
import bisect
import pathlib
import re
import struct
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[3] / "tools" / "pack"))
import datamap  # noqa: E402
import overlay  # noqa: E402

WINDOW = 0x1FC00000                     # the boot window's physical base; the PROM runs from it
WINDOW_END = 0x20000000
SECTION = re.compile(r"\.text\.(?:k1\.|ovf\.)?fn_([0-9a-f]+)((?:\.\w+)?)")
VECTOR_AREA = {"ip27": 0x800, "ip35": 0x420}
BRANCH_OPS = {4, 5, 6, 7, 20, 21, 22, 23}
CODE_TOPS = {0, 0xFFFFFFFF80000000, 0xFFFFFFFFA0000000, 0xC000000000000000, 0x9000000000000000}
M64 = (1 << 64) - 1


def sext(v, bits):
    return v - (1 << bits) if v & (1 << (bits - 1)) else v


def phys(addr):
    return addr & 0x1FFFFFFF


class Node:
    """One piece of code: a section of the ELF, or a function's bytes from the image."""

    def __init__(self, name, addr, words, func):
        self.name, self.addr, self.words, self.func = name, addr, words, func
        self.end = addr + 4 * len(words)


def read_functions(path):
    """(starts, size, names): the code entries of functions.txt by flash offset."""
    size, names = {}, {}
    for line in pathlib.Path(path).read_text().splitlines():
        f = line.split()
        if f and not line.startswith("#") and f[2].startswith("fn_"):
            size[int(f[0], 16)] = int(f[1], 16)
            names[int(f[0], 16)] = f[2]
    return sorted(size), size, names


def elf_nodes(elf):
    """Nodes by section name for the text sections `.text[.k1|.ovf].fn_<offset>[.piece]` of an ELF of either order."""
    order = "<" if elf[5] == 1 else ">"
    out = {}
    for name, addr, data in overlay.sections(elf, any_order=True):
        m = SECTION.fullmatch(name)
        if m:
            n = len(data) // 4
            out[name] = Node(name, addr, struct.unpack(order + "%dI" % n, data[:n * 4]), int(m[1], 16))
    return out


class Graph:
    def __init__(self, elf, functions, relocs, copy, image=None):
        self.starts, self.size, self.names = functions
        self.nodes = elf_nodes(elf)
        self.by_func = {}
        for node in self.nodes.values():
            if not SECTION.fullmatch(node.name).group(2):
                self.by_func.setdefault(node.func, []).append(node)
        self.ranges = sorted((phys(n.addr), phys(n.end), n.name) for n in self.nodes.values())
        self.image = image
        self.image_nodes = {}
        self.copy = {int(c[3:], 16) for c in copy}
        self.data_targets = {int(f[3:], 16) for _, _, f, _ in relocs}
        self.unscanned = set()

    def function_of(self, off):
        i = bisect.bisect_right(self.starts, off) - 1
        if i >= 0 and off < self.starts[i] + self.size[self.starts[i]]:
            return self.starts[i]
        return None

    def nodes_of_function(self, func):
        """The nodes that hold a function: its ELF sections, else its bytes from the image."""
        if func in self.by_func:
            return self.by_func[func]
        if func not in self.image_nodes:
            self.image_nodes[func] = []
            if self.image is not None and func + self.size[func] <= len(self.image):
                n = self.size[func] // 4
                words = struct.unpack(">%dI" % n, self.image[func:func + 4 * n])
                self.image_nodes[func] = [Node("image:" + self.names[func], WINDOW + func, words, func)]
        return self.image_nodes[func]

    def resolve(self, target):
        """(nodes, function) a code address leads to, or None for an address outside the flash window."""
        p = phys(target)
        if not WINDOW <= p < WINDOW_END:
            return None
        i = bisect.bisect_right(self.ranges, (p, 1 << 40, "")) - 1
        if i >= 0 and self.ranges[i][0] <= p < self.ranges[i][1]:
            node = self.nodes[self.ranges[i][2]]
            return [node], node.func
        func = self.function_of(p - WINDOW)
        if func is None:
            return None
        return self.nodes_of_function(func), func

    def scan(self, node, whole=False):
        """(callees, jr_other, jalr, constants, barrier) for the part of a node that can run before the copy."""
        words, n = node.words, len(node.words)
        seen, callees = set(), []
        flags = {"jr": False, "jalr": False, "barrier": False, "pc": False}
        work = list(range(n)) if whole else [0]

        def call(target):
            r = self.resolve(target)
            if r:
                callees.append(target)
                if r[1] in self.copy:
                    flags["barrier"] = True
                    return True
            return False

        while work:
            i = work.pop()
            while 0 <= i < n and i not in seen:
                seen.add(i)
                w = words[i]
                op = w >> 26
                pc = node.addr + 4 * i
                if op in (2, 3):
                    target = ((pc + 4) & ~0xFFFFFFF) | ((w & 0x3FFFFFF) << 2)
                    seen.add(i + 1)
                    if op == 3:
                        if call(target):
                            break
                        i += 2
                        continue
                    if node.addr <= target < node.end:
                        work.append((target - node.addr) // 4)
                    else:
                        callees.append(target)
                    break
                is_link = op == 1 and (w >> 16) & 0x1F in (0x10, 0x11, 0x12, 0x13)
                if op in BRANCH_OPS or (op == 1 and (w >> 16) & 0x1F < 0x14):
                    off = sext(w & 0xFFFF, 16)
                    seen.add(i + 1)
                    ti = i + 1 + off
                    if 0 <= ti < n:
                        work.append(ti)
                    flags["pc"] |= is_link and 0 <= ti < n
                    if is_link and call(pc + 4 + 4 * off):
                        break
                    if not is_link and not 0 <= ti < n:
                        callees.append(pc + 4 + 4 * off)
                    if op == 4 and (w >> 21) & 31 == (w >> 16) & 31:        # beq rX, rX: always taken
                        break
                    i += 2
                    continue
                if op == 0 and w & 0x3F in (8, 9):
                    seen.add(i + 1)
                    if w & 0x3F == 9:
                        flags["jalr"] = True
                        i += 2
                        continue
                    if (w >> 21) & 31 == 25:                                 # jr t9: a call through a pointer
                        flags["jalr"] = True
                    elif (w >> 21) & 31 != 31:
                        flags["jr"] = True
                    break
                if w == 0x42000018:                                          # eret
                    break
                i += 1
        if flags["jr"] and not whole and not flags["barrier"]:
            return self.scan(node, whole=True)
        if flags["jr"] and flags["pc"]:
            # `bal` to the next instruction reads the PC, `jr` goes into a table of stubs that follows the function
            after = node.func + self.size[node.func]
            if after in self.size and self.size[after] <= 16:
                callees += [WINDOW + o for o in self.stub_run(after)]
        return callees, flags["jr"], flags["jalr"], self.constants(node, sorted(i for i in seen if i < n)), flags["barrier"]

    def constants(self, node, order):
        """Function starts a node builds as a constant (lui, ori, addiu, daddiu, shifts and adds on them)."""
        regs, found = {}, set()
        for i in order:
            w = node.words[i]
            op, rs, rt, imm = w >> 26, (w >> 21) & 31, (w >> 16) & 31, w & 0xFFFF
            rd, sa, fn = (w >> 11) & 31, (w >> 6) & 31, w & 0x3F
            dest, val = None, None
            if op == 15:
                dest, val = rt, sext(imm << 16, 32) & M64
            elif op in (13, 9, 25) and (rs == 0 or rs in regs):
                base = 0 if rs == 0 else regs[rs]
                dest = rt
                val = base | imm if op == 13 else (base + sext(imm, 16)) & M64
                if op == 9:
                    val = sext(val & 0xFFFFFFFF, 32) & M64
            elif op == 0 and fn in (0, 0x38, 0x3C) and rt in regs:
                dest = rd
                val = {0: (regs[rt] << sa) & 0xFFFFFFFF, 0x38: (regs[rt] << sa) & M64,
                       0x3C: (regs[rt] << (sa + 32)) & M64}[fn]
                if fn == 0:
                    val = sext(val, 32) & M64
            elif op == 0 and fn in (0x25, 0x21, 0x2D) and rs in regs and rt in regs:
                dest, val = rd, (regs[rs] | regs[rt] if fn == 0x25 else regs[rs] + regs[rt]) & M64
            elif op == 0 and fn not in (8, 9, 12):
                dest = rd
            elif 0x20 <= op < 0x28 or 0x30 <= op < 0x38 and op != 0x31:
                dest = rt
            if dest is None or dest == 0:
                continue
            if val is None:
                regs.pop(dest, None)
                continue
            regs[dest] = val
            p = phys(val)
            if val & ~0x1FFFFFFF in CODE_TOPS and WINDOW <= p < WINDOW_END and p - WINDOW in self.size:
                found |= self.stub_run(p - WINDOW)
        return found

    def stub_run(self, start):
        """A taken function and, when it is one of a run of stubs of at most 16 bytes, the whole run: such a table
        is indexed by arithmetic on the address, so its other entries are never named."""
        if self.size[start] > 16:
            return {start}
        i = self.starts.index(start)
        lo = hi = i
        while lo > 0 and self.size[self.starts[lo - 1]] <= 16 and self.starts[lo - 1] + self.size[self.starts[lo - 1]] == self.starts[lo]:
            lo -= 1
        while hi + 1 < len(self.starts) and self.size[self.starts[hi + 1]] <= 16 and self.starts[hi] + self.size[self.starts[hi]] == self.starts[hi + 1]:
            hi += 1
        return set(self.starts[lo:hi + 1])


def closure(graph, roots):
    """The function offsets that may run before the copy."""
    reached, queue, taken, done = set(), list(roots), set(), set()
    indirect = False
    while True:
        while queue:
            func = queue.pop()
            if func in reached:
                continue
            reached.add(func)
            pending = list(graph.nodes_of_function(func))
            if not pending:
                graph.unscanned.add(func)
            while pending:
                node = pending.pop()
                if node.name in done:
                    continue
                done.add(node.name)
                callees, jr, jalr, consts, _ = graph.scan(node)
                indirect |= jalr
                taken |= consts
                for target in callees:
                    r = graph.resolve(target)
                    if r is None:
                        continue
                    pending += [o for o in r[0] if o.func == func and o.name not in done]
                    if r[1] != func:
                        queue.append(r[1])
        more = (graph.data_targets | taken) - reached if indirect else set()
        if not more:
            return reached
        queue.extend(more)


def parse_pre_copy(path):
    out = set()
    for line in pathlib.Path(path).read_text().splitlines():
        f = line.split()
        if f and not line.startswith("#"):
            out.add(int(f[0], 16))
    return out


def main(argv):
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("elf", type=pathlib.Path)
    ap.add_argument("--functions", required=True)
    ap.add_argument("--data", required=True)
    ap.add_argument("--copy", action="append", required=True, help="fn_<offset> of the copy routine (the barrier)")
    ap.add_argument("--port", choices=sorted(VECTOR_AREA), default="ip27")
    ap.add_argument("--root", action="append", default=[])
    ap.add_argument("--vector-end", type=lambda v: int(v, 0), help="roots: every function below this offset (default by port)")
    ap.add_argument("--image", type=pathlib.Path)
    ap.add_argument("--pre-copy")
    a = ap.parse_args(argv)
    functions = read_functions(a.functions)
    relocs = datamap.loads(pathlib.Path(a.data).read_text())[3]
    image = a.image.read_bytes() if a.image else None
    graph = Graph(a.elf.read_bytes(), functions, relocs, a.copy, image)
    roots = {s for s in functions[0] if s < (a.vector_end or VECTOR_AREA[a.port])} | {int(r[3:], 16) for r in a.root}
    reached = closure(graph, roots)
    print("# functions that may run before the PROM copies itself to RAM: a static walk from the vector area,")
    print("# stopping at the call of %s; ip27/prom/tools/closure.py writes this" % ", ".join(a.copy))
    for off in sorted(reached):
        print("0x%05x %s" % (off, functions[2][off]))
    print("closure: %d of %d functions, %d of %d bytes, %d without code to scan: %s" % (
        len(reached), len(functions[0]), sum(functions[1][o] for o in reached), sum(functions[1].values()),
        len(graph.unscanned),
        " ".join(functions[2][o] for o in sorted(graph.unscanned))), file=sys.stderr)
    if a.pre_copy:
        missing = sorted(parse_pre_copy(a.pre_copy) - reached)
        if missing:
            print("closure: %d functions of %s are not in the closure: %s" % (
                len(missing), a.pre_copy, " ".join(functions[2].get(o, "0x%x" % o) for o in missing)), file=sys.stderr)
            return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
