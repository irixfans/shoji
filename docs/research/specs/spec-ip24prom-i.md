# Indy and Indigo2 PROM (IP24 5.3 Rev B10), work package i: the first 53 routines of the second slice

Written from the shipped IP24 5.3 Rev B10 image (sha256 `333a0b2e...`) and the second-slice stock trace on iris ([notebook](../../notebooks/prom.md)). Grades and address
conventions are [package a's](spec-ip24prom-a.md): established means the instructions were read, and addresses are flash offsets. Slice 2 runs from reset to the System
Maintenance Menu's `Option? ` prompt and executes 393 functions; the 135 of slice 1 were already rebuilt, and these 53 are small ones of the other 258 (none over 0x4c bytes but the idle poll's 0x0ccf4, 0xd8), including the two routines the console's
wait loop calls on its way. What the words in the RAM block at `0xa8740000`-`0xa8748000` mean is not read here, so the routines carry descriptive names only. All 53 run in slice 2.

| Address | Behaviour | Grade |
|---|---|---|
| 0x0bde4, 0x31920, 0x0be04 | return `0x08000000`, 1 and `0x9fc4ca8c` (the address of a constant in the PROM's data) | established |
| 0x0d348 | returns at once | established |
| 0x2c15c, 0x2c1f8, 0x2c228 | `(p, v)` stores `v` at `p + 48` and returns 0; `(p)` returns the word at `p + 40`; `(p)` returns the word at `p + 36` | established |
| 0x2c204 | `(p)`: the word at `p + 44`, or the word at `0xa8743fe0` when `p` is zero | established |
| 0x22000 | `(p)`: `word[p+8] \| (word[p+4] & 0xf) << 5 \| word[p+36] << 9` | established |
| 0x1f230 | `(p)`: bit 7 of the byte that the word at `p + 328` points to | established |
| 0x44a38 | `(a, p)`: zero to the word at `p`, then `a` to the word at `p + 4`, the second store in the return's delay slot | established |
| 0x336a0 | zeroes the word at `0xa8746514` (the flag `0x3371c` tests), the store in the return's delay slot | established |
| 0x33ac0 | zeroes the words at `0xa8746530`, `0xa8746534` and `0xa8746538`, rebuilding the address before each store | established |
| 0x31a64 | zeroes the words at `0xa8745dec`, `0xa8745de8`, `0xa8745df4` and `0xa8745df0`, in that order | established |
| 0x3e6b0 | `(a)`: `a` to `0xa8747384`, then zero to `0xa8747380` | established |
| 0x3dc80 | `(a, b)`: the smaller of two signed words | established |
| 0x0b078 | `(n)`: 0 when `n < 2`, else the smallest `k` with `2^k >= n` (a signed compare, the doubling in 32 bits, so an `n` above `2^30` never ends) | established |
| 0x44bc4 | `(s, c)`: the address of the first byte at or after `s` that equals `c` as a whole word, the terminating NUL included (so `c = 0` finds the end), else 0 | established |
| 0x0ce6c | `(i)`: word `i` of the 20-word table at `0xa8740dd0` (signed compare), 0 when `i` is below 0 or 20 and over | established |
| 0x3e240, 0x3e268 | return Status (CP0 register 12) and Cause (13), with the hazard `nop` words | established |
| 0x3e27c | `(new)`: returns Cause and writes `new` to it | established |
| 0x3e2b0 | `(new)`: returns the floating-point control and status register and writes `new` to it | established |
| 0x04818 | `(a)`: `sp` = `(sp & 0x1fffffff) \| a`: replaces the segment bits of the stack pointer | established |
| 0x04760 | moves `ra` into KSEG0 (`(ra & 0x1fffffff) \| 0x80000000`) and returns through it | established |
| 0x31a00, 0x31a14 | store `a0` at `0(sp)`, the caller's first argument slot, in the return's delay slot | established |
| 0x31a08 | stores `a0` and `a1` at `0(sp)` and `4(sp)` | established |
| 0x42020, 0x48b30 | store `a0` (and `a1`) at `0(sp)` (and `4(sp)`) and return 0 | established |
| 0x31a1c | `(a0, f)`: calls `f(a0)` through `jalr` and returns its result | established |
| 0x31a3c | `(a0, a1)`: calls `0x48b20(a1)` | established |
| 0x3e3c0 | `(a0, a1)`: calls `0x33f70(a0, a1, 0)` | established |
| 0x029a4, 0x38bf0, 0x38d50 | each calls one routine with no argument (`0x118dc`, `0x3bc6c`, `0x43038`) in a 24-byte frame | established |
| 0x38c80 | calls `0x3dd10()` and returns 0 | established |
| 0x118dc | `(a0)`: calls `0x110b0(250, 6, a0)` | established |
| 0x02808, 0x032a4, 0x09a98 | call `0x10c14(0x08740000, 192, 6)`, `0x03578(1, 2, 3000)` and `0x063c0(4, 0x9fc4c094)` | established |
| 0x0cb48, 0x33cc0 | call `0x3df58(0xa8740dd0, 80)` and `0x3df58(0xa8746540, 60)` (clear a block) | established |
| 0x21d10, 0x37b04 | `0x3df58(0xa8742f78, 12)` then a 7 to the byte at `0xa8742f80`; `0x3df58(0xa8746620, 1140)` then zero to the word at `0xa8746a94` | established |
| 0x106d0 | calls `0x0d360(0xa87416b0)` and returns that address | established |
| 0x38d70, 0x4336c | call `0x2c204(0)` and pass its result to `0x38d98` and `0x432f0` | established |
| 0x3bbf8 | `(a0)`: calls `0x0cbc8(a0, 0x7409, &local)` and returns the local | established |
| 0x28b10 | calls `0x337d0(0x9fc28b40, 0x9fc50280, 2)`; the first argument is the address of the function that follows this one | established |
| 0x21930 | calls `0x21718()`, writes `0xd4` to the byte at `0xbfbe9847` and reads the flash word at `0xbfc00000`, which makes the write land | established |
| 0x0ccf4 | One pass of the console's idle poll, called from the transmit wait. Adds 1 to the word at `0xa8740e3c` and calls `0x3371c()` when the result's low four bits are zero. Then `0x0c3c8()` (the strap and status read of every pass), then for each of the 20 words of the table at `0xa8740dd0`: when it is nonzero and bit 3 of the word at `+44` of the record it points to is set, it stores 7 at the record and calls the function whose address is at `+48` with the word at `+52` as its argument. It ends by calling `0x15b6c()` and, while that returns nonzero, `0x15ba4(result)` | established |
| 0x3371c | When the word at `0xa8746514` is nonzero: `0x39fb0()` and, when its result is not below the word at `0xa8746510`, zero to the flag and `0x15b2c(14)` | established |

Observed in the second slice: all 53 run (`ip22/prom/executed.d/s2.txt`). The transmit wait calls `0x0ccf4` once a pass, 4,975 times in the stock run, and `0x3371c` runs on every sixteenth of those (310 times);
no block at `0x33730` is ever run, so the flag word it tests is zero throughout and it takes its short path. What the strap read, the flag word or the records' function pointers are is not read here.

The rebuild ([ip22/prom/src/pk_i.rs](../../../ip22/prom/src/pk_i.rs)) writes twelve in Rust (`0x0bde4`, `0x0d348`, `0x31920`, `0x2c1f8` and `0x2c228` compile to SGI's own bytes; `0x0be04`, `0x1f230`, `0x3dc80`, `0x22000`, `0x0b078`, `0x0ce6c` and
`0x31a64` do not) and the other 41 as SGI's instructions in assembly. Seven of those 41 (`0x2c15c`, `0x2c204`, `0x336a0`, `0x33ac0`, `0x3e6b0`, `0x44a38`, `0x44bc4`) were tried in Rust first: the compiler's version was longer than SGI's function
(the overlay refuses one that does not fit) because it leaves a return's delay slot empty or rebuilds an address once rather than before each store. The other 34 have a frame, a Status, Cause or floating-point control move, a call through a pointer
or an argument slot in the caller's frame as their behaviour. 46 of the 53 are byte-identical to SGI's. The Rust ones make the same requests in the same order; their register use differs. The assembly was written by
`tools/pack/asmgen.py` from the image and assembles back to SGI's bytes (the seven moved from Rust were written by hand from the listing and checked the same way).

The differential harness (`tools/ip27prom-diff/scenarios_ip24.py`) gained 248 scenarios (46 of them of functions that are Rust and so differ from SGI's bytes; the other scenarios only show their reach), and `run.py` gained
`--cover` and `--report`. Every instruction of the 53 is reached by some scenario. The mutation report (each immediate changed in turn) catches 82 of the 86 immediates of the 53: the four it
misses change nothing the harness can see: the mask `0x1e0` of `0x22000`, whose low five bits the shift leaves clear; the segment `lui` of `0x04760` and the mask of `0x04818`, whose results the harness cannot read (the stack pointer, a
return address that ends the run); and the address of the dummy flash read in `0x21930`, which a read of the flash does not log.
