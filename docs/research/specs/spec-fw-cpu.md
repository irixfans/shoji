# O2 PROM `firmware` segment (4.18): start-up, CPU and cache set-up, exception vectors

Reviewed against the shipped segment; the reviewed pages are in the chips repository, platforms/ip32/prom-firmware-*.md (commit 41f1dda3).

Trace and emulator results are model behaviour, not hardware.

Proposed text for `platforms/ip32/prom-firmware-start.md`. Written from the shipped 4.18 firmware segment (sha256
`9cfc303d...`, run-time base `0x81000000`) and the stock request trace on QEMU's `o2` (R10000 offering). A rebuild written
from it makes the same CP0, cache, I/O requests, in the same order, as the stock run from the firmware's first instruction to
the first `Option? ` of the text menu (the requests of the graphics, i2c, PCI, SCSI, ethernet, keyboard and audio code
set aside). Grades: **established** = read in the instructions and seen in the trace; **observed** = seen in the trace.

## Entry (established, 0x81000000..0x810000b8)

`post1` jumps to `0x81000000` with `a0` = the start reason and `a1` = the battery counter byte. The first word branches to
`0x81000048`, which keeps both arguments, zeroes `0x8105ffe0` to `0x813fffc0` through the uncached alias (`0xa105ffe0`;
word stores, 32 bytes at a time), stores 1 at the first-start flag, `0xa1400000` at the pool-top word and 0 at the ISA-ready
flag, sets `sp = 0xa13fc000`, and calls the main sequence with the saved arguments for ever.

## The main sequence (established, 0x81000370)

1. Lamps: read the MACE ISA ring's doubleword at `0x1f310008`, set bits 5:4, clear those named in the argument (`0x30`: both
   lamps go out), write it back.
2. CPU and cache set-up (below).
3. FlushAllCaches (below).
4. Exception vectors (below).
5. Status := Status without bit 22 (BEV).
6. The ISA chips: three read-modify-write steps of bytes of the MACE ISA window (`0x1f3a0007 + n*0x100`): register 0x0a
   `(x & 0xbf | 0x20) | 0x10`; a bus sync (doublewords at `0x14000008`, `0x14000200`, `0x1f310008` read to `$zero`);
   register 0x4b `& 0xfd`, then `| 0x81`; register 0x4a `& 0xfc`; register 0x0a `& 0xef`; the bus sync; the ready flag.
7. The environment (see the env spec), an empty hook, then, when the reason is 0 or is 1 with a second argument other than 1,
   an empty hook and the lamps call again before and after the chain.
8. The chain: an empty hook; the pool of 64 KB uncached tiles at `0xa1100000` and the display initialisation (later stages);
   the services (tables, tree, file table, console, below the list); the video timing (later); the memory size, the memory clear
   from `0x41400000` for size less `0x1400000` bytes, the firmware's three memory descriptors; the power-on message.
9. The five halt vectors: `[firmware vector + 0x1c, 0xc, 0x10, 0x14, 0x18]` := the first stage's flash routines
   `0xbfc015f0, 0xbfc0161c, 0xbfc01648, 0xbfc01674, 0xbfc016a0` (reason codes 2 to 6).
10. Dispatch on the start reason through a table of eight at `0x8104938c`: reasons 0 and 1 run the audio/volume set-up (reads the MACE audio
    doubleword at `0x1f300000`; a codec stops the rebuild), the autoboot check and the maintenance menu, which does not
    return. Reason 7 skips the audio set-up; reason 2 runs the menu only; reasons 3 to 6 take other routines.

Services order (established): exception record init, heap init, console ring init, the vector-table copy, an empty hook, the
print-lock stub, the configuration tree (root, CPU with its caches and FPU and the memory node, the serial ports; the display,
ethernet, audio, keyboard, SCSI and PCI installers are later), the per-CPU stdio state, the three variables DEBUG, VERBOSE
and `_udpcksum` read as numbers, the memory descriptors, the timeout clear, the restart block, the file table, every node's
driver started, the system id, the console opened (ConsoleIn then ConsoleOut), the signals.

## CPU family and caches (established; R10000 seen)

PRId implementation 0x28 is read as 0x23. The family byte (PRId bits 15:8) selects the initialiser: 0x04 has its own at `0x81005cc0`;
0x09 and 0x0e go to the R10000 initialiser at `0x810062b0`; 0x20 to 0x22, 0x23 (R5000), 0x27 (RM7000); anything else prints "Not supported CPU type" and asserts. The
firmware rebuilt here covers 0x09 and 0x0e; the others stop.

R10000 initialiser (reads Config only; no request): primary instruction size `0x1000 << Config[31:29]`, data size
`0x1000 << Config[28:26]`, secondary size `0x80000 << Config[18:16]` (an index above 5 spins). Line sizes: instruction 0x40,
data 0x20, secondary 0x40, except that with Config bit 13 set the secondary line-size word receives the secondary cache
*size* (the code loads 128 in a path that is overwritten before use; kept). Masks are line less one. The flush loops use
half of the data-cache size for the instruction cache, half of the data size for the data cache and half of the secondary
size. The routine table is filled with the R10000's cache operations (index invalidate, fill, tag access, hit operations).

FlushAllCaches runs `cache 0x14` on the uncached alias `0xa1006554`, jumps there, and walks the instruction, data and
secondary caches from the top index down: instruction `cache 0,0(x)`, `cache 0,1(x)`, `cache 0x14,0(x)`; data
`cache 1,0`, `cache 1,1`, `cache 0x14`; secondary `cache 3,0`, `cache 3,1`, `cache 0x14`. The alias address is a `cache`
operand, so the routine sits at its address in the image: **observed** in the model trace.

cache_wb_inval(address, length): an address whose top bits are 5 is meant to complain; the test as built (arithmetic shift
masked with 3) can never be true. Otherwise start := (address & 0x5fffffff) | 0x80000000; a `sync`; one routine call per
instruction-cache line, again per data-cache line after a `sync`, and per secondary line when a secondary cache exists
(**established**).

## Exception vectors (established)

Four stubs are copied to `0x80000000`, `0x80000080`, `0x80000100` and `0x80000180`: each saves `$1` in a save word, loads a
handler address and calls it with `jalr $27,$26`, then `eret`. The general-exception stub reads its handler from the
parameter block word at `0x80001014`, the TLB-miss stub from `0x80001018`; the other two jump to the firmware's own routines.
The handlers' addresses are written to those two words. The copy is flushed with cache_wb_inval over `0x1c0` bytes and the
two words over `0x80`. The per-CPU exception record (0x200 bytes of words plus a 0x2e8-byte register frame) holds the CPU
number, ids for the handler slots, the frame and stack pointers and the magic word `0xadacab`.
The handlers themselves (register save, cause decode, the frame restore) are not rebuilt: they stop.

## Unreached here

Other CPU families' cache set-up (R4000, R46xx, R5000, RM7000 routines at 0x81005770 to 0x81006b0c); the range write-back
variants used by DMA code; the exception handlers; `not run` cache operation stubs.
