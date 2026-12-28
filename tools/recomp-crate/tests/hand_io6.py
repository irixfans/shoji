"""Run by hand_io6.rs on the linked image (ELF, ORDER, IMAGE): a monitor's entry against its spec."""
import os
import struct
import sys
import unittest

import unicorn
from unicorn import mips_const as mc

from hand_ip27 import ELF, E, Fault, Machine, symbols

HUB, IMAGE_END, BSS_END = 0x01000000, 0xFFFFFFFF80200003, 0xFFFFFFFF80201000
CALLER = 0xFFFFFFFF80488000
SEEN, ARGUMENT = 0x600000, 0x1234567890
IMAGE = os.environ["IMAGE"]
# where each monitor is mapped from and to, one entry's span, its page mask, node shift and what a restart reads
VA, PA, STEP, MASK, SHIFT, MAGIC, SAVED = {
    "io6": (0xC000000011C00000, 0x01C00000, 0x200000, 0x1FFFFF, 32, 0x11F54A70, 0x11EC75F8),
    "ip27": (0xC000000011C00000, 0x01C00000, 0x200000, 0x1FFFFF, 32, 0x11F5CB30, 0x11EBF948),
    "ip35": (0xC000000013000000, 0x03000000, 0x800000, 0x7FFFFF, 33, 0x13A7A460, 0x13970B80),
}[IMAGE]
# the node number as each monitor's Hub or Bedrock reports it, and the physical page its temporary stack is in
# the IO6's stack top is a stand-in's; the others return their own
TOP = {"io6": 0xFFFFFFFF80480000, "ip27": 0xC000000011CB13A0, "ip35": 0xC00000001312F068}[IMAGE]
NODE_AT, NODE, STACK = 0x1600000, {"ip35": 1 << 32}.get(IMAGE, 1 << 8), PA + (0x120000 if IMAGE == "ip35" else 0xB0000)


class Monitor(Machine):
    """A node with the monitor loaded: Hub and flash words are memory, CP0 and TLB writes are recorded."""

    def __init__(self, wide):
        super().__init__()
        self.uc.ctl_set_tlb_mode(unicorn.UC_TLB_VIRTUAL)
        self.uc.hook_add(unicorn.UC_HOOK_TLB_FILL, self.translate)
        self.uc.mem_map(0x800000, 0x1800000)
        self.uc.mem_map(0x10000000, 0x10000)
        for page in {p & ~0xFFFF for p in (MAGIC, SAVED, STACK, *([] if IMAGE == "io6" else [(TOP & 0x1FFFFFFF) - 0x2000, TOP & 0x1FFFFFFF])) if not 0x800000 <= p < 0x2000000}:
            self.uc.mem_map(page, 0x10000)
        self.cp0.update({n: 0 for n in (0, 2, 3, 5, 10, 21)})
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


class Entry(unittest.TestCase):
    def test_maps_the_monitor_then_runs_it_at_its_addresses(self):
        m = Monitor(0)
        log = m.boot()
        low = (((1 << SHIFT | PA) >> 6) & 0x3FFFFFFC0) | 0x2F
        page = STEP // 2 >> 6
        tlb = [e[1:] for e in log if e[0] == "tlbwi"]
        self.assertEqual(tlb, [(59 - n, MASK, VA + n * STEP, low + 2 * n * page, low + (2 * n + 1) * page)
                               for n in range(3)])
        # nothing runs at a linked address before the mapping is written
        self.assertGreater(log.index(("mapped",)), max(n for n, e in enumerate(log) if e[0] == "tlbwi"))
        hub = [e[1:] for e in log if e[0] == "hub"]
        self.assertEqual(hub, [(0x28, 2)] if IMAGE == "ip35" else [(0xA20050, 0x55), (0xA20058, 0xAA), (0x28, 2)])
        if IMAGE == "ip35":
            # node 1's lamp of CPU 1, in the flash space
            self.assertEqual(bytes(m.uc.mem_read(0x100000C8, 8)), (0x55).to_bytes(8, "big"))
        self.assertEqual(m.word(SEEN), ARGUMENT)
        self.assertEqual(m.caller_stack, [])

    @unittest.skipIf(IMAGE == "ip35", "one set of lamps")
    def test_uses_the_other_lamps_when_the_flash_says_so(self):
        log = Monitor(1).boot()
        self.assertEqual([e[1:] for e in log if e[0] == "hub"][:2], [(0xA200A0, 0x55), (0xA200C0, 0xAA)])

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
