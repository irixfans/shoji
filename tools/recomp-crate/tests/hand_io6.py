"""Run by hand_io6.rs on the linked image (ELF, ORDER, IMAGE): a monitor's entry against its spec."""
import itertools
import os
import struct
import sys
import unittest

import unicorn
from unicorn import mips_const as mc

from hand_ip27 import ELF, E, Fault, Machine, symbols

M64 = 0xFFFFFFFFFFFFFFFF
HUB, IMAGE_END, BSS_END = 0x01000000, 0xFFFFFFFF80200003, 0xFFFFFFFF80201000
CALLER = 0xFFFFFFFF80488000
SEEN, ARGUMENT = 0x600000, 0x1234567890
IMAGE = os.environ["IMAGE"]
# where each monitor is mapped from and to, one entry's span, its page mask, node shift and what a restart reads
VA, PA, STEP, MASK, SHIFT, MAGIC, SAVED = {
    "io6": (0xC000000011C00000, 0x01C00000, 0x200000, 0x1FFFFF, 32, 0x11F54A70, 0x11EC75F8),
    "ip27": (0xC000000011C00000, 0x01C00000, 0x200000, 0x1FFFFF, 32, 0x11F4CB30, 0x11EBF948),
    "ip35": (0xC000000013000000, 0x03000000, 0x800000, 0x7FFFFF, 33, 0x13A7A460, 0x13970B80),
}[IMAGE]
# the node number as each monitor's Hub or Bedrock reports it, and the physical page its temporary stack is in
# the stack top is a stand-in's
TOP = 0xFFFFFFFF80480000
NODE_AT, NODE = 0x1600000, 1 << 32 if IMAGE == "ip35" else 1 << 8
# the top SGI's routine gives, which the temporary stack is the node memory alias of
STACK = {"io6": 0x11CA7478, "ip27": 0x11CA13A0, "ip35": 0x1311F068}[IMAGE] - (VA & 0x1FFFFFFF) + PA


class Monitor(Machine):
    """A node with the monitor loaded: Hub and flash words are memory, CP0 and TLB writes are recorded."""

    def __init__(self, wide):
        super().__init__()
        self.uc.ctl_set_tlb_mode(unicorn.UC_TLB_VIRTUAL)
        self.uc.hook_add(unicorn.UC_HOOK_TLB_FILL, self.translate)
        self.uc.mem_map(0x800000, 0x1800000)
        self.uc.mem_map(0x10000000, 0x10000)
        for page in {p & ~0xFFFF for p in (MAGIC, SAVED, STACK) if not 0x800000 <= p < 0x2000000}:
            self.uc.mem_map(page, 0x10000)
        self.cp0.update({n: 0 for n in (0, 2, 3, 5, 10, 13, 21)})
        # BEV, as the CPU PROM leaves it
        self.cp0[12] = 0x00400080
        # its entry writes $f1: CU1 and FR
        self.uc.reg_write(mc.UC_MIPS_REG_CP0_STATUS, 0x24000000)
        self.log = []
        self.uc.mem_write(0x10000090, struct.pack(">I", wide))
        # the CPU number, for the IP35's lamp
        self.uc.mem_write(0x1000020, struct.pack(">Q", 1))
        self.uc.mem_write(NODE_AT, struct.pack(">Q", NODE))
        self.uc.mem_write(0x200000, b"\xff" * 0x2000)
        self.uc.hook_add(unicorn.UC_HOOK_MEM_WRITE, self.write)
        self.caller_stack = []
        self.load(ELF)

    def translate(self, _uc, address, _kind, entry, _):
        entry.paddr = address & 0x1FFFF000
        entry.perms = unicorn.UC_PROT_ALL
        return True

    def write(self, uc, _kind, at, size, value, _):
        physical = at & 0x1FFFFFFF
        if CALLER & 0x1FFFFFFF > physical >= (CALLER & 0x1FFFFFFF) - 0x1000:
            self.caller_stack.append(at)
        if HUB <= physical < 0x1C00000:
            value = int.from_bytes((value & (1 << 8 * size) - 1).to_bytes(size, "little" if E == "<" else "big"), "big")
            self.log.append(("hub", physical - HUB, value))

    def step(self, uc, pc, size, user):
        w = struct.unpack(E + "I", bytes(uc.mem_read(pc & 0x1FFFFFFF, 4)))[0]
        if pc & 0xE0000000 == 0x80000000 and ("mapped",) not in self.log:
            self.log.append(("mapped",))
        if w == 0x42000002:
            self.log.append(("tlbwi", *(self.cp0[n] for n in (0, 5, 10, 2, 3))))
            uc.reg_write(mc.UC_MIPS_REG_PC, pc + 4)
        elif w >> 26 == 0x10 and w >> 21 & 31 in (0, 1, 4, 5) and w >> 11 & 31 in self.cp0:
            rt, rd = w >> 16 & 31, w >> 11 & 31
            if w >> 21 & 4:
                self.cp0[rd] = self.reg(rt)
            else:
                self.put(rt, self.cp0[rd])
            uc.reg_write(mc.UC_MIPS_REG_PC, pc + 4)
        else:
            super().step(uc, pc, size, user)

    def boot(self):
        # linked in kseg0, entered through kseg1: another address for the same bytes, as before the mapping
        entered = SYM["monitor_entry"] | 0x20000000
        self.put(4, ARGUMENT)
        self.put(29, CALLER)
        self.last = []
        self.uc.hook_add(unicorn.UC_HOOK_CODE, lambda uc, pc, *_: self.last.append(pc))
        try:
            self.uc.emu_start(entered, 0, count=200_000)
        except unicorn.UcError:
            print([(hex(p), hex(self.word(p & 0x1FFFFFFF, 4))) for p in self.last[-6:]], file=sys.stderr)
            raise
        return self.log

    def word(self, at, size=8):
        return int.from_bytes(self.uc.mem_read(at, size), "little" if E == "<" else "big")


def mapping(node):
    low = (((node << SHIFT | PA) >> 6) & 0x3FFFFFFC0) | 0x2F
    page = STEP // 2 >> 6
    return [(59 - n, MASK, VA + n * STEP, low + 2 * n * page, low + (2 * n + 1) * page) for n in range(3)]


class Entry(unittest.TestCase):
    def test_maps_the_monitor_then_runs_it_at_its_addresses(self):
        m = Monitor(0)
        log = m.boot()
        self.assertEqual([e[1:] for e in log if e[0] == "tlbwi"], mapping(1))
        # nothing runs at a linked address before the mapping is written
        self.assertGreater(log.index(("mapped",)), max(n for n, e in enumerate(log) if e[0] == "tlbwi"))
        hub = [e[1:] for e in log if e[0] == "hub"]
        self.assertEqual(hub, [(0x28, 2)] if IMAGE == "ip35" else [(0xA20050, 0x55), (0xA20058, 0xAA), (0x28, 2)])
        if IMAGE == "ip35":
            # node 1's lamp of CPU 1, in the flash space
            self.assertEqual(bytes(m.uc.mem_read(0x100000C8, 8)), (0x55).to_bytes(8, "big"))
        self.assertEqual(m.word(SEEN), ARGUMENT)
        self.assertEqual(m.caller_stack, [])

    def test_maps_the_node_it_is_given(self):
        m = Monitor(0)
        m.run("recomp_monitor_map", 3)
        self.assertEqual([e[1:] for e in m.log if e[0] != "mapped"], mapping(3))

    @unittest.skipIf(IMAGE == "ip35", "one set of lamps")
    def test_uses_the_other_lamps_when_the_flash_says_so(self):
        log = Monitor(1).boot()
        self.assertEqual([e[1:] for e in log if e[0] == "hub"][:2], [(0xA200A0, 0x55), (0xA200C0, 0xAA)])

    def test_starts_on_the_node_memory_under_the_stack(self):
        m = Monitor(0)
        m.put(29, CALLER)
        m.put(31, 0x4000)
        m.uc.emu_start(SYM["recomp_monitor_stack"], 0x4000)
        self.assertEqual(m.reg(2), 0xA800000000000000 + (1 << SHIFT) + (STACK & ~15))

    def test_zeroes_from_the_image_end_and_keeps_what_a_restart_reads(self):
        m = Monitor(0)
        m.boot()
        self.assertEqual(bytes(m.uc.mem_read(0x200000, 0x2000)),
                         b"\xff" * 3 + bytes(0x1000 - 3) + b"\xff" * 0x1000)
        self.assertEqual(m.word(MAGIC, 4), 0xFEEDDEAD)
        self.assertEqual(m.word(SAVED), TOP - 32)

    def test_copies_the_code_after_its_data_up_before_clearing_it(self):
        m = Monitor(0)
        m.boot()
        self.assertEqual(bytes(m.uc.mem_read(0x700000, 12)), b"\xff" * 8 + bytes(4))

    def test_takes_over_the_exception_vectors(self):
        m = Monitor(0)
        m.boot()
        self.assertEqual(m.cp0[12], 0x80)
        for vector in (0, 0x80, 0x100, 0x180):
            self.assertEqual(bytes(m.uc.mem_read(vector, 32)), bytes(m.uc.mem_read(SYM["vector_stub"] & 0x1FFFFFFF, 32)))


CALLEES = ("halt_message", "power_down", "restart", "reboot", "menu", "soft_init")
FLAG = {"io6": 0x11EC7B78, "ip27": 0x11EBFEC8, "ip35": 0x13971D00}[IMAGE]
INSIDE, OUTSIDE = VA + 0x82C50, 0xA800000000300000


class Exits(unittest.TestCase):
    def leave(self, name, caller=OUTSIDE, magic=0xFEEDDEAD, flag=0, calls=5):
        """Calls `name` and returns the monitor and what it called first, with the stack pointer each call came with."""
        m = Monitor(0)
        if FLAG & ~0xFFFF != SAVED & ~0xFFFF:
            m.uc.mem_map(FLAG & ~0xFFFF, 0x10000)
        m.uc.mem_write(MAGIC, struct.pack(E + "I", magic))
        m.uc.mem_write(FLAG, struct.pack(E + "I", flag))
        m.uc.reg_write(mc.UC_MIPS_REG_F1, 0x1234)
        # whether CU1 was set at each dmtc1 $f1: Status starts with it clear, and hardware would fault
        m.fpu, m.at = [], None
        seen = []
        at = {SYM["sn_" + n] & 0x1FFFFFFF: n for n in CALLEES}

        def watch(uc, pc, *_):
            w = m.word(pc & 0x1FFFFFFF, 4)
            if w >> 26 == 0x11 and w >> 21 & 31 == 5 and w >> 11 & 31 == 1:
                m.fpu.append(bool(m.cp0[12] & 1 << 29))
            callee = at.get(pc & 0x1FFFFFFF)
            # Unicorn reports an instruction again when it retries it after filling the TLB
            again, m.at = m.at == pc, pc
            if callee is None or again:
                return
            seen.append((callee, m.reg(29), m.reg(4)))
            if len(seen) == calls:
                uc.emu_stop()

        m.uc.hook_add(unicorn.UC_HOOK_CODE, watch)
        m.put(29, CALLER)
        m.put(31, caller)
        m.uc.emu_start(SYM[name], 0, count=100_000)
        return m, seen

    def on_stack(self, sp, top):
        """A callee's stack pointer lies one small frame under the stack its caller was moved to."""
        self.assertTrue(0 <= (top - sp) & M64 < 0x100, (hex(sp), hex(top & M64)))

    def test_the_monitor_calling_its_own_menu_starts_nothing_over(self):
        m, seen = self.leave("arc_enter_interactive_mode", caller=INSIDE, calls=1)
        self.assertEqual([s[0] for s in seen], ["menu"])
        self.on_stack(seen[0][1], TOP)
        self.assertEqual(m.word(SAVED), TOP & M64)

    def test_a_program_entering_the_menu_gets_a_restarted_monitor(self):
        for caller, magic, flag in ((OUTSIDE, 0xFEEDDEAD, 0), (INSIDE, 0, 0), (INSIDE, 0xFEEDDEAD, 1)):
            m, seen = self.leave("arc_enter_interactive_mode", caller, magic, flag, calls=3)
            self.assertEqual([s[0] for s in seen],
                             ["soft_init", "menu", "soft_init"])
            self.on_stack(seen[0][1], TOP - 4128)
            self.assertEqual(seen[0][2], 0)
            self.assertEqual(bytes(m.uc.mem_read(0x200000 + 3, 16)), bytes(16))
            self.assertEqual(m.word(MAGIC, 4), 0xFEEDDEAD)
            # the restart set Status, then cleared BEV when it took the vectors
            self.assertEqual((m.cp0[12], m.cp0[13]), (0x24000080, 0))
            self.assertEqual(m.fpu, [True, True])
            self.assertEqual(m.uc.reg_read(mc.UC_MIPS_REG_F1), 0)

    def test_the_menu_returning_to_its_own_caller_restarts_the_monitor(self):
        _, seen = self.leave("arc_enter_interactive_mode", caller=INSIDE)
        self.assertEqual([s[0] for s in seen],
                         ["menu", "soft_init", "menu", "soft_init", "menu"])

    def test_each_other_way_out_restarts_the_monitor_acts_then_restarts_into_the_menu(self):
        for name, action in (("arc_halt", "halt_message"), ("arc_power_down", "power_down"), ("arc_restart", "restart"),
                             ("arc_reboot", "reboot")):
            m, seen = self.leave(name)
            self.assertEqual([s[0] for s in seen],
                             ["soft_init", action, "soft_init", "menu", "menu"])

    def test_init_starts_the_monitor_over(self):
        m, seen = self.leave("arc_init", magic=0)
        self.assertEqual([s[0] for s in seen],
                         ["soft_init", "menu", "menu", "soft_init", "menu"])
        self.on_stack(seen[0][1], TOP - 4128)


class FreshStack(unittest.TestCase):
    """The program it starts is at 0x680000: it overwrites the registers a call may, and returns 0x77."""

    PROGRAM, TOP = 0xFFFFFFFF80680000, 0xFFFFFFFF80678000

    def call(self, top):
        m = Monitor(0)
        m.uc.mem_write(0x680000, struct.pack(E + "5I", 0x24080BAD, 0x24190BAD, 0x24070BAD, 0x03E00008, 0x24020077))
        flush, seen = SYM["sn_flush_scache"] & 0x1FFFFFFF, []

        def watch(_uc, pc, *_):
            if pc & 0x1FFFFFFF == flush:
                seen.append("flush")
            elif pc & M64 == self.PROGRAM:
                seen.append([m.reg(n) for n in (4, 5, 6, 7, 29)])

        m.uc.hook_add(unicorn.UC_HOOK_CODE, watch)
        for n, v in {4: 1, 5: 2 << 32, 6: 3, 7: self.PROGRAM, 8: top, 16: 0x16, 29: CALLER, 31: 0x4000}.items():
            m.put(n, v)
        m.uc.emu_start(SYM["call_on_fresh_stack"], 0x4000, count=10_000)
        self.assertEqual([m.reg(n) for n in (2, 16, 29)], [0x77, 0x16, CALLER])
        # Unicorn reports an instruction again when it retries it after filling the TLB
        return [e for e, _ in itertools.groupby(seen)]

    def test_flushes_then_calls_the_program_on_the_stack_it_is_given(self):
        self.assertEqual(self.call(self.TOP), ["flush", [1, 2 << 32, 3, self.PROGRAM, self.TOP - 64]])

    def test_stays_on_the_current_stack_without_one(self):
        flush, (*arguments, sp) = self.call(0)
        self.assertEqual((flush, arguments), ("flush", [1, 2 << 32, 3, self.PROGRAM]))
        self.assertTrue(64 <= CALLER - sp < 0x100, hex(sp))


@unittest.skipIf(IMAGE == "ip35", "its monitor launches no such entry")
class LaunchedSetModule(unittest.TestCase):
    def test_passes_its_global_pointer_on_once_the_monitor_is_mapped_then_waits_for_a_launch(self):
        m, seen = Monitor(0), []
        callee = SYM["set_own_module"] & 0x1FFFFFFF
        m.uc.hook_add(unicorn.UC_HOOK_CODE, lambda _uc, pc, *_: pc & 0x1FFFFFFF == callee and seen.append(
            (m.reg(4), len(m.log))))
        for n, v in {4: 3, 28: ARGUMENT, 29: CALLER, 31: 0x4000}.items():
            m.put(n, v)
        # launched at the physical alias, before the mapping exists
        m.uc.emu_start(SYM["launched_set_module"] | 0x20000000, 0xFFFFFFFFBFC00010, count=10_000)
        self.assertEqual(m.uc.reg_read(mc.UC_MIPS_REG_PC) & M64, 0xFFFFFFFFBFC00010)
        self.assertEqual([e for e, _ in itertools.groupby(seen)], [(ARGUMENT, 3)])
        # the launching node's memory, and nothing of this node's Hub
        self.assertEqual([e[1:] for e in m.log if e[0] != "mapped"], mapping(3))


@unittest.skipUnless(IMAGE == "io6", "the CPU PROMs' handlers are hand_ip27.py's")
class Handler(unittest.TestCase):
    def test_a_fault_taken_through_a_vector_is_reported(self):
        stub = SYM["vector_stub"] & 0x1FFFFFFF
        m = Fault(0x80, 2 << 2, 0xC000000011C01234, 0x40)
        m.uc.mem_write(0x180, bytes(m.uc.mem_read(stub, 32)))
        log = m.take(0xFFFFFFFF80000180)
        self.assertEqual(m.reports(), [2 << 2, 0xC000000011C01234, 0x40])
        self.assertIn((Fault.HUB + 0xA20050, 0xC2), log)


SYM = symbols()

if __name__ == "__main__":
    unittest.main()
