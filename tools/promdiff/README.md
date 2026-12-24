# PROM differential harness

Runs one function of SGI's IP27 CPU PROM and the rebuild's version of it on the same synthetic inputs and compares what
they do. `run.py --machine io6` does the same for the base I/O PROM monitor (`ip27/baseio`, scenarios in `scenarios_io6.py`): its image is
the monitor's ELF, which the harness runs at its load address's physical alias, and its stores to itself are RAM stores, not device writes. It covers the paths the stock boot never takes, which every work package's spec lists as unverified.

Both images run under Unicorn: the user's `ip27prom.bin` (promkit's `segments/`), and that payload with the rebuilt
ELF laid over it by `tools/pack/overlay.py`. Loads, stores, CP0 moves, cache ops and `sync` are answered from a Python
model, so both runs see the same scripted device reads, RAM and CP0. A run leaves a trace of device accesses and RAM
stores (address, width, value, order), calls into stubbed callees with their arguments, CP0 and cache requests, the
return value, callee-saved registers and declared output buffers. Stores below the entry sp are the stack-frame class:
not compared, because a rebuild's frame and call sites differ by design, but counted (`run.py` prints the total). A store at or above the entry sp is the caller's and is compared. Callees are stubs unless a scenario runs them for real.

| File | What |
|---|---|
| `harness.py` | the machine model, `Scenario`, `Stub`, comparison and the mutation check; the little-endian overlay (`hybrid_le`) |
| `scenarios.py` | one or more scenarios per work package, each naming the unverified path it drives |
| `discover.py` | finds the scenario files by name: `scenarios_ip27_*.py` and the early lettered files for the IP27, `scenarios_ip35_*.py` for the IP35. A new file in either pattern needs no registry line |
| `o2image.py`, `o2board.py`, `scenarios_ip32.py`, `test_o2.py` | the O2 profile: its flash images and placement, the scripted board a whole stage runs on, its scenarios, and engine tests on hand-encoded code (see below) |
| `run.py` | `run.py PAYLOAD ELF [--only TEXT] [-v] [--events] [--mutate] [--report] [--cover]` |
| `test_harness.py` | engine tests on hand-encoded code, then every scenario and a mutation check against the user's files |
| `test_discover.py` | a new file is found and counted; no scenario file is left unfound |

The scenario tests skip without `IP27PROM_PAYLOAD` and `IP27PROM_ELF`; the engine tests need only unicorn. `IP27PROM_ELF` is the free layout's (`build.sh`'s default); `IP27PROM_LAYOUT=sgi` says it is `build.sh --layout sgi`'s. In the toolchain
image, `IP27PROM_PAYLOAD=/path/ip27prom.bin tools/build check` runs the scenarios against the ELF the `ip27prom` step builds.

## Payloads

`tools/build` hands each machine's scenarios the user's image through an environment variable and, when the variable is not set,
the file of that name in the run tool's test bench (the directory `SHOJI_BENCH` names; with it unset nothing is defaulted and the scenarios skip). The images are SGI's and never
committed; `SHA256SUMS` and a README in each bench directory say where each came from.

| Machine | Variable | Bench file | What it is |
|---|---|---|---|
| `ip27` | `IP27PROM_PAYLOAD` | `ip27/ip27prom.payload.bin` | promkit's `segments/ip27prom.bin` of the 6.156 image |
| `io6` | `IO6PROM_PAYLOAD` | `ip27/io6prom.elf` | the monitor nested in that payload: `tools/pack/baseio.py extract ip27prom.payload.bin io6prom.elf` |
| `ip30` | `IP30PROM_PAYLOAD` | `ip30/ip30prom.payload.bin` | promkit's `segments/image.bin` of the 4.17 `IP30prom.bin` (the image itself, one flat segment) |
| `ip35` | `IP35PROM_PAYLOAD` | `ip35/ip35prom.payload.bin` | promkit's `segments/ip35prom.bin` of the 6.210 image |
| `ip24` | `IP24PROM_PAYLOAD` | `ip24/ip24prom-5.3revB10.bin` | the Indy's 512 KiB 5.3 revision B10 chip image |
| `ip22` | `IP22PROM_PAYLOAD` | `ip22/ip22prom-5.3revE.bin` | the Indigo2's 512 KiB 5.3 Rev E chip image; `scenarios_ip22.py` moves the IP24 scenarios of the functions `ip22/prom/src/pk_reve_*.rs` rebuild to their Rev E offsets (`ip22/prom/reve-map.txt`) |
| `ip32` | `IP32PROM_PAYLOAD` | `ip32/prom-unpack` | promkit's unpack of the O2's 4.18 `ip32prom.image`: the directory with `ip32prom.image.prom.json` and `segments/` |

The base I/O card's `io6prom.img` (773,406-byte monitor from `baseio.py extract io6prom.img`) is a different build of the monitor: the
`io6` scenarios address the nested one and fail every stock run on the card's.

## Speed

SGI's side of a scenario never changes, so `check_all` and `mutation_report` keep it: one file per machine profile, image, scenario list,
functions file, emulator version and harness and scenario source, in the shared build cache (`tools/buildcache`, kind `promdiff-stock`; a
run with `SHOJI_CACHE=off`, or `IP27PROM_STOCK_CACHE=off`, runs it every time). Only the rebuild's side is run on a hit, which halves a
repeat run; an edit to the harness or any scenario file, or another image, fills a new entry. `IP27PROM_JOBS` workers take scenarios (and,
in the mutation test, changed immediates) from one queue; the default is one per CPU, at most 16.

A scenario ends as:

- `pass`: the traces match. `identical`: they match and the rebuild's bytes equal SGI's (hand assembly), so only the scenario's
  reach is shown.
- `diverge`: a finding against the rebuild. `documented`: a divergence the scenario declares in `expect_divergence`; it
  turns `stale` once the divergence is fixed, so the declaration cannot outlive it.
- `skip`: the ELF leaves that function as SGI's bytes. The scenario still runs on SGI's bytes and must reach its path.
- `unreached`: SGI's run never produced a `reach` event, so the scenario does not drive the path it claims.

`--mutate` changes each immediate of the rebuilt function in turn and counts how many a scenario notices. `--report` adds the count per function over all the scenarios run, and `--cover` lists the instructions of each function that no scenario's stock run reaches. The test requires
a catch for every function in `MUTATION_FUNCTIONS`.

## Free-linked builds

`run.py --free PAYLOAD ELF` takes an ELF from `build.sh` (`ip27/prom`, where free is the default) or `build.sh --layout free` (`ip35/prom`): it lays the ELF over the payload with
`tools/pack/freelink.py` (SGI's data in place, every code pointer and vector `j` word rewritten), starts each scenario at our address for
SGI's function, and puts each callee's stub at ours and at SGI's (a scenario may pass SGI's address as a pointer). A stub or store value
that is a flash address of our code is taken back to SGI's address for it before the runs compare, so a string kept in a function's own
section compares as the same pointer. A scenario that makes our code read data at an SGI address inside a function's old range (a table
kept in a function, a string in a function) fails on a free image until the Rust names the object by symbol: `--free` shows which.
A scripted device word that is SGI's address of a function (or its complement, a check word) is handed to our run as ours, like an argument.

## Little-endian rebuilds

`run.py` takes an ELF of either byte order. A little-endian one runs on a little-endian CPU beside SGI's big-endian run of the same
scenario, and the two compare by byte address, as `tools/compare`'s `promtrace.py diff --ours-le` does for the O2:

- Both CPUs see the same bytes at the same addresses. A load or store wider than a byte is logged as the bytes in address order read
  big-endian, so a rebuild that reverses every 16-, 32- and 64-bit value it moves matches SGI's run, and one that skips a reversal
  diverges (a different event, `out` buffer or return value). A scenario's device values, `init` bytes and `out` buffers are read
  as SGI's big-endian run sees them, so every existing scenario file serves both orders unchanged.
- Registers compare as values: arguments, results, callee-saved registers, CP0, and a stub's logged arguments.
- Instruction fetch and data reads of the flash are separate views. The CPU fetches SGI's code word-reversed, with each rebuilt
  function as the ELF has it. Loads read the payload bytes, with the ELF's `.rodata*` laid over, so a read of a code range sees SGI's bytes
  on both sides. `scn.patch` goes into the data view.
- A function larger than SGI's (a reversal adds code) goes to free flash after the payload with a jump at SGI's address; the
  harness does it for any `.text.fn_<offset>` and enters at SGI's address, so callers and stubs are unchanged. A scenario with an
  `entry` inside such a function is refused. Overflow sections (`.text.ovf.fn_*`) and compiler-made helpers (`.text._R...`) stay
  where the link put them; other section addresses do not matter, so a freely linked ELF works. Its calls must still go to
  SGI's address for a function (the `fn_<offset>` symbol), or a scenario's stub for the callee is bypassed.
- Only the `ip27` profile runs every scenario in little-endian mode. The `ip35` profile runs the `le_node.` scenarios (`build-all.sh`, the node number's byte order) and `test_harness.Ip35GpTableLittleEndian`; its data view holds the global pointer table in the CPU's order, as `freelink.py` stores it; `ip30` takes the same path untested; `io6` and `ip24` are refused.

The engine tests in `test_harness.py` carry the positive control on hand-encoded code: the same accessor with and without its
byte reversal, which diverges without it. `IP27PROM_LE_ELF` and `IP27PROM_LE_FUNCTIONS` (hex offsets) let `LittleEndianPayloadTests`
require every scenario of those functions to pass against a little-endian `ip27prom-sgi-le.elf` (`build.sh --order le --layout sgi`: the harness has no little-endian free image yet) and the payload. Such an ELF was first made by hand: the target JSON with `target-endian` `little`, an `e-` data layout and `mips64el-unknown-none`,
the `hw.rs` accessors reversing 16-, 32- and 64-bit values, and the `$gp` table loads going through `rd64`.

Three `Scenario` fields serve routines too big to script by hand. `fill` is a seed: RAM nobody wrote reads back as seeded words (mostly 0, 1 and small
values, some random) instead of zeros. `entry` starts the run at an offset inside the function, for the entry points a reset routine has. `regs` takes `lo` and `hi`
for a routine that is handed a flag in `LO`. `scenarios_ip30.py`'s `seeded()` builds one scenario per seed from these: arguments, callee results, CP0 reads,
device reads and RAM all come from the seed, and the committed seeds are the ones that reached the most of each function. `scenarios_ip24.py` has its own `seeded()`; `IP24_SEED_POOL=N` in the environment replaces every group's seeds with 0 to N-1, to search for new ones that run cleanly and reach more.

Limits. A callee stub that takes pointers into the caller's frame must log through a `view`, because the rebuild's
frame layout differs. A stub is the scenario author's claim about the callee's effects; `quiet` stubs are
not logged at all. Unaligned device accesses, `tlbr`, `tlbp`, `syscall` and `break` are not modelled and raise
a harness error; `eret` ends the run with all 32 registers logged. Timing is not compared: instruction counts differ, and the PROM's counter-timed waits are scripted.

## Generated scenarios (ip32fw)

`run.py --machine ip32fw PAYLOAD BUILD --generated [DIR] [--held-out]` runs the scenarios [tools/scengen](../scengen/README.md)
wrote for every routine (`tools/scengen/scengen expand o2` regenerates them from the committed seeds first; DIR names another set) of the firmware segment, in place of the hand-written ones: the development set, or with `--held-out` the
held-out set, which is for the final accept only. `generated.py` turns each into a `Scenario` (arguments, the arena and firmware
bytes the routine read, device words in read order, each callee's returns) and promdiff then runs SGI's routine and the rebuild
itself. A routine the rebuild keeps as SGI's bytes compares equal to itself, so only rebuilt routines say anything. `test_generated.py`
holds promdiff's stock run to what scengen recorded. A recursive routine's scenarios are left out. Against the landing build's rebuilt firmware, the development set gave 209 passes, 882
divergences and 3,255 runs of routines the rebuild keeps as SGI's bytes (reported as skip). The divergences are not triaged: some are
the rebuild's, and some are routines whose globals sit elsewhere in the rebuild, which the scenario cannot place on both sides.

## The O2 (ip32)

`run.py --machine ip32 PAYLOAD BUILD` runs the O2's first-stage loader and `post1` scenarios (`scenarios_ip32.py`) against SGI's 4.18 segments, and
`--machine ip32fw` its firmware's (`scenarios_ip32fw.py`, `ip32/prom/firmware-functions.txt`).
PAYLOAD is promkit's unpack of `ip32prom.image` (the directory, or its `ip32prom.image.prom.json`) and BUILD the directory the
`ip32prom` step builds the stages into (`sloader/sloader.elf` and `.bin`, then `post1/`). The other machines' rebuilds keep SGI's function
boundaries, so a function is swapped in place. The O2's is idiomatic Rust that each stage links as one unit, so `o2image.py` instead packs
SGI's flash image once as it is and once with the rebuilt stages laid over it (`tools/pack/pack.py`), and reads
`ip32/prom/*/address-map.txt` and the ELF's symbols (`nm -C`, from the toolchain image) into a Placement: the offset of a function of
`ip32/prom/functions.txt` goes to the address of the item the map names for it. A range whose item was inlined (the segment finder's
`find_checked` and `body_ok`, the serial loader's `recover`) has no counterpart and is not run on the rebuild's side; scenarios reach
it through the routine that holds it. The same harness rules apply, with these for the O2:

- A scenario that enters a rebuilt item may give `ours_args` when the compiler's signature is not SGI's: the finder's `find_segment` takes
  the name and its length where SGI's takes a terminated string, and `header_ok` takes the window's alignment where SGI's takes the window.
  Both are what the pinned toolchain makes of the source, so a scenario that stops matching after a compiler change shows as a divergence.
- SGI's routines that nothing lists in `functions.txt` (the string routines inside the finder) run as SGI's code. A listed routine with no
  counterpart in the rebuild is not stubbed where the rebuild has its own code.
- A routine the compiler tied to one static (the string table's, to the environment table) reads and writes it at the rebuild's own address,
  so a scenario gives `ours_init`, `ours_out` and `ours_ram` (lists, or functions of the placement that name the ELF's data symbols with
  `placement.sym("env_core::ENV_TABLE")`) and `ours_args` for the signature the compiler left, and `rebase=((symbol, SGI's address, size),)`
  says the rebuild's block is SGI's at that address: addresses in it, and the pointers stored in it, compare as SGI's.
- The 16 bytes at the entry sp are o32's argument home area, which each compiler spills differently: they are not compared. Callee-saved
  registers start with 32-bit patterns, since 32-bit code reloads only the low word. `wordpatch` shortens a wait (`dsll32 a2,a2,0`) in both images.
- Little-endian builds and PROM 4.8 are not run: the image of a little-endian dual flash is another layout, and SGI's 4.8 segment is not on the bench.

The loader's scenarios are the five ARCS routines (byte for byte SGI's), the segment finder on 13 generated windows (`next_segment`,
`header_ok`, `find_segment`), the reset sequence on each CPU family (cold, soft reset, warm start and its wait, the firmware's re-entry for
each start reason, the four vectors) with the stack builder and cache initialisation run as code on both sides, and `loader_main` over
the real flash with segments damaged, copied and missing, ending at the recovery loader's first UART read. `post1` has its leaf routines:
`mem::unmap_bank` (the TLB reads and writes, with SGI's one-instruction CP0 helpers run as code), `mte::wait_fifo` (the engine's queue
wait) and its cache and TLB set-up on each CPU family and cache size.

`post1` as a whole (`whole.*`) runs from its entry to the firmware's first instruction, or to its return to the loader, on `o2board.py`'s
scripted board: CRIME, the memory transfer engine, the lamps, the UST timer, two UARTs and eight banks of 128 MiB, 32 MiB (which wrap) or
none, with the loader's stack page held as the two images it has until the first cache operation, TLB-mapped accesses turned into
physical ones, and a RAM fault that flips a bit of the first-page test. Its 24 scenarios are the old post1 harness's, from the cold boot
through a bank that is absent or wraps, each stuck bit of the page test, the CPU families, each refusal of the firmware segment and each
UART failure. The comparison keeps that harness's rule: the ordered requests (a read of one register in a row, or of a clock register
with only stores between, is one request, and a read's value is not compared), the RAM stores outside the ranges compiled code stores
differently in (call frames, the diagnostic's RAM copy, the firmware's copy; runs of stores at a constant stride compare as one record),
and how the run ended with the registers the next stage reads. For these runs the scratch window moves to physical 0x100000, clear of
the first-page test's RAM.

The firmware segment runs from RAM at `0x81000000`, so `ip32fw` lays both segments out at their run-time addresses by the regions of the
payload's json (the rebuild keeps SGI's chunk addresses and lengths) and places items from `firmware/address-map.d` and the ELF
(`BUILD/firmware/firmware.elf`). `ip32/prom/firmware-functions.txt` lists the routines the scenarios enter; any other routine runs as
SGI's code. Buffers live outside the image, since the rebuild's data is not where SGI's is. Covered: the string table and `libc_string_mem` (`memmove`,
`memset_zero`, `to_upper_via_table`, `strcasecmp`, `strncasecmp`), `setjmp` and `longjmp`, and `add_64` (stores only: the rebuild's
compiled code leaves no result, which all four callers ignore). The string table's five routines (`strtab_set`, `strtab_find`, `strtab_get_entry`, `strtab_delete`, `strtab_add`) run on a table at each side's own address. Not comparable yet: every routine that reads or writes a global the scenario cannot place on both sides.
The firmware's other modules are replayed by the recorders under `ip32/prom/firmware/tests/record/` and the module tests.

What the O2's own harnesses still carry: `ip32/prom/tools/post1_harness.py` and `post1_scenarios.py` (`post1`'s scenarios are now run here
too, under the same rule; the older harness stays for `qemu-check`, which confirms its board against a QEMU trace of the stock image, and
for `post1/tests/harness-fixtures.json`, the recorded stock answers that the rebuild is held to without SGI's image; they retire when
this one has a QEMU check and recorded answers of its own); `tools/asm_scenarios.py`, `record_segment.py` and the 4.8 fixtures for PROM 4.8's loader; the serial
recovery loader's recorded unit tests; and the firmware modules' recorders under `ip32/prom/firmware/tests/record/`. The 4.18 loader's
`asm-fixtures.json` is retired: the scenarios above cover its cases against SGI's segment.
