# IP30 PROM rebuild

SGI's Octane and Octane2 PROM (4.17, from the IRIX 6.5.30 media, big-endian R10000 family), rebuilt in Rust a function at a time
and checked against the stock image by what it does to the machine on QEMU's `octane`. The method is the IP27 and IP35 rebuilds'
([ip27/prom](../../ip27/prom/README.md), [ip35/prom](../../ip35/prom/README.md), [the PROM pipeline
design](../../docs/designs/prom-rust-pipeline.md)); the first step of the ladder in [authentic
firmware](../../docs/designs/authentic-firmware.md). No SGI code or data is in this repository: images come from the user.

The image is one flat 879,312-byte segment (`promkit unpack` of `IP30prom.bin`, sha256 `ee4722ca...`) that runs from flash at
physical `0x1fc00000`: the reset block through the reset-vector alias (`0xffffffffbfc00000`), everything after it through the cached
alias (`0xffffffff9fc00000`). It holds two stages that each begin with a table of 8-byte `j` slots:

| Range | What |
|---|---|
| `0x00000`-`0x18758` | the boot stage: vector table (`0x0`-`0x3c0`), reset code, the register self-tests, 448 functions (100,188 bytes) |
| `0x18758`-`0x23efe` | the boot stage's data: strings, pointer tables, a 49,154-byte run of `0xff` from `0x23efe` |
| `0x30000`-`0x30100` | the main PROM's header (`PROM`, version, length `0xa69d0`, a word at `0x3000c` that is not a plain sum of the body) and its own vector table (`0x30100`-`0x304e8`) |
| `0x30100`-`0x921c0` | the main PROM's code: 1,318 functions (401,600 bytes) |
| `0x921c0`-`0xd6ad0` | the main PROM's data: strings, the variable table, tables of pointers |

| Path | What |
|---|---|
| `src/v12.rs`, `tools/test_le_vpro.py` | the Octane2's V12 console install (feature `vpro`), run after the NVRAM check; its Unicorn test against a stand-in board |
| `src/nvram.rs`, `src/le.rs` | the little-endian build's DS1687 check and reinitialisation (revision 7, chips `prom-environment.md`), run after the console is up; host test `tools/test_nvram.py`, Unicorn test in `tools/test_le_smoke.py` |
| `src/pk_*.rs` | one module per work package: a flash range each (below) |
| `functions.txt` | offset, size and neutral name of every function, from `tools/pack/funcmap.py --code ... --slots ...` with `hand.txt` |
| `executed.d/s1.txt`, `s2.txt`, `slices.d/` | the blocks stock ran in each slice and what the slice is |
| `divergences.d/` | what the comparison is allowed to differ in, one line each |
| `hand.txt` | the starts set by hand: each vector table's slots where the target changes |
| `build.sh` | builds `ip30prom.elf` in the toolchain image; the target is the IP27 rebuild's |
| `../../tools/pack/overlay.py --profile ip30` | lays the ELF's functions over the user's unpacked segment |
| `../../tools/pack/modmap.py ip30/prom` | what a slice executes and how much of it is rebuilt |
| `../../tools/compare` | captures a run on QEMU's `octane` (`scenario.py --machine octane`) and compares two traces (`promtrace.py --machine octane`) |
| `../../tools/promdiff` | the Unicorn differential harness (`run.py --machine ip30`, `scenarios_ip30.py`) |

```sh
promkit unpack IP30prom.bin --out UNPACK           # sgi-retools; 4.17 is sha256 ee4722ca...
ip30/prom/build.sh OUT                             # OUT/ip30prom.elf
python3 tools/pack/overlay.py --profile ip30 UNPACK/segments/image.bin OUT/ip30prom.elf ip30/prom/functions.txt hybrid.bin
python3 tools/compare/scenario.py --run-tool RUN_TOOL --qemu QEMU --machine octane --firmware hybrid.bin \
    --out CAPTURE --limit 40000000 --ram --tb --stop-text 'reinitializing.'
python3 tools/compare/promtrace.py --machine octane --functions ip30/prom/functions.txt diff STOCK_TRACE CAPTURE/trace.jsonl \
    --ram --whole-run --allow ip30/prom/divergences.d/s1.txt
# slice 3: --stop-ic 303000000 for the capture, then --stop-block 0x1fc420c4 before `diff` and --allow divergences.d/s3.txt
python3 tools/compare/promtrace.py --machine octane files STOCK_CAPTURE CAPTURE --mask node0-flash.raw --mask nvram0.raw:0-1 \
    --mask nvram0-clock.raw:8-9 --mask nvram0-clock.raw:16-17
```

The raw file `IP30prom.bin` is the flat segment itself (the same 879,312 bytes), so `overlay.py` takes it directly. A capture is 2.3 GB of trace and takes
about 90 seconds; the comparison reads both traces and takes six to eight minutes. Traces belong in local scratch and are deleted after.

`scenario.py` needs the run tool's unmerged pc-trace plugin plus `dev foldcache` and `dev timer`, the folds the IP35 capture
added ([patch](../../docs/notebooks/prom/ip35-slice1/pc-trace-ip35.patch)); both live in a private run-tool worktree until they are proposed.
The Octane launch takes any image through `--firmware`, so no launcher change is needed.

## Work packages

| Module | Flash range |
|---|---|
| `pk_a` | the reset vector (`0x0`), its Status test (`0x3c0`) and the three cache-size readers (`0x16ec0`, `0x16ee0`, `0x16f04`) |
| `pk_b` | the boot stage's hand-written helpers and their twins in the main PROM: HEART word accessors, the walking-one register tests, console bring-up, the bank probe and sum, the memory clear |
| `pk_c` | Status and cache routines, the timed waits, register save and restore, the cache-tag routines and the call wrappers, in SGI's instruction sequence |
| `pk_d` | compiled leaf routines, in Rust where it fits: device reads and writes, Config readers, string and checksum helpers, the digit value |
| `pk_e` | the second group: Bridge and HEART set-up, UART routines, lookup and slot helpers, cache sweeps; 32 in SGI's sequence, three Rust leaves |
| `pk_f` | the third group: stack set-ups, the bank probe, clock register test and set-up, the two-processor lock and queue entry, 1-wire ROM reads, vector save and restore, cache geometry and range flush, the HEART peer poll; 33 in SGI's sequence, two Rust clock set-ups |
| `pk_g` | the fourth group: the boot stage's cold-reset code, memory test, error report, start-up and error-register dump, the main PROM's copies of them and its start-up; 11, all in SGI's sequence |
| `pk_h` | the fifth group: the CPU line, the cache tag test, exception save, two Bridge set-ups, the console-variable check, the handler tables, the clock RAM write, the NVRAM check, a 1-wire step and the error dump's copy; 11 in SGI's sequence |
| `pk_i` | the sixth group: the 1-wire part readers, the exception vector install and probe, the copy, console, format and number routines; 12 in SGI's sequence |
| `pk_j` | slice 2: the flash data store walkers, the console-variable table and variable block routines, the print-to-buffer and number-to-text helpers, the string leaves; 26 in SGI's sequence, three Rust string leaves |
| `pk_k` | slice 3, the first 40 of its 175 new functions (the smallest, 8 to 104 bytes): hooks, constant and record accessors, a bit count, a list push, register set-ups, wrappers, two timed waits, a TLB clear; 18 Rust, 22 in SGI's sequence |
| `pk_l` | slice 3, the next 40 (104 to 196 bytes): graphics-board command writers and waits, list walkers, record and slot routines, a string copy, a colour test, an arena allocator; 10 Rust, 30 in SGI's sequence |
| `pk_m` | slice 3, the next 40 (200 to 380 bytes): arena free and aligned allocation, window moves, text and bit-map drawing through an object's methods, SCSI inquiry and command, the date and time, widget and device scans, board command writers; all 40 in SGI's sequence |

Slice 1 (reset to `NVRAM checksum is incorrect: reinitializing.`, [slice notes](slices.d/s1.txt)) executes 193 of the 1,766 functions (56,512 bytes), and all 193 are rebuilt. 196 functions are rebuilt in all (56,612 of the
501,788 bytes of code). The hybrid compares identical to stock on QEMU's `octane` in requests (271,136), RAM stores
(16,671,255, 24,188 folded records) and console (49 bytes), with the two stores of CP0 Count and Random in [divergences.d/s1.txt](divergences.d/s1.txt) excluded; the
[comparison transcripts](../../docs/notebooks/prom/ip30-slice1/comparisons.txt) include four negative tests. 175 rebuilt functions assemble to SGI's bytes (hand sequences: the harness shows
only that their paths are reached) and 21 differ (the cache-size readers, strings, a few register and RAM routines); specs [b](../../docs/research/specs/spec-ip30prom-b.md),
[c](../../docs/research/specs/spec-ip30prom-c.md), [d](../../docs/research/specs/spec-ip30prom-d.md), [e](../../docs/research/specs/spec-ip30prom-e.md), [f](../../docs/research/specs/spec-ip30prom-f.md),
[g](../../docs/research/specs/spec-ip30prom-g.md), [h](../../docs/research/specs/spec-ip30prom-h.md) and [i](../../docs/research/specs/spec-ip30prom-i.md) say what each does. Because the last 34 are SGI's sequences in
assembly, the hybrid image they produce is the third group's byte for byte: the capture of it shows the build and the overlay place them, and the harness scenarios (770 in all) show their paths run. The route from here to NT is in
[the Octane design](../../docs/designs/octane-nt-platform.md#13-the-route-to-nt-through-the-rebuilt-prom).

Slice 2 (reset to `Re-Initializing PDS`, [slice notes](slices.d/s2.txt), spec [j](../../docs/research/specs/spec-ip30prom-j.md)) contains slice 1 and runs 222 functions (62,260 bytes), all rebuilt: 225 functions, 62,360 bytes (12.4%) in all, 29 of
them new in `pk_j`, 26 in SGI's sequence and three Rust string leaves. The hybrid compares identical to stock in requests (272,854), RAM stores (32,586 folded records) and console (144 bytes) with [divergences.d/s2.txt](divergences.d/s2.txt).
The stock run prints nothing on the serial console after that line, so the next slice does not stop on text.

Slice 3 ([slice notes](slices.d/s3.txt), specs [k](../../docs/research/specs/spec-ip30prom-k.md) and [l](../../docs/research/specs/spec-ip30prom-l.md)) runs from reset to the PROM's first graphical screen, `Running power-on diagnostics...` over the Octane welcome picture, and ends at the first run of the
block at flash offset `0x420c4`, where the PROM starts waiting on the clock (instruction 302,541,482). With the graphics board fitted its console is the board's framebuffer, so the serial console says nothing more; the capture runs to 303,000,000
instructions and `promtrace.py --stop-block 0x1fc420c4` ends both traces there. The slice executes 397 functions (131,292 bytes): slice 2's 222 and 175 more (69,032 bytes). The first 120 of the 175 are rebuilt in `pk_k`, `pk_l` and `pk_m`
(345 functions, 81,412 bytes, 16.2%, in all); 55 (49,980 bytes) remain. The capture comparison covers `pk_k` and `pk_l`; `pk_m` (40 functions in SGI's own sequence, [spec m](../../docs/research/specs/spec-ip30prom-m.md)) is checked by the harness scenarios, which reach every instruction of it, because the capture needs a private build that this change did not have. Two comparison rules are new and declared in [divergences.d/s3.txt](divergences.d/s3.txt): graphics-board status polls are one request whatever their pass count, and the flash
erase code the PROM copies to RAM stores a counter-plus-constant deadline that follows the instruction count.

## The little-endian build

SGI's PROM is big-endian code, so a little-endian CPU (QEMU's `x-cpu-byte-order=little` restart, the only way an Octane runs NT: [the Octane design](../../docs/designs/octane-nt-platform.md#13-the-route-to-nt-through-the-rebuilt-prom)) cannot run the rebuilt functions above, which are SGI's sequences. `build.sh --order le OUTDIR` builds `ip30prom-le.elf` with the feature `nt-handover`: a reset path of its own (`src/le.rs`) and the hand-over (`src/handover.rs`, the logic above its board marker is the IP27 and IP35 ports' text, tested by `tools/test_handover.py`). The image holds none of SGI's functions. The reset path:

1. sets Status and Config.K0 = 5 (coherent, which NT copies into its PTEs), reads HEART's processor ID, and parks any processor but 0 in the loop that waits for the layer's restart block (the stage's loop, moved here);
2. adds `0x1f0` to the base of each valid HEART bank descriptor so RAM answers at physical 0 (QEMU's `x-heart-bank-wrap`, the owner's declared approximation, not hardware), with no RAM touched before it;
3. hands the Bridge off, points its direct map at HEART, brings up the IOC3's UART (8N1) for a console, as the layer's own reset code does on the model;
4. reads the record page and the layer through the slot table at flash `0x10000` (`tools/pack/layerslot.py`, the same reader the IP27 and IP35 PROMs use; the packer puts the record page and then the layer at `0x10100`), checks the layer's byte sum and that the descriptors cover the staging area, copies the layer to `0x411000`, writes the saved-data record (board 30, the banks as ranges) at `0x410000` and enters the layer with the record's address in a0.

With the feature `vpro` (the Octane2's build; `boot` passes it when the check has a V12) the reset path starts the V12 at widget 11 between the NVRAM check and the hand-over, as a PROM's graphics console install does (`src/v12.rs`, over `crates/odsy`'s `startup`): the board reset, the command FIFO's set-up and self-test, and the scan-out surfaces at 1280 x 1024, in the order of odsy's `bringup-without-prom.md` and `prom-board-handoff.md` (the IP30 PROM's form). It finds the byte-lane rule that reads the board's identity first, and waits on HEART's free-running counter (12.5 MHz, the counter the stock PROM's timed waits read). SGI's microcode and timing tables are left out (SGI data, not shipped; QEMU's model does not need them), and the line it prints says so. The layer then finds the board by its lane rule and the start-up probe word, and starts nothing. A missing board or a self-test word that never appears is one console line, and the hand-over goes on without a console. Unknown, so not done: the timing-table load and microcode load (odsy documents the writes; the tables are SGI's), and what the stock PROM does after a failed self-test. Ratings: the register writes are odsy's (established and inferred per register in `odsy-defs`); the byte-lane probe, the choice of HEART's counter for the waits and the Status.KX window around the doubleword accesses are ours, run on QEMU's `sgi-odyssey` only.

Any failed check prints a line on the console and halts in the PROM. `tools/mkflash.py PROM_LE_ELF LAYER_BIN OUT` writes the 1 MiB flash image (the layer is devarc's `ip30chain` build, [devarc](../../devarc/README.md)) with `layerslot.py`; the record page it leaves in the slot is the one the PROM reads for the layer's length and sum, and the slot ends below the variable block at `0xf0000`. `tools/test_le_smoke.py` runs the ELF from its reset vector in Unicorn against stand-in devices and checks the staged layer, the record, the console lines and the refusals; the stand-in is ours, not the model's. Not run on QEMU: no guest has booted this path.

Ratings. The descriptor layout (valid bit 31, size in 32 MiB units less one in bits 21:16, base in bits 8:0) is software expectation (Linux `heart.h`, OpenBSD `ip30.h`). The bank wrap is an approximation. The Bridge and IOC3 sequence, and the byte lanes it uses, are what the layer's reset code measured on the model, not what a PROM does. Unknown, so not done: what the stock PROM writes to HEART's memory registers to size and time the DIMMs (the density decoding is not in a held source), the flash's byte lanes for a little-endian CPU on hardware, and any use of the second processor before the layer's restart block exists. The hand-over leaves the secondary-cache and primary-cache state as reset leaves it (the layer runs uncached from KSEG1).

## Rules a rebuilt function lives by

As in [IP27](../../ip27/prom/README.md): `#[inline(never)]`, export name `rb_fn_<offset>`, section `.text.fn_<offset>` (`.text.k1.fn_<offset>`
for the reset alias), SGI's frame size, SGI's instruction count where a timed wait counts them, calls to other functions through `extern`
`fn_<offset>`. Boot-stage code runs with no stack and passes state in registers SGI's callers expect to survive (the walking-one tests keep
the return address in `k1`), so it is hand assembly with named constants, as IP27's reset code is. Not carried over: the byte-sum fix-up (no
sum of the image is known) and the flash-tail overflow functions (see below).

## Flash budget

The image takes 879,312 bytes of QEMU's 1 MiB flash (`0x100000`), leaving 169,264 after it and 49,154 inside it (the `0xff` run at `0x23efe`).
The owner's boot badge ([prom-boot-art](../../docs/designs/prom-boot-art.md)) is 0.75 to 2.8 KB of art data plus about 0.5 KB of code, and goes in
that tail behind the boot-art build switch, off in the comparison build. Nothing of it is drawn.

## Not known yet

- Whether the main PROM checks its own header's word at `0x3000c` or its body, and over which bytes: it is not the plain word or byte sum of
  the body, the segment or the whole image, so a rebuilt image may need the word recomputed. A rebuilt image that boots shows it unchecked.
- The flash that is free. QEMU's `octane` has 1 MiB (`0x100000`), leaving 169,264 bytes after the image; the fitted part is not identified
  (the Bridge supports up to 4 MiB). `build.rs` refuses overflow code until the free flash and the PROM's own reads of it are measured.
- Whether the PROM copies itself to RAM. Slice 3 still runs it from flash: of its blocks only 55 lie outside the flash windows, 8 at the exception vector and 47 in RAM at `0x20f26900` to `0x20f26cc0`. That RAM code
  writes command words (`0x4040`, `0x4650`, `0x7070`) to the boot flash and stores a counter-plus-12,500 deadline each time round, which looks like the flash write or erase code the PROM copies out of the flash it is rewriting (inferred).
