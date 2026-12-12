# Indy and Indigo2 PROM rebuild

SGI's Indy and Indigo2 PROM (IP24 5.3 Rev B10 first, IP22 5.3 Rev E second; 32-bit, big-endian R4000 family), rebuilt in Rust a function at a time and checked
against the stock image by what it does to the machine on iris. The method is the IP27 rebuild's ([ip27/prom](../../ip27/prom/README.md), [the PROM pipeline
design](../../docs/designs/prom-rust-pipeline.md)); the first step of the ladder in [authentic firmware](../../docs/designs/authentic-firmware.md). No SGI code or data is in this
repository: images come from the user. The directory is `ip22/prom`, as `ip32/prom` is the O2's, beside the Indy's HAL; the crate is `ip24prom`.

The image is one flat 524,288-byte part that runs from flash through the reset-vector alias `0xbfc00000` and, once the caches are up, `0x9fc00000`: the same bytes under both.
`0x00000`-`0x0003c0` is the reset-vector table (`j` slots 8 bytes apart, all but the first landing on one handler), `0x003c0` the reset routine, `0x4a8a0` where the code ends and the
PROM's strings, tables and environment records begin. Every rebuilt function is a Rust function with the section `.text.fn_<flash offset>`, and `build.rs` links it at SGI's address
for that function, so code pointers the PROM stores and every `jal` into it still land. A function SGI's image has and the rebuild does not yet is called through the symbol
`fn_<offset>`; its bytes stay the user's.

| Path | What |
|---|---|
| `src/pk_*.rs` | one module per work package: a flash range each (below) |
| `functions.txt` | flash offset, size and neutral name of every function; `data_<offset>` entries are inline text the compiler left between functions |
| `hand.txt` | starts and removals set by hand (none yet) |
| `executed.d/s1.txt`, `s2.txt`, `slices.d/` | the blocks stock ran in slices 1 and 2 and what each slice is (slice 1: reset to the first console line, complete; slice 2: reset to the menu's `Option? `, 215 of its 258 more functions rebuilt) |
| `slice3prog/` | slice 3's test program, our own code: the stock PROM loads it from a volume header and it prints one line through ARCS Write (`build.sh OUT` writes `OUT/slice3prog.elf`; unproven: slice 3 is not captured, [definition](slices.d/s3.txt)) |
| `divergences.d/` | what the comparison is allowed to differ in, one line each |
| `targets/mips-r4000-none.json` | 32-bit big-endian MIPS III, o32 |
| `src/ostype.rs`, `tools/test_ostype.py` | the `os-type` feature's os_type check: the table byte and checksum, the EEPROM write and the restart; host tests, not hooked in (below) |
| `build.sh` | builds `ip24prom.elf` in the toolchain image (`FEATURES=boot-art` for the badge switch) |
| `../../tools/pack/funcmap.py --text`, `overlay.py --profile ip24`, `modmap.py`, `asmgen.py` | the function list, the overlay of the ELF onto the user's image, the module map, and the `naked_asm!` item for one function of the user's image (`asmgen.py IMAGE functions.txt OFFSET NAME`, run in the toolchain image) |
| `../../tools/compare/scenario.py --machine indy`, `promtrace.py --machine indy` | the iris capture and the comparison |
| `../../tools/promdiff/run.py --machine ip24` | the Unicorn differential harness (`scenarios_ip24.py`) |

```sh
python3 tools/pack/funcmap.py ip24prom-5.3revB10.bin --code-end 0x4a8a0 --slots 0x400 --text --hand ip22/prom/hand.txt --name "IP24 5.3 Rev B10" > ip22/prom/functions.txt
ip22/prom/build.sh OUT                            # OUT/ip24prom.elf
python3 tools/pack/overlay.py --profile ip24 ip24prom-5.3revB10.bin OUT/ip24prom.elf ip22/prom/functions.txt hybrid.bin
python3 tools/compare/scenario.py --iris IRIS --iris-src IRIS_SRC --machine indy --firmware hybrid.bin --out CAPTURE \
    --limit 400000 --ram --tb --stop-text 'Running power-on diagnostics...'
python3 tools/compare/promtrace.py --machine indy diff STOCK_TRACE CAPTURE/trace.jsonl --ram --whole-run --allow ip22/prom/divergences.d/s1.txt
python3 tools/compare/promtrace.py --machine indy files STOCK_CAPTURE CAPTURE --mask nvram.bin:0-14
# slice 2 (reset to the menu's `Option? `): capture with --limit 30000000 --stop-text 'Option?' and compare with both lists
python3 tools/compare/promtrace.py --machine indy diff STOCK_TRACE CAPTURE/trace.jsonl --ram --whole-run --allow ip22/prom/divergences.d/s1.txt --allow ip22/prom/divergences.d/s2.txt
```

## The iris build

The Indy runs only on iris, and the comparison needs iris's bus trace: `det/prom-trace` (head `d72c461e1`, which also records CP0 reads; its traces equal those of the earlier head `d8231dfc0`), built with
`--features ci_clock` (add `developer` only for PC breakpoints in the JIT; the JIT does not record `mfc0`, so reference captures use the interpreter). It is not on iris `main` yet. The `ci_clock` feature puts the CP0 counter, the memory controller's refresh, watchdog and RPSS counters, the
8254 and the DS1386 on the machine's instruction count, which is what makes two runs of one image identical. The build is the Launcher tool's
`iris-build --src IRIS_TREE -- cargo build --release --bin iris --features ci_clock` (2 minutes 20 seconds from cold). `scenario.py` starts the machine parked (`--ci`), turns the trace on
with `bus trace start FILE limit N ram blocks`, starts it, and cuts the trace after the console byte that completes the stop text.

## os_type

`build.sh --features os-type OUTDIR` compiles `src/ostype.rs` ([os-type](../../docs/designs/os-type.md)): the choice is byte 242 of the 256-byte settings table in the DS1386's battery RAM (one of the eight bytes the table lists as free; whether IRIX uses them is unknown), kept valid by the table's checksum, which the code recomputes after the write. For NT on a big-endian start it flips both byte-order bits of the CPU-board EEPROM's word 0 (mask `0x8400`, with a timeout the stock write wait lacks), reads them back, and stores `WR_ST` with `LITTLE` to CPUCTRL0 at the big-endian view `0xbfa00004`. It refuses an invalid table, a word 0 whose two bits disagree, and a restart that did not latch (word 0 already little-endian), and then writes nothing. Nothing calls it: the stock reset routine flips a little-endian start straight back, and there is no little-endian Indy PROM yet, so the feature's image is the stock one byte for byte. Unknown: whether `WR_ST` reloads the EEPROM and `LITTLE`, and the Indigo2's store (the HPC3's EEPROM, not the DS1386). Host tests: `python3 -m unittest test_ostype` in `tools/`.

## Work packages

| Module | Flash range |
|---|---|
| `pk_a` | leaf routines and wrappers of slice 1: `0x019d4`, `0x0355c`, `0x028c4`, `0x028e4`, `0x02924`, `0x02944`, `0x029e4`, `0x0afcc`, `0x0afe4`, `0x0bcf8`, `0x0bdec`, `0x0bdf8`, `0x0ea90`, `0x0eaa0`, `0x0eaac`, `0x34a40`, `0x34a64`, `0x3a0a0`, `0x3e230`, `0x3e238`, `0x3e250`, `0x3e294`, `0x3e3e0`, `0x433f0`, `0x4419c`, `0x441d0`, `0x44770`, `0x48b20` |
| `pk_b` | the next small routines of slice 1 (19): `0x01860`, `0x01984`, `0x01e00`, `0x01e34`, `0x01e68`, `0x02830`, `0x04798`, `0x047d8`, `0x0b028`, `0x0be10`, `0x0dc14`, `0x0e5e8`, `0x0e618`, `0x132d0`, `0x1ff90`, `0x34d9c`, `0x42030`, `0x42064`, `0x44100` |
| `pk_c` | the next routines of slice 1 (21; `0x11050` is Rust): `0x009d4`, `0x00d58`, `0x00dcc`, `0x041d4`, `0x046f0`, `0x0c54c`, `0x0db04`, `0x0e590`, `0x0e648`, `0x0e69c`, `0x110b0`, `0x1111c`, `0x11050`, `0x11684`, `0x116e8`, `0x15c40`, `0x2ce34`, `0x31418`, `0x3e400`, `0x426b0`, `0x43404` |
| `pk_d` | the next routines of slice 1 (23, all SGI's instructions in assembly; `0x01a5c` and `0x01b08` keep values in floating-point registers, which the soft-float target writes as `.word`): `0x01a5c`, `0x01b08`, `0x01f2c`, `0x03de0`, `0x0adf4`, `0x0cf58`, `0x0db98`, `0x0e4d0`, `0x0f7b0`, `0x10a40`, `0x10ab8`, `0x115f0`, `0x17068`, `0x198e4`, `0x20388`, `0x2ce8c`, `0x39680`, `0x3cda8`, `0x3ce24`, `0x3d8f4`, `0x3df58`, `0x3e46c`, `0x447a8` |
| `pk_e` | the next routines of slice 1 (16, all SGI's instructions in assembly): `0x00a3c`, `0x018a8`, `0x01a00`, `0x040b0`, `0x04228`, `0x0ca28`, `0x0d9c8`, `0x0e14c`, `0x0edf8`, `0x11508`, `0x1f91c`, `0x31490`, `0x3d978`, `0x43484`, `0x43764`, `0x4485c` |
| `pk_f` | the next routines of slice 1 (11, all SGI's instructions in assembly; `0x03eb0` borrows `fp` and `ra` and `0x039e0` returns through `k1`): `0x039e0`, `0x03eb0`, `0x00bd0`, `0x0eac0`, `0x0ec54`, `0x1f770`, `0x30fc0`, `0x33f70`, `0x3c144`, `0x3cac0`, `0x42710` |
| `pk_g` | the next routines of slice 1 (10, all SGI's instructions in assembly; `0x01640` keeps `ra` in `t8` and borrows floating-point registers, `0x01ff4` calls two routines through their uncached addresses and `0x0e2c4` returns through the caller's alias): `0x030b4`, `0x0f0b0`, `0x0e2c4`, `0x01640`, `0x0d360`, `0x311e0`, `0x01ff4`, `0x0f568`, `0x0f2ac`, `0x1756c` |
| `pk_h` | the last nine routines of slice 1, which completes it (all SGI's instructions in assembly; `0x00000` is the vector table and `0x003c0` the reset routine, which keeps four more entry points in its range, `0x01070` returns through `k0`, `0x04350` through `k1` with its result in `sp`, `0x30590` owns `k0` and `k1` and ends in `eret`s and `0x3d044` jumps through a table): `0x00000`, `0x003c0`, `0x01070`, `0x04350`, `0x04830`, `0x20440`, `0x30590`, `0x3c620`, `0x3d044` |
| `pk_i` | the first 53 routines of slice 2 (46 byte-identical to SGI's: 41 in assembly and five Rust that compile to the same bytes; seven Rust that differ), small functions it runs that were not rebuilt, with the idle poll's `0x0ccf4` and `0x3371c`: constant and pointer leaves, Status, Cause and control-register moves, argument slots in the caller's frame, wrappers and block clears (all in spec i) |
| `pk_j` | 44 more routines of slice 2, the next smallest, 84 bytes or less (nine Rust, 35 in assembly; [spec j](../../docs/research/specs/spec-ip24prom-j.md)): the TLB clear, table walks, list search, byte swap, bank-half and port readers, and wrappers that call one to four routines |
| `pk_k` | 45 more routines of slice 2, 88 to 156 bytes (six Rust, 39 in assembly; [spec k](../../docs/research/specs/spec-ip24prom-k.md)): string compare, copy and append, list and tree walks, allocators, channel and register-pair writers, and callers of two to six routines |
| `pk_l` | 34 more routines of slice 2, 160 to 220 bytes (one Rust, 33 in assembly; [spec l](../../docs/research/specs/spec-ip24prom-l.md)): a 64-bit add, kind dispatchers through jump tables, queue and tree walkers with hooks, the pool free, device reset and probe sequences, and formatters |
| `pk_m` | 25 routines at the leaf of slice 2's call closure, 8 of which it runs (two Rust, 23 in assembly; [spec m](../../docs/research/specs/spec-ip24prom-m.md)): the cache and memory clear, bank and key printers, request start routines, a page-list merge, port register loaders and request queueing |
| `pk_n` | 25 leaf routines of slice 2's call closure, 84 to 912 bytes (three Rust, 22 in assembly; seven run in slice 2; [spec n](../../docs/research/specs/spec-ip24prom-n.md)): the two-register channel, key and escape translation, port commands and counts, page lists, list and tree lookups, and the byte-device probe with its callers |
| `pk_o` | 25 leaf routines of slice 2's call closure, all SGI's instructions in assembly ([spec o](../../docs/research/specs/spec-ip24prom-o.md); `0x3e2c8` is a `break` the harness cannot run): two text printers that dispatch through jump tables, a call on another stack, the clock to seconds, a record walk with a cached result, the memory move, byte swaps, the name-table lookup, add and compact pair (`0x43668` and `0x439cc` call each other), string compare and last-character search, and one-line stores |
| `pk_p` | 25 routines no slice runs, the leaves of slice 2's call closure (six Rust, 19 in assembly; [spec p](../../docs/research/specs/spec-ip24prom-p.md)): window list links and walks, rectangle tests, text widths, a tokenizer and the glyph, bitmap and gradient drawing through the display's operations |
| `pk_u` | the 21 largest routines of slice 2, 628 to 1,820 bytes (all SGI's instructions in assembly; [spec u](../../docs/research/specs/spec-ip24prom-u.md)): device and host-adapter command sequences, the pool allocator, the device-tree and port builders, the memory tests and the service stages |
| `pk_y` | 25 routines no slice runs (one Rust, 24 in assembly; [spec y](../../docs/research/specs/spec-ip24prom-y.md)): the exception vector handlers and register dump, stop loops, audio and DMA register sequences, a descriptor-chain writer, a 4-bit step decoder, a register test and six `nop` pads: `0x00e40`, `0x00f18`, `0x00f20`, `0x00f28`, `0x015e8`, `0x01ee0`, `0x02884`, `0x02a44`, `0x02c60`, `0x02d60`, `0x02e80`, `0x02f0c`, `0x02ff4`, `0x032cc`, `0x03554`, `0x03650`, `0x03c34`, `0x04348`, `0x0477c`, `0x0482c`, `0x04f28`, `0x04f30`, `0x06344`, `0x063b4`, `0x065a0` |
| `pk_z` | 25 leaf routines no slice runs (four Rust, 21 in assembly; [spec z](../../docs/research/specs/spec-ip24prom-z.md)): five padding words, check and page-table routines, the `led` command, EEPROM pin and translation-entry writers, a bank search and a reset: `0x0665c`, `0x07268`, `0x08224`, `0x08414`, `0x08704`, `0x089f8`, `0x08a54`, `0x09994`, `0x09d28`, `0x0a098`, `0x0a0fc`, `0x0a134`, `0x0a144`, `0x0a450`, `0x0a494`, `0x0a5b8`, `0x0a5cc`, `0x0a83c`, `0x0a864`, `0x0a89c`, `0x0af44`, `0x0b594`, `0x0b5d0`, `0x0be38`, `0x0bf1c` |

## The little-endian build

SGI's PROM is big-endian code, so a little-endian CPU (an Indy whose CPU-config EEPROM word 0 says little-endian, as after the stock PROM's byte-order flip) cannot run the rebuilt functions above, which are SGI's sequences. `build.sh --order le OUTDIR` builds `ip24prom-le.elf` with the feature `nt-handover`: a reset path of its own (`src/le.rs`) and the hand-over (`src/handover.rs`, the logic above its board marker is the IP27, IP30 and IP35 ports' text, tested by `tools/test_handover.py`). The image holds none of SGI's functions. The reset path:

1. sets Status, sets the MC's `LITTLE` bit (the console's HPC3 byte registers answer only after it) and reads the two memory configuration registers at the even word a little-endian CPU uses (`0xbfa000c0`, `0xbfa000c8`);
2. refuses, on the console with no RAM touched, when no bank is valid: how the memory controller is brought up from reset is unknown (below);
3. moves the banks so RAM answers at physical 0, which NT's loaders need: packed from 0 in bank order, a bank that would cross the devices at `0x1f000000` moved to `0x20000000` (`chainload::ip22::place`, in registers only because the banks it moves are the RAM), then reads the registers back and refuses when the controller kept the old bases;
4. reads the record page and the layer through the slot table at flash `0x10000` (`tools/pack/layerslot.py`, the same reader the IP27 and IP35 PROMs use; the packer puts the record page and then the layer at `0x10100`), checks the layer's byte sum and that the banks cover the staging area, copies the layer to `0x411000`, writes the saved-data record (board 22, the banks as ranges) at `0x410000`, and enters the layer. The layer's pages from the stub route (hand-off block at `0x60000`, environment seed, Express file descriptor) are written only when the layer's own marker is not there: the seed and the descriptor read as none, the SCSI host id as 0. A restart finds the marker and keeps the environment block.

`tools/mkflash.py PROM_LE_ELF LAYER_BIN OUT` writes the 512 KiB flash image (the layer is devarc's `ip22chain` build, [devarc](../../devarc/README.md)) with `layerslot.py`. The file holds each word byte-reversed (`flash_order`): iris assembles the chip's bytes into bus words most significant first for any CPU byte order, and the unreversed image faults at its first instruction. That the real chip is read the same way is inferred. `tools/test_le_smoke.py` runs the ELF from its reset vector in Unicorn against a stand-in MC, SCC and RAM and checks the placement, the staged layer, the record, the pages and the refusals; with the layer built too it also checks the layer reads the record and its RAM. The stand-in is ours, not the model's. Run on iris 2311cb13d on 2026-12-11 with the MC's memory configuration written by hand (iris leaves it empty at reset, so the PROM halts with its no-RAM message): the PROM hands over to the layer, which prints its ARC tree and finds no OS on a blank disk. Not run on hardware, and not through the NT boot.

Ratings. The bank word layout (valid bit 13, size code in bits 12:8, base in bits 7:0 in 4 MiB units) is established (MC specification 5.12). That the base field is writable, and that a bank at base 0 is decoded as RAM and not as the system-memory alias or EISA space, are inferred (the stub route writes it; the MC specification does not say which decode wins); the stage refuses when the registers do not read back. The `LITTLE` bit and the even-word register view are the layer's own sequence (rated inferred in [the hand-off notes](../../docs/designs/indy-firmware-handoff.md#divergences), items 12 and 13). The SCSI host id 0 is a default, not the PROM's NVRAM variable (unknown, not read). Unknown, so refused and not done: bringing the memory controller up from reset (the stock PROM sizes the banks, sets refresh and clears memory, and the sequence is only in SGI's big-endian routines), so this image runs only where the memory is already configured and cleared, that is after the stock PROM and a CPU-only restart. A power cycle with the EEPROM left little-endian therefore ends at the refusal line, which is the safe failure.

## Rules a rebuilt function lives by

As in [IP27](../../ip27/prom/README.md): `#[inline(never)]`, export name `rb_fn_<offset>`, section `.text.fn_<offset>`, SGI's frame size, calls to other functions through `extern`
`fn_<offset>`. A routine whose frame, hazard slot or delay slot is its behaviour is SGI's own instructions in `naked_asm`, with the reason in its comment. Those modules, generated from SGI's bytes, are interim: pending conversion to Rust (the counts per package are in the table above). Not carried over from IP27: the byte-sum fix-up (the Indy PROM has none known)
and the flash-tail overflow functions (`build.rs` refuses them until the flash budget below is settled).

2026-11-29: a Rust routine may call others freely; its frame layout and call offsets are not compared. Stores into its own stack frame are a declared class, counted in the transcript: `ramframe` in `divergences.d/`, with
`--stock-image`, `--ours-image` and `--functions` ([SPEC](../../tools/compare/SPEC.md)). Data, a caller's frame and every request must still match. The harness folds and counts the same stores.

## Flash budget

| Image | Size | Last used byte | Free | After the two compressed halves of the dual-boot design |
|---|---|---|---|---|
| IP24 5.3 Rev B10 | 524,288 | `0x7f9ff` | 1,536 bytes (`0x7fa00`-`0x7ffff`, erased `0xff`) | LZMA fits (476,732 of 524,288), deflate does not |
| IP22 5.3 Rev E | 524,288 | `0x7bd01` | 17,150 bytes (`0x7bd02`-`0x7ffff`, zero-filled) | both fit |

The rebuilt functions are shorter than SGI's: the 484 rebuilt functions write 95,928 bytes over 96,480, and what a function leaves of its range is cleared to zero words and is free for overflow code. The image also
has two zero runs inside its data (`0x7284c`, 1,943 bytes, and `0x73a82`, 1,061 bytes, in the IP24 image) that may be padding; nothing says so, so they are not counted.

The boot badge ([prom-boot-art](../../docs/designs/prom-boot-art.md), variant 7) needs about 1.73 KB of art data and, going by the O2's estimate, about 0.5 KB of code: 2.2 KB against the IP24's 1.5 KB. It
does not fit until rebuilt functions have freed 0.7 KB, and the O2's drawing code is not the Indy's (the Newport board's REX3 draws, not the O2's GBE), so the code size here is unmeasured. The IP22 image has room. The `boot-art` cargo feature
is the switch (off in the comparison build; today it changes nothing: no badge is drawn), and `overlay.py --profile ip24` refuses any function placed past `0x7fa00`, which keeps the free tail for it.

## What must stay raw for the one-image packaging

Measured from the slice 1 capture ([dual-boot design, section 2.7](../../docs/designs/dual-boot-image.md#27-the-indys-early-code-measured-2026-11-29)): main RAM is first used at record 34,078 (instruction 126,938 of 202,224,323), in the routine at `0x009d4`. The 21 functions run before it are 7,292 bytes, the 14 functions their error paths call but the capture never ran are 1,440, and the PROM reads one data word past `0x4a8a0` there (`0x6dd18`): 8,736 bytes of code and data stay raw in flash. The other 114 functions slice 1 runs (26,612 bytes) and everything after could be compressed and run from RAM, which needs every `jal`, `j`, jump-table word and absolute data address rewritten. `tools/pack/preram.py IMAGE functions.txt TRACE` makes the split and the compressed sizes from a capture made with the command above.

## Not known yet

- Whether the IP22 5.3 Rev E image shares routines with this one: both stock slices are captured, no IP22 function is rebuilt, and the two images' function lists differ (the same routine sits at other offsets).
- The Indigo2's second serial channel, graphics and EEPROM paths: the IP22 capture runs without a graphics board (iris's headless Indigo2), as the Indy's does.
- How far a rebuilt PROM's reads of its own data (the strings and the character table past `0x4a8a0`) change if the code grows past its range.
- The part: whether the flash is a socketed programmable part (authentic-firmware, dual-boot section).
