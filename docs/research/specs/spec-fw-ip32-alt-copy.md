# O2 PROM `firmware` segment (4.18): the second copy of the platform file

Reviewed against the shipped segment only; no chips-repository page covers these routines.

Trace and emulator results are model behaviour, not hardware.

Written from the shipped 4.18 `firmware` segment (flat image loaded at `0x81000000`) and from the stock routines run under
Unicorn. Addresses are run-time addresses. Grades: **established** = read in the instructions and reproduced by running the
stock routine and the rebuilt one on the same scripted machine; **inferred** = what a name or a constant means; **not run** =
never executed by the stock boot (the module map marks every routine `executed: false`). 4.8's `firmware` segment was not
checked.

Rebuilt in `ip32/prom/firmware/src/{ip32_alt_copy,ip32_alt_copy_regs}.rs`; the comparison is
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

Besides the plain scenarios there are two that reach what they cannot: the clock measurement reporting no ticks (stock's divide traps with `break`;
the rebuild stops at `unreached`, and both end the scenario there), and a flash that answers each byte it was just given with bit 7 inverted for 1 to 7
reads (the write-and-wait routine retries). A version segment with no marker is also drawn now, so the search's assertion is reached.

Result at this revision: 13,600 scenarios (400 seeds for each of 34), no difference. The stock instructions reached are 100% of the routine for 21
of 29 (the three console-name entry points lie inside the routine at `0x81022c98`); the other eight are below that for reasons no scenario can remove:

| routine | reached | the rest |
|---|---|---|
| `0x81022ddc`, `0x81022e08` | 4 of 11 | the panic after the reset request: the request is an endless blink loop with no return (`0x81004e50`, `0x81004e34`) |
| `0x81022eb8` | 62 of 78 | the word at `0x81022f40`, which no branch reaches (the likely branch's delay slot is its copy), and the epilogue after the unconditional endless loop |
| `0x8102308c` | 100 of 112 | 12 words for "the best distance so far is `0xffffffff`", which the arithmetic never produces: a distance is `known - rate` or `rate - known`, and neither is `-1` for a table entry and a rate that took that branch |
| `0x8102324c` | 28 of 29 | the empty routine at `0x810232bc` folded into the range; read |
| `0x81023664`, `0x810236bc` | 21 of 22, 110 of 115 | the word after each call to the assertion, which stock never returns from (its panic waits for a key and re-enters the first stage); the rebuild differs there on purpose |
| `0x81023890` | 138 of 145 | seven words that duplicate a likely branch's delay slot and that no branch reaches |

A deliberate fault (clearing a different bit in the ISA set-up, a wrong line number in the version search, no retry in the flash writer) is caught by
15 of 30, 23 of 30 and all of the busy-flash scenarios.

## Checked on QEMU's o2

Status: the script is written and its helpers have a unit test (`ip32/prom/tools/test_alt_copy_qemu.py`); it has not been run
against a guest, so no scenario here has an observed result.

`tests/record/ip32_alt_copy_qemu.py` calls the routines on the machine model, SGI's in a boot of the stock image and the
rebuilt ones in a boot of the `fixture` build (console=d, each stopped at the first `Option? `). It stops the guest
through its gdbstub, sets the argument registers, statics and scratch memory, runs each routine to its return (or to the
first call of one that never returns: an assertion, a panic) and reads back the return value, the scratch memory, the
statics and the tree nodes it built. The pc-trace plugin records the requests of the whole run, a `sync` before each call
marks it, and each scenario's requests are compared as `tools/compare/promtrace.py` does (a write by width, address and
value; a read by width and address; polls and loops whose count depends on timing folded). The fixture's routines do not fit
the flash segment, so the boot uses the first chunk of the fixture build and the host writes the routines from the fixture's ELF
(its segment at 0x810a0000) after the boot. The live firmware answers every call out of the copy, so the two builds also run
their own serial driver, printf, tree builder and segment reader on the same model.

The script plans 242 scenarios over 25 of the 32 routines that have a symbol (12 seeds each, 2 to 16 for the routines with a
fixed value list; the unit test pins the count). Seven routines are left out of it, and the script's list of them is the table
below. `--flip OFFSET` flips one bit of the fixture's routines for a deliberate-fault check; none has been run.

| routine | why |
|---|---|
| `0x81022cc8`, `0x81022d30` | they read the board address through the live 1-wire reader, which the script expects to answer differently in the two boots (not observed in a recorded run). The reader is not part of this module. Compared under Unicorn. |
| `0x81022ddc`, `0x81022e08`, `0x81022eb8` | a reset or power-off request: the model resets or ends the machine at the request, which would end the run. Under Unicorn only. |
| `0x8102308c` | the CPU clock is measured against the CRIME timer, which the model keeps on host time; its value cannot be seeded. Under Unicorn only. |
| `0x8102324c` | it writes the live flash chip; a write outside the chip's command sequence has no defined answer on the model. Under Unicorn only. |

What the model cannot vary would also not be covered: the CRIME bank registers (one memory size, so `0x81023890`'s bank
arithmetic runs on one input), the clock chip's contents, a missing allocation (the tree builders' failure paths), a
segment list other than the flash's own, and the idle-time descriptor list that `0x81023ad4` fills (its calls are compared,
the list is not read back).

The production image is not changed by the module: the build without the `fixture` feature gives the same `firmware.bin` (sha256 `aa31eda63445...`,
proof build for the R5000 offering with the stock segment's assets) with and without it, because nothing calls the routines, and no symbol of the copy is in
that image. This is the module's only check: no boot trace reaches it.

Not checked: the two empty routines (read), a flash that stays busy for ever (the scenario would not end), what the rebuild does after an assertion returns.
