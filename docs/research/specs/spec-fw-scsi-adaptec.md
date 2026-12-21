# O2 PROM `firmware` segment (4.18): the Adaptec AIC-7880 SCSI driver

Reviewed against the shipped segment only; no chips-repository page covers these routines.

Trace and emulator results are model behaviour, not hardware.

Written from the shipped 4.18 `firmware` segment (flat image loaded at `0x81000000`), from the stock request trace of it on
QEMU's `o2` (R10000 offering, console=d and console=g, AutoLoad=No) up to the first `Option? `, and from stock routines run
under Unicorn. Addresses are run-time addresses. Grades: **established** = read in the instructions and either seen in the
trace or reproduced by running the stock routine under an emulator against the same inputs as the rebuild; **observed** =
seen in the trace only; **inferred** = what a register, value, flag or name means; **not run** = read in the instructions,
never executed by the stock boot. 4.8's `firmware` segment was not checked.

Rebuilt in `ip32/prom/firmware/src/scsi_adaptec{,_phases,_negotiate,_ext,_regs,_text}.rs`; the range write-back the
request-sense routine calls is `cpu::cache_range_op_a`. The check is a comparison of the stock routines with the rebuilt ones
under Unicorn (`tests/record/adaptec_compare.py`, see "Checking").

## Who calls what (established, by call sites and the trace)

The installer table holds the driver's early-init routine (`0x81019170`), which registers two driver records with the PCI
layer: the integral controller and the optional PCI card, both Adaptec (vendor `0x9004`, devices `0x8078` and `0x8178`).
The PCI start-up (see the PCI spec) calls the attach routine (`0x810192cc`) for each chip it finds; attach resets the chip,
loads and verifies the sequencer program, builds the queue block and scans the bus. The SCSI glue and the disk and tape
routines reach the driver through four entry points: allocate a sub-channel (`0x810194e4`), free it (`0x8101963c`), submit a
command and wait (`0x81019750`) and the inquiry routine (`0x8101992c`). A command is always polled: nothing enables the
chip's interrupt line, and the poll loop (`0x81019c44`) pauses the sequencer, reads its interrupt status and calls the handlers
an interrupt would.

The stock boot to the menu reaches registration, attach, the polled submit, the chip and bus resets, the scatter-gather
mapping and the target scan, with no target present. It never reaches the negotiation, the message handlers, the target abort,
the request-sense routine or the abort routine; those are "not run" below.

## The chip window (established, trace)

The chip is an AIC-7880 on the MACE PCI bus, a little-endian device behind a big-endian bus. The driver reaches register `r`
of the chip's public map at byte offset `r ^ 3`, one byte per access. Three small stock routines make the access: the swap of
a register number (`0x810256d0`), a byte read (`0x81025860`) and a byte write (`0x81025868`). Two per-target tables are found by
swapping a base, adding the target and swapping again: the SCSI rate bytes (registers `0x20` + target) and the slot bytes
that say which SCB a target's slot holds (registers `0x46` + target).

The registers the code touches, by register number: `0x00` control and `0x03` bus signals (read for the bus phase in bits
5 to 7), `0x01` and `0x02` transfer control, `0x04` the rate, `0x06` the data latch, `0x08` to `0x0a` the transfer counter,
`0x0b` and `0x0c` status and its clear, `0x10` and `0x11` the interrupt masks, `0x12` the bus data, `0x30` and `0x31` the
fast-20 mask, `0x3a` and `0x3b` the selected and selecting target, `0x3c` the byte the sequencer leaves for the driver, `0x60`
to `0x63` sequencer control, RAM and address, `0x87` host control (bit 2 pauses the sequencer), `0x90` the SCB pointer,
`0x91` the interrupt status and `0x92` its clear, `0x93` the data FIFO control, `0x9a` the SCB counter, `0x9b` and `0x9c` the
queue-in FIFO and its count, `0xa1` and `0xad` two bits the abort routines test and set. The names are the public AIC-7xxx
register map's (inferred); offsets, widths, order and values are established. An agreed rate is written to the target's rate
byte and to the rate register `0x04`.

## Records (established, from the code that reads and writes them; meanings of flags inferred)

All are big-endian words at fixed offsets; the layouts are in `scsi_adaptec_regs.rs`.

- Adapter record, `0x638` bytes, one per controller (a table of ten pointers at `0x81061d30`): number, host id, flags, the
  configuration record, the chip window, the PCI handle, the command timeout, the active request, then tables of request
  pointers, command blocks and inquiry buffers per target and unit.
- Configuration record, `0x6c` bytes: the chip window at `+4`; flags at `+0x10` to `+0x12` (bit 6 of `+0x12` selects the
  fast-20 period table, bit 7 is tested with the block's wide flag); the host id; the number of targets; the SCSI option
  byte of each target from `+0x24` (bit 0 asks for synchronous, bit 7 for wide, bits 4 to 6 the period step, bit 6 one
  more tick); the wide and synchronous masks at `+0x34` and `+0x36`; the queue block at `+0x38`; the SCB count at `+0x46`.
- Queue block, `0xe8` bytes: the SCB pointer array the chip reads, the queue-out array (256 bytes the chip fills with finished
  SCB numbers, `0xff` when free), a ring offset byte at `+0x17`, the count of finished SCBs at `+0x1a`, the command blocks
  by SCB number from `+0x1c`, the free list, the done list from `+0x6c`, and the hook words `+0xc4` to `+0xe4`.
- Command block, `0x58` bytes: the `0x20` bytes at `+0xc` (what the chip reads) and the CDB copy at `+0x3c` are written back
  to memory before the block is handed over. The driver's fields: the configuration at `+4`; a kind byte at `+8` (0 and 2
  for an ordinary command, 4 for one that must renegotiate) and, as a bit of the word at `+8`, "request sense wanted"
  (`0x100`); the state at `+9`; a flag byte at `+0xa` whose bit 6 means a negotiation message is under way; the
  working state at `+0xb` (`0x44` aborted, `0x41` ignored by the abort, `2` and `8` the request-sense steps); the target and
  unit at `+0xf`; the sequencer's status at `+0x1b` and `+0x28`; the negotiation message at `+0x48` to `+0x4c`.
- Request, `0x4c` bytes: the CDB, its length, the data descriptor, the completion routine, the timeout and the status words
  the SCSI layer reads back. The data descriptor is `0x58` bytes.

## The hook table (established, from the table the early-init builds)

Seven words at `+0xc4` to `+0xe4` of the queue block hold code addresses the driver calls through. `+0xc8` is a routine that
returns 1, `+0xd0` the abort routine (`0x8101e028`), `+0xd4` the SCB select, `+0xd8` the same select by index, `+0xdc` the
request-sense routine, `+0xe0` the enqueue routine and `+0xe4` the routine that starts a command. `+0xc4` and `+0xcc` stay
zero. The rebuild stores the address of a small wrapper for each, since a Rust routine's call shape is not SGI's; the wrapper
makes the same call.

## Sequencer interrupts (established, from the dispatcher at `0x81024688`)

On an abnormal interrupt the dispatcher takes the high nibble of the interrupt status, or `0x80` when no SCB is selected, and
calls:

| Code | Routine | Meaning (inferred) |
|---|---|---|
| `0x00` | `Ph_Negotiate` (`0x8101bcd0`) | start negotiating with the target |
| `0x10` | `0x8101b424` | the target is in message-in after a message-out |
| `0x20` | `0x8101ba4c` | the target wants a message-out |
| `0x30` | `0x8101b2a0` | the data phase ended: take the residual |
| `0x40` | `Ph_HandleMsgi` (`0x8101cc5c`) | a message came in |
| `0x50` | `0x8101b6e0` | the command finished: take the status |
| `0x60` | `0x8101b654` | the bus is in trouble: reset it |
| `0x70` | `Ph_ExtMsgi` (`0x8101c378`) | an extended message came in |
| `0x80`, `0x90` | `Ph_TargetAbort` (`0x8101b860`) | the target aborted, or no SCB is known |

Interrupt bits for a SCSI event (selection time-out, bus free, a bus reset) go to `adp_int_selto`, `Ph_IntFree` and the
reset handler; bit 3 is a chip break.

## The negotiation and message routines (established by the comparison, not run by the stock boot)

The negotiation message is kept in the block at `+0x48`: byte 0 is 1 (`0xff` marks "send it when the target asks"), byte 1
the length, byte 2 the code (1 a synchronous request, length 3; 3 a wide request, length 2), bytes 3 and 4 the arguments
(period and offset; or the width). A target number is the high nibble of the block's target byte. `0x8f` in a target's rate
byte means "negotiate before the next command" (`Ph_SetNeedNego`, `0x8101bc64`, writes it, and says so when debugging is on).
The period is `4 * step + 12` when the controller is fast-20 capable and `6 * step + 25` otherwise, plus one in that case when
bit 6 of the option is set, where step is bits 4 to 6 of the target's option byte.

- `Ph_Negotiate`: sets the sequencer's restart address to 2, then looks at the bus phase. If it is not the message-out phase
  (`0xa0`) it clears the target's rate byte and rate register and calls `0x8101d458`. If the rate byte is not `0x8f` it hands
  over to `0x8101ba4c`. Otherwise it clears the rate byte, calls `0x8101d458`, builds the message from the option byte, and starts
  `Ph_SyncNego` for a synchronous option or `Ph_WideNego` (width 1) for a wide one; an option with neither bit does nothing.
  A synchronous message carries offset 15 when the target's bit in the synchronous mask is set, else 0.
- `0x8101d458`: when the block's code is 1, clears the target's bit of the fast-20 mask and bit 5 of the control register `0x01`.
- `0x8101bf20`: the offset bits of the rate byte for a period: `0x10` below 17 and for 26 to 31, `0x20` for 17 to 20 and 32 to
  37, then `0x30` to `0x70` for the next ranges up, and 0 for 12 and for 21 to 25.
- `Ph_SyncNego` and `Ph_WideNego`: send the request with `0x8101ca30` and read the answer. If the phase after sending is not
  message-in (`0xe0`) they log it at level 4. Message 1 (an extended message) as the answer sets the block's flag bit and returns.
  Message 7 (reject) in `Ph_SyncNego` clears the target's rate byte and rate register (keeping bit 7), calls `0x8101d458`,
  sets the period to 70 and logs the fast-20 map. In `Ph_WideNego` a reject starts a synchronous request when the option's bit 0
  is set (after a message-out phase handshake), else acknowledges and lets the phase go.
- `0x8101ca30`: sends the message one byte at a time to the data latch, waiting for message-out each time; a wrong phase writes
  `0x40` to the status clear register and stops. When all went out and the block's flag bit is set it works out the rate byte (for a synchronous message the
  period's offset bits, the offset argument and the rate byte now in the table, summed; for a wide message `0x80` when the width
  is non-zero), writes it to the table and the rate register, and in either case it sets the flag bit to the opposite of its
  former value, writes the byte after the last one sent to the data latch, and puts the transfer counter back as it found it. Returns the phase the last
  wait saw.
- `Ph_ExtMsgi`: reads the rest of an extended message from the bus data register (the code byte, then up to two argument bytes;
  further ones are read and dropped). If the bus leaves message-in before the end, with the signal byte showing `0xb0`, it
  marks the target to renegotiate (when the block's flag bit is set), sends message byte 9 and returns; any other early
  change of phase resets the bus unless the wait returned `0xff`. A wide request (length 2) clears the target's rate; a width above
  what the controller supports (register `0x1f` non-zero) is clamped and counter-proposed, which this routine refuses with a
  reject; an accepted width of non-zero sets the rate byte to `0x80`, and an option that also asks for synchronous
  starts a synchronous request. A synchronous request (length 3) takes the rate byte as it stands (0 if it is `0x8f`, else
  its bit 7), accepts offset 0 as asynchronous with period 25, clamps the offset to 8 (when bit 7 is set) or 15, answers a period
  shorter than the options allow with a reject (when the block's flag bit is set; otherwise the routine queues its own request
  and raises message-out), and for a period of `0x45` or more sets the offset to 0 and asks for
  message-out. An agreed request is written to the rate byte and register, with the offset bits of `0x8101bf20` added, and the
  fast-20 map updated. The message-out the routine raises is the block's flag bit set and the signal byte `0xf0`.
- `Ph_HandleMsgi`: unless the target is asking for message-out it acts on the message byte: a reject (7) whose sequencer
  argument byte (`0x3c`) has bits `0xa0` set goes to `Ph_TargetAbort`, and any other reject is acknowledged by reading the data
  latch; any other message is acknowledged until the phase changes and then answered with a reject (7) if the target
  moves to message-out, or the bus is reset.
- `0x8101b654`: resets the bus and the channel (printing "Resetting SCSI bus") unless bit 2 of the interrupt status and bit 3 of
  the clear register say the chip has seen the reset already; prints "Restarting sequencer" and restarts the sequencer at 0.
- `Ph_TargetAbort`: returns to message-out. If it finds no SCB it logs, if the block is in state `0x44` it marks it 2, if `0x41`
  it ignores it. Then it asks `0x8101ba20` whether to end the SCB; that routine returns 0 whatever it is given (three
  instructions, established), so the branch that would end the SCB, free its slot and call the done-list routines is never
  taken and the routine falls through to the bus reset and returns 1.
- `0x8101b2a0`: when the opcode is not `0x28`, `0x2a`, 8 or `0xa` it sets the block's state byte to 1 (and its sequencer status to
  0 unless that is 2) and does not mark the SCB status afterwards. By bus phase: in the status phase (`0xc0`) it takes the
  four residual bytes from the chip; in a data phase (bit 7 clear) it sets the residual word to all ones, drives the bus to
  that phase, sets bit 7 of the first transfer register until bit 4 of the status comes, and restores the register. For the four
  opcodes it ends by marking the SCB status `0x12`.
- `0x8101b424`: if the bus is not in message-in it resets it. A message of 3 is acknowledged and restarts the sequencer at
  address 2. Any other message is acknowledged until the phase changes; if the target moves to message-out the routine sends a
  reject (7) and restarts the sequencer at 3, otherwise it resets the bus.
- `0x8101b6e0`: if the block's sequencer status is already 2 it marks the SCB status `0x1b` and takes status 0, otherwise it takes
  the status byte the sequencer left; it ends the block through the done hook (or, when the status is 2 and the block wants
  sense, calls the request-sense hook), sets the target to renegotiate when its option asks, and restarts the sequencer.
- `0x8101ba4c`: raises message-out. If the target is asking for a message (bit 4 of the status) and the block's flag bit is
  set, then with the first message byte `0xff` it marks the message pending (1), sends it with `0x8101ca30` and, if the target
  answered with a reject, clears the rate; otherwise it clears the flag and continues a synchronous exchange (first byte 1) with
  `Ph_SyncNego`, or starts `Ph_Negotiate` when the target's rate byte is `0x8f`. With the flag clear it pulses the control bit and
  sends message byte 5; when the target is not asking it sends byte 8. It waits for the bus to be free of the request bit.
- `Ph_LogFast20Map`: when the block's code is 1, sets the target's bit in the fast-20 mask and bit 5 of the control register
  `0x01` when the period is under `0x19`, clears them otherwise, and prints the mask when debugging is on.

## The Optima queue routines (established by the comparison, not run by the stock boot)

The chip keeps a queue-in FIFO the driver feeds and a queue-out array in memory it fills.

- `0x8101d870` (the start hook): writes the block's physical address into the SCB pointer array at the target's slot, with its
  cache lines written back, then calls `0x8101d904`.
- `0x8101d904`: if the target's slot byte is not `0x7f` it sets it to `0x7f`, writes the old SCB number to the queue-in FIFO and
  repeats a read-and-write of the FIFO as many times as its count less one; then it does the same with the new SCB number.
- `Ph_OptimaCmdComplete` (`0x8101da4c`): the chip finished SCB `n`; `0xff` means none. Otherwise it takes 4 from the ring byte,
  checks the number against the SCB count and that the slot is not empty (logging if not), sets the target to renegotiate for a
  block of kind 4, turns a block in working state 8 into a finished one, and ends the block. It always writes 2 to the
  interrupt clear register. A test of one bit of the word at `+0x18` in this routine compares a sign-extended value with 1 and
  so is never true.
- `OptimaRequestSense` (`0x8101db64`): rewrites the block in place as a six-byte REQUEST SENSE (opcode 3, the allocation length
  from the sense buffer's length), moves the sense buffer's bus address into the data pointer, writes back its cache lines
  (`cpu::cache_range_op_a`), hands the block to the chip with `0x8101d904`, selects its SCB and sets the working state to 8.
- `Ph_OptimaAbortActive` (`0x8101e028`): pauses the sequencer, finds the block's SCB number, removes it from the queue-out ring
  (shifting the entries behind it down) or from the queue-in FIFO, or else tells the chip to drop it by setting a bit in the SCB
  the chip is working on; the block is ended with working state `0x44` and the start hook is called with the SCB number unless
  bit 6 of the first control register is set and the selected target is that SCB. It returns 1 when it ended the block, 0
  when it removed it from a list and 2 when the block was unknown. It prints "Ph_OptimaAbortActive scb 0x%x" first.
- `0x81024eac`: ends a block by its working state: `0x10` and `0x20` with status 4 and working state 2 (`0x10` through the
  done list, `0x20` straight to completion); `0x40` through the abort hook first. Nothing in the image calls it or holds its
  address; the same is true of `0x81019868`, `0x8101cea4` and the small stubs `0x81019914`, `0x8101dc9c`, `0x8101dd28`,
  `0x81025874`.

## The range write-back (`0x810043fc`, established by the comparison; not run)

`cpu::cache_range_op_a(address, length)` takes the cached alias of the range, finds the line bounds from the secondary
cache's line size (or the primary data cache's when there is none), asks the probe in the last table slot whether the first
and last lines are partial (inferred), copies those partial parts a byte at a time through the uncached alias if so, and then
walks the range by the table's data-cache and secondary-cache slots. The probe routine (`0x81004d40`) is a jump through the
table's last slot with the arguments it was given.

## Stock quirks the rebuild keeps

- `Ph_SyncNego` logs its phase failure with a byte of stale stack as the value; the rebuild passes 0.
- `0x8101ba20` and `0x8101ba30` return 0 whatever they are given, so `Ph_TargetAbort`'s "end the SCB" branch is dead. The rebuild
  keeps the branch and the register read before it.
- The current target is a byte (`0x81059624`) in SGI's; the rebuild keeps a word.
- The two debug switches (`0x81059620`, `0x81059d60`) are words nothing in the image sets; the rebuild keeps them as real words,
  so the monitor could write them, as it could SGI's.
- Several routines leave whatever the last register held in the result; callers ignore it, and the rebuild returns 0.
- Debug text the stock code never prints without the switches is rebuilt exactly (the strings are in `scsi_adaptec_text.rs`, each
  with its stock address).

## Checking

Two checks, because the boot reaches only part of the driver.

**Routine by routine under Unicorn** (all 57 routines the boot never reaches or reaches on one path, including the
negotiation, message, abort and Optima routines). The comparison runs a stock routine and the rebuilt one under Unicorn (a MIPS IV
core, big-endian) on the same scripted chip and the same memory, and compares the chip's register accesses in order, the calls
the routine makes to other firmware (console text, the cache and delay routines, the log), the return value and the controller,
queue, blocks and queue-out array afterwards. The chip answers its status registers from a seed and holds what was written
elsewhere; two thirds of the seeds use a bus that mostly passes through the negotiation phases and one in five a target that
rejects. A build with `--features fixture` keeps every routine a symbol and links in the ones nothing calls, so the fixture can
enter each. The sequencer program is committed data (`ip32/prom/data/scsi_adaptec_sequencer.bin`); the comparison still needs the user's stock segment (`promkit unpack`):

```sh
sh ip32/toolchain/build.sh firmware mips-r5000-none OUT fixture
mkdir -p DIR/rec && cp UNPACK/segments/firmware.bin OUT/firmware.elf DIR/ && cp ip32/prom/firmware/tests/record/adaptec_compare.py DIR/rec/
# in the toolchain image, with DIR mounted at /work:
mips-linux-gnu-nm -C -n /work/firmware.elf > /work/firmware.nm
cd /work && python3 -I rec/adaptec_compare.py --seeds 1500        # --only NAME picks routines, --show prints differences
```

Result at this revision, rerun from the commit: 57 routines at 1,500 seeds each, 85,500 scenarios, no difference (1,710 at 30
seeds). A deliberate fault (`0xfb` to `0xf7` in the error-bit clear routine) is caught in all 30 scenarios. The chip answers the
sequencer-pause register as paused whatever was written, so the pause loop's time-out path in `0x8101d1cc` is not entered.
The stock routines reach 64% to 100% of their instructions: `Ph_TargetAbort` 64% (the dead branch above), `0x8101ba4c` 79%,
`0x8101bf20` 83%, `Ph_ExtMsgi` 89%, the other new routines 96% or more.

The first rebuild's routines outside the boot path were found wrong in three places by this comparison, and fixed: `0x8101d458`
cleared bit 5 of the wrong transfer-control register, `0x8101d088` read the wrong register after a phase change, and `0x81024bd0`
handed the done-list routine a null block instead of its own.

**The boot's request stream on QEMU** (the other routines: registration, attach, reset, sequencer download and verify, the
target scan, scatter-gather mapping). The stock 4.18 image and one with the `firmware` segment replaced are run on QEMU's `o2`
(R10000 offering, AutoLoad=No) and every device request, cache and synchronisation instruction, the RAM stores below `0x2000` and
the console bytes are compared in order (`tools/compare/promtrace.py diff`, README). With this driver and the PCI scan rebuilt:

- console=d to the first `Option? `: 1,108,808 requests identical, RAM stores identical, console identical;
- console=g to the idle menu: 1,189,402 requests identical, console identical, the final screendump byte for byte;
- the R5000 offering (ec=3 ep=5, console=d): 329,642 requests identical, RAM stores identical, console identical.

The streams carry traffic to both chip windows (`0x1a001000` and `0x1a002000`). The values read back from the model differ in about 1,200 reads (diagnostic only).
Two things are not compared exactly. The Ethernet installer, still omitted, allocates in stock and not in ours, so the
heap sits at other addresses and the DMA allocations land at other alignments: a cache operation's address, a value written that
points into the heap and the three bytes of the queue block's address written to registers `0x3d`, `0x3e` and `0x57` of each channel
compare as "a heap pointer" (`heap` and `heapbyte` lines of the divergence lists). Everything else, including every other byte
the driver writes to the chip, compares exactly. A deliberate fault in the post-reset interrupt clear (`0x1f` to `0x1e`) was
caught by the same comparison at the first channel's first write.

Not checked: anything with a real target on the bus (the model has none), so the boot's scan finds no device and no command
completes against one; negotiation against hardware; the three small stubs above that do nothing or return a
word.
