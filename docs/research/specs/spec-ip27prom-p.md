# IP27 CPU PROM 6.156, work package p: the helpers slice 2 runs that no earlier package took

Written from the shipped 6.156 payload (sha256 of the container `0dbd5d5f...`) and the stock request trace on QEMU's `origin200`
(4,830,142 records, from reset to the DONE after `Copying PROM code to memory`, RAM stores included). Grades: **established** = read in the
instructions and seen in the trace; **observed** = seen in the trace; **inferred** = read in the instructions only; **unknown**.
Trace results are model behaviour, not hardware. Addresses are flash offsets; the code runs through the mapped window
(`0xc00000001fc00000 + off`). The routines belong to the memory-bank probe, the Hub error check and the image copy, whose callers
are in packages l and l2.

Hub registers are the local node's, uncached XKPHYS `0x9200_0000_0100_0000 + Hub offset`; another node's is the same address with
the node number in bits 39:32. The memory-and-directory registers (`MD`) are at Hub offset 0x200000 (`0x9200000001a00000` here is the
`MD` window of node 0: 0x1a00000 is where this PROM's tables put it) and the processor-interface block at `0x9200000001800000`.
The boot flash is `0x9000_0000_1000_0000 + flash offset`.

## Scope note

Three entries of `functions.txt` held two or three functions each, joined by the start heuristic, and the overlay clears a rebuilt
function's whole listed range, so rebuilding the first would have erased the others. `fn_28460` is now `0x28460` (0x160 bytes, rebuilt),
`0x285c0` (0x64) and `0x28624` (0x1c8); `fn_3296c` is `0x3296c` (0x78, rebuilt) and `0x329e4` (0x68). The new entries never run
before the end of slice 2 and stay SGI's bytes. The sizes sum to the old entries.

## Directory probes

| Address | Behaviour | Grade |
|---|---|---|
| 0x2826c | `(first, second)`: store `0x8000000000005555` through `first`, `0x800000000000aaaa` through `second`, read `first` back; return 1 when its low 16 bits are not `0x5555`. | established |
| 0x28290 | `(p)`: store `0xd555555555555555` through `p`, `0x8000000000000000` through `p + 8`, read `p`. Return 1 when the low 48 bits are `0x555555555555`; else 0 when the low 16 bits are `0x5555`; else -1. | established |
| 0x28460 | `(bank, flag)`: the bank's directory address is `0x90000000c0000000 \| node bits (39:32) \| ((bank >> 2) & 0x3ffffc00)`. Probe it with 0x28290 and store the code as a word through `flag`; a negative code returns 0. Then for n = 7 down to 3 up to five tries: the directory address of `bank + (0x200000 << n)`; the try passes when 0x2826c on the pair returns 0 and 0x28290 on the second address equals the stored code. The first pass returns n; for n = 7 it returns 6 when 0x2812c(bank) returns 1, else 7. No pass returns 2. SGI also tests the try count against 7 before computing the offset, which the five-try loop cannot reach. | observed for the model's standard bank, inferred for the rest |
| 0x28320 | `(bank, premium)`: nasid = bits 39:32 of `bank`. Read `MD+0x18` (`MD_MEMORY_CONFIG`) and `PI+0x490`; write `MD+0x18` with bit 28 set (premium) or clear, and bit 29 set; write `PI+0x490` with its low six bits cleared; fill the directory (0x4d28c) for the page at `bank` and the page at `bank + 0x2000000`; zero both pages (0x47364); write 0x55 at `bank`, 0xaa at `bank + 0x2000000`; read `bank`; call 0x2b948(nasid, 0); write both registers back. Returns 1 when `bank` no longer reads 0x55. | established |
| 0x4d28c | `(premium, start, end)`: the directory address of an address is `0x90000000c0000000 \| (addr & 0xff00000000) \| ((addr >> 2) & 0x3ffffc00)`. Calls 0x055d0(directory(start), directory(end - 0x1000) + 0x400, odd, 0, plain) with `odd` = 0xe080 and `plain` = 0xc00000000006 for premium memory, 0x3a0 and 6 otherwise. | established |
| 0x282e0 | `(type)`: the address of the five-byte name of bank type 0 to 10 (flash `0xcbc68 + 5 * type`), or of the unknown-type text for any other value. | established |
| 0x2b948 | `(nasid, out)`: read `MD+0x58`, `0x78`, `0x68`, `0x88` of the node, in that order, into words 1, 3, 5, 7 of a ten-word frame array; with `out` non-null copy all ten words there. Words 0, 2, 4, 6, 8 and 9 are stack words nobody wrote, so the copy carries whatever the stack held (declared in `divergences.d/s2.txt`). | established |

## Hub error check and reports

| Address | Behaviour | Grade |
|---|---|---|
| 0x37fe0 | `(nasid, rec)`: the number of error flags set. Words 1, 3, 5, 7 of `rec` when non-null, else the reads `MD+0x50`, `0x70`, `0x60`, `0x80`, in that order. One for any of bits 63:61 of the first; one for either of bits 63:62 of the second; one for bit 63 of the third; one each for bits 9, 7, 5, 3 and 1 of the fourth. | established (no flag set) |
| 0x2af60, 0x2afd4 | `(a0)` and `(a0, a1)`: the node is `(a0 >> 32) & 0xff`. With no error flag (0x37fe0 on the registers) return 0. Otherwise print a line with `a0` (0x2afd4: `a1`, then `a0`), call 0x2b3e0(node, 0) and 0x2b948(node, 0), return -1. | established (return 0) |
| 0x3296c | Read the byte at +5 of the status context (0x03fec). With bits 3:1 clear return bit 0. Otherwise print one line, chosen by bit 1, else bit 3, else neither, and return 0. | observed (bit 0 returned, no line printed); the three lines inferred |
| 0x39070 | Call the routine at word 1 of the table 0x03f98 returns, with no arguments; return what it returns. | established |
| 0x4d61c | `(deadline)`: when the real-time counter in microseconds has passed `*deadline`, set it to the counter plus 250,000, call 0x39070 and, when that is non-zero and 0x3812c returns 3, print the link line and return -1; else 0. | observed (the deadline has passed and the link check finds nothing); the print inferred |
| 0x548b0 | `(name, flags)`: when `flags & 0xf == 3`, copy 14 characters of `name` into a 16-byte frame buffer (0x3da24), terminate it at byte 14 and print it with the status format. | observed (the nibble is not 3, nothing printed); the print inferred |

## Interrupt masks and the wait for register 13

| Address | Behaviour | Grade |
|---|---|---|
| 0x53698, 0x53870 | `(bit)`: clear (0x53698) or set (0x53870) bit `bit` of this processor's interrupt mask pair, read then written back. The processor number comes from `PI_CPU_NUM` (0x5aa80). Processor 0: bits 0-63 in the doubleword at Hub +0xa8, bits 64-127 at +0xb0; any other processor: +0xb8 and +0xc0. | established for processor 0, bits 63 and 64 |
| 0x537e4 | `(mask, want)`: read Hub register 13 through 0x0411c(13) up to 64 times until `value & mask == want`; then return 0 when `value & 0x3c00 == want` too, else -1; -1 after 64 misses. | established (the L1 and L2 interrupt waits) |

## Small leaf routines

| Address | Behaviour | Grade |
|---|---|---|
| 0x39f6c | `(a, b)`: call the board-identity reader 0x3a980 with the access table at flash 0x5b54 and `a`, `b`. | established |
| 0x5a908 | The timer base word: read the doubleword at flash 0x78 (the clock rate), divide by 1,000,000, halve, subtract 1; return the result shifted left 20 OR shifted left 27. | established |
| 0x46a90 | `(v)`: when bits 33:32 of `v` are zero return `v`; otherwise swap the two 3-bit fields in each of the four 6-bit groups of the low 24 bits. Turns `MD_MEMORY_CONFIG` into the mask of eight size codes in the order the copy routine wants. | established |
| 0x2a840 | `(p, len)`: the sum of `len` bytes from `p`. Single bytes (an aligned word load, the byte shifted to the top) up to an 8-byte boundary, then whole 1 KB blocks, each added from the four 16-bit lane sums 0x03ebc returns, then single bytes. | established |

## Slice-3 leaf routines

Run after the copy (slice 3, the main routine's tail and the I/O discovery); all grades are from the slice-3 stock capture.

| Address | Behaviour | Grade |
|---|---|---|
| 0x03f58 | Return CP0 register 15 (the processor revision). | established |
| 0x3722c | `(widget)`: read the widget ID word through 0x45334(widget, 0); return 1 when its part number (bits 27:12) is 0 or 0xd000, else 0. | established |
| 0x39f0c | `(nasid, len)`: the node's allocator word. The window is `0x9600000000002000` plus the node in bits 39:32; read `+0x48` and `+0x58`, add, subtract 0xbf9 and round down to 8; add the node and 0x10 and keep 40 bits: the word's address, under `0x9600000000000000`. Store `((word + len + 7) & ~7) + 0x10` there as a 32-bit word. Returns the address. | observed (the I/O discovery's allocations) |
| 0x4791c | `(a, b)`: 0x3726c(a, b, 0x7fffffff), the string compare without a bound. | established |
| 0x54888 | `(src)`: 0x549dc copies 16 bytes from `src` to flash 0xdddd0 + 0x7098 (the status block) and returns its result. | established |
| 0x54d54 | Copies 0x200 bytes from `0xa800000000104400` to `0x9600000001bd0000` of the running node (node number from 0x5ac1c in bits 39:32). | established |
| 0x54e84 | Calls the routine at word 6 (offset 0x30) of the table 0x03f98 returns, when it is non-zero, with the caller's argument registers, and returns its result; else 0. | established (the entry is zero) |

## Instruction counts and frames

The bank probe runs after the Hub counter starts and before its timed wait, and the comparison allows a wait to be longer than stock's
but not shorter than 16 counter ticks of slack. Eight probe-loop calls of an overflow `fn_28290` added about 6 instructions each and the
first full trial came out 26 ticks short (stock 700, ours 674). Five routines on that path are therefore hand assembly with SGI's
instruction count: 0x2826c, 0x28290, 0x2b948, 0x5a908 (the delay routines call it) and the probe itself runs in Rust smaller than SGI's.
The Rust functions that fit SGI's size sit in place; 0x28320, 0x2af60, 0x2afd4, 0x39070 and 0x548b0 are larger and sit in free flash.
The callees of the Rust functions in this package are leaves or the print routines, so their frames are the compiler's.

## Unverified paths

Not run by the stock boot, so read only (the differential harness drives them on scripted inputs, `p.` scenarios): the second and later
tries of 0x28460 and its class-6 and class-7 returns, 0x28320 with the premium flag, 0x37fe0 and the report functions with any flag
set, every message of 0x3296c, 0x4d61c past its deadline, 0x548b0, the processor-B pair of 0x53698 and 0x53870, 0x537e4's misses, and
0x2a840's head, tail and whole-block cases at every alignment. The aliasing branch of 0x28320 (where the second page shows through the
first) is not driven: the harness has no address that aliases.

## Trial result

Slice 2, stock capture (QEMU `sgi-origami` `e5dd758b28e`, `slices.d/s2.env`, two captures byte-identical, sha256 `bf6b922f...`) against the hybrid
image with the first 21 functions here and the 229 earlier ones, from the working tree of this commit with `COPY_CHECK=1`: `requests: identical,
499303`, `ram stores: identical, 4965 records`, `console: identical, 200 bytes`, and the RAM copy equals the image for ours and for stock
(0xdde00 bytes). `divergences.d/s2.txt` needed no new line.
