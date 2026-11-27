# IP30 PROM 4.17, work package d: compiled leaf routines (device accesses, Config readers, strings, checksum, digit value)

Written from the shipped 4.17 image (sha256 `ee4722ca...`) and the first-slice stock trace on QEMU's `octane`. Grades: established (the instructions
were read), observed (the stock run did it on the model). Addresses are flash offsets; device addresses are the uncached xkphys view
(`0x9000000000000000 + physical`) the compiled code uses.

| Address | Behaviour | Grade |
|---|---|---|
| 0x524d4 | the main PROM's copy of `0x14788` (work package b): bit 5 of the word at physical `0x1f000104` as 0 or 1 | established; observed |
| 0x5818c | the main PROM's copy of `0x177cc`: the 64-bit register at `0xaff50000` | established; observed |
| 0x52b3c | `(p)`: zeroes the words at `p + 644` and `p + 652` | established; observed |
| 0x80a28 | `(p)`: zeroes the doubleword at `p`, the word at `p + 1800`, and stores `p + 512` in the doubleword at `p + 1792` | established; observed |
| 0x52e70, 0x52e8c | `(base, offset)`: read, and `(base, offset, value)`: write, the word at `base + (offset & ~3)` with the offset taken as an unsigned 32-bit value | established; observed |
| 0x53ed4 | reads the word at physical `0x1f600028`, clears bits 18:15, sets bit 18, writes it back and returns the old value | established; observed |
| 0x53f0c | `(v)`: writes 14 to the byte at physical `0x1f6a0000`, reads the byte at `0x1f6c0000` (returned), writes `v` to the word at `0x1f600028`; the caller passes `0x53ed4`'s old value, restoring the register | established; observed |
| 0x5c09c | bits 31:28 of the word at physical `0x18000004` | established; observed |
| 0x6aac4 | `(p, slot, field)`: unless `p` is null, replaces bits 22:18 of the word at `p + 64 * (slot & 7) + 268` with `field << 18` (the shifted value is not masked) | established; observed |
| 0x6b098 | `(p, slot)`: 1 if bit 5 of the word at `s + 316` and bit 31 of the word at `s + 276` are both set, where `s = p + 64 * (slot & 7)`, else 0 | established; observed |
| 0x4add0, 0x4adf0, 0x4ae14 | Config field readers: secondary cache `512 KiB << Config[18:16]`, primary instruction cache `4 KiB << Config[31:29]`, primary data cache `4 KiB << Config[28:26]` (the same values as `0x16ec0`, `0x16ee0`, `0x16f04` of work package a) | established; observed |
| 0x8f98c | string length | established; observed |
| 0x8fad4 | `(s, c)`: the address of the first byte of `s` equal to the whole register `c`, 0 if the string ends first | established; observed |
| 0x8f888 | `(dst, src)`: appends `src` and its NUL to `dst`, returns `dst` | established; observed |
| 0x8fa18 | `(hay, needle)`: the address of the first occurrence of `needle`; `hay` if `needle` is null or empty; 0 if there is none | established; observed |
| 0x18558, 0x88100 | `(p, n, init)`: the one's-complement sum of `n` bytes at `p` from `init` folded to 16 bits; an odd first address adds its first byte unshifted, an odd last byte is added as the high half; `n == 0` returns `init` unfolded. `0x18558` is the boot stage's copy, `0x88100` the main PROM's | established; observed |
| 0x8e568 | `(c, hex)`: `c - 48` if the character table at `0x9fcd5a38` (class byte at `c + 1`) has bit 2 set; else 999999 unless `hex` is nonzero, when `A`-`F` and `a`-`f` give 10 to 15 | established; observed |

The rebuild ([ip30/prom/src/pk_d.rs](../../../ip30/prom/src/pk_d.rs)) is Rust for the register routines, the Config readers and the string routines and
assembly (SGI's instructions) where Rust's version was longer than the function: the compiler leaves a return's delay slot empty (`0x524d4`,
`0x5818c`, `0x53f0c`, `0x52e70`, `0x52e8c`, `0x6aac4`, `0x8fad4`) and its checksum was twelve bytes over (`0x18558`, `0x88100`). Rust's versions use fewer instructions and
leave `at` alone; the harness (`tools/ip27prom-diff/scenarios_ip30.py`) compares their device requests, stores and results with SGI's on scripted inputs.
The first harness scenario of `0x53ed4` ignored its result; the model's run showed the caller passes it on, so its scenarios now compare it.
