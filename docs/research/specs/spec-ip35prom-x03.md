# IP35 CPU PROM 6.210, work package x03: floating-point and coprocessor 0 register readers

Written from the shipped 6.210 payload (segment sha256 `55492438...`). Grades and conventions as in [package a](spec-ip35prom-a.md) and [package u](spec-ip35prom-u.md): established (the instructions were read). None of the 20 routines runs in slices 1 to 4 (`ip35/prom/executed.d`), so no stock capture shows them and the differential harness alone does; their callers are not read.

Each routine takes no argument, touches no memory and no device, and returns one 64-bit register in `v0`. They continue the register accessors of package u: floating-point registers the PROM keeps state in, and the coprocessor 0 move table that starts at `0x3c40`.

| Address | Behaviour | Grade |
|---|---|---|
| 0x03bec, 0x03bf8, 0x03c04, 0x03c10, 0x03c1c, 0x03c28, 0x03c34 | return floating-point register 18, 19, 20, 21, 22, 23 and 24 as a whole doubleword (3 instructions; the read comes before the return, a `nop` fills its delay slot) | established |
| 0x03c70, 0x03c78, 0x03c80, 0x03c88, 0x03c90, 0x03c98, 0x03ca0, 0x03ca8, 0x03cb0, 0x03cb8, 0x03cc0, 0x03cc8 | return coprocessor 0 register 1 to 12 in 64 bits (Random, EntryLo0, EntryLo1, Context, PageMask, Wired, register 7, BadVAddr, Count, EntryHi, Compare, Status), 2 instructions: the read is in the return's delay slot | established |
| 0x03cd8 | returns coprocessor 0 register 14 (EPC) the same way | established |

The coprocessor 0 routines sit eight bytes apart, one per register number. The routine at `0x3c40` (not in this package) takes a register number `n` in `a0` and jumps to `0x3c68 + 8 * n`: register 0 is the last eight bytes of that routine, register 13 (`0x3cd0`) is not in this package.

**Rebuild.** The eight floating-point reads are Rust ([pk_x03.rs](../../../ip35/prom/src/pk_x03.rs)) around one `dmfc1` instruction in `hw.rs`, as the coprocessor 0 helpers there are: Rust cannot name a floating-point register. The compiler emits the read, the return and one `nop`, 12 bytes, as SGI's routine. The 13 coprocessor 0 readers are written in `naked_asm` by hand, one `dmfc0` each: the function's range is eight bytes, and a Rust body (read, return, `nop`) takes twelve and would overwrite the next routine. The build produces the same bytes as the stock image for all 20.

The harness (`tools/ip27prom-diff/scenarios_ip35.py`, 160 scenarios, all identical) sets the one register to each of eight doublewords (zero, one, two, all ones, bit 63 alone, a mixed pattern, `0x10000` and `0xFFFE0000`) and compares the return value, so a read of another register or a 32-bit read would show. Every word of every routine is reached. Unverified: what the callers do with the values, and what the real R14000's registers hold (the harness reads its own model).
