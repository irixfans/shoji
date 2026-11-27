# IP30 PROM 4.17, work package c: Status and cache routines, timed waits, register save and restore, and the call wrappers

Written from the shipped 4.17 image (sha256 `ee4722ca...`, see [work package a](spec-ip30prom-a.md)) and the first-slice stock trace on QEMU's `octane`.
Grades: established (the instructions were read), observed (the stock run did it on the model). Addresses are flash offsets. Registers are
numbered: `$12`-`$15` are `t4`-`t7`. In this package a delay slot, a coprocessor-0 hazard slot, a frame or an instruction count is the behaviour.

| Address | Behaviour | Grade |
|---|---|---|
| 0x53f50 | returns Status | established; observed |
| 0x53f60 | `(new)`: returns Status, then writes `new` to it; a `nop` after each access | established; observed |
| 0x5811c, 0x58130 | one routine with two entries. `0x5811c` sets `a0` to `(Status & 0xffff00ff) \| 0x4001` and falls into `0x58130`, which sets Status to `(Status & 0xffff00ff) \| a0` and returns | established; observed |
| 0x58100 | the write flush: an 8-byte read of `0xb8000000` into `$zero`, a `sync`, Status read twice, returned | established; observed |
| 0x88230 | returns its own return address | established |
| 0x5e494 | `(n)`: `(8n + 0x6fe5d5) / (16n)` in 32-bit signed arithmetic; a zero divisor takes the trap (break code 7) in the return's delay slot | established |
| 0x4b544 | sets Config bits 2:0 to 3 | established |
| 0x6c740 | `(rounds, step)`: a `sync`, then repeats a ten-count spin and `rounds -= step` (the subtract also runs on the last pass) while `rounds > 0` | established; observed |
| 0x6c6c0 | reads HEART's counter at `0xaff20000`, spins 511 rounds of the ten-count loop behind fourteen `nop`s, reads it again, returns the difference | established; observed |
| 0x6c53c | calls `0x6c6c0`, treats 0 as 40, and returns `(r * 5 * 32) >> 10` | established; observed |
| 0x8e47c, 0x8e4b8 | save and restore: `ra`, `sp`, `s8`, `s0`-`s7`, `s8`, `t9` in eleven doublewords at `a0`; restore returns `a1`, or 1 when `a1` is zero | established; observed |
| 0x4b1bc, 0x4b1fc, 0x4b240 | clear the index tags of the primary instruction cache (op 8, 64-byte lines, each touched at its address and the next byte), the data cache (op 9, 32-byte lines, TagHi `0x20000000`) and the secondary cache (op 0xb, 128-byte lines) over `a0 / 2` bytes of the `0xa800000020002000` window, then op 0x14 at the last line | established; observed |
| 0x4b2c8, 0x4b310 | read and write a cache tag by cache selector (0 data, 1 instruction, other secondary) at an address: ops 4, 5, 7 to read (TagLo and TagHi stored at `a2` and `a2 + 4`, ErrCtl read and dropped), ops 8, 9, 0xb to write (TagLo, TagHi from `a2`) | established; observed |
| 0x4b370, 0x4b3b0 | the same for the data-ECC tag ops: 0x18, 0x19, 0x1b to read and 0x1c, 0x1d, 0x1f to write (ErrCtl written from `a3`) | established; observed |
| 0x4b140 | `(addr, len)`: for addresses in the cached xkphys windows and KSEG0, op 0x17 at each 128-byte line of the range and op 0x14 at the last; other addresses return | established; observed |
| 0x4b280 | calls the three cache-size readers and passes each size to its index-clearing routine: instruction (`0x4adf0`, `0x4b1bc`), data (`0x4ae14`, `0x4b1fc`), secondary (`0x4add0`, `0x4b240`) | established; observed |
| 0x33804 | calls `0x4b280`, `0x31e00`, `0x31d70`, `0x31ca0` in turn | established; observed |
| 0x51ab4, 0x6b70c, 0x6cb40, 0x6de58, 0x71414, 0x8eb20, 0x52724, 0x7f818, 0x6b818, 0x6c7dc, 0x6c808, 0x6c848, 0x52cac, 0x74dc4 | wrappers in a 16- or 32-byte frame (see the comments in `pk_c.rs`): one to three calls, some with constants (`0x6c7dc`: 520, 65, 500 through the pointer at `a0`; `0x6c848`: 6, 13, 100; `0x6c808`: (6, 110) or (80, 30); `0x6b70c`: 7; `0x6b818`: a two-byte buffer 0xb2, 0x10 and constants 101 and 2), `0x52cac` clearing bit `a1` of the word at `a0 + 268` before its call, `0x74dc4` clearing a slot word in the PROM's RAM data | established; observed |
| 0x146e0, 0x61c18, 0x61bcc | `(block)`: 1 if the block's first word is `PROM` (0x50524f4d, 36 bytes) or `FPDS` (0x46504453, 24 bytes) and the 16-bit one's-complement sum of the block is all ones, else 0; `0x146e0` sums through `0x18558`, the others through `0x88100` | established; observed |

The rebuild ([ip30/prom/src/pk_c.rs](../../../ip30/prom/src/pk_c.rs)) is assembly with SGI's instruction sequence throughout, each routine assembling to SGI's bytes
except `0x52724` and `0x6de58`, where a constant is built in fewer instructions. What the PROM's data words at `0x9fcc14d0` and `0x9fc6d6ac` hold is not read here.
Which selectors the first slice passes to the tag routines is not recorded. The differential harness has no scenarios for this package: its routines are SGI's bytes, so the model run is the check.
