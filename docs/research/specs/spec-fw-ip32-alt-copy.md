# O2 PROM `firmware` segment (4.18): the second copy of the platform file

Reviewed against the shipped segment only; no chips-repository page covers these routines.

Trace and emulator results are model behaviour, not hardware.

Written from the shipped 4.18 `firmware` segment (flat image loaded at `0x81000000`) and from the stock routines run under
Unicorn. Addresses are run-time addresses. Grades: **established** = read in the instructions and reproduced by running the
stock routine and the rebuilt one on the same scripted machine; **inferred** = what a name or a constant means; **not run** =
never executed by the stock boot (the module map marks every routine `executed: false`). 4.8's `firmware` segment was not
checked.

Rebuilt in `windo2/prom/firmware/src/{ip32_alt_copy,ip32_alt_copy_regs}.rs`; the comparison is
`tests/record/ip32_alt_copy_compare.py`.

## What the module is

`0x81022c40` to `0x81023ca0` and `0x81023cd4` to `0x81023e30` hold a second copy of the platform file: the strings it
reports carry `IP32.c` where the live copy, at `0x81002c80` to `0x81004100`, says `IP32k.c`. The live copy is the one the
boot runs. Nothing calls the second one (established: no call or jump from outside it lands inside it, and the only words
outside it that hold an address in it are its own two jump tables at `0x8104fbd4` and `0x8104fc64` and its own flash table at
`0x8105b48c`, which nothing refers to), so it is an older release of the same file that the link kept. It has 34 routines: the
30 entries of the module map, where the block at `0x81022c98` is four routines and the one at `0x8102324c` ends in the bare
return the flash table names as its finish step (`0x810232bc`).

Most routines have a twin in the live copy that does the same. Eleven differ from the live ones, and each difference is the
reason the routine is rebuilt on its own rather than called through the live item:

| Routine | Differs from the live twin by |
|---|---|
| `0x81022cc8` | after a start that is not the first it calls the empty hook at `0x81002af0` before reading the board address |
| `0x81022eb8` (power off) | no front-panel step before it asks |
| `0x81022ff0` (power-request poll) | returns early only on a normal start before the ISA set-up has run (the live poll returns whenever the set-up has not run) |
| `0x8102308c` (CPU clock) | a table of 29 clock rates, ending at 225 MHz, where the live table has 58 and ends at 501 MHz |
| `0x8102324c` (flash word writer) | waits for a count of 4 before the read-back, not 0x800 |
| `0x81023540` (memory node key) | makes the initial free memory first |
| `0x81023574` (cache node key) | knows the primary instruction and data caches and the secondary one only; any other type asserts at line 840 |
| `0x810236bc` (processor installer) | no third-level cache; the secondary cache is added when either secondary size word is non-zero |
| `0x81023890` (memory size) | reads each bank register as two words, bank 0's low word first; stores the total in a word at `0x81062590` |
| `0x81023ad4` (initial free memory) | the firmware's own range is the permanent range at `0x400000` (0x80 pages) on a later start, and empty on the first |
| `0x81023cd4` (version segment) | prints every segment name it tries; asserts at line 1123 or 1126 |

The assertions name the file `IP32.c` and carry their own line numbers: root 857, processor 880, floating-point unit 885,
caches 890, 894 and 910, memory 917, cache type 840, version segment 1123 and 1126 (all established, read from the
instructions).

## The routines

- `0x81022c40`: one character to the polled serial transmitter, masked to a byte. `0x81022c64`: the message that a
  component of the tree could not be allocated, then the message that the tree is unusable.
- `0x81022c98`, `0x81022ca4`, `0x81022cb0`, `0x81022cbc`: the console names `video()`, `serial(0)`, `keyboard()` and
  `pointer()`, each an address.
- `0x81022d00`: the lower-case hex digit for 0 to 15. `0x81022d30`: the board's Ethernet address as `xx:xx:xx:xx:xx:xx`
  (it calls the live digit routine, not this one). `0x81022cc8`: the address read with the hook above.
- `0x81022ddc`, `0x81022e08`: the hard and soft reset requests; each asks CRIME and never returns, and the panic after it
  is the stock's, unreachable. `0x81022e34` is a return and nothing else; `0x81023888` returns 0.
- `0x81022e3c`: takes the ISA chips out of reset (two read-modify-writes of register A with a bus sync between, three more
  of the other two) and sets the word at `0x81054264`, the flag the live set-up sets too. `0x81022eb8` and `0x81022ff0`: see
  the table; the poll reads the extended bank's power-key flags, clears them and powers off when the key flag was set.
- `0x810232c4` sets or clears bit 0 of the MACE ISA ring's miscellaneous word, `0x81023c4c` replaces its two lamp bits (the
  argument is not masked, as in the live copy).
- `0x81023330`: the smallest `n` with `1 << n` at least the value. `0x81023358`: one step of the CRC-8 the board-address chip
  uses (polynomial `x^8 + x^5 + x^4 + 1`), on the byte at the second argument.
- `0x810233ac`, `0x81023478`: name the processor and the floating-point unit by the PRId family (the table is the live
  one's), key 0 for the processor. `0x81023664`: the root node. `0x810236bc`: the processor with its units, caches and the
  memory (the table above).
- `0x81023bac`: four words as `%08x` text through `sprintf` to the raw console (an 80-byte line). `0x81023c04`: an assertion
  report through `sprintf` and `panic` (a 128-byte line).

## Checks

`tests/record/ip32_alt_copy_compare.py` runs each of the 32 routines that are not empty, SGI's and the rebuilt one,
under Unicorn on the same scripted machine (the empty routines at `0x81022e34` and `0x810232bc` have no symbol after the linker folds them, and are read): the ISA window and the CRIME bank registers answer from the seed, and every call
the copy makes out of its own range (the serial driver, `printf`, `sprintf`, `panic`, `assert_fail`, the tree builder, the
descriptor routines, the segment list, the CPU clock measurement) stops the run, is logged with its arguments (strings by
their text) and is answered from the seed. The two builds must agree on the status, the return value, the calls in order,
the register accesses in order and the memory the routine owns (the tree nodes, the buffers, the flags and the stored
size). A call that never returns in SGI's (a reset request, the power-off, an assertion) ends the scenario at that call in
both, so what follows it, such as the stale-stack store after the cache-type assertion, is not compared.

Result at this revision: 12,800 scenarios (400 seeds for each of 32 routines), no difference. The stock instructions reached
are 100% of the routine for 20 of them; the others are lower for named reasons: the panic after a reset request (the
routine's last seven instructions), the epilogue after the power-off's endless loop, the retry path of the flash writer (the
read-back always matches in RAM), the division by a zero tick count in the clock routine, and a few instructions that follow
an assertion. A deliberate fault (clearing a different bit in the ISA set-up, a wrong line number in the version search) is
caught by 15 of 30 and 23 of 30 scenarios.

The production image is not changed by the module: the build without the `fixture` feature gives the same `firmware.bin`
(sha256 `5c596d7b...`) with and without it, because nothing calls the routines.

Not checked: the two empty routines (read), a flash that stays busy after the write (the model's RAM is never busy), the divide-by-zero trap of the
clock routine.
