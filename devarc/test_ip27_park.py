"""Host test for the Origin stage's parked processors: `python3 -I test_ip27_park.py`.

Runs the reset section of src/ip27.rs (its `global_asm!` text, from `_start` to the `jr $9` that leaves the park loop)
in a small interpreter of the instructions it uses: which restart block each processor takes, and that a READY written
before a restart's .bss clear is written again. Hub registers are read as a little-endian processor reads them."""
import pathlib
import re
import unittest

SRC = pathlib.Path(__file__).resolve().parent / "src" / "ip27.rs"
FW_RS = pathlib.Path(__file__).resolve().parent.parent / "crates/arcfw/src/fw.rs"
M64 = (1 << 64) - 1
SPB, SIG = 0x1000, 0x53435241
BLOCKS = 0x2000  # the restart blocks, 64 bytes each, contiguous
KSEG1 = 0xA000_0000  # the SPB and the links hold KSEG1 pointers
SLOT0 = 7  # MD_SLOTID_USTAT identity of the node whose first processor boots


def asm_lines(o2k):
    text = SRC.read_text()
    body = text[text.index("global_asm!(") :]
    lines, stack = [], []
    for s in re.findall(r'"((?:[^"\\]|\\.)*)"', body):
        s = s.replace("{o2k}", str(o2k)).replace("{copy}", "1").replace("{chain}", "0").replace("{status}", "0x2040")
        s = s.strip()
        if s.startswith(".if "):
            stack.append(s.split()[1] != "0")
        elif s == ".else":
            stack[-1] = not stack[-1]
        elif s == ".endif":
            stack.pop()
        elif all(stack) and not s.startswith((".set", ".section", ".globl")):
            lines.append(s)
        if s.startswith("jr $9") and "secondary:" in lines:
            lines.append("nop")
            break
    return lines


def program(o2k):
    code, labels = [], {}
    for ln in asm_lines(o2k):
        m = re.match(r"^(\d+|\w+):\s*(.*)$", ln)
        if m:
            labels.setdefault(m.group(1), []).append(len(code))
            ln = m.group(2)
        if ln:
            code.append(ln)
    return code, labels


def sx32(v):
    v &= 0xFFFFFFFF
    return (v | ~0xFFFFFFFF) & M64 if v >> 31 else v


def reg(r):
    return 0 if r in ("$0", "$zero") else int(r[1:])


class Cpu:
    """One processor of the reset section. `hub` maps a Hub register's physical address to what the processor reads."""

    flip, kx = 0, False  # test_ip30_park's processor keeps these

    def __init__(self, o2k, hub, mem, events=()):
        self.code, self.labels = program(o2k)
        self.hub, self.mem, self.events = hub, mem, list(events)
        self.r = [0] * 32
        self.steps = 0
        self.flip = 0x10000 if swap(hub[0x01000020]) else 0  # PI_CPU_NUM: slice B

    def target(self, name, pc):
        if name[-1] in "fb" and name[:-1].isdigit():
            ls = self.labels[name[:-1]]
            return min(x for x in ls if x > pc) if name[-1] == "f" else max(x for x in ls if x <= pc)
        return self.labels[name][0]

    def addr(self, arg):
        off, base = re.match(r"(-?\w+)\((\$\w+)\)", arg).groups()
        return (self.r[reg(base)] + int(off, 0)) & M64

    def run(self, limit=20000):
        """Runs until the processor jumps to the loader (`jr $9`, returns True), reaches the boot processor's stack setup or
        exhausts `limit` instructions."""
        pc, delay = 0, None
        while self.steps < limit:
            for at, fn in self.events:
                if at == self.steps:
                    fn(self.mem)
            self.steps += 1
            ln = self.code[pc]
            if ln.startswith("lui $29"):
                return "boot"
            op, _, rest = ln.partition(" ")
            a = [x.strip() for x in rest.split(",")] if rest else []
            nxt, jump = pc + 1, None
            r = self.r
            if op == "jr":
                jump = "end"
            elif op in ("b", "j"):
                jump = self.target(a[0], pc)
            elif op in ("beqz", "bnez"):
                if (r[reg(a[0])] == 0) == (op == "beqz"):
                    jump = self.target(a[1], pc)
            elif op in ("bne", "beq"):
                if (r[reg(a[0])] != r[reg(a[1])]) == (op == "bne"):
                    jump = self.target(a[2], pc)
            else:
                self.exec(op, a)
            if delay is not None:
                pc = delay
                delay = None
                if pc == "end":
                    return "released"
                continue
            if jump is not None:
                delay, pc = jump, nxt
                continue
            pc = nxt
        return "timeout"

    def exec(self, op, a):
        r = self.r
        d = reg(a[0]) if a else 0
        v = None
        if op == "lui":
            v = sx32(int(a[1], 0) << 16)
        elif op in ("ori", "andi", "xori"):
            x, i = r[reg(a[1])], int(a[2], 0)
            v = {"ori": x | i, "andi": x & i, "xori": x ^ i}[op]
        elif op == "or":
            v = r[reg(a[1])] | r[reg(a[2])]
        elif op == "move":
            v = r[reg(a[1])]
        elif op == "addu":
            v = sx32(r[reg(a[1])] + r[reg(a[2])])
        elif op == "addiu":
            v = sx32(r[reg(a[1])] + int(a[2], 0))
        elif op == "sltu":
            v = int(r[reg(a[1])] < r[reg(a[2])])
        elif op == "sll":
            v = sx32(r[reg(a[1])] << int(a[2], 0))
        elif op == "sllv":
            v = sx32(r[reg(a[1])] << (r[reg(a[2])] & 31))
        elif op == "dsll32":
            v = (r[reg(a[1])] << (32 + int(a[2], 0))) & M64
        elif op == "dsrl32":
            v = r[reg(a[1])] >> (32 + int(a[2], 0))
        elif op == "lw":
            v = sx32(self.mem.get(self.phys(a[1]), 0))
        elif op == "ld":
            ad = self.addr(a[1])
            assert self.kx, "a 64-bit address needs KX"
            v = self.hub[ad & 0xFFFFFFFF]
        elif op == "sw":
            self.mem[self.phys(a[1])] = r[d] & 0xFFFFFFFF
            return
        elif op == "mtc0":
            if a[1] == "$12":
                self.kx = bool(r[d] & 0x80)
            return
        elif op in ("sd", "nop"):
            return
        else:
            raise AssertionError(f"the interpreter does not know {op!r}")
        if d:
            r[d] = v & M64

    def phys(self, arg):
        """Slice B's KSEG1 reaches the first 128 KiB with bit 16 flipped; a node-named uncached address does not."""
        a = self.addr(arg)
        if a >> 56 == 0x96:
            assert self.kx, "a 64-bit address needs KX"
            return a & 0x1FFFFFFF
        low = 0xFFFF_FFFF_A000_0000 <= a < 0xFFFF_FFFF_A002_0000
        return (a & 0x1FFFFFFF) ^ (self.flip if low else 0)


def swap(v):
    return int.from_bytes(v.to_bytes(8, "big"), "little")


def hub(cpu_num, slot, present_b):
    return {0x01000020: swap(cpu_num), 0x01220048: swap(slot), 0x01000048: swap(present_b), 0x01600000: 1 << 48}


def spb(mem, blocks):
    """The SPB and `blocks` restart blocks, each linked to the next, as the boot processor builds them."""
    mem[SPB], mem[SPB + 12] = SIG, KSEG1 + BLOCKS
    for i in range(blocks):
        mem[BLOCKS + 64 * i + 12] = KSEG1 + BLOCKS + 64 * (i + 1) if i + 1 < blocks else 0


def ready_block(mem, blocks):
    return [i for i in range(blocks) if mem.get(BLOCKS + 64 * i + 28, 0) & 0x40]


class Park(unittest.TestCase):
    def first_ready(self, o2k, h, blocks):
        mem = {}
        spb(mem, blocks)
        # the HAL starts whichever block shows READY
        start = lambda m: [m.__setitem__(BLOCKS + 64 * i + 28, m[BLOCKS + 64 * i + 28] | 0x100) for i in ready_block(m, blocks)]
        cpu = Cpu(o2k, h, mem, [(3000, start)])
        self.assertEqual(cpu.run(), "released")
        return ready_block(mem, blocks)

    def test_each_processor_of_two_nodes_takes_the_block_of_its_place(self):
        for present_b, places in ((1, [(1, SLOT0, 1, 1), (0, 6, 1, 2), (1, 6, 1, 3)]), (0, [(0, 6, 0, 1)])):
            for cpu_num, slot, pb, want in places:
                with self.subTest(slices=1 + present_b, cpu_num=cpu_num, slot=slot):
                    h = hub(cpu_num, slot, pb)
                    self.assertEqual(self.first_ready(1, h, 4), [want])

    def test_each_processor_of_four_nodes_takes_the_block_of_its_place(self):
        # node k is slot N(k+1), raw slot identity 7 - k; its slices follow k nodes of as many slices as the Hub has
        for present_b in (1, 0):
            for node in range(4):
                for cpu_num in range(1 + present_b):
                    if node == cpu_num == 0:
                        continue  # the boot processor builds the blocks
                    with self.subTest(slices=1 + present_b, node=node, cpu_num=cpu_num):
                        h = hub(cpu_num, SLOT0 - node, present_b)
                        self.assertEqual(self.first_ready(1, h, 8), [node * (1 + present_b) + cpu_num])

    def test_a_node_that_was_never_numbered_takes_no_block(self):
        # a node's Hub still reads node 0 until the master numbers it, and its processors wait
        h = hub(0, 6, 1)
        h[0x01600000] = 0
        mem = {}
        spb(mem, 4)
        cpu = Cpu(1, h, mem)
        self.assertEqual(cpu.run(), "timeout")
        self.assertEqual(ready_block(mem, 4), [])

    def test_the_origin_200_second_processor_takes_block_1(self):
        self.assertEqual(self.first_ready(0, hub(1, SLOT0, 1), 2), [1])

    def test_a_ready_set_before_the_restart_clears_the_blocks_is_set_again(self):
        # after a reset the SPB and the blocks still show the last run; the boot processor then zeroes the blocks with .bss
        # and builds them again. This processor marks the stale block, loses that to the clear and must mark the new one.
        blocks, mem = 4, {}
        spb(mem, blocks)

        def clear(m):
            for i in range(blocks):
                for w in range(16):
                    m[BLOCKS + 64 * i + 4 * w] = 0

        def rebuild(m):
            spb_blocks = {}
            spb(spb_blocks, blocks)
            m.update({k: v for k, v in spb_blocks.items() if k >= BLOCKS})

        def hal(m):
            if ready_block(m, blocks):
                m[BLOCKS + 64 * 3 + 28] |= 0x100

        cpu = Cpu(1, hub(1, 6, 1), mem, [(200, clear), (400, rebuild)] + [(n, hal) for n in range(1000, 4000, 7)])
        self.assertEqual(cpu.run(), "released", "the processor waits for a READY the clear erased")
        self.assertEqual(ready_block(mem, blocks), [3])


class StaleSpb(unittest.TestCase):
    """The stock PROM's SPB is still at 0x1000 when the stage starts; its signature passes the park loop's test."""

    def test_the_boot_path_withdraws_the_stale_signature_before_it_numbers_another_node(self):
        src = SRC.read_text()
        body = src[src.index("fn boot() -> ! {") :]
        self.assertIn("fw::withdraw_spb();", body)
        self.assertLess(body.index("fw::withdraw_spb();"), body.index("hub::net::bring_up"))
        fw = FW_RS.read_text()
        withdraw = fw[fw.index("pub fn withdraw_spb()") :]
        self.assertIn("wr32(SPB, 0)", withdraw[: withdraw.index("\n}\n")])

    def test_the_stage_publishes_the_signature_after_every_other_spb_field(self):
        fw = FW_RS.read_text()
        body = fw[fw.index("fn install_spb") :]
        body = body[: body.index("\n}\n")]
        stores = re.findall(r"wr32\(SPB(?: \+ (0x[0-9a-f]+))?,|write_volatile\(\(SPB(?: \+ (0x[0-9a-f]+))?\)", body)
        offsets = [int(a or b or "0", 16) for a, b in stores]
        self.assertGreater(len(offsets), 5)
        self.assertEqual(offsets[-1], 0, f"stores in order: {[hex(o) for o in offsets]}")


if __name__ == "__main__":
    unittest.main()
