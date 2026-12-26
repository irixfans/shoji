# IP35 CPU PROM rebuild

SGI's IP35 CPU PROM (6.210, big-endian R14000: Origin 300 and 3000, Fuel, Origin 350, Tezro), rebuilt in Rust a function at a
time and checked against the stock image by what it does to the machine on QEMU's `origin300`. The method is the IP27 rebuild's
([ip27/prom](../../ip27/prom/README.md), [the PROM pipeline design](../../docs/designs/prom-rust-pipeline.md)); the first
step of the ladder in [authentic firmware](../../docs/designs/authentic-firmware.md). No SGI code or data is in this repository:
images come from the user.

The image is one flat segment of 1,476,264 bytes that runs from flash at `0x1fc00000` (through the reset-vector alias, then a mapped
window). `promkit unpack` of `ip35prom.img` (sha256 `d74b4b7e...`) gives it (sha256 `55492438...`) in its first segment:

| Range | What |
|---|---|
| `0x00000`-`0x00400` | the reset-vector table: 8-byte `j` slots, the configuration record at `0x60`-`0xaf` (QEMU rewrites it), entry stubs at `0x100` |
| `0x00400`-`0x6b9f4` | the CPU PROM's code: 1,448 functions (439,796 bytes; `functions.txt`), the last (`0x6b9d0`) nine instructions that run the routine they are given on a new stack and then call `0x1ec20` |
| `0x6b9f4`-`0x6efa8` | data (`data_6b9f4`, 13,748 bytes): a record, then tables of 64-bit code pointers (switch labels and callbacks) and records |
| `0x6efa8`-`0x89a20` | data (`data_6efa8`, 109,176 bytes): the string pool and its tables |
| `0x89a20`-`0x8ac88` | data (`data_89a20`, 4,712 bytes): vector and message records, pointer tables, a few strings |
| `0x8ac88`-`0x8bbb0` | data (`data_8ac88`, 3,880 bytes): zero padding up to the gzip |
| `0x8bbb0`-`0x12be47` | the base I/O PROM, a gzip of a 1,468,990-byte ELF (sha256 `f903b3ce...`) the CPU PROM loads and runs; its rebuild is [ip35/baseio](../baseio/README.md) |
| `0x12be48`-`0x1686a8` | the CPU PROM's data: strings, the global pointer table (gp = `0x1fd6f740`), jump tables |

| Path | What |
|---|---|
| `src/pk_*.rs` | one module per work package: a flash range each (below); `src/time.rs` and `src/cpu.rs` are the first subsystem modules (layout below) |
| `functions.txt` | offset, size and neutral name of every function (1,464) and data span (4), from `tools/pack/funcmap.py` with `hand.txt` |
| `subsystems.tsv` | every function's subsystem, name in our words, purpose and the evidence for them (layout below) |
| `data.txt` | the segment's non-code bytes by kind and the 1,891 code pointers (1,883 of 64 bits, 8 of 32) a free link must relocate, and whether our code reads each table of those inside functions (`live`, with a label symbol per pointer) or not (`dead`): offsets, kinds and lengths only, no SGI bytes (`../../tools/pack/datamap.py`) |
| `hand.txt` | the starts and removals set by hand, the `data LO HI` spans, and the starts the code pointer tables prove (`funcmap.py --table-starts --rebuilt src`, which leaves out a target inside a rebuilt function) |
| `build.sh` | builds `ip35prom.elf` in the toolchain image, or `ip35prom-le.elf` with `--order le`; the targets are the IP27 rebuild's |
| `../../tools/pack/overlay.py --profile ip35` | lays the ELF's functions over the user's unpacked segment |
| `../../tools/pack/ip35le.py` | makes the little-endian code-area image from `freelink.py image`'s output and an ARC layer (below) |
| `../../tools/pack/datamap.py` | writes `data.txt` from the segment and `functions.txt`, checks that it rebuilds the segment's non-code bytes and, given our ELF, its tables' states and labels, and builds them (`python3 tools/pack/datamap.py check SEGMENT data.txt [ELF]`) |
| `tools/console_stops.py` | finds the RAM console text of a stock capture and cuts the trace at a line (slice 4 on; the plugin's text stop sees only the shared data page) |
| `tools/genpk.py` | writes functions of the payload as `naked_asm` items that assemble to SGI's bytes (names, labels, `fn_` calls) |
| `../../tools/compare` | captures a run on QEMU's `origin300` (`scenario.py --machine origin300`) and compares two traces |
| `../../tools/promdiff` | the Unicorn differential harness (`run.py --machine ip35`, `scenarios_ip35.py`) |

```sh
promkit unpack ip35prom.img --out UNPACK          # sgi-retools; 6.210 is sha256 d74b4b7e...
ip35/prom/build.sh OUT                             # OUT/ip35prom.elf
ip35/prom/build.sh --order le OUT                  # OUT/ip35prom-le.elf, SGI's layout: overlaps, not for the overlay
python3 tools/pack/overlay.py --profile ip35 UNPACK/segments/ip35prom.bin OUT/ip35prom.elf ip35/prom/functions.txt hybrid.bin
python3 tools/compare/scenario.py --steady --run-tool RUN_TOOL --qemu QEMU --machine origin300 --firmware hybrid.bin \
    --out CAPTURE --limit 20000000 --tb --stop-text 'Aug 26, 2004'
python3 tools/compare/promtrace.py --machine origin300 --functions ip35/prom/functions.txt diff STOCK_TRACE CAPTURE/trace.jsonl \
    --stock-image UNPACK/segments/ip35prom.bin --ours-image hybrid.bin --allow ip35/prom/divergences.d/*.txt
```

`--steady` makes two captures of one image byte-identical ([SPEC](../../tools/compare/SPEC.md#origin-300)); without it they differ.
`scenario.py` needs the run tool's unmerged pc-trace plugin with three additions (`dev foldcache`, `dev timer`, a repeated-poll
fold, and a stop text over a range) and a one-line run-tool change that lets the Origin 300 launch boot a hybrid image
([notebook](../../docs/notebooks/prom.md)); both live in a private run-tool worktree until they are proposed.

## Work packages

| Module | Flash range |
|---|---|
| `pk_a` | moved to `src/time.rs` (the microsecond timer, `0x6b600`-`0x6b84c`: start, hold, release, set, read, wait; all but hold and release are SGI's instructions in `naked_asm`) |
| `pk_b` | leaf routines of slice 1 (`0x03a2c`, `0x03a38`, `0x03a70`, `0x03a80`, `0x040e0`, `0x066dc`, `0x0b4d8`, `0x0fa38`, `0x128f4`, `0x6b530`, `0x6b890`) |
| `pk_c` | 33 leaf routines of slices 1 and 2 (constants, record and register accessors, parity, string length and copies, a register-set save); 31 are SGI's instructions in `naked_asm` ([spec](../../docs/research/specs/spec-ip35prom-c.md)) |
| `pk_d` | 22 more leaf routines of slice 2 (string search and compare, number to text and back, register sequences, a memory line write and check, a fill); 20 are SGI's instructions in `naked_asm`, `0x3c994` and `0x556d4` are Rust ([spec](../../docs/research/specs/spec-ip35prom-d.md)) |
| `pk_e` | 44 routines of slice 2, all SGI's instructions in `naked_asm`: twelve leaves of coprocessor 0, the caches and the TLB (cache sizes, Cause, PRId, tag walks, a TLB clear, a floating-point register swap) and 32 routines that make one call (forwarding wrappers, a number printer, a bounded formatter, node register bit setters) ([spec](../../docs/research/specs/spec-ip35prom-e.md)) |
| `pk_f` | 39 more routines of slice 2, all SGI's instructions in `naked_asm`: the leaves that were left (string, number and table routines, a byte copy, an integer parser, node register sequences) and routines that make one call (cache tag checks and clears, port and interrupt-bit routines, a performance-counter loop) ([spec](../../docs/research/specs/spec-ip35prom-f.md)) |
| `pk_g` | 27 routines of slice 2 that make two calls, all SGI's instructions in `naked_asm`: two waits on a node register with a ten-second timeout, a message ring pop, a polling callback loop, a byte visitor, status-bit and record polls, field copies, a device id check, a text hash, a processor handshake, an option finder, a port field setter, a node classifier and two print wrappers ([spec](../../docs/research/specs/spec-ip35prom-g.md)) |
| `pk_h` | 23 routines of slice 2 that make three calls, all SGI's instructions in `naked_asm`: the processor's reset-time set-up (`0x1580`, 240 instructions), the bus command routines of the timer clock, a poll callback loop, record readers and copiers, the table-entry readers, a substring search, an id record parser, node block probes and the formatted print routine ([spec](../../docs/research/specs/spec-ip35prom-h.md)) |
| `pk_i` | 23 routines of slice 2 that make four or five calls, all SGI's instructions in `naked_asm`: a guard around a floating-point register swap, a node-register lock and a busy-bit claim, a framed byte writer (flag, escapes, 16-bit check), the padded string writer, two block readers, the device probes and the record unpacker ([spec](../../docs/research/specs/spec-ip35prom-i.md)) |
| `pk_j` | 35 routines of slice 2 that make six or more calls (the smallest, 50 to 114 instructions), all SGI's instructions in `naked_asm`: node register block readers under the floating-point register guard, device table fetches (codes 5, 10, 14, 0x2006, 0x100a, 0x100c), the revision and node value lookups, the UART set-up, the send ring drain, a query record parser, a named record writer, port scans and the node state snapshot ([spec](../../docs/research/specs/spec-ip35prom-j.md)) |
| `pk_k` | the reset slot and 39 routines of slice 2 that make six or more calls, all SGI's instructions in `naked_asm`: device table fetches, record readers and a name builder, the log writer, the board information reader, memory bank probes, the interrupt diagnostic, node and processor set-up routines ([spec](../../docs/research/specs/spec-ip35prom-k.md)) |
| `pk_l` | the reset handler (`0x400`, 906 instructions) and 15 larger routines of slice 2 that make six or more calls, all SGI's instructions in `naked_asm`: the soft reset and NMI routine, the formatted-output routine (`0x29548`, 449 instructions), the crossbar and bridge diagnostics, the memory sizing routine, the main routine (`0x698dc`, 1,811 instructions) ([spec](../../docs/research/specs/spec-ip35prom-k.md)) |
| `pk_m` | the 11 routines slice 3 adds, all SGI's instructions in `naked_asm`: the cache-line walk (`0x4980`) and the data after it that it jumps into (`0x4e8c`), the copy (`0x5910`), the compare (`0x59d0`), the byte sum (`0x2f744`, `0x392c`), the PROM's copy-and-verify routine (`0x65204`) and the variable routines it runs with (`0x54f34`, `0x65108`, `0x65478`, `0x655d8`) ([spec](../../docs/research/specs/spec-ip35prom-m.md)) |
| `pk_n` | 23 routines slice 4 adds, all SGI's instructions in `naked_asm`: the node table helpers (`0xd7e8`, `0xd840`, `0xd9dc`, a bump allocator), the NUMAlink discovery (`0x272dc`, `0x27210`, `0x270b8`), the link name formatter and topology dump (`0x28bb4`, `0x5e160`), the CPU and SRAM description printer (`0x35b84`), the address classifier (`0x45470`), the secondary-cache tag and data walks (`0x3464`, `0x36b0`) and the cache tests `0x36824` and `0x36f28` ([spec](../../docs/research/specs/spec-ip35prom-n.md)) |
| `pk_p` | 23 routines slice 4 adds, all SGI's instructions in `naked_asm`: the config-record builders for a bridge and its devices (`0x54494` and the five that call it), the slot walker (`0x47fe8`, 1,026 instructions), the IOC3 serial DMA diagnostic (`0x46fa0`, 684 instructions), the node record allocator and the request entry helpers ([spec](../../docs/research/specs/spec-ip35prom-p.md)) |
| `pk_q` | the 23 routines of slice 4 that build the node's configuration records, all SGI's instructions in `naked_asm`: the crossbar, hub, UART, memory bank, CPU and IP35 board records, the I/O brick probe and the widget dispatch, the crossbar pair update, the node heap set-up, the network discovery, the per-node configuration builder (`0x578ec`, 587 instructions) and the report of changed CPU and memory settings ([spec](../../docs/research/specs/spec-ip35prom-q.md)) |
| `pk_r` | 24 routines of slice 4, all SGI's instructions in `naked_asm`: node table walkers (the CPU-less node set-up, the partition NASID check, NASID, routing table and route calculation, master selection, version and NUMAlink checks), the global barrier, the hub link and block transfer diagnostics, the configuration copy and update routines and the slice's master routine (`0x60760`, 1,838 instructions); `tools/genpk.py` writes them from the image ([spec](../../docs/research/specs/spec-ip35prom-r.md)) |
| `pk_u` | 23 small routines from `0x39a8` to `0x3b4c`, all SGI's instructions in `naked_asm`: Euclid's greatest common divisor (`0x39a8`), the PRId and FIR reads, setters and getters of floating-point registers 0, 4, 5, 6, 7, 14 and 15 (`0x3a44` also sets or clears bit 16 of `$f0`), two routines returning 9600, and setters and getters of `$sp` and `$gp` and a read of `$ra` ([spec](../../docs/research/specs/spec-ip35prom-u.md)) |
| `pk_x01` | 20 routines at the start of the flash: the exception-vector slots (`0x38` to `0x50`), two zero-word pads (`0xb0`, `0x2ae4`), a node-block wait (`0x1228`), the floating-point clear (`0x1374`), the progress-code writer (`0x1940`) and the cache index routines (`0x3084` to `0x33e0`). Rust: the wait, the pads, `0x30c8`, `0x3260`, `0x334c`; hand assembly in our words only for vector entry, floating-point moves, and cache or CP0 routines that run with no stack ([spec](../../docs/research/specs/spec-ip35prom-x01.md)) |
| `pk_x02` | 20 routines from `0x3404` to `0x3be0`, in Rust: secondary-cache tag and data accesses by index (`0x3404` and `0x3630` are assembly, cache operations that end in the return's delay slot), a bit count, a lowest-set-bit search, the nop pad before `0x38a0` and the setters of `$f16`-`$f24` and getters of `$f14`-`$f17` (one `dmtc1` or `dmfc1` each) ([spec](../../docs/research/specs/spec-ip35prom-x02.md)) |
| `pk_x03` | 20 one-register readers at `0x3bec`-`0x3cd8`: `$f18` to `$f24` (7, Rust around one `dmfc1`) and coprocessor 0 registers 1 to 12 and 14 (13, one `dmfc0` each in `naked_asm`, eight bytes apiece) ([spec](../../docs/research/specs/spec-ip35prom-x03.md)) |
| `pk_x04` | 20 coprocessor 0 accessors reached by register number: the reads of registers 16 to 29 and 31 (`0x3ce8` to `0x3d60`), the writes of registers 1 to 4 (`0x3d98` to `0x3db0`) and the dispatcher that writes a register by number (`0x3d68`); `naked` functions, because each is a coprocessor 0 move ([spec](../../docs/research/specs/spec-ip35prom-x04.md)) |
| `pk_x05` | the 3 coprocessor 0 write routines for registers 5 to 7 (`0x3db8` to `0x3dc8`); the other 17 of its 20 (registers 8 to 24) are in `src/cpu.rs`, with the three for registers 25 to 27 (`0x3e58` to `0x3e68`, [spec](../../docs/research/specs/spec-ip35prom-new-06.md)). `dmtc0 $a1, $N` in the delay slot of the return, `naked_asm` in our words because Rust cannot write coprocessor 0 ([spec](../../docs/research/specs/spec-ip35prom-x05.md)) |

The `naked_asm` modules in the table above are generated from SGI's bytes. They are interim: pending conversion to Rust (the counts per package are in the table).

## Ship build: os_type

`build.sh --features os-type OUTDIR` builds the ship image: the stock build plus the `os_type` early check of [os-type](../../docs/designs/os-type.md#12-the-origins-cpu-prom-side-as-built-2026-12-04) (`src/ostype.rs`, hooked behind the same feature). Without the feature the build, and so every scenario, is unchanged. With the byte at NVRAM `0x7c00` set to 1 in the Origin 300 family's table and a big-endian start, the PROM clears mode-word bit 15 in the node flash and restarts once; it never writes a second time. On this port the check is wired at the start of the base I/O segment loader, on a little-endian start as well. It finds the base I/O chip in the node's board records (the IOC3's slot, else the IOC4's, before the base I/O PROM has set the slot's bit 5, so SGI's own lookups, which want it, are not used) and reads the Timekeeper 0x80000 into it, at the byte's own offset on either start, as SGI's byte reads of that window are in the little-endian build. On the Origin 300 model the switch ran (`ostype-prom --port ip35`, 2026-12-18). With os_type irix on a little-endian start and no start-up block (`tools/pack/startblock.py`) at the reset vector, the flash holds no big-endian PROM: it says so, writes nothing and boots on, which is what `ip35le.py`'s image does with a blank settings memory. With the block it takes the way back (`src/ostype_le.rs`, the IP27's without the memory directory and without slice indexing, which this PROM cannot place): sector 0 goes to 64 KiB of RAM at `0x411000` after a secondary cache flush, bit 15 and the credit's top bit are set, and the sector is erased, programmed and verified. It has host tests only, since no little-endian image boots yet. Host tests: `ip27/prom/tools/test_ostype.py` (both ports); the model run is `tools/bootcheck/ostype-prom`.

`build.sh --order le --features nt-handover OUTDIR` builds the little-endian ship image with the NT hand-over (`src/handover.rs`, [authentic-firmware section 1.3](../../docs/designs/authentic-firmware.md#13-the-rebuilt-proms-own-hand-over-ip27-and-ip35)): where the PROM would load the big-endian base I/O monitor it copies the ARC layer from the slot `tools/pack/layerslot.py attach` writes after the payload (table at `0x1686c0`, record page and layer at `0x169000`) to RAM, writes the chain loader's `NTCL` record from the Bedrock's memory configuration, and enters the layer, leaving the other processors in the PROM's launch loop for NT's HAL to launch. It refuses with a console line and carries on as the PROM would when the slot holds no whole record, the layer's byte sum differs or the memory configuration leaves no RAM under the staging area. The restart-block protocol is inferred, and so is that the flash past the payload is free for the slot; no guest has run it. Host tests: `ip27/prom/tools/test_ostype.py` (both ports); the build is checked by `build-all.sh`'s `ip35prom` step.

## Fast loop

Rebuilding one function: [`tools/promfast`](../../tools/promfast/README.md) gives `summary` (facts to write your Rust from),
`listing` (SGI's instructions), `decompile` (Ghidra's C, analysed once per payload and cached), `sizes` (Rust against SGI's size per function, even when the link overlaps) and `scen`
(one scenarios file against a fresh build), each one command. Their output is for your terminal only, never the repository.

## Layout by subsystem

The work packages above are the order the code was rebuilt in, not what it does. The target is the layout of
[ip32/prom](../../ip32/prom/README.md) and [ip27/prom](../../ip27/prom/README.md#layout-by-subsystem): one module per subsystem,
functions named for their behaviour. IP35 is the Bedrock-based successor of the IP27 board, so the subsystems and names are
IP27's wherever the code does the same job. [`subsystems.tsv`](subsystems.tsv) is the plan: a row per function in `functions.txt`
(the four data spans are not functions) with its flash offset, subsystem, name, one-line purpose and evidence. The evidence is:

| Evidence | Meaning | Rows |
|---|---|---|
| `rebuilt` | the name and purpose come from the Rust (the doc comment), the subsystem from the doc, the call graph or the IP27 twin | 1483 |
| `strings` | the text the function prints names its job | 0 |
| `spec` | the instruction words settle it: coprocessor 0 and floating-point register moves, the reset-vector slots | 1 |
| `twin` | the function has the same code shape as one IP27 function (`twin 0x...` is the IP27 offset): its opcode sequence, ignoring registers and immediates, is at least 85% the same (difflib ratio), the match is unique and no better IP35 function claims that IP27 function. The name is IP27's and the purpose is marked `IP27 twin:` because its details (offsets, registers) are IP27's | 0 |
| `calls` | the placement only: most of the subsystem-known functions it calls, points to or is called by are in that subsystem; the name is `unknown_<offset>` unless the instructions give one | 0 |
| `none` | nothing settles it | 0 |

The 25 subsystems used are `reset`, `cpu`, `cache`, `memory`, `hub`, `xtalk`, `router`, `klconfig`, `ioc3`, `uart`, `nic`, `l1`,
`environment`, `flash`, `monitor`, `baseio`, `decompress`, `partition`, `diag`, `error_report`, `boot`, `time`, `util`, `libc` and
`console`, plus `unknown`. A function whose role the evidence does not settle is `unknown` and, with no behaviour known, named
`unknown_<offset>` (165 rows); a known place with an unknown role keeps its subsystem and that name (679 rows in all are named
`unknown_<offset>`). Subsystem counts are `awk -F'\t' 'NR>1{c[$2]++} END{for(k in c)print k,c[k]}' subsystems.tsv`.

What the table does not claim: a `calls` placement is a vote, not a reading of the function; a `twin` row says the IP35 function
is shaped like the IP27 one, not that registers and constants agree (the Bedrock registers differ from the Hub's). The packages
rebuilt before this table keep the names they have in the Rust when those describe behaviour; a name such as `routine_0c434` or
`call_12788_a` that does not is `unknown_<offset>` here and in the module that takes the function.

Naming rule: the IP27 rebuild's. A snake_case verb phrase for what the function does, with no flash offset, no `fn_`/`f_`/`asm_`/`ptr_`
prefix and no name taken from SGI's text or tables; it is unique inside its module, so the module carries the subsystem and the name
does not repeat it. A function keeps its `#[export_name]` (`rb_fn_<offset>`) and `.text.fn_<offset>` section whatever it is called,
so the overlay, the comparer and every `extern fn_<offset>` call stay as they are, and its doc comment starts with `/// 0x<offset>`.
Move a package one module at a time and check that the image is byte-identical (`cmp` of the ELF, and of the overlay's output, before and after).
`src/time.rs` is the first move (the microsecond timer, from `pk_a`); `src/cpu.rs` takes the coprocessor 0 write routines from `0x3dd0` on.

## Free link

`build.sh --layout free OUTDIR` links our code anywhere in the flash's code ranges instead of at SGI's addresses and writes
`ip35prom-free.elf` (`-le` for the little-endian build). A first pass measures every section, `tools/pack/freelink.py layout`
places them (`fixed.txt` stays at SGI's offsets; the rest goes best-fit into the gaps of the code ranges in `data.txt`), and
a second pass links them there with `PROM_LAYOUT=free` (`build.rs`: `fn_<offset>` and `k1_fn_<offset>` name our section).
`freelink.py image` lays the ELF over the user's payload (`datamap.py` data at SGI's offsets, every code pointer and vector
`j` word rewritten, a pointer table our code never reads left as SGI's bytes) and writes the address map that
`tools/compare` reads (`--link-map`); `freelink.py check` fails unless image and map agree. `promdiff/run.py --free`
runs the differential scenarios on that image. `fixed.txt` (`freelink.py pinned ELF` writes it): the vector area, the reset
code, and the cache-line walk at `0x4980` with the code it jumps into, every function linked at or called through the reset-vector alias, and everything `pre_copy.txt` lists. A function
outside the first group stays at SGI's offset while its code fits SGI's span and moves once it outgrew it. The default
layout is unchanged. `freelink.py check` fails on an address of SGI's that our code builds for a function that moved (a `lui` and
`daddiu` or `ori` pair, or a Rust constant): take it from the function's symbol (`dla`, `%hi` and `%lo`, `fn_<offset> as usize`) or
from a label inside it (`rb_fn_<offset>_at_<offset>`; one at a function's end gives "the end of my code"). It sees an address only when
SGI's function builds the same one, so a constant that only our rebuild makes is not caught. What the free link does not yet take: Rust
or assembly that names an SGI data address (data kept inside a function's range, a string in a function) instead of a symbol; those
scenarios fail on the free image until they do (the access ratchet counts them).

The free image is compared with the stock captures as the hybrid is: give `promtrace.py` its `--link-map` (the map `freelink.py image` wrote) and the image
as `--ours-image`, and `scenario.py` the same map for `meta.json`. That comparison has not been run: it needs the private run-tool changes above (`dev foldcache`,
`dev timer`, the repeated-poll fold, the stop text over a range and the one-line hybrid boot), none of which is on the run tool's main, and no `ramcode` file
exists for this port until a capture shows which routines store code addresses.

The compiler-made functions (the bus accessors, `_R...` names) share one section, `.text.helpers`, that the layout places.
The little-endian free link (`--order le --layout free`) is in [Little-endian image](#little-endian-image).

## Little-endian image

`freelink.py elf PORT ELF` checks a little-endian free ELF's placement (no overlap, no section over data, pinned functions in
place). `freelink.py image` lays it over the payload: SGI's data as SGI stores it (big-endian) except the global pointer table
(`gp - 0x8000` to the end of the payload), whose doublewords are stored in the CPU's order because every load from it is a plain `ld`
(`gp_cpu_order`, as on the IP27), our code little-endian, the
base I/O monitor's gzip range (`0x8bbb0` to `0x12be48`, which the little-endian PROM never loads) free for code, 761 code pointers
rewritten (`check` passes: 319 pinned functions). `ip35le.py image IMAGE LAYER ELF OUT` then writes what the shim's `reflash` takes (its
file `flash`) and `tools/bootcheck/ip35flash` seeds the model's boot flash from: that image, the slot table at `0x1686c0` and the
record page and layer at `0x169000` (`layerslot.py`), mode-word bit 15 clear, the PROM's byte sum over the payload zero (the fix-up
byte `0xff`) and the whole file's sum zero (a byte of idle flash after the table), because `reflash` and `flashcommit` check the
file's. QEMU's IP35 model gives a little-endian CPU the flash byte by byte, which is what the PROM build's `FLASH_LANE` assumes, so
the image is stored unchanged; the hardware's reading is unknown (approximation). `build-all.sh` runs both on every build with the
user's payload and a stand-in layer.

It does not run yet:

- QEMU's machine creation rewrites bytes `0x60` to `0xaf` of the boot flash (`sgi_ip35_flash_configure`, QEMU `1f21b82a56d`), mode word included,
  so a flash seeded with this image starts the processor big-endian (observed 2026-12-18, QEMU `cf00f64c5de`: Config0 `6c9aa985`, EPC
  `0xbfc00008`, the processor at the exception vector `0xbfc00380`). A reset replays the mode word from the flash as it then is, so the image
  is written by a running guest instead: the shim's `reflashcommit` (chainload/ip35) writes it under SGI's PROM and clears bit 15 in the same run,
  because the reset `reflash` ends with would start the processor big-endian on code that has no big-endian half (FW-X03). `tools/bootcheck/boot
  origin300-le-prom-start` does that and shows Config0 `6c9a2984` (little-endian) after the reset (2026-12-18, QEMU `cf00f64c5de`, one run, Config0 read in the monitor).
  The PROM then ran on through the crossbridge, IOC3 and ISP1040 set-up and read a Hub register of a node numbered 35 into bus errors; it
  did not reach the hand-over. The 35 was `fn_6b5d0`'s: it loaded the local block's identity register (`+0x1600000`) raw, and a
  little-endian load puts the register's byte 3 (`0x23` of the low word `0x23012000`) where SGI's code reads the node, bits 39:32. The generic
  reversal below now reads it as SGI's code does, in `fn_6b5d0` and in the `naked_asm` sites that loaded it raw (`le_node.*`). The processor number register (`+0x1000020`), loaded raw by about 75 sites, and `crc16_step`'s big-endian table (`lhu`) are read the same way (`le_slot.*`, `le_flash.*`): the second processor indexed the progress table and its stack 2^56 times too far.
- The code is byte-order clean in the sense `promdiff` can check, not completely. The little-endian free ELF
  (`build.sh --order le --layout free`, `run.py --machine ip35 --free`, run 2026-12-19) passes 23,342 of 25,262 scenarios and 1,719 more are
  identical to SGI's bytes; 77 diverge and 124 skip because they enter a function the little-endian build moved. The 77 are listed in
  `tools/promdiff/known-ip35-le.txt` (`--known`), which `build-all.sh` holds the build to. Of those, some are known causes (a rebuilt frame
  that is not SGI's, `dump_parked_regs` storing floating-point registers, argument registers left past a format's last argument) and the
  rest are not root-caused. The five little-endian proving checks still do not reach the hand-over (docs/status/gaps/firmware.md, FW-IP35-05).

### Byte order in the little-endian build

Memory keeps SGI's layout in both builds. A little-endian CPU reads and writes the same bytes at the same addresses and reverses each 16-,
32- and 64-bit value it moves: `rd16`/`rd32`/`rd64`, `wr*`, `rd_bedrock` and the `cell*` helpers in `hw.rs` for the Rust code, and
`tools/pack/leasm.py` for the `naked_asm` and `asm!` blocks, which `build.sh --order le` runs on a copy of the sources, so the
big-endian ELF is byte-identical to what it was before the rewriter (`cmp` of the two ELFs). The rules the Rust side follows:

- A raw pointer to SGI's memory is read and written with `sgi_read`/`sgi_write` (volatile) or `sgi_get`/`sgi_put` and `sgi_rd`/`sgi_wr`
  (plain, so the big-endian code generation does not move). A bare `*p` of a multi-byte value is wrong in the little-endian build.
- A local whose address goes to an assembly callee holds SGI's layout: declare it with `c16!`, `c32!` or `c64!` and read it the same
  way. The macros do nothing in the big-endian build, which keeps its code generation.
- Stack arguments past the eighth from Rust to an assembly callee are wrapped in `c64!`, because the callee reads them reversed.
- A table Rust fills and reads back itself may keep either form, if the writes and reads match (`router.rs`'s `kept`).
- A function that jumps away with its caller's return address live, or that runs before `$sp` is set (everything the reset vector
  reaches before `0x5010` or `0x518c`: `wait_scratch1_idle`, `node_table_entry`, `local_block_addr`, the slave-processor routines,
  `clear_scratch3`, `set_remote_cpu_slot`), uses `rd64_in` and `wr64_in`: always inline, with the reversal in assembly that needs
  three registers. A call would clobber `$ra` or need a frame to save it, and a compiler's own reversal holds more registers than
  these functions have, so it spills. `test_freelink`'s `test_ip35_le_keeps_no_frame_where_the_reset_path_runs_with_sp_zero` finds
  these functions from SGI's calls and fails on any that gained a frame.
- `sp_at!` forms the address from the frame pointer in the little-endian build; the frame need not sit at `$sp`.
- An address of SGI's code that a function builds for another (a handler, the end of its own code for the cache walk) names a symbol or an
  `rb_fn_<function>_at_<offset>` label, never SGI's literal: the rewritten function is longer and moves, and `freelink.py check` fails on the literal.

The os_type credit word (`CREDIT` in `ostype.rs`) is a piece of its own, `.text.ovf.fn_05594.oscredit`, with the symbol `rb_os_type_credit`. As one
static among the console lines it landed at flash `0x47c63`, the lines' lengths setting its parity: odd, and outside sector 0, which the
way back rewrites, so the way back refused. `freelink.py` now places it first, inside sector 0 (`PORTS`, `windows`), and `freelink.py elf`
and `check` fail when it lies elsewhere. `ip35le.py` finds it by the symbol and clears its top bit with the mode word's, the state the
way back expects (`image IMAGE LAYER ELF OUT`).

The little-endian build at SGI's addresses (`--order le --layout sgi`) cannot link with `--features os-type,nt-handover`: `ovf_layout.py`
fails (the 2,044-byte hand-over piece, the largest hole 1,988 bytes), because little-endian functions outgrow SGI's spans and use up the
holes. That layout is the reference build; the free link is the little-endian PROM, and it links with both features on every build.

## Rules a rebuilt function lives by

As in [IP27](../../ip27/prom/README.md): `#[inline(never)]`, export name `rb_fn_<offset>`, section `.text.fn_<offset>`, SGI's frame size,
SGI's instruction count (the harness checks it: QEMU schedules the two processors by it, and a shorter function moved the hybrid's requests), calls to other functions through `extern` `fn_<offset>`. The byte-sum fix-up is the overlay's, through a fixed byte.

A function whose Rust is bigger than SGI's span goes in section `.text.ovf.fn_<offset>` instead. The overlay leaves a `j` to it and a `nop` at SGI's address and clears the rest of the span, and `build.sh` links it
twice: `ip27/prom/tools/ovf_layout.py --port ip35` (IP27's tool) places each overflow function in the cleared remains of rebuilt functions, never past the payload's end at `0x1686a8`, because the PROM copies exactly the
payload to RAM and runs from the copy at the same addresses (TLB entry 59 of `0x5dd8`: two 1 MiB pages at `0x1a00000` of its node, cached) so flash after the payload is not there. The budget is the sum of those
remains: 25,444 bytes with no overflow function (each adds its span less 8 bytes), the largest hole 1,064 bytes, so a function may exceed SGI's size by at most that; the build fails when one fits no hole. The 3,880 zero bytes
at `0x8ac88` are free too but unclaimed until a trace shows nothing reads them. The jump and its delay slot add two instructions, so SGI's span stays for code on the instruction-counted path.

## Slice 4

`slices.d/s4.txt` defines it: reset to the end of `No other nodes present; becoming partition master` (34,528,563 records, 3,895,481,805 instructions on the first QEMU; 117 functions
new to slice 3, none rebuilt; the block list is `executed.d/s4.txt`). The plugin's text stop watches the shared data page only and the console is in RAM after the PROM's
copy, so the capture runs to its record limit and `tools/console_stops.py --cut --copy 1` ends the trace at the line (the first capture's recipe, the line with its end and `--copy 2`, finds nothing on that QEMU).
On QEMU `1f21b82a56d` the line ends at record 16,951,382 and the stock twins are byte-identical; the difference at record 26,226,037 was on the earlier QEMU. The hybrid does not
compare identical yet: it diverges in slice 1 (see the slice notes).

## Known since slice 3, and not known yet

- The PROM copies exactly its payload, the first `0x1686a8` bytes of the flash, to RAM at `0x1a00000` of its node ([spec m](../../docs/research/specs/spec-ip35prom-m.md)); code placed after the
  payload would not exist after the copy, so overflow code sits inside the payload (rules above).
- The PROM adds up the bytes of that copy (`0x2f744`) and goes on when the low byte of the sum is zero, else it reports `RAM checksum is incorrect (0x%02lx)` (the first hybrids printed
  `0x11` and `0x2c`). `tools/pack/overlay.py --profile ip35` keeps the low byte zero through the byte at flash `0xff`, the last of 80 zero bytes before the entry stubs at `0x100`, which nothing fetches;
  in the first three slices the stock run's only reads of it are the copy's own. Not known: whether a later slice or another product reads it.
- The flash that is free: the boot window at `0x1fc00000` reaches 4 MiB, the payload ends at `0x1686a8`, so 2,718,040 bytes lie after it in the window;
  the environment store sits at `0x9e0000`, outside it. None of it is there for code that runs from the RAM copy.
