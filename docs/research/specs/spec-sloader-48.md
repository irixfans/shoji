# O2 PROM first-stage loader (`sloader`, 4.8): how it differs from 4.18

Reviewed against the shipped segments; the reviewed pages are in the chips repository, platforms/ip32/prom-sloader.md and prom-post1.md (commit 501222cc).

Proposed addition to `platforms/ip32/prom-sloader.md`. Written from the shipped 4.8 segment (sha256
`8deb3f0a05e7e268011002a0997dda8a17167b1dbcf07b6b9af61d4c678a5d26`, flash `0xbfc00000`, `0x4000`
bytes, from the installer image with sha256
`820585bed598df75dc2a1dda887b5cd336c560f0575aa065a7cdbc2edbccfab8`) set against the 4.18 segment
(sha256 `3c8276ac1c5e0ebf4989bdcf4fde341d2bc9e202b33cba0816fc7e0547408c90`) described on the 4.18
page. Addresses are flash addresses. Grades: **established** = read in the instructions of both
segments and, where a run exists, seen in it; **inferred** = what a value or ordering means. QEMU trace results are model behaviour, not hardware.

The 4.8 loader is the 4.18 loader with four changes. Everything else (segment header and version
string `1.0`, the reset-time order of device, CP0 and cache requests on the R10000 family, the
re-entry, the vectors, the blink loops, the finder, the hand-off to `post1`, the serial recovery
loader) is the same code. Word for word, the differing words are branch and call targets, data
addresses and the changes below.

A rebuild of the 4.8 loader written from the 4.18 page plus the four changes below made the same
requests as the stock 4.8 loader on QEMU's `o2` (R10000 offering), reset to the serial menu, identical
in order, address and written value, and the same console text and battery-RAM and flash-state files
(clock-following bytes aside).

## Differences from 4.18

### 1. Addresses other code depends on (established)

| 4.18 | 4.8 | What |
|---|---|---|
| `0xbfc00000`, `0x100`, `0x200`, `0x280`, `0x300`, `0x380` | same | reset vector, re-entry, boot-exception vectors |
| `0xbfc015f0`, `0x161c`, `0x1648`, `0x1674`, `0x16a0` | `0xbfc01590`, `0x15bc`, `0x15e8`, `0x1614`, `0x1640` | the five routines the firmware patches into ARCS slots, mapped as on 4.18 (`0xbfc015f0` into slot 7 with `a0` = 2, `0xbfc0161c` into slot 3 with `a0` = 3, the others into slots 4 to 6 with `a0` = 4 to 6; each `jalr` to `0xbfc00100` with `a1` = 0) |

The 4.8 stack-in-cache routine starts at the same address as 4.18's (`0xbfc008f0`) but is `0x60`
bytes shorter, because it has no RM7000 variant (below). From its end to the start of the cache and
TLB initialiser everything sits `0x60` bytes lower: the loader main at `0xbfc00a20` (4.18
`0xbfc00a80`), the find routine at `0xbfc01670` (`0x16d0`), the find-with-checksum routine at
`0xbfc016f0` (`0x1750`), the next-segment routine at `0xbfc01758` (`0x17b8`), the initialiser at
`0xbfc01950` (`0x19b0`). The initialiser is `0xf8` bytes shorter (no RM7000 variant, shorter
dispatch), so the register-saving wrapper and the string, rate and descriptor tables after it sit
about `0x150` lower.

The 4.8 `firmware` segment builds the re-entry address (`0xbfc00100`) and the five routine
addresses above with `lui`/`ori` pairs at segment offsets `0x340` and `0x538` to `0x548` (the same
offsets as 4.18, different constants), and patches them into the ARCS table at run time. A scan of
the 4.8 `post1` and `firmware` segments for `j`/`jal` targets and `lui`/`ori`/`addiu` pairs naming
`0xbfc00000` to `0xbfc03fff` found nothing else; `post1` holds no such reference at all. The flash
window descriptor `{0xbfc00000, 0xbfc80000, 0x100, 0x80000}` appears as data in the firmware, as in
4.18. So `0xbfc00100` and the five routine addresses are the whole contract (established, by scan;
a run to the menu enters no other loader block after hand-off). The 4.18 firmware also goes to the
reset vector from `0x81000830`; this scan found no reference to `0xbfc00000` in 4.8, and why the two
differ is **unknown**.

### 2. Warm start (established, not seen in a run)

First pass (LLAddr not `0x7d83`): LLAddr is set to `0x7d83` in both. They differ in the order that
follows. 4.18 reads ErrorEPC and stores it at `0x8000040c`, reads Status and stores it at
`0x80000404`, then writes Status := `0x34410080`. 4.8 reads Status first, writes Status :=
`0x34410080`, then stores the old Status at `0x80000404`, reads ErrorEPC and stores it at
`0x8000040c`. The stored values are the same; only the order against the Status write differs.
**Inferred** reading: 4.8 changes the processor's state before it saves ErrorEPC, which only matters
if the Status write changes what ErrorEPC reads as (it does not on an R10000, where ErrorEPC is a
plain register); why it was reordered is **unknown**.

The wait on the CRIME timer (`0x14000038`, read as a doubleword, added to the first read, polled
until it passes) is `0x07de2900` ticks (132,000,000) in 4.8 and `0x07f28008` (133,333,000) in 4.18. The
`XFER` test and the jump through `0x80000408` are the same. Both waits are about 2 s: the CRIME timer
ticks at 66.67 MHz, so 4.18's constant is 2 x 66,666,500 ticks, and 4.8's is 2 s at 66 ticks per
microsecond. The constants differ because the rate each assumes differs (**inferred**; the constants
themselves are established).

### 3. CPU family selection (established; the R5000-style branches are shipped code run under Unicorn, what the code does, not hardware or QEMU)

4.18 tests PRId bits 15:8: `0x23` and `0x28` take the R5000-style path, `0x27` the RM7000 path,
anything else the R10000 path, both in the stack-in-cache routine and in the cache and TLB
initialiser. 4.8 tests one value in each: bits 15:8 equal to `9` take the R10000 path; every other
value, including `0x23`, `0x27`, `0x28` and a value matching no listed CPU, takes the R5000-style
path. There is no RM7000 code in 4.8 (no Config bit 3 clear, no data tag in TagHi), and no explicit
`0x23` or `0x28` test. The R10000 path is the same sequence as 4.18's (same 63 TLB entries,
sweeps, secondary-cache loop and `cache 0xb`/`0x1f` ranges; same stack tags `0xc00 | (address &
0x3000) >> 5`, then TagHi `0x40000000`, TagLo `0xc8`). The R5000-style path is the same as 4.18's
R5000 path (47 TLB entries in the cached half, Config.SE cleared, `cache 0` over the instruction
cache, `cache 9` over the data cache, stack lines tagged `0xc0`).

Consequence (inferred from release order, not checked against a dated source): 4.8 predates the O2's
RM7000 offering; on an RM7000 a 4.8 loader would run the R5000 path without clearing Config bit 3.
The values a given CPU returns in PRId are not established here.

### 4. Everything else is the same code at other addresses (established)

The loader main, the lamp clears, the finder (next segment, name match, header and body sums), the
serial recovery loader and the small string and rate tables are word for word the 4.18 code with
different branch targets and data addresses; the `strlen` and string-compare helpers sit at
`0xbfc014d4` and `0xbfc01504` (4.18 `0x1534`, `0x1564`). The segment finder answers all 13 generated
flash images (recorded under an instruction-level emulator) exactly as the 4.18 finder does. The
segment's last word differs because the body sum differs.

## What was measured

- Instruction-level scenarios (cold start on R10000, R5000, RM52xx, RM7000 and an unlisted PRId; the
  start reasons 0 to 7 and 9; soft reset; warm start with and without `XFER`; warm start second pass; the
  wait probed one tick short of its constant and on it; the five ARCS routines; the four vectors)
  recorded from the stock 4.8 segment and reproduced by the rebuild. The R5000, RM52xx, RM7000 and
  unlisted-PRId cold starts are the `cold-r5000`, `cold-rm52xx`, `cold-rm7000` and `cold-prid-other`
  scenarios in `sloader/tests/asm-fixtures-4.8.json`: shipped code run under Unicorn (what the code
  does; not hardware or QEMU).
- Runs to the serial menu: the stock 4.8 segment and the rebuild both reach `Option? `. The rebuild
  takes more instructions to reach `post1` because compiled code is longer than SGI's.

## Unknowns that remain

Why 4.8 writes Status before it saves ErrorEPC; which PRId values
a 4.8 PROM was meant to run on; what 4.8's R5000-style path does on RM7000 hardware; whether any
4.8 behaviour in the warm path is seen in practice (what writes `XFER` is unknown, as for 4.18).
