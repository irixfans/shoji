# IP27 base I/O PROM 6.156, work package a: the monitor's start-up to its first console word (slice 1, offsets 0x140 to 0x7eba8)

Written from the nested copy of the monitor in the 6.156 CPU PROM (`ip27prom.bin` of the container `0dbd5d5f...`, the 741,486-byte ELF at `0xc000000011c00000`, built 11:05:48 AM Nov 18, 2003) and the stock request trace of slice 1 (record 1, the first instruction, to record 348,313, the `E` of `DONE`). Offsets are from the load address. Ratings are the six of QEMU's SGI manual pages: **observed** is what the stock run does at that address, **inferred** a reading of the instructions. Nothing was read from a real machine, and nothing from IRIX source. The names are ours.

The CPU PROM jumps to the monitor's first instruction at `0xa800000001c00140` (the image's physical address through the uncached `xkphys` alias), runs it there until the TLB maps the image at `0xc000000011c00000`, and the monitor's first word on the console, `DONE`, finishes the CPU PROM's `Loading BASEIO prom ......` line. The run to it is 573,486 instructions and 348,313 records: 35 device requests, 18 CP0 writes and 348,139 RAM stores, of which the memory clear below makes nearly all.

Fourteen routines are SGI's instruction sequences in assembly, laid at SGI's addresses so the rebuilt bytes equal SGI's; their callers, frames and delay slots are SGI's. The four Rust routines are the leaves that fit their ranges. The 0x7bb44 wrapper is SGI's: Rust came out 8 bytes over its 32.

| Address | Behaviour | Grade |
|---|---|---|
| 0x140 | `(a0)`: the entry. Keeps `a0`, reads the node number (0x7e8cc), reads the word at +0x90 of the node's flash window (`0x10030000090`, a flag), writes 0x55 to the Hub register at `0x20001a200a0` and 0xaa to the one at `0x20001a200c0` (with the flag clear the first is at +0x50 and the second 8 bytes on), reads the node number again, sets the TLB (0x854), writes 2 to the Hub register at `0x20001000028`, takes a stack (0x7b4), clears a register block (0x2b0) and the memory past the image (0x650) and jumps to the main routine (0x7cd2c) with `a0`. It runs at the uncached alias | observed |
| 0x2b0 | `()`: stores zero to seven doublewords of the Hub register block at `0x9200000001210000`, at offsets 0, 0x10, 0x18, 0x20, 0x28, 0x30 and 0x38. Rust | observed |
| 0x650 | `()`: clears the memory from the image's end (`0xb506e`) to its memory size (`0x35cbe0`), a byte at a time to an 8-byte boundary and then in 64-byte blocks of doublewords, through the address conversion 0x7bb64; stores the word `0xfeeddead` at `0xc000000011f5cb30` and the stack pointer at `0xc000000011ecf948`; returns with `sp` 4,128 bytes lower than it entered. It keeps its return address in `s2` | observed |
| 0x7b4 | `() -> sp`: `0xc000000011c9d3b0 + 0x4000 - 16`, the start-up stack pointer. Rust | observed |
| 0x7f0 | `(index, vpn, mask, lo0, lo1)`: one TLB entry: EntryHi from `vpn` and the bits of `mask` above bit 14, EntryLo0 and 1, Index, then `tlbwi` | observed |
| 0x854 | `(node)`: when the address of its own link position lies in the mapped range (top byte 0xc0), sets the page mask to 16 MB and writes three TLB entries (indices 59, 58 and 57, by 0x7f0) for the image's memory; it keeps its return address in `s0` and returns through it. Entered with the uncached alias in `ra` | observed |
| 0x33ec | `() -> flag`: 0 when the words at +112 of the monitor's global block and at +15792 of its second block are both 0, else the answer of 0x66cb8 on 1 | inferred |
| 0x3460 | `(c)`: one console byte: to the second console path (0x33c0) when 0x33ec is nonzero, else to the UART writer (0x172a0) | inferred |
| 0xf494 | `(put, fmt, args)`: the format core of printf: walks `fmt`, calls `put` for each output byte and the number and string writers for each conversion | inferred |
| 0x11ba4 | `()`: flushes the console's buffered output for this processor through 0x6fc98 and 0x3460, indexed by the processor number of 0x771ac | inferred |
| 0x172a0 | `(c)`: one byte to the console UART: on first use finds the UART's address from the node number and a table, waits for the line status register's bit 5, stores the byte, and waits 250 microseconds (0x7bb44) per poll before the first poll | observed (the `DONE` is written here) |
| 0x6fc98 | `(c)`: one console character with newline and tab handling: a newline goes out as carriage return and newline, a tab to the next multiple of 8 columns; it counts columns per processor | inferred |
| 0x7bb44 | `(us)`: waits `us` microseconds, taken as 32 bits, through 0x7eba8. SGI's instructions | observed |
| 0x7bb64 | `(addr) -> addr`: an address below `0xc000000000000000` keeps its low 40 bits; one in the monitor's range gets this node's number (0x7e8cc) in bits 32 and up; any other is reported (0x6d440) | inferred |
| 0x7cd2c | `(a0)`: the main routine. Its first act is the printf of `DONE` (the string at `0x84408`), then the start-up calls in order; slice 1 ends inside that printf | observed (the printf) |
| 0x7d41c | `(fmt, ...)`: printf: saves its argument registers in a 336-byte frame, takes this processor's output state, runs the format core with the console writer and flushes | observed |
| 0x7e8cc | `() -> node`: bits 16 to 8 of the Hub register at `0x9200000001600000`. Rust | observed |
| 0x7eba8 | `(us) -> counter`: reads the real-time counter at `0x9200000001030100`, adds `10 * us / 8` ticks to it and reads again until the counter reaches that deadline; gives the last reading. Rust | observed |

What the run shows: the first device request is the node register read, the first write the 0x55 above, and the memory clear is the bulk of the rest. The harness (`scenarios_io6.py`) runs each routine on seeded inputs against SGI's bytes. For the 14 whose bytes equal SGI's it shows only that they run to their end on those inputs; the four Rust routines are compared event for event and the mutation check changes each immediate in turn. The harness found one error in the Rust, the stack constant of 0x7b4 (it had a wrong base word), before the stock comparison did.

Not read: the paths no slice-1 capture takes (a UART address already stored, the other node numbers, the failure message of 0x7bb64). The two builds differ: the card's copy (`io6prom.img`, 11:26:28) has the same routines at other addresses, paired in `origint/baseio/map.txt`, and its slice 1 has not been rebuilt.
