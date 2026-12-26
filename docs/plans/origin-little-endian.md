# Origin PROMs built little-endian, then the dual image

Status: plan, revised 2026-12-03 against shoji `main` `16be82a1` to answer its independent review ([review](../reviews/2026-12-03-origin-little-endian.md), 27 findings). The first version was written against `48ae838c`. It covers the IP27 CPU PROM 6.156 (Origin 200, Origin 2000, Onyx2) and the IP35 CPU PROM 6.210 (Origin 300, Origin 350, Fuel, Tezro). Both rebuilds have every function in our source, and their hybrids compare equal to SGI's stock PROM. The owner's order for what follows is: build them little-endian with the ARC library, then rebuild the base I/O PROMs. [program.md section 3](program.md#21-prom-rebuilds-and-readability) gives the route per machine: rebuild finished, little-endian build with the ARC library, then the dual image.

Each section keeps three kinds of statement apart: **measured** (a number from a build or file in hand, with the command), **estimate** (arithmetic on measured pieces, with the assumption named) and **unknown**. Proposals are marked as such. Every machine result named here is from an emulator.

Read with: [authentic-firmware](../designs/authentic-firmware.md) sections 1, 4 and 11; [dual-boot-image](../designs/dual-boot-image.md); [ip27-compressed-prom](../designs/ip27-compressed-prom.md); [chain-load](../designs/chain-load.md); the O2 precedent in [ip32/prom](../../ip32/prom/README.md) (the little-endian build, the ARC layer and the dual-order image); [ip27/prom](../../ip27/prom/README.md) and [ip35/prom](../../ip35/prom/README.md). Decisions: [D-0026](../decisions/D-0026-one-to-one-means-behavioural.md), [D-0031](../decisions/D-0031-two-firmwares-alpha-style.md) with its three amendments, [D-0032](../decisions/D-0032-flash-erase-safety.md) and [D-0025](../decisions/D-0025-origin-latch-modelled-as-replay.md).

## 1. Where the rebuilds stand

### 1.1 Measured

Sizes measured on `48ae838c` with the test bench's payloads, by `tools/promfast/promfast sizes`, each port's `build.sh` and `tools/pack/overlay.py`. Pointer counts from `tools/pack/datamap.py` (package 4). ELF contents measured on `16be82a1` (section 1.2).

| | IP27 6.156 | IP35 6.210 |
|---|---|---|
| Payload | 908,752 bytes | 1,476,264 bytes |
| Code entries in `functions.txt` (data spans left out) | 1,330 | 1,483 |
| Code entries with a section in the big-endian ELF | 1,324: six are missing (section 1.2) | all |
| Our code, big-endian, opt-level `s` | 350,396 bytes for SGI's 369,836 | 404,028 bytes for SGI's 438,676 |
| SGI's bytes still in the hybrid | the data, 194,317 bytes (127,904 non-zero, 91,482 in strings), the nested base I/O monitor's gzip stream, 344,599 bytes, and the six missing functions, 1,904 bytes | the data, 381,564 bytes (196,696 non-zero, 115,912 in strings), and the monitor's gzip stream, 656,024 bytes |
| `naked_asm` functions in SGI's instruction sequences that load or store data other than stack saves | 190, 63,236 bytes (the review counts 189) | 370, 164,832 bytes (the review counts 368) |
| `naked_asm` functions that are order-neutral: CP0 and cache only, register moves only, or stack saves only | 214, 9,488 bytes | 191, 13,476 bytes |
| Other data access in our code (the review's counts, forms in section 2.3) | 3,951 `rd*`/`wr*` calls, 345 and 165 direct `read_volatile`/`write_volatile`, 105 inline `asm!` loads and stores through a base other than `$sp`, 76 `gp_slot!` uses, three `global_asm!` blocks, 189 pointer casts and 26 pointer calls off the helper lines | 3,053, 205 and 200, 51, `$gp` loads at 782 sites, no `global_asm!`, 174 and 69 |
| Code pointers in SGI's data (`datamap.py`: 64-bit with high half `0xc0000000`, and 32-bit flash addresses) | 1,690: 241 at a function's start, 1,449 inside one | 1,891 (1,883 of 64 bits, 8 of 32): 395 at a start, 1,496 inside |
| Code addresses held as `j` instructions in bytes the data map calls data | the vector table's `j` words at `0x0` to `0x3f` ([chain-load section 3.2](../designs/chain-load.md#32-the-dual-order-boot-block)) | the entry stubs at `0x100`, not counted |

The first version's IP27 figure of 182 code pointers was wrong: its scan skipped the 1,552 pointers below the monitor header (most are the jump tables in the span at `0x5afa8`) and counted the data spans as code. The inside pointers are switch labels (30 runs on the IP27, 52 on the IP35) and 13 and 28 single pointers that look like function entries `functions.txt` missed ([prom notebook, 2026-12-03](../notebooks/prom.md)). Some of the runs are still read by our code. The IP27 error text dispatcher (`0x3ab30`, `leaf.rs`) loads a handler from SGI's table through `gp_slot!` and calls it, and the handlers are the case labels at `0x3ab78` that `l1.rs` keeps in `global_asm!` because the table fixes their addresses.

So the CPU PROMs are our code, and they are still tied to SGI's image in three ways. Every function sits at SGI's address, because SGI's data holds code pointers and the overlay writes our code over SGI's spans. The data is SGI's bytes, taken from the user's payload when the image is packed, since no SGI code or data may be committed. And the menu and command monitor are the base I/O PROM, which is still mostly SGI's bytes.

### 1.2 Six IP27 functions are not in the ELF

Observed on `16be82a1`: of the IP27's 1,330 code entries, six have no section in `ip27prom.elf`, so the overlay leaves SGI's 1,904 bytes there. Every IP35 code entry has one (its two former gaps, `0x44758` and `0x5a588`, are rebuilt).

- **`0x333a4` has no Rust.** Commit `1190072b` left it as SGI's bytes after two tries (380 bytes against SGI's 332) but marked its `subsystems.tsv` row `rebuilt`. It is a wrong status, not a link fault.
- **Five sections carry a suffix the linker script does not name:** `.text.fn_0f594_nw03` and `.text.ovf.fn_117e8_nw04` (`error_report.rs`), `.text.ovf.fn_16194_s` and `.text.ovf.fn_16320_s` (`environment.rs`), `.text.ovf.fn_3d138_ak` (`l1.rs`). The suffixes are the names of the `extern` aliases callers use. `ip27/prom/build.rs` reads a section name up to the end of its hex digits and writes `KEEP(*(.text.ovf.fn_3d138))`, which matches nothing. No caller names `rb_fn_3d138` (callers reach SGI's address through `fn_3d138`), so the linker's section garbage collection drops the unmatched section without a warning.

A trial build with the five suffixes removed (not committed) links all five: `.text.fn_0f594` lands at SGI's address and the other four in overflow holes `ovf_layout.py` found. Their behaviour was not run. `ip35/prom/build.rs` has the same name parser, so it can lose a function the same way, but none is lost today.

What the free link needs from this: all six rebuilt and linked (package 5a), and a build that fails when a code entry has no section or a placed section's name does not match the script's pattern exactly, so a gap cannot pass silently again.

## 2. What "built little-endian" means for these crates

### 2.1 The target and the code (measured)

Package 1 added the target `mips64el-r10000-none` (the big-endian JSON with `target-endian` `little`, an `e-` data layout and `llvm-target` `mips64el-unknown-none`, still MIPS IV, n64) and `--order le` on both `build.sh` scripts and on `promfast sizes`.

Both crates build for it with no source change, because nothing in them tests the byte order. That build is wrong, not useful. Its value is a measurement: 350,396 bytes on the IP27, the same as big-endian, and 403,984 on the IP35. The IP35's little-endian link overlaps one function (`0x53798`, 472 bytes in SGI's 464-byte span), so both little-endian ELFs link with `--noinhibit-exec` and are not fit for the overlay until the free link exists. Coded in one LZMA stream after the big-endian code, with its words swapped, the unchanged little-endian code costs 217 bytes on the IP27 and 346 on the IP35. MIPS code generation does not depend on the byte order, so **every byte the little-endian half costs comes from the changes we make for byte order**, and those changes should stay few and local.

A second experiment made the eight `rd*`/`wr*` helpers reverse 16-, 32- and 64-bit values, with nothing else changed. Measured in the toolchain image (the review reproduced these within 0.2%):

| Port | Big-endian code | Reversal inline | Reversal out of line | Out of line: alone, LZMA | Out of line: after the big-endian code | *r* |
|---|---|---|---|---|---|---|
| IP27 | 350,396 | 461,144 (+31.6%) | 389,420 (+11.1%) | 131,883 | 49,972 | 0.379 |
| IP35 | 404,028 | 507,012 (+25.5%) | 437,356 (+8.2%) | 159,579 | 43,915 | 0.275 |

*r* is what the little-endian code costs after the big-endian code in one stream, divided by what it costs alone ([dual-boot-image section 2.4](../designs/dual-boot-image.md#24-sharing-code-between-the-halves)). The O2 measured 0.59 with both halves at -Oz and 0.79 across optimisation levels. Our two figures are a floor: converting the `naked_asm` and routing the direct accesses adds reversals. The R10000 has no byte-swap instruction, so the reversal must stay out of line, as on the O2.

### 2.2 The byte-order rule (proposal)

The rule is the O2's ([authentic-firmware section 1.1](../designs/authentic-firmware.md#11-comparing-a-little-endian-build-with-a-big-endian-trace)): a little-endian CPU reaches the same bytes at the same addresses and reads them in its own order.

- **Everything SGI's code lays out in memory stays as SGI laid it out**: KLCONFIG, the node and router records, the PROM's tables and globals, the console buffers. The access helpers reverse every 16-, 32- and 64-bit value on the little-endian build and are the identity on the big-endian one. The little-endian build then writes the same bytes to the same addresses as the big-endian build, which is what makes the comparison of section 2.6 work.
- **The global-pointer table is the one exception.** Our code loads it through `$gp` with a plain `ld`, in Rust and in the many `naked_asm` copies of SGI's instructions, and cannot reverse each value there, so the packer (`tools/pack/freelink.py`, `gp_cpu_order`) stores the table, `$gp - 0x8000` to the end of the payload, in the CPU's order on the little-endian image. A read of it through `rd64` is then wrong (`ip27/prom/tools/test_gp_table_readers.py`).
- **Rust-only memory stays in the CPU's order**: locals and Rust structures whose address is never taken.
- **Out-parameter cells.** A local whose address goes to a callee that fills it through a helper holds SGI's order after the call. The review counts 35 such sites on the IP27 and 48 on the IP35 for the `&mut x as *mut uN` form alone, plus `as_mut_ptr() as u64` forms. Such a cell is read with a cell helper that reverses on the little-endian build, as the O2's `be_cell` does (`ip32/prom/firmware/src/be.rs`).
- **Frames shared with SGI-layout code.** A `repr(C)` structure another function reads or writes at SGI's offsets (the main routine's frame in `boot.rs`, the `Nofault` jump buffer in `diag.rs`, `UpdateFrame` in `flash.rs`) is SGI-layout memory: every field goes through the helpers.
- **Hub and Bedrock registers** reverse through one switch. QEMU gives a little-endian CPU these 64-bit registers byte-reversed, and `crates/hub` says hardware "probably preserves the doubleword (inferred)". The PROM crates have no dependencies, so their switch is a third copy beside `crates/hub` (`HUB_REG_SWAP`) and `crates/bedrock` (`REG_SWAP`). Proposed: `crates/hub` and `crates/bedrock` stay the source of truth, and a host test in each PROM crate fails if its constant disagrees with theirs. The comparer reverses every wide access, so agreement with stock shows consistency with this rule, not what the chips do.
- **Bridge, XBridge, PIC and IOC3 registers** follow the byte-address rule, as devarc's front-ends do: a 32-bit register at doubleword offset 4 is read at offset 4 and reversed.
- **Flash reads** depend on how the node presents a flash doubleword to a little-endian CPU, which is unknown on hardware ([chain-load section 3.2](../designs/chain-load.md#32-the-dual-order-boot-block)). QEMU's IP27 model gives the doubleword reading: a 64-bit flash read needs no reversal and a 32-bit read at `A` comes from `A ^ 4`. QEMU's IP35 model gives the byte reading, so flash follows the byte-address rule there. The flash helpers take the reading as a build parameter, named as `crates/nodeflash` names it (`Lane`). A build for one reading is an approximation with a stated limit: it runs only if the hardware matches. Package 14 runs both readings on QEMU.
- **The mode word** at flash `0x64`, in SGI's 80-byte record at `0x60` to `0xaf`, is read with the flash helper. The little-endian build's copy has bit 15 clear. Its comparison with Config, and progress code `0xb4` on a mismatch, stay as SGI's.

### 2.3 Code that assumes big-endian

- **SGI's instruction sequences that touch data**: 190 functions on the IP27 and 370 on the IP35. Their loads and stores bake in big-endian offsets and values, so they become Rust over the access helpers. The owner's ruling of 2026-11-29 already requires this conversion for both builds, so it is not little-endian-only work.
- **Instruction-counted code.** The IP27 keeps hand assembly where a timed wait needs SGI's instruction count (`0x2826c`, `0x28290`, `0x2b948`, `0x5a908`, [ip27/prom](../../ip27/prom/README.md)). On the IP35 every rebuilt function keeps SGI's count, because QEMU schedules the two processors by it. Proposed: on the IP27 these four keep a `cfg`-selected pair, the big-endian body byte-identical to SGI's and a little-endian assembly body with its own reversals. The IP35's converted functions keep SGI's count on the big-endian build as today, and the little-endian build declares its timing windows (section 2.6).
- **Order-neutral `naked_asm`**: CP0 and cache moves, register moves and paired doubleword stack saves (214 and 191 functions). They assemble for either order unchanged. Those that are SGI's sequences still fall under the same ruling, but the little-endian build does not wait on them.
- **Other loads and stores.** `$gp` loads and `gp_slot!` reads of SGI's global pointer table stay plain `ld`s, because the packer stores that table in the CPU's order (section 2.2), inline `asm!` loads and stores through a non-`$sp` base (`uart.rs`, `cpu.rs`, `xtalk.rs` among others), the IP27's three `global_asm!` blocks, plain pointer casts, and `ptr::read`, `copy` and `slice::from_raw_parts`. All become helper calls. A ratchet in the manner of `tools/lint-mmio` (a baseline count that may only fall) fails the build on a load or store outside `hw.rs` (package 2b), so the harness is not the only net.
- **The reset and exception entries.** On the IP27 the reset vector is a `naked_asm` stub (`reset.rs`, `.text.k1.fn_00000`, a `j k1_fn_00800`), and the vector table's `j` words at `0x0` to `0x3f` are re-entered: a second processor jumps to `0xbfc00010`. The three `global_asm!` blocks are not entries: the one in `boot.rs` is the main routine's prologue and epilogue, and the two in `l1.rs` are the error text dispatcher's cases. The IP35 has no `global_asm!`. Code run from flash before the copy must be stored so that the chosen flash reading delivers it as instructions. `devarc/flash-lane.py` does that transform for devarc's flash images today.

### 2.4 Layout and data (proposal)

The little-endian code is 8 to 11 percent larger before the assembly is converted, and the IP27's SGI layout has 9,764 bytes left, in holes of 472 bytes or less. The little-endian build therefore cannot keep SGI's addresses. The conversion of section 2.3 cannot keep them either, because a converted function can outgrow SGI's span. Hence the free link comes before the conversion (section 5).

- **Code is linked freely, except a pinned set.** `fn_<offset>` resolves to our `rb_fn_<offset>` instead of SGI's address. The overflow machinery and `ovf_layout.py` are not used. Absolute code addresses in the Rust become symbol references. The review could not reproduce the first version's counts of them (115 and 164), so package 2b counts them.
- **The pinned set stays at SGI's flash offsets** in both orders: whatever something other than a pointer in the data fixes in place. Section 5.2 lists it and package 5c checks it.
- **Data stays at SGI's offsets.** Every data pointer and the `$gp` value then stay valid. The code pointers in the data (section 1.1) are rewritten from the link's address map, and so are the vector table's `j` words. A switch-label run that our code no longer reads is dead and is left as it is. A run our code still reads needs a label in our code for each entry (package 5b).
- **The data comes from the user's payload at build time**, as the O2's assets do. `tools/pack/datamap.py` and the committed `data.txt` files (package 4) classify every byte and list the relocations, with no SGI bytes.
- **The big-endian build moves to the same free link** (ruling 2). Its comparison with stock adds one declared class: code addresses in RAM, compared through the address map rather than skipped (package 5d).
- **Where free code goes.** The IP27's main code range runs from `0x39c` to `0x5afa8` (371,724 bytes, from `data.txt`), larger than the big-endian code's 350,396 bytes, so the big-endian free link fits SGI's code ranges and the copy length stays SGI's. The little-endian code is larger, and its image carries no monitor gzip stream, so that stream's 344,599 bytes are free for it. Code that runs after the copy must lie inside the copied range: `0xdde00` bytes on the IP27, the two 1 MiB pages at `0x1a00000` on the IP35.

### 2.5 The payload copy

Both PROMs copy their image from flash to RAM and run from the copy: the IP27 copies `0xdde00` bytes through the routine at `0x5668`, the IP35 copies its whole payload to `0x1a00000` of its node. Both add up the bytes of the copy and stop unless the low byte of the sum is zero.

- The copy becomes the unpacker, as in the IP27's first packed image ([ip27-compressed-prom section 7a](../designs/ip27-compressed-prom.md#7a-the-first-proof-run-2026-11-27)). The little-endian build needs its own unpacker build. The LZMA decoder in `ip27/prom/unpack/src/lzma.rs` is already shared with the O2's two orders.
- The byte sum does not depend on byte order, but the little-endian image is other bytes, so the packer sets the fix-up byte for each half.
- **What runs before the copy is a measured set, not a closed one.** `pre_copy.txt` lists the 118 IP27 functions the longest stock capture ran only before the copy. About 900 of 1,335 functions never run in any slice, so a function in the compressed region could run before the unpacker and crash. The packed image needs a static call-graph closure from the reset vector (package 18). The IP35's set is not captured at all.
- Until the base I/O monitor is rebuilt the little-endian image carries no monitor gzip stream, so its RAM image is about 345 KB (IP27) and 656 KB (IP35) shorter than the big-endian one. What follows the RAM copy on the IP27 is still unread ([ip27-compressed-prom unknown 3](../designs/ip27-compressed-prom.md#8-unknowns)). The IP35 maps its copy with two 1 MiB TLB pages, so its RAM image must stay under 2 MiB unless that mapping changes.
- **Decoder scratch RAM.** The little-endian unpacker decodes the big-endian prefix as its dictionary (section 4.3), which needs that prefix resident before the copy: 1,314,383 bytes on the IP27 and 2,289,230 on the IP35 (820,240 for the interim IP35 without the monitor). The final IP35 figure is more than its two 1 MiB pages. RAM usable before the copy was answered only for the first proof, which needed none ([ip27-compressed-prom unknown 5](../designs/ip27-compressed-prom.md#8-unknowns)). Where the dictionary goes is unknown (section 8).

### 2.6 What proves a little-endian build correct

The stock comparison carries over, with limits. The O2's little-endian build is compared with SGI's big-endian trace by byte address: `promtrace.py diff --ours-le` decodes our trace by byte address, so a request is an address, a width and the bytes in address order. The O2's list `ip32/prom/divergences-le.txt` declares two things, a `lewrite` line for CRIME control bit 8 and a `ram` line for the copy loop's code. Its 19 timing windows of 15 requests are reported by `--resync`, not declared ([prom notebook](../notebooks/prom.md), the O2 little-endian entry). For the Origins a window must be declared with a code range and a bound on its length, or "identical" is weaker than stock (package 6). The proofs, in order of cost:

1. **Per function, on the host.** `tools/promdiff` runs a little-endian ELF against SGI's big-endian code by byte address (package 3). Its positive control, a build with `rd32` left unreversed, diverges.
2. **Per boot slice, on QEMU.** Capture the little-endian image on `origin200` and `origin300` and compare by byte address with the stock captures of each slice, declaring the timing windows. On the IP27 the CPU is made little-endian by the modelled mode-word replay (D-0025). The IP35 cannot use the replay on QEMU today (section 7, question 3). Two-processor IP35 runs diverge wherever an instruction count schedules the processors, so one-processor captures come first.
3. **Persistent stores.** The flash record, the PROM log sectors and the NVRAM must come out byte for byte as the big-endian build leaves them, through a scenario that writes each store (package 17). The stock slices end at the banner, before any write, so nothing covers this today.
4. **NT through it.** A boot check per machine in which the little-endian PROM, not the chain loader or a reset-vector stage, starts NT to the desktop, alongside the existing `origin200-prom-desktop`, `origin2000-prom-desktop`, `origin300-prom-desktop` and `origin350-prom-desktop`. The new checks' names are placeholders.

## 3. Where the ARC library joins

The O2's layer ([authentic-firmware section 3.2](../designs/authentic-firmware.md#step-3-plan-the-arc-layer-inside-the-little-endian-prom)) is a flash segment that the PROM copies to RAM and calls from Start System with a table of its own services (`crates/arcfw/src/promsvc.rs`). The Origins differ in two ways.

### 3.1 The PROM is n64 and the layer is o32 (proposal, departs from the design)

The O2 PROM and devarc both use 32-bit o32 code. The Origin PROMs are n64 and run from 64-bit addresses (`0xc00000001fc00000`, `0x9600000001a00000`), and NT's loader calls the firmware vector as o32 code with 32-bit pointers. Proposed: keep the layer an o32 segment built by devarc, as `o2prom` is, and have the PROM build a small table of o32-callable thunks in compatibility-space RAM. Each thunk saves the o32 state, aligns the stack to 16 bytes, sets what the PROM's code needs in Status, calls the n64 service and returns. The other way, linking `arcfw` into the n64 image, would mean an n64 port of its `fw` module and an o32 thunk on every firmware-vector entry.

[authentic-firmware section 4](../designs/authentic-firmware.md#4-the-arc-library-and-the-bring-up-tool) says otherwise: each little-endian PROM links the library behind a build option, and inside a PROM the PROM's own device code does the device work, so the library never needs devarc's drivers. This proposal keeps devarc's ISP1040 and ISP12160 drivers in the segment until the base I/O PROM's drivers exist. That departure needs the owner's sign-off or a design amendment before package 9 starts (section 7, question 1).

### 3.2 The menu is not there yet

On both machines the menu and command monitor live in the base I/O PROM, which the CPU PROM inflates and runs at `Loading BASEIO prom`. That monitor is SGI's big-endian code (on the IP27, 719 of its 1,806 functions are our source and 41 of them Rust). A little-endian CPU cannot run it, and an interpreter is ruled out (D-0031, second amendment). Until the base I/O rebuild lands, the little-endian build calls the layer at that point instead (ruling 1).

### 3.3 The services

What replaces SGI's services in the little-endian half, until the base I/O monitor is rebuilt:

| Service | Little-endian half | Notes |
|---|---|---|
| Console | the CPU PROM's own console output and input (the IOC3 UART on the IP27, and on the IP35 the console the CPU PROM uses, through the L1 or the I/O board's UART) | through the thunk table |
| Menu and command monitor | the CPU PROM's POD monitor (rebuilt in Rust) for low-level work, and the layer's firmware menu where NT's boot would otherwise stop (devarc's `ip35_irix` menu today) | SGI's base I/O menu arrives with its rebuild |
| Memory, processors and devices | the CPU PROM's KLCONFIG: the layer builds its ARC tree and memory list from it | deletes devarc's guarded RAM sizing and slot probing ([authentic-firmware section 3.3](../designs/authentic-firmware.md#33-origin-200-and-2000-ip27), step 3) |
| Disks | devarc's polled ISP1040 driver (`devarc/src/isp.rs`) and the ISP12160 driver on the Origin 350 and Fuel | the departure of section 3.1. SGI's drivers and the ISP microcode are in the base I/O PROM and replace devarc's once rebuilt |
| Environment | NT's variables in a store of the little-endian half's own, SGI's set untouched ([authentic-firmware section 11.1](../designs/authentic-firmware.md#111-the-shape), item 7). Names that mean the same in both, such as `console` and `TimeZone`, stay shared | `arcfw::env::Ip27Nvram` keeps NT's `OSLOADER` and its siblings in the PROM's own environment fields of those names, so it cannot be this store as it stands. Package 19 chooses the store per machine |
| Cache flush, halt, restart, reboot | the CPU PROM's routines through the table | |
| The way back to IRIX | the little-endian PROM's return command (name open, ruling 3) and `os_type` set to `irix` ([D-0039](../decisions/D-0039-os-type.md)) at an ARC restart, calling `nodeflash::install::switch_to_irix` from RAM (D-0032), as `devarc/src/ip35_irix.rs` does for the IP35 with its interim `OSMODE` page variable, which D-0039 replaces | the IP27 has no caller of it yet (package 15) |
| Display | none from the PROM. The HAL and devarc's PCI display set-up as today | |

Once the base I/O monitor is rebuilt, its little-endian build replaces the POD-and-layer menu, its disk drivers replace devarc's, and the layer is entered from Start System as on the O2.

## 4. The dual image

### 4.1 Layout

The shape is the O2's prototype (`tools/pack/dualpack.py`), carried to n64 images ([dual-boot-image section 8](../designs/dual-boot-image.md#8-recommendation)):

1. A start-up block at the reset vector that runs in either order: `nodeflash`'s template, `Lane::Either` on the IP27, and the byte reading on the IP35 while QEMU's Bedrock model gives it. The stock PROM re-enters its vector table, and a second processor jumps to `0xbfc00010`, so every re-entered slot needs a stub that tests Config.BE and jumps to its own half.
2. The big-endian half: its pre-copy code raw where it runs, its unpacker, then the start of the shared stream.
3. The little-endian half: its pre-copy code raw, stored for the flash reading, its unpacker, then its part of the shared stream: code with the words swapped, data, and the ARC layer.
4. One LZMA stream with two stop points (lc 1, lp 2, pb 2): the big-endian unpacker stops after the big-endian image, and the little-endian unpacker decodes that prefix as its dictionary and goes on.
5. On the IP35 only, the 4 KiB record page and the copy of SGI's sector 0 in the flash tail (D-0032).

Byte order is chosen by the mode word, bit 15 at flash `0x64`, at a cold reset. Nothing else holds a copy. Each half's switch rewrites it: the `nt` volume-header program from IRIX (ruling 3), the return command from the little-endian half.

### 4.2 Flash budget

Measured pieces, from the `48ae838c` builds:

| Piece | IP27 | IP35 |
|---|---|---|
| Big-endian body (hybrid, monitor stream removed) plus the monitor's ELF, one stream | **430,714** (572,897 + 741,486 raw) | **697,252** (820,240 + 1,468,990 raw) |
| Big-endian pre-copy code, raw (`pre_copy.txt`, our Rust) | 32,016 (118 functions) | not captured |
| Flash data the pre-copy code reads in place (`pinned.txt`, from the first packed image) | 9,044 | not captured |
| Big-endian unpacker (`ip27/prom/unpack`) | 5,208 | not built |
| Little-endian CPU PROM code with reversing helpers, alone (section 2.1) | 131,883 | 159,579 |
| SGI's data alone, LZMA | 47,457 | 62,865 |
| ARC layer: devarc's whole chain-loaded stage, an upper bound (`devarc/build.sh ip27chain`, `ip35chain`) | 32,152 (73,248 raw) | 35,331 (83,228 raw) |
| The O2's layer for comparison (`o2prom`) | 20,876 (47,312 raw) | |

Estimates on those pieces. The IP35 takes the IP27's pre-copy figures and unpacker. The little-endian pre-copy code is the big-endian one times the growth measured in section 2.1, the little-endian unpacker the big-endian one times the O2's measured 1.092, the little-endian data 5,028 after the big-endian data, the gzip regenerator 6,000 until the monitor is rebuilt, the start-up block 256, and the later little-endian monitor the big-endian monitor's LZMA times the measured compressed growth (1.019 IP27, 1.005 IP35) times *r*.

Two corrections from the review apply to every row and are not folded into the tables:

- **The 5,028 for the little-endian data is the wrong scale.** It is the O2's compiled-in Rust data (5,028 of 29,487 bytes). The Origins' little-endian data is SGI's bytes in SGI's layout, equal to the big-endian data except the relocated code pointers (1,690 and 1,891 words). If each relocated word cost its full width, the data would cost 13,520 bytes (IP27) and 15,128 (IP35), which is 8,492 and 10,100 more than the tables assume (estimate, and an upper bound only if the rest of the data costs nothing after the big-endian copy).
- **The pre-copy code is counted twice.** The 572,897-byte body includes the pre-copy code, which the tables also add raw. The tables overstate the big-endian half by that code's share of the stream (unmeasured, under 32,016 bytes).

#### IP27: code area 917,504 bytes, sectors 0 to 13

| *r* | Big-endian half | Little-endian half, no monitor | Free, interim | Little-endian monitor | Free, final |
|---|---|---|---|---|---|
| 0.379 (the floor of section 2.1) | 483,238 | 137,465 | 296,801 | 101,925 | 200,876 |
| 0.59 (O2, both halves alike) | 483,238 | 165,292 | **268,974** | 158,669 | **116,305** |
| 0.79 (O2, levels differ) | 483,238 | 191,669 | 242,597 | 212,455 | 36,142 |
| 1.00 (nothing shared) | 483,238 | 219,364 | 214,902 | 268,930 | **-48,028** |

#### IP35: the IRIX flasher's limit of 2,097,152 bytes

The record page and stock-sector copy, 69,632 bytes, are included.

| *r* | Big-endian half | Little-endian half, no monitor | Free, interim | Little-endian monitor | Free, final |
|---|---|---|---|---|---|
| 0.275 (floor) | 749,776 | 133,615 | 1,144,129 | 138,974 | 1,011,155 |
| 0.59 | 749,776 | 183,883 | **1,093,861** | 298,163 | **801,698** |
| 0.79 | 749,776 | 215,798 | 1,061,946 | 399,235 | 668,711 |
| 1.00 | 749,776 | 249,310 | 1,028,434 | 505,361 | 529,073 |

What the tables say:

- **The interim dual image fits both machines at any *r*.** That is the image with SGI's monitor in the big-endian half and no monitor in the little-endian half. Building the little-endian CPU PROMs before the base I/O PROMs costs no flash risk.
- **The IP27's final image** (a monitor in each half) fits at *r* of about 0.88 or below and not at 1.00. With the data correction's upper bound the crossover moves to about 0.86. That is wider than [dual-boot-image](../designs/dual-boot-image.md#1-the-answer-per-machine)'s 87,211 at 0.59, for two measured reasons: today's big-endian body compresses to 430,714 against the 435,916 estimated from SGI's image, and data kept in SGI's layout shares almost all of itself between the halves. Both rest on the layout rules of section 2.4.
- **The IP35 fits with room at every *r***, as the design said.

Unmeasured: the little-endian builds' real sizes after the assembly conversion and the relink, the little-endian unpacker, the IP35's pre-copy set, the thunk table, the rebuilt monitors and the start-up block's vector stubs.

### 4.3 Decode time

At the decoder's measured upper bound of 96 instructions per output byte, decoding the big-endian prefix before the little-endian half's own bytes costs about 126 million instructions on the IP27 (1,314,383 raw bytes) and 220 million on the IP35 (2,289,230). Both are over the 100 ms silent-gap budget proposed in [dual-boot-image section 7](../designs/dual-boot-image.md#7-no-visible-decode-delay) unless the unpacker prints progress, as the O2's does, and the module interleaving that section proposes is built. The interim little-endian half needs only the big-endian CPU PROM body as dictionary, not the monitor, if the stream stores the monitor last: about 55 million instructions on the IP27 (estimate). The RAM that dictionary needs is section 2.5's open question.

## 5. Work packages

Each package is sized for one Sonnet builder: named files, one acceptance check that can fail, and the repository's rules (spec in our words, no SGI bytes or decompiler output committed, a test that fails without the change). The big-endian build must stay identical to stock after every package, by the `tools/promdiff` run and the slice comparisons the package can affect. Where a package changes what the linker orders, a byte-identical ELF cannot be the bar (moving code between modules changes LTO's output, [ip27/prom](../../ip27/prom/README.md)), and the slice comparison is.

### 5.1 Done

| # | Package | Commits (branches `le-pkg1`, `le-pkg3`, `le-pkg4`, landing) | What it established |
|---|---|---|---|
| 1 | Little-endian target and build switch | `d21d7053` (`tools/pack` reads section sizes from little-endian ELFs), `d2166d64` (`--order le`) | Both ports build little-endian. Big-endian ELFs unchanged (sha256 `80f811f4...`, `a86566fc...`). No CI job builds the little-endian ELFs (package 1b) |
| 3 | Little-endian differential harness | `639192e4` | `run.py` takes an ELF of either order and compares by byte address. With a hand-made reversing copy of `ip27/prom`, all 71 scenarios of `ioc3.rs` pass, and the same build with `rd32` unreversed diverges in 9. The big-endian run of all 20,650 IP27 scenarios is unchanged. Only the ip27 profile was run little-endian |
| 4 | Data map and data builder | `fbc48876` | `datamap.py` and `ip27/prom/data.txt`, `ip35/prom/data.txt`: every non-code byte classified, code pointers listed by target function and addend. `check` rebuilds the non-code bytes from the map, writing each pointer afresh from its function name, and fails for a wrong target. Left over: the inside pointers (section 1.1), the `j` words, and the six IP27 functions of section 1.2 |
| 5c | Free link, pinned set and address map | branch `le-pkg5c` | `build.sh --layout free` for both ports, `tools/pack/freelink.py` (`pinned`, `layout`, `image`, `check`), `fixed.txt`, and `jump` lines in `data.txt` for the IP27's vector table. The big-endian free ELF of each port builds and passes `check`; a code pointer left at SGI's value fails it. 24 IP27 pre-copy functions are larger than SGI's span, so the pinned set keeps a function at SGI's offset only while it fits (the vector area, reset code and cache walk always). `run.py --free` runs the differential scenarios on the image: scenarios that make our code read an SGI address inside a function's old range still fail (package 5e's list). The default build is byte-identical |
| 5e (IP27) | The free link proven against stock | branch `le-pkg5e` | `ip27/prom/tools/trial.sh` builds and compares the free image through `--link-map`. Slice 2 with RAM stores (379,976 requests, 4,965 store records, 200 console bytes, `copycheck.py` passes) and slice 6 (10,106,809 requests, 818 bytes) match stock, with `ramcode` the one new class (`divergences.d/ramcode.txt`). One pointer left at SGI's value fails slice 2 at request 249,298. Found on the way: `fn_05a98` jumped by SGI's offset (fixed), labels inside overflow pieces resolved to the wrong section (fixed), and the map had no bound for a pc past SGI's span (`span=`) or for overflow pieces (`piece`). The IP35 half is not run: it needs `dev foldcache`, `dev timer`, the repeated-poll fold, the stop text over a range and the one-line hybrid boot, none on the run tool's main |

### 5.2 The free link (package 5, in five parts)

The free link is what lets code move. Its pinned set, its address map and the comparer that reads the map are separate parts, so that they touch separate files.

#### The pinned set

This code stays at SGI's flash offsets in both orders. Proposed, and checked by package 5c:

| Class | IP27 | IP35 |
|---|---|---|
| The vector area | `0x0` to `0x800`: the `j` table at `0x0` to `0x3f` (re-entered: a second processor jumps to `0xbfc00010`, and code addresses `0xbfc00038`), `fn_00000` (the reset vector, `.text.k1.fn_00000`), `fn_00380` and the entry stubs at `0x100` | `0x0` to `0x400`, including the CPU configuration record at `0x60` to `0xaf` (`fn_00060` in `functions.txt`, data) and the entry stubs at `0x100` |
| Code entered by an address that is not a data pointer | the targets of the `j` words, unless package 5c rewrites the words from the map (proposed: rewrite them, as a third relocation form) | the same for its stubs |
| Code that depends on its position or alignment | none found | the cache-line walk at `0x4980` and the data after it that it jumps into (`0x4e8c`), kept together at SGI's offsets |
| Code read as data before the copy | none fixed: the main routine's overflow piece at `0x74ed8`, which the pre-copy code runs from flash (`pinned.txt`), moves with its function. The 9,044 bytes of flash the pre-copy code reads are data and stay put anyway | not captured (package 18) |
| Code called through the reset-vector alias `k1_fn_<offset>` | not pinned: the alias resolves to `KSEG1` plus our offset | the same |
| Code that must stay inside the copied range | everything run after the copy: below `0xdde00`, the end address SGI's data holds at `0xdd700` | everything: inside the two 1 MiB pages at `0x1a00000` |

#### The address map

The link writes a text file beside the ELF, one line per placed section, with `fn_<offset>` (SGI's offset), our flash offset and length, and the label symbols inside it. Every tool that today reads SGI's offsets reads it when given an image of ours.

#### Packages

| # | Package | Inputs | Files | Acceptance |
|---|---|---|---|---|
| 5a | Link completeness and the six IP27 functions | none | `ip27/prom/src/l1.rs`, `environment.rs`, `error_report.rs`, `monitor.rs` (for `0x333a4`), `ip27/prom/build.rs`, `ip35/prom/build.rs`, `ip27/prom/subsystems.tsv` (the `0x333a4` row), scenarios in the already registered `scenarios_ip27_monitor_r5.py` | Both `build.rs` fail when a code entry of `functions.txt` has no placed section or a section name does not match the placement pattern exactly. That check fails on `16be82a1` (six IP27 entries) and passes after. The six functions pass their scenarios, and the IP27 slices that run them stay identical |
| 5b | Inside pointers and missed entries | 4, 5a | `tools/pack/datamap.py`, `test_datamap.py`, `ip27/prom/data.txt`, `ip35/prom/data.txt`, `ip27/prom/functions.txt`, `ip35/prom/hand.txt`, and the module files that export a label | Each switch-label run is `dead` (no reference to the table's address in our code, by a check in `datamap.py` over the ELF's `$gp` and constant loads) or `live` (each entry names a label symbol our code exports, such as the `0x3ab78` cases). Each single inside pointer becomes a `functions.txt` entry or is shown dead. `datamap.py check` fails on a `live` run whose label is missing from the ELF |
| 5c | Free link, pinned set and address map | 5a, 5b | `ip27/prom/build.rs`, `ip35/prom/build.rs`, both `build.sh`, `tools/pack/freelink.py` (new: places our code, keeps the data at SGI's offsets, applies the relocations from the map), `test_freelink.py`, `ip27/prom/fixed.txt`, `ip35/prom/fixed.txt` (the pinned set) | A `free` layout for both orders writes the image and its address map. `freelink.py check` fails when a pinned section moved, a relocation or `j` word does not equal its target's mapped address plus addend, code run after the copy lies outside the copied range, or a code entry is missing. Host tests show each failure on a hand-broken image. The big-endian free ELF passes all `tools/promdiff` scenarios of both ports |
| 5d | The comparer reads the address map | none (a hand-made map in the tests) | `tools/compare/promtrace.py`, `SPEC.md`, `test_promtrace.py`, `scenario.py`, `ip27/prom/tools/precopy.py`, `ip27/prom/tools/copycheck.py` | `--link-map MAP` generalises `--ovf-map`: a pc of ours maps to SGI's function and offset, so `ramframe`, `ramown`, `ramfn`, `ramloc`, `ramstk` and `skip` lines keep SGI's offsets, and the frame size is read at our address in `--ours-image`. A new `ramcode` class compares a stored value that is one of our code addresses with stock's value through the map, rather than skipping it, for stores through any base (`Nofault`'s jump buffer is not `$sp`-relative). Tests: a store of the right function's address compares equal, a store of a neighbouring function's address diverges |
| 5e | The free link proven against stock | 5c, 5d | `ip27/prom/divergences.d/` and `ip35/prom/divergences.d/` (a `ramcode` file each), both READMEs, the prom notebook | The big-endian free-linked image matches stock to slice 6 on the IP27 and slice 3 on the IP35, with `ramcode` the only new declared class, and `copycheck.py` passes. Slice 3 on the IP35 because its slice 4 stock captures differ from each other from record 26,226,037 ([ip35/prom](../../ip35/prom/README.md)). All on one processor. One relocation left at SGI's value must make the comparison fail |

5a and 5d touch disjoint files and can start now. 5b follows 5a (both touch `l1.rs`, and 5b may edit `functions.txt`). 5c follows 5b (`datamap.py`) and 5a (`build.rs`). 5e follows 5c and 5d.

### 5.3 Shared tooling still open

| # | Package | Inputs | Files | Acceptance |
|---|---|---|---|---|
| 1b | CI builds the little-endian ELFs | 1 | `tools/toolchain/build-all.sh` (the `ip27prom` and `ip35prom` steps) | Both steps also link `--order le --layout free` last and run `freelink.py elf` on it (the free link, not SGI's layout, which the little-endian IP27 code overflows). A little-endian build or check broken on purpose fails the step, and the big-endian checks run first. The little-endian image is laid over the payload and made into a flash image (`tools/pack/ip35le.py` for the IP35); it is stored for QEMU's reading of the flash, which stays an approximation until the hardware's is known |
| 2 | Byte-order access classes | 1 | `ip27/prom/src/hw.rs`, `ip35/prom/src/hw.rs` | Helpers for SGI-layout memory, out-parameter cells, Hub or Bedrock registers (with the host test that the constant equals `crates/hub` and `crates/bedrock`), bus registers, and flash by `Lane`, and the rule for shared `repr(C)` frames in the module doc. Host tests of each class in both orders. Big-endian ELFs byte-identical. The package-3 positive control rerun in the tree on a module whose only data access is through the helpers: its scenarios pass little-endian, and fail with one helper unreversed. (`ioc3.rs` also needed its `$gp` loads routed through `rd64`, which is module work.) |
| 2b | Access ratchet | 1b (shares `build-all.sh`) | `tools/prom-access` (new, after `tools/lint-mmio`), `ip27/prom/access.txt`, `ip35/prom/access.txt` (baselines), `build-all.sh` | Counts per module every load or store outside `hw.rs` in the forms of section 2.3, plus absolute flash-window constants. The step fails when a count rises. A test adds one `read_volatile` and sees the step fail |
| R | Scenario discovery by file name | none | `tools/promdiff/scenarios.py`, `scenarios_ip35.py` | Scenario files are found by name pattern, so a new file needs no registry line. The scenario count for each port is the same before and after |
| 6 | Little-endian comparison rules for the Origins | 5d (shares `promtrace.py`) | `tools/compare/promtrace.py`, `SPEC.md`, `test_promtrace.py` | Declared timing windows: an `lewindow LO HI MAXREC reason` line allows a resync only for requests issued from code in that range, and for at most that many records. `diff` fails on a window outside every line or longer than its bound. Origin rules for the mode word and Config's byte-order bit as `lewrite` lines. Tests: a window inside its bound passes, one record over fails, an undeclared one fails |

### 5.4 Per port, making each module byte-order clean

For each module of `ip27/prom/src` and then `ip35/prom/src`: convert its `naked_asm` that touches data to Rust over the package-2 helpers, route its other accesses through them (section 2.3), lower its `prom-access` baseline, and add little-endian scenarios. Instruction-counted functions get the `cfg` pair of section 2.3. These packages wait on package 2 and, for their port, on 5e, so a function that grows past SGI's span costs nothing.

Distribution of the data-touching assembly, from the review's scan (not re-measured here):

| Port | Modules |
|---|---|
| IP27, 189 functions | `router.rs` 23, `error_report.rs` 21, `monitor.rs` 17, `util.rs` 11, `klconfig.rs` 11, `hub.rs` 10, `reset.rs` 10, `cpu.rs` 9 (mostly CP0), and fewer in the rest |
| IP35, 368 functions | the `pk_c` to `pk_r` work-package files, 7 to 38 each, 16 files |

One package covers about 30 such functions: one large module or a group of small ones. `boot.rs` on the IP27 (the main routine's frame kept in SGI's layout) is a package of its own. On the IP35 the work follows the module moves already under way (`pk_*` into subsystem modules), so a package takes a module after its move lands.

Acceptance per package: the big-endian harness passes and the affected slices stay identical, the module's little-endian scenarios pass in the package-3 harness, and its `prom-access` counts reach zero.

#### Shared files

A typical rebuild commit also touches `subsystems.tsv`, a scenario registry, `lib.rs`, the port's README and, on the IP35, `hand.txt` (the review counts 128, 74, 52 and 50 touches of these since 2026-11-25). The rules for parallel module packages:

- A module package edits only its module files, its own new scenario file (found by package R's discovery) and its own file under `divergences.d/`.
- `subsystems.tsv`, `functions.txt`, `hand.txt`, `lib.rs`, the READMEs and the prom notebook are registries. A package that needs a line there writes it as a separate last commit. The session's integration branch lands those commits one at a time, each rebased onto the last, so at most one registry commit is in flight.
- `tools/toolchain/build-all.sh` and the `prom-access` baselines follow the same rule. A module package lowers only its own module's baseline lines.

### 5.5 Per port, the little-endian image

IP27 first, then the IP35 with the same packages. The IP35 packages touch only `ip35/` and can run alongside the IP27's once the shared tooling has landed, except where a row names a shared file.

| # | Package | Inputs | Files | Acceptance |
|---|---|---|---|---|
| 18 | Static pre-copy closure, and the IP35's pre-copy capture | none | `ip27/prom/tools/closure.py` (new), its test, `ip35/prom/pre_copy.txt`, `ip35/prom/pinned.txt` (new) | A call graph from the reset vector to the copy, from the ELF and the data map's pointers, lists every function that may run before the copy. Every function in `ip27/prom/pre_copy.txt` is in it, and a test with a call edge removed loses its callee. The IP35's set is captured to the copy on `origin300`, as the IP27's was |
| 7 | Reset path and pre-copy code little-endian | 5.4 done for the modules 18 lists, 6 | the port's `reset.rs` and the flash-lane step in its `build.sh` | The free-linked little-endian image, mode word bit 15 clear, starts on QEMU and reaches `Copying PROM code to memory ... DONE`. IP27: the CPU made little-endian by the replay. IP35: waits on QEMU (section 7, question 3). The byte-address comparison against the stock slice to that line on `origin200` (and `origin300`) holds with its windows declared within package 6's bounds. A big-endian CPU with the little-endian word stores `0xb4`, as stock does |
| 8 | Little-endian unpacker and single-order packed image | 7, 18 | `ip27/prom/unpack/`, `tools/pack/ip27pack.py` (an IP35 profile, raw ranges from the address map and package 18's closure) | The packed little-endian image reaches the CPU PROM's last console line, then stops where the base I/O load was, with a declared message. The dictionary and model sit where section 8's scratch-RAM answer says |
| 9 | Service thunks and the PROM's hook | 8, section 7 question 1 | `crates/arcfw/src/promsvc.rs` (an n64 table beside the O2's), the port's `baseio.rs` | With the option off, the image equals package 8's. With it on, a test layer receives the table and prints through the console thunk. The `o2prom` image is byte-identical before and after |
| 10 | Layer front-end `ip27prom` (`ip35prom`) | the table of package 9 | `devarc/src/ip27prom.rs` (`ip35prom.rs`), a link script, `devarc/build.sh` | Builds an o32 segment linked for RAM that builds its tree from KLCONFIG and drives disks with devarc's drivers. Host tests of the KLCONFIG reader |
| 19 | NT's boot variables in their own store | none | `crates/arcfw/src/env.rs`, `ip27/hal/src/bootvars.rs`, the IP35's equivalent | A store for NT's variables that leaves SGI's environment bytes untouched, chosen per machine with the evidence for its location. Host test: writing every NT variable leaves SGI's store byte-identical. The existing chain-loader desktop checks still pass |
| 11 | NT through the little-endian PROM | 9, 10, 19 | `tools/bootcheck` (new checks and image builder) | New desktop checks reach the NT desktop on `origin200` (`origin300`) with the layer inside the PROM. Each check's marker list has a negative marker for the chain loader's and the reset-vector stage's own lines, so it cannot pass through the old route. Two-processor and Origin 2000 variants follow |
| 15 | The way back from the little-endian half (IP27) | 9, 10, 19 (shares `ip27/hal`) | `ip27/prom/src/` (a new module for the return command), `devarc/src/ip27prom.rs` (the menu entry and `os_type=irix`), `ip27/hal` (the restart path's request in the processor-interface flag) | The return command and `os_type=irix` park the other processors and call `nodeflash::install::switch_to_irix` from RAM. Host test: the existing power-loss sweep over that call. On QEMU, NT to IRIX lands in the big-endian half. The command's name is the owner's (ruling 3) |
| 17 | Persistent stores byte for byte | 8 | `tools/promdiff` scenario files for the flash variable writer, the log sectors and the NVRAM writers, and one QEMU scenario per port | For each writer, the little-endian build leaves the same bytes as the big-endian build and as SGI's code, compared on the store's raw image after the write. A writer with one reversal removed fails |

Packages 9 and 10 run in parallel once the table's layout lands in package 9's first commit.

### 5.6 The dual image

| # | Package | Inputs | Files | Acceptance |
|---|---|---|---|---|
| 12 | Origin dual packer | 8 and 10 for one port | `tools/pack/originpack.py` (new, from `dualpack.py`), tests | One stream with two stop points, swapped code words, the lane transform for raw little-endian pieces. `originpack.py check`: within the code area, both halves decode equal to their builds, both byte sums good. It prints the measured budget of section 4.2 |
| 13 | Start-up block and vector stubs | 12 | `crates/nodeflash` | A Config.BE stub in every re-entered vector slot. Host tests under each lane reading, as a big-endian and as a little-endian CPU, for the boot processor and a second processor entering at `0xbfc00010` |
| 16 | The `nt` program for the dual image | 13 | `chainload/ip27`, `chainload/ip35` (an `nt` mode) | From IRIX, `nt` on a dual image clears bit 15 (program-only) and cold-resets, staging nothing. It refuses an image that is not a dual image. Host tests under the same lane readings. SGI's half gains no command (ruling 3) |
| 14 | Boot both halves | 12, 13, 15, 16 | `tools/bootcheck` | The big-endian half compares identical to stock with the unpack step declared. The little-endian half reaches the NT desktop. The round trip IRIX to NT to IRIX on QEMU, with the power-loss sweep of `nodeflash` over the switch back, under both lane readings of the IP27 flash (QEMU's `swap` and `follow` option, [authentic-firmware section 11.2.3](../designs/authentic-firmware.md#1123-origin-200-and-2000-ip27), which does not exist yet) |

### 5.7 What can start now, and the order

Once packages 1, 3 and 4 land, six packages start in parallel, each on files no other touches: **1b**, **2**, **5a**, **5d**, **R** and **18**.

Then, in order: 2b after 1b, 5b after 5a, 5c after 5b, 6 after 5d, and 5e after 5c and 5d. The module packages of section 5.4 start per port after 2 and that port's 5e, in parallel under the registry rule. Package 7 follows the modules package 18 lists and package 6, then 8, then 9 and 10 in parallel. 19 can run at any time before 11 and 15. Then 11, 15 and 17. The dual image's 12, 13, 16 and 14 come last.

## 6. Decisions of 2026-12-03

1. **The little-endian half may ship before its menu exists.** The interim dual image carries the CPU PROM's POD monitor and the ARC layer's menu in the little-endian half; the base I/O menu joins it when the base I/O rebuilds land.
2. **A relinked big-endian half still counts as 1:1 with stock.** Both halves are free-linked with data at SGI's offsets, and code addresses held in RAM become a declared, checked difference class in the big-endian comparison (package 5).
3. **The switch from IRIX is a volume-header program named `nt`.** It sets the stored byte order and resets; SGI's big-endian half keeps no new command. The little-endian side's return command is still to be named.

4. **The ARC layer stays a separate o32 segment, permanently.** Its only caller is NT, which is a 32-bit (o32) system. The segment calls down through a small device-services table (disk, console, clock, memory map). First devarc's drivers fill the table; once the base I/O rebuild gives the n64 PROM its own drivers, they fill it instead. The ARC code itself is never rebuilt as n64.

5. **The free-linked layout becomes the main build (2026-12-04).** Once package 5e proves it against SGI's boot slices, CI builds and checks the free layout; the layout at SGI's addresses is kept only as a tag. "Identical to SGI" is proven by behaviour (every scenario and the slice comparison), which is the 1:1 definition of D-0026. This lifts the size limit on making the code readable: a pilot on IP27 `i2c.rs` (40246dd3) removed every `naked_asm` block and address call and grew the module 26%, which the layout at SGI's addresses could not absorb across all modules.

## 7. Open questions and outside dependencies

Questions for the owner, raised by the review and not settled by the rulings:

1. **The ARC layer as an o32 segment with devarc's drivers** departs from [authentic-firmware section 4](../designs/authentic-firmware.md#4-the-arc-library-and-the-bring-up-tool), which links the library into each little-endian PROM and leaves device work to the PROM's own code (section 3.1). It needs sign-off or a design amendment before package 9.
2. **The return command's name** (ruling 3 leaves it open). Package 15 needs it.
3. **The IP35's little-endian start under QEMU.** QEMU's IP35 model overwrites flash bytes `0x60` to `0xaf` with its own record, so a written mode word never reaches the latch (RE-7, [authentic-firmware section 11.2.4](../designs/authentic-firmware.md#1124-origin-300-and-350-fuel-tezro-ip35)). A rebuilt little-endian PROM compares the word at `0x64` with Config and stops with `0xb4` on a mismatch, so the word QEMU supplies decides whether the IP35 image runs at all. Packages 7 and 14 on the IP35 wait on a QEMU `sgi-origami` change that models the board record and lets the guest's word through. The bring-up property alone would only make the PROM stop with `0xb4`.

Dependencies outside shoji:

| Dependency | Where | Needed by |
|---|---|---|
| The capture plugin's `dev le` line, a five-line patch, unlanded ([prom notebook](../notebooks/prom.md)) | the run tool | 7, and every little-endian slice comparison |
| `dev foldcache`, `dev timer`, a repeated-poll fold, a stop text over a range and a one-line change to boot a hybrid on the Origin 300, kept in a private run-tool worktree ([ip35/prom](../../ip35/prom/README.md)) | the run tool | every IP35 slice comparison, 5e included |
| A lane option for the IP27 flash reading (`swap` or `follow`) | QEMU `sgi-origami` | 14 |
| The IP35 record overwrite (question 3) | QEMU `sgi-origami` | 7 and 14 on the IP35 |

## 8. Unknowns that are not the owner's

| Unknown | What settles it |
|---|---|
| How a node presents flash doublewords and Hub or Bedrock registers to a little-endian CPU | Hardware, or the Hub and Bedrock specifications. The build keeps each in one switch |
| *r* after the assembly conversion and the relink | Package 12's measurement |
| What follows the IP27's RAM copy | Reading the PROM's memory map, or package 8's run |
| RAM usable before the copy for the little-endian unpacker's dictionary (1.3 MB on the IP27, 2.3 MB on the IP35, 820 KB for the interim IP35), and whether the IP35's pre-copy mapping reaches it | The PROM's memory map and a package 8 run. Until then the final IP35 layout is unplanned |
| The IP35's pre-copy set and its flash data reads | Package 18 |
| Whether the o32 thunks are safe under NT's loader state (KX clear, its own exception vectors) | Package 9's test layer, then package 11 |
| Where NT's variables live on each machine without touching SGI's store | Package 19 |
| Whether the five relinked IP27 functions of section 1.2 behave as SGI's | Package 5a's scenarios and slices |

## 9. Review response

Every finding was checked against the tree. Those not listed here are taken into the plan as the review proposed. Partly taken or rejected:

- **1.** Taken, with one narrowing: `pre_copy.txt` and `pinned.txt` matter to the packed image, not to the unpacked free link, so their consumers change with packages 8 and 18, not package 5. `copycheck.py` is at `ip27/prom/tools/`, not `tools/`.
- **3.** Taken. The static closure is package 18 and feeds package 8. Package 5 does not need it, because in an unpacked image all code is in flash before the copy.
- **4.** Overtaken. Package 3 landed (`639192e4`) using a hand-made reversing copy of `ip27/prom` in scratch, and its harness no longer hard-codes big-endian. Package 2 reruns the positive control in the tree.
- **11.** Mostly done by package 4: the map holds no values, the counts no longer come from section 1's heuristic, and `check` writes every pointer from its function name. Two parts remain, both in package 5: the inside pointers (5b), and a code-address form the review did not name, the vector table's `j` words (5c). No `0xffffffffbfc...` or 32-bit `0x9fc...`/`0xbfc...` form occurs in the non-code bytes (package 4's notebook entry).
- **18.** The switch back is not missing as code: `nodeflash::install::switch_to_irix` is shared, and only an IP27 caller is missing (package 15). The `nt` program exists as the chain shim's `commit` mode for both ports, so package 16 adapts it to the dual image rather than writing a new one.
- **26.** Taken for the committed registries (section 5.4). Rejected for `ovf-layout.txt`: `build.sh` writes it in each build's own copy of the tree and nothing commits it, so it cannot conflict. Its real coupling, one function's growth moving other overflow functions, ends with the free link.

## How the numbers were made

Sizes, streams and assembly classes on `48ae838c`, in the toolchain image, with the test bench's IP27 and IP35 payloads. Big-endian sizes: `tools/promfast/promfast sizes --port ip27|ip35`, then each port's `build.sh` and `tools/pack/overlay.py`. Little-endian sizes: the same crate copied to scratch, built against the target of section 2.1 with `-Clink-arg=--noinhibit-exec`, once unchanged and once with the `hw.rs` helpers reversing values inline and out of line, `.text` sections summed with `readelf -S`. Streams: raw LZMA1, preset 9e, lc 1, lp 2, pb 2, in Python's `lzma`, the little-endian code word-swapped before pairing, the monitor ELF gunzipped from the hybrid. Assembly classes: a scan of each `naked_asm!` body for loads and stores other than through `$sp`. Code pointers: `tools/pack/datamap.py generate` (package 4's commit). The other access counts and the per-module distribution are the review's scans. Section 1.2: both ports built by their `build.sh` on `16be82a1`, the `.text*fn_` section names from `readelf -SW` compared with `functions.txt`, and a trial IP27 build with the five section suffixes removed, reverted after. ARC layers: `devarc/build.sh ip27chain`, `ip35chain` and `o2prom`. No IRIX source, leaked Windows source or Windows Research Kernel was opened.
