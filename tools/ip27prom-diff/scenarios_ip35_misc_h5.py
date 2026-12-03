"""Package ip35-misc-h5 of the IP35 PROM rebuild: the slave processor's wait loop (0x4474, reset.rs) and the three entries after it
that post, wait for and report a request (0x4854, 0x48d8, 0x491c), and the flash update command (0x202a8, flash.rs).

The launch block is a scripted device here, so each doubleword read of it is in the trace and a list of values plays a block
that changes while the routine waits. Callees are stubs. The rebuilds retire fewer instructions than SGI's, so no scenario
requires the same count.
"""
from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword

FLASH = 0xC000_0000_1FC0_0000
LOCAL = 0x9200_0000_0100_0000
SLOT, RAISE, BITS_LO, BITS_HI = LOCAL + 0x20, LOCAL + 0x90, LOCAL + 0x98, LOCAL + 0xA0
SEL = 0x9200_0000_0160_0000
BLK = 0x9600_0000_0300_0000
MAGIC = 0xADDB_EAD2_ADDB_EAD3
ENTRY_OFF = 0x6000


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


# ---- 0x4474: the slave's wait loop. The launch block comes from a stubbed 0x4438; the second call ends the run.
def stop_on_second(m, a):
    if m.model.calls[0x4438] >= 2:
        m.stopped = m.done = True
        m.mu.emu_stop()
    return BLK


def bits(script):
    """Reads of the local bit register: `script` maps the number of the read (from 0) to a value, other reads give 0."""
    def read(m, ea, w):
        n = m.state.get(ea, 0)
        m.state[ea] = n + 1
        return script.get(n, 0)
    return read


def slave(name, slot, script, pending, entry=0, check=0, arg=0, sp=0, gp=0, magic=MAGIC, table=None, f0=0, note=""):
    dev = {SLOT: slot, BITS_LO: bits(script), SEL: 5 << 32, BLK: magic, BLK + 8: pending, BLK + 16: entry, BLK + 24: check,
           BLK + 32: arg, BLK + 40: sp, BLK + 48: gp}
    if table is not None:
        dev[0x9600_0000_020D_F210 + (5 << 33) + (slot << 2)] = table
    stubs = {0x4438: Stub(ret=stop_on_second, args=0), ENTRY_OFF: Stub(ret=0, args=1), 0x5608: Stub(stop=True, args=3)}
    add(Scenario(name="misc_h5.slave_wait_and_run.%s" % name, function=0x4474, ret_bits=0, dev=dev, regs={"f0": f0}, fout=(0,),
                 budget=3_000_000, stubs=stubs, note=note))


ENTRY = FLASH + ENTRY_OFF
NOT = ~ENTRY & M64
slave("bit_no_request", 0, {2: 1 << 10}, [0], note="the processor's bit with an empty block: progress 0x46, then the loop starts again")
slave("bit_request", 0, {2: 1 << 10}, [1], ENTRY, NOT, 0x1234, note="a request with no stack or gp: the entry runs and the loop restarts")
slave("bit_request_stack", 1, {0: 1 << 11}, [1], ENTRY, NOT, 0x99, BUF + 0x8000, 0x7777, note="a request with a stack and gp that replace the current ones")
slave("request_after_wait", 1, {}, [1, 1], ENTRY, NOT, 0x55, 0, 0x4321, note="no bit in 20000 polls; the block's pending word ends the wait")
slave("bad_check", 0, {1: 1 << 10}, [1], ENTRY, 0x1234, note="the complement is wrong: the request is dropped and the loop restarts")
slave("bad_magic", 0, {1: 1 << 10}, [1], ENTRY, NOT, magic=MAGIC ^ 1, note="the block's magic changed: the loop restarts")
slave("slot_2", 2, {1: 1 << 10}, [1], ENTRY, NOT, 7, note="processor 2 uses bit 10 like processor 0")
slave("slot_3", 3, {1: 1 << 11}, [1], ENTRY, NOT, 8, note="processor 3 uses bit 11")

# the console entry: after 20000 polls with nothing, bits slot+16 and slot+14 and a table word of 3 report the debug monitor
POLLS = 20000
slave("pod_enter", 1, {POLLS: 1 << 17, POLLS + 1: 1 << 15}, [0], table=3, f0=0x10, note="both bits and the word 3: $f0 gets bit 15 and 0x5608 is called")
slave("pod_enter_slot_2", 2, {POLLS: 1 << 16, POLLS + 1: 1 << 14}, [0], table=3, f0=0x1, note="slot 2 tests bits 16 and 14")
slave("pod_word_other", 1, {POLLS: 1 << 17, POLLS + 1: 1 << 15, POLLS + 2: 1 << 11}, [0, 1], table=2,
      note="the word is not 3: the loop goes on and the next poll finds the bit")
slave("pod_first_bit_clear", 1, {POLLS + 1: 1 << 11}, [0, 1], table=3, note="bit 17 clear: no second test, no report")
slave("pod_second_bit_clear", 1, {POLLS: 1 << 17, POLLS + 2: 1 << 11}, [0, 1], table=3, note="bit 15 clear: no table read, no report")
slave("pod_wait_blk", 0, {POLLS: 1 << 16, POLLS + 1: 1 << 14, POLLS + 2: 1 << 10}, [0, 0, 1], table=1, note="a second round of progress codes: the word is read, not 3")


# ---- 0x4854: post a request to one processor
for i, (node, cpu) in enumerate([(0, 0), (3, 1), (5, 2), (0x7F, 3)]):
    add(Scenario(name="misc_h5.launch_slave_task.%d" % i, function=0x4854, args=(node, cpu, ENTRY, 0x1234 + i, BUF + 0x400 * i, 0x5000 + i),
                 stubs={0x43F0: Stub(ret=BLK, args=2)},
                 note="entry, its complement, argument, stack, gp and the pending word go to the block; the doorbell in the node's window"))
add(Scenario(name="misc_h5.launch_slave_task.big", function=0x4854, args=(2, 0xFFFF_FFFF_FFFF_FFFE, M64, M64, M64, M64),
             stubs={0x43F0: Stub(ret=BLK, args=2)}, note="bit 1 of cpu set and bit 0 clear; all-ones values"))

# ---- 0x48d8: wait for the request to finish
for i, (pending, tries, why) in enumerate([([0], 5, "already done"), ([1, 0], 5, "done after one round"), ([1, 1, 1], 3, "out of rounds"),
                                            ([1], 1, "one round"), ([1, 1, 0], 9, "done after two")]):
    add(Scenario(name="misc_h5.wait_for_slave_task.%d" % i, function=0x48D8, args=(i, i & 3, tries), dev={BLK + 8: pending}, budget=500_000,
                 stubs={0x43F0: Stub(ret=BLK, args=2)}, note="the pending word polled between 10001-count busy loops: " + why))

# ---- 0x491c: the state of the request
for i, (taken, pending) in enumerate([(5, 0), (0, 1), (0, 0), (1 << 63, 1)]):
    add(Scenario(name="misc_h5.slave_task_state.%d" % i, function=0x491C, args=(i, 1), dev={BLK + 24: taken, BLK + 8: pending},
                 stubs={0x43F0: Stub(ret=BLK, args=2)}, note="1 when the check word is set, else 2 when pending, else 0"))


# ---- 0x202a8: the remote PROM update command. Every callee is a stub; the table of pointers it reads is in the global pointer table.
POOL = FLASH + 0x76FA8
SENTINEL = 0x7FFF
MODE_PTR = BUF + 0x10                 # the file mode word the command checks
ARGS = BUF + 0x400                    # the argument cursor: a pointer to the mode word at +8
ARG_MODE = BUF + 0x410
TEMPLATE = BUF + 0x800
CELLS = BUF + 0x3000                  # one cell per compared setting
# (record offset, width, gp slot): the settings the command compares with the current ones
FIELDS = [(8, 4, -32696), (12, 4, -32600), (16, 8, -32592), (24, 8, -32584), (32, 8, -32576), (40, 8, -32568), (48, 4, -32560),
          (52, 4, -32744), (56, 4, -32552), (68, 4, -32736), (80, 4, -32544)]
TPL = bytes((i * 37 + 11) & 0xFF for i in range(80))
WIN_A, WIN_B, WIN_C = 0x9200_0000_0100_0000, 0x9200_0000_0200_0000, 0x9200_0000_0300_0000
ENTRY_TASK = FLASH + 0x1EF10


EXTRA = {4384: 1, 9576: 1, 9616: 1, 9704: 1, 9736: 1, 9808: 1}      # the arguments each format takes beyond itself


def pool_view(m, a):
    n = EXTRA.get(a[0] - POOL, 0)
    return (a[0] - POOL,) + tuple(x - POOL if POOL <= x < POOL + 0x4000 else x for x in a[1:1 + n])


def update(name, nodes, flags=0, mode=0, mode_reads=None, size=0x1000, sp_ok=True, valid=None, prompt=0, edited=True, differ=None, answer=b"y",
           answered=1, config=0, local=99, note="", sp_value=0x1000):
    """One run: `nodes` are the words popped (the sentinel ends them); `differ` is the index of a setting that differs from the record's."""
    sentinel_pops = list(nodes) + [SENTINEL]
    init = [(ARGS + 8, ARG_MODE.to_bytes(8, "big")), (ARG_MODE, mode.to_bytes(4, "big")), (TEMPLATE, TPL)]
    slots = {-32712: SENTINEL, -31608: POOL, -32624: MODE_PTR, -31592: 0x300000 + size, -31584: 0x300000, -32704: sp_value,
             -32680: WIN_A, -32536: WIN_B, -32528: WIN_C, -31544: ENTRY_TASK, -32520: 0x1000, -32512: 0x2000}
    for i, (off, w, slot) in enumerate(FIELDS):
        cell = CELLS + 0x20 * i
        val = TPL[off - 8:off - 8 + w] if slot != -32696 else b""
        if i == differ:
            val = bytes((b ^ 0xFF) for b in val)
        slots[slot] = TEMPLATE if slot == -32696 else cell
        if slot != -32696:
            init.append((cell, val))
    if differ == 0:
        init.append((TEMPLATE, bytes(b ^ 0xFF for b in TPL[:4]) + TPL[4:]))
    dev = {}
    if mode_reads is not None:
        slots[-32624] = BLK + 0x100
        dev[BLK + 0x100] = mode_reads
    else:
        init.append((MODE_PTR, (0x8000).to_bytes(8, "big")))
    stubs = {
        0x3D28C: Stub(ret=sentinel_pops, args=1, view=lambda m, a: ()),
        0x201EC: Stub(ret=valid if valid is not None else 1, args=1),
        0x1F528: Stub(ret=prompt, args=2, view=lambda m, a: (a[0], a[1] - a[1] % 88 if edited else 0)),
        0x64BE8: Stub(ret=lambda m, a: m.model.write(a[0], bytes(m.model.read(a[1], a[2]))) or 0, args=3),
        0x1F4DC: Stub(ret=config, args=2),
        0x1F3A0: Stub(ret=0, args=2),
        0x1F32C: Stub(ret=0, args=2),
        0x43968: Stub(ret=lambda m, a: m.model.write(a[0], answer + b"\0") or answered, args=2, view=lambda m, a: (a[1],)),
        0x6B5D0: Stub(ret=local, args=0),
        0x3B18: Stub(ret=0x800 if False else 0x2000, args=0),
        0x1EF08: Stub(ret=0, args=1), 0x1EE7C: Stub(ret=0, args=4), 0x1EE3C: Stub(ret=0, args=1),
        0x1EF10: Stub(ret=0, args=2), 0x680CC: Stub(ret=0, args=3, view=pool_view),
    }
    add(Scenario(name="misc_h5.update_remote_proms_command.%s" % name, function=0x202A8, args=(ARGS, flags), ram=RAM, regs={"gp": GP},
                 init=init + [(GP + k, v.to_bytes(8, "big")) for k, v in slots.items()], dev=dev, stubs=stubs, ret_bits=0, note=note))


update("directory", [3], mode_reads=[0x4000, 0x4000], note="a directory: the type text and nothing more")
update("regular_file", [3], mode_reads=[0x4000, 0x8000, 0x8000], note="the second read is a regular file: the other text")
update("other_type", [3], mode_reads=[0x4000, 0x2000, 0x1000], note="any other type: the third text")
update("too_big", [3], size=0x200001, note="an image over 2 MiB is refused")
update("exactly_2m", [3], size=0x200000, mode=1, note="2 MiB is accepted")
update("low_stack", [], sp_value=0x4000, note="no mode word and a stack below the limit")
update("no_mode_word", [], note="no mode word, enough stack: the note, then no nodes and mode 0 end the command")
update("node_dead", [3, 4], valid=[1, 0], note="the second node does not answer")
update("one_node_current", [3], note="one node, current settings: no listing, no question, the direct update")
update("one_node_changed", [3], differ=5, note="a setting differs: it is listed and 'y' lets the update go on")
update("one_node_first_setting", [3], differ=0, answer=b"Y", note="the first word differs; 'Y' is accepted too")
update("changed_no", [3], differ=2, answer=b"n", note="another answer ends the command")
update("changed_no_answer", [3], differ=10, answered=0, note="no answer line ends the command")
update("local_node", [3, 7], local=7, note="the local node cannot be updated: the second record's check")
update("read_config_fails", [3, 4], config=5, mode=2, note="no description when the record read fails")
update("prompt_ok", [3], flags=1, prompt=0, note="the settings are prompted for")
update("prompt_fails", [3, 4], flags=1, prompt=-1, note="a prompt that fails ends the command")
update("many_mode_1", [3, 4, 5], mode=1, differ=3, note="several nodes, mode 1: tasks on stacks of one area")
update("many_mode_2", [3, 4], mode=2, note="mode 2 builds the same way")
update("many_mode_0", [3, 4, 5], mode=0, note="mode 0 with several nodes: only the message")
update("many_mode_3", [3, 4], mode=3, note="another mode: the task list comes from the frame word the code never sets")
update("negative_node", [0xFFFF_FF85, 0x12345], mode=1, note="halfword node numbers are sign-extended")
update("more_than_32", list(range(1, 36)), mode=1, note="only the first 32 words are kept")
