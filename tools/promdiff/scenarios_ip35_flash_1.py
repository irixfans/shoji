"""Package ip35-flash-1 of the IP35 PROM rebuild: the flash and task-list routines in ip35/prom/src/flash.rs.

Routines rebuilt in Rust retire a different number of instructions than SGI's, so these scenarios do not require the same count.
"""
import random

from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, M64, PTR, RAM, dword, word


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


LIST = BUF + 0x1000

# ---- 0x12fc8: five writes of the erase command prefix, each through 0x132b8
for i, obj in enumerate((0, 1, 0x123456789ABCDEF0, M64)):
    add(Scenario(name="flash.send_erase_prefix.%d" % i, function=0x12FC8, args=(obj,), ret_bits=0, budget=1000, stubs={0x132B8: Stub(ret=0, args=3)},
                 note="0x132b8 called five times on the object with the pairs (1365, 170), (682, 85), (1365, 128), (1365, 170) and (682, 85)"))

# ---- 0x1ef08: the count word is cleared and nothing else
for i, (count, tail) in enumerate(((0, 0), (1, 0xAA), (7, 0x55), (0xFFFFFFFF, 0x11), (0x80000000, 0))):
    add(Scenario(name="flash.clear_task_list.%d" % i, function=0x1EF08, args=(LIST,), ret_bits=0, ram=RAM,
                 init=[(LIST, word(count) + word(tail) + b"\xA5" * 8)], out=[(LIST, 16)],
                 note="the count word is cleared, the word after it kept"))

# ---- 0x6b594: a doubleword to the slot of a processor on a node
for i, (nasid, cpu, v) in enumerate(((0, 0, 0x1234), (1, 0, M64), (3, 2, 0), (0x7F, 3, 0x8000000000000000), (0xFFFF, 1, 5), (0, 0xFFFFFFFF, 7), (M64, M64, 9))):
    add(Scenario(name="flash.set_remote_cpu_slot.%d" % i, function=0x6B594, args=(nasid, cpu, v), ret_bits=0, dev_default=lambda m, a, w: 0,
                 note="the third argument stored as a doubleword at 0x9000_0000_3000_00c0 plus the node shifted left 33 plus 8 times the processor"))

# ---- 0x1ee7c: stamp the next entry, take the new count, save the context, then run the entry on first return
R = random.Random(0x1EE7C)
for i, (count, saved, t) in enumerate(((0, 0, 100), (1, 0, 0x123456789), (5, 7, M64), (9, 0, 1), (0xFFFFFFFF, 3, 2), (2, 0, 0))):
    args = (LIST, PTR, BUF + 0x8000, R.getrandbits(64))
    add(Scenario(name="flash.start_task.%d" % i, function=0x1EE7C, args=args, ram=RAM, budget=2000,
                 init=[(LIST, word(count)), (LIST + 8, b"\xCC" * 0x800)] if count < 100 else [(LIST, word(count))],
                 out=[(LIST, 0x400)] if count < 100 else [(LIST, 8)],
                 stubs={0x6B73C: Stub(ret=t, args=0), 0x6B8C0: Stub(ret=saved, args=1), 0x6B9D0: Stub(ret=0x4000 + i, args=4)},
                 note="the counter stored at +8 of entry count, the count incremented, 0x6b8c0 given the entry's context buffer, and 0x6b9d0 called with the original arguments when it returns 0"))

# ---- 0x6b9d0: the entry runs on the new stack with the list and the argument, then 0x1ec20 gets the list
for i, (stack, arg) in enumerate(((BUF + 0x8000, 0x77), (BUF + 0x9000, M64), (BUF + 0xA000, 0))):
    add(Scenario(name="flash.run_task_on_stack.%d" % i, function=0x6B9D0, args=(LIST + i, PTR, stack, arg), ret_bits=0, ram=RAM, budget=500,
                 stubs={0x300000: Stub(ret=0, args=2, name="entry"), 0x1EC20: Stub(ret=0, args=1, stop=True)},
                 note="the entry called with the list and the fourth argument, then 0x1ec20 with the list"))
