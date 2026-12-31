# IP27 CPU PROM rebuild

SGI's Origin 200 and Origin 2000 CPU PROM (6.156, big-endian R10000), rebuilt in Rust a function at a
time and checked against the stock image by what it does to the machine on QEMU's `origin200`. The
method is [the PROM pipeline design](../../docs/designs/prom-rust-pipeline.md); the O2's rebuild is
[ip32/prom](../../ip32/prom/README.md). No SGI code or data is in this repository: images come from
the user.

The PROM is one flat segment of 908,752 bytes that runs from flash, first through the reset-vector
alias (`0xffffffffbfc00000`), then, after its own TLB entry, through a mapped window at
`0xc00000001fc00000`; both show the same flash bytes. The rebuild links the free layout: each rebuilt function is a Rust function with the section `.text.fn_<flash offset>`
(`.text.k1.fn_<offset>` to link it at the reset-vector alias), and `tools/pack/freelink.py` places it anywhere in the flash's
code ranges, keeping SGI's data at SGI's offsets and rewriting every code pointer and jump to the new address
([Free link](#free-link)). A function SGI's image has and the rebuild does not yet is called through the symbol
`fn_<offset>`; its bytes stay the user's. `functions.txt` lists every function start and its size, from the image's own
control flow. The layout that links every function at SGI's address (`build.sh --layout sgi`) is kept for reference; the
last commit where it was the default is the tag `ip27prom-sgi-layout-final`. Sections below that speak of SGI's spans,
overflow functions and `ovf_layout.py` describe that layout.

| Path | What |
|---|---|
| `src/` | the Rust, a module per behaviour group |
| `src/*.rs` | one module per subsystem, named as in `subsystems.tsv` (layout below) |
| `src/names.rs` | the PROM functions a module calls, declared once under their `subsystems.tsv` names and bound to SGI's `fn_<offset>` symbols; `i2c.rs` calls through it, the other modules still declare their own |
| `unpack/` | the unpacker of the packed image (below) |
| `functions.txt` | flash offset, size and neutral name of every function |
| `data.txt` | the payload's non-code bytes by kind (text, pointer tables, zero fill, the monitor's gzip stream), the 1,690 code pointers a free link must relocate and whether our code reads each table of those inside functions (`live`, with a label symbol per pointer) or not (`dead`): offsets, kinds and lengths only, no SGI bytes (`../../tools/pack/datamap.py`) |
| `subsystems.tsv` | every function's subsystem, name in our words, purpose and the evidence for them (layout below) |
| `targets/mips64-r10000-none.json`, `targets/mips64el-r10000-none.json` | MIPS IV, n64, big-endian and little-endian (both ports use them) |
| `build.sh` | builds `ip27prom.elf` (free layout) in the toolchain image, `ip27prom-le.elf` with `--order le`, or with `--layout sgi` `ip27prom-sgi.elf` and `ip27prom-sgi-le.elf` |
| `../../tools/pack/freelink.py` | lays the free-linked ELF over the user's unpacked payload and writes the address map (`image`, `check`) |
| `../../tools/pack/overlay.py` | lays an `--layout sgi` ELF's functions over the payload at SGI's addresses (reference) |
| `../../tools/pack/datamap.py` | writes `data.txt` from the payload and `functions.txt`, checks that it rebuilds the payload's non-code bytes and, given our ELF, its tables' states and labels, and builds them (`python3 tools/pack/datamap.py check PAYLOAD data.txt [ELF]`) |
| `../../tools/compare` | captures a run on QEMU's `origin200` and compares two traces |

```sh
promkit unpack ip27prom.img --out UNPACK          # sgi-retools; 6.156 is sha256 0dbd5d5f...
ip27/prom/build.sh OUT                          # OUT/ip27prom.elf, the free layout
python3 tools/pack/freelink.py image ip27 UNPACK/segments/ip27prom.bin OUT/ip27prom.elf hybrid.bin hybrid.map
python3 tools/pack/freelink.py check ip27 UNPACK/segments/ip27prom.bin hybrid.bin hybrid.map OUT/ip27prom.elf
python3 tools/compare/scenario.py --run-tool RUN_TOOL --qemu QEMU --machine origin200 --firmware hybrid.bin \
    --link-map hybrid.map --out CAPTURE --limit 4000000 --tb --ram --stop-text 'Nov 18, 2003'
python3 tools/compare/promtrace.py --machine origin200 --link-map hybrid.map diff STOCK_TRACE CAPTURE/trace.jsonl --ram --whole-run \
    --allow ip27/prom/divergences.d/ramcode.txt   # with the other divergences.d files
```

`ip27/prom/build.sh --order le OUT` writes `OUT/ip27prom-le.elf`, a little-endian free link that only `freelink.py elf` checks.
The little-endian scenario checks (`IP27PROM_LE_ELF`) still need `--order le --layout sgi`, whose ELF the harness lays out
itself: the free layout has no little-endian image until the flash reading is settled.

Traces are 450 MB for the first 2.94 million requests: keep them in scratch and delete them after the
comparison.

## Work packages

The code was rebuilt one package at a time, each its own module `src/pk_<name>.rs`. All of them have moved into the
subsystem modules (below); the packages remain the names the notes and `modules.json` use for these flash ranges.

| Package | Flash range |
|---|---|
| `pk_a` | `0x00000`-`0x01a58`: vector table, reset vector, exception vector, reset assembly |
| `pk_b` | `0x01cd8`-`0x034ec` |
| `pk_c` | `0x034ec`-`0x06674` |
| `pk_d` | `0x0a630`-`0x0adcc`, `0x12820`-`0x12c94`, `0x157fc`-`0x16728`, `0x1bc5c`-`0x1be24`, `0x2ac3c`-`0x2ad8c`, `0x326e8`-`0x328ac`, `0x4cf50`-`0x4cfa8` |
| `pk_e` | `0x1878c`-`0x1bb4c` |
| `pk_f` | `0x25c88`-`0x2716c` |
| `pk_g` | `0x2716c`-`0x27ddc` |
| `pk_h` | `0x371ac`-`0x3e07c` |
| `pk_i` | `0x3e7cc`-`0x41efc` |
| `pk_j` | `0x4421c`-`0x474a8` |
| `pk_k` | `0x5399c`-`0x54e84` |
| `pk_l` | `0x55590`-`0x57e78` |
| `pk_m` | `0x57e78`-`0x595cc` |
| `pk_n` | `0x595cc`-`0x5af80` |
| `pk_p` | scattered helpers slice 2 runs (`0x2826c`-`0x28460`, `0x2a840`, `0x2af60`-`0x2afd4`, `0x3296c`, `0x37fe0`, `0x46a90`, `0x4d28c`, `0x4d61c`, `0x53698`-`0x53870`, `0x548b0`, `0x5a908`, and from slice 3 `0x03f58`, `0x3722c`, `0x39f0c`, `0x4791c`, `0x54888`, `0x54d54`, `0x54e84`) |
| `pk_q` | the memory pattern tests and their drivers (`0x0fed8`, `0x10234`, `0x103c0`, `0x1088c`, `0x10d78`, `0x2ba34`, `0x2be74`, `0x47668`) |
| `pk_r` | the cache clear, the alias jumps, the jump to a program, the node's heap and board entries (`0x03aac`, `0x059a0`, `0x05a1c`, `0x045f8`, `0x3e34c`-`0x3e8f4`, `0x41b8c`-`0x41efc`, `0x50fc0`, `0x511d4`, `0x51228`, and the node's heap tables and board lists `0x127dc`, `0x3f7cc`, `0x40264`, `0x402e8`, `0x40510`, `0x4629c`-`0x46494`, `0x474a8`, `0x475d0`) |
| `pk_s` | the flash layer's verify, program, poll and identify routines and the promlog's variable writer (`0x09c4c`, `0x09e64`, `0x0a164`, `0x0a888`, `0x1be24`, `0x2ad8c`, and `0x1257c`-`0x132e8`, `0x16194`, `0x16320`) |
| `pk_t` | the node's identity chip read, the letter-pattern check, the request block and the board entry builders (`0x3e07c`, `0x3e3d8`, `0x3e4d8`, `0x3e6c8`, `0x3ed94`, `0x3f1a8`, `0x3f4e4`, `0x41410`) |
| `pk_u` | hand assembly that stays SGI's instructions: the secondary cache test (`0x035f4`) |
| `pk_v` | the board record list, the memory ranges' set-up and the promlog's variable wrappers (`0x45884`, `0x458ec`, `0x51244`, `0x512d8`, `0x513b0`, `0x54f1c`, `0x55030`, `0x55104`) |
| `pk_w` | the KLCONFIG component builders and the PCI device probe: the Bridge, hub, memory and CPU records and the IOC3 serial DMA diagnostic (`0x3f900`, `0x40594`, `0x406bc`, `0x40e84`, `0x43274`, `0x456c4`, `0x459ec`, `0x45ad8`, `0x45d04`, `0x45f18`, `0x50ad4`, `0x50d6c`, `0x50ff8`) |
| `pk_x` | the NUMAlink link wait and discovery records and the Hub's link and block-transfer diagnostics (`0x2df18`, `0x23504`, `0x23664`, `0x23740`, `0x47174`, `0x47308`, `0x4fe4c`, `0x50320`, `0x50340`, `0x504f4`, `0x507f4`, `0x50910`) |
| `pk_y` | the start-up sequence after the memory copy, `0x514c4`-`0x53698` (one routine; the file used to list it as `0x514c4` and `0x5289c`) |
| `pk_z` | leaf routines of slice 5 (`0x045d4`, `0x05a98`, `0x1ff64`, `0x4efcc`, `0x4fd54`, `0x54d88`) |
| `pk_aa` | the memory-disable list and the routing lookup cache (`0x46790`, `0x46b84`) |
| `pk_ab` | the widget 0 probe and the neighbour probe, the global barrier and the master election (`0x46f64`, `0x470a0`, `0x4f118`, `0x4f414`) |
| `pk_ac` | the partition checks and the memory-bank settings (`0x4b438`, `0x4b5fc`, `0x4b70c`, `0x4b778`) |
| `pk_ad` | the partition variables and the NUMAlink port settings (`0x4c61c`, `0x4c980`, `0x4d320`, `0x4d3bc`, `0x4d6a4`) |
| `pk_ae` | the topology dump and the router sweep (`0x25b38`, `0x25bd0`, `0x4e888`, `0x4ebb8`) |
| `pk_af` | the routing tables (`0x4dd10`) |
| `pk_ag` | the memory bank tests (`0x4caec`) |
| `pk_ah` | leaf routines of slice 6 (`0x2ac04`, `0x326d0`, `0x326e8`, `0x3cdb4`, `0x44c94`, `0x46dc0`, `0x478d0`, `0x4b33c`) |
| `pk_ai` | moved to `src/router.rs` (the routing tables' distribution, `0x4d8a8`) |
| `pk_aj` | the NASID calculation (`0x4def0`, with its out-of-line tail `0x4e640`: one routine of 2,456 bytes) |
| `pk_ak` | small routines of slice 6 (`0x2a9a0`, `0x2aa0c`, `0x393cc`, `0x3bb24`, `0x3bb8c`, `0x3d124`, `0x3d138`, `0x3d2a8`) |
| `pk_al` | the decompressor's helpers, the program loader and small unit routines (`0x29ef4`, `0x2a0f4`, `0x2a144`, `0x2a614`, `0x2a674`, `0x2a718`, `0x39508`, `0x3952c`, `0x3a5ac`, `0x3a60c`) |
| `pk_am` | the board lookup and the link walk (`0x3a2d0`, `0x3b844`) |
| `pk_an` | the partition fences (`0x4afd0`) |
| `pk_ao` | the decompressor's block decoder, table builder, dynamic block, block header and entry (`0x28a48`, `0x28f78`, `0x298b4`, `0x29f70`, `0x2a220`) |
| `pk_ap` | the Hub's I2C write, the backplane frequency check, the EEPROM write and the board description (`0x3958c`, `0x3a3a4`, `0x3a64c`, `0x3a7dc`) |
| `pk_aq` | the BASEIO PROM load and the hub, frequency and CPU passes (`0x47c9c`, `0x482f0`, `0x484c0`, `0x48634`, `0x4899c`, `0x48b08`, `0x491e8`, `0x492d0`) |
| `pk_ar` | the module NIC, router and console passes (`0x4966c`-`0x4add4`, eleven routines) |
| `pk_as` | the node's configuration build (`0x4bccc`) |
| `pk_at` | 30 functions no slice runs: the reset-time diagnostic marks, the cache line readers and tag writers, the check-bit, bit-count and gcd helpers, and the stack, global-pointer, return-address and floating-point scratch accessors (`0x2174`, `0x3af0`-`0x40b0`) |
| `pk_au` | the floating-point register readers `0x40bc`-`0x4110` and the CP0 readers `0x414c`-`0x4204` that slice 6 does not run (thirty routines of two or three instructions, SGI's own in assembly) |
| `pk_av` | the coprocessor-0 move tables no slice runs: readers 25 to 29 and 31, writers 1 to 23 and the writer dispatcher (`0x420c`-`0x423c`, `0x4244`, `0x4274`-`0x4324`; 30 functions of two words each, bar the dispatcher) |
| `pk_aw` | the CP0 and FP register accessors slice 6 does not run: `dmtc0` of `$24` to `$31` (`0x432c`-`0x4364`), the `dmfc1` dispatcher (`0x436c`) and its table entries for `$f1` to `$f21` (`0x439c`-`0x443c`), SGI's instructions in assembly (30 routines) |
| `pk_ax` | the floating-point register accessors slice 6 does not run: `dmfc1` of `$f22` to `$f31` and `dmtc1` of `$f1` to `$f19`, and the dispatcher that jumps into the `dmtc1` table by index (`0x4444`-`0x4554`, twenty-nine routines of 8 bytes and one of 48), SGI's instructions in assembly because Rust leaves the move out of the delay slot and comes out 12 bytes |
| `pk_ay` | 30 functions slice 6 does not run: the FP-register setters, register spills and parks, reset-path steps and fill (`0x455c`-`0x45b4`, `0x45cc`, `0x45e0`, `0x46d4`-`0x4848`, `0x4cb0`, `0x4ed0`, `0x4fa4`, `0x50c8`-`0x513c`, `0x54d8`, `0x5598`, `0x5634`, `0x57ec`) |
| `pk_az` | 27 functions no slice runs: the exception stops, the launch mailbox, TLB entry readers, flash programmable and erased checks, a string sender, a ring read, command polls, a message drain, hub record and board class readers, sample refreshers and a lock (`0x2a60`-`0x2c48`, `0x4884`, `0x5840`, `0x5884`, `0x5b30`, `0x5c10`, `0x5e88`-`0x5ea0`, `0x611c`, `0x64a8`-`0x6d70`, `0x8b28`-`0x9824`, `0xa394`) |
| `pk_ba` | 27 functions no slice runs, 6,728 bytes, SGI's instructions in assembly: the flash erase sequence, record sorts and lookups, a postfix mask evaluator, node record addresses, the memory-fault line writers, a polling loop and printers (`0xa4ec`, `0xa5fc`, `0xadcc`, `0xb53c`, `0xbb0c`-`0xc3c8`, `0xc9d0`, `0xcfbc`, `0xdfb0`, `0xe2b0`, `0xf14c`-`0xf210`, `0xf99c`, `0xfc40`-`0xfea4`, `0x1173c`, `0x1240c`, `0x1349c`, `0x13c3c`, `0x14244`, `0x14574`) |
| `pk_bb` | 27 functions no slice runs (`0x14a18`, `0x14c2c`, `0x14ed0`, `0x157d4`, `0x15be8`, `0x164c4`-`0x16660`, `0x16a34`-`0x16b98`, `0x18a18`-`0x18a80`): the PROM log's and the I2C driver's error texts, two Hub block commands, a widget register record; 12 are Rust, 15 assembly |
| `pk_bc` | 27 functions no slice runs between `0x18a8c` and `0x1c3f8`: the address returns, the hub slot flush, the link-table lookups, the line reader, the flag-string and microsecond routines and the configuration dump (`0x18a8c`-`0x18abc`, `0x18e78`-`0x18ff4`, `0x1957c`, `0x1a35c`-`0x1a59c`, `0x1a7f4`-`0x1a828`, `0x1b444`, `0x1bb4c`, `0x1c09c`-`0x1c120`, `0x1c294`, `0x1c3f8`) |
| `pk_bd` | 27 routing-topology, queue and request helpers no slice runs (`0x1c7c4`-`0x228f0`): 24 are SGI's instructions in assembly, `0x1d984`, `0x1ea9c` and `0x200ac` are Rust |
| `pk_be` | 27 functions no slice runs between `0x2321c` and `0x28820`: a ring of 24-byte entries, the nibble helpers, the table-address getters and their dispatcher, two console reports, a decimal parser, the memory alias check and the trap address decoder (nine Rust, eighteen SGI's instructions in assembly) |
| `pk_bf` | 22 functions no slice runs: the node-record dumps and register-field printers (`0x288cc`-`0x2c2d4`) and the routines they call outside that range (`0x2f204`, `0x30498`, `0x3043c`, `0x30ab8`, `0x32560`, `0x32cbc`), SGI's instructions in assembly |
| `pk_bg` | 3 functions no slice runs: the answer prompt and its two flag setters (`0x187b8`, `0x1891c`, `0x189b8`), SGI's instructions in assembly; `0x187b8` is listed as three functions in `functions.txt` (the dispatcher and getters the package first carried are `pk_bb` and `pk_bc`) |
| `pk_nw01` | 7 functions no slice runs, all Rust: the node record dump's heading, address report, entry walk, word, flag-mask and part printers (`0x65dc`, `0x6124`, `0x6aa0`, `0x6e3c`, `0x80e4`, `0x817c`, `0x845c`) |
| `pk_nw02` | 16 of the 20 functions of package cpu-new-02, all Rust (`0x0857c`, `0x08868`, `0x08998`, `0x09310`, `0x0947c`, `0x09578`, `0x09680`, `0x0a588`, `0x0ab68`, `0x0ae1c`, `0x0b034`, `0x0b19c`, `0x0b460`, `0x0bf60`, `0x0c01c`, `0x0c278`): the component walkers, the router error report, the memory-bank percent lines, the promlog start and the slot helpers; `0x08c5c`, `0x0992c`, `0x0b598` and `0x0bc28` are still SGI's bytes. `0x0857c`, `0x08868`, `0x08998`, `0x09578` and `0x0ab68` are overflow functions |
| `pk_nw03` | functions no slice runs, in Rust: the byte-limit clamps (`0xc4dc`), the node record word and window verdicts (`0xd4b0`, `0xd540`, `0xd634`), the slot entry check (`0xe49c`) and the record store (`0xf594`); the rest of the package is listed in [the spec](../../docs/research/specs/spec-ip27prom-nw03.md) |
| `pk_nw03` | functions no slice runs, in Rust: the byte-limit clamps (`0xc4dc`, `0xc680`, `0xc7f8`, `0xd70c`), the node record word and window verdicts (`0xd4b0`, `0xd540`, `0xd634`), the tag dispatcher (`0xe0e4`), the slot entry check (`0xe49c`) and the record store (`0xf594`); the rest of the package is listed in [the spec](../../docs/research/specs/spec-ip27prom-nw03.md) |
| `pk_nw04` | 25 Rust routines no slice runs (`0x10a34`-`0x13e58`): the RAM pattern test, the error-state walkers and printers, the PROM variable and log commands and the status bit commands; `0x11f04`, `0x135a0`, `0x13b7c` and `0x13d64` are listed as several functions in `functions.txt` |
| `pk_nw05` | the directory dump, memory compare and router table commands, in Rust (`0x13e58`, `0x14078`, `0x142c8`, `0x14a8c`, `0x14bdc`, `0x1517c`, `0x153a0`, `0x153c4`, `0x15770`) |
| `pk_nw06` | 30 monitor-command routines no slice runs (`0x18cec`-`0x1be78`, 7,172 bytes of Rust for SGI's 6,680; [spec](../../docs/research/specs/spec-ip27prom-nw06.md)), all Rust: the module NIC and partition id, the system controller's NVRAM dump and edit, password and debug switches, its input ring and console loop, the Hub error spool, CPU request words, the config print, NIC prints and the flash sector erase. Eight functions.txt entries held several routines each and are split here |
| `pk_main` | `0x58c3c`-`0x5a7a0`: the main routine, which spans `pk_m` and `pk_n` (see below) |

The ranges are the functions stock executes from reset to the end of the banner line (`pk_o` and `pk_p` hold what the later slices add). A function is
rebuilt whole, including paths that run never or only later.

## Ship build: os_type

`build.sh --features os-type OUTDIR` builds the ship image: the stock build plus the `os_type` early check of [os-type](../../docs/designs/os-type.md#12-the-origins-cpu-prom-side-as-built-2026-12-04) (`src/ostype.rs`, hooked behind the same feature). Without the feature the build, and so every scenario, is unchanged. With the byte at NVRAM `0x7c00` set to 1 in the Origin 200 and 2000's table and a big-endian start, the PROM clears mode-word bit 15 in the node flash and restarts once; it never writes a second time. On this port on QEMU's `origin200` the console shows the switch line and the CPU restarts little-endian; the little-endian half does not exist in the image yet. A little-endian start takes the way back only when the start-up block of `tools/pack/startblock.py` is at the reset vector; without it the flash holds no big-endian PROM, so the PROM says so, writes nothing and boots on. The way back (`src/ostype_le.rs`, in the little-endian build) erases and reprograms sector 0 from a RAM image with bit 15 and the credit's top bit set, then cold-resets; it refuses before the erase on any doubt. The board puts the 64 KiB image in first free memory, the node offset the memory directory's entry 4 at `0x2100` names (`0x19000` as the PROM fills it, below the PROM's RAM copy at `0x1a00000`), and refuses with a console line when that entry is not valid. On a machine with more nodes each other node's sector 0 is rewritten first, through that node's boot window, and this node's last: every node's sector is checked before any erase, a node already switched is skipped, and the other nodes' processors are stopped before the first erase and the nodes reset after the last. The node list is the PROM's topology table (Hubs with a processor); a little-endian start credits the record's adjust byte at `0x97`. Host tests: `ip27/prom/tools/test_ostype.py` (both ports); the model run is `tools/bootcheck/ostype-prom`.

`build.sh --order le --features nt-handover OUTDIR` builds the little-endian ship image with the NT hand-over (`src/handover.rs`, [authentic-firmware section 1.3](../../docs/designs/authentic-firmware.md#13-the-rebuilt-proms-own-hand-over-ip27-and-ip35)), entered after the os-type check in place of loading the base I/O monitor. The hand-over logic is the IP35 port's; the IP27 board decodes `MD_MEMORY_CONFIG`'s three-bit bank codes, reads the record page and layer from the slot `ip27pack.py --layer` writes (a table at flash `0x5b1b8`, the pieces in the flash the streams leave idle; `tools/pack/layerslot.py`), and leaves the other slices in the PROM's launch loop, where NT's HAL launches them. It refuses with a console line when the image was packed without a layer or the slot is not whole. Host tests: `tools/test_ostype.py`; the build is checked by `build-all.sh`'s `ip27prom` step.

## Fast loop

Rebuilding one function: [`tools/promfast`](../../tools/promfast/README.md) gives `summary` (facts to write your Rust from),
`listing` (SGI's instructions), `decompile` (Ghidra's C, analysed once per payload and cached), `sizes` (Rust against SGI's size per function, even when the link overlaps) and `scen`
(one scenarios file against a fresh build), each one command. Their output is for your terminal only, never the repository.

## Layout by subsystem

The work packages above are the order the code was rebuilt in, not what it does. The target is the layout of
[ip32/prom](../../ip32/prom/README.md): one module per subsystem, functions named for their behaviour.
[`subsystems.tsv`](subsystems.tsv) is the plan: a row per function in `functions.txt` with its flash offset, subsystem, name,
one-line purpose and evidence (`rebuilt` for names taken from the Rust, `strings` for text the function prints, `spec`, `calls`
for a placement from the call graph, `none`). The 27 subsystems are `reset`, `cpu`, `cache`, `memory`, `hub`, `xtalk`, `router`,
`klconfig`, `ioc3`, `uart`, `i2c`, `nic`, `l1`, `environment`, `flash`, `monitor`, `baseio`, `decompress`, `partition`, `diag`,
`error_report`, `boot`, `time`, `util`, `libc`, `console` and `unknown`. A function whose role the evidence does not settle is
`unknown` and, with no behaviour known, named `unknown_<offset>`; a known place with an unknown role keeps its subsystem and
that name. Subsystem counts are `awk -F'\t' 'NR>1{c[$2]++} END{for(k in c)print k,c[k]}' subsystems.tsv`.

Naming rule: a snake_case verb phrase for what the function does, with no flash offset, no `fn_`/`f_`/`asm_`/`ptr_` prefix and
no name taken from SGI's text or tables; it is unique inside its module, so the module carries the subsystem and the name does
not repeat it. A function keeps its `#[export_name]` (`rb_fn_<offset>`) and `.text.fn_<offset>` section whatever it is called, so
the overlay, the comparer and every `extern fn_<offset>` call stay as they are, and its doc comment starts with `/// 0x<offset>`.
Every package has moved: `src/router.rs` first (the routing tables' distribution, from `pk_ai`), then the other packages in
seven batches of about ten. A move changes the compiler's output even when no source line changes (one codegen unit with
LTO orders functions by symbol and module path), so the image is not byte-identical across a move. Each batch is checked
by the build step with the stock payload: every scenario passes or is a documented divergence.

## Free link

`build.sh OUTDIR` (the free layout is the default; `--layout free` says it outright) links our code anywhere in the flash's code
ranges instead of at SGI's addresses and writes `ip27prom.elf` (`ip27prom-le.elf` for the little-endian build), then (big-endian only) checks that the main routine's body has no frame
(`tools/check_frameless.py`). A first pass measures every section, `tools/pack/freelink.py layout`
places them (`fixed.txt` stays at SGI's offsets; the rest goes best-fit into the gaps of the code ranges in `data.txt`), and
a second pass links them there with `PROM_LAYOUT=free` (`build.rs`: `fn_<offset>` and `k1_fn_<offset>` name our section).
`freelink.py image` lays the ELF over the user's payload (`datamap.py` data at SGI's offsets, every code pointer and vector
`j` word rewritten, a pointer table our code never reads left as SGI's bytes) and writes the address map that
`tools/compare` reads (`--link-map`); `freelink.py check` fails unless image and map agree. `promdiff/run.py --free`
runs the differential scenarios on that image. `fixed.txt` (`freelink.py pinned ELF` writes it): the vector area, the reset
code, every function linked at or called through the reset-vector alias, and everything `pre_copy.txt` lists. A function
outside the first group stays at SGI's offset while its code fits SGI's span and moves once it outgrew it. What the free link does not yet take: Rust or assembly that names an SGI address (data kept inside a
function's range, a string in a function) instead of a symbol; those scenarios fail on the free image until they do
(the access ratchet counts them).

Against stock (QEMU `sgi-origami` `a6d4df441a5`, one processor): the free image's slice 2 with RAM stores has the same 379,976 requests, 4,965
RAM store records and 200 console bytes, with `copycheck.py --link-map` passing, and slice 6 (`RAM=0`) the same 10,106,809 requests and 818 console bytes,
through the address map (`tools/compare` `--link-map`; `tools/trial.sh` builds and runs it that way). `divergences.d/ramcode.txt` is the one class
the free link adds: the four routines that store code addresses other than through sp (the jump buffer, a start hook, a callback, a table copy).
The same image with the one pointer at `0xdd738` left at SGI's value diverges at request 249,298 of slice 2 and the run stalls.

The little-endian free link (`--order le --layout free`) lays out the same way: `freelink.py image` writes the RAM image, with our code little-endian, SGI's data as SGI stores it and the monitor's gzip range (bytes `0xae000` to `0xca000` kept for the layer) free for code (the exception is SGI's global-pointer table, which the image stores in the CPU's order, `gp_cpu_order` in `freelink.py`: our code loads it with plain `ld`s), and
`freelink.py elf PORT ELF` checks its placement alone (no overlap, no section over data, pinned functions in place). `tools/pack/ip27le.py` turns that image and the ARC layer into the flash a node can boot (mode word, byte sum, layer slot, and QEMU's doubleword reading of the flash); `devarc/run-qemu.py ip27le` runs it with the image as the node's own flash. On QEMU the processor starts little-endian and reaches the TLB test; its mapped flash window must carry the uncached attribute 3, as the little-endian `map_boot_flash` sets it, because QEMU's little-endian flash lane is only in that window (gap list, FW-IP27-04).
The
compiler-made functions (the bus accessors, `_R...` names) share one section, `.text.helpers`, that the layout places. build-all.sh builds and checks it last in the `ip27prom` step. `tools/build ip27prom-sgi` builds and checks the layout at SGI's addresses; it is in no default group.

## Packed image

`../../tools/pack/ip27pack.py HYBRID.bin unpack/ip27unpack.elf pinned.txt PACKED.bin --map PACKED.map` turns the hybrid (`freelink.py image`'s, which ends with the payload and is padded here with the erased flash the PROM's copy reads past it) into an
image whose PROM unpacks itself: SGI's routine at `0x5668`, which copies flash to RAM at `Copying PROM code to memory`, becomes a
jump to `unpack/` (an LZMA decoder and a gzip -6 deflater, `no_std` Rust, 6.2 KB at `0x5b200` and 11.6 KB at `0x5f700`, built by `unpack/build.sh OUT`). The unpacker rebuilds the same
`0xdde00` bytes in RAM from raw pieces (`0` to `0x5b000`, which runs before the copy, `0xdd000` on), two LZMA streams for the rest and, when
`gzip -6` makes the base I/O PROM's gzip stream (SGI's it does), that stream: it is stored as LZMA of the monitor's ELF (a 128 KiB dictionary, so the
decoder's ring and the deflater's tables fit the RAM below the gzip stream, which the image fills last) and deflated again, which leaves 189,115 bytes of the code sectors idle
where storing it raw leaves 118,038. `unpack/tests/deflate.rs` checks the deflater against `gzip -6` (`tools/toolchain/test-host.sh ip27/prom/unpack --release`). The streams are stored in the flash between `0x5b000` and `0xdd000` that the copy leaves idle,
around `pinned.txt`: the ranges the PROM reads as data or runs from there before the copy. Design and numbers:
[ip27-compressed-prom](../../docs/designs/ip27-compressed-prom.md). `tools/pack/test_ip27pack.py` runs the unpacker in Unicorn
(`IP27UNPACK_ELF`), and with `IP27PROM_PAYLOAD` and `IP27PROM_FREE_ELF` on the real free-linked hybrid; the `ip27prom` step does both. Compare a packed run with the stock captures as above, with `--ours-image PACKED.bin` and `packed.d/` added to
the divergence list; `tools/copycheck.py TRACE HYBRID FLASH PACKED.map` checks the RAM copy against the hybrid. A packed free-linked image has been checked only in Unicorn, not yet against stock's slices on QEMU.
`--layer LAYER.bin` adds the ARC layer for the little-endian hand-over: the record page and layer go into the idle flash in at most eight pieces, a 72-byte table at `0x5b1b8` names them, and the packer stops when the idle flash is too small. `test_ip27pack.py` rebuilds the real free-linked image in Unicorn with a 72,932-byte layer in place and reads the layer back.

`../../tools/pack/ip27dual.py` packs a little-endian half beside this one: its bytes ride the end of the two streams, which this unpacker never decodes, and a record at `0x5b080` locates them; `../../tools/pack/startblock.py` makes the reset vector reach either half's code in either byte order. Both are host-tested on stand-in halves only: the little-endian half image, its monitor and its unpacker do not exist yet, and the monitor alone (268,418 bytes as LZMA) is larger than the idle flash.

## Status

208 of the 208 functions the stock run executes from reset to the first line of the banner are rebuilt
(`python3 -I tools/modmap.py`): the hybrid image makes the same 264,171 compared requests and the same
80 console bytes as stock on QEMU's `origin200` with one processor, and
the same RAM stores apart from those through sp (a function's own frame) and the pointer stores `divergences.d/` declares.
Slice 2 (to the end of the copy) has 258 executed functions, all rebuilt (the last eight, the memory pattern tests and the routines that drive them, are `pk_q`).
Hand assembly stands where the timed waits need SGI's instruction count: `0x2826c`, `0x28290`, `0x2b948` and `0x5a908`.
The reader at `0x3a980` is hand assembly, because Rust's frame was 16 bytes over. `ip27prom.code.json` (the sgi-prom code file,
`promkit code`) and `modules.json` (`tools/modmap.py --json`) describe the functions and packages.

Slice 3 (to `Discovering local IO`, 335 executed functions) and slice 4 (to the NUMAlink discovery, 347) are all rebuilt, and so is the start-up
sequence at `0x514c4` that runs through all of slice 5 (`pk_y`, 8,660 bytes: the file used to list it as two functions, `0x514c4` and `0x5289c`, but the second
is the middle of a loop in the first). Slice 5 (to `Checking partitioning information`, 376 executed functions) has 375 rebuilt and 1 left (`0x4bccc`). The start-up routine `0x4def0` and its out-of-line tail `0x4e640` are one function, as `0x514c4` and `0x5289c` were.
Slice 6 (to the CPU PROM's last line, `Loading BASEIO prom` and its `DONE`, 433 executed functions, [notes](slices.d/s6.txt)) has all 433 rebuilt (`python3 -I tools/modmap.py --unrebuilt s6` lists none); the last 30 (packages `an` to `as`) are SGI's instruction sequences in assembly that assemble to SGI's bytes, not Rust, and are pending conversion to Rust. Outside the slices, no stock capture runs the functions rebuilt in `pk_au`, `pk_av`, `pk_ay` and `pk_az`, so the differential harness alone checks them: thirty readers (`pk_au`, [spec](../../docs/research/specs/spec-ip27prom-au.md)); the 30 coprocessor-0 move-table functions at `0x420c`-`0x4324`, as assembly equal to SGI's bytes (`pk_av`, [spec](../../docs/research/specs/spec-ip27prom-av.md)); 30 more (`pk_ay`, 2,128 bytes: 28 are SGI's instructions in assembly and equal SGI's bytes, 0x45e0 and 0x47a8 are Rust; [spec](../../docs/research/specs/spec-ip27prom-ay.md)); and 27 more (`pk_az`, 5,336 bytes: 9 in Rust, 18 in assembly; [spec](../../docs/research/specs/spec-ip27prom-az.md)). Package `ba` rebuilds 27 more, 6,728 bytes of SGI's instructions in assembly, equal to SGI's bytes and checked by the harness alone ([spec](../../docs/research/specs/spec-ip27prom-ba.md)). Package `bc` adds 27 more at `0x18a8c`-`0x1c3f8` (2,376 bytes; 26 are SGI's instructions in assembly, only 0x18e78 is Rust), checked the same way ([spec](../../docs/research/specs/spec-ip27prom-bc.md)). After that line the base I/O PROM,
a separate image the CPU PROM loads and runs, prints the menu; its rebuild is [ip27/baseio](../baseio/README.md).
`ovf_layout.py` and `pre_copy.txt` follow the longest capture: a function that a slice runs after the copy may not sit in the flash tail. The list follows slice 6.
Free flash is nearly spent. `ovf_layout.py` places 60,356 bytes of overflow after the copy in 70,728 free bytes below the copy's end, and the 9,764 left are in holes of 472 bytes at most.
A function too big for any hole goes in pieces: a main piece in its own range and helpers (`.text.ovf.fn_<offset>.<word>`) of at most 472 bytes. `0x4d8a8` is built that way, a main piece of 1,104 bytes and a helper of 168, and `0x4def0` has two helpers of 32 and 144 beside its 2,440-byte main piece
(its Rust inlined whole is 1,316 bytes against SGI's 1,128, and no hole that size is left once the other overflow functions are placed). A smaller opt-level does not help (`z` saves 1.1 percent of the overflow code and breaks the link).

The main routine at `0x58c3c` is the exception to the rules below. SGI's callees need its 1,184-byte frame at SGI's
address, and its Rust is larger than the function, so `src/boot.rs` makes the frame and saves registers in SGI's
order in assembly, and runs a body that has no frame of its own: it keeps its state in SGI's spill slots and reaches
SGI's code through inline assembly. `tools/check_frameless.py` fails the build if the compiler gives the body a frame,
a callee-saved register, or a value in `$at` across a call, on both byte orders; the little-endian body reads and writes SGI-layout memory through `hw::frame`, whose accessors are inline and reverse by hand, because a call or a hoisted mask constant would make the compiler build a frame. It is larger than any one hole below the copy end, so it
is an overflow function in two pieces, `.text.ovf.fn_58c3c` and `.text.ovf.fn_58c3c.post` (the code from the copy on);
`ovf_layout.py` places each, and `overlay.py` writes the entry jump for the first only.

Rules a rebuilt function lives by, each learned from a divergence:

- `#[inline(never)]`, export name `rb_fn_<offset>`, section `.text.fn_<offset>` (`.text.k1.` before the
  PROM's TLB entry, `.text.ovf.` when Rust is bigger than SGI's function; `build.rs` checks the first two).
- SGI's frame size, padded if need be: SGI's callees read stack words nobody wrote.
- 2026-11-29: call sites and frame layout are free, so a Rust function may call others. A function's stores into its own frame are a declared, counted class: `ramown` in `divergences.d/frames.txt` (every store through sp)
  or the bounded `ramframe` ([SPEC](../../tools/compare/SPEC.md)), and the harness's own-frame fold. Data, a caller's frame and every request still match.
- SGI's instruction count where code runs after the Hub counter starts and before a timed wait.
- Calls to other functions go through `extern` `fn_<offset>`, never by a Rust path across packages.
- Every module declares an `extern` `fn_<offset>` with SGI's signature: one `-> !` declaration makes LLVM drop the code after
  every call to it, in every module (IP35 0x69438 ran into padding after 0x50c34 returned).
- Overflow code that can run after the PROM copies itself to RAM must sit below flash `0xdde00`, the end of the copy
  (`tools/ovf_layout.py` places it and fails the build when it cannot). `pre_copy.txt` lists the functions seen only
  before the copy, which may use the tail above it; `tools/precopy.py` regenerates it from a stock capture.
- The PROM sums its image after the copy and stops unless the sum is zero modulo 256, so `overlay.py` sets one byte
  of an unused cleared word. `COPY_CHECK=1 tools/trial.sh` also checks that the RAM copy equals the image.

Regenerating the code file: `promkit unpack` the image, then
`promkit code PROM.json --segment ip27prom --hand functions.txt --exact --executed executed.txt --out ip27prom.code.json`.
