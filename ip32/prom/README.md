# windo2 PROM rebuild

SGI's O2 PROM 4.18 (and 4.8), rebuilt in Rust a stage at a time and checked against the stock image
by what it does to the machine. Today that is the first-stage loader (`sloader`, both releases): the
reset sequence, the cache-resident stack, the segment finder, the hand-off to `post1` and the serial
recovery loader; `post1` (4.18): memory sizing, the first-page test, the power-on diagnostic and
the firmware copy; and, a module at a time, the 4.18 `firmware` segment (see below). The `env` and `version`
segments are SGI's, unchanged. No SGI code or data is in this
repository; images come from the user.

| Path | What |
|---|---|
| `sloader/` | the crate; `address-map.txt` (4.8: `address-map-4.8.txt`) names each stock range and the Rust item that replaces it |
| `sloader/tests/` | unit tests against answers recorded from the stock loader under Unicorn (PROM 4.8's reset code; 4.18's runs in `tools/promdiff`) |
| `functions.txt` | the stock loader and post1 routines promdiff enters, for `tools/promdiff --machine ip32` |
| `firmware-functions.txt` | the stock firmware routines promdiff enters, for `--machine ip32fw` |
| `post1/` | the crate; `address-map.txt` names each stock range and its Rust item; `tests/` has the host unit tests |
| `firmware/` | the crate for the `firmware` segment; `address-map.d/` has one map file per module |
| `firmware-modules.json` | the module map of the 4.18 firmware segment: which functions make up each module, what it depends on and which stage rebuilds it |
| `tools/` | the recorders, the build checks and the map check |
| `../../tools/pack` | puts segments back into a flash image |
| `../../tools/compare` | captures a PROM run on QEMU's `o2` and compares two traces |

Build and test, in containers (nothing is installed on the host; `CONTAINER_ENGINE` is Launcher's
`tools/container-engine` or podman):

```sh
ip32/toolchain/test.sh sloader                       # cargo test
ip32/toolchain/build.sh sloader mips-r5000-none OUT  # OUT/sloader.bin, sloader.elf
```

One source tree builds both releases. PROM 4.18 is the default; the cargo feature `prom-4-8` builds
PROM 4.8's loader (`build.sh sloader mips-r5000-none OUT prom-4-8`, `test.sh sloader --features
prom-4-8`). The checks that know addresses take `--rev 4.8` (`check_build.py`,
`asm_scenarios.py`, `record_segment.py`), `check_map.py` takes `address-map-4.8.txt`, and the
unit test picks the 4.18 or 4.8 recorded fixtures from the build under test. The 4.8 installer image
is sha256 `820585be...`; its loader differs from 4.18's in the warm start, the CPU test and where
the code from the stack routine on sits.

Everything that needs the user's image takes its path or an unpack of it and skips without:

```sh
promkit unpack ip32prom.image --out UNPACK            # sgi-retools; 4.18 is sha256 11230c35...
python3 tools/pack/pack.py UNPACK/ip32prom.image.prom.json mixed.bin \
    --replace sloader=OUT/sloader.bin --env console=d --env AutoLoad=No
python3 tools/pack/check_image.py PROMKIT mixed.bin UNPACK/ip32prom.image.prom.json \
    --replaced sloader --env console=d --env AutoLoad=No
python3 ip32/prom/tools/check_build.py OUT/sloader.elf OUT/sloader.bin ip32/prom/sloader/src OBJDUMP NM
python3 tools/compare/scenario.py --origami LAUNCHER --qemu QEMU --firmware mixed.bin \
    --out CAPTURE --stop-text 'Option? '            # then tools/compare/promtrace.py diff
```

The Unicorn-based recorders (`tools/record_segment.py`, `tools/asm_scenarios.py record`) run in
sgi-retools' toolchain container and regenerate the recorded answers from the stock image.

post1 is built, packed and checked the same way, on the 4.18 image, with its own checks and map:

```sh
ip32/toolchain/test.sh post1
ip32/toolchain/build.sh post1 mips-r5000-none OUT
python3 tools/pack/pack.py UNPACK/ip32prom.image.prom.json mixed.bin --replace post1=OUT/post1.bin \
    --env console=d --env AutoLoad=No
python3 ip32/prom/tools/check_post1.py OUT/post1.elf OUT/post1.bin ip32/prom/post1/src OBJDUMP NM
python3 ip32/prom/tools/check_map.py --window 0xbfc04400 0xbfc09144 --window 0xa0004000 0xa0006150 \
    ip32/prom/post1/address-map.txt OUT/post1.elf NM EXECUTED.txt   # promtrace.py executed STOCK_TRACE --window ...
python3 tools/compare/promtrace.py diff STOCK_TRACE OURS_TRACE --ram --to-firmware \
    --allow ip32/prom/divergences.txt
```

`tools/post1_scenarios.py` runs `post1` under Unicorn (`tools/post1_harness.py`) against scripted
memory banks, CRIME and UARTs: failure paths and CPU families the model never takes. `diff STOCK OURS`
compares two flash images scenario by scenario; `qemu-check` confirms the harness reproduces a QEMU
trace of the stock image, so its verdicts mean something. `post1/tests/harness-fixtures.json` holds
the recorded stock answers that `test_post1_harness.py` (with `SHOJI_STOCK_PROM`, `SHOJI_POST1_BUILD`)
holds the build to. `tools/promdiff` runs the same 24 scenarios against SGI's segment (`--machine ip32 --only whole.`).
The harness runs a MIPS IV core model (`UC_CPU_MIPS64_VR5432`) because the rebuild
uses `movz` and `movn`, and decodes memory accesses in its per-instruction hook: a Unicorn memory hook
makes a branch whose delay slot stores run its target twice.

## The firmware segment

`firmware-modules.json` divides the 4.18 `firmware` segment into 91 modules. Slice 1 is the serial console path to
the first `Option? ` of the text-mode menu with console=d and AutoLoad=No: start-up, CPU and cache set-up, exception
vectors, the environment, memory sizing and clearing, the system parameter block and the ARCS vector, the serial
driver and the path that opens it, the C library those use, the power-on message and the menu loop. What the stock
boot also does before the menu and slice 1 does not rebuild yet (the graphics console, i2c, PCI, SCSI, ethernet,
keyboard, audio, the other devices of the configuration tree) is named in `divergences.txt`, as stock requests the
comparison leaves out; `tools/skipwin.py` writes those lines from the module map and a stock trace. The rebuilt
firmware makes the same 529,659 requests as the stock one from reset to the first `Option? `, the same serial bytes
and the same contract memory below 0x2000, on QEMU's `o2` (R10000), and leaves the `env` and `version` segments'
bytes as it found them. `tools/check_modules.py` checks the map against the stock run's executed blocks, and
`check_map.py` that every executed block has a Rust item (`firmware/address-map.d/`, concatenated).

```sh
ip32/toolchain/build.sh firmware mips-r5000-none OUT
python3 tools/pack/pack.py UNPACK/ip32prom.image.prom.json mixed.bin --replace sloader=SL.bin --replace post1=P1.bin \
    --replace firmware=OUT/firmware.bin --env console=d --env AutoLoad=No
python3 ip32/prom/tools/check_firmware.py OUT/firmware.elf OUT/firmware.bin ip32/prom/firmware/src OBJDUMP NM
python3 tools/compare/promtrace.py diff STOCK_TRACE OURS_TRACE --ram --whole-run --allow ip32/prom/divergences.txt
python3 ip32/prom/tools/check_map.py --window 0x81000000 0x81060000 MAP.txt OUT/firmware.elf NM EXECUTED.txt
    # MAP.txt is `cat ip32/prom/firmware/address-map.d/*.txt`; EXECUTED.txt is promtrace.py executed on the stock
    # trace, once with --window 0x81000000 0x81060000 and once with 0xa1000000 0xa1060000
```

Slice 2 is the graphics console: GBE bring-up and its drawing operations, the DMA tile pool, the i2c bus and the video
chips, the PS/2 keyboard and mouse, the CRM display driver, the graphics terminal and the GUI toolkit with the graphical
menu (53 of the 91 modules are rebuilt). Its fonts, icons and logo are not in the repository: `build.rs` copies the byte
ranges `assets.d/*.txt` names out of the user's unpacked stock segment (`SHOJI_PROM_FIRMWARE=UNPACK/segments/firmware.bin`
for `ip32/toolchain/build.sh`; without it they read as zeros). The console=g run to the idle menu is compared with
`--until-idle`, which drops the input polls the idle menu ends in, and the screendump `scenario.py --screendump
shot.ppm` takes at the end is compared byte for byte with stock's:

```sh
python3 tools/pack/pack.py UNPACK/ip32prom.image.prom.json mixed-g.bin --replace sloader=SL.bin --replace post1=P1.bin \
    --replace firmware=OUT/firmware.bin --env console=g --env AutoLoad=No
python3 tools/compare/scenario.py --origami LAUNCHER --qemu QEMU --firmware mixed-g.bin --out CAPTURE --stop-ic 2000000000 \
    --tb --limit 40000000 --screendump shot.ppm
python3 tools/compare/promtrace.py diff STOCK_TRACE CAPTURE/trace.jsonl --until-idle --allow ip32/prom/divergences-g.txt
cmp CAPTURE/shot.ppm STOCK_SHOT.ppm
```

The stock g capture is a 2.8 GB trace; keep its first 1.6 million records. `tools/skipwin.py` writes the skip windows of
either capture; a few of the requests of omitted installers come from the shared delay and read helpers and are listed by
hand in the divergence files.

Slice 3 is the integration slice: modules rebuilt on their own branches and merged here (39 of the 91). They are the
cache routines of the R5000, R4x00, R46xx and RM7000, the MACE PCI bridge, the three program loaders and the ARCS loader,
the flash writer, the reset, power-off and halt handlers, the exception reports, the audio chime, the SCSI glue, command
layer, disk and tape drivers, the Adaptec controller driver, the volume header and tape directory filesystems, the network
stack and loaders, the MACE Ethernet driver, the menu items, the install-drive choice, the text prompts, the date command
and the clock, the boot variable check, the password commands and prompt, the command monitor with its memory, environment
and hardware inventory commands, Start System with boot, single and go, and a few libc pieces. With the first two slices
that makes 91 of the 91 rebuilt. The 91st, `ip32-alt-copy`, is an older copy of the platform file that nothing calls, so it is not in
the image and no boot trace reaches it. For this module alone, "equal to stock" means the scenario comparison: the `fixture` build keeps its
routines (at 0x810a0000, past the segment, since they no longer fit the first chunk) and `tests/record/ip32_alt_copy_compare.py` runs each one
and SGI's under Unicorn (13,600 scenarios, 400 for each of 34, no difference; `--missed` lists the stock instructions no scenario reaches and
`spec-fw-ip32-alt-copy.md` says why). `tests/record/ip32_alt_copy_qemu.py` plans 242 scenarios over 25 of the 32 routines to call on QEMU's `o2`, beside SGI's, through the gdbstub; it has not been run yet (the spec names the seven it leaves out and why). The module map marks it `in_image: false`; `check_modules.py` holds it to that, and `check_map.py` fails if
the image has a symbol of it or the stock boot runs a block of it. The production `firmware.bin` (proof build, R5000 offering, with the stock
segment's assets) is byte for byte the same with and without the module: sha256 `aa31eda63445...`.
Two stubs stop the machine when reached. Private vector 1 in the environment commands (stock 0x8100b0ec) is in the private vector table
(`spb_vectors.rs`) and halts at `unreached`. The terminal path of `console_mode_switch` (`libc_stdio/console.rs`) halts the same way, and
`autoboot_check.rs`, `halt_restart.rs` and `menu_actions.rs` call it, and it stops only when the console answers the terminal query. Three more `later!` entries in `later.rs` (a second
`private_vector_1`, and two routines of the byte-swap and checksum module at 0x8104100c and 0x81041028) are called by nothing. Private vector 1
copies up to 324 bytes of the default variable table (26 entries and a terminator of name pointer, default pointer and zero) to the caller's
buffer and returns 324 less the count. `assets.d` cannot supply that table: it holds addresses of strings in the stock segment's read-only data,
and a copy lands in our blob at our own addresses, so callers would get pointers into stock's layout, where our image has other bytes. The way
to close it is to build the table from `DEFAULTS` in `env_core.rs` at the call and compare it with stock's under Unicorn, reading each pointer as the
string it names; that is not done.
The three request comparisons match stock with no skip windows: 1,117,965 requests to the first `Option? ` on console=d,
1,198,559 to the idle menu on console=g (screendump identical), and 338,799 on the R5000 offering, which has its own list,
`divergences-r5.txt`. The divergence lists hold only the declared RAM differences.
The boot variable check is called from the start-up. The start-up's last call reads the clock and drops the result, as
SGI's does; the comparison caught it missing once the clock was rebuilt.
The password check runs when a menu item is chosen. On console=d, `dlg.sh` plays Install System Software against stock with no
password, with one seeded (`SEED`, `CLEAR_INPUT=1`) and with the bypass jumper on; the consoles matched when the check landed,
and the Install screen with Esc still matches now that the Ethernet installer is rebuilt. The monitor with `hinv` matches too.
`tools/run/` holds the scripts that pack, capture and compare (`run-d.sh`, `run-g.sh`, `run-r5.sh`, `dlg.sh` for a
console dialogue, `mon-dialogues.sh` for the command monitor, `mem-dialogues.sh` for its memory commands and
`boot-dialogues.sh` for Start System, boot, single and go); they read the scratch, build and QEMU paths from `M5_RUN`,
`M5_BUILD`, `M5_ORIGAMI`, `M5_QEMU` and `M5_QEMU_R5K`.

Known limit: `run-r5.sh` needs an Launcher whose `run prom` accepts `--cpu` on the o2. Launcher main has refused it since
2026-11-08 ("o2 has one processor"), and its o2 launch always builds the catalogue's default module, so no `--set` or `--topology` reaches the R5000 offering. The script fails at launch on main; use an older checkout in `M5_ORIGAMI` until main selects the module.

The stock capture (`scenario.py ... --ram --tb --stop-text 'Option? '`, limit 40 million records) takes about four
minutes for the rebuilt image and two for the stock one. Host tests: `ip32/toolchain/test.sh firmware`.

The Adaptec SCSI driver (`scsi-adaptec`) is in slice 3, with the PCI scan that calls it, so the boot's stock requests from
the PCI scan on are compared like any other.

The routines the boot never runs (negotiation, abort, request sense) are checked one by one against the stock ones under
Unicorn: build with `--features fixture`, then run `firmware/tests/record/adaptec_compare.py` in the toolchain container (the
spec has the commands):

```sh
SHOJI_PROM_FIRMWARE=UNPACK/segments/firmware.bin sh ip32/toolchain/build.sh firmware mips-r5000-none OUT fixture
python3 -I ip32/prom/firmware/tests/record/flat.py UNPACK/segments/firmware.bin UNPACK/ip32prom.image.prom.json > W/fw418.flat
# W also holds OUT/firmware.elf, its `mips-linux-gnu-nm -C -n` as firmware.nm, firmware-modules.json and rec/ (the recorders);
# in the toolchain container, with W at /work: python3 -I rec/ip32_alt_copy_compare.py --seeds 400   (about two minutes)
```

## Little-endian build

The O2's byte order is a strap on the CPU module's mode ROM, which software cannot change, so a little-endian O2 is a
declared module population (QEMU: the catalogue setting `big-endian=off`). Every crate builds for it from the same source:
`ip32/toolchain/build.sh CRATE mipsel-r5000-none OUT` (the firmware is built at -Oz and two big modules sit in the
25 KiB below the cache routines, because a reversal at every word does not fit SGI's first chunk at -Os).

Rule: a little-endian CPU reaches the same bytes at the same addresses and reads them in its own order. Words on a
bus (CRIME, MACE, GBE, flash headers) and the tables SGI defines (the system parameter block, ARCS tables, file entries,
the env segment) stay big-endian, so the accessors in `hw.rs`, `be.rs` and the loaders' `hw.rs` reverse each word; they
are the identity on a big-endian build. Memory that only Rust touches stays in the CPU's order, and a few records are
copied across the boundary (the driver request in `console_serial.rs`, tree components in `config_tree_core`).

```sh
LE=1 ip32/prom/tools/run/run-d.sh SHOJI_DIR OUT/firmware.bin TAG     # with the little-endian sloader and post1 in $O
LE=1 ip32/prom/tools/run/run-g.sh SHOJI_DIR OUT/firmware.bin TAG
```

`LE=1` starts the CPU little-endian, decodes its trace by byte address (`--ours-le`), adds `divergences-le.txt` and lists each
divergence window (`--resync`). The `dev le` line it relies on is a five-line change to the Launcher plugin
([patch](../../docs/notebooks/prom/o2-le/pc-trace-dev-le.patch)).

Known limit: Launcher main's pc-trace plugin has no `dev le` line (the plugin rejects the capture with "invalid dev line"),
and the patch above no longer applies to its context, so the little-endian comparison cannot run against Launcher main
until the plugin is updated there.

## Assembly that stays

The rebuild is Rust. Assembly is allowed only for what Rust cannot express: CP0 moves, `cache` operations, `eret`, exception vectors, the
start before a stack exists. A routine that merely issues those in a loop is Rust around one-instruction `asm!` blocks, as the cache routines
in `cpu.rs`, `cache_op_stubs.rs`, `cache_r4x00.rs`, `cache_r5000.rs` and `cache_rm7000.rs` are. One use of `asm!` reads the caller's `$9`
(`icache_fill_tags` ANDs its argument with it, as SGI's does). Files that still hold `global_asm!`, and why:

- `firmware/src/exception_vectors.rs`: the four exception entries and the context save and restore; they run with no usable stack and every register live, ending in `eret`.
- `firmware/src/traps.rs`: the four vector stubs, byte-for-byte code copied to the bottom of RAM at fixed offsets, each saving one register and jumping through the parameter block.
- `firmware/src/start.rs`: the segment header and `fw_entry`, which zeroes the RAM that includes the stack before setting `$sp`.
- `firmware/src/text_prompts_target.rs`: `text_prompts_resume`, a jump-buffer resume point that tail-jumps through a pointer with `ra` and `sp` untouched; stable Rust has no guaranteed tail call.
- `firmware/src/memory_commands/device.rs`: `call_on_stack` flushes the caches, then moves `$sp` to another stack and calls on it; Rust cannot write `$sp`.
- `post1/src/boot.rs`: the segment header, the entry branch and `copy_stub_start`, a 7-instruction copy loop whose bytes are copied to RAM and run there, so its length and position independence are part of the contract.
- `post1/src/cache.rs`: cache and TLB initialisation. It invalidates the whole cache the stack lives in and issues each CP0 and `cache` request in SGI's order, so no compiler-made frame can exist (the same routine as `sloader`'s).
- `sloader/src/reset.rs` (first block): the reset vector, boot-exception vectors, warm start, cache and TLB initialisation and the stack builder: nothing here may touch RAM or the stack, and `.org` pins the addresses other code depends on.
- `sloader/src/reset.rs` (second block): five ARCS slot thunks at fixed offsets (`.org` 0x00, 0x2c, 0x58, 0x84, 0xb0) that call `reenter` with a reason. Each is a plain call with a constant argument, so they could be Rust; they stay assembly only for the offset pinning, which Rust cannot give a function. Not converted.
- `unpack/src/main.rs`: `_start`, which sets `$sp` and jumps to Rust.

## Boot art (build option)

Each PROM builds in two variants, chosen by `SHOJI_VARIANT` for `ip32/toolchain/build.sh`. `proof` (the default) is the stock-comparison
build with no art, byte for byte what it was; `run-d.sh`, `run-g.sh` and `run-r5.sh` compare it with stock. `ship` adds the `boot-art` feature,
which draws the "SHOJI powered" badge under "WELCOME TO" on the graphical menu and prints `SHOJI powered` above "System Maintenance Menu" on a
serial console; `tools/bootcheck/boot o2-prom-desktop` builds and boots it. Both ship builds differ from proof: the big-endian one draws the SGI tube cube left of the badge and the little-endian one the NT 4.0-era flag (the
big-endian ship build links at -Oz, which `build.sh` selects for it). The firmware draws the lockup through `crates/shojiart` (`firmware/src/boot_art.rs` adapts the toolkit's pen to its canvas), whose
data `docs/designs/prom-boot-art/render.py --art` generates; [the design](../../docs/designs/prom-boot-art.md) has the details and `render.py --verify` checks a screendump.
The `arcfw` feature no longer implies the art; the ship build adds it.
The ship build also runs a chrome glint over the lockup while the menu waits for a key (the Esc wait and the autoboot countdown) and adds no delay; proof does not. It is built and unit-tested, not yet seen on a boot.

## NT ARC layer (build option)

`ip32/toolchain/build.sh firmware mipsel-r5000-none OUT arcfw` builds the little-endian firmware with `arcfw.rs`, and Start System then
first offers the boot to the flash segment `arcfw`. The segment is the body `devarc/build.sh o2prom OUT` makes (`flash-o2prom.bin`), added after
`version` with `python3 tools/pack/pack.py ... --append arcfw=FILE`. The PROM copies it to RAM (the layer is linked for RAM, not for a flash address) and calls it with a table of its own console, SCSI, environment and cache routines (`crates/arcfw/src/promsvc.rs`); the layer builds NT's
tables and runs the loader named by `OSLOADER`. With the option off the image is the plain rebuild. The design is the O2 section of
[authentic-firmware](../../docs/designs/authentic-firmware.md); `tools/bootcheck/boot o2-prom-desktop` boots NT from such an image.

## Dual-order image (prototype)

One 512 KiB flash that boots SGI's PROM 4.18 rebuilt big-endian (the stock-comparison build, at -Oz) on a big-endian module and the
little-endian rebuild with the NT ARC layer on a little-endian one. The design is [dual-boot-image](../../docs/designs/dual-boot-image.md);
`tools/pack/dualpack.py image` packs it (parts: both orders' `sloader`, `post1`, `firmware`, and `unpack/`, stage two).

- The flash starts with words both orders run (`dualpack.py start_block`): each CPU reaches its own first-stage loader. The big-endian loader and
  `post1` sit at SGI's offsets; the little-endian ones sit `SHOJI_FLASH_SHIFT` (`dualpack.py shift`) up, built with that variable set
  (`toolchain/build.sh` forwards it), and the little-endian loader takes the `post1` after itself.
- The `firmware` segment is a load map of one chunk: stage two. `unpack/` has a build per byte order; a thunk at the chunk's entry branches to the
  CPU's own. One LZMA stream holds the big-endian RAM image, then the little-endian one with its code words swapped. The big-endian build stops
  after the first image, the little-endian one decodes both into scratch and swaps its code back (`ip27/prom/unpack/src/lzma.rs` is the decoder, shared with the IP27 unpacker).
- Stage two sends a dot to UART A for every 64 KiB it decodes (the decoder's `tick`), after setting the port up at 9600 baud, so the step is never silent for 100 ms: at most 36.7 ms measured, 5 dots big-endian and 11 little-endian. A graphical console shows nothing there. `dualgaps.py` measures it from a capture and `dualcount.py` under Unicorn.
- With `arcfw` the layer segment is stored packed (`dualpack.py image --pack-arcfw`) and decoded when Start System offers the boot to it.
- `divergences-dual.txt` lists what the big-endian comparison adds for the unpack step. `tools/bootcheck/boot o2-prom-desktop` with `PROM_DUAL=1` builds the image from the ship builds of both firmwares and boots it little-endian.
- `tools/run/ship-image.sh SHOJI_DIR OUT` builds the ship image into `OUT/prom.bin` with no boot and ends with `dualpack.py check`, which `o2prom_image`
  runs after every dual pack: the image is within 524,288 bytes, every segment's sums are good, both halves decode from the stream equal to their
  builds, the little-endian loaders and the packed ARC layer equal theirs. The stream stays lc 1, lp 2, pb 2: no other setting, encoder or order saved more than 0.19 percent ([notebook](../../docs/notebooks/windo2.md#2026-11-29-tuned-lzma-on-the-o2-dual-stream-keep-lc-1-lp-2-pb-2)).
- `PROM_VARIANT=proof` makes `o2prom_image` (`tools/bootcheck/o2prom-image.sh`) build every firmware in the image with no art; the default is `ship`, which `boot` uses.
  `run-dual-d.sh SHOJI_DIR [d]` builds that proof image with `console=d AutoLoad=No`, captures the big-endian half on QEMU's o2 to `Option? `
  (`--ram --tb`) and runs `promtrace.py diff --ram --whole-run` against `$M5_RUN/cap-stock-d` with `divergences.txt` and `divergences-dual.txt`.
  `run-dual-d.sh SHOJI_DIR g` runs `console=g` to instruction 2,000,000,000 (`STOP_IC`), diffs with `--until-idle` against `cap-stock-g`
  (`divergences-g.txt` and `divergences-dual.txt`) and `cmp`s its screendump with stock's `shot.ppm`. It needs `WORK`, `M5_RUN`
  (`unpack/` and the stock captures; `PROM_UNPACK` overrides the unpack), `M5_ORIGAMI` and `M5_QEMU`; `LIMIT` caps the records and `MONITOR` is as in `run-dual-g.sh`.
  Output goes to `$WORK/dual-proof/MODE/` (`diff.txt`, `hashes.txt`); the exit status is the comparison's.

```sh
python3 tools/pack/dualpack.py measure BE_FIRMWARE.bin LE_FIRMWARE.bin      # stream sizes, techniques on and off, r
python3 tools/pack/o2overlay.py BE_FW BE_NM LE_FW LE_NM EXECUTED            # what cold-module overlays cost the stream
python3 tools/pack/dualpack.py check DUAL.bin --be-fw BE_FW --le-fw LE_FW [--arcfw LAYER]  # size, sums and both halves against their builds
python3 tools/pack/dualcount.py DUAL.bin                                    # stage two's instructions, dots and longest silence per byte order (Unicorn)
python3 tools/pack/dualgaps.py TRACE.jsonl                                   # the same for the big-endian half, from a pc-trace capture
```
