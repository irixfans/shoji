# IP35 CPU PROM 6.210, work package x02: cache index operations, bit routines and floating-point register accessors

Written from the shipped 6.210 payload (segment sha256 `55492438...`) and the executed-block lists of slices 1 to 4 (`ip35/prom/executed.d`). Grades and
conventions as in [package a](spec-ip35prom-a.md) and [package u](spec-ip35prom-u.md): established (the instructions were read). None of the 20 routines is
executed in slices 1 to 4, so none is observed; the differential harness alone reaches them, and their callers are not read.

The cache routines address a line through the cached-coherent window of physical memory, `0xa800000000000000` plus the argument (attribute 5 in bits 61:59).
CP0 registers named: 26 (ECC), 28 (TagLo), 29 (TagHi). The secondary-cache operation numbers (`0xb`, `0x7`, `0x1f`, `0x1b`) are the ones package n's tag and data walks use
with the same registers; "store" and "load" below name what the routine does with those registers, not an SGI name.

| Address | Behaviour | Grade |
|---|---|---|
| 0x03404 | `(index, tag)`: writes bits 35:32 of `tag` to CP0 29, then runs cache operation `0xb` (Index Store Tag, secondary) on the line at the window address of `index`. Returns nothing | established |
| 0x03424 | `(index, out)`: runs cache operation `0x7` (Index Load Tag, secondary), reads CP0 29 then CP0 28, and builds a doubleword from the low 32 bits of CP0 28 and, in bits 63:32, CP0 29 masked with `0x8000000f` (bit 31 and bits 3:0). Stores it at `out + 16` and returns it | established |
| 0x03630 | `(index, data)`: writes the low 32 bits of `data` to CP0 29 and CP0 26, then bits 63:32 to CP0 28, then runs cache operation `0x1f` (secondary data) at the window address of `index`. Returns nothing | established |
| 0x03654 | `(index, out)`: runs cache operation `0x1b` (secondary data) at the window address of `index`, and builds a doubleword from CP0 28 in bits 63:32 and CP0 29 in bits 31:0; stores it at `out + 24`, then CP0 26 (sign-extended 32 bits) at `out + 32`. Repeats the operation and the doubleword at the address with bit 3 flipped, stores that at `out + 40` and returns it. The order of reads is CP0 28 then 29 each time | established |
| 0x03894 | three `nop`s that align `0x38a0`. The routine before it ends in a return, and no call to it is known, so it is never entered; entered, it would fall into `0x38a0` | established |
| 0x038d8 | `(v)`: number of set bits of `v`, by clearing the lowest set bit until none is left | established |
| 0x038fc | `(v)`: index of the lowest set bit of `v`, 64 when `v` is 0, by testing one bit at a time under a counter | established |
| 0x03b50 to 0x03bb0 (step `0xc`) | `(value)`: moves `value` to floating-point register 16, 17, 18, 19, 20, 21, 22, 23 and 24 in turn | established |
| 0x03bbc, 0x03bc8, 0x03bd4, 0x03be0 | return floating-point register 14, 15, 16 and 17 | established |

**Rebuild.** All 20 are in [pk_x02.rs](../../../ip35/prom/src/pk_x02.rs); `0x3404` and `0x3630` are assembly, in the order we chose, the rest Rust.
The assembly is the two cache routines whose last instruction is the cache operation: compiled Rust cannot put an `asm!` block in a return's delay slot, so
it costs one more instruction than SGI's slot holds (8 and 9) and overlaps the next function. Both are CP0 and cache operations, the case the owner's ruling allows.
The cache routines `0x3424` and `0x3654` are Rust with `asm!` for the CP0 reads and the cache operation, 15 and 23 instructions against SGI's 16 and 23. `0x38d8` is a loop
of four instructions a trip (SGI's is five). `0x38fc` is `0x38d8` applied to the ones below the lowest set bit (`!v & (v - 1)`; all ones for 0), a call with a frame; it is
the one place the rebuild does not follow SGI's search, because no Rust loop of the search fitted SGI's 12 instructions (13 to 16 were the results). `0x3894` is an empty function, `jr` and
a delay-slot `nop`, with the zero word that follows left from the overlay. Each floating-point accessor is one `dmtc1` or `dmfc1` in `asm!` and retires SGI's three instructions: Rust has no other way to name the floating-point registers on the soft-float target.

The harness (`tools/ip27prom-diff/scenarios_ip35_x02.py`) runs the cache routines on scripted CP0 reads and checks the CP0 write, cache and store order; the bit routines on
twelve to sixteen values each, the pad once, and every accessor on six doublewords. The bit routines and the pad do not keep SGI's instruction count (QEMU's scheduling by it
cannot matter: no stock slice runs them). The pad's scenario leaves the return value out, since SGI's bytes fall into `0x38a0`, which changes `v0`. Unverified: the callers, the
names SGI gave the cache operations, and the machine's behaviour on a real R14000 secondary cache (the harness has none).
